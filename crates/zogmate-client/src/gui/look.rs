//! Apparence de chacun : l'icône de son rôle, et sa flamme, dont la couleur est
//! aussi celle de son pseudo.

use super::closet::{self, Item};
use super::flame::{self, Flame, Form, Gaze, Mood, Now, Pose};
use super::gum::Gum;
use super::i18n::tr;
use super::portrait::Turn;
use super::sparks::{Cost, Deed, Trying};
use super::startle::{self, Startle};
use super::theme::{self, pal};
use super::tools::Art;
use super::{App, ServerView, emoji, finder, form, icons, motion, pace, skin, tinted};
use eframe::egui::{self, Color32, Pos2, RichText};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};
use zogmate_client::audio::Blocks;
use zogmate_proto::{ClientMsg, Look, NO_ROLE_ICON, RoleKey, skin as slots};
use zogmate_registre::rules::Quest;

/// Ce qui représente une personne : sa flamme.
#[derive(Clone, Copy, Default)]
pub struct Face<'a> {
    pub look: Option<&'a Look>,
    /// Son identité, et la silhouette choisie (0 : celle de son identité).
    pub key: &'a str,
    pub shape: u8,
    /// Sa tenue (voir `zogmate_proto::skin`).
    pub skin: &'a [u8],
}

pub fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn packed(c: [u8; 3]) -> u32 {
    (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])
}

/// Couleur choisie pour la flamme. Avant la 0.23, le pseudo avait la sienne :
/// elle sert à qui n'en avait pas donné à sa pastille.
fn chosen(look: Option<&Look>) -> Option<u32> {
    look.and_then(|l| l.badge.or(l.name))
}

/// Une flamme reste visible partout : une couleur presque noire est éclaircie,
/// une couleur presque blanche est un peu assombrie. Même règle dans `app.js`.
fn visible(c: Color32) -> Color32 {
    let light = theme::luminance(c);
    let toward = if light < 0.12 {
        Color32::WHITE
    } else if light > 0.8 {
        Color32::BLACK
    } else {
        return c;
    };
    let steps = (1..=12).map(|i| theme::mix(c, toward, i as f32 * 0.04));
    let good = |c: &Color32| (0.12..=0.8).contains(&theme::luminance(*c));
    steps.into_iter().find(good).unwrap_or(c)
}

/// Couleur de la flamme de quelqu'un.
pub fn badge_color(name: &str, look: Option<&Look>) -> Color32 {
    let own = chosen(look);
    own.map_or_else(|| super::avatar_color(name), |c| visible(rgb(c)))
}

/// Couleur du pseudo de quelqu'un : celle de sa flamme, lisible sur mon thème.
pub fn name_color(name: &str, look: Option<&Look>) -> Color32 {
    theme::readable(badge_color(name, look))
}

/// Clé et silhouette de la flamme de quelqu'un.
pub fn form_of(name: &str, face: Face) -> Form {
    let key = if face.key.is_empty() { name } else { face.key };
    Form::new(key, face.shape).dressed(face.skin)
}

/// Peint la flamme de quelqu'un, au repos, dans un cercle de ce rayon.
pub fn paint_badge(ui: &egui::Ui, center: Pos2, radius: f32, name: &str, face: Face) {
    paint_flame(ui, center, radius, name, face, Mood::Calm, 0.0);
}

/// La même avec son humeur. Au-dessus de zéro, `level` l'anime.
pub fn paint_flame(
    ui: &egui::Ui,
    center: Pos2,
    radius: f32,
    name: &str,
    face: Face,
    mood: Mood,
    level: f32,
) {
    let voice = (level > 0.0).then_some(level);
    paint_moving(ui, (center, radius), name, face, mood, voice, 0.0);
}

/// Ce qui la fait bouger en dehors de la voix. Par défaut, rien.
#[derive(Clone, Copy)]
pub struct Stir {
    /// 0 : éteinte, 1 : là.
    pub life: f32,
    pub gaze: Gaze,
    /// Mèches qui se dressent, de 0 à 1.
    pub shock: f32,
    /// Une pose de passage, entre deux humeurs.
    pub pose: Option<Pose>,
    /// L'animation d'un poke.
    pub startle: Option<Startle>,
}

impl Default for Stir {
    fn default() -> Self {
        Self {
            life: 1.0,
            gaze: Gaze::default(),
            shock: 0.0,
            pose: None,
            startle: None,
        }
    }
}

impl Stir {
    /// L'animation d'un poke s'ajoute à ce qui la fait déjà bouger.
    pub fn startled(mut self, startle: Option<Startle>) -> Self {
        self.shock = startle.map_or(self.shock, |s| self.shock.max(s.shock));
        self.startle = startle.map(Startle::small);
        self
    }

    /// On la survole (`hot`, de 0 à 1) : ses mèches se dressent un instant, et ses
    /// yeux suivent la souris.
    pub fn watching(ui: &egui::Ui, center: Pos2, hot: f32) -> Self {
        let pointer = ui.ctx().pointer_hover_pos().filter(|_| hot > 0.0);
        let Some(pointer) = pointer.filter(|_| !motion::calm()) else {
            return Self::default();
        };
        let to = (pointer - center) / 46.0;
        let to = to / to.length().max(1.0) * hot;
        Self {
            gaze: Gaze {
                x: to.x,
                y: to.y,
                ..Default::default()
            },
            shock: 0.3 * (hot * std::f32::consts::PI).sin(),
            ..Default::default()
        }
    }

    /// Passe en douceur de l'humeur d'avant à celle-ci.
    pub fn settling(mut self, ctx: &egui::Context, id: egui::Id, mood: Mood) -> Self {
        let before: Option<(Mood, Pose)> = ctx.data(|d| d.get_temp(id));
        let turned = motion::changed(ctx, id.with("humeur"), mood, motion::AMPLE);
        match (before, turned) {
            (Some((_, from)), Some(k)) => {
                self.pose = Some(from.toward(Pose::of(mood), motion::glide(k)));
            }
            _ => ctx.data_mut(|d| d.insert_temp(id, (mood, Pose::of(mood)))),
        }
        self
    }

    fn still(&self) -> bool {
        let Gaze { x, y, .. } = self.gaze;
        let at_ease = self.pose.is_none() && self.startle.is_none();
        self.life == 1.0 && self.shock == 0.0 && at_ease && x == 0.0 && y == 0.0
    }
}

/// Comme [`paint_badge`], avec ce qui la fait bouger.
pub fn paint_stirred(
    ui: &egui::Ui,
    place: (Pos2, f32),
    name: &str,
    face: Face,
    mood: Mood,
    stir: Stir,
) {
    let voice = (!stir.still()).then_some(0.0);
    paint_with(ui, place, name, face, mood, voice, stir);
}

/// `voice` l'anime, même à zéro ; sans elle, la flamme ne bouge pas. `turned` : 0, de
/// face ; 1, de dos.
fn paint_moving(
    ui: &egui::Ui,
    place: (Pos2, f32),
    name: &str,
    face: Face,
    mood: Mood,
    voice: Option<f32>,
    turned: f32,
) {
    // Un tour de plus, comme celui d'un poke.
    let startle = (turned != 0.0).then(|| Startle::turned(turned * std::f32::consts::PI));
    let stir = Stir {
        startle,
        ..Default::default()
    };
    paint_with(ui, place, name, face, mood, voice, stir);
}

/// La mascotte, pour une attente ou une page vide : ce n'est personne.
pub fn mascot(ui: &egui::Ui, center: Pos2, radius: f32, mood: Mood, level: Option<f32>, hot: f32) {
    let u = radius / 180.0;
    let alive = !motion::calm();
    let stir = Stir::watching(ui, center, hot);
    let mut art = Art::new(ui.ctx());
    let now = Now {
        t: pace::clock(ui.ctx()),
        level: level.unwrap_or(0.0),
        pose: Pose::of(mood),
        shock: stir.shock,
        ..Default::default()
    };
    let form = Form::mascot();
    let flame = Flame {
        form: &form,
        now: if alive && (level.is_some() || hot > 0.0) {
            now
        } else {
            Now {
                pose: now.pose,
                ..Default::default()
            }
        },
        mood,
        color: theme::ORANGE,
        gaze: stir.gaze,
        back: false,
        spin: 0.0,
        light: None,
    };
    let at = center + egui::vec2(0.0, 184.0 * u);
    flame.mesh(&mut art, at, 400.0 * u, 1.0 / ui.ctx().pixels_per_point());
    art.paint(ui.painter());
    if alive && (level.is_some() || hot > 0.0) {
        pace::animate(ui.ctx(), pace::REST);
    }
}

/// La mascotte d'une page vide : elle suit la souris qui passe sur elle.
pub fn greeter(ui: &mut egui::Ui, size: f32, mood: Mood) {
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    let hot = motion::hover(ui, &r);
    mascot(ui, rect.center(), size * 0.42, mood, None, hot);
}

/// Une attente : la mascotte brûle le temps que ça vienne.
pub fn waiting(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    waiting_at(ui, rect);
}

pub fn waiting_at(ui: &egui::Ui, rect: egui::Rect) {
    let radius = rect.size().min_elem() * 0.42;
    mascot(ui, rect.center(), radius, Mood::Calm, Some(0.35), 0.0);
}

/// Le dessin d'une flamme au repos, et quand on l'a vu pour la dernière fois.
type Drawn = (f64, Art);

/// Un dessin prend quelques dizaines de Ko : passé ce temps sans le voir, en secondes,
/// on l'oublie.
const SEEN: f64 = 5.0;

thread_local! {
    static DRAWN: RefCell<HashMap<u64, Drawn>> = RefCell::default();
    /// À qui sont ces dessins : leurs images n'existent que là. L'overlay a le sien.
    static OWNER: RefCell<Option<egui::Context>> = RefCell::default();
    /// Dernier rangement de ces dessins.
    static TIDIED: Cell<f64> = const { Cell::new(0.0) };
}

/// Oublie les dessins qu'on ne voit plus : la garde-robe en montre des centaines.
fn tidy(drawn: &mut HashMap<u64, Drawn>, now: f64) {
    if now - TIDIED.get() > 1.0 {
        TIDIED.set(now);
        drawn.retain(|_, (seen, _)| now - *seen < SEEN);
        drawn.shrink_to(drawn.len() * 2);
    }
}

/// Le dessin de toutes les autres. `voice` l'anime, même à zéro.
pub fn paint_with(
    ui: &egui::Ui,
    (center, radius): (Pos2, f32),
    name: &str,
    face: Face,
    mood: Mood,
    voice: Option<f32>,
    stir: Stir,
) {
    // Hors de la vue, par exemple plus bas dans la liste : rien à dessiner ni à animer. Les
    // plus grands objets débordent, d'où cette marge.
    if !ui.is_rect_visible(egui::Rect::from_center_size(
        center,
        egui::Vec2::splat(radius * 8.0),
    )) {
        return;
    }
    let (at, size) = startle::standing(center, radius);
    let pixel = 1.0 / ui.ctx().pixels_per_point();
    let color = badge_color(name, face.look);
    let startle = stir.startle.unwrap_or_default();
    let draw = |form: &Form, now: Now, at: Pos2| {
        let mut art = Art::new(ui.ctx());
        let mut flame = Flame {
            form,
            now,
            mood,
            color,
            gaze: stir.gaze,
            back: false,
            spin: 0.0,
            light: None,
        };
        startle.turn(&mut flame);
        flame.mesh(&mut art, at, size, pixel);
        startle.bend(&mut art, at, size);
        art
    };
    let mut now = Now {
        pose: stir.pose.unwrap_or(Pose::of(mood)),
        life: stir.life,
        shock: stir.shock,
        lean: startle.lean,
        ..Default::default()
    };
    if let Some(level) = voice {
        now.level = level;
        now.t = pace::clock(ui.ctx());
        now.gum = Gum::follow(ui.ctx(), egui::Id::new(name), mood);
        draw(&form_of(name, face), now, at).paint(ui.painter());
        startle.paint(ui.painter(), at, size);
        pace::animate(ui.ctx(), pace::REST);
        return;
    }
    // Une flamme au repos ne change pas : on garde son dessin.
    let mut key = std::hash::DefaultHasher::new();
    (
        name,
        face.key,
        face.shape,
        face.skin,
        mood,
        color.to_array(),
        startle.spin.to_bits(),
    )
        .hash(&mut key);
    (radius.to_bits(), pixel.to_bits()).hash(&mut key);
    let mut art = DRAWN.with_borrow_mut(|drawn| {
        let time = ui.input(|i| i.time);
        OWNER.with_borrow_mut(|owner| {
            if owner.as_ref() != Some(ui.ctx()) {
                drawn.clear();
                TIDIED.set(time);
                *owner = Some(ui.ctx().clone());
            }
        });
        tidy(drawn, time);
        let new = || {
            let art = draw(&form_of(name, face), now, Pos2::ZERO);
            (time, art.painted(pixel))
        };
        let (seen, art) = drawn.entry(key.finish()).or_insert_with(new);
        *seen = time;
        art.clone()
    });
    // Au pixel près : le dessin reste net.
    art.translate((at.to_vec2() / pixel).round() * pixel);
    art.paint(ui.painter());
}

/// Ce qu'une flamme habillée occupe autour de son centre, en rayons : de chaque
/// côté et au-dessus, puis en dessous. Le plus grand objet du catalogue y tient.
const REACH: egui::Vec2 = egui::vec2(2.22, 1.75);
const BELOW: f32 = 1.55;
/// Rayon le plus grand de ma flamme dans l'atelier.
const BIG: f32 = 100.0;
/// Et le sien quand elle est à côté de ses boutons.
const ASIDE: f32 = 36.0;
/// Quand j'ai choisi ou essayé quelque chose pour la dernière fois.
const CHOSEN: &str = "atelier-choix";
/// Ma flamme en grand est-elle de dos ? Et le tatouage se choisit-il pour le dos ?
const TURNED: &str = "atelier-dos";
const TATTOO_BACK: &str = "atelier-tatouage-dos";

/// Ma flamme telle que l'atelier la montre : silhouette et visage, puis tenue.
pub(super) type Outfit = (u8, Vec<u8>);

/// Tout ce qui se choisit dans l'atelier : la couleur de ma flamme, et le reste.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Dressed {
    pub(super) color: Option<u32>,
    pub(super) outfit: Outfit,
}

/// Ce qu'un clic change dans l'atelier.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Color,
    Shape,
    /// Une place : une famille, ou la seconde place d'une famille.
    Slot(usize),
    BeardColor,
    Pack,
    /// « Au hasard » et « Tout enlever ».
    Whole,
}

/// Les boutons sous ma flamme.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Cancel,
    Keep,
    Random,
    Strip,
}

/// Cette tenue sans ses habits. Une coupe est une silhouette, pas un habit.
fn stripped(skin: &[u8]) -> Vec<u8> {
    wearing(&[], slots::CUT, item_in(skin, slots::CUT))
}

/// Une tenue à l'essai : moi seul la vois, jusqu'à « Valider ».
#[derive(Clone, Debug)]
pub(super) struct Fitting {
    now: Dressed,
    /// Ce que j'essaie en ce moment, et ma tenue avant : un clic dans le vide y
    /// revient.
    held: Option<(Part, Dressed)>,
}

impl Fitting {
    /// L'essai une fois `part` changée. Rien s'il ne reste rien à valider.
    fn next(this: Option<&Self>, worn: &Dressed, part: Part, to: Dressed) -> Option<Self> {
        let now = this.map_or(worn, |f| &f.now);
        // Essayer dix chapeaux à la suite, c'est toujours essayer un chapeau.
        let before = match this.and_then(|f| f.held.as_ref()) {
            Some((held, before)) if *held == part => before,
            _ => now,
        };
        let held = (to != *before).then(|| (part, before.clone()));
        (to != *worn).then_some(Self { now: to, held })
    }

    /// Enlève ce que j'essaie en ce moment, et garde le reste.
    fn put_down(self, worn: &Dressed) -> Option<Self> {
        let now = self.held.map_or(self.now, |(_, before)| before);
        (now != *worn).then_some(Self { now, held: None })
    }
}

fn item_in(skin: &[u8], slot: usize) -> u8 {
    skin.get(slot).copied().unwrap_or(0)
}

/// Les objets de `skin` à débloquer avant de la porter. Ce que je porte déjà ne
/// compte pas : mon reçu n'est peut-être pas encore arrivé.
fn lacking(skin: &[u8], worn: &[u8], locked: impl Fn(usize, u8) -> bool) -> Vec<(usize, u8)> {
    let mut all: Vec<(usize, u8)> = Vec::new();
    for place in 0..slots::PLACES {
        let item = (slots::family(place), item_in(skin, place));
        // Le même tatouage devant et derrière ne se débloque qu'une fois.
        let (slot, n) = item;
        if n != 0 && !slots::wears(worn, slot, n) && locked(slot, n) && !all.contains(&item) {
            all.push(item);
        }
    }
    all
}

/// Ce qu'il faut débloquer d'abord : l'objet en main, sinon un pack porté en
/// entier, moins cher, sinon le premier objet venu.
fn to_unlock(skin: &[u8], lacking: &[(usize, u8)], held: Option<Part>) -> Option<Trying> {
    let first = lacking.first()?;
    if let Some((slot, n)) = (lacking.iter()).find(|(slot, n)| match held {
        Some(Part::Slot(place)) => slots::family(place) == *slot && item_in(skin, place) == *n,
        _ => false,
    }) {
        return Some(Trying::Item(*slot, *n));
    }
    let whole = |pack: &[u8]| {
        slots::pack_items(pack)
            .filter(|(slot, _)| *slot < slots::SLOTS.len())
            .all(|(slot, n)| item_in(skin, slot) == n)
            && slots::pack_items(pack).any(|item| lacking.contains(&item))
    };
    let pack = (1..).zip(slots::packs()).find(|(_, (_, pack))| whole(pack));
    Some(pack.map_or(Trying::Item(first.0, first.1), |(n, _)| Trying::Pack(n)))
}

/// Ma flamme dans l'atelier, et la pièce qui marque un prix.
pub(super) struct Model<'a> {
    pub(super) nick: &'a str,
    pub(super) look: &'a Look,
    pub(super) key: &'a str,
    coin: egui::TextureHandle,
    /// Mes objets favoris, et celui dont je viens de cliquer le cœur.
    favorites: &'a BTreeSet<Item>,
    flipped: Cell<Option<Item>>,
    /// Les objets se montrent de dos.
    back: Cell<bool>,
}

/// La plus petite largeur d'une case de l'atelier : « écaille de tortue » y tient sur une ligne.
const CASE: f32 = 102.0;
/// Ce que prend une deuxième ligne de nom.
pub(super) const SECOND_LINE: f32 = 15.0;

/// Le nom d'un objet sous son image, centré : sur deux lignes s'il est long.
/// À peindre depuis le milieu de sa case.
pub(super) fn caption(
    ui: &egui::Ui,
    name: &str,
    ink: egui::Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let font = egui::FontId::proportional(12.5);
    let mut job = egui::text::LayoutJob::simple(name.into(), font, ink, width);
    job.wrap.max_rows = 2;
    job.halign = egui::Align::Center;
    ui.painter().layout_job(job)
}

/// La largeur des cases de l'atelier : elles se partagent toute la place.
pub(super) fn case_width(ui: &egui::Ui) -> f32 {
    let gap = ui.spacing().item_spacing.x;
    let room = ui.available_width() + gap;
    let across = (room / (CASE + gap)).floor().max(1.0);
    (room / across - gap).floor()
}

/// Un numéro, son nom, sa rareté si c'est un objet, et son prix s'il reste à
/// débloquer. « Rien » n'a pas de rareté connue, mais garde la hauteur de ses voisins.
type Choice = (u8, &'static str, Option<u8>, Option<Cost>);

/// Une rangée de ma flamme à essayer, une par choix. Celle qu'on survole parle, et
/// celle qu'on a choisie bouge. `item` : ce que le cœur de chaque choix met dans mes
/// favoris, ou rien.
fn pick_flame(
    ui: &mut egui::Ui,
    me: &Model,
    choices: impl Iterator<Item = Choice>,
    current: impl Fn(u8) -> bool,
    make: impl Fn(u8) -> Outfit,
    item: impl Fn(u8) -> Option<Item>,
) -> Option<u8> {
    let p = theme::pal();
    let mut picked = None;
    let choices: Vec<Choice> = choices.collect();
    // Une rangée vide prendrait quand même sa place.
    if choices.is_empty() {
        return None;
    }
    let wide = case_width(ui);
    let label = |ui: &egui::Ui, name, ink| caption(ui, tr(name), ink, wide - 6.0);
    // Un seul nom sur deux lignes, et toutes les cases grandissent : elles restent
    // alignées.
    let long = (choices.iter()).any(|(_, name, ..)| label(ui, name, p.text).rows.len() > 1);
    let more = if long { SECOND_LINE } else { 0.0 };
    ui.horizontal_wrapped(|ui| {
        for (n, name, level, price) in choices {
            let rare = level.and_then(slots::rarity);
            // La rareté prend une ligne de plus.
            let foot = if level.is_some() { 16.0 } else { 0.0 };
            let size = egui::vec2(wide, 104.0 + foot + more);
            let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let on = current(n);
            let fill = if on || r.hovered() { p.hover } else { p.raised };
            ui.painter().rect_filled(rect, 12.0, fill);
            if on {
                let line = egui::Stroke::new(2.0_f32, p.strong);
                (ui.painter()).rect_stroke(rect, 12.0, line, egui::StrokeKind::Inside);
            }
            let (shape, skin) = make(n);
            let face = Face {
                look: Some(me.look),
                key: me.key,
                shape,
                skin: &skin,
            };
            let (mood, voice) = if r.hovered() {
                (Mood::Talking, Some(0.6))
            } else {
                (Mood::Calm, on.then_some(0.0))
            };
            let at = rect.center() - egui::vec2(0.0, 6.0 + (foot + more) / 2.0);
            let turned = if me.back.get() { 1.0 } else { 0.0 };
            // Une cravate ou un costume dépasse du pied : plus petite, elle laisse voir
            // l'objet au-dessus de son nom.
            let radius = 28.0 / (1.0 + skin::hang(skin::Skin::new(&skin), 0.0));
            let at = at - egui::vec2(0.0, 28.0 - radius);
            paint_moving(ui, (at, radius), me.nick, face, mood, voice, turned);
            let ink = if on { p.strong } else { p.text };
            let text = label(ui, name, ink);
            let name = tr(name);
            // Un nom court se tient au milieu des deux lignes.
            let spare = (more + 15.0 - text.size().y) / 2.0;
            let at = rect.center_bottom() - egui::vec2(0.0, 21.0 + foot + more - spare);
            ui.painter().galley(at, text, ink);
            let corner = rect.right_top() + egui::vec2(-5.0, 5.0);
            match price {
                Some(Cost::Sparks(price)) => {
                    super::sparks::paint_price(ui, &me.coin, corner, price);
                }
                // Il ne s'achète pas : il se gagne pendant sa saison.
                Some(Cost::Season) => {
                    let at = corner + egui::vec2(-9.0, 9.0);
                    icons::paint(ui.painter(), icons::STAR, at, 17.0, theme::ORANGE);
                }
                None => {}
            }
            if let Some((label, color)) = rare {
                let color = egui::Color32::from_hex(color).unwrap_or(ink);
                let color = theme::mix(color, p.strong, if p.dark { 0.15 } else { 0.4 });
                let at = rect.center_bottom() - egui::vec2(0.0, 7.0);
                let font = egui::FontId::proportional(11.5);
                (ui.painter()).text(at, egui::Align2::CENTER_BOTTOM, tr(label), font, color);
            }
            r.widget_info(|| {
                let mut said = name.to_owned();
                if let Some((label, _)) = rare {
                    said = format!("{name}, {}", tr(label));
                }
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, said)
            });
            if r.clicked() {
                picked = Some(n);
            }
            if let Some(item) = item(n)
                && closet::heart(ui, rect, r.id, me.favorites.contains(&item), name)
            {
                me.flipped.set(Some(item));
            }
        }
    });
    picked
}

/// Les pages de l'atelier : une famille de la tenue, ou ce que porte `shape`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    /// La vitrine du jour, puis ma liste d'envies.
    Shop,
    /// Les tenues que j'ai enregistrées.
    Outfits,
    /// Mes objets favoris, de toutes les familles.
    Favorites,
    /// Toutes les familles à la suite.
    All,
    /// Des tenues entières, vendues moins cher.
    Packs,
    /// La forme des mèches, puis leur nombre.
    Locks,
    Slot(usize),
}

const PAGES: [(Page, &str); 16] = [
    (Page::Shop, "Vitrine"),
    (Page::Outfits, "Mes tenues"),
    (Page::Favorites, "Favoris"),
    (Page::All, "Tout"),
    (Page::Packs, "Packs"),
    (Page::Locks, "Mèches"),
    (Page::Slot(slots::MATTER), "Matière"),
    (Page::Slot(slots::EYES), "Yeux"),
    (Page::Slot(slots::MOUTH), "Bouche"),
    (Page::Slot(slots::GLASSES), "Lunettes"),
    (Page::Slot(slots::HEAD), "Chapeau"),
    (Page::Slot(slots::MAKEUP), "Maquillage"),
    (Page::Slot(slots::TATTOO), "Tatouage"),
    (Page::Slot(slots::BEARD), "Barbe"),
    (Page::Slot(slots::TRIM), "Parure"),
    (Page::Slot(slots::TOOL), "Outil"),
];

/// Ce qu'on cherche dans l'atelier.
#[derive(Default)]
pub(super) struct Sought {
    /// Ce qui est tapé : trouvé dans toutes les familles à la fois.
    query: String,
    /// Une seule rareté, ou toutes.
    rarity: Option<u8>,
    /// Seulement ce que je possède, seulement ce qui me manque, ou tout.
    owned: Option<bool>,
}

/// Ce qui reste à montrer dans l'atelier.
struct Sieve {
    words: Vec<String>,
    rarity: Option<u8>,
    owned: Option<bool>,
    /// Seulement mes favoris.
    favorites: bool,
    /// Toutes les familles à la suite, chacune sous son nom.
    everywhere: bool,
}

impl Sieve {
    /// Faux si tout est montré.
    fn on(&self) -> bool {
        self.narrow() || self.owned == Some(true)
    }

    /// « Rien » n'est pas un objet qu'on cherche. Mais parmi ceux que je possède, il
    /// reste là : c'est lui qui enlève un chapeau.
    fn narrow(&self) -> bool {
        let sought = self.rarity.is_some() || !self.words.is_empty();
        sought || self.everywhere || self.owned == Some(false)
    }

    /// Un objet se trouve par son nom, sa famille ou sa rareté.
    fn keeps(&self, family: &'static str, (_, name, level, price): &Choice) -> bool {
        if self.rarity.is_some() && self.rarity != *level {
            return false;
        }
        // Ce qui est à moi, ou gratuit, n'a plus de prix.
        if self.owned.is_some_and(|mine| mine != price.is_none()) {
            return false;
        }
        let rare = level.and_then(slots::rarity).map_or("", |(name, _)| name);
        finder::matches(&self.words, &[tr(name), tr(family), tr(rare)])
    }
}

/// Largeur du menu des raretés.
const RARITIES: f32 = 172.0;

/// Le menu des raretés : toutes, ou une seule. Il ne ressemble pas aux familles, juste
/// en dessous : on ne les confond pas. `on` : la page ouverte a des raretés.
fn rarities(ui: &mut egui::Ui, now: &mut Option<u8>, on: bool) {
    let p = theme::pal();
    let all = tr("Toutes les raretés");
    // Le nom d'une rareté a sa couleur, comme sous les objets.
    let named = |level: Option<u8>| {
        let rare = level.and_then(slots::rarity);
        let (name, ink) = rare.map_or((all, p.text), |(name, ink)| {
            let ink = Color32::from_hex(ink).unwrap_or(p.text);
            let ink = theme::mix(ink, p.strong, if p.dark { 0.15 } else { 0.4 });
            (tr(name), ink)
        });
        RichText::new(name).size(14.0).color(ink)
    };
    let shown = now.filter(|_| on);
    ui.add_enabled_ui(on, |ui| {
        let menu = egui::ComboBox::from_id_salt("atelier-rarete")
            .width(RARITIES)
            .height(320.0)
            .selected_text(named(shown))
            .show_ui(ui, |ui| {
                let levels = (0..).take_while(|n| slots::rarity(*n).is_some());
                for level in std::iter::once(None).chain(levels.map(Some)) {
                    ui.selectable_value(now, level, named(level));
                }
            });
        let said = shown.and_then(slots::rarity).map_or(all, |(n, _)| tr(n));
        (menu.response)
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, on, said));
    });
}

/// Où est gardée la page ouverte de l'atelier.
const WARDROBE_PAGE: &str = "atelier-page";

/// La page de l'atelier où se choisit cette famille.
fn page_of(slot: usize) -> Option<usize> {
    PAGES.iter().position(|(page, _)| *page == Page::Slot(slot))
}

/// Nom d'une famille de la tenue.
pub(super) fn family_name(slot: usize) -> &'static str {
    page_of(slot).map_or("Objet", |n| PAGES[n].1)
}

/// Ce que veut dire « rien » dans une famille.
fn nothing(slot: usize) -> &'static str {
    match slot {
        slots::LOCKS => "Naturel",
        slots::MATTER => "Unie",
        _ => "Rien",
    }
}

/// `skin` avec cet objet dans cette famille.
pub fn wearing(skin: &[u8], slot: usize, item: u8) -> Vec<u8> {
    slots::placed(skin, slot, item)
}

/// Ce que l'atelier dit d'une famille qui se porte à deux.
struct Doubles {
    note: &'static str,
    /// Le titre de ceux qui se portent seuls.
    alone: &'static str,
    /// Ce qui suit un objet qui se porte seul, puis une place libre.
    only: &'static str,
    free: &'static str,
}

fn doubles(slot: usize) -> Doubles {
    if slot == slots::TOOL {
        Doubles {
            note: "Tu peux tenir deux outils, un dans chaque main. Ceux rangés sous « À porter seuls », tout en bas, prennent les deux mains.",
            alone: "À porter seuls",
            only: "Se porte seul",
            free: "Un outil de plus",
        }
    } else {
        Doubles {
            note: "Tu peux porter deux parures si elles vont à des endroits différents : des ailes et un collier, par exemple. Celles rangées sous « À porter seules », tout en bas, n'en acceptent pas d'autre.",
            alone: "À porter seules",
            only: "Se porte seule",
            free: "Une parure de plus",
        }
    }
}

/// Les deux places d'une famille : ce qui y est, et ce qui reste libre. Rend l'objet
/// qu'on enlève.
fn worn_row(ui: &mut egui::Ui, slot: usize, skin: &[u8]) -> Option<u8> {
    let (p, said) = (pal(), doubles(slot));
    form::note(ui, tr(said.note));
    ui.add_space(4.0);
    let places = [Some(slot), slots::second(slot)].into_iter().flatten();
    let worn: Vec<u8> = places
        .map(|at| item_in(skin, at))
        .filter(|n| *n != 0)
        .collect();
    let mut gone = None;
    ui.horizontal_wrapped(|ui| {
        for n in &worn {
            let name = tr(skin::item_name(slot, *n));
            let b = form::Btn::main(name).icon(icons::CLOSE).small().ui(ui);
            if b.on_hover_text(tf!("Enlever {}", name)).clicked() {
                gone = Some(*n);
            }
        }
        if worn.len() < 2 {
            let alone = worn.first().is_some_and(|n| slots::spot(slot, *n) == 0);
            let text = tr(if alone { said.only } else { said.free });
            let font = egui::FontId::proportional(14.0);
            let text = ui.painter().layout_no_wrap(text.into(), font, p.dim);
            let size = egui::vec2(text.size().x + 28.0, 34.0);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let line = egui::Stroke::new(1.5_f32, p.hover);
            (ui.painter()).rect_stroke(rect, 17.0, line, egui::StrokeKind::Inside);
            ui.painter()
                .galley(rect.center() - text.size() / 2.0, text, p.dim);
        }
    });
    ui.add_space(6.0);
    gone
}

/// Un visage d'avant, défait en éléments séparés : ses yeux, sa bouche, et ses joues
/// roses si la parure est libre. `face` : celui que la flamme montre.
fn separated(face: u8, (shape, skin): &Outfit) -> Outfit {
    let [eyes, mouth, cheeks] = slots::face_parts(face);
    let mut skin = skin.clone();
    for (slot, n) in [
        (slots::EYES, eyes),
        (slots::MOUTH, mouth),
        (slots::TRIM, cheeks),
    ] {
        if n != 0 && skin.get(slot).is_none_or(|n| *n == 0) {
            skin = wearing(&skin, slot, n);
        }
    }
    let shape = zogmate_proto::split_shape(*shape).0;
    (zogmate_proto::join_shape(shape, 1), skin)
}

/// `skin` habillée par un pack. Il laisse mes mèches, la couleur de ma barbe, et mes
/// yeux et ma bouche s'il n'en a pas.
pub fn wearing_pack(skin: &[u8], pack: u8) -> Vec<u8> {
    let Some((_, worn)) = usize::from(pack)
        .checked_sub(1)
        .and_then(|n| slots::packs().get(n))
    else {
        return skin.to_vec();
    };
    let mut worn = worn.clone();
    for slot in [slots::EYES, slots::MOUTH, slots::LOCKS, slots::CUT] {
        let own = skin.get(slot).copied().unwrap_or(0);
        if own != 0 && worn.get(slot).is_none_or(|n| *n == 0) {
            worn = wearing(&worn, slot, own);
        }
    }
    slots::with_beard_color(worn, slots::beard_color(skin))
}

/// La silhouette et la tenue de `face`, avec cet objet ou ce pack.
pub(super) fn trying_on(face: Face, what: Trying) -> Outfit {
    let now = (face.shape, face.skin.to_vec());
    match what {
        Trying::Pack(n) => (now.0, wearing_pack(&now.1, n)),
        Trying::Item(slot, n) => {
            let facial = matches!(slot, slots::EYES | slots::MOUTH | slots::TRIM);
            let (shape, skin) = if facial {
                separated(Form::new(face.key, face.shape).face(), &now)
            } else {
                now
            };
            (shape, slots::put_on(&skin, slot, n).0)
        }
    }
}

/// Une tenue au hasard : toujours un visage, pas toujours un accessoire.
fn surprise(mine: impl Fn(usize, u8) -> bool) -> Outfit {
    let mut dice = [0u8; 4 + 2 * slots::PLACES];
    let _ = getrandom::fill(&mut dice);
    let one = |throw: u8, n: u8| throw % n.max(1) + 1;
    let (shape, face) = (
        one(dice[0], zogmate_proto::SHAPES),
        one(dice[1], zogmate_proto::FACES),
    );
    let mut skin = Vec::new();
    for (place, throws) in dice[4..].as_chunks::<2>().0.iter().enumerate() {
        let slot = slots::family(place);
        let item = one(throws[0], slots::count(slot));
        // Un second objet va avec le premier.
        let first = item_in(&skin, slot);
        if place != slot && (first == 0 || !slots::paired(slot, first, item)) {
            continue;
        }
        // Trois objets portés en moyenne : au-delà, la flamme disparaît dessous.
        if slots::offered(slot, item) && mine(slot, item) && throws[1] % 8 < 3 {
            skin = wearing(&skin, place, item);
        }
    }
    // Une barbe sur deux est teinte.
    let hues = slots::beard_colors();
    let hue = hues.get(usize::from(dice[2]) % hues.len().max(1));
    if let Some(color) =
        hue.filter(|_| dice[3] % 2 == 0 && skin.get(slots::BEARD).is_some_and(|n| *n != 0))
    {
        skin = slots::with_beard_color(skin, hair_color(&color.1));
    }
    (zogmate_proto::join_shape(shape, face), skin)
}

/// Une couleur du catalogue, prête à voyager.
fn hair_color(hex: &str) -> Option<[u8; 3]> {
    let c = Color32::from_hex(hex).ok()?;
    Some([c.r(), c.g(), c.b()])
}

/// Icônes proposées pour les rôles. Les noms sont ceux du client web.
const ROLE_ICONS: [(&str, &str); 30] = [
    ("crown", icons::CROWN),
    ("shield", icons::SHIELD),
    ("star", icons::STAR),
    ("diamond", icons::DIAMOND),
    ("trophy", icons::TROPHY),
    ("medal", icons::MEDAL),
    ("verified", icons::VERIFIED),
    ("gavel", icons::GAVEL),
    ("key", icons::KEY),
    ("bolt", icons::BOLT),
    ("fire", icons::FIRE),
    ("rocket", icons::ROCKET),
    ("swords", icons::SWORDS),
    ("gamepad", icons::GAMEPAD),
    ("skull", icons::SKULL),
    ("robot", icons::ROBOT),
    ("paw", icons::PAW),
    ("leaf", icons::LEAF),
    ("snow", icons::SNOW),
    ("moon", icons::MOON),
    ("heart", icons::HEART),
    ("handshake", icons::HANDSHAKE),
    ("megaphone", icons::MEGAPHONE),
    ("mic", icons::MIC),
    ("music", icons::MUSIC),
    ("movie", icons::MOVIE),
    ("palette", icons::PALETTE),
    ("code", icons::CODE),
    ("tool", icons::TOOL),
    ("school", icons::SCHOOL),
];

/// Icône d'un rôle, prête à peindre.
#[derive(Clone, PartialEq)]
pub enum RoleIcon {
    None,
    Glyph(&'static str),
    Emoji(String),
}

impl RoleIcon {
    /// `chosen` vide : celle d'origine du rôle.
    pub fn of(chosen: &str, key: RoleKey, staff: bool) -> Self {
        match chosen {
            NO_ROLE_ICON => Self::None,
            "" if key == 2 => Self::Glyph(icons::CROWN),
            "" if staff => Self::Glyph(icons::SHIELD),
            "" => Self::None,
            _ => match ROLE_ICONS.iter().find(|(n, _)| *n == chosen) {
                Some((_, glyph)) => Self::Glyph(glyph),
                None => Self::Emoji(chosen.to_string()),
            },
        }
    }

    /// Faux s'il n'y a rien à montrer (pas d'icône, ou émoji inconnu ici).
    pub fn paint(&self, ui: &egui::Ui, center: egui::Pos2, size: f32, color: Color32) -> bool {
        match self {
            Self::None => false,
            Self::Glyph(g) => {
                icons::paint(ui.painter(), g, center, size, color);
                true
            }
            Self::Emoji(e) => {
                let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(size * 0.9));
                emoji::paint_named(ui, e, rect, Color32::WHITE)
            }
        }
    }
}

/// Couleurs des flammes.
pub const FLAMES: [Color32; 5] = [
    Color32::from_rgb(0xff, 0x50, 0x2b),
    Color32::from_rgb(0xe8, 0xb0, 0x4a),
    Color32::from_rgb(0x6d, 0xb3, 0xa4),
    Color32::from_rgb(0x8f, 0xa3, 0xd9),
    Color32::from_rgb(0xd9, 0x8f, 0xa6),
];

impl ServerView {
    pub fn look(&self, identity: &str) -> Option<&Look> {
        self.looks.as_ref()?.get(identity)
    }

    pub fn role_icon(&self, key: RoleKey) -> RoleIcon {
        let chosen = self.role_icons.get(&key).map_or("", String::as_str);
        RoleIcon::of(chosen, key, self.role_is_staff(key))
    }
}

/// Bouton qui déroule les icônes possibles d'un rôle. `chosen` vide : celle
/// d'origine. Vrai si elle a changé.
pub fn role_icon_button(
    ui: &mut egui::Ui,
    chosen: &mut String,
    key: RoleKey,
    staff: bool,
    color: Color32,
) -> bool {
    let p = pal();
    let before = chosen.clone();
    let button = ui
        .add(egui::Button::new("").min_size(egui::vec2(34.0, 29.0)))
        .on_hover_text(tr("Choisir l'icône du rôle"));
    let shown = RoleIcon::of(chosen, key, staff);
    if !shown.paint(ui, button.rect.center(), 19.0, color) {
        icons::paint(ui.painter(), icons::ADD, button.rect.center(), 17.0, p.dim);
    }
    egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(324.0)
        .show(|ui| {
            ui.set_width(324.0);
            ui.horizontal(|ui| {
                if icons::line(ui, tr("Sans icône")).clicked() {
                    *chosen = NO_ROLE_ICON.into();
                    ui.close();
                }
                if (key == 2 || staff) && icons::line(ui, tr("Celle d'origine")).clicked() {
                    chosen.clear();
                    ui.close();
                }
            });
            ui.add_space(4.0);
            egui::Grid::new("icones-role")
                .spacing(egui::Vec2::splat(2.0))
                .min_col_width(0.0)
                .show(ui, |ui| {
                    for (i, (name, glyph)) in ROLE_ICONS.iter().enumerate() {
                        let size = egui::Vec2::splat(30.0);
                        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
                        let on = chosen == name;
                        if on || r.hovered() {
                            ui.painter().rect_filled(rect, 7.0, p.hover);
                        }
                        icons::paint(ui.painter(), glyph, rect.center(), 20.0, color);
                        if r.clicked() {
                            *chosen = (*name).into();
                            ui.close();
                        }
                        if i % 10 == 9 {
                            ui.end_row();
                        }
                    }
                });
            ui.separator();
            if let Some(e) = emoji_grid(ui, "emoji-role") {
                *chosen = e.into();
                ui.close();
            }
        });
    *chosen != before
}

/// Tous les émojis, dans un panneau déjà ouvert.
fn emoji_grid(ui: &mut egui::Ui, key: &str) -> Option<&'static str> {
    let id = egui::Id::new(("choix-emoji", key));
    let picker = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<std::sync::Arc<std::sync::Mutex<emoji::Picker>>>(id)
            .clone()
    });
    let mut picker = picker.lock().ok()?;
    emoji::panel(ui, &mut picker, &[], egui::vec2(324.0, 230.0))
}

/// Une couleur de flamme à choisir, cerclée si c'est la mienne.
fn swatch(ui: &mut egui::Ui, color: Color32, on: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(44.0), egui::Sense::click());
    let (p, center) = (pal(), rect.center());
    ui.painter().circle_filled(center, 15.0, color);
    if on || r.hovered() {
        let ink = if on { p.strong } else { p.dim };
        let ring = egui::Stroke::new(2.0_f32, ink);
        ui.painter().circle_stroke(center, 19.0, ring);
    }
    r
}

/// Le bouton des autres couleurs : toutes les teintes à la fois, et son nom.
fn any_color(ui: &mut egui::Ui) -> egui::Response {
    let (p, label) = (pal(), tr("Couleur personnalisée"));
    let font = theme::bold_font(14.0);
    let text = (ui.painter()).layout_no_wrap(label.into(), font, p.strong);
    let size = egui::vec2(text.size().x + 54.0, 36.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let fill = if r.hovered() { p.hover } else { p.raised };
    ui.painter().rect_filled(rect, 18.0, fill);
    let center = rect.left_center() + egui::vec2(21.0, 0.0);
    let mut wheel = egui::Mesh::default();
    wheel.colored_vertex(center, Color32::WHITE);
    for i in 0..=48_u32 {
        let turn = i as f32 / 48.0;
        let at = center + egui::Vec2::angled(turn * std::f32::consts::TAU) * 11.0;
        let hue = egui::ecolor::Hsva::new(turn % 1.0, 0.75, 0.95, 1.0);
        wheel.colored_vertex(at, hue.into());
        if i > 0 {
            wheel.add_triangle(0, i, i + 1);
        }
    }
    ui.painter().add(wheel);
    let at = egui::pos2(rect.left() + 39.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, p.strong);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    r
}

/// La couleur personnalisée : la mienne, si elle n'est pas proposée, puis le bouton
/// qui ouvre la palette. Rend la nouvelle.
fn own_color(ui: &mut egui::Ui, id: &str, own: Option<Color32>, now: Color32) -> Option<Color32> {
    let own = own.map(|c| swatch(ui, c, true));
    let more = any_color(ui);
    let open = own.map_or(more.clone(), |own| more.union(own));
    let mut picked = None;
    egui::Popup::menu(&open)
        // Son rond apparaît pendant le choix : le panneau reste le même.
        .id(egui::Id::new(id))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().slider_width = 220.0;
            let mut c = now;
            let alpha = egui::color_picker::Alpha::Opaque;
            if egui::color_picker::color_picker_color32(ui, &mut c, alpha) {
                picked = Some(c);
            }
        });
    picked
}

/// Les couleurs d'une barbe, toutes gratuites. Rend la tenue quand elle change.
fn beard_colors(ui: &mut egui::Ui, skin: &[u8]) -> Option<Vec<u8>> {
    let now = slots::beard_color(skin);
    let mut picked = None;
    ui.label(theme::bold(tr("Couleur de la barbe"), 15.0));
    form::note(ui, tr("Toutes les couleurs sont gratuites"));
    ui.horizontal_wrapped(|ui| {
        let natural = tr("D'origine");
        let natural = if now.is_none() {
            form::Btn::main(natural)
        } else {
            form::Btn::plain(natural)
        };
        if natural.small().show(ui) {
            picked = Some(None);
        }
        let mut known = false;
        for (name, hex) in slots::beard_colors() {
            let Some(color) = hair_color(hex) else {
                continue;
            };
            let on = now == Some(color);
            known |= on;
            let [r, g, b] = color;
            let name = tr(name);
            let dot = swatch(ui, Color32::from_rgb(r, g, b), on).on_hover_text(name);
            dot.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name)
            });
            if dot.clicked() {
                picked = Some(Some(color));
            }
        }
        let mine = now.map(|[r, g, b]| Color32::from_rgb(r, g, b));
        let start = mine.unwrap_or(Color32::from_rgb(0x5b, 0x34, 0x20));
        if let Some(c) = own_color(ui, "couleur-barbe", mine.filter(|_| !known), start) {
            picked = Some(Some([c.r(), c.g(), c.b()]));
        }
    });
    ui.add_space(6.0);
    picked.map(|color| slots::with_beard_color(skin.to_vec(), color))
}

impl App {
    /// Réglages de mon apparence, dans la page du profil. `gutter` : ils sont dans
    /// leur colonne, à cette distance de l'autre, et rien ne les suit.
    pub(super) fn ui_look_settings(&mut self, ui: &mut egui::Ui, gutter: Option<f32>) {
        let p = pal();
        // Le vide autour des objets, sous tout le reste. Sa hauteur est celle de
        // l'image d'avant.
        let id = egui::Id::new("atelier-vide");
        let (top, clip) = (ui.cursor().min, ui.clip_rect());
        let tall: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
        let left = gutter.map_or(clip.left(), |gutter| top.x - gutter);
        let foot = gutter.map_or(top.y + tall, |_| clip.bottom());
        let void = egui::Rect::from_min_max(
            egui::pos2(left, top.y),
            egui::pos2(clip.right(), foot.max(top.y)),
        );
        // Sans `Sense::click()` : le clavier ne s'y arrête pas.
        if ui.interact(void, id, egui::Sense::CLICK).clicked() {
            self.put_down();
        }
        let nick = self.settings.nickname.clone();
        let look = self.fitted_look();
        let mut color = None;
        super::finder::title(ui, tr("Ma flamme"));
        ui.label(theme::title(tr("Ma flamme")));
        form::note(ui, tr("Sa couleur est aussi celle de ton pseudo."));
        ui.horizontal_wrapped(|ui| {
            let now = badge_color(&nick, Some(&look));
            for c in FLAMES {
                if swatch(ui, c, now == c).clicked() {
                    color = Some(packed([c.r(), c.g(), c.b()]));
                }
            }
            // La sienne, au bout des cinq autres, puis de quoi la choisir.
            let own = (!FLAMES.contains(&now)).then_some(now);
            let start = chosen(Some(&look)).map_or(now, rgb);
            if let Some(c) = own_color(ui, "couleur-personnalisee", own, start) {
                color = Some(packed([c.r(), c.g(), c.b()]));
            }
        });
        ui.add_space(6.0);
        if color.is_some() {
            let to = Dressed {
                color,
                ..self.fitted()
            };
            self.try_on(ui, Part::Color, to);
        }
        self.ui_wardrobe(ui);
        if self.view.as_ref().is_some_and(|v| v.looks.is_none()) {
            ui.label(
                RichText::new(tr(
                    "Ce serveur ne montre pas encore les apparences : il faut qu'il passe à la 0.19.",
                ))
                .color(p.dim)
                .small(),
            );
        }
        let tall = ui.min_rect().bottom() - top.y;
        ui.data_mut(|d| d.insert_temp(id, tall));
    }

    /// Ma flamme entière, mon pseudo et de quoi la valider. `tall` : la hauteur
    /// laissée à la flamme. Sans elle, la flamme est petite, à côté des boutons.
    pub(super) fn ui_flame_preview(&mut self, ui: &mut egui::Ui, tall: Option<f32>) {
        let nick = self.settings.nickname.clone();
        let look = self.fitted_look();
        let now = self.fitted();
        let fitting = self.profile.fitting.is_some();
        let ready = fitting && self.to_unlock().is_none();
        // Toujours une ligne : les boutons ne bougent pas quand on essaie.
        let state = match (fitting, ready) {
            (false, _) => tr("Ta tenue du moment"),
            (_, true) => tr("À l'essai : valide pour la porter"),
            _ => tr("À débloquer avant de valider"),
        };
        let mut empty = false;
        let mut pressed = None;
        let pad = if tall.is_some() { 14 } else { 10 };
        let frame = egui::Frame::new()
            .fill(pal().panel)
            .corner_radius(20)
            .inner_margin(egui::Margin::same(pad));
        frame.show(ui, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            let high = REACH.y + BELOW;
            let Some(tall) = tall else {
                let size = egui::vec2(2.0 * REACH.x, high) * ASIDE;
                let beside = width - size.x - ui.spacing().item_spacing.x;
                let wide = beside >= 250.0;
                ui.horizontal_top(|ui| {
                    empty = self.ui_flame_turning(ui, size, ASIDE, &nick, &look, &now.outfit);
                    ui.vertical(|ui| {
                        ui.set_width(beside);
                        if wide {
                            form::note(ui, state);
                            self.ui_fitting_row(ui, [Press::Cancel, Press::Keep], &mut pressed);
                            self.ui_fitting_row(ui, [Press::Random, Press::Strip], &mut pressed);
                        } else {
                            ui.add_space(12.0);
                            self.ui_fitting_button(ui, Press::Keep, &mut pressed);
                            self.ui_fitting_button(ui, Press::Cancel, &mut pressed);
                        }
                    });
                });
                if !wide {
                    self.ui_fitting_row(ui, [Press::Random, Press::Strip], &mut pressed);
                }
                return;
            };
            // Un outil peut passer sur les marges, pas sortir du cadre.
            let radius = ((width + 28.0) / (2.0 * REACH.x)).min(BIG).min(tall / high);
            let size = egui::vec2(width, high * radius);
            empty = self.ui_flame_turning(ui, size, radius, &nick, &look, &now.outfit);
            ui.vertical_centered(|ui| emoji::title(ui, &nick, 19.0));
            ui.vertical_centered(|ui| form::note(ui, state));
            ui.add_space(2.0);
            self.ui_fitting_row(ui, [Press::Cancel, Press::Keep], &mut pressed);
            self.ui_fitting_row(ui, [Press::Random, Press::Strip], &mut pressed);
        });
        match pressed {
            Some(Press::Keep) => self.wear_fitting(),
            Some(Press::Cancel) => {
                self.profile.fitting = None;
                self.profile.pointed = None;
                self.sparks.message = None;
            }
            Some(whole) => {
                let mut to = now;
                if whole == Press::Random {
                    to.outfit = surprise(|slot, item| self.owns(slot, item));
                } else {
                    to.outfit.1 = stripped(&to.outfit.1);
                }
                self.profile.pointed = None;
                self.try_on(ui, Part::Whole, to);
            }
            None if empty => self.put_down(),
            None => {}
        }
    }

    /// Deux boutons de l'essai, côte à côte.
    fn ui_fitting_row(&self, ui: &mut egui::Ui, both: [Press; 2], pressed: &mut Option<Press>) {
        ui.columns(2, |halves| {
            for (half, press) in halves.iter_mut().zip(both) {
                self.ui_fitting_button(half, press, pressed);
            }
        });
    }

    fn ui_fitting_button(&self, ui: &mut egui::Ui, press: Press, pressed: &mut Option<Press>) {
        let fitting = self.profile.fitting.is_some();
        let (button, on) = match press {
            Press::Cancel => (form::Btn::plain(tr("Annuler")), fitting),
            Press::Keep => (
                form::Btn::main(tr("Valider")),
                fitting && self.to_unlock().is_none(),
            ),
            Press::Random => (form::Btn::plain(tr("Au hasard")), true),
            Press::Strip => {
                let skin = self.fitted().outfit.1;
                (
                    form::Btn::quiet(tr("Tout enlever")),
                    skin != stripped(&skin),
                )
            }
        };
        if button.small().wide().enabled(on).show(ui) {
            *pressed = Some(press);
        }
    }

    /// Ma flamme, qu'un clic ou un glissé fait tourner. Vrai si on a cliqué à côté.
    fn ui_flame_turning(
        &self,
        ui: &mut egui::Ui,
        size: egui::Vec2,
        radius: f32,
        nick: &str,
        look: &Look,
        outfit: &Outfit,
    ) -> bool {
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::CLICK);
        let face = Face {
            look: Some(look),
            key: &self.my_identity,
            shape: outfit.0,
            skin: &outfit.1,
        };
        // Elle vit toujours ; elle parle un moment après un choix, ou survolée.
        let time = ui.input(|i| i.time);
        let chosen: Option<f64> = ui.data(|d| d.get_temp(egui::Id::new(CHOSEN)));
        let fresh = chosen.is_some_and(|at| time - at < 3.0);
        let (mood, level) = if fresh || r.hovered() {
            (Mood::Talking, 0.6)
        } else {
            (Mood::Calm, 0.0)
        };
        let at = rect.center_top() + egui::vec2(0.0, REACH.y * radius);
        // Pour choisir le tatouage du dos, elle se retourne.
        let back = ui
            .data(|d| d.get_temp(egui::Id::new(TURNED)))
            .unwrap_or(false);
        // Autour d'elle, un clic repose ce qu'on essaie.
        let body = egui::Rect::from_min_max(
            at - egui::vec2(1.25, 1.6) * radius,
            at + egui::vec2(1.25, 1.15) * radius,
        );
        let id = egui::Id::new(TURNED).with("tour");
        let hand = ui.interact(body, id, egui::Sense::click_and_drag());
        // Où elle en était, et l'image d'alors : elle revient de face quand on
        // rouvre la page.
        let pass = ui.ctx().cumulative_pass_nr();
        let (mut turn, asked, last): (Turn, bool, u64) =
            ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let kept = pass.saturating_sub(last) < 3;
        if !kept {
            turn = Turn::default();
        }
        if back != (asked && kept) {
            turn.show(back);
        }
        turn.held(&hand, radius);
        let turning = turn.step(pace::dt(ui.ctx(), 0.05), motion::calm());
        ui.data_mut(|d| d.insert_temp(id, (turn, back, pass)));
        let (mood, level) = if hand.hovered() {
            (Mood::Talking, 0.6)
        } else {
            (mood, level)
        };
        let moment = Now {
            t: pace::clock(ui.ctx()),
            level,
            pose: Pose::of(mood),
            gum: Gum::follow(ui.ctx(), id, mood),
            ..Default::default()
        };
        let solid = self.settings.shows_solid().then_some(&self.lobby);
        let gaze = Gaze::default();
        turn.paint(ui, solid, (at, radius), (nick, face), mood, moment, gaze);
        let every = if turning { pace::LIVELY } else { pace::REST };
        pace::animate(ui.ctx(), every);
        let tip = tr("Clique ou glisse pour la faire tourner");
        hand.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
        if !hand.dragged() {
            hand.on_hover_text(tip);
        }
        r.clicked()
    }

    /// Mon apparence a changé : elle part une fois le choix posé.
    fn look_chosen(&mut self) {
        self.settings.look_set = true;
        self.profile.look_changed = Some(Instant::now());
        self.sparks_did(Deed::Quest(Quest::Dress));
    }

    /// Ce que je porte, tel que les autres le voient.
    pub(super) fn worn(&self) -> Dressed {
        Dressed {
            color: chosen(Some(&self.settings.look)),
            outfit: (self.settings.shape, self.settings.skin.clone()),
        }
    }

    /// Ce que montre l'atelier : l'essai en cours, ou ce que je porte.
    pub(super) fn fitted(&self) -> Dressed {
        let fitting = self.profile.fitting.as_ref();
        fitting.map_or_else(|| self.worn(), |f| f.now.clone())
    }

    /// Mon apparence, avec la couleur à l'essai.
    fn fitted_look(&self) -> Look {
        let mut look = self.settings.look.clone();
        if let Some(fitting) = &self.profile.fitting {
            look.badge = fitting.now.color;
            // Les versions d'avant la 0.23 lisent encore la couleur du pseudo.
            look.name = look.badge;
        }
        look
    }

    /// Essaie sans rien porter : les autres ne voient pas de différence.
    fn try_on(&mut self, ui: &egui::Ui, part: Part, to: Dressed) {
        if to == self.fitted() {
            return;
        }
        let time = ui.input(|i| i.time);
        ui.data_mut(|d| d.insert_temp(egui::Id::new(CHOSEN), time));
        self.undo_forget();
        let next = Fitting::next(self.profile.fitting.as_ref(), &self.worn(), part, to);
        self.profile.fitting = next;
    }

    /// Un clic dans le vide : enlève ce que j'essaie en ce moment.
    fn put_down(&mut self) {
        self.profile.pointed = None;
        if let Some(fitting) = self.profile.fitting.take() {
            self.profile.fitting = fitting.put_down(&self.worn());
            self.sparks.message = None;
        }
    }

    /// Les objets de l'essai qui ne sont pas à moi.
    fn lacking(&self) -> Vec<(usize, u8)> {
        let Some(fitting) = &self.profile.fitting else {
            return Vec::new();
        };
        let locked = |slot, n| self.trying_price(Trying::Item(slot, n)).is_some();
        lacking(&fitting.now.outfit.1, &self.settings.skin, locked)
    }

    /// Ce qu'il me reste à débloquer pour porter l'essai.
    pub(super) fn to_unlock(&self) -> Option<Trying> {
        let fitting = self.profile.fitting.as_ref()?;
        let held = fitting.held.as_ref().map(|(part, _)| *part);
        to_unlock(&fitting.now.outfit.1, &self.lacking(), held)
    }

    /// Enlève de l'essai cet objet, ou ce pack, que je n'ai pas.
    pub(super) fn take_off(&mut self, what: Trying) {
        let held = (self.profile.fitting.as_ref()).and_then(|f| f.held.as_ref());
        let in_hand = held.is_some_and(|(part, _)| match what {
            Trying::Item(slot, n) => match *part {
                Part::Slot(place) => {
                    let now = self.fitted().outfit.1;
                    slots::family(place) == slot && item_in(&now, place) == n
                }
                _ => false,
            },
            Trying::Pack(_) => *part == Part::Pack,
        });
        if in_hand {
            self.put_down();
            return;
        }
        // Essayé plus tôt : je retrouve à sa place ce que je porte.
        let lacking = self.lacking();
        let worn = self.worn();
        if let Some(mut fitting) = self.profile.fitting.take() {
            for (slot, n) in lacking {
                if matches!(what, Trying::Pack(_)) || what == Trying::Item(slot, n) {
                    let skin = &mut fitting.now.outfit.1;
                    if slots::spots(slot).is_empty() {
                        for place in [Some(slot), slots::second(slot)].into_iter().flatten() {
                            if item_in(skin, place) == n {
                                *skin = wearing(skin, place, item_in(&worn.outfit.1, place));
                            }
                        }
                        continue;
                    }
                    *skin = slots::take_off(skin, slot, n);
                    // Ce que je porte revient s'il y a de nouveau la place.
                    for place in [Some(slot), slots::second(slot)].into_iter().flatten() {
                        let own = item_in(&worn.outfit.1, place);
                        let first = item_in(skin, slot);
                        let room = slots::second(slot).is_some_and(|p| item_in(skin, p) == 0);
                        if own != 0 && (first == 0 || room && slots::paired(slot, first, own)) {
                            *skin = slots::put_on(skin, slot, own).0;
                        }
                    }
                }
            }
            fitting.held = None;
            self.profile.fitting = fitting.put_down(&worn);
        }
        self.sparks.message = None;
    }

    /// « Valider » : l'essai devient ma tenue, pour tout le monde.
    fn wear_fitting(&mut self) {
        if self.to_unlock().is_some() {
            return;
        }
        let look = self.fitted_look();
        let Some(Fitting { now, .. }) = self.profile.fitting.take() else {
            return;
        };
        self.settings.look = look;
        self.settings.skin_set |= now.outfit.1 != self.settings.skin;
        (self.settings.shape, self.settings.skin) = now.outfit;
        self.undo_forget();
        self.look_chosen();
    }

    /// Ouvre l'atelier à la page de cette famille.
    pub(super) fn open_wardrobe(&mut self, slot: usize) {
        self.settings_open = true;
        self.settings_tab = super::prefs::PROFILE;
        self.profile.infos = false;
        if let Some(page) = page_of(slot) {
            let id = egui::Id::new(WARDROBE_PAGE);
            self.ctx.data_mut(|d| d.insert_temp(id, page));
            // L'objet qu'on vient voir ne doit pas rester caché.
            self.profile.sought = Sought::default();
        }
    }

    /// L'atelier : une page par partie de la tenue.
    fn ui_wardrobe(&mut self, ui: &mut egui::Ui) {
        let nick = self.settings.nickname.clone();
        let look = self.fitted_look();
        let key = self.my_identity.clone();
        let before = self.fitted();
        let (mut color, mut now) = (before.color, before.outfit.clone());
        let mut part = Part::Whole;
        let id = egui::Id::new(WARDROBE_PAGE);
        let mut page = ui.data(|d| d.get_temp(id)).unwrap_or(0_usize);
        // Sans vitrine, l'atelier s'ouvre sur les packs.
        let shop = self.sparks_shop().map(<[_]>::to_vec);
        if shop.is_none() && page == 0 {
            page = (PAGES.iter().position(|(page, _)| *page == Page::Packs)).unwrap_or(0);
        }
        let favorites = self.settings.favorites.clone();
        let sought = &mut self.profile.sought;
        let hint = tr("Chercher un objet");
        // Les packs et les mèches n'ont pas de rareté.
        let ranks = |page: usize, words: &[String]| {
            let ranked = |page| matches!(page, Page::Slot(_) | Page::Favorites | Page::All);
            !words.is_empty() || PAGES.get(page).is_some_and(|(page, _)| ranked(*page))
        };
        // La vitrine et mes tenues se montrent toujours en entier.
        let sorted = |page: usize, words: &[String]| {
            let whole = |page| matches!(page, Page::Shop | Page::Outfits);
            !words.is_empty() || PAGES.get(page).is_some_and(|(page, _)| !whole(*page))
        };
        let mut words = Vec::new();
        ui.horizontal_top(|ui| {
            let room = ui.available_width() - RARITIES - ui.spacing().item_spacing.x;
            let field = ui.scope(|ui| {
                ui.set_max_width(room.max(120.0));
                emoji::search_field(ui, &mut sought.query, hint)
            });
            let field = field.inner;
            field.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, hint));
            // Échap vide d'abord la recherche ; les réglages se ferment au suivant.
            if field.lost_focus()
                && !sought.query.is_empty()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                sought.query.clear();
            }
            words = finder::wanted(&sought.query);
            rarities(ui, &mut sought.rarity, ranks(page, &words));
        });
        ui.add_space(2.0);
        ui.add_enabled_ui(sorted(page, &words), |ui| {
            let choices = [
                (None, tr("Tous")),
                (Some(true), tr("Possédés")),
                (Some(false), tr("Non possédés")),
            ];
            form::segments(ui, &mut sought.owned, &choices);
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (i, (kind, name)) in PAGES.iter().enumerate() {
                if *kind == Page::Shop && shop.is_none() {
                    continue;
                }
                let label = tr(name);
                let tab = if i == page && words.is_empty() {
                    form::Btn::main(label)
                } else {
                    form::Btn::plain(label)
                };
                if tab.small().show(ui) {
                    page = i;
                    ui.data_mut(|d| d.insert_temp(id, i));
                    // Ouvrir une famille quitte la recherche.
                    sought.query.clear();
                    words.clear();
                }
            }
        });
        ui.add_space(4.0);
        let page = page.min(PAGES.len() - 1);
        let searching = !words.is_empty();
        let ranked = ranks(page, &words);
        let starred = !searching && PAGES[page].0 == Page::Favorites;
        let everywhere = searching || starred || PAGES[page].0 == Page::All;
        let sieve = Sieve {
            owned: sought.owned.filter(|_| sorted(page, &words)),
            words,
            rarity: sought.rarity.filter(|_| ranked),
            favorites: starred,
            everywhere,
        };
        let shown = if everywhere {
            0..PAGES.len()
        } else {
            page..page + 1
        };
        let mut found = false;
        let (shape, face) = zogmate_proto::split_shape(now.0);
        // La silhouette se choisit avec mon visage, le visage avec ma silhouette.
        let mine = Form::new(&key, now.0).face();
        let own = if shape == 0 {
            Form::natural(&key)
        } else {
            shape
        };
        let join = zogmate_proto::join_shape;
        let skin = now.1.clone();
        let me = Model {
            nick: &nick,
            look: &look,
            key: &key,
            coin: self.coin(),
            favorites: &favorites,
            flipped: Cell::new(None),
            back: Cell::new(false),
        };
        for (kind, family) in PAGES[shown].iter().copied() {
            // Ce qui correspond, sous le nom de sa famille quand on cherche partout.
            let mut titled = false;
            let mut sift =
                |ui: &mut egui::Ui, mut choices: Vec<Choice>, item: &dyn Fn(u8) -> Option<Item>| {
                    if sieve.favorites {
                        choices.retain(|(n, ..)| item(*n).is_some_and(|i| favorites.contains(&i)));
                    }
                    if sieve.on() {
                        choices.retain(|choice| sieve.keeps(family, choice));
                    }
                    if everywhere && !titled && !choices.is_empty() {
                        titled = true;
                        if found {
                            ui.add_space(6.0);
                        }
                        ui.label(theme::bold(tr(family), 15.0));
                    }
                    found |= !choices.is_empty();
                    choices
                };
            match kind {
                // Chercher les trouve déjà dans leur famille.
                Page::Shop | Page::Outfits | Page::Favorites if everywhere => {}
                Page::Favorites | Page::All => {}
                Page::Outfits => {
                    found = true;
                    if let Some(kept) = self.ui_outfits(ui, &me) {
                        (color, now) = (kept.color, kept.outfit);
                        self.profile.pointed = None;
                    }
                }
                Page::Shop => {
                    let off = zogmate_registre::rules::SHOP_DISCOUNT;
                    let day = zogmate_registre::rules::DAY;
                    let left = day - zogmate_registre::now() % day;
                    let said = tf!(
                        "{} % moins cher aujourd'hui, pour tout le monde. Nouveaux objets dans {}.",
                        off,
                        super::profile::duration(left)
                    );
                    ui.label(theme::bold(tr("Vitrine du jour"), 15.0));
                    form::note(ui, &said);
                    ui.add_space(4.0);
                    let shown = shop.iter().flatten();
                    let shown = shown.map(|((slot, n), _)| (usize::from(*slot), *n));
                    let shown: Vec<(usize, u8)> = shown.collect();
                    let wishes = self.wishes(&self.my_identity);
                    // Un visage d'avant se défait en éléments dès qu'on en touche un.
                    let dress = |(slot, n): (usize, u8)| {
                        let facial = matches!(slot, slots::EYES | slots::MOUTH | slots::TRIM);
                        let (shape, skin) = if facial {
                            separated(mine, &now)
                        } else {
                            now.clone()
                        };
                        (shape, slots::put_on(&skin, slot, n).0)
                    };
                    let row = |ui: &mut egui::Ui, salt: &str, items: &[(usize, u8)]| {
                        let choices = (1..).zip(items).map(|(i, (slot, n))| {
                            let price = self.trying_price(Trying::Item(*slot, *n));
                            let name = skin::item_name(*slot, *n);
                            (i, name, slots::level(*slot, *n), price)
                        });
                        // Plusieurs peuvent être à l'essai : d'abord le dernier cliqué.
                        let worn = |(s, n): &&(usize, u8)| slots::wears(&now.1, *s, *n);
                        let last = |(s, n): &&(usize, u8)| {
                            self.profile.pointed == Some(Trying::Item(*s, *n))
                        };
                        let chosen = items.iter().filter(worn).find(last);
                        let chosen = chosen.or_else(|| items.iter().find(worn));
                        let on = items.iter().position(|i| Some(i) == chosen);
                        let on = on.map_or(0, |i| i as u8 + 1);
                        let make = |i: u8| dress(items[usize::from(i) - 1]);
                        let item = |i: u8| {
                            let (slot, n) = items[usize::from(i) - 1];
                            Some((slot as u8, n))
                        };
                        let picked = ui.push_id(salt, |ui| {
                            pick_flame(ui, &me, choices, |i| i == on, make, item)
                        });
                        picked.inner.map(|i| items[usize::from(i) - 1])
                    };
                    let mut picked = row(ui, "vitrine", &shown);
                    ui.add_space(8.0);
                    ui.label(theme::bold(tr("Ta liste d'envies"), 15.0));
                    if wishes.is_empty() {
                        form::note(
                            ui,
                            tr(
                                "Clique sur un objet qui te plaît, puis sur « Ajouter à ma liste d'envies ». Les personnes de ton serveur la voient sur ton profil.",
                            ),
                        );
                    } else {
                        picked = row(ui, "envies", &wishes).or(picked);
                    }
                    if let Some((slot, n)) = picked {
                        now = dress((slot, n));
                        let second = slots::second(slot).filter(|p| item_in(&now.1, *p) == n);
                        part = Part::Slot(second.unwrap_or(slot));
                    }
                    found = true;
                }
                Page::Packs => {
                    if !everywhere {
                        let off = zogmate_registre::rules::PACK_DISCOUNT;
                        let said = tf!(
                            "Une tenue entière, {} % moins chère que ses objets un par un. Ta silhouette ne change pas.",
                            off
                        );
                        form::note(ui, &said);
                        ui.add_space(4.0);
                    }
                    // Un pack essayé après un autre ne garde rien du premier.
                    let held = (self.profile.fitting.as_ref()).and_then(|f| f.held.as_ref());
                    let base = match held {
                        Some((Part::Pack, before)) => before.outfit.1.clone(),
                        _ => skin.clone(),
                    };
                    let worn = |n| wearing_pack(&base, n);
                    let packs = (1..).zip(slots::packs());
                    let packs = packs.map(|(n, (name, _))| {
                        let price = self.pack_price(n).map(Cost::Sparks);
                        (n, name.as_str(), None, price)
                    });
                    let item = |n| Some((closet::PACK, n));
                    let packs = sift(ui, packs.collect(), &item);
                    let on = (1..)
                        .zip(slots::packs())
                        .find(|(n, _)| worn(*n) == skin)
                        .map_or(0, |(n, _)| n);
                    let make = |n| (now.0, worn(n));
                    if let Some(n) = pick_flame(ui, &me, packs.into_iter(), |n| n == on, make, item)
                    {
                        part = Part::Pack;
                        now.1 = worn(n);
                    }
                }
                Page::Locks => {
                    if !everywhere {
                        ui.label(theme::bold(tr("Forme"), 15.0));
                    }
                    // Les coupes viennent à la suite des silhouettes : elles les remplacent.
                    let shapes = zogmate_proto::SHAPES;
                    let all = (1..=shapes).map(|n| (n, flame::shape_name(n), None, None));
                    let cuts = (1..=slots::count(slots::CUT))
                        .map(|n| (shapes + n, skin::item_name(slots::CUT, n), None, None));
                    let worn = match skin.get(slots::CUT) {
                        None | Some(0) => own,
                        Some(cut) => shapes + cut,
                    };
                    let made = |n: u8, face| match n.checked_sub(shapes) {
                        None | Some(0) => (join(n, face), wearing(&skin, slots::CUT, 0)),
                        Some(cut) => (now.0, wearing(&skin, slots::CUT, cut)),
                    };
                    let make = |n| made(n, mine);
                    let item = |n: u8| match n.checked_sub(shapes) {
                        None | Some(0) => Some((closet::SHAPE, n)),
                        Some(cut) => Some((slots::CUT as u8, cut)),
                    };
                    let all = sift(ui, all.chain(cuts).collect(), &item);
                    if let Some(n) = pick_flame(ui, &me, all.into_iter(), |n| n == worn, make, item)
                    {
                        part = Part::Shape;
                        now = made(n, face);
                    }
                    if !everywhere {
                        ui.add_space(6.0);
                        ui.label(theme::bold(tr("Nombre"), 15.0));
                    }
                    let slot = slots::LOCKS;
                    let worn = skin.get(slot).copied().unwrap_or(0);
                    let all = (0..=slots::count(slot)).map(|n| {
                        let name = if n == 0 {
                            nothing(slot)
                        } else {
                            skin::item_name(slot, n)
                        };
                        (n, name, None, None)
                    });
                    let item = |n| (n != 0).then_some((slot as u8, n));
                    let all = sift(ui, all.collect(), &item);
                    let make = |n| (now.0, wearing(&skin, slot, n));
                    if let Some(n) = pick_flame(ui, &me, all.into_iter(), |n| n == worn, make, item)
                    {
                        part = Part::Slot(slot);
                        now.1 = wearing(&skin, slot, n);
                    }
                }
                Page::Slot(slot) => {
                    if !everywhere
                        && slot == slots::BEARD
                        && let Some(dyed) = beard_colors(ui, &skin)
                    {
                        part = Part::BeardColor;
                        now.1 = dyed;
                    }
                    if !everywhere && slot == slots::MATTER {
                        form::note(
                            ui,
                            tr(
                                "Une matière remplace la couleur de ta flamme : la changer n'a plus d'effet sur elle. Cette couleur reste celle de ton pseudo et de la bannière de ton profil.",
                            ),
                        );
                        ui.add_space(4.0);
                    }
                    // Un visage d'avant se défait en éléments dès qu'on en touche un.
                    let facial = matches!(slot, slots::EYES | slots::MOUTH | slots::TRIM);
                    let (shape, skin) = if facial {
                        separated(mine, &now)
                    } else {
                        now.clone()
                    };
                    // Un tatouage se choisit pour le visage ou pour le dos.
                    let mut place = slot;
                    if !everywhere && slot == slots::TATTOO {
                        let id = egui::Id::new(TATTOO_BACK);
                        let mut back = ui.data(|d| d.get_temp(id)).unwrap_or(false);
                        form::note(
                            ui,
                            tr(
                                "Tu peux porter deux tatouages, un sur le visage et un dans le dos. Choisis d'abord l'endroit.",
                            ),
                        );
                        ui.add_space(4.0);
                        let sides = [(false, tr("Visage")), (true, tr("Dos"))];
                        form::segments(ui, &mut back, &sides);
                        ui.add_space(6.0);
                        ui.data_mut(|d| d.insert_temp(id, back));
                        if back {
                            place = slots::TATTOO_BACK;
                        }
                        me.back.set(back);
                    }
                    let worn = item_in(&skin, place);
                    let items = (1..=slots::count(slot)).filter(|n| slots::offered(slot, *n));
                    let price = |n| self.trying_price(Trying::Item(slot, n));
                    // Du plus commun au plus rare.
                    let mut items: Vec<u8> = items.collect();
                    items.sort_by_key(|n| slots::level(slot, *n));
                    let items = (items.into_iter())
                        .map(|n| (n, skin::item_name(slot, n), slots::level(slot, n), price(n)));
                    // Deux parures, deux outils : un clic met l'objet, un autre l'enlève.
                    if !slots::spots(slot).is_empty() {
                        let item = |n| Some((slot as u8, n));
                        let items = sift(ui, items.collect(), &item);
                        let gone = (!everywhere).then(|| worn_row(ui, slot, &skin)).flatten();
                        let mut picked = gone;
                        let make = |n| (shape, slots::put_on(&skin, slot, n).0);
                        let on = |n| slots::wears(&skin, slot, n);
                        // Rangés par endroit ; ceux qui se portent seuls, à la fin.
                        let ends = slots::spots(slot).len() as u8;
                        let shelves = match everywhere {
                            true => vec![None],
                            false => (1..=ends).chain([0]).map(Some).collect(),
                        };
                        for shelf in shelves {
                            let here =
                                |c: &&Choice| shelf.is_none_or(|s| slots::spot(slot, c.0) == s);
                            let here: Vec<Choice> = items.iter().filter(here).copied().collect();
                            if let Some(spot) = shelf.filter(|_| !here.is_empty()) {
                                let spots = slots::spots(slot);
                                let title = usize::from(spot).checked_sub(1).map(|at| &*spots[at]);
                                let title = title.unwrap_or(doubles(slot).alone);
                                ui.add_space(4.0);
                                ui.label(theme::bold(tr(title), 15.0));
                            }
                            let here = here.into_iter();
                            let row = ui.push_id(("endroit", shelf), |ui| {
                                pick_flame(ui, &me, here, on, make, item)
                            });
                            picked = picked.or(row.inner);
                        }
                        if let Some(n) = picked {
                            if on(n) {
                                part = Part::Whole;
                                self.profile.pointed = None;
                                now = (shape, slots::take_off(&skin, slot, n));
                            } else {
                                let (skin, place) = slots::put_on(&skin, slot, n);
                                part = Part::Slot(place);
                                now = (shape, skin);
                            }
                        }
                        continue;
                    }
                    // Une flamme a toujours des yeux et une bouche.
                    let none = (!sieve.narrow() && !matches!(slot, slots::EYES | slots::MOUTH))
                        .then(|| (0, nothing(slot), Some(u8::MAX), None));
                    let all = none.into_iter().chain(items);
                    let item = |n| (n != 0).then_some((slot as u8, n));
                    let all = sift(ui, all.collect(), &item);
                    let make = |n| {
                        let mut skin = wearing(&skin, place, n);
                        if place == slots::TATTOO_BACK {
                            // Des ailes et des outils cacheraient les tatouages à choisir.
                            for over in [slots::TRIM, slots::TRIM_2, slots::TOOL, slots::TOOL_2] {
                                skin = wearing(&skin, over, 0);
                            }
                        }
                        (shape, skin)
                    };
                    let on = |n| n == worn;
                    if let Some(n) = pick_flame(ui, &me, all.into_iter(), on, make, item) {
                        part = Part::Slot(place);
                        now = (shape, wearing(&skin, place, n));
                    }
                    me.back.set(false);
                }
            }
        }
        if starred && favorites.is_empty() {
            form::note(
                ui,
                tr(
                    "Pas encore de favori. Passe la souris sur un objet, puis clique sur son cœur : il se rangera ici.",
                ),
            );
        } else if !found {
            form::note(
                ui,
                tr("Aucun objet trouvé. Essaie un autre mot ou un autre filtre."),
            );
        }
        let flipped = me.flipped.get();
        // Ma flamme en grand se retourne tant qu'on choisit le tatouage du dos.
        let tattoo = !everywhere && PAGES[page].0 == Page::Slot(slots::TATTOO);
        ui.data_mut(|d| {
            let back = tattoo && d.get_temp(egui::Id::new(TATTOO_BACK)).unwrap_or(false);
            d.insert_temp(egui::Id::new(TURNED), back);
        });
        let old =
            (self.view.as_ref()).is_some_and(|v| v.has_skins && v.protocol < slots::SECONDS_SINCE);
        if old && now.1.len() > slots::SLOTS.len() {
            form::note(
                ui,
                tr("Ce serveur est trop ancien : les autres n'y voient pas tes seconds objets."),
            );
        }
        if self.view.as_ref().is_some_and(|v| !v.has_skins) && !now.1.is_empty() {
            form::note(
                ui,
                tr("Ce serveur est trop ancien pour montrer ta tenue aux autres."),
            );
        }
        match part {
            Part::Slot(place) => {
                let n = item_in(&now.1, place);
                let item = Trying::Item(slots::family(place), n);
                self.profile.pointed = (n != 0).then_some(item);
            }
            Part::Pack => {
                let packs = (1..).take(slots::packs().len());
                let mut packs = packs.filter(|n| wearing_pack(&now.1, *n) == now.1);
                self.profile.pointed = packs.next().map(Trying::Pack);
            }
            _ => {}
        }
        // Sans clic, rien n'a changé.
        let to = Dressed { color, outfit: now };
        if to != before {
            self.try_on(ui, part, to);
        }
        if let Some(item) = flipped {
            closet::flip(&mut self.settings.favorites, item);
            self.settings.save();
        }
    }

    /// Enregistre et envoie mon apparence une fois le choix posé.
    pub(super) fn look_tick(&mut self, ctx: &egui::Context) {
        let Some(at) = self.profile.look_changed else {
            return;
        };
        if at.elapsed() < Duration::from_millis(600) {
            ctx.request_repaint_after(Duration::from_millis(650));
            return;
        }
        self.profile.look_changed = None;
        self.settings.save();
        self.send_look();
    }

    /// Donne mon apparence au serveur courant, s'il ne l'a pas déjà.
    pub(super) fn send_look(&mut self) {
        if self.view.as_ref().is_none_or(|v| v.looks.is_none()) {
            return;
        }
        let shape = self.view.as_ref().and_then(|v| {
            let known = v.shapes.get(&self.my_identity).copied().unwrap_or(0);
            // Un serveur d'avant refuserait le visage : il reçoit la silhouette.
            let shape = if v.has_faces {
                self.settings.shape
            } else {
                zogmate_proto::split_shape(self.settings.shape).0
            };
            (v.places.is_some() && shape != 0 && known != shape).then_some(shape)
        });
        if let Some(shape) = shape {
            self.send(ClientMsg::SetShape(shape));
        }
        // Un serveur d'avant refuserait les seconds objets.
        let protocol = self.view.as_ref().map_or(0, |v| v.protocol);
        let skin = &slots::for_protocol(&self.settings.skin, protocol);
        // Une tenue jamais choisie ici n'efface pas celle d'un autre appareil.
        let known = self.view.as_ref().filter(|v| v.has_skins);
        let known = known.map(|v| v.sent_skins.get(&self.my_identity));
        if known.is_some_and(|k| k.map_or(&[][..], Vec::as_slice) != skin) && self.settings.skin_set
        {
            self.send(ClientMsg::SetSkin(skin.clone()));
        }
        let Some(looks) = self.view.as_ref().and_then(|v| v.looks.as_ref()) else {
            return;
        };
        let mine = &self.settings.look;
        let color = chosen(Some(mine));
        let known = looks.get(&self.my_identity);
        let same = known.map_or(mine.is_empty(), |k| {
            (k.name, k.badge, &k.mark) == (color, color, &mine.mark)
        });
        if self.settings.look_set && !same {
            self.send(ClientMsg::SetLook {
                name: color,
                badge: color,
                mark: mine.mark.clone(),
            });
        }
    }

    /// Personnes dont je bloque les pokes ou les chuchotements.
    pub(super) fn ui_blocked(&mut self, ui: &mut egui::Ui) {
        let mut free = None;
        form::group(ui, tr("Personnes bloquées"), |ui| {
            for (identity, b) in &self.settings.blocked {
                let what = [
                    (b.pokes, tr("Pokes")),
                    (b.whispers, tr("Chuchotements")),
                    (b.tosses, tr("Objets lancés")),
                ];
                let what: Vec<_> = what.iter().filter(|w| w.0).map(|w| w.1).collect();
                let what = what.join(", ");
                let hint = format!("#{} · {what}", zogmate_proto::tag_of(identity));
                form::row(ui, &b.name, &hint, 150.0, |ui| {
                    let b = egui::Button::new(tr("Débloquer"));
                    if tinted(ui, true, pal().raised, b).clicked() {
                        free = Some(identity.clone());
                    }
                });
            }
            if self.settings.blocked.is_empty() {
                form::note(
                    ui,
                    tr(
                        "Personne. Un clic droit sur quelqu'un permet de bloquer ses pokes, ses chuchotements ou les objets qu'il lance.",
                    ),
                );
            }
        });
        if let Some(identity) = free {
            self.block(&identity, "", Blocks::default());
        }
    }

    /// Retient ce que je bloque de quelqu'un ; plus rien : le débloque.
    pub(super) fn block(&mut self, identity: &str, name: &str, what: Blocks) {
        if what.any() {
            let b = super::settings::Blocked {
                name: name.into(),
                pokes: what.pokes,
                whispers: what.whispers,
                tosses: what.tosses,
            };
            self.settings.blocked.insert(identity.into(), b);
        } else {
            self.settings.blocked.remove(identity);
        }
        self.settings.save();
        let here = self.view.iter().flat_map(|v| v.clients.values());
        for c in here.filter(|c| c.identity == identity) {
            self.controls.set_blocked(c.id, what);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dressed(skin: &[(usize, u8)]) -> Dressed {
        let skin = (skin.iter()).fold(Vec::new(), |s, (slot, n)| wearing(&s, *slot, *n));
        Dressed {
            color: None,
            outfit: (1, skin),
        }
    }

    /// Aucun nom de l'atelier n'est coupé, dans aucune langue.
    #[test]
    fn every_name_is_shown_whole() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let items = (0..slots::SLOTS.len())
            .flat_map(|slot| (1..=slots::count(slot)).map(move |n| skin::item_name(slot, n)));
        let packs = slots::packs().iter().map(|(name, _)| name.as_str());
        let shapes = (1..=zogmate_proto::SHAPES).map(flame::shape_name);
        let names: Vec<_> = items.chain(packs).chain(shapes).collect();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for name in &names {
                    for said in [*name, super::super::i18n::english_for_tests(name)] {
                        let text = caption(ui, said, egui::Color32::WHITE, CASE - 6.0);
                        assert!(!text.elided, "{said}");
                    }
                }
            });
        });
    }

    /// Une flamme au repos est une image, et celle de l'overlay n'est pas celle de
    /// la fenêtre : chacun peint la sienne.
    #[test]
    fn a_still_flame_is_painted_with_its_own_pictures() {
        let show = |ctx: &egui::Context| {
            let mut out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let face = Face {
                        look: None,
                        key: "a",
                        shape: 1,
                        skin: &[],
                    };
                    paint_flame(
                        ui,
                        Pos2::new(60.0, 60.0),
                        28.0,
                        "Ada",
                        face,
                        Mood::Calm,
                        0.0,
                    );
                });
            });
            let given = std::mem::take(&mut out.textures_delta.set);
            let given: Vec<_> = given.into_iter().map(|(id, _)| id).collect();
            let shapes = ctx.tessellate(out.shapes, 1.0);
            let used = shapes.into_iter().filter_map(|s| match s.primitive {
                egui::epaint::Primitive::Mesh(m) => Some(m.texture_id),
                _ => None,
            });
            let own = used.filter(|id| *id != egui::TextureId::default());
            (given, own.collect::<Vec<_>>())
        };
        let window = egui::Context::default();
        let overlay = egui::Context::default();
        for ctx in [&window, &overlay, &window] {
            let (given, used) = show(ctx);
            assert!(!used.is_empty() && used.iter().all(|id| given.contains(id)));
        }
        // Une fois peinte, elle ne l'est plus.
        let (given, used) = show(&window);
        assert!(!used.is_empty() && given.is_empty());
    }

    /// Le vide enlève ce que j'essaie, et garde ce que j'avais essayé avant.
    #[test]
    fn the_void_only_takes_off_what_is_held() {
        let (hat, glasses) = (Part::Slot(slots::HEAD), Part::Slot(slots::GLASSES));
        let worn = dressed(&[]);
        let hatted = dressed(&[(slots::HEAD, 2)]);
        let on = |f: Option<Fitting>, part, to: &Dressed| {
            Fitting::next(f.as_ref(), &worn, part, to.clone())
        };
        let f = on(None, hat, &dressed(&[(slots::HEAD, 1)]));
        let f = on(f, hat, &hatted);
        // Deux chapeaux de suite : le vide n'en remet aucun.
        assert!(f.clone().and_then(|f| f.put_down(&worn)).is_none());
        let both = dressed(&[(slots::HEAD, 2), (slots::GLASSES, 1)]);
        let f = on(f, glasses, &both).and_then(|f| f.put_down(&worn));
        assert_eq!(f.as_ref().map(|f| &f.now), Some(&hatted));
        // Plus rien en main : un autre clic dans le vide ne défait rien.
        let f = f.and_then(|f| f.put_down(&worn));
        assert_eq!(f.as_ref().map(|f| &f.now), Some(&hatted));
        // Revenu à ce que je porte : plus rien à valider.
        assert!(on(f, hat, &worn).is_none());
    }

    /// Un objet qui n'est pas à moi bloque « Valider », sauf si je le porte déjà.
    #[test]
    fn what_is_not_mine_must_be_unlocked() {
        let skin = dressed(&[(slots::HEAD, 2), (slots::GLASSES, 3)]).outfit.1;
        let locked = |_, _| true;
        let all = lacking(&skin, &[], locked);
        assert_eq!(all, [(slots::GLASSES, 3), (slots::HEAD, 2)]);
        assert!(lacking(&skin, &[], |_, _| false).is_empty());
        assert!(lacking(&skin, &skin, locked).is_empty());
        // L'objet en main passe devant.
        let held = Some(Part::Slot(slots::HEAD));
        assert_eq!(
            to_unlock(&skin, &all, held),
            Some(Trying::Item(slots::HEAD, 2))
        );
        assert_eq!(to_unlock(&skin, &[], held), None);
    }

    /// Un second objet se débloque comme le premier, et le même tatouage devant et
    /// derrière une seule fois.
    #[test]
    fn second_items_must_be_unlocked_too() {
        let (sword, shield) = (9, 26);
        let armed = dressed(&[(slots::TOOL, sword), (slots::TOOL_2, shield)])
            .outfit
            .1;
        let all = lacking(&armed, &[], |_, _| true);
        assert_eq!(all, [(slots::TOOL, sword), (slots::TOOL, shield)]);
        let held = Some(Part::Slot(slots::TOOL_2));
        let first = Some(Trying::Item(slots::TOOL, shield));
        assert_eq!(to_unlock(&armed, &all, held), first);
        // Changer de main un outil que je porte ne coûte rien.
        let worn = dressed(&[(slots::TOOL, shield)]).outfit.1;
        assert_eq!(lacking(&armed, &worn, |_, _| true), [(slots::TOOL, sword)]);
        let inked = dressed(&[(slots::TATTOO, 9), (slots::TATTOO_BACK, 9)])
            .outfit
            .1;
        assert_eq!(lacking(&inked, &[], |_, _| true), [(slots::TATTOO, 9)]);
    }

    /// Un pack porté en entier s'achète comme un pack, moins cher.
    #[test]
    fn a_whole_pack_is_unlocked_as_a_pack() {
        for (n, _) in (1..).zip(slots::packs()) {
            let skin = wearing_pack(&[], n);
            let all = lacking(&skin, &[], |_, _| true);
            let first = to_unlock(&skin, &all, Some(Part::Pack));
            assert_eq!(first, Some(Trying::Pack(n)));
        }
    }

    fn sieve(words: Vec<String>, rarity: Option<u8>, owned: Option<bool>) -> Sieve {
        Sieve {
            words,
            rarity,
            owned,
            favorites: false,
            everywhere: false,
        }
    }

    /// « Possédés » garde ce qui n'a plus de prix, « Non possédés » tout le reste, ce
    /// qui se gagne compris. « Rien » reste avec ce que je possède.
    #[test]
    fn items_are_sorted_by_who_owns_them() {
        let kept = |owned, price| {
            let choice = (1, "Cravate", Some(2), price);
            sieve(vec![], None, owned).keeps("Parure", &choice)
        };
        for price in [None, Some(Cost::Sparks(100)), Some(Cost::Season)] {
            assert!(kept(None, price));
            assert_eq!(kept(Some(true), price), price.is_none());
            assert_eq!(kept(Some(false), price), price.is_some());
        }
        assert!(!sieve(vec![], None, None).on());
        assert!(!sieve(vec![], None, Some(true)).narrow());
        assert!(sieve(vec![], None, Some(false)).narrow());
        // Dans « Tout », « Rien » ne se répète pas à chaque famille.
        let all = Sieve {
            everywhere: true,
            ..sieve(vec![], None, Some(true))
        };
        assert!(all.narrow());
    }

    /// Un objet se trouve par son nom, sa famille ou sa rareté, avec ou sans accents.
    #[test]
    fn items_are_found_by_name_family_or_rarity() {
        let keeps = |query: &str, rarity, slot, n| {
            let words = finder::wanted(query);
            let choice = (n, skin::item_name(slot, n), slots::level(slot, n), None);
            sieve(words, rarity, None).keeps(family_name(slot), &choice)
        };
        // « Étoiles », des yeux rares.
        let stars = |query, rarity| keeps(query, rarity, slots::EYES, 12);
        assert_eq!(slots::level(slots::EYES, 12), Some(2));
        for query in [
            "",
            "etoile",
            "ÉTOILES",
            "yeux",
            "rares",
            "yeux rares",
            "étoi yeux",
        ] {
            assert!(stars(query, None) && stars(query, Some(2)), "{query}");
            assert!(!stars(query, Some(3)), "{query}");
        }
        assert!(!stars("chapeau", None) && !stars("étoile chapeau", None));
        // Un pack n'a pas de rareté : en choisir une le cache.
        let pack = (1, "Pirate", None, None);
        let kept = |rarity| {
            let words = finder::wanted("pirate");
            sieve(words, rarity, None).keeps("Packs", &pack)
        };
        assert!(kept(None) && !kept(Some(0)));
    }

    /// Un dessin qu'on ne voit plus est oublié, celui qu'on voit reste.
    #[test]
    fn unseen_flames_are_forgotten() {
        let mut drawn = HashMap::new();
        for n in 0..300 {
            drawn.insert(n, (100.0, Art::default()));
        }
        drawn.insert(300, (105.5, Art::default()));
        tidy(&mut drawn, 103.0);
        assert_eq!(drawn.len(), 301);
        tidy(&mut drawn, 106.0);
        assert_eq!(drawn.keys().collect::<Vec<_>>(), [&300]);
        assert!(drawn.capacity() < 100, "{}", drawn.capacity());
    }

    /// Ma flamme n'est jamais coupée dans l'atelier : chaque objet tient dans le
    /// cadre, sur les silhouettes les plus hautes et les plus larges.
    #[test]
    fn every_item_fits_the_preview() {
        let check = |shape: u8, slot: usize, item: u8| {
            let mut skin = wearing(&[], slot, item);
            // Deux outils s'écartent un peu.
            if slot == slots::TOOL_2 && item != 2 {
                skin = wearing(&skin, slots::TOOL, 2);
            }
            let form = Form::new("moi", shape).dressed(&skin);
            for step in 0..8 {
                let now = Now {
                    t: step as f32 * 0.73,
                    level: 0.6,
                    ..Default::default()
                };
                let flame = Flame {
                    form: &form,
                    now,
                    mood: Mood::Calm,
                    color: Color32::RED,
                    gaze: Gaze::default(),
                    back: false,
                    spin: 0.0,
                    light: None,
                };
                let mut art = Art::default();
                flame.mesh(&mut art, egui::pos2(0.0, 184.0), 400.0, 1.0);
                for v in art.vertices().filter(|v| v.color.a() > 20) {
                    let at = v.pos / 180.0;
                    let inside = at.x.abs() <= REACH.x && -at.y <= REACH.y && at.y <= BELOW;
                    let name = skin::item_name(slots::family(slot), item);
                    assert!(inside, "{name} sur la silhouette {shape} : {at:?}");
                }
            }
        };
        for shape in 1..=zogmate_proto::SHAPES {
            check(shape, slots::HEAD, 0);
        }
        for slot in 0..slots::SLOTS.len() {
            for item in 1..=slots::count(slot) {
                for shape in [1, 8, 9] {
                    check(shape, slot, item);
                    // Dans l'autre main, ou avec une autre parure.
                    if let Some(place) = slots::second(slot) {
                        check(shape, place, item);
                    }
                }
            }
        }
    }
}

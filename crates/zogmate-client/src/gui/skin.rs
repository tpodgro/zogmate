//! La tenue d'une flamme : ses yeux, sa bouche, ses accessoires, ses mèches et
//! sa matière. Mêmes règles que `skin.js` du client web. Les dessins viennent du
//! catalogue commun (`assets/accessoires.json`).

use super::carved;
use super::flame::{BASE, BITE, Extra, Eye, Gaze, LAUGH, Lock, Mood, Now, ROUND, Tint, eye};
use super::jets;
use super::theme::mix;
use super::vivid::{self, Vivid};
use eframe::egui::{Color32, Pos2, Vec2, pos2, vec2};
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, LazyLock};
use zogmate_proto::skin::{self as slots, SLOTS};

/// Une tenue : un numéro par famille, zéro sans choix. Un objet que cette version
/// ne connaît pas ne se voit pas.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Skin {
    worn: [u8; slots::PLACES],
    /// Couleur choisie pour la barbe.
    beard: Option<[u8; 3]>,
}

impl Skin {
    pub fn new(sent: &[u8]) -> Self {
        let mut own = [0; slots::PLACES];
        for (place, (to, n)) in own.iter_mut().zip(sent).enumerate() {
            *to = if *n <= slots::count(slots::family(place)) {
                *n
            } else {
                0
            };
        }
        for place in SLOTS.len()..slots::PLACES {
            let family = slots::family(place);
            if !slots::paired(family, own[family], own[place]) {
                own[place] = 0;
            }
        }
        Self {
            worn: own,
            beard: slots::beard_color(sent),
        }
    }

    /// L'objet porté à cette place : une famille, ou la seconde place d'une famille.
    pub fn get(self, place: usize) -> u8 {
        self.worn[place]
    }
}

/// Des yeux dessinés à part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drawn {
    Pearl,
    Heart,
    Star,
    Sparkle,
    Spiral,
    Cat,
    Lash,
}

#[derive(Clone, Copy)]
pub enum Eyes {
    Pair(Eye, Eye),
    Drawn(Drawn),
    /// Un dessin du catalogue, par son numéro.
    Layers(u8),
}

const fn both(e: Eye) -> Eyes {
    Eyes::Pair(e, e)
}

/// Les premiers yeux, dans l'ordre du catalogue ; ses dessins viennent à la suite.
const EYES: [(&str, Eyes); 18] = [
    ("Billes", both(ROUND)),
    ("Rieurs", both(LAUGH)),
    ("Malicieux", both(eye(44.0, 0.28, 0.18, 2.0, 19.0))),
    ("Doux", both(eye(39.0, 0.0, 0.0, 0.0, 23.0))),
    ("Écarquillés", both(eye(45.0, 0.0, 0.0, 0.0, 14.0))),
    ("Blasés", both(eye(46.0, 0.37, 0.0, -5.0, 22.0))),
    ("Rêveurs", both(eye(43.0, 0.36, 0.0, 6.0, 20.0))),
    ("Grognons", both(eye(43.0, 0.30, 0.0, -11.0, 18.0))),
    ("Clin d'œil", Eyes::Pair(ROUND, LAUGH)),
    ("Perles", Eyes::Drawn(Drawn::Pearl)),
    ("Cœurs", Eyes::Drawn(Drawn::Heart)),
    ("Étoiles", Eyes::Drawn(Drawn::Star)),
    ("Pétillants", Eyes::Drawn(Drawn::Sparkle)),
    ("Spirales", Eyes::Drawn(Drawn::Spiral)),
    ("Félins", Eyes::Drawn(Drawn::Cat)),
    ("Cils", Eyes::Drawn(Drawn::Lash)),
    ("Cyclope", both(ROUND)),
    ("Gourmands", both(BITE)),
];

/// Les premières bouches : demi-largeur, sourire, travers, ouverture au repos, et le détail.
const MOUTHS: [(&str, [f32; 4], Extra); 13] = [
    ("Sourire", [36.0, 1.0, 0.0, 0.0], Extra::None),
    ("Grand rire", [40.0, 0.9, 0.0, 0.55], Extra::None),
    ("En coin", [34.0, 0.7, 1.0, 0.0], Extra::None),
    ("Petite", [15.0, 0.9, 0.0, 0.0], Extra::None),
    ("Oh !", [13.0, 0.0, 0.0, 0.5], Extra::None),
    ("Blasée", [26.0, 0.1, 0.7, 0.0], Extra::None),
    ("Langue tirée", [34.0, 0.9, 0.0, 0.0], Extra::Tongue),
    ("Crocs", [42.0, 0.8, 0.0, 0.0], Extra::Fangs),
    ("Boudeuse", [28.0, -0.8, 0.0, 0.0], Extra::None),
    ("Minou", [30.0, 0.6, 0.0, 0.0], Extra::Cat),
    ("Lapin", [36.0, 0.9, 0.0, 0.0], Extra::Rabbit),
    ("Toutes dents", [45.0, 0.9, 0.0, 0.5], Extra::Grin),
    ("Rouge à lèvres", [30.0, 0.4, 0.0, 0.0], Extra::Lips),
];

const LOCKS: [&str; 5] = [
    "Une mèche",
    "Deux mèches",
    "Trois mèches",
    "Quatre mèches",
    "Cinq mèches",
];

/// Un objet de `table`, à partir de 1.
fn pick<T>(table: &[T], item: u8) -> Option<&T> {
    table.get(usize::from(item).checked_sub(1)?)
}

pub fn eyes(skin: Skin) -> Option<Eyes> {
    let item = skin.get(slots::EYES);
    let layers = || Eyes::Layers(item - EYES.len() as u8);
    (item != 0).then(|| pick(&EYES, item).map_or_else(layers, |e| e.1))
}

/// Une bouche choisie : son trait, son détail, et son dessin du catalogue s'il y en a.
pub fn mouth(skin: Skin) -> Option<([f32; 4], Extra, u8)> {
    let item = skin.get(slots::MOUTH);
    if let Some((_, base, extra)) = pick(&MOUTHS, item) {
        return Some((*base, *extra, 0));
    }
    let drawn = item.checked_sub(MOUTHS.len() as u8)?;
    let (base, extra) = pick(&WARDROBE.mouths, drawn)?;
    Some((*base, *extra, drawn))
}

/// Nom d'un objet.
pub fn item_name(slot: usize, item: u8) -> &'static str {
    let later = |old: usize| {
        let item = item.checked_sub(old as u8)?;
        wardrobe(slot, item).map(|i| i.name.as_str())
    };
    let name = match slot {
        slots::EYES => pick(&EYES, item).map_or_else(|| later(EYES.len()), |e| Some(e.0)),
        slots::MOUTH => pick(&MOUTHS, item).map_or_else(|| later(MOUTHS.len()), |m| Some(m.0)),
        slots::LOCKS => pick(&LOCKS, item).copied(),
        slots::CUT => pick(&WARDROBE.cuts, item).map(|c| c.0.as_str()),
        _ => later(0),
    };
    name.unwrap_or_default()
}

/// Une matière : couleur du corps, des pointes puis du pied, avec leur force.
type Tints = (String, f32, String, f32, String, f32);

fn matter(skin: Skin) -> Option<&'static [(Color32, f32); 3]> {
    pick(&WARDROBE.tints, skin.get(slots::MATTER))
}

/// La couleur que la matière donne au corps, avant ses pointes et son pied.
pub fn base_color(color: Color32, skin: Skin) -> Color32 {
    matter(skin).map_or(color, |[(own, k), ..]| mix(color, *own, *k))
}

/// Les couleurs des pointes et du pied, avec leur force, pour la carte graphique.
pub fn ends(skin: Skin) -> [[f32; 4]; 2] {
    let Some([_, ends, foot]) = matter(skin) else {
        return [[0.0; 4]; 2];
    };
    [ends, foot].map(|(c, k)| {
        let part = |v: u8| f32::from(v) / 255.0;
        [part(c.r()), part(c.g()), part(c.b()), *k]
    })
}

/// Ce que `flamme.glsl` taille ou fait luire lui-même : 1, une pierre ; 2, de la glace ; 3, de
/// la nacre ; 4, de l'or. Zéro : une matière simple.
pub fn gem(skin: Skin) -> u8 {
    let kind = pick(&WARDROBE.gems, skin.get(slots::MATTER));
    kind.copied().unwrap_or_default()
}

/// Les objets en vrai volume de cette famille : rien, s'il n'est que dessiné.
pub fn carved(slot: usize, item: u8) -> Option<&'static [carved::Part]> {
    WARDROBE.carved.get(&(slot, item)).map(Vec::as_slice)
}

/// Ce qui jaillit d'une bouche du catalogue : rien, pour la plupart.
pub fn jets(mouth: u8) -> &'static [jets::Jet] {
    WARDROBE.jets.get(&mouth).map_or(&[], Vec::as_slice)
}

/// Le milieu d'un chapeau qui penche, à la hauteur `y`. `row` : son haut, le pas de ses
/// mesures, puis chacune.
pub fn midline(row: &[f32], y: f32) -> f32 {
    let [top, step, all @ ..] = row else {
        return 0.0;
    };
    let k = ((y - top) / step).clamp(0.0, (all.len() as f32 - 1.001).max(0.0));
    let at = |i: usize| all.get(i).copied().unwrap_or_default();
    let i = k as usize;
    at(i) + (at(i + 1) - at(i)) * k.fract()
}

/// Couleur du corps à la hauteur `y` de son repère.
pub fn body_color(color: Color32, skin: Skin, y: f32) -> Color32 {
    let Some([_, ends, foot]) = matter(skin) else {
        return color;
    };
    let soft = |k: f32| {
        let k = k.clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    };
    let (high, low) = (soft((250.0 - y) / 210.0), soft((y - 225.0) / 125.0));
    let up = mix(base_color(color, skin), ends.0, ends.1 * high);
    mix(up, foot.0, foot.1 * low)
}

/// Une coupe remplace les mèches de la silhouette, et sa largeur.
pub fn with_cut(wide: &mut f32, locks: &mut Vec<Lock>, dips: &mut Vec<[f32; 2]>, skin: Skin) {
    if let Some((_, w, l, d)) = pick(&WARDROBE.cuts, skin.get(slots::CUT)) {
        (*wide, *locks, *dips) = (*w, l.clone(), d.clone());
    }
}

/// Un chapeau qui couvre la tête range les mèches dessous, au ras du crâne.
pub fn tuck(locks: &mut [Lock], dips: &mut [[f32; 2]], skin: Skin) {
    if !slots::covering(skin.get(slots::HEAD)) {
        return;
    }
    let skull = |x: f32| {
        let e = ((x - 199.0).abs() / 143.0).min(0.96);
        122.0 + 94.0 * (1.0 - (1.0 - e * e).sqrt())
    };
    for lock in locks {
        lock[1] = lock[1].max(skull(lock[0]));
    }
    for dip in dips {
        dip[1] = dip[1].max(skull(dip[0]) + 8.0);
    }
}

/// La même silhouette, avec le nombre de mèches voulu.
pub fn with_locks(locks: &mut Vec<Lock>, dips: &mut Vec<[f32; 2]>, skin: Skin) {
    let n = usize::from(skin.get(slots::LOCKS));
    if n == 0 || n == locks.len() || locks.is_empty() {
        return;
    }
    let lerp = |a: f32, b: f32, k: f32| a + (b - a) * k;
    // Hauteur, angle et rayon que la silhouette donne à cet endroit.
    let at = |x: f32| -> [f32; 3] {
        let out = |l: &Lock| {
            let turn = ((x - l[0]) * 0.4).clamp(-34.0, 34.0);
            [l[1] + (x - l[0]).abs() * 0.9, l[2] + turn, l[4]]
        };
        let (first, last) = (&locks[0], &locks[locks.len() - 1]);
        if x <= first[0] {
            return out(first);
        }
        match locks.windows(2).find(|w| w[1][0] > x) {
            Some(w) => {
                let (a, b) = (&w[0], &w[1]);
                let k = (x - a[0]) / (b[0] - a[0]);
                [
                    lerp(a[1], b[1], k),
                    lerp(a[2], b[2], k),
                    lerp(a[4], b[4], k),
                ]
            }
            None => out(last),
        }
    };
    let made: Vec<Lock> = if n == 1 {
        let top = locks.iter().min_by(|a, b| a[1].total_cmp(&b[1]));
        let top = top.copied().unwrap_or_default();
        let x = lerp(top[0], 199.0, 0.55);
        let y = top[1].min(20.0) - 8.0;
        vec![[x, y, top[2].clamp(-26.0, 26.0), 17.0, top[4]]]
    } else {
        let (from, to, open) = match n {
            2 => (132.0, 274.0, 26.0),
            3 => (106.0, 302.0, 22.0),
            4 => (84.0, 314.0, 21.0),
            _ => (72.0, 328.0, 21.0),
        };
        let one = |i: usize| {
            let x = lerp(from, to, i as f32 / (n - 1) as f32);
            let [y, a, r] = at(x);
            // Une sur deux est plus basse : la couronne reste vivante.
            let y = y + if i % 2 == n % 2 { 0.0 } else { 12.0 };
            [x, y.clamp(-20.0, 126.0), a.clamp(-60.0, 60.0), open, r]
        };
        (0..n).map(one).collect()
    };
    let between = |w: &[Lock]| {
        let y = (w[0][1].max(w[1][1]) + 40.0).clamp(94.0, 142.0);
        [(w[0][0] + w[1][0]) / 2.0, y]
    };
    *dips = made.windows(2).map(between).collect();
    *locks = made;
}

// --- Accessoires ---------------------------------------------------------------------

#[derive(Clone)]
struct Layer {
    /// Voir `tools/gen-accessoires.py`.
    flags: Arc<str>,
    /// Rien : la couleur de la flamme.
    color: Option<Color32>,
    alpha: f32,
    /// Épaisseur du trait ; zéro remplit la forme.
    width: f32,
    points: Vec<Pos2>,
    life: Option<Moves>,
    axis: Option<Axis>,
    /// Le milieu du petit motif dont elle fait partie.
    motif: Option<Pos2>,
    /// Ses formes se calculent à chaque image : voir [`Layer::now`].
    vivid: Option<Arc<Vivid>>,
}

/// Comment une couche tourne avec une flamme en volume : voir `TENUES` dans
/// `gen-accessoires.py`. Milieu et profondeur sont en rayons de 150.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Axis {
    /// Un objet à part entière, tenu par un point : il ne s'aplatit pas sous `least`.
    Held {
        x: f32,
        z: f32,
        least: f32,
        /// Peint derrière la flamme, où qu'il soit.
        always: bool,
        /// De combien il descend en venant vers nous.
        dip: f32,
    },
    /// Une aile ou une queue, qui part en arrière.
    Wing { back: f32, slope: f32, seen: Seen },
    /// Une cape, qui tombe autour du corps.
    Cape,
    /// Posé sur la peau.
    Skin,
    /// Comme une barbe.
    Beard,
}

/// D'où une aile est dessinée.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen {
    Everywhere,
    Behind,
    /// De face, le corps en cache la racine.
    Front,
}

impl Axis {
    fn new(d: &[f32]) -> Option<Self> {
        let at = |i: usize| d.get(i).copied().unwrap_or_default();
        Some(match *d.first()? as u8 {
            0 => Self::Held {
                x: at(1),
                z: at(2),
                least: at(3),
                always: at(4) != 0.0,
                dip: at(5),
            },
            1 => Self::Wing {
                back: at(1),
                slope: at(2),
                seen: match at(3) as u8 {
                    1 => Seen::Behind,
                    2 => Seen::Front,
                    _ => Seen::Everywhere,
                },
            },
            2 => Self::Cape,
            5 => Self::Skin,
            6 => Self::Beard,
            _ => return None,
        })
    }
}

/// Ce qui fait bouger une couche : le point autour duquel elle vit, son balancement
/// et sa vitesse, son retard, ce qu'elle gonfle, sa rotation sans fin, puis son
/// trajet (voir `vit` dans `gen-accessoires.py`).
pub type Life = [f32; 9];

/// La vie d'une couche, puis la houle qui la parcourt (son ampleur, son pas, sa vitesse, son
/// ancre et où elle est entière) et de combien elle se referme, à quelle vitesse et quand : voir
/// `onde` et `bat` dans `gen-accessoires.py`. Des zéros là où il n'y a rien.
type Moves = [f32; 20];

impl Layer {
    /// Ses points à cet instant.
    fn alive(&self, t: f32, phase: f32, level: f32) -> Vec<Pos2> {
        self.moved(&self.points, t, phase, level)
    }

    /// Où sa vie emmène ces points.
    fn moved(&self, points: &[Pos2], t: f32, phase: f32, level: f32) -> Vec<Pos2> {
        let Some(life) = self.life.filter(|_| t > 0.0) else {
            return points.to_vec();
        };
        let [px, py, swing, speed, late, swell, spin, dx, dy, ..] = life;
        let [ax, ay, kx, ky, quick, ox, oy, reach, flap, often, after] =
            std::array::from_fn(|i| life[9 + i]);
        let on = t.clamp(0.0, 1.0);
        let about = pos2(px, py);
        let wave = on * (t * speed + phase + late).sin();
        let angle = swing * wave * (1.0 + level) + spin * t;
        let (sin, cos) = angle.sin_cos();
        let (sin, cos) = (sin * (1.0 + swell * wave), cos * (1.0 + swell * wave));
        let by = vec2(dx, dy) * wave;
        // Une aile se referme et se rouvre, un poisson se retourne.
        let beat = 0.5 - 0.5 * (t * often + phase + after).sin();
        let thin = vec2(1.0 - on * flap * beat, 1.0);
        // Une houle la parcourt : ce qui est loin de son ancre bouge plus.
        let power = on * (1.0 + 0.6 * level);
        let flow = |p: Pos2| {
            let far = if reach > 0.0 {
                p.distance(pos2(ox, oy)) / reach
            } else if reach < 0.0 {
                (p.y - oy).abs() / -reach
            } else {
                1.0
            };
            let swell = (kx * p.x + ky * p.y - quick * t + phase).sin();
            vec2(ax, ay) * power * far.min(1.0) * swell
        };
        let put = |p: &Pos2| about + rotated((*p - about) * thin, (sin, cos)) + by + flow(*p);
        points.iter().map(put).collect()
    }

    /// Ses couches à cet instant : elle-même, ou ce qu'une couche vive donne à peindre.
    fn now(&self, t: f32, phase: f32, level: f32) -> Vec<Cow<'_, Self>> {
        let Some(vivid) = &self.vivid else {
            return vec![Cow::Borrowed(self)];
        };
        let time = if t > 0.0 { t + phase } else { 0.0 };
        let all = vivid.shapes(&self.points, self.has('o'), time, level);
        let layer = |(color, alpha, width, points): vivid::Shape| {
            Cow::Owned(Self {
                flags: self.flags.clone(),
                color: Some(color),
                alpha: alpha * self.alpha,
                width,
                points,
                life: self.life,
                axis: self.axis,
                motif: self.motif,
                vivid: None,
            })
        };
        all.into_iter().map(layer).collect()
    }

    /// Un éclat dort, puis jaillit : sa force, de 0 à 1.
    fn flash(&self, t: f32) -> f32 {
        let first = self.points[0];
        let wave = (t * 0.9 + first.x * 0.11 + first.y * 0.07).sin();
        t.clamp(0.0, 1.0) * wave.max(0.0).powi(16)
    }

    fn has(&self, flag: char) -> bool {
        self.flags.contains(flag)
    }
}

fn rotated(d: Vec2, (sin, cos): (f32, f32)) -> Vec2 {
    vec2(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
}

/// Un éclat grandit et tourne sur lui-même.
fn flashed(points: &[Pos2], k: f32) -> Vec<Pos2> {
    let sum = points.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2());
    let middle = (sum / points.len().max(1) as f32).to_pos2();
    let turn = (k.sin() * k, k.cos() * k);
    let put = |p: &Pos2| middle + rotated(*p - middle, turn);
    points.iter().map(put).collect()
}

struct Item {
    name: String,
    layers: Vec<Layer>,
}

/// Drapeaux, couleur, opacité, épaisseur, points, sa vie si elle bouge, comment elle
/// tourne, ce qui tient un petit motif, et ce qui la calcule à chaque image.
#[derive(Deserialize)]
struct RawLayer(
    String,
    String,
    f32,
    f32,
    Vec<f32>,
    #[serde(default)] Option<Vec<f32>>,
    #[serde(default)] Vec<f32>,
    #[serde(default)] Vec<f32>,
    #[serde(default)] Option<vivid::Raw>,
);
type RawLayers = Vec<RawLayer>;
type RawItem = (String, RawLayers);
type RawMouth = (String, [f32; 4], String, RawLayers);
/// Une coupe : son nom, la largeur du corps, ses mèches et leurs creux.
type Cut = (String, f32, Vec<Lock>, Vec<[f32; 2]>);

#[derive(Deserialize)]
struct Drawings {
    lunettes: Vec<RawItem>,
    tete: Vec<RawItem>,
    parure: Vec<RawItem>,
    outil: Vec<RawItem>,
    matiere: Vec<RawItem>,
    barbe: Vec<RawItem>,
    yeux: Vec<RawItem>,
    bouche: Vec<RawMouth>,
    tatouage: Vec<RawItem>,
    maquillage: Vec<RawItem>,
    coupe: Vec<Cut>,
    gestes: Vec<Gesture>,
    /// Les lunettes qui cachent les deux yeux, ou le gauche.
    cache: Vec<u8>,
    cache_gauche: Vec<u8>,
    /// Les barbes qui couvrent la bouche.
    cache_bouche: Vec<u8>,
    images: Vec<Sheet>,
    repos: [f32; 2],
    teintes: Vec<Tints>,
    eclats: Vec<u8>,
    milieux: Vec<Vec<f32>>,
    solides: HashMap<String, HashMap<u8, Vec<carved::Raw>>>,
    jets: HashMap<u8, Vec<jets::Raw>>,
}

/// Comment un outil bouge dans sa main : voir `GESTES` dans `gen-accessoires.py`.
type Gesture = [f32; 8];

/// Les images d'un outil : ses drapeaux, sa place dans le repère de la flamme, puis
/// ses colonnes, son nombre d'images et leur cadence. Enfin, sa case sur la planche
/// des premières images.
#[derive(Deserialize)]
pub struct Sheet(pub String, pub [f32; 4], pub [f32; 3], pub [f32; 4]);

/// Les images d'un outil, et la taille de la planche des premières.
pub fn sheet(tool: u8) -> Option<(&'static Sheet, [f32; 2])> {
    Some((pick(&WARDROBE.sheets, tool)?, WARDROBE.first))
}

/// Ce qui se dessine, prêt à peindre : lu à la première tenue.
#[derive(Default)]
struct Wardrobe {
    items: [Vec<Item>; SLOTS.len()],
    gestures: Vec<Gesture>,
    hiding: Vec<u8>,
    hiding_left: Vec<u8>,
    bearded: Vec<u8>,
    sheets: Vec<Sheet>,
    first: [f32; 2],
    tints: Vec<[(Color32, f32); 3]>,
    /// Le trait de chaque bouche du catalogue, et son détail.
    mouths: Vec<([f32; 4], Extra)>,
    cuts: Vec<Cut>,
    gems: Vec<u8>,
    /// Le milieu de chaque chapeau qui penche.
    midlines: Vec<Vec<f32>>,
    carved: HashMap<(usize, u8), Vec<carved::Part>>,
    jets: HashMap<u8, Vec<jets::Jet>>,
}

static WARDROBE: LazyLock<Wardrobe> = LazyLock::new(|| {
    let Ok(d) = serde_json::from_str::<Drawings>(slots::CATALOG) else {
        return Wardrobe::default();
    };
    let ready = |items: Vec<RawItem>| {
        let item = |(name, layers): RawItem| {
            let mut ready: Vec<Layer> = Vec::with_capacity(layers.len());
            for RawLayer(flags, color, alpha, width, d, life, axis, motif, vivid) in layers {
                // Sans points à elle, une couche suit le chemin de la précédente.
                let points = match ready.last() {
                    Some(before) if d.is_empty() => before.points.clone(),
                    _ => polyline(&d),
                };
                ready.push(Layer {
                    flags: flags.into(),
                    color: Color32::from_hex(&color).ok(),
                    alpha,
                    width,
                    points,
                    life: life.filter(|l| !l.is_empty()).map(|own| {
                        std::array::from_fn(|i| own.get(i).copied().unwrap_or_default())
                    }),
                    axis: Axis::new(&axis),
                    motif: motif.first_chunk().map(|&[x, y]| pos2(x, y)),
                    vivid: vivid.and_then(Vivid::new).map(Arc::new),
                });
            }
            Item {
                name,
                layers: ready,
            }
        };
        items.into_iter().map(item).collect()
    };
    let mut items: [Vec<Item>; SLOTS.len()] = Default::default();
    items[slots::GLASSES] = ready(d.lunettes);
    items[slots::HEAD] = ready(d.tete);
    items[slots::TRIM] = ready(d.parure);
    items[slots::TOOL] = ready(d.outil);
    items[slots::MATTER] = ready(d.matiere);
    items[slots::BEARD] = ready(d.barbe);
    items[slots::EYES] = ready(d.yeux);
    items[slots::TATTOO] = ready(d.tatouage);
    items[slots::MAKEUP] = ready(d.maquillage);
    let extra = |name: &str| match name {
        "grin" => Extra::Grin,
        "fangs" => Extra::Fangs,
        "blank" => Extra::Blank,
        _ => Extra::None,
    };
    let mouths = d.bouche.iter().map(|m| (m.1, extra(&m.2))).collect();
    items[slots::MOUTH] = ready(d.bouche.into_iter().map(|m| (m.0, m.3)).collect());
    let ink = |c: &str| Color32::from_hex(c).unwrap_or_default();
    let tints =
        |(own, a, ends, b, foot, c): Tints| [(ink(&own), a), (ink(&ends), b), (ink(&foot), c)];
    let made = |parts: Vec<carved::Raw>| parts.into_iter().filter_map(carved::Part::new).collect();
    let carved = d.solides.into_iter().flat_map(|(family, items)| {
        let slot = SLOTS
            .iter()
            .position(|s| *s == family)
            .unwrap_or(SLOTS.len());
        items
            .into_iter()
            .map(move |(n, parts)| ((slot, n), made(parts)))
    });
    Wardrobe {
        carved: carved.collect(),
        jets: (d.jets.into_iter())
            .map(|(n, all)| (n, all.into_iter().filter_map(jets::Jet::new).collect()))
            .collect(),
        gems: d.eclats,
        midlines: d.milieux,
        items,
        gestures: d.gestes,
        hiding: d.cache,
        hiding_left: d.cache_gauche,
        bearded: d.cache_bouche,
        sheets: d.images,
        first: d.repos,
        tints: d.teintes.into_iter().map(tints).collect(),
        mouths,
        cuts: d.coupe,
    }
});

fn wardrobe(slot: usize, item: u8) -> Option<&'static Item> {
    pick(WARDROBE.items.get(slot)?, item)
}

/// Un départ, puis des courbes de Bézier de six nombres, coupés en segments.
fn polyline(d: &[f32]) -> Vec<Pos2> {
    let Some((start, curves)) = d.split_first_chunk::<2>() else {
        return Vec::new();
    };
    let mut from = pos2(start[0], start[1]);
    let mut out = vec![from];
    for &[ax, ay, bx, by, x, y] in curves.as_chunks::<6>().0 {
        let (a, b, to) = (pos2(ax, ay), pos2(bx, by), pos2(x, y));
        let steps = if a == from && b == to { 1 } else { 7 };
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let (p, q, r) = (from.lerp(a, t), a.lerp(b, t), b.lerp(to, t));
            out.push(p.lerp(q, t).lerp(q.lerp(r, t), t));
        }
        from = to;
    }
    if out.len() > 2 && out[0].distance(from) < 0.2 {
        out.pop();
    }
    out
}

/// Les couches d'un œil ou d'une bouche, à cet instant.
fn drawn(slot: usize, item: u8, t: f32) -> impl Iterator<Item = Cow<'static, Layer>> {
    let layers = wardrobe(slot, item).into_iter().flat_map(|i| &i.layers);
    layers.flat_map(move |l| l.now(t, 0.0, 0.0))
}

/// Une couche qui scintille.
fn twinkle(l: &Layer, t: f32) -> f32 {
    if !l.has('c') {
        return 1.0;
    }
    1.0 - t.clamp(0.0, 1.0) * 0.35 * (1.0 + (t * 3.1 + l.points[0].x).sin())
}

/// Donne au visage une couche dessinée à part, une fois ses points à leur place.
fn add_layer(l: &Layer, add: &mut impl FnMut(Tint, f32, Vec<Pos2>), alpha: f32, points: Vec<Pos2>) {
    let color = l.color.unwrap_or_default();
    // L'encre des yeux prend un reflet en volume.
    let tint = if color == super::theme::INK {
        Tint::Ink
    } else {
        Tint::Own(color.gamma_multiply((l.alpha * alpha).max(0.0)))
    };
    let mut points = points;
    if l.width > 0.0 && l.has('o') {
        points.push(points[0]);
    }
    add(tint, l.width, points);
}

/// Un œil du catalogue, autour de `c` ; `s` : le côté. Voir `gen-accessoires.py`.
#[allow(clippy::too_many_arguments)]
pub fn layered_eye(
    item: u8,
    add: &mut impl FnMut(Tint, f32, Vec<Pos2>),
    c: Pos2,
    s: f32,
    Gaze { x, y, blink, .. }: Gaze,
    t: f32,
    level: f32,
    shout: f32,
) {
    let big = 1.0 + 0.05 * level + 0.1 * shout;
    let shut = if blink { 0.12 } else { 1.0 };
    let on = t.clamp(0.0, 1.0);
    for l in drawn(slots::EYES, item, t) {
        let l = l.as_ref();
        // La pupille grandit avec la voix ; une larme coule, d'un côté puis de l'autre.
        let grown = if l.has('g') {
            1.0 + 0.18 * level - 0.3 * shout
        } else {
            1.0
        };
        let size = big * grown;
        let side = if l.has('m') { s } else { 1.0 };
        let look = if l.has('p') {
            vec2(x, y) * 9.0
        } else {
            Vec2::ZERO
        };
        let (mut alpha, mut fall) = (twinkle(l, t), 0.0);
        if l.has('y') {
            fall = (t * 0.45 + if s > 0.0 { 0.5 } else { 0.0 }).rem_euclid(1.0);
            alpha *= 1.0 + on * (((fall * 1.15).min(1.0) * PI).sin() - 1.0);
        }
        let put = |p: &Pos2| {
            let across = p.x * side * size + look.x;
            c + vec2(across, (p.y * size + look.y) * shut + on * fall * 34.0)
        };
        add_layer(
            l,
            add,
            alpha,
            l.alive(t, 0.0, 0.0).iter().map(put).collect(),
        );
    }
}

/// Ce qu'une bouche du catalogue ajoute, sous elle ou par-dessus, autour de `c`.
/// `tall` : de combien elle s'ouvre ; `open` : si elle montre son intérieur ;
/// `lip` : où va un point de la lèvre du haut, ou de celle du bas, quand elle s'ouvre.
pub fn mouth_layers(
    item: u8,
    add: &mut impl FnMut(Tint, f32, Vec<Pos2>),
    under: bool,
    c: Pos2,
    (tall, open): (f32, bool),
    lip: &dyn Fn(bool, Pos2) -> Pos2,
    (t, solid): (f32, bool),
) {
    for l in drawn(slots::MOUTH, item, t) {
        let l = l.as_ref();
        // En volume, un vrai objet remplace son dessin.
        let gone = solid && l.has('3') || l.has(if open { 'r' } else { 'g' });
        if gone || l.has('t') || l.has('u') != under {
            continue;
        }
        let points = l.alive(t, 0.0, 0.0);
        if tall >= 5.0 && (l.has('h') || l.has('i')) {
            let to = |p: Pos2| lip(l.has('h'), p);
            // Ce qui a une vie suit sa lèvre d'un bloc.
            let by = l.life.map(|[x, y, ..]| to(pos2(x, y)) - pos2(x, y));
            let put = |p: &Pos2| by.map_or_else(|| to(*p), |by| *p + by);
            add_layer(l, add, twinkle(l, t), points.iter().map(put).collect());
            continue;
        }
        let beat = if l.has('b') {
            1.0 + t.clamp(0.0, 1.0) * 0.06 * (t * 2.6).sin()
        } else {
            1.0
        };
        let down = if l.has('j') && tall >= 5.0 {
            tall * 0.55
        } else {
            0.0
        };
        let put = |p: &Pos2| c + p.to_vec2() * beat + vec2(0.0, down);
        add_layer(l, add, twinkle(l, t), points.iter().map(put).collect());
    }
}

/// Ce qu'une bouche du catalogue pose sur les dents du haut, qui suivent la bouche.
/// `wide` : leur demi-largeur ; `gum` et `end` : leur haut et leur bas, de -1 à 1.
pub fn teeth_layers(
    item: u8,
    add: &mut impl FnMut(Tint, f32, Vec<Pos2>),
    wide: f32,
    gum: &dyn Fn(f32) -> f32,
    end: &dyn Fn(f32) -> f32,
    t: f32,
) {
    for l in drawn(slots::MOUTH, item, t) {
        let l = l.as_ref();
        if !l.has('t') {
            continue;
        }
        let put = |p: &Pos2| {
            let k = p.x / 45.0;
            let y = gum(k) + (end(k) - gum(k)).max(0.0) * p.y / 10.0;
            pos2(200.0 + k * wide, y)
        };
        let points = l.alive(t, 0.0, 0.0);
        add_layer(l, add, twinkle(l, t), points.iter().map(put).collect());
    }
}

/// Part de lumière d'une couleur, de 0 à 1.
fn lightness(c: Color32) -> f32 {
    (0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b())) / 255.0
}

/// Un poil teint : plus sombre ou plus clair que la couleur choisie, comme il
/// l'était à côté de `base`, la première couche. Une couleur presque noire ne peut
/// que s'éclaircir, une presque blanche que s'assombrir, et très peu là où le poil
/// d'origine est clair.
fn hair_ink(color: Color32, base: Color32, chosen: Color32) -> Color32 {
    let own = lightness(chosen);
    let by = match lightness(color) - lightness(base) {
        by if own < 0.22 => by.abs(),
        by if own > 0.8 => by.min(-0.5 * by) * 0.5,
        by => by,
    };
    if by < 0.0 {
        mix(chosen, Color32::BLACK, (-by * 1.4).min(1.0))
    } else {
        mix(chosen, Color32::WHITE, by)
    }
}

/// Quand peindre une couche : sous la flamme, sous le visage ou par-dessus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    Behind,
    Under,
    Over,
}

/// Comment la tête emporte un point quand elle tourne.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Hold {
    /// Dans la peau, tout autour du corps : une matière.
    Hide,
    /// Posé sur le visage.
    Ball,
    /// Des lunettes, un peu devant lui.
    Glass,
    /// Posé sur la tête : il tourne d'un bloc.
    Rigid,
    /// Une barbe : elle suit la joue, puis pend devant.
    Beard,
    /// Une bouche au milieu de cette barbe.
    Lips,
    /// Accroché dans le dos : il ne suit pas le regard, et reste du côté du dos.
    Back,
    /// Au cou : il fait le tour du corps, sans suivre le regard.
    Neck,
    /// Un costume, sous la tête : il tourne avec le corps.
    Suit,
    /// Dans sa main gauche : il passe d'un côté à l'autre avec elle.
    Hand,
    /// Dans l'autre main : le reflet de la première.
    OtherHand,
    /// Au sol : il ne bouge pas.
    #[default]
    Still,
}

/// De quel côté on voit une forme.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Side {
    /// Des deux.
    #[default]
    Both,
    Front,
    Rear,
    /// Elle est devant, mais dessinée vue de dos : elle dépasse derrière la tête.
    Beyond,
    /// Sous le menton : de dos, elle dépasse derrière la flamme.
    Chin,
}

/// Où est sa main gauche : de côté, et vers l'avant.
pub const HAND: f32 = 134.0;
pub const HAND_NEAR: f32 = 70.0;

/// Une forme prête à peindre, dans le repère de la flamme.
#[derive(Clone, Default)]
pub struct Piece {
    /// Rien : la couleur de la flamme.
    pub color: Option<Color32>,
    pub alpha: f32,
    pub width: f32,
    pub closed: bool,
    /// Une lumière : le lieu ne l'assombrit pas.
    pub glow: bool,
    /// Une facette : elle s'arrête au bord de la flamme.
    pub cut: bool,
    /// Dans la peau : à plat, ce qui dépasse de la flamme se range à son bord.
    pub inked: bool,
    /// Une face d'un objet en volume : sans joint avec ses voisines.
    pub facet: bool,
    /// Du poil ou un costume : le lieu le nuance à peine, sa couleur se reconnaît.
    pub hair: bool,
    pub hold: Hold,
    pub side: Side,
    pub axis: Option<Axis>,
    /// Le reflet d'une couche en double.
    pub twin: bool,
    /// Un petit motif garde sa forme, et tourne par ce point.
    pub motif: Option<Pos2>,
    /// Un verre : plat, même large.
    pub lens: bool,
    /// Le milieu du chapeau : voir `midline`.
    pub midline: &'static [f32],
    /// Où va une mèche de barbe, de gauche à droite.
    pub span: [f32; 2],
    /// Une image à poser sur ces quatre coins, à partir du haut à gauche.
    pub image: Option<Frame>,
    pub points: Vec<Pos2>,
}

/// Un moment de la boucle d'un outil.
#[derive(Clone, Copy)]
pub struct Frame {
    pub tool: u8,
    /// Le rang de l'image, et la part de la suivante. Rien : il ne bouge pas.
    pub at: Option<f32>,
}

/// Celle qui porte la tenue.
#[derive(Clone, Copy)]
pub struct Wearer {
    pub skin: Skin,
    /// Un seul œil, au milieu : il ne porte qu'un verre.
    pub one: bool,
    pub wide: f32,
    pub phase: f32,
    pub mood: Mood,
    /// De dos.
    pub back: bool,
    /// Ce qu'il reste d'un demi-tour (voir `Flame`).
    pub spin: f32,
    /// En volume : pendant un demi-tour, on voit passer les deux faces.
    pub solid: bool,
}

impl Wearer {
    /// De combien elle est tournée : zéro de face, un demi-tour de dos.
    fn facing(&self) -> f32 {
        self.spin + if self.back { PI } else { 0.0 }
    }
}

/// Un verre opaque cache-t-il l'œil gauche, et le droit ?
pub fn eyes_hidden(skin: Skin) -> [bool; 2] {
    let glasses = skin.get(slots::GLASSES);
    let both = WARDROBE.hiding.contains(&glasses);
    [both || WARDROBE.hiding_left.contains(&glasses), both]
}

/// Sa barbe couvre-t-elle sa bouche ? Elle s'ouvre alors autour d'elle.
pub fn mouth_in_beard(skin: Skin) -> bool {
    WARDROBE.bearded.contains(&skin.get(slots::BEARD))
}

/// Le Cyclope garde son œil sous un verre clair ; un verre opaque le cache.
pub fn eye_hidden(skin: Skin) -> bool {
    let Some(glasses) = wardrobe(slots::GLASSES, skin.get(slots::GLASSES)) else {
        return false;
    };
    let mut glass = glasses.layers.iter();
    let glass = glass.find(|l| l.has('v') && l.width == 0.0);
    glass.is_none_or(|l| l.alpha >= 0.3)
}

/// Ce qui dépasse du pied de la flamme quand elle porte une cravate ou une longue
/// barbe, en part de sa taille. `sag` : une flamme qui s'endort s'affaisse.
pub fn hang(skin: Skin, sag: f32) -> f32 {
    let worn = [slots::BEARD, slots::TRIM, slots::TRIM_2].into_iter();
    let layers = worn
        .filter_map(|place| wardrobe(slots::family(place), skin.get(place)))
        .flat_map(|item| &item.layers);
    let drawn = layers.filter(|l| l.vivid.is_none());
    let low = drawn.flat_map(|l| l.points.iter().map(|p| p.y + l.width / 2.0));
    (low.fold(0.0, f32::max) + sag * 150.0 - BASE).max(0.0) / 400.0
}

/// Ce qu'un point d'une barbe suit du visage : tout au milieu, rien au bord du corps,
/// qui se resserre vers le bas. `x` : 1 au plus large du corps.
pub fn loose(x: f32, y: f32) -> f32 {
    let low = ((y - 236.0) / 132.0).clamp(0.0, 1.0);
    1.0 - (x * x / (1.0 - low * low).max(0.45)).min(1.0)
}

/// Les accessoires d'un instant.
pub fn pieces(w: Wearer, when: When, now: Now, eyes: Gaze) -> Vec<Piece> {
    let (gaze, aim) = (eyes.x, eyes.aim);
    let Now {
        t,
        pose,
        lean,
        shock,
        ..
    } = now;
    let talking = w.mood == Mood::Talking;
    let shout = if talking { now.shout } else { 0.0 };
    let level = if talking {
        now.level.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let on = t.clamp(0.0, 1.0);
    // Une barbe suit les bords du corps, une écharpe et un chapeau vont à la taille de
    // chacun.
    let sides = super::flame::sides(w.wide, w.phase, now, w.solid);
    let wide = w.wide * (1.0 + pose.sag * 0.4);
    let wave = |speed: f32| (t * speed + w.phase).sin();
    let (across, turned) = w.facing().sin_cos();
    // De face, une cravate passe devant une barbe qui la cacherait.
    let beard = wardrobe(slots::BEARD, w.skin.get(slots::BEARD));
    let above = turned > 0.0 && beard.is_some_and(|b| b.layers.iter().any(|l| l.has('i')));
    // Une main et son outil passent d'un côté à l'autre avec le corps : de dos, derrière.
    let hand = |deep: f32, side: f32| match deep * turned - side * across < 0.0 {
        true => When::Behind,
        false => When::Over,
    };
    let mut out = Vec::new();
    // Deux parures se peignent de la plus loin à la plus proche.
    let far = |place| slots::spot(slots::TRIM, w.skin.get(place));
    let trims = match far(slots::TRIM) <= far(slots::TRIM_2) {
        true => [slots::TRIM, slots::TRIM_2],
        false => [slots::TRIM_2, slots::TRIM],
    };
    // Un costume couvre la poitrine : vue de dos, la barbe pend devant lui, donc derrière son
    // tissu.
    let dressed = trims.iter().any(|p| {
        let worn = wardrobe(slots::TRIM, w.skin.get(*p));
        worn.is_some_and(|i| i.layers.iter().any(|l| l.has('z')))
    });
    // De dos, la barbe est devant la cravate.
    let [first, then, last] = match w.back && when == When::Behind && !(w.solid && dressed) {
        true => [trims[0], trims[1], slots::BEARD],
        false => [slots::BEARD, trims[0], trims[1]],
    };
    for place in [
        slots::MATTER,
        slots::TATTOO,
        slots::TATTOO_BACK,
        slots::MAKEUP,
        first,
        then,
        last,
        slots::GLASSES,
        slots::HEAD,
        slots::TOOL,
        slots::TOOL_2,
    ] {
        let slot = slots::family(place);
        let Some(item) = wardrobe(slot, w.skin.get(place)) else {
            continue;
        };
        // Le second outil est dans l'autre main : c'est le reflet du premier.
        let other = place == slots::TOOL_2;
        let (mut by, mut angle) = (vec2(0.0, 0.0), 0.0);
        let (mut about, mut size, mut hold) = (pos2(200.0, 170.0), 1.0, Hold::Ball);
        // Ce qu'un outil fait à sa main, et s'il passe derrière la flamme.
        let (mut single, mut held, mut early) = (false, vec2(0.0, 0.0), false);
        let mut orbits = false;
        match slot {
            slots::HEAD => {
                // Un chapeau suit la tête, frémit avec la voix et saute quand on crie.
                hold = Hold::Rigid;
                let jump = shout * (8.0 + 22.0 * (t * 13.0).sin().abs());
                let up = aim * 9.0 + level * 5.0 + jump + shock * 24.0;
                by = vec2(gaze * aim * 8.0, pose.sag * 250.0 - up);
                angle = lean * 0.25
                    + on * (0.026 * (t * 1.7 + w.phase).sin()
                        + 0.03 * level * (t * 9.4 + w.phase).sin())
                    + 0.07 * shout * (t * 21.0).sin();
            }
            slots::TOOL => {
                hold = Hold::Hand;
                // Tenu par une main au bord du corps ; chaque outil a son geste.
                about = pos2(334.0, 318.0);
                let gesture = pick(&WARDROBE.gestures, w.skin.get(place));
                let late = if other { 1.9 } else { 0.0 };
                let wave = |speed: f32| (t * speed + w.phase + late).sin();
                // Deux outils s'écartent un peu : on voit encore ses yeux.
                let both = [slots::TOOL, slots::TOOL_2].map(|p| w.skin.get(p) != 0);
                let apart = if both == [true; 2] { 8.0 } else { 0.0 };
                let [sway, sway_at, hit, hit_at, dx, dy, move_at, orbit] =
                    gesture.copied().unwrap_or_default();
                angle = on
                    * (sway * wave(sway_at) * (1.0 + level)
                        + hit * wave(hit_at).max(0.0).powi(6)
                        + 0.04 * level * (t * 8.0).sin())
                    + 0.08 * shout * (t * 25.0).sin();
                by = vec2(
                    134.0 * (wide - 1.0) + apart + on * dx * wave(move_at / 2.0),
                    pose.sag * 60.0 - on * dy * wave(move_at) - 10.0 * shout,
                );
                if orbit > 0.0 {
                    (orbits, hold) = (true, Hold::Still);
                    // Il tourne autour de la flamme, et passe derrière elle.
                    let half = if other { PI } else { 0.0 };
                    let (near, side) = (0.5 + t * 1.1 + half).sin_cos();
                    by.x = 200.0 + orbit * wide * side - about.x;
                    by.y += 262.0 + 62.0 * near - about.y;
                    size = 0.72 + 0.12 * near;
                    early = near < 0.0;
                    angle = -0.35;
                }
                held = by;
            }
            slots::MATTER => hold = Hold::Hide,
            _ => {
                // Le maquillage suit les yeux, comme des lunettes.
                let eyed = matches!(slot, slots::GLASSES | slots::MAKEUP);
                let up = if eyed {
                    2.0 * level + 14.0 * shout
                } else {
                    4.0 * level + 12.0 * shout
                };
                by = vec2(gaze * aim * 16.0, pose.sag * 150.0 - aim * 18.0 - up);
                if slot == slots::GLASSES && w.solid {
                    hold = Hold::Glass;
                }
                if slot == slots::GLASSES && w.one && item.layers.iter().any(|l| l.has('v')) {
                    single = true;
                    by.x += 62.0;
                    size = 1.14;
                    about = pos2(138.0, 246.0);
                }
            }
        }
        let (sin, cos) = (angle.sin() * size, angle.cos() * size);
        let reflected = other && !orbits;
        let side = if reflected { -HAND } else { HAND };
        if reflected {
            hold = Hold::OtherHand;
        }
        let across = |p: Pos2| match reflected {
            true => pos2(400.0 - p.x, p.y),
            false => p,
        };
        let images = pick(&WARDROBE.sheets, w.skin.get(place)).filter(|_| slot == slots::TOOL);
        if let Some(Sheet(flags, [x, y, wide, high], [_, count, rate], _)) = images {
            let near = if flags.contains('b') { -1.0 } else { 1.0 };
            let time = match orbits {
                true if early => When::Behind,
                true => When::Over,
                false => hand(near * HAND_NEAR, side),
            };
            if time == when {
                let corners = [(0.0, 0.0), (*wide, 0.0), (*wide, *high), (0.0, *high)];
                let put =
                    |(a, b)| across(about + rotated(pos2(x + a, y + b) - about, (sin, cos)) + by);
                out.push(Piece {
                    color: Some(Color32::WHITE),
                    alpha: 1.0,
                    closed: true,
                    glow: flags.contains('l'),
                    hold,
                    image: Some(Frame {
                        tool: w.skin.get(place),
                        at: (t > 0.0).then(|| (t * rate).rem_euclid(*count)),
                    }),
                    points: corners.map(put).to_vec(),
                    ..Default::default()
                });
            }
        }
        // La couleur choisie pour la barbe, et la première qu'elle remplace.
        let dye = w
            .skin
            .beard
            .filter(|_| slot == slots::BEARD)
            .and_then(|[r, g, b]| {
                let base = item.layers.iter().find(|l| l.has('w'))?.color?;
                Some((base, Color32::from_rgb(r, g, b)))
            });
        for l in item.layers.iter().flat_map(|l| l.now(t, w.phase, level)) {
            let l = l.as_ref();
            // En volume, un vrai objet remplace ce dessin, ou `flamme.glsl` le fait lui-même.
            if w.solid && l.has('3') {
                continue;
            }
            // Un tatouage est sur le visage ou dans le dos, jamais des deux côtés à la fois.
            let away = if place == slots::TATTOO { 'q' } else { 'f' };
            if slot == slots::TATTOO && l.has(away) {
                continue;
            }
            let chin = (slot == slots::BEARD || l.has('i'))
                && (l.has('b') || (w.back && when == When::Behind));
            let axis = l.axis.filter(|_| w.solid);
            let bearded = slot == slots::BEARD || axis == Some(Axis::Beard);
            let shaped = w.solid && (slot == slots::GLASSES || bearded)
                || matches!(axis, Some(Axis::Held { always: false, .. }));
            let fixed = l.has('s') && slot != slots::TOOL;
            // Un costume dépasse sous la tête, et tourne avec le corps.
            let suit = l.has('z');
            let hold = match fixed {
                true if l.has('k') => Hold::Back,
                true if suit => Hold::Suit,
                true => Hold::Neck,
                false if bearded => Hold::Beard,
                false => hold,
            };
            // Ce qu'on voit d'elle dépend de sa place, pas d'un fondu.
            let placed = shaped
                || axis == Some(Axis::Skin)
                || w.solid && matches!(hold, Hold::Ball | Hold::Hide);
            let time = if shaped && when == When::Behind || chin && !l.has('b') {
                When::Behind
            } else if slot == slots::TOOL && !orbits {
                hand(HAND_NEAR, side)
            } else if early || (l.has('b') && !(w.back && l.has('k')) && !(above && l.has('i'))) {
                When::Behind
            } else if l.has('u') || matches!(slot, slots::MATTER | slots::TATTOO | slots::MAKEUP) {
                When::Under
            } else {
                When::Over
            };
            // Pendant un demi-tour, ce qui est devant glisse hors de vue pendant que le
            // dos arrive.
            let passing = w.solid && w.spin != 0.0 && (!l.has('b') || suit) && !l.has('k');
            let away = l.has(if w.back { 'f' } else { 'q' }) && !passing && !chin && !placed;
            if time != when || away || (single && !l.has('v')) {
                continue;
            }
            let side = match (l.has('b') && !suit, l.has('f'), l.has('q')) {
                _ if chin => Side::Chin,
                (true, _, true) => Side::Beyond,
                (true, ..) => Side::Both,
                (_, true, _) => Side::Front,
                (_, _, true) => Side::Rear,
                _ => Side::Both,
            };
            let broad = if l.has('k') {
                // Des ailes ne grandissent qu'un peu.
                1.0 + (wide - 1.0) * 0.4
            } else if fixed || matches!(slot, slots::HEAD | slots::MATTER | slots::TATTOO) {
                wide
            } else {
                1.0
            };
            // Une aile bat, une étoile flotte et scintille : voir `gen-accessoires.py`.
            let flap = if l.has('a') {
                let beat = 0.13 * (t * 2.6 + w.phase).sin() + 0.06 * level * (t * 9.0).sin();
                1.0 + on * beat
            } else {
                1.0
            };
            let hover = if l.has('d') {
                on * 6.0 * (t * 1.7 + w.phase).sin()
            } else {
                0.0
            };
            let first = l.points[0];
            // Une bulle monte et s'efface.
            let climb = if l.has('r') {
                (t * 0.32 + first.x * 0.137 + first.y * 0.071).rem_euclid(1.0)
            } else {
                0.0
            };
            let spark = if l.has('e') { l.flash(t) } else { 1.0 };
            if spark < 0.02 {
                continue;
            }
            // Au cou, on laisse la place à une bouche qui crie.
            let drop = if l.has('j') { 16.0 * shout } else { 0.0 };
            let mut alpha = l.alpha;
            if l.has('n') {
                // L'ombre d'un chapeau qui saute.
                alpha *= 1.0 - 0.75 * shout;
            }
            alpha *= twinkle(l, t);
            // Il s'efface en passant de l'autre côté.
            alpha *= match side {
                _ if placed => 1.0,
                Side::Chin if !l.has('b') => (-3.0 * turned).clamp(0.0, 1.0),
                Side::Front if !l.has('k') => ((1.0 + turned) * 3.0).clamp(0.0, 1.0),
                Side::Rear if !l.has('k') => ((1.0 - turned) * 3.0).clamp(0.0, 1.0),
                _ => 1.0,
            };
            if l.has('r') {
                alpha *= 1.0 + on * ((climb * PI).sin() - 1.0);
            }
            let middle = if slot == slots::TOOL { about.x } else { 200.0 };
            // Le Cyclope ne maquille qu'un œil, au milieu ; ses joues et son front, comme les
            // autres.
            let lone = slot == slots::MAKEUP && w.one && l.has('v');
            let put = |p: Pos2| {
                if lone {
                    return pos2(200.0, 246.0) + (p - pos2(138.0, 246.0)) * 1.14 + by;
                }
                let from = p.x - middle;
                let x = if slot == slots::BEARD {
                    middle + from * sides[usize::from(from >= 0.0)] / 143.0
                } else {
                    middle + from * broad * flap
                };
                let mut p = pos2(x, p.y + hover - on * climb * 64.0);
                // Des yeux dessinés sur des lunettes regardent, clignent et dorment.
                if l.has('y') {
                    let asleep = ((pose.sag - 0.04) / 0.09).clamp(0.0, 1.0);
                    let shut = if eyes.blink {
                        0.12
                    } else {
                        1.0 - 0.92 * asleep
                    };
                    p.y = 248.0 + (p.y - 248.0) * shut;
                }
                if l.has('p') {
                    p += vec2(eyes.x * 8.0, eyes.y * 6.0);
                }
                if fixed {
                    return p + vec2(0.0, drop);
                }
                if slot == slots::BEARD {
                    // Elle pend du menton : le bas se balance, et ne quitte pas le sol.
                    let low = (p.y - 300.0).max(0.0);
                    let sway = on * low * 0.05 * wave(1.7) * (1.0 + level);
                    let held = ((380.0 - p.y) / 60.0).clamp(0.0, 1.0);
                    // Son milieu suit le visage ; ses bords restent sur ceux du corps.
                    let near = loose(from / 143.0, p.y);
                    let low = pose.sag * 150.0;
                    let down = low + (by.y - low) * near;
                    return p + vec2(by.x * near + sway, down * held);
                }
                if matches!(slot, slots::MATTER | slots::TATTOO) {
                    // Elle suit le corps, qui s'affaisse quand on s'endort.
                    let y = 368.0 - (368.0 - p.y) * (1.0 - 1.375 * pose.sag);
                    if slot == slots::MATTER {
                        return pos2(p.x, y);
                    }
                    // Un tatouage est dans la peau, et son milieu suit le visage.
                    let near = loose(from / 143.0, p.y);
                    return pos2(p.x + by.x * near, y + (by.y - pose.sag * 150.0) * near);
                }
                if l.has('h') {
                    return p + held;
                }
                let mut d = p - about;
                if l.has('t') {
                    // Un disque tourne à plat, vu de biais.
                    d = rotated(d, (t * 1.3).sin_cos()) * vec2(1.0, 0.5);
                }
                about + rotated(d, (sin, cos)) + by
            };
            let color = match (l.color, dye) {
                (Some(own), Some((base, chosen))) if l.has('w') => {
                    Some(hair_ink(own, base, chosen))
                }
                (own, _) => own,
            };
            // Un petit motif qui se déplace emmène le point qui le tient.
            let heart = l.motif.map(|at| l.moved(&[at], t, w.phase, level)[0]);
            let mut add = |points: Vec<Pos2>, span: [f32; 2], twin: bool| {
                out.push(Piece {
                    color,
                    alpha,
                    width: l.width,
                    glow: l.has('l'),
                    cut: l.has('x'),
                    lens: l.has('v'),
                    hair: suit || slot == slots::BEARD && l.has('w'),
                    closed: l.width == 0.0 || l.has('o'),
                    inked: matches!(slot, slots::MATTER | slots::TATTOO | slots::MAKEUP),
                    hold,
                    side,
                    axis,
                    twin,
                    motif: heart.map(|at| {
                        let x = if twin { 400.0 - at.x } else { at.x };
                        put(pos2(x, at.y))
                    }),
                    midline: match slot {
                        slots::HEAD => {
                            pick(&WARDROBE.midlines, w.skin.get(place)).map_or(&[], Vec::as_slice)
                        }
                        _ => &[],
                    },
                    span,
                    points,
                    ..Default::default()
                });
            };
            let mut points = l.alive(t, w.phase, level);
            if l.has('e') {
                points = flashed(&points, spark);
            }
            let from = points.iter().map(|p| p.x).fold(f32::MAX, f32::min);
            let to = points.iter().map(|p| p.x).fold(f32::MIN, f32::max);
            let whole = points.iter().map(|p| across(put(*p)));
            add(whole.collect(), [from, to], false);
            if l.has('m') && !single && !lone {
                let twin = |p: &Pos2| across(put(pos2(400.0 - p.x, p.y)));
                let whole = points.iter().map(twin);
                add(whole.collect(), [400.0 - to, 400.0 - from], true);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque objet du catalogue a un nom, et un dessin s'il se porte.
    #[test]
    fn every_item_is_drawn_here() {
        for (slot, family) in SLOTS.iter().enumerate() {
            for item in 1..=slots::count(slot) {
                // Le panel lit ses noms dans `zogmate-proto` : ce sont les mêmes.
                assert_eq!(
                    slots::name(slot, item),
                    Some(item_name(slot, item)),
                    "{family}"
                );
                if !matches!(slot, slots::LOCKS | slots::CUT) {
                    let old = match slot {
                        slots::EYES => EYES.len() as u8,
                        slots::MOUTH => MOUTHS.len() as u8,
                        _ => 0,
                    };
                    let drawn = item.checked_sub(old).filter(|n| *n > 0);
                    let layers = drawn.map(|n| &wardrobe(slot, n).unwrap().layers);
                    assert!(layers.into_iter().flatten().all(|l| l.points.len() > 1));
                }
            }
            let next = slots::count(slot) + 1;
            assert!(item_name(slot, next).is_empty(), "{family}");
        }
    }

    /// De dos, un nœud papillon et une barbe se cachent ; une cape et des ailes se
    /// montrent, devant le corps.
    #[test]
    fn the_back_shows_only_what_is_there() {
        let drawn = |slot: usize, name: &str, back: bool| {
            let mut all = 1..=slots::count(slot);
            let item = all.find(|n| item_name(slot, *n) == name).unwrap();
            let mut skin = [0; SLOTS.len()];
            skin[slot] = item;
            let w = Wearer {
                skin: Skin::new(&skin),
                one: false,
                wide: 1.0,
                phase: 0.0,
                mood: Mood::Calm,
                back,
                spin: 0.0,
                solid: false,
            };
            [When::Behind, When::Under, When::Over]
                .map(|when| pieces(w, when, Now::default(), Gaze::default()).len())
        };
        assert_ne!(drawn(slots::TRIM, "Papillon", false), [0; 3]);
        assert_eq!(drawn(slots::TRIM, "Papillon", true), [0; 3]);
        // La flamme cache une barbe et une cravate, sauf ce qui en dépasse.
        for (slot, name) in [
            (slots::BEARD, "Bouc"),
            (slots::BEARD, "Barbe à papa"),
            (slots::TRIM, "Cravate"),
        ] {
            assert_ne!(drawn(slot, name, false), [0; 3], "{name}");
            let [behind, under, over] = drawn(slot, name, true);
            assert!(behind > 0 && under + over == 0, "{name}");
        }
        for name in ["Cape", "Monarque", "Ailes d'ange", "Ailes de feu"] {
            assert!(drawn(slots::TRIM, name, false)[0] > 0, "{name}");
            assert!(drawn(slots::TRIM, name, true)[2] > 0, "{name}");
        }
    }

    /// Un costume reste sous la tête. De face, on voit la chemise ; de dos, seulement la
    /// veste ; pendant un demi-tour, les deux faces passent.
    #[test]
    fn a_suit_turns_with_the_body() {
        let sides = |item: u8, back: bool, spin: f32| {
            let mut skin = [0; SLOTS.len()];
            skin[slots::TRIM] = item;
            let w = Wearer {
                skin: Skin::new(&skin),
                one: false,
                wide: 1.0,
                phase: 0.0,
                mood: Mood::Calm,
                back,
                spin,
                solid: true,
            };
            let at = |when| pieces(w, when, Now::default(), Gaze::default());
            assert!(at(When::Under).is_empty() && at(When::Over).is_empty());
            let all = at(When::Behind);
            assert!(all.iter().all(|p| p.hold == Hold::Suit && p.hair | p.glow));
            [Side::Both, Side::Front, Side::Rear].map(|s| all.iter().any(|p| p.side == s))
        };
        let mut suits = 0;
        for n in 1..=slots::count(slots::TRIM) {
            let name = item_name(slots::TRIM, n);
            let suit = ["Costume", "3 pièces", "Smoking"];
            if !suit.iter().any(|s| name.starts_with(s)) {
                continue;
            }
            suits += 1;
            assert_eq!(sides(n, false, 0.0), [true, true, false], "{name}");
            assert_eq!(sides(n, true, 0.0), [true, false, true], "{name}");
            assert_eq!(sides(n, false, -1.0), [true; 3], "{name}");
        }
        assert_eq!(suits, 8);
    }

    /// De face, une cravate passe devant une barbe qui la cacherait. Sans elle, avec une
    /// moustache ou de dos, elle reste derrière la flamme.
    #[test]
    fn a_tie_shows_over_a_long_beard() {
        let find = |slot: usize, name: &str| {
            let mut all = 1..=slots::count(slot);
            all.find(|n| item_name(slot, *n) == name).unwrap()
        };
        let behind = |tie: &str, beard: Option<&str>, back: bool| {
            let mut skin = [0; SLOTS.len()];
            skin[slots::TRIM] = find(slots::TRIM, tie);
            skin[slots::BEARD] = beard.map_or(0, |b| find(slots::BEARD, b));
            let w = Wearer {
                skin: Skin::new(&skin),
                one: false,
                wide: 1.0,
                phase: 0.0,
                mood: Mood::Calm,
                back,
                spin: 0.0,
                solid: true,
            };
            let all = pieces(w, When::Behind, Now::default(), Gaze::default());
            all.iter().any(|p| p.hold == Hold::Neck)
        };
        for tie in ["Cravate", "Cravate à pois"] {
            for beard in ["Barbe longue", "Barbe blanche", "Bouc", "Barbe étoilée"] {
                assert!(!behind(tie, Some(beard), false), "{tie}, {beard}");
                assert!(behind(tie, Some(beard), true), "{tie}, {beard}, de dos");
            }
            assert!(behind(tie, Some("Moustache"), false), "{tie}");
            assert!(behind(tie, None, false), "{tie}");
        }
    }

    /// Une barbe qui va jusqu'aux tempes touche le bord du corps, sur une flamme large
    /// comme sur une fine, où qu'elle regarde et quoi qu'elle dise.
    #[test]
    fn a_beard_reaches_the_edges_of_its_flame() {
        let mut skin = [0; SLOTS.len()];
        for beard in ["Barbe courte", "Collier", "Barbe hipster", "Barbe de feu"] {
            let mut all = 1..=slots::count(slots::BEARD);
            skin[slots::BEARD] = all.find(|n| item_name(slots::BEARD, *n) == beard).unwrap();
            for (step, wide) in [0.86, 0.95, 1.0, 1.08].into_iter().enumerate() {
                for (aim, solid) in [(-1.0, false), (0.0, false), (1.0, false), (0.0, true)] {
                    let now = Now {
                        t: 1.0 + step as f32 * 0.7,
                        level: step as f32 * 0.3,
                        shout: step as f32 * 0.3,
                        ..Default::default()
                    };
                    let w = Wearer {
                        skin: Skin::new(&skin),
                        one: false,
                        wide,
                        phase: 0.4,
                        mood: Mood::Calm,
                        back: false,
                        spin: 0.0,
                        solid,
                    };
                    let gaze = Gaze {
                        x: aim,
                        aim: aim.abs(),
                        ..Default::default()
                    };
                    let mut parts = pieces(w, When::Under, now, gaze);
                    parts.extend(pieces(w, When::Over, now, gaze));
                    let points = || parts.iter().flat_map(|p| &p.points);
                    let left = points().map(|p| 200.0 - p.x).fold(0.0, f32::max);
                    let right = points().map(|p| p.x - 200.0).fold(0.0, f32::max);
                    let body = super::super::flame::sides(wide, 0.4, now, solid);
                    for (own, edge) in [left, right].into_iter().zip(body) {
                        let gap = edge - own;
                        assert!((-12.0..5.0).contains(&gap), "{beard} {wide} {aim}: {gap}");
                    }
                }
            }
        }
    }

    /// Une barbe prend la couleur choisie, pas ses anneaux, et reste en relief.
    #[test]
    fn what_a_mouth_puts_on_its_teeth_stays_under_the_lip() {
        for name in ["Dent en or", "Bagues"] {
            let mouths = zogmate_proto::skin::count(slots::MOUTH);
            let item = (1..=mouths).find(|&n| item_name(slots::MOUTH, n) == name);
            // Son numéro parmi les bouches du catalogue, après les premières.
            let drawn = item.unwrap() - MOUTHS.len() as u8;
            let mut seen = 0;
            let mut add = |_, _, points: Vec<Pos2>| {
                seen += points.len();
                assert!(
                    points.iter().all(|p| (300.0..=310.0).contains(&p.y)),
                    "{name}"
                );
            };
            teeth_layers(drawn, &mut add, 40.0, &|_| 300.0, &|_| 310.0, 0.0);
            assert!(seen > 0, "{name}");
        }
    }

    #[test]
    fn a_beard_can_be_dyed() {
        let colors = |beard: u8, color: Option<[u8; 3]>| -> Vec<_> {
            let mut skin = vec![0; SLOTS.len()];
            skin[slots::BEARD] = beard;
            let w = Wearer {
                skin: Skin::new(&slots::with_beard_color(skin, color)),
                one: false,
                wide: 1.0,
                phase: 0.0,
                mood: Mood::Calm,
                back: false,
                spin: 0.0,
                solid: true,
            };
            let all = [When::Under, When::Over]
                .map(|when| pieces(w, when, Now::default(), Gaze::default()));
            all.into_iter().flatten().map(|p| p.color).collect()
        };
        let gold = Some(Color32::from_rgb(0xf2, 0xb6, 0x3c));
        for beard in 1..=slots::count(slots::BEARD) {
            let plain = colors(beard, None);
            for dye in [[0, 0, 0], [255, 255, 255], [40, 90, 220]] {
                let dyed = colors(beard, Some(dye));
                assert_eq!(plain.len(), dyed.len());
                assert_ne!(plain, dyed, "{beard}");
                for (a, b) in plain.iter().zip(&dyed).filter(|(a, _)| **a == gold) {
                    assert_eq!(a, b, "{beard}");
                }
            }
        }
    }

    /// Un numéro venu d'une version plus récente ne se voit pas.
    #[test]
    fn unknown_items_are_ignored() {
        assert_eq!(Skin::new(&[200, 0, 1]), Skin::new(&[0, 0, 1]));
        // Après les familles, rien de connu ici.
        assert_eq!(Skin::new(&[1; 16]), Skin::new(&[1; SLOTS.len()]));
        // La couleur de la barbe est au milieu d'elles : ce n'est pas un objet.
        let known = Skin::new(&[1; SLOTS.len()]);
        let color = slots::BEARD_COLOR..slots::BEARD_COLOR + 3;
        assert!(color.clone().all(|slot| known.get(slot) == 0));
        assert_eq!(known.beard, Some([1; 3]));
        assert_eq!((known.get(slots::TATTOO), known.get(slots::MAKEUP)), (1, 1));
    }

    /// Tout ce qui est légendaire ou mythique bouge sans cesse, et rien n'y devient fou. Les
    /// outils ont leurs images.
    #[test]
    fn what_is_legendary_never_stands_still() {
        for place in (0..slots::PLACES).filter(|p| slots::family(*p) != slots::TOOL) {
            let slot = slots::family(place);
            for item in (1..=slots::count(slot)).filter(|i| slots::level(slot, *i) >= Some(4)) {
                let layers = match slot {
                    slots::EYES | slots::MOUTH => continue,
                    _ => wardrobe(slot, item).unwrap(),
                };
                let mut skin = [0; slots::PLACES];
                skin[place] = item;
                let at = |t: f32| {
                    let w = Wearer {
                        skin: Skin::new(&skin),
                        one: false,
                        wide: 1.0,
                        phase: 1.0,
                        mood: Mood::Calm,
                        back: place == slots::TATTOO_BACK,
                        spin: 0.0,
                        solid: false,
                    };
                    let now = Now {
                        t,
                        ..Default::default()
                    };
                    let all = [When::Behind, When::Under, When::Over];
                    let all = all.map(|when| pieces(w, when, now, Gaze::default()));
                    let all = all.into_iter().flatten().map(|p| (p.points, p.alpha));
                    all.collect::<Vec<_>>()
                };
                let name = &layers.name;
                for t in [0.7, 2.0, 61.3, 20_000.0] {
                    let now = at(t);
                    assert!(now != at(t + 0.1), "{name}");
                    let good = |p: &Pos2| p.is_finite() && p.distance(pos2(200.0, 240.0)) < 420.0;
                    assert!(now.iter().all(|(all, _)| all.iter().all(good)), "{name}");
                }
            }
        }
    }

    /// Un tatouage et un maquillage sont sur la peau : sous le visage, du bon côté. Parmi les
    /// premiers, seuls les légendaires et les mythiques bougent ; les derniers arrivés bougent tous.
    #[test]
    fn tattoos_and_makeup_lie_under_the_face() {
        // Combien sont immobiles, dans chaque famille.
        let places = [
            (slots::TATTOO, 31),
            (slots::TATTOO_BACK, 31),
            (slots::MAKEUP, 32),
        ];
        for (place, quiet) in places {
            let slot = slots::family(place);
            let rear = place == slots::TATTOO_BACK;
            for item in 1..=slots::count(slot) {
                let mut skin = [0; slots::PLACES];
                skin[place] = item;
                let at = |t: f32, when, back| {
                    let w = Wearer {
                        skin: Skin::new(&skin),
                        one: false,
                        wide: 1.0,
                        phase: 0.0,
                        mood: Mood::Calm,
                        back,
                        spin: 0.0,
                        solid: false,
                    };
                    let now = Now {
                        t,
                        ..Default::default()
                    };
                    let all = pieces(w, when, now, Gaze::default()).into_iter();
                    all.map(|p| (p.points, p.alpha)).collect::<Vec<_>>()
                };
                let name = item_name(slot, item);
                assert!(at(0.0, When::Over, false).is_empty(), "{name}");
                assert!(at(0.0, When::Behind, false).is_empty(), "{name}");
                // D'un seul côté : le visage ou le dos.
                let still = at(2.0, When::Under, rear);
                assert!(!still.is_empty(), "{name}");
                let moves = item > quiet || slots::level(slot, item) >= Some(4);
                assert!((still != at(7.3, When::Under, rear)) == moves, "{name}");
                assert!(at(2.0, When::Under, !rear).is_empty(), "{name}");
            }
        }
    }
}

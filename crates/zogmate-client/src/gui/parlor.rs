//! La salle de poker, en volume : l'image préparée d'avance, la vue qui place
//! dessus les joueurs, les cartes et les jetons, et de quoi les dessiner.

use super::i18n::{Lang, lang, tr};
use super::theme;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Shape, Stroke, TextureHandle};
use egui::{epaint::Vertex, pos2, vec2};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, OnceLock};
use zogmate_proto::games::{Card, HIDDEN, ROOMS};
use zogmate_proto::refuge;
use zogmate_server::scenes;

/// Un point de la salle : à droite, vers le fond, en hauteur.
pub type Spot = [f32; 3];

#[derive(Clone, serde::Deserialize)]
pub struct Place {
    #[serde(rename = "siege")]
    pub seat: Spot,
    #[serde(rename = "cartes")]
    pub cards: [f32; 2],
    #[serde(rename = "mise")]
    pub bet: [f32; 2],
    #[serde(rename = "bouton")]
    pub button: [f32; 2],
}

#[derive(Clone, serde::Deserialize)]
pub struct Room {
    #[serde(rename = "taille")]
    size: [f32; 2],
    /// Projection vers l'image : largeur, hauteur, éloignement.
    #[serde(rename = "vue")]
    camera: [[f32; 4]; 3],
    #[serde(rename = "feu")]
    pub fire: Spot,
    /// Flammes des bougies et ampoules des guirlandes.
    #[serde(rename = "lueurs")]
    pub lights: Vec<Spot>,
    /// Le bord de la table : demi-longueur, demi-largeur et hauteur.
    #[serde(rename = "table")]
    edge: Spot,
    /// Les cinq cartes : largeur d'une carte, écart et ligne.
    #[serde(rename = "tableau")]
    pub board: Spot,
    pub pot: [f32; 2],
    /// D'où viennent les cartes.
    #[serde(rename = "paquet")]
    pub deck: Spot,
    /// Part de l'image qui doit rester visible.
    #[serde(rename = "utile")]
    safe: [f32; 2],
    /// La première place est la mienne ; les autres suivent, vers la gauche.
    pub places: Vec<Place>,
    /// La couleur des lueurs, et celle de l'ombre sous mes cartes.
    #[serde(skip, default = "gold")]
    pub halo: Color32,
    #[serde(skip, default = "dusk")]
    pub dusk: Color32,
}

fn gold() -> Color32 {
    Color32::from_rgb(0xff, 0xb8, 0x66)
}

fn dusk() -> Color32 {
    Color32::from_rgb(0x24, 0x12, 0x16)
}

/// Le nom des images d'une salle : la pièce et ses gradins, en largeur puis en
/// hauteur, et une petite image pour la choisir.
pub struct Files {
    /// Son nom dans `salles.json`.
    key: &'static str,
    ground: [&'static str; 2],
    stands: [&'static str; 2],
    pub small: &'static str,
}

macro_rules! files {
    ($key:literal) => {
        Files {
            key: $key,
            ground: [
                concat!("salle-", $key, "-large"),
                concat!("salle-", $key, "-haut"),
            ],
            stands: [
                concat!("gradins-", $key, "-large.webp"),
                concat!("gradins-", $key, "-haut.webp"),
            ],
            small: concat!("salle-", $key, "-mini.webp"),
        }
    };
}

/// Les salles, dans l'ordre du protocole.
static FILES: [Files; ROOMS as usize] = [
    Files {
        key: "salon",
        ground: ["salle-large", "salle-haut"],
        stands: ["gradins-large.webp", "gradins-haut.webp"],
        small: "salle-mini.webp",
    },
    files!("plage"),
    files!("toit"),
    files!("station"),
    files!("coffre"),
];

/// Les images de cette salle. Le salon, pour une salle que je ne connais pas encore.
pub fn files(which: u8) -> &'static Files {
    FILES.get(usize::from(which)).unwrap_or(&FILES[0])
}

impl Files {
    pub fn ground(&self, tall: bool) -> &'static str {
        self.ground[usize::from(tall)]
    }

    pub fn stands(&self, tall: bool) -> &'static str {
        self.stands[usize::from(tall)]
    }
}

pub fn room_name(which: u8) -> &'static str {
    match which {
        1 => tr("La plage"),
        2 => tr("Le toit"),
        3 => tr("La station"),
        4 => tr("Le coffre-fort"),
        _ => tr("Le salon"),
    }
}

/// Hauteur du tapis.
pub const FELT: f32 = 1.33;
/// Rayon d'un spectateur sur les gradins, plus petit que celui d'un joueur.
pub const GUEST: f32 = 0.5;

/// Cette zone est trop étroite pour la salle en largeur.
pub fn is_tall(area: egui::Vec2) -> bool {
    area.x < area.y * 1.25
}

/// La salle en largeur, ou en hauteur pour une fenêtre étroite. Toutes partagent la
/// caméra, la table et les places du salon.
pub fn room(which: u8, tall: bool) -> &'static Room {
    #[derive(serde::Deserialize)]
    struct Both {
        #[serde(rename = "large")]
        wide: Room,
        #[serde(rename = "haut")]
        tall: Room,
    }
    /// Ce qu'une autre salle a de différent (voir `tools/gen-salles.py`).
    #[derive(serde::Deserialize)]
    struct Other {
        #[serde(rename = "feu")]
        fire: Spot,
        #[serde(rename = "lueurs")]
        lights: Vec<Spot>,
        halo: String,
        #[serde(rename = "ombre")]
        dusk: String,
    }
    static ALL: OnceLock<Vec<Both>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let plan = scenes::game("salle.json").expect("plan de la salle");
        let first: Both = serde_json::from_slice(plan).expect("plan de la salle");
        let plan = scenes::game("salles.json").expect("plan des salles");
        let others: HashMap<String, Other> = serde_json::from_slice(plan).expect("plan des salles");
        let mut all = vec![first];
        for file in &FILES[1..] {
            let other = &others[file.key];
            let ink = |text: &str| Color32::from_hex(text).expect("couleur de la salle");
            let dress = |room: &Room| Room {
                fire: other.fire,
                lights: other.lights.clone(),
                halo: ink(&other.halo),
                dusk: ink(&other.dusk),
                ..room.clone()
            };
            let both = Both {
                wide: dress(&all[0].wide),
                tall: dress(&all[0].tall),
            };
            all.push(both);
        }
        all
    });
    let both = all.get(usize::from(which)).unwrap_or(&all[0]);
    if tall { &both.tall } else { &both.wide }
}

/// Les gradins des spectateurs (voir `tools/gen-gradins.py`) : ceux de gauche, dont ceux
/// de droite sont le reflet.
#[derive(serde::Deserialize)]
pub struct Bleachers {
    /// Où poser l'image, en parts de celle de la salle.
    #[serde(rename = "cadre")]
    frame: [f32; 4],
    #[serde(rename = "places")]
    seats: Vec<Spot>,
}

impl Bleachers {
    /// La place numéro `n`, un côté puis l'autre, les meilleures d'abord.
    pub fn seat(&self, n: usize) -> Option<Spot> {
        let [x, y, z] = *self.seats.get(n / 2)?;
        Some([if n.is_multiple_of(2) { x } else { -x }, y, z])
    }
}

/// Les gradins de la salle en largeur, ou de celle en hauteur.
pub fn bleachers(tall: bool) -> &'static Bleachers {
    #[derive(serde::Deserialize)]
    struct Both {
        #[serde(rename = "large")]
        wide: Bleachers,
        #[serde(rename = "haut")]
        tall: Bleachers,
    }
    static BOTH: OnceLock<Both> = OnceLock::new();
    let both = BOTH.get_or_init(|| {
        let plan = scenes::game("gradins.json").expect("plan des gradins");
        serde_json::from_slice(plan).expect("plan des gradins")
    });
    if tall { &both.tall } else { &both.wide }
}

/// Où s'assoient les autres, selon leur nombre : toujours en face et bien répartis.
pub fn seating(others: usize) -> &'static [usize] {
    match others {
        0 => &[],
        1 => &[4],
        2 => &[3, 5],
        3 => &[2, 4, 6],
        4 => &[2, 3, 5, 6],
        5 => &[2, 3, 4, 5, 6],
        6 => &[1, 2, 3, 5, 6, 7],
        7 => &[1, 2, 3, 4, 5, 6, 7],
        _ => &[0, 1, 2, 3, 4, 5, 6, 7],
    }
}

/// Le tour de la table : des points, et la distance parcourue jusqu'à chacun.
pub struct Rail<'a> {
    view: &'a View,
    points: Vec<(f32, Spot)>,
}

impl Rail<'_> {
    /// Où l'on est à l'écran après cette part du tour, de 0 à 1.
    pub fn at(&self, k: f32) -> Pos2 {
        let all = self.points.last().map_or(0.0, |(far, _)| *far);
        let to = k.clamp(0.0, 1.0) * all;
        let next = self.points.partition_point(|(far, _)| *far < to);
        let next = next.clamp(1, self.points.len() - 1);
        let ((from, a), (far, b)) = (self.points[next - 1], self.points[next]);
        let part = (to - from) / (far - from).max(1e-6);
        let mix = |i: usize| a[i] + (b[i] - a[i]) * part;
        self.view.at([mix(0), mix(1), mix(2)])
    }

    /// La direction du bord à cet endroit, à l'écran.
    pub fn along(&self, k: f32) -> egui::Vec2 {
        (self.at(k + 0.012) - self.at(k - 0.012)).normalized()
    }
}

impl Room {
    /// La table est plus large que profonde.
    pub fn is_wide(&self) -> bool {
        self.edge[0] > self.edge[1]
    }
}

/// La salle posée dans la fenêtre.
#[derive(Clone, Copy)]
pub struct View {
    pub image: Rect,
    pub room: &'static Room,
}

impl View {
    /// L'image couvre la zone, sans jamais couper les joueurs.
    pub fn cover(area: Rect, room: &'static Room) -> Self {
        let ratio = room.size[0] / room.size[1];
        let wide = (area.width().max(area.height() * ratio))
            .min(area.width() / room.safe[0])
            .min(area.height() / room.safe[1] * ratio);
        let size = vec2(wide, wide / ratio);
        let spare = area.size() - size;
        // Trop basse, elle laisse son vide en bas, sous les boutons.
        let down = if spare.y > 0.0 { 0.0 } else { 0.6 };
        let image = Rect::from_min_size(area.min + spare * vec2(0.5, down), size);
        Self { image, room }
    }

    pub fn at(&self, [x, y, z]: Spot) -> Pos2 {
        let [u, v, w] = self
            .room
            .camera
            .map(|r| r[0] * x + r[1] * y + r[2] * z + r[3]);
        self.image.min + vec2(u / w, v / w) * self.image.size()
    }

    /// Une unité de la salle, à cet endroit de l'écran.
    pub fn unit(&self, [x, y, z]: Spot) -> f32 {
        self.at([x + 0.5, y, z]).x - self.at([x - 0.5, y, z]).x
    }

    /// Un point du tapis.
    pub fn felt(&self, [x, y]: [f32; 2]) -> Pos2 {
        self.at([x, y, FELT])
    }

    fn uv(&self, at: Pos2) -> Pos2 {
        ((at - self.image.min) / self.image.size()).to_pos2()
    }

    /// La salle entière, ou sa part de lumière.
    pub fn ground(&self, p: &egui::Painter, texture: &TextureHandle, tint: Color32) {
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.image(texture.id(), self.image, all, tint);
    }

    /// Les gradins, des deux côtés.
    pub fn stands(&self, p: &egui::Painter, texture: &TextureHandle, plan: &Bleachers) {
        let [x0, y0, x1, y1] = plan.frame;
        for (a, b, u) in [(x0, x1, 0.0), (1.0 - x1, 1.0 - x0, 1.0)] {
            let at = |x, y| self.image.min + vec2(x, y) * self.image.size();
            let uv = Rect::from_min_max(pos2(u, 0.0), pos2(1.0 - u, 1.0));
            let rect = Rect::from_min_max(at(a, y0), at(b, y1));
            p.image(texture.id(), rect, uv, Color32::WHITE);
        }
    }

    /// Le bourrelet de la table, dont on fait le tour depuis ma place.
    pub fn rail(&self) -> Rail<'_> {
        const STEPS: usize = 240;
        let [a, b, z] = self.room.edge;
        let (r, long) = (a.min(b) - 0.36, (a - b).abs());
        let mut points: Vec<(f32, Spot)> = Vec::with_capacity(STEPS + 1);
        for n in 0..=STEPS {
            let (sin, cos) = (n as f32 / STEPS as f32 * TAU - PI / 2.0).sin_cos();
            // Le tour commence et finit au milieu du bord, devant moi.
            let side = if n % STEPS == 0 { 0.0 } else { cos.signum() };
            let (dx, dy) = if a > b {
                (long * side, 0.0)
            } else {
                (0.0, long * sin.signum())
            };
            let at = [r * cos + dx, r * sin + dy, z + 0.06];
            let far = points.last().map_or(0.0, |(far, last)| {
                far + (at[0] - last[0]).hypot(at[1] - last[1])
            });
            points.push((far, at));
        }
        Rail { view: self, points }
    }

    /// La table seule, repeinte devant ceux qui sont assis derrière.
    pub fn table(&self, p: &egui::Painter, texture: &TextureHandle, tint: Color32) {
        let [a, b, z] = self.room.edge;
        // Le grand axe suit la largeur ou la profondeur de la salle.
        let (r, long) = (a.min(b), (a - b).abs());
        let mut mesh = Mesh::with_texture(texture.id());
        let mut add = |at: Pos2| {
            mesh.vertices.push(Vertex {
                pos: at,
                uv: self.uv(at),
                color: tint,
            });
        };
        add(self.at([0.0, 0.0, z]));
        const STEPS: u32 = 96;
        for n in 0..STEPS {
            let (sin, cos) = (n as f32 / STEPS as f32 * TAU).sin_cos();
            let (dx, dy) = if a > b { (long, 0.0) } else { (0.0, long) };
            let x = r * cos + dx * cos.signum();
            let y = r * sin + dy * sin.signum();
            add(self.at([x, y, z]));
        }
        for n in 0..STEPS {
            mesh.add_triangle(0, 1 + n, 1 + (n + 1) % STEPS);
        }
        p.add(mesh);
    }
}

/// Les images d'une salle.
pub struct Scene {
    pub ground: TextureHandle,
    pub glow: TextureHandle,
}

/// Les cartes et les jetons.
pub struct Kit {
    cards: TextureHandle,
    chips: TextureHandle,
}

/// Ce qui se prépare à part, puis reste prêt.
pub(super) enum Slot<T> {
    Empty,
    Coming(Receiver<Option<T>>),
    Ready(Arc<T>),
}

impl<T: Send + 'static> Slot<T> {
    /// Ce qui est prêt. Sinon, le prépare sans faire attendre l'affichage.
    pub(super) fn get(
        &mut self,
        ctx: &egui::Context,
        make: impl FnOnce(&egui::Context) -> Option<T> + Send + 'static,
    ) -> Option<Arc<T>> {
        if let Slot::Empty = self {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(make(&ctx));
                ctx.request_repaint();
            });
            *self = Slot::Coming(rx);
        }
        if let Slot::Coming(rx) = self
            && let Ok(Some(done)) = rx.try_recv()
        {
            *self = Slot::Ready(Arc::new(done));
        }
        match self {
            Slot::Ready(t) => Some(t.clone()),
            _ => None,
        }
    }
}

struct Store {
    kit: Slot<Kit>,
    /// Un lieu en petit, sur la carte de son jeu.
    /// Et les images du village.
    small: HashMap<&'static str, Slot<TextureHandle>>,
    /// Les cartes du refuge, en entier, et les fonds des mini-jeux.
    whole: HashMap<&'static str, Slot<TextureHandle>>,
    things: Slot<Things>,
    /// Les salles et les décors ouverts, par leur nom.
    scenes: HashMap<&'static str, Slot<Scene>>,
}

fn store(ctx: &egui::Context) -> Arc<Mutex<Store>> {
    ctx.data_mut(|d| {
        let id = egui::Id::new("salle de poker");
        d.get_temp_mut_or_insert_with(id, || {
            Arc::new(Mutex::new(Store {
                kit: Slot::Empty,
                small: HashMap::new(),
                whole: HashMap::new(),
                things: Slot::Empty,
                scenes: HashMap::new(),
            }))
        })
        .clone()
    })
}

/// Rend la mémoire des salles et des cartes, une fois la partie finie.
pub fn leave(ctx: &egui::Context) {
    if let Ok(mut s) = store(ctx).lock() {
        s.scenes.clear();
        s.kit = Slot::Empty;
        s.whole.clear();
        s.things = Slot::Empty;
        s.small
            .retain(|name, _| !name.starts_with("village-") || name.contains("mini"));
    }
}

fn picture(name: &str) -> Option<image::RgbaImage> {
    let all = image::load_from_memory(scenes::game(name)?).ok()?;
    Some(all.to_rgba8())
}

/// Une salle ou un décor, d'après le nom de son image.
pub fn scene(ctx: &egui::Context, name: &'static str) -> Option<Arc<Scene>> {
    let store = store(ctx);
    let mut s = store.lock().ok()?;
    let slot = s.scenes.entry(name).or_insert(Slot::Empty);
    slot.get(ctx, move |ctx| {
        let open = |name: &str, light: bool| {
            let one = picture(name)?;
            let size = [one.width() as usize, one.height() as usize];
            // Une lumière s'ajoute à ce qu'elle éclaire : elle ne cache rien.
            let alpha = if light { 0 } else { 255 };
            let color = |p: &image::Rgba<u8>| {
                Color32::from_rgba_premultiplied(p.0[0], p.0[1], p.0[2], alpha)
            };
            let image = egui::ColorImage::new(size, one.pixels().map(color).collect());
            Some(ctx.load_texture("salle", image, egui::TextureOptions::LINEAR))
        };
        Some(Scene {
            ground: open(&format!("{name}.webp"), false)?,
            glow: open(&format!("{name}-feu.webp"), true)?,
        })
    })
}

fn kit(ctx: &egui::Context) -> Option<Arc<Kit>> {
    let store = store(ctx);
    let mut s = store.lock().ok()?;
    s.kit.get(ctx, |ctx| {
        let open = |name: &str| {
            let one = picture(name)?;
            let size = [one.width() as usize, one.height() as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &one);
            // Les cartes se voient bien plus petites que leur dessin.
            let fine = egui::TextureOptions {
                mipmap_mode: Some(egui::TextureFilter::Linear),
                ..egui::TextureOptions::LINEAR
            };
            Some(ctx.load_texture(name, image, fine))
        };
        Some(Kit {
            cards: open("cartes.webp")?,
            chips: open("jetons.webp")?,
        })
    })
}

fn whole(ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
    let one = picture(name)?;
    let size = [one.width() as usize, one.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &one);
    // Les cartes du village se voient aussi bien plus petites que leur dessin.
    let shrunk = ["roles", "tetes", "tombe", "lune"];
    let mipmap_mode =
        (shrunk.iter().any(|n| name.contains(n))).then_some(egui::TextureFilter::Linear);
    let fine = egui::TextureOptions {
        mipmap_mode,
        ..egui::TextureOptions::LINEAR
    };
    Some(ctx.load_texture(name, image, fine))
}

/// Une image du jeu, une fois prête.
pub fn image(ctx: &egui::Context, name: &'static str) -> Option<Arc<TextureHandle>> {
    let store = store(ctx);
    let mut s = store.lock().ok()?;
    let slot = s.small.entry(name).or_insert(Slot::Empty);
    slot.get(ctx, move |ctx| whole(ctx, name))
}

fn whole_once(ctx: &egui::Context, name: &'static str) -> Option<Arc<TextureHandle>> {
    let store = store(ctx);
    let mut s = store.lock().ok()?;
    let slot = s.whole.entry(name).or_insert(Slot::Empty);
    slot.get(ctx, move |ctx| whole(ctx, name))
}

/// La carte où l'on joue, une fois prête.
pub fn chart(ctx: &egui::Context, place: refuge::Place) -> Option<Arc<TextureHandle>> {
    let name = match place {
        refuge::Place::Refuge => "refuge.webp",
        refuge::Place::Lighthouse => "phare.webp",
        refuge::Place::Station => "gare.webp",
    };
    whole_once(ctx, name)
}

/// Le fond d'un mini-jeu, par le nom de son image.
pub fn ground(ctx: &egui::Context, name: &'static str) -> Option<Arc<TextureHandle>> {
    whole_once(ctx, name)
}

/// Les objets des mini-jeux (voir `tools/gen-corvees.py`).
pub struct Things {
    pub sheet: TextureHandle,
    plan: ThingPlan,
}

#[derive(serde::Deserialize)]
struct ThingPlan {
    /// Points de l'image par point du plateau.
    #[serde(rename = "finesse")]
    fine: f32,
    #[serde(rename = "taille")]
    size: [f32; 2],
    #[serde(rename = "objets")]
    all: HashMap<String, [f32; 4]>,
}

impl ThingPlan {
    fn read() -> Option<Self> {
        serde_json::from_slice(scenes::game("corvees.json")?).ok()
    }
}

/// Cet objet est-il sur la planche ?
#[cfg(test)]
pub fn has_thing(name: &str) -> bool {
    static PLAN: OnceLock<Option<ThingPlan>> = OnceLock::new();
    let plan = PLAN.get_or_init(ThingPlan::read);
    plan.as_ref().is_some_and(|p| p.all.contains_key(name))
}

impl Things {
    /// Où est cet objet dans l'image, et sa taille sur le plateau.
    pub fn find(&self, name: &str) -> Option<(Rect, egui::Vec2)> {
        let [x, y, w, h] = *self.plan.all.get(name)?;
        let [all_w, all_h] = self.plan.size;
        let uv = |x: f32, y: f32| pos2(x / all_w, y / all_h);
        let part = Rect::from_min_max(uv(x, y), uv(x + w, y + h));
        Some((part, vec2(w, h) / self.plan.fine))
    }
}

pub fn things(ctx: &egui::Context) -> Option<Arc<Things>> {
    let store = store(ctx);
    let mut s = store.lock().ok()?;
    s.things.get(ctx, |ctx| {
        let one = picture("corvees.webp")?;
        let size = [one.width() as usize, one.height() as usize];
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &one);
        // Ils se voient souvent plus petits que leur image.
        let fine = egui::TextureOptions {
            mipmap_mode: Some(egui::TextureFilter::Linear),
            ..egui::TextureOptions::LINEAR
        };
        Some(Things {
            sheet: ctx.load_texture("corvees", image, fine),
            plan: ThingPlan::read()?,
        })
    })
}

/// Un lieu en petit (`salle-mini.webp`), qui remplit ce cadre aux coins ronds.
pub fn backdrop(p: &egui::Painter, rect: Rect, round: f32, name: &'static str) {
    cover(p, rect, round, name, Color32::from_gray(170));
}

/// Une image qui remplit ce cadre sans se déformer, teintée.
pub fn cover(p: &egui::Painter, rect: Rect, round: f32, name: &'static str, tint: Color32) {
    let Some(small) = image(p.ctx(), name) else {
        return;
    };
    let size = small.size_vec2();
    let shown = rect.height() / rect.width() * size.x / size.y;
    let (w, h) = (1f32.min(1.0 / shown), 1f32.min(shown));
    let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(w, h));
    let shape = egui::epaint::RectShape::filled(rect, round, tint);
    p.add(shape.with_texture(small.id(), uv));
}

/// La planche des cartes : colonnes et rangées (voir `tools/gen-cartes.py`).
const SHEET: [f32; 2] = [13.0, 6.0];
/// Une case par rapport à sa carte : elle garde un bord vide autour d'elle.
const CELL: f32 = 240.0 / 230.0;
/// Hauteur d'une carte pour une largeur de 1.
pub const HIGH: f32 = 340.0 / 240.0;

/// La case d'une carte sur la planche.
fn cell(card: Card, english: bool) -> [u8; 2] {
    if card == HIDDEN {
        return [12, 4];
    }
    let (rank, suit) = (card / 4, card % 4);
    match rank {
        9..=11 if english => [suit * 3 + rank - 9, 4],
        _ => [rank.min(12), suit],
    }
}

/// Une carte. `to` donne l'endroit de chaque point, de -0,5 à 0,5 sur sa largeur
/// et sa hauteur : la carte suit la perspective de la table.
pub fn card(p: &egui::Painter, card: Card, lit: bool, to: impl Fn(f32, f32) -> Pos2) {
    // Le contour de la carte, un peu plus large qu'elle.
    let outline = |grow: f32| -> Vec<Pos2> {
        let (rx, ry) = (0.142, 0.142 / HIGH);
        let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
        let round = corners.iter().enumerate().flat_map(|(n, (sx, sy))| {
            (0..=5).map(move |step| {
                let a = (n as f32 + step as f32 / 5.0) * PI / 2.0;
                let x = sx * (0.5 - rx) + rx * a.cos();
                let y = sy * (0.5 - ry) + ry * a.sin();
                (x * (1.0 + grow), y * (1.0 + grow / HIGH))
            })
        });
        round.map(|(x, y)| to(x, y)).collect()
    };
    let high = to(0.0, 0.5).y - to(0.0, -0.5).y;
    let shade = outline(0.03)
        .into_iter()
        .map(|q| q + vec2(0.0, high * 0.045));
    let dark = Color32::from_black_alpha(80);
    p.add(Shape::convex_polygon(shade.collect(), dark, Stroke::NONE));
    if lit {
        let edge = outline(0.13);
        p.add(Shape::convex_polygon(edge, theme::HEART, Stroke::NONE));
    }
    let Some(kit) = kit(p.ctx()) else {
        let paper = Color32::from_rgb(0xff, 0xf6, 0xe9);
        p.add(Shape::convex_polygon(outline(0.0), paper, Stroke::NONE));
        return;
    };
    let [col, row] = cell(card, lang() == Lang::En).map(f32::from);
    let mut mesh = Mesh::with_texture(kit.cards.id());
    const N: u32 = 5;
    for j in 0..=N {
        for i in 0..=N {
            let (x, y) = (i as f32 / N as f32, j as f32 / N as f32);
            mesh.vertices.push(Vertex {
                pos: to((x - 0.5) * CELL, (y - 0.5) * CELL),
                uv: pos2((col + x) / SHEET[0], (row + y) / SHEET[1]),
                color: Color32::WHITE,
            });
        }
    }
    for j in 0..N {
        for i in 0..N {
            let a = j * (N + 1) + i;
            let b = a + N + 1;
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
    }
    p.add(mesh);
}

/// Une carte à plat devant les yeux.
pub fn held(p: &egui::Painter, center: Pos2, w: f32, angle: f32, face: Card, lit: bool) {
    let (sin, cos) = angle.sin_cos();
    card(p, face, lit, |x, y| {
        let (x, y) = (x * w, y * w * HIGH);
        center + vec2(x * cos - y * sin, x * sin + y * cos)
    });
}

/// Une carte posée sur la table, un peu relevée vers nous par `tilt`.
pub fn laid(
    p: &egui::Painter,
    view: &View,
    [x, y, z]: Spot,
    (w, angle, tilt): (f32, f32, f32),
    face: Card,
    lit: bool,
) {
    let ((sin, cos), (up, flat)) = (angle.sin_cos(), tilt.sin_cos());
    let h = w * HIGH;
    card(p, face, lit, |u, v| {
        let (dx, dy) = (u * w * cos - v * h * sin, u * w * sin + v * h * cos);
        view.at([x + dx, y - dy * flat, z + (h / 2.0 - dy) * up])
    });
}

/// Le jeton du donneur, dans la bande des jetons.
pub const DEALER: usize = 5;
/// Valeur des jetons, du plus grand au plus petit, et leur case.
const CHIPS: [(u32, usize); 5] = [(1000, 4), (500, 1), (100, 0), (50, 3), (10, 2)];

/// Un jeton de rayon `r`, vu comme ceux de la table.
pub fn chip(p: &egui::Painter, center: Pos2, r: f32, which: usize) {
    let Some(kit) = kit(p.ctx()) else { return };
    // L'image fait 2,12 rayons de large, aux trois quarts en hauteur.
    let size = vec2(r * 2.12, r * 1.59);
    let uv = Rect::from_min_max(
        pos2(which as f32 / 6.0, 0.0),
        pos2((which + 1) as f32 / 6.0, 1.0),
    );
    let rect = Rect::from_center_size(center, size);
    p.image(kit.chips.id(), rect, uv, Color32::WHITE);
}

/// Les jetons qui font cette somme : des piles d'au plus cinq, trois au plus.
fn piles(mut n: u32) -> Vec<Vec<usize>> {
    let mut all = vec![];
    for (value, which) in CHIPS {
        let count = (n / value).min(9);
        n -= (n / value) * value;
        all.extend(std::iter::repeat_n(which, count as usize));
    }
    if all.is_empty() {
        all.push(CHIPS[4].1);
    }
    all.truncate(15);
    all.chunks(5).map(<[usize]>::to_vec).collect()
}

/// La demi-largeur de ces piles, en rayons d'un jeton.
pub fn wide(n: u32) -> f32 {
    piles(n).len() as f32 * 1.04
}

/// Des jetons empilés, posés ici. `r` : rayon d'un jeton.
pub fn stacks(p: &egui::Painter, at: Pos2, r: f32, n: u32) {
    let piles = piles(n);
    let wide = r * 2.08;
    let left = at.x - wide * (piles.len() - 1) as f32 / 2.0;
    for (i, pile) in piles.iter().enumerate() {
        let foot = pos2(left + i as f32 * wide, at.y);
        let shade = Rect::from_center_size(foot + vec2(r * 0.18, r * 0.22), vec2(2.3, 1.4) * r);
        p.add(egui::epaint::EllipseShape::filled(
            shade.center(),
            shade.size() / 2.0,
            Color32::from_black_alpha(70),
        ));
        for (k, which) in pile.iter().enumerate() {
            // Une pile faite à la main n'est jamais bien droite.
            let off = ((k * 7 + i * 3) % 5) as f32 - 2.0;
            chip(
                p,
                foot + vec2(off * r * 0.025, -(k as f32) * r * 0.245),
                r,
                *which,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_at_the_table_stays_in_sight() {
        for size in [
            vec2(1160.0, 740.0),
            vec2(1900.0, 760.0),
            vec2(980.0, 780.0),
            vec2(760.0, 700.0),
            vec2(640.0, 760.0),
            vec2(380.0, 440.0),
        ] {
            let area = Rect::from_min_size(pos2(40.0, 90.0), size);
            let room = room(0, is_tall(size));
            let view = View::cover(area, room);
            assert_eq!(room.places.len(), 8);
            for place in &room.places {
                for at in [place.cards, place.bet, place.button] {
                    assert!(area.contains(view.felt(at)), "{size:?} {at:?}");
                }
            }
            for i in seating(7) {
                assert!(area.contains(view.at(room.places[*i].seat)), "{size:?} {i}");
            }
            // Le fond est plus loin, donc plus petit et plus haut.
            let (far, near) = ([0.0, 3.0, FELT], [0.0, -3.0, FELT]);
            assert!(view.at(far).y < view.at(near).y);
            assert!(view.unit(far) < view.unit(near));
        }
    }

    #[test]
    fn onlookers_sit_inside_the_room() {
        for size in [
            vec2(1160.0, 740.0),
            vec2(1900.0, 760.0),
            vec2(980.0, 780.0),
            vec2(640.0, 760.0),
            vec2(380.0, 440.0),
        ] {
            let area = Rect::from_min_size(pos2(40.0, 90.0), size);
            let tall = is_tall(size);
            let (view, plan) = (View::cover(area, room(0, tall)), bleachers(tall));
            let seats: Vec<Spot> = (0..).map_while(|n| plan.seat(n)).collect();
            assert!(seats.len() >= super::super::stands::BENCH);
            // Les premiers arrivés se voient toujours en entier.
            for at in &seats[..4] {
                let (foot, r) = (view.at(*at), view.unit(*at) * GUEST);
                let flame = Rect::from_min_max(foot - vec2(r, r * 2.2), foot + vec2(r, 0.0));
                assert!(area.contains_rect(flame), "{size:?} {at:?}");
            }
            assert_eq!(view.at(seats[0]).y, view.at(seats[1]).y);
        }
        for name in ["gradins-large.webp", "gradins-haut.webp"] {
            assert!(picture(name).is_some());
        }
    }

    #[test]
    fn every_room_has_its_pictures() {
        let size = |name: &str| picture(name).unwrap().dimensions();
        for which in 0..ROOMS {
            let files = files(which);
            assert_eq!(size(files.small), size("salle-mini.webp"));
            for tall in [false, true] {
                // Le jeu se pose sur chacune comme sur le salon.
                let (name, first) = (files.ground(tall), FILES[0].ground(tall));
                for end in [".webp", "-feu.webp"] {
                    let (one, other) = (format!("{name}{end}"), format!("{first}{end}"));
                    assert_eq!(size(&one), size(&other), "{one}");
                }
                let ((w, h), (a, b)) = (size(files.stands(tall)), size(FILES[0].stands(tall)));
                assert!(w.abs_diff(a) <= 1 && h.abs_diff(b) <= 1, "{name}");
                assert!(!room(which, tall).lights.is_empty());
            }
        }
        // Une salle d'une version à venir.
        assert_eq!(files(200).key, "salon");
        assert_eq!(room(200, false).halo, gold());
    }

    #[test]
    fn every_card_has_its_own_picture() {
        for english in [false, true] {
            let mut seen: Vec<_> = (0..52).map(|c| cell(c, english)).collect();
            seen.push(cell(HIDDEN, english));
            for (i, one) in seen.iter().enumerate() {
                assert!(f32::from(one[0]) < SHEET[0] && f32::from(one[1]) < SHEET[1]);
                assert!(!seen[..i].contains(one));
            }
        }
        for name in ["cartes.webp", "jetons.webp", "salle-mini.webp"] {
            assert!(picture(name).is_some());
        }
    }

    #[test]
    fn chips_add_up() {
        assert_eq!(piles(0), [[2]]);
        assert_eq!(piles(160), [[0, 3, 2]]);
        let big = piles(12_890);
        assert!(big.len() <= 3 && big.iter().all(|p| p.len() <= 5));
    }
}

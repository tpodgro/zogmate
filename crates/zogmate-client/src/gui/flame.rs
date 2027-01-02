//! La flamme de chacun : un contour calculé à chaque image, jamais étiré ni
//! tourné. Les mêmes nombres donnent toujours le même contour.
//!
//! Repère : posée sur `y = 368`, centrée sur `x = 199`, corps d'environ 286 de
//! large. Une flamme tient dans un cadre de 360 sur 380 qui commence en (20, 0),
//! et ses mèches en débordent quand elle parle fort.

use super::carved;
use super::gum::{self, Gum};
use super::hide::{Hide, Hull, Ink, Line, dense, halves};
use super::skin::{self, Axis, Drawn, Eyes, Hold, Piece, Seen, Side, Skin, When};
use super::theme::{INK, mix};
use super::tools::Art;
use eframe::egui::{self, Color32, Pos2, Vec2, epaint::Mesh, pos2, vec2};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, LazyLock, Mutex};

pub const BASE: f32 = 368.0;
pub const CX: f32 = 199.0;

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn cl(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Une mèche : bout, angle du bout, demi-ouverture et rayon du bout (degrés).
pub type Lock = [f32; 5];

struct Hair {
    name: &'static str,
    /// Largeur du corps.
    wide: f32,
    locks: &'static [Lock],
    /// Creux entre deux mèches.
    dips: &'static [[f32; 2]],
}

/// Dix coiffures. La première est celle de la mascotte : personne ne la porte.
const HAIRS: [Hair; 10] = [
    Hair {
        name: "Mascotte",
        wide: 1.0,
        locks: &[
            [170.0, 27.0, -35.0, 30.0, 11.0],
            [278.0, 61.0, -10.0, 28.0, 13.0],
        ],
        dips: &[[244.0, 88.0]],
    },
    Hair {
        name: "Trident",
        wide: 1.0,
        locks: &[
            [112.0, 66.0, -34.0, 22.0, 11.0],
            [212.0, 2.0, 12.0, 20.0, 12.0],
            [300.0, 88.0, 34.0, 24.0, 11.0],
        ],
        dips: &[[148.0, 112.0], [262.0, 116.0]],
    },
    Hair {
        name: "Vague",
        wide: 1.02,
        locks: &[
            [112.0, 98.0, -30.0, 26.0, 10.0],
            [262.0, 26.0, 62.0, 24.0, 12.0],
        ],
        dips: &[[138.0, 122.0]],
    },
    Hair {
        name: "Goutte",
        wide: 0.95,
        locks: &[[186.0, -14.0, -22.0, 17.0, 11.0]],
        dips: &[],
    },
    Hair {
        name: "Couronne",
        wide: 1.03,
        locks: &[
            [84.0, 108.0, -34.0, 24.0, 10.0],
            [150.0, 24.0, -26.0, 20.0, 12.0],
            [236.0, 62.0, -8.0, 24.0, 12.0],
            [312.0, 102.0, 26.0, 24.0, 10.0],
        ],
        dips: &[[110.0, 134.0], [204.0, 110.0], [282.0, 124.0]],
    },
    Hair {
        name: "Fourche",
        wide: 1.0,
        locks: &[
            [122.0, 10.0, -36.0, 21.0, 12.0],
            [284.0, 46.0, 30.0, 24.0, 12.0],
        ],
        dips: &[[214.0, 122.0]],
    },
    Hair {
        name: "Balayée",
        wide: 1.0,
        locks: &[
            [104.0, 42.0, -66.0, 22.0, 12.0],
            [218.0, 58.0, -52.0, 22.0, 12.0],
            [300.0, 98.0, -34.0, 24.0, 11.0],
        ],
        dips: &[[190.0, 96.0], [276.0, 122.0]],
    },
    Hair {
        name: "Brasier",
        wide: 1.05,
        locks: &[
            [74.0, 130.0, -42.0, 24.0, 9.0],
            [122.0, 72.0, -30.0, 22.0, 11.0],
            [192.0, -4.0, -16.0, 19.0, 12.0],
            [266.0, 48.0, 8.0, 22.0, 12.0],
            [326.0, 114.0, 36.0, 24.0, 10.0],
        ],
        dips: &[[98.0, 146.0], [154.0, 110.0], [238.0, 98.0], [300.0, 136.0]],
    },
    Hair {
        name: "Bougie",
        wide: 0.88,
        locks: &[
            [212.0, -22.0, 24.0, 16.0, 10.0],
            [270.0, 96.0, 28.0, 26.0, 10.0],
        ],
        dips: &[[250.0, 116.0]],
    },
    Hair {
        name: "Braise",
        wide: 1.08,
        locks: &[
            [140.0, 60.0, -38.0, 28.0, 13.0],
            [244.0, 84.0, 20.0, 30.0, 12.0],
        ],
        dips: &[[204.0, 110.0]],
    },
];

/// Nom d'une silhouette, de 1 à `SHAPES`.
pub fn shape_name(shape: u8) -> &'static str {
    HAIRS.get(shape as usize).map_or("", |h| h.name)
}

/// Un œil : une boule d'encre que des paupières droites coupent.
#[derive(Clone, Copy)]
pub struct Eye {
    /// Rayon ; à zéro, l'œil est fermé et rit.
    r: f32,
    /// Part cachée par la paupière du haut, puis par la joue.
    lid: f32,
    cheek: f32,
    /// Au-dessus de zéro, le coin extérieur tombe : le regard est doux.
    tilt: f32,
    pupil: f32,
}

/// Un visage : deux yeux, une bouche au repos et ce qui le rend unique.
struct Look {
    eyes: [Eye; 2],
    /// Demi-largeur, sourire (de -1 à 1), travers et ouverture au repos.
    mouth: [f32; 4],
    extra: Extra,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    None,
    Blush,
    Fangs,
    Tongue,
    /// Un seul œil, au milieu.
    One,
    /// Bouches de la tenue.
    Cat,
    Rabbit,
    Grin,
    Lips,
    /// Au repos, elle n'a que le dessin du catalogue.
    Blank,
}

pub const fn eye(r: f32, lid: f32, cheek: f32, tilt: f32, pupil: f32) -> Eye {
    Eye {
        r,
        lid,
        cheek,
        tilt,
        pupil,
    }
}

const fn look(eyes: [Eye; 2], mouth: [f32; 4], extra: Extra) -> Look {
    Look { eyes, mouth, extra }
}

pub const LAUGH: Eye = eye(0.0, 0.0, 0.0, 0.0, 0.0);
pub const ROUND: Eye = eye(42.0, 0.0, 0.0, 0.0, 20.0);
const SLY: Eye = eye(44.0, 0.28, 0.18, 2.0, 19.0);
const SHY: Eye = eye(39.0, 0.0, 0.0, 0.0, 23.0);
const WOW: Eye = eye(45.0, 0.0, 0.0, 0.0, 14.0);
const COOL: Eye = eye(46.0, 0.37, 0.0, -5.0, 22.0);
pub const BITE: Eye = eye(43.0, 0.12, 0.0, 0.0, 18.0);
const DREAM: Eye = eye(43.0, 0.36, 0.0, 6.0, 20.0);
const GRUMPY: Eye = eye(43.0, 0.30, 0.0, -11.0, 18.0);

/// Les visages que donne une identité, ou choisis avant que l'atelier ne sépare les
/// yeux et la bouche, dans l'ordre de `zogmate_proto::FACES`.
const LOOKS: [Look; 11] = [
    // Joyeux.
    look([ROUND; 2], [36.0, 1.0, 0.0, 0.0], Extra::None),
    // Rieur.
    look([LAUGH; 2], [40.0, 0.9, 0.0, 0.55], Extra::None),
    // Malicieux.
    look([SLY; 2], [34.0, 0.7, 1.0, 0.0], Extra::None),
    // Timide.
    look([SHY; 2], [15.0, 0.9, 0.0, 0.0], Extra::Blush),
    // Étonné.
    look([WOW; 2], [13.0, 0.0, 0.0, 0.5], Extra::None),
    // Blasé.
    look([COOL; 2], [26.0, 0.1, 0.7, 0.0], Extra::None),
    // Taquin.
    look([ROUND, LAUGH], [34.0, 0.9, 0.0, 0.0], Extra::Tongue),
    // Cyclope.
    look([ROUND; 2], [32.0, 0.9, 0.0, 0.0], Extra::One),
    // Croqueur.
    look([BITE; 2], [42.0, 0.8, 0.0, 0.0], Extra::Fangs),
    // Rêveur.
    look([DREAM; 2], [20.0, 0.8, 0.0, 0.0], Extra::None),
    // Grognon.
    look([GRUMPY; 2], [28.0, -0.8, 0.0, 0.0], Extra::None),
];

/// Ceux qu'une identité peut donner d'office : les plus gais.
const GIVEN: [u8; 10] = [1, 2, 3, 4, 5, 7, 9, 10, 1, 7];

/// La flamme d'une personne : sa coiffure, retouchée par son identité.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    wide: f32,
    mirror: bool,
    phase: f32,
    locks: Vec<Lock>,
    dips: Vec<[f32; 2]>,
    /// Son visage, de 1 à `FACES`.
    face: u8,
    skin: Skin,
}

impl Form {
    /// Visage de cette flamme, de 1 à `FACES`.
    pub fn face(&self) -> u8 {
        self.face
    }

    /// La mascotte de Zogmate : une silhouette que personne ne peut porter.
    pub fn mascot() -> Self {
        let hair = &HAIRS[0];
        Self {
            wide: hair.wide,
            mirror: false,
            phase: 0.0,
            locks: hair.locks.to_vec(),
            dips: hair.dips.to_vec(),
            face: 1,
            skin: Skin::default(),
        }
    }

    /// Silhouette que donne une identité quand on n'en a pas choisi.
    pub fn natural(key: &str) -> u8 {
        let locks = Self::new(key, 0).locks;
        let same = |h: &Hair| {
            h.locks.len() == locks.len() && h.locks.iter().zip(&locks).all(|(a, b)| a[3] == b[3])
        };
        let found = HAIRS.iter().skip(1).position(same);
        found.map_or(1, |i| i as u8 + 1)
    }

    /// Une même clé donne toujours la même flamme. `shape` porte la silhouette
    /// et le visage (voir `zogmate_proto::SHAPES`) ; zéro, pour l'un ou l'autre,
    /// quand la personne n'a pas choisi.
    pub fn new(key: &str, shape: u8) -> Self {
        let (shape, face) = zogmate_proto::split_shape(shape);
        let mut h = 2166136261u32;
        for c in key.chars() {
            h = (h ^ c as u32).wrapping_mul(16777619);
        }
        let mut next = || {
            h = (h ^ (h >> 15)).wrapping_mul(2246822519);
            h ^= h >> 13;
            (h as f64 / 4294967296.0) as f32
        };
        next();
        let hair = if (1..HAIRS.len()).contains(&(shape as usize)) {
            &HAIRS[shape as usize]
        } else {
            &HAIRS[1 + (next() * 9.0) as usize % 9]
        };
        let wide = hair.wide * (1.0 + (next() - 0.5) * 0.05);
        let mirror = next() < 0.5;
        let phase = next() * TAU;
        let mut around = |v: f32, by: f32| v + (next() - 0.5) * by;
        let locks = hair
            .locks
            .iter()
            .map(|&[x, y, a, o, r]| [around(x, 14.0), around(y, 20.0), around(a, 12.0), o, r]);
        let locks = locks.collect();
        let dips = hair.dips.iter();
        let dips = dips.map(|&[x, y]| [around(x, 6.0), around(y, 10.0)]);
        let dips = dips.collect();
        let face = if (1..=LOOKS.len()).contains(&usize::from(face)) {
            face
        } else {
            GIVEN[(next() * GIVEN.len() as f32) as usize % GIVEN.len()]
        };
        Self {
            wide,
            mirror,
            phase,
            locks,
            dips,
            face,
            skin: Skin::default(),
        }
    }

    /// La même, avec sa tenue (voir `zogmate_proto::skin`).
    pub fn dressed(mut self, skin: &[u8]) -> Self {
        self.skin = Skin::new(skin);
        skin::with_cut(&mut self.wide, &mut self.locks, &mut self.dips, self.skin);
        skin::with_locks(&mut self.locks, &mut self.dips, self.skin);
        skin::tuck(&mut self.locks, &mut self.dips, self.skin);
        self
    }

    /// Ce qui dépasse de son pied, en part de sa taille (voir [`skin::hang`]).
    pub fn hang(&self, sag: f32) -> f32 {
        skin::hang(self.skin, sag)
    }

    /// Un seul œil, au milieu : le visage Cyclope sans yeux choisis, ou ses yeux.
    fn one_eyed(&self) -> bool {
        let look = &LOOKS[usize::from(self.face).clamp(1, LOOKS.len()) - 1];
        match self.skin.get(zogmate_proto::skin::EYES) {
            0 => look.extra == Extra::One,
            eyes => eyes == zogmate_proto::skin::CYCLOPS,
        }
    }
}

/// Ce que dit le visage.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Mood {
    #[default]
    Calm,
    Talking,
    /// Micro coupé : un pansement sur la bouche, mèches un peu plus basses.
    Mute,
    /// Son coupé : yeux serrés, mèches rabattues.
    Deaf,
    /// Endormi : le corps s'affaisse, une seule mèche veille, et des Z montent.
    Away,
}

/// Tenue d'une flamme. On passe d'une pose à l'autre en les mélangeant.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    /// Hauteur de la mèche la plus haute, puis des autres.
    tall: f32,
    others: f32,
    /// Les bouts retombent.
    fold: f32,
    /// Le corps s'étale.
    pub sag: f32,
    /// Ampleur du mouvement au repos.
    lively: f32,
}

impl Pose {
    pub fn of(mood: Mood) -> Self {
        let (tall, others, fold, sag, lively) = match mood {
            Mood::Calm | Mood::Talking => (1.0, 1.0, 0.0, 0.0, 1.0),
            Mood::Mute => (0.8, 0.66, 0.05, 0.02, 0.7),
            Mood::Deaf => (0.62, 0.62, 1.0, 0.03, 0.3),
            Mood::Away => (0.42, 0.0, 0.9, 0.13, 0.5),
        };
        Self {
            tall,
            others,
            fold,
            sag,
            lively,
        }
    }

    /// Mèches raccourcies : le volume que je laisse à cette personne.
    pub fn lowered(mut self, by: f32) -> Self {
        self.tall *= 1.0 - by;
        self.others *= 1.0 - by;
        self
    }

    pub fn toward(self, to: Self, k: f32) -> Self {
        Self {
            tall: lerp(self.tall, to.tall, k),
            others: lerp(self.others, to.others, k),
            fold: lerp(self.fold, to.fold, k),
            sag: lerp(self.sag, to.sag, k),
            lively: lerp(self.lively, to.lively, k),
        }
    }
}

/// Réglages d'un instant.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// Secondes ; 0 donne la pose fixe.
    pub t: f32,
    /// Niveau de la voix, de 0 à 1.
    pub level: f32,
    pub pose: Pose,
    /// 0 : éteinte, 1 : là.
    pub life: f32,
    /// Penchée vers quelqu'un.
    pub lean: f32,
    /// Mèches hérissées par un poke.
    pub shock: f32,
    /// Il crie, de 0 à 1 : la flamme grandit et tremble, la bouche s'ouvre.
    pub shout: f32,
    /// Sa bulle de chewing-gum, s'il en a une.
    pub gum: Gum,
}

impl Default for Now {
    fn default() -> Self {
        Self {
            t: 0.0,
            level: 0.0,
            pose: Pose::of(Mood::Calm),
            life: 1.0,
            lean: 0.0,
            shock: 0.0,
            shout: 0.0,
            gum: Gum::default(),
        }
    }
}

type P = [f32; 2];
/// Un point de départ, puis des courbes de Bézier.
struct Curve(P, Vec<[P; 3]>);

fn dir(x: f32, y: f32) -> P {
    let d = x.hypot(y).max(1e-6);
    [x / d, y / d]
}

fn mid(a: P, b: P) -> P {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

struct Tip {
    x: f32,
    y: f32,
    angle: f32,
    open: f32,
    round: f32,
    /// À quel point la mèche est sortie du corps.
    out: f32,
    h: f32,
    height: f32,
    cycle: f32,
    q: f32,
}

/// Ce qui fait le volume d'une flamme : ses mèches, le haut et la largeur du corps.
struct Bones {
    tips: Vec<Tip>,
    roof: f32,
    wide: f32,
}

/// Le contour, puis les flammèches qui s'en détachent.
fn trace(a: &Form, now: Now) -> Vec<Curve> {
    grow(a, now).0
}

/// L'onde qui monte de la base d'une flamme vers ses pointes : lente au repos, rapide
/// avec la voix.
fn swell(phase: f32, now: Now, y: f32, q: f32) -> f32 {
    let t = now.t;
    let l = now.level + now.shout * 0.45;
    cl(t)
        * (now.pose.lively
            * (0.62 * (t * 2.3 + y * 0.017 + q + phase).sin()
                + 0.38 * (t * 3.7 + y * 0.029 + q * 1.7).sin())
            + l * 1.25 * (t * 9.4 + y * 0.024 + q * 1.3 + phase).sin())
}

/// La demi-largeur du corps, à gauche puis à droite de x = 200. En volume, il
/// n'ondule pas.
pub fn sides(wide: f32, phase: f32, now: Now, solid: bool) -> [f32; 2] {
    let g = wide * (1.0 + now.pose.sag * 0.4);
    let y = 232.0 + now.pose.sag * 120.0;
    if solid {
        return [146.0 * g; 2];
    }
    [
        200.0 - CX + 143.0 * g - 3.0 * swell(phase, now, y, 0.0),
        CX - 200.0 + 143.0 * g + 3.0 * swell(phase, now, y, 3.0),
    ]
}

fn grow(a: &Form, now: Now) -> (Vec<Curve>, Bones) {
    let Now {
        t,
        level: l,
        pose: p,
        lean,
        shock,
        shout,
        ..
    } = now;
    // Un cri pousse la voix au-delà de son maximum, et hérisse les mèches.
    let l = l + shout * 0.45;
    let shock = shock + shout * (0.55 + 0.35 * (t * 21.0).sin());
    let v = cl(now.life);
    let body = 1.0 - (1.0 - cl(v / 0.62)).powi(2);
    let on = cl(t);
    let awake = on * p.lively;
    let wave = |y: f32, q: f32| swell(a.phase, now, y, q);
    let y0 = lerp(352.0, 232.0 + p.sag * 120.0, body);
    let roof = lerp(346.0, 128.0 + p.sag * 330.0, body);
    let g = a.wide * lerp(0.42, 1.0, body) * (1.0 + p.sag * 0.4);
    let left = [
        CX - 143.0 * g + wave(y0, 0.0) * 3.0,
        y0 + 4.0 + wave(y0, 2.0) * 4.0,
    ];
    let right = [
        CX + 143.0 * g + wave(y0, 3.0) * 3.0,
        y0 - 6.0 + wave(y0, 5.0) * 4.0,
    ];
    let up = |y: f32, h: f32| roof - (128.0 - y) * h * body;
    // Sans mèche, le dessus du corps est un dôme : hauteur et pente à cet endroit.
    let dome = |x: f32| {
        let e = ((x - CX) / (143.0 * g)).clamp(-0.96, 0.96);
        let slope = e.asin() * (y0 - roof) / (143.0 * g).max(60.0);
        (
            (1.0 - (1.0 - e * e).sqrt()) * (y0 - roof) * 0.9,
            slope.to_degrees() * 0.8,
        )
    };
    let top = (0..a.locks.len())
        .min_by(|&i, &j| a.locks[i][1].total_cmp(&a.locks[j][1]))
        .unwrap_or(0);
    let tip = |(i, &[x, y, angle, open, round]): (usize, &Lock)| {
        let n = i as f32;
        let side = (x - CX) / 143.0;
        let q = a.phase + n * 2.4;
        let period = 1.05 + 0.17 * ((i * 5 + 3) % 4) as f32;
        let f = (t / period + n * 0.37 + a.phase).rem_euclid(1.0);
        // Chaque mèche a son rythme : elle grimpe, lâche une flammèche, retombe.
        let climb = if f < 0.6 {
            (f / 0.6 * PI / 2.0).sin()
        } else {
            ((f - 0.6) / 0.4 * PI / 2.0).cos()
        };
        let reach = (100.0 / (128.0 - y).max(1.0)).min(1.0);
        let breath = awake * (0.09 * (t * 1.9 + q).sin() + 0.06 * (t * 3.1 + q * 2.1).sin())
            + on * l * reach * (0.12 + 0.62 * climb * (0.55 + 0.45 * (t * 4.3 + q).sin().powi(2)));
        let grown = cl((v - 0.42 - n * 0.06) / 0.42);
        let kept = if i == top { p.tall } else { p.others };
        let h = ((kept + breath * lerp(0.5, 1.0, p.lively) + shock * 0.4) * grown).max(0.0);
        let height = ((128.0 - y) * h).max(0.0);
        let s = cl(h * 1.55);
        let b = wave(y, n * 2.1);
        let x = CX
            + (x - CX) * g * lerp(0.84, 1.0, s)
            + b * (4.0 + height * 0.105) * lerp(0.4, 1.0, s)
            + lean * height * 0.6
            + p.fold * s * side * 26.0
            + shock * side * 34.0;
        let z = dome(x);
        let bent = if side == 0.0 { 0.4 } else { side };
        Tip {
            x,
            y: up(y, h) + p.fold * s * side.abs() * 14.0 + z.0 * (1.0 - s),
            angle: lerp(
                z.1,
                angle
                    + wave(y - 60.0, n * 2.1) * (13.0 + l * 9.0)
                    + lean * 30.0
                    + p.fold * bent * 70.0,
                s,
            ),
            open: lerp(86.0, open, s),
            round: round * lerp(0.6, 1.0, s),
            out: s,
            h,
            height,
            cycle: f,
            q,
        }
    };
    let tips: Vec<Tip> = a.locks.iter().enumerate().map(tip).collect();
    let dip = |(i, &[x, y]): (usize, &[f32; 2])| {
        let (a, b) = (&tips[i], &tips[i + 1]);
        let n = i as f32;
        let s = a.out.min(b.out);
        let x = CX
            + (x - CX) * g * lerp(0.84, 1.0, s)
            + wave(y, n * 2.1 + 1.0) * (5.0 + l * 5.0)
            + lean * 8.0;
        let z = dome(x);
        let open = up(y, ((a.h + b.h) / 2.0).min(1.05)) + l * 20.0 * on + wave(y, n + 4.0) * 4.0;
        let bare = |t: &Tip| t.y - dome(t.x).0 * (1.0 - t.out);
        let (low, high) = (a.x.min(b.x) + 6.0, a.x.max(b.x) - 6.0);
        (
            [
                x.min(high).max(low.min(high)),
                z.0 * (1.0 - s) + open.max(bare(a).max(bare(b)) + 16.0 * s),
            ],
            s,
            z.1.to_radians(),
        )
    };
    let dips: Vec<(P, f32, f32)> = a.dips.iter().enumerate().map(dip).collect();

    let toward = |a: f32| {
        let a = a.to_radians();
        [a.sin(), -a.cos()]
    };
    let mut curves: Vec<[P; 3]> = Vec::new();
    // Un bord : une courbe coupée en deux, dont le milieu suit l'onde. Le nombre
    // de points ne change jamais.
    let edge = |curves: &mut Vec<[P; 3]>, from: P, a: P, b: P, to: P, q: f32| {
        let d = (to[0] - from[0]).hypot(to[1] - from[1]);
        let p1 = [from[0] + a[0] * d * 0.45, from[1] + a[1] * d * 0.45];
        let p2 = [to[0] - b[0] * d * 0.42, to[1] - b[1] * d * 0.42];
        let (m1, m, m3) = (mid(from, p1), mid(p1, p2), mid(p2, to));
        let (q1, q2) = (mid(m1, m), mid(m, m3));
        let at = mid(q1, q2);
        let z = dir(q2[0] - q1[0], q2[1] - q1[1]);
        let sway = (d * 0.05).min(8.0) * wave(at[1], q);
        let turn = wave(at[1] + 50.0, q) * 0.09 * cl(d / 60.0);
        let n = [-z[1] * sway, z[0] * sway];
        let tangent = |r: P, s: f32| {
            let far = (r[0] - at[0]).hypot(r[1] - at[1]);
            [
                n[0] + r[0] - z[1] * s * turn * far,
                n[1] + r[1] + z[0] * s * turn * far,
            ]
        };
        curves.push([m1, tangent(q1, -1.0), [at[0] + n[0], at[1] + n[1]]]);
        curves.push([tangent(q2, 1.0), m3, to]);
    };
    let start = [CX - 3.0, BASE];
    curves.push([
        [CX - 3.0 - 86.0 * g, BASE],
        [left[0], lerp(BASE, left[1], 0.42)],
        left,
    ]);
    let (mut from, mut leave) = (left, [0.0, -1.0]);
    for (i, m) in tips.iter().enumerate() {
        let (a1, a2) = (m.angle + m.open, m.angle - m.open);
        let (u1, u2) = (toward(a1), toward(a2));
        let c = |a: f32| a.to_radians().cos() * m.round;
        let s = |a: f32| a.to_radians().sin() * m.round;
        let p1 = [m.x - c(a1), m.y + m.round - s(a1)];
        let p2 = [m.x + c(a2), m.y + m.round + s(a2)];
        let k = m.round * 4.0 / 3.0 * ((180.0 - 2.0 * m.open) / 4.0).to_radians().tan();
        let q = i as f32 * 2.1;
        edge(&mut curves, from, leave, u1, p1, q);
        curves.push([
            [p1[0] + u1[0] * k, p1[1] + u1[1] * k],
            [p2[0] + u2[0] * k, p2[1] + u2[1] * k],
            p2,
        ]);
        let back = [-u2[0], -u2[1]];
        match dips.get(i) {
            Some(&(to, s, slope)) => {
                let (cos, sin) = (slope.cos(), slope.sin());
                let arrive = dir(lerp(cos, 0.28, s), lerp(sin, 0.96, s));
                edge(&mut curves, p2, back, arrive, to, q + 0.8);
                from = to;
                leave = dir(lerp(cos, 0.62, s), lerp(sin, -0.78, s));
            }
            None => edge(&mut curves, p2, back, [0.0, 1.0], right, q + 0.8),
        }
    }
    curves.push([
        [right[0], lerp(right[1], BASE, 0.6)],
        [CX - 3.0 + 88.0 * g, BASE],
        start,
    ]);
    let mut out = vec![Curve(start, curves)];

    // Flammèches : le bout se détache, monte et s'éteint.
    let strong = cl((l - 0.42) * 2.4) * on * v;
    if strong > 0.02 || (v < 1.0 && v > 0.55) {
        for (i, m) in tips.iter().enumerate() {
            if (m.height < 34.0 && v == 1.0) || m.cycle < 0.5 {
                continue;
            }
            let k = (m.cycle - 0.5) / 0.5;
            let side = (a.locks[i][0] - CX) / 143.0;
            let least: f32 = if v < 1.0 { 0.7 } else { 0.0 };
            let s = ((k * 4.0).min(1.0) * PI / 2.0).sin()
                * (1.0 - k).powf(0.8)
                * (15.0 + (m.height * 0.1).min(14.0))
                * strong.max(least);
            if s < 1.0 {
                continue;
            }
            let x = m.x
                + m.angle.to_radians().sin() * 10.0
                + (k * 6.0 + m.q).sin() * 10.0 * k
                + side * k * 16.0
                + lean * 40.0 * k;
            let y = m.y + 8.0 - k * 92.0;
            let w = wave(y, i as f32) * s * 0.35;
            let head = [x + w, y - s * 2.0];
            out.push(Curve(
                head,
                vec![
                    [
                        [x + s * 0.2 + w * 0.6, y - s * 1.05],
                        [x + s * 0.95, y - s * 0.6],
                        [x + s * 0.95, y + s * 0.1],
                    ],
                    [
                        [x + s * 0.95, y + s * 0.7],
                        [x + s * 0.5, y + s],
                        [x, y + s],
                    ],
                    [
                        [x - s * 0.5, y + s],
                        [x - s * 0.95, y + s * 0.7],
                        [x - s * 0.95, y + s * 0.1],
                    ],
                    [
                        [x - s * 0.95, y - s * 0.6],
                        [x - s * 0.2 + w * 0.6, y - s * 1.05],
                        head,
                    ],
                ],
            ));
        }
    }
    if a.mirror {
        for Curve(start, curves) in &mut out {
            start[0] = 398.0 - start[0];
            for p in curves.iter_mut().flatten() {
                p[0] = 398.0 - p[0];
            }
        }
    }
    let bones = Bones {
        tips,
        roof,
        wide: g,
    };
    (out, bones)
}

/// Découpe une courbe en segments ; `steps` par courbe de Bézier.
fn flatten(curve: &Curve, steps: usize, out: &mut Vec<Pos2>) {
    out.clear();
    let mut from = curve.0;
    for &[a, b, to] in &curve.1 {
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let at = |i: usize| from[i] * k[0] + a[i] * k[1] + b[i] * k[2] + to[i] * k[3];
            let p = pos2(at(0), at(1));
            if out.last().is_none_or(|l| l.distance_sq(p) > 0.04) {
                out.push(p);
            }
        }
        from = to;
    }
    if out.len() > 1 && out[0].distance_sq(out[out.len() - 1]) < 0.04 {
        out.pop();
    }
}

/// Le même tracé avec moins de points : aucun de ceux qu'on retire n'était à plus de
/// `slack` du trait qui reste. En petit, un dessin détaillé en a dix par pixel.
fn thinned(points: Vec<Pos2>, closed: bool, slack: f32) -> Vec<Pos2> {
    let n = points.len();
    if n < 5 {
        return points;
    }
    let mut kept = vec![false; n];
    // Un contour se coupe en deux : son début, et ce qui en est le plus loin.
    let from_start = |i: &usize| points[*i].distance_sq(points[0]);
    let far = |a: &usize, b: &usize| from_start(a).total_cmp(&from_start(b));
    let half = if closed {
        (1..n).max_by(far).unwrap_or(n - 1)
    } else {
        n - 1
    };
    let end = if closed { n } else { n - 1 };
    let mut left = vec![(0, half), (half, end)];
    while let Some((a, b)) = left.pop() {
        kept[a % n] = true;
        kept[b % n] = true;
        let (from, to) = (points[a % n], points[b % n]);
        let along = to - from;
        let long = along.length_sq().max(1e-9);
        let off = |i: usize| {
            let k = ((points[i] - from).dot(along) / long).clamp(0.0, 1.0);
            points[i].distance_sq(from + along * k)
        };
        let worst = (a + 1..b).map(|i| (off(i), i));
        if let Some((off, i)) = worst.max_by(|p, q| p.0.total_cmp(&q.0))
            && off > slack * slack
        {
            left.push((a, i));
            left.push((i, b));
        }
    }
    let mut kept = kept.into_iter();
    let mut points = points;
    points.retain(|_| kept.next().unwrap_or(true));
    points
}

/// Remplit un contour quelconque, bord adouci compris. egui ne sait remplir que
/// des formes sans creux.
pub fn fill(mesh: &mut Mesh, points: &[Pos2], color: Color32, feather: f32) {
    filled(mesh, points, color, feather);
}

/// Combien d'indices font son bord adouci : ils viennent avant ceux de l'intérieur.
fn filled(mesh: &mut Mesh, points: &[Pos2], color: Color32, feather: f32) -> usize {
    let n = points.len();
    if n < 3 {
        return 0;
    }
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    // Toujours dans le même sens.
    let pts: Vec<Pos2> = if area < 0.0 {
        points.iter().rev().copied().collect()
    } else {
        points.to_vec()
    };
    let start = (mesh.vertices.len(), mesh.indices.len());
    let first = start.0 as u32;
    mesh.reserve_vertices(n * 2);
    mesh.reserve_triangles(n * 3 - 2);
    let normal = |a: Pos2, b: Pos2| {
        let v = (b - a).normalized();
        vec2(v.y, -v.x)
    };
    let mut before = normal(pts[n - 1], pts[0]);
    for i in 0..n {
        let b = pts[i];
        let after = normal(b, pts[if i + 1 == n { 0 } else { i + 1 }]);
        let out = before + after;
        before = after;
        let out = out / out.length_sq().max(0.6) * feather;
        mesh.colored_vertex(b - out, color);
        mesh.colored_vertex(b + out, Color32::TRANSPARENT);
    }
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        let (a, b) = (first + i * 2, first + j * 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    // Sans creux, chaque coin est une oreille : le résultat est cet éventail, inutile de
    // chercher. C'est le cas des ronds et des traits, de loin les plus nombreux.
    if round(&pts) {
        let last = n as u32 - 1;
        for i in 1..last {
            mesh.add_triangle(first + last * 2, first + (i - 1) * 2, first + i * 2);
        }
        return n * 6;
    }
    if ears(mesh, first, &pts) {
        return n * 6;
    }
    mesh.vertices.truncate(start.0);
    mesh.indices.truncate(start.1);
    swept(mesh, &pts, color, feather)
}

/// Remplit l'intérieur de ce contour en retirant ses oreilles une à une. Faux s'il se
/// recoupe : ses triangles déborderaient alors de la forme.
fn ears(mesh: &mut Mesh, first: u32, pts: &[Pos2]) -> bool {
    /// Ce qu'on peut couvrir de trop sans que cela se voie, en points carrés.
    const SLACK: f32 = 0.5;
    let n = pts.len();
    let mut wrong = 0.0;
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b - a).x * (c - a).y - (b - a).y * (c - a).x;
    let mut left: Vec<u32> = (0..n as u32).collect();
    let mut i = 0;
    let mut missed = 0;
    while left.len() > 3 {
        let m = left.len();
        let (ia, ib, ic) = (left[(i + m - 1) % m], left[i % m], left[(i + 1) % m]);
        let (a, b, c) = (pts[ia as usize], pts[ib as usize], pts[ic as usize]);
        let turn = cross(a, b, c);
        let ear = (-1e-6..=1e-6).contains(&turn)
            || turn > 0.0
                && !left.iter().any(|&k| {
                    let p = pts[k as usize];
                    // Un point posé sur un coin de l'oreille n'est pas dedans.
                    p != a
                        && p != b
                        && p != c
                        && cross(a, b, p) >= 0.0
                        && cross(b, c, p) >= 0.0
                        && cross(c, a, p) >= 0.0
                });
        // Un contour qui se touche n'a parfois plus d'oreille franche : on
        // retire alors le plus petit coin plutôt que de laisser un trou.
        if !ear && missed >= m {
            let size = |j: usize| {
                let at = |k: usize| pts[left[k % m] as usize];
                cross(at(j + m - 1), at(j), at(j + 1)).abs()
            };
            let j = (0..m)
                .min_by(|&a, &b| size(a).total_cmp(&size(b)))
                .unwrap_or(0);
            wrong += size(j) / 2.0;
            if wrong > SLACK {
                return false;
            }
            left.remove(j);
            missed = 0;
            i = j.saturating_sub(1);
            continue;
        }
        if ear {
            mesh.add_triangle(first + ia * 2, first + ib * 2, first + ic * 2);
            left.remove(i % m);
            missed = 0;
            i = i.saturating_sub(1);
        } else {
            missed += 1;
            i = (i + 1) % m;
        }
    }
    if let [a, b, c] = left[..] {
        mesh.add_triangle(first + a * 2, first + b * 2, first + c * 2);
        let turn = cross(pts[a as usize], pts[b as usize], pts[c as usize]);
        wrong += (-turn).max(0.0) / 2.0;
    }
    wrong <= SLACK
}

/// Remplit un contour qui se recoupe : en tournant, un dessin se replie au bord de la
/// flamme. On le tranche à chaque coin et à chaque croisement ; entre deux coupes, ses bords
/// ne se croisent plus. Est plein ce que le contour entoure, comme dans un navigateur. Rend
/// la même chose que `filled`.
fn swept(mesh: &mut Mesh, pts: &[Pos2], color: Color32, feather: f32) -> usize {
    /// Deux coupes plus proches n'en font qu'une.
    const NEAR: f32 = 0.02;
    let n = pts.len();
    let side = |i: usize| (pts[i], pts[(i + 1) % n]);
    // Un bord s'adoucit vers le dehors. Là où le contour revient sur ses pas, ou passe à
    // l'intérieur de la forme, il n'y a pas de bord.
    let empty = |p: Pos2| {
        let around = (0..n).map(side).map(|(a, b)| {
            let right = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) > 0.0;
            match (a.y <= p.y, b.y <= p.y) {
                (true, false) if right => 1,
                (false, true) if !right => -1,
                _ => 0,
            }
        });
        around.sum::<i32>() == 0
    };
    let before = mesh.indices.len();
    for (a, b) in (0..n).map(side) {
        let out = (b - a).normalized().rot90() * feather;
        let (middle, step) = (a.lerp(b, 0.5), out * 0.5);
        let out = match (empty(middle + step), empty(middle - step)) {
            (true, false) => out,
            (false, true) => -out,
            _ => continue,
        };
        let corner = mesh.vertices.len() as u32;
        for p in [a, b] {
            mesh.colored_vertex(p, color);
            mesh.colored_vertex(p + out, Color32::TRANSPARENT);
        }
        mesh.add_triangle(corner, corner + 1, corner + 2);
        mesh.add_triangle(corner + 2, corner + 1, corner + 3);
    }
    let rim = mesh.indices.len() - before;
    let mut cuts: Vec<f32> = pts.iter().map(|p| p.y).collect();
    for i in 0..n {
        let (a, b) = side(i);
        let (left, right) = (a.x.min(b.x), a.x.max(b.x));
        let (top, low) = (a.y.min(b.y), a.y.max(b.y));
        for j in i + 1..n {
            let (c, d) = side(j);
            if c.y.max(d.y) <= top
                || c.y.min(d.y) >= low
                || c.x.max(d.x) < left
                || c.x.min(d.x) > right
            {
                continue;
            }
            let (along, other, gap) = (b - a, d - c, c - a);
            let turn = along.x * other.y - along.y * other.x;
            let (s, t) = (
                (gap.x * other.y - gap.y * other.x) / turn,
                (gap.x * along.y - gap.y * along.x) / turn,
            );
            if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
                cuts.push(a.y + along.y * s);
            }
        }
    }
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|b, a| *b - *a < NEAR);
    let rank = |y: f32| cuts.partition_point(|c| *c <= y).saturating_sub(1);
    // Chaque bord, dans les tranches qu'il traverse : où il y entre, où il en sort, son sens.
    let mut bands: Vec<Vec<(f32, f32, i32)>> = vec![Vec::new(); cuts.len()];
    for i in 0..n {
        let (a, b) = side(i);
        let (high, low, way) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
        let at = |y: f32| lerp(high.x, low.x, cl((y - high.y) / (low.y - high.y)));
        for k in rank(high.y)..rank(low.y) {
            bands[k].push((at(cuts[k]), at(cuts[k + 1]), way));
        }
    }
    for (band, y) in bands.iter_mut().zip(cuts.windows(2)) {
        band.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        let (mut around, mut from) = (0, (0.0, 0.0));
        for &(top, low, way) in band.iter() {
            if around == 0 {
                from = (top, low);
            }
            around += way;
            if around != 0 || (top - from.0).max(low - from.1) < feather * 0.6 {
                continue;
            }
            let corner = mesh.vertices.len() as u32;
            for (x, y) in [(from.0, y[0]), (top, y[0]), (low, y[1]), (from.1, y[1])] {
                mesh.colored_vertex(pos2(x, y), color);
            }
            mesh.add_triangle(corner, corner + 1, corner + 2);
            mesh.add_triangle(corner, corner + 2, corner + 3);
        }
    }
    rim
}

/// Ce qui reste d'un contour du bon côté d'une ligne, où `inside` est positif. Un
/// contour creux peut y laisser plusieurs morceaux.
fn halved(points: &[Pos2], along: egui::Vec2, inside: impl Fn(Pos2) -> f32) -> Vec<Vec<Pos2>> {
    let n = points.len();
    let within = |i: usize| inside(points[i % n]) >= 0.0;
    let Some(first) = (0..n).find(|&i| !within(i) && within(i + 1)) else {
        return if n > 0 && within(0) {
            vec![points.to_vec()]
        } else {
            Vec::new()
        };
    };
    let crossing = |i: usize| {
        let (p, q) = (points[i % n], points[(i + 1) % n]);
        let (from, to) = (inside(p), inside(q));
        p.lerp(q, from / (from - to))
    };
    // Chaque passage du bon côté, de la ligne à la ligne.
    let mut chains: Vec<Vec<Pos2>> = Vec::new();
    for i in first..first + n {
        match (within(i), within(i + 1)) {
            (false, true) => chains.push(vec![crossing(i), points[(i + 1) % n]]),
            (true, true) => chains.last_mut().unwrap().push(points[(i + 1) % n]),
            (true, false) => chains.last_mut().unwrap().push(crossing(i)),
            _ => {}
        }
    }
    // Le long de la ligne, le contour est plein entre deux passages, une fois sur deux.
    let mut ends: Vec<(f32, usize, bool)> = (chains.iter().enumerate())
        .flat_map(|(i, c)| [(c[0], i, true), (c[c.len() - 1], i, false)])
        .map(|(p, i, start)| (p.to_vec2().dot(along), i, start))
        .collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let next = |chain: usize| {
        let at = ends.iter().position(|e| (e.1, e.2) == (chain, false))?;
        let (_, other, start) = ends[at ^ 1];
        start.then_some(other)
    };
    let mut out = Vec::new();
    for start in 0..chains.len() {
        let (mut whole, mut at) = (Vec::new(), start);
        while !chains[at].is_empty() {
            whole.append(&mut chains[at]);
            at = next(at).unwrap_or(start);
        }
        if whole.len() > 2 {
            out.push(whole);
        }
    }
    out
}

/// Ce qu'une facette garde d'un contour : `facet` n'a pas de creux, `outline` peut en
/// avoir.
fn clipped(outline: &[Pos2], facet: &[Pos2]) -> Vec<Vec<Pos2>> {
    let sides = || facet.iter().zip(facet.iter().cycle().skip(1));
    let area: f32 = sides().map(|(a, b)| a.x * b.y - b.x * a.y).sum();
    let mut left = vec![outline.to_vec()];
    for (a, b) in sides() {
        let side = (*b - *a) * area.signum();
        let inside = |p: Pos2| side.x * (p - *a).y - side.y * (p - *a).x;
        left = (left.iter())
            .flat_map(|points| halved(points, side, inside))
            .collect();
    }
    left
}

/// Ce qui éclaire une flamme dans un lieu. Le relief vient de là : le corps est
/// traité comme un volume rond, que le ciel éclaire par le haut et le feu de
/// camp par le côté.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light {
    /// Teinte de la lumière du lieu : 1 partout quand elle est blanche.
    pub sky: [f32; 3],
    /// Force de cette lumière, de 0 (nuit noire) à 1 (plein jour).
    pub day: f32,
    /// Vers le feu, à l'écran, et s'il est derrière la flamme.
    pub fire: egui::Vec2,
    pub behind: bool,
    /// Force du feu, de 0 à 1.
    pub warm: f32,
    /// La flamme éclaire elle-même quand elle parle, de 0 à 1.
    pub own: f32,
}

impl Light {
    /// Couleur du corps à cet endroit du repère de la flamme.
    fn on(&self, color: Color32, at: Pos2, low: f32) -> Color32 {
        // La boule du corps ; au-dessus, les mèches prolongent son arrondi.
        let middle = 246.0 + low * 0.5;
        let x = ((at.x - CX) / 158.0).clamp(-0.94, 0.94);
        let y = (at.y - middle) / if at.y < middle { 215.0 } else { 134.0 };
        let y = y.clamp(-0.9, 0.94);
        let z = (1.0 - x * x - y * y).max(0.05).sqrt();
        let lit = |l: [f32; 3]| x * l[0] + y * l[1] + z * l[2];
        // Le ciel, en haut à gauche ; l'ombre propre, douce, à l'opposé.
        let top = lit([-0.42, -0.70, 0.58]).max(0.0);
        let bright = 0.90 + 0.14 * self.day;
        let own = 0.45 * self.own;
        let shade = (0.52 + 0.64 * top) * bright;
        let shade = lerp(shade, 1.04, own);
        // Le pied se perd dans l'ombre du siège.
        let foot = cl((at.y - 300.0) / 68.0);
        let shade = shade * (1.0 - 0.20 * foot * foot * (1.0 - own));
        // Le feu : de face pour ceux d'en face, un liseré quand il est derrière.
        let [fx, fy] = [self.fire.x, self.fire.y];
        let warm = if self.behind {
            let rim = (1.0 - z).powf(1.6) * (x * fx + y * fy + 0.25).max(0.0);
            1.5 * rim
        } else {
            0.95 * lit([fx * 0.8, fy * 0.8, 0.45]).max(0.0).powf(1.4)
        } * self.warm;
        // Un reflet mat, là où la lumière du ciel frappe de face.
        let gloss = lit([-0.36, -0.52, 0.775]).max(0.0).powi(16) * 0.17 * (0.6 + 0.4 * self.day);
        // L'ombre garde un peu de la couleur du lieu, la lumière aussi.
        let part = 0.22 * (1.0 - own);
        let glow = [1.0, 0.56, 0.24];
        let body = [color.r(), color.g(), color.b()];
        let out: [u8; 3] = std::array::from_fn(|i| {
            let c = f32::from(body[i]) / 255.0;
            let sky = lerp(1.0, self.sky[i], part);
            let v = c * shade * sky + (c * 0.55 + 0.20) * glow[i] * warm;
            ((v + (1.0 - v).max(0.0) * gloss).clamp(0.0, 1.0) * 255.0) as u8
        });
        Color32::from_rgb(out[0], out[1], out[2])
    }

    /// Couleur d'un accessoire, d'un seul ton par pièce. L'ombre du corps rendrait grise
    /// une aile sur deux : à gauche et à droite, la même lumière.
    fn on_piece(&self, color: Color32, at: Pos2, low: f32) -> Color32 {
        let other = pos2(2.0 * CX - at.x, at.y);
        mix(self.on(color, at, low), self.on(color, other, low), 0.5)
    }

    /// Couleur d'une barbe. Elle est au pied, là où l'ombre du corps ferait gris un
    /// poil blanc : elle garde l'essentiel de la couleur choisie. Des ailes aussi.
    fn on_hair(&self, color: Color32, at: Pos2, low: f32) -> Color32 {
        mix(self.on_piece(color, at, low), color, 0.85)
    }
}

/// Remplit un contour dont la couleur change d'un point à l'autre. Les grands
/// triangles sont coupés par le milieu de leur plus long côté, toujours le même
/// des deux côtés d'une arête : aucun joint ne se voit.
fn fill_lit(
    mesh: &mut Mesh,
    points: &[Pos2],
    color: impl Fn(Pos2) -> Color32,
    feather: f32,
    largest: f32,
) {
    let mut flat = Mesh::default();
    let edge = filled(&mut flat, points, Color32::WHITE, feather);
    let first = mesh.vertices.len() as u32;
    for v in &flat.vertices {
        let inside = v.color != Color32::TRANSPARENT;
        mesh.colored_vertex(v.pos, if inside { color(v.pos) } else { v.color });
    }
    let (rim, inner) = flat.indices.split_at(edge);
    for t in rim.as_chunks::<3>().0 {
        mesh.add_triangle(first + t[0], first + t[1], first + t[2]);
    }
    let mut halves: HashMap<(u32, u32), u32> = HashMap::new();
    let mut left: Vec<[u32; 3]> = (inner.as_chunks::<3>().0.iter())
        .map(|t| [first + t[0], first + t[1], first + t[2]])
        .collect();
    let limit = largest * largest;
    while let Some([a, b, c]) = left.pop() {
        let at = |i: u32| mesh.vertices[i as usize].pos;
        let sides = [(a, b, c), (b, c, a), (c, a, b)];
        let long = |s: &(u32, u32, u32)| at(s.0).distance_sq(at(s.1));
        let longest = sides.into_iter().max_by(|p, q| long(p).total_cmp(&long(q)));
        let Some((p, q, r)) = longest.filter(|s| long(s) > limit) else {
            mesh.add_triangle(a, b, c);
            continue;
        };
        let middle = at(p).lerp(at(q), 0.5);
        let m = *halves.entry((p.min(q), p.max(q))).or_insert_with(|| {
            let next = mesh.vertices.len() as u32;
            mesh.colored_vertex(middle, color(middle));
            next
        });
        left.push([p, m, r]);
        left.push([m, q, r]);
    }
}

/// Ce contour, dans le sens de `fill`, tourne-t-il toujours du même côté, et une seule fois ?
fn round(pts: &[Pos2]) -> bool {
    let n = pts.len();
    let side = |i: usize| pts[(i + 1) % n] - pts[i];
    let mut last = side(n - 1);
    let mut turn = 0.0;
    for i in 0..n {
        let next = side(i);
        let (cross, dot) = (last.x * next.y - last.y * next.x, last.dot(next));
        if cross <= 1e-6 || dot < 0.0 && n > 4 {
            return false;
        }
        // Un tour complet passe une seule fois de la gauche à la droite.
        turn += f32::from(u8::from(last.x < 0.0 && next.x >= 0.0));
        last = next;
    }
    turn == 1.0
}

/// Où se posent les yeux.
#[derive(Clone, Copy, Default, Debug)]
pub struct Gaze {
    /// De -1 à 1 : direction du regard.
    pub x: f32,
    pub y: f32,
    /// Le visage se lève vers un écran, de 0 à 1.
    pub aim: f32,
    /// Paupières fermées le temps d'un clignement.
    pub blink: bool,
}

/// Une flamme entière. `at` : le point où elle est posée ; `size` : largeur de
/// son cadre de 400 unités, en points.
pub struct Flame<'a> {
    pub form: &'a Form,
    pub now: Now,
    pub mood: Mood,
    pub color: Color32,
    pub gaze: Gaze,
    /// De dos : on ne voit pas le visage.
    pub back: bool,
    /// Pendant un demi-tour, ce qu'il reste à tourner, en radians : jamais plus
    /// d'un quart de tour, car `back` change au moment où elle est de profil.
    pub spin: f32,
    /// La lumière du lieu. Sans elle, la flamme est d'une seule couleur.
    pub light: Option<Light>,
}

/// Une flamme en volume, prête pour la carte graphique (voir `solid.rs`). Le
/// rayon du corps vaut 1, `y` monte et `z` vient vers nous.
#[derive(Clone, Copy, Default, Debug)]
pub struct Volume {
    /// Pour chaque mèche : son bout, le point qui la courbe et son pied, avec
    /// le rayon du bout, celui du pied et sa présence.
    pub tips: [[f32; 4]; 5],
    pub bends: [[f32; 4]; 5],
    pub roots: [[f32; 4]; 5],
    pub count: usize,
    /// Demi-axes du corps, et le coussin sous lui.
    pub body: [f32; 3],
    pub floor: f32,
    /// Centre du corps à l'écran, et longueur d'une unité, en points.
    pub center: Pos2,
    pub unit: f32,
    /// Où vont ses `x` et ses `y` à l'écran.
    pub axes: [Vec2; 2],
    /// Ce qu'il faut dessiner autour du centre : gauche, bas, droite et haut.
    pub around: [f32; 4],
    /// Couleur du corps ; puis, d'une matière, celles des pointes et du pied, et
    /// leur force.
    pub color: Color32,
    pub ends: [[f32; 4]; 2],
    /// Matière que la carte graphique taille ou fait luire : sinus et cosinus de son tour,
    /// puis laquelle (voir `skin::gem`).
    pub cut: [f32; 3],
}

/// Tournée de `angle` depuis la face : de dos ou non, et ce qu'il reste (voir `Flame`).
pub fn turned_by(angle: f32) -> (bool, f32) {
    let angle = (angle + PI).rem_euclid(TAU) - PI;
    let back = angle.abs() > PI / 2.0;
    let spin = if back {
        angle - PI * angle.signum()
    } else {
        angle
    };
    // Bien de face ou bien de dos, malgré les arrondis.
    (back, if spin.abs() < 1e-4 { 0.0 } else { spin })
}

/// Rayon du corps, dans le repère du contour.
pub const BODY: f32 = 143.0;

/// De combien la tête tourne vers ce qu'elle regarde.
fn turned(gaze: Gaze) -> (f32, f32) {
    (gaze.x * 0.24, gaze.y * 0.16)
}

/// Un objet épais ne devient jamais une ligne : de profil, il se retourne d'un geste.
fn flipped(cos: f32, least: f32) -> f32 {
    let k = cl(cos.abs() / 0.1);
    let wide = cos.abs().max(least) * (0.6 + 0.4 * k * k * (3.0 - 2.0 * k));
    if cos < 0.0 { -wide } else { wide }
}

/// Un trait garde son épaisseur jusqu'à son bout : une forme et ses points, avec la leur.
type Deep<'a> = &'a dyn Fn(f32, Pos2) -> f32;

/// Les peaux déjà mesurées : une silhouette garde la sienne.
fn hull(form: &Form) -> Arc<Hull> {
    static KNOWN: LazyLock<Mutex<HashMap<Vec<u32>, Arc<Hull>>>> = LazyLock::new(Default::default);
    let locks = form.locks.iter().flatten().map(|v| v.to_bits());
    let own = [form.wide.to_bits(), u32::from(form.mirror)];
    let key: Vec<u32> = own.into_iter().chain(locks).collect();
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if known.len() > 300 {
        known.clear();
    }
    let new = || {
        let flame = Flame {
            form,
            now: Now::default(),
            mood: Mood::Calm,
            color: Color32::WHITE,
            gaze: Gaze::default(),
            back: false,
            spin: 0.0,
            light: None,
        };
        let roof = grow(form, flame.now).1.roof;
        let level = (roof + (BASE - roof) * 0.4917 - 292.0) / BODY;
        Arc::new(Hull::new(&flame.volume(Pos2::ZERO, 400.0), level))
    };
    known.entry(key).or_insert_with(new).clone()
}

/// Sa main gauche et ce qu'elle tient : à droite de face, à gauche de dos, et devant
/// le corps entre les deux.
fn handed(points: &[Pos2], sin: f32, cos: f32) -> Vec<Pos2> {
    let x = 200.0 + skin::HAND * cos - 7.0 * (1.0 - cos) + skin::HAND_NEAR * sin;
    let wide = flipped(cos, 0.62);
    let put = |p: &Pos2| pos2(x + (p.x - 200.0 - skin::HAND) * wide, p.y);
    points.iter().map(put).collect()
}

/// Ce que tient l'autre main : le reflet de la première.
fn other_handed(points: &[Pos2], sin: f32, cos: f32) -> Vec<Pos2> {
    let mirrored = |points: &[Pos2]| -> Vec<Pos2> {
        let put = |p: &Pos2| pos2(400.0 - p.x, p.y);
        points.iter().map(put).collect()
    };
    mirrored(&handed(&mirrored(points), -sin, cos))
}

/// Rayon de la boule où se mesurent les profondeurs d'un accessoire.
const R: f32 = 150.0;

/// Où va une forme quand la tête tourne (`turnHead` dans `scene.js`).
struct Turning<'a> {
    hide: Hide<'a>,
    /// Le tour du corps ; ce que le regard y ajoute, de côté et vers le bas.
    facing: f32,
    look: f32,
    pitch: f32,
    still: bool,
    middle: f32,
    wide: f32,
    /// On peint ce qui passe derrière la flamme.
    rear: bool,
}

impl Turning<'_> {
    /// Rien si la forme est passée de l'autre côté, deux si une matière est peinte devant et
    /// derrière.
    fn of(&self, piece: &Piece, points: &[Pos2]) -> Vec<Line> {
        let (sin, cos) = self.facing.sin_cos();
        let (yaw_sin, yaw_cos) = (self.facing + self.look).sin_cos();
        let ink = Ink {
            width: piece.width,
            closed: piece.closed,
        };
        let side = piece.side;
        // Le pied de la flamme est plus haut en volume qu'à plat : une barbe remonte avec lui.
        let raised: Vec<Pos2>;
        let points = if piece.hold == Hold::Beard {
            let rise = (BASE - self.hide.foot()).max(0.0);
            let up = |p: &Pos2| pos2(p.x, p.y - rise * cl((p.y - 300.0) / 40.0));
            raised = points.iter().map(up).collect();
            &raised
        } else {
            points
        };
        let each = |put: &dyn Fn(Pos2) -> Pos2| -> Vec<Line> {
            vec![Line::whole(points.iter().map(|p| put(*p)).collect())]
        };
        let still = || vec![Line::whole(points.to_vec())];
        // Un petit motif du visage se penche avec lui, sans se déformer.
        let pinned = |middle: Pos2| {
            let down = vec2(0.0, self.lean(middle).y - middle.y);
            let points: Vec<Pos2> = points.iter().map(|p| *p + down).collect();
            let rear = side == Side::Rear;
            self.hide
                .pin(&points, middle + down, rear)
                .into_iter()
                .collect()
        };
        match (piece.hold, piece.axis) {
            (Hold::Still, _) => still(),
            (Hold::Hand, _) => vec![Line::whole(handed(points, sin, cos))],
            (Hold::OtherHand, _) => vec![Line::whole(other_handed(points, sin, cos))],
            (Hold::Hide, _) if let Some(middle) = piece.motif => {
                let both = [false, true].into_iter();
                both.filter_map(|rear| self.hide.pin(points, middle, rear))
                    .collect()
            }
            (Hold::Hide, _) => {
                let mut out = self.hide.lay(points, false, ink, true);
                out.extend(self.hide.lay(points, true, ink, true));
                out
            }
            // Un objet à part entière, tenu par un point : il tourne autour de la flamme sans
            // s'aplatir.
            (
                hold,
                Some(Axis::Held {
                    x,
                    z,
                    least,
                    always,
                    dip,
                }),
            ) => {
                let x = if piece.twin { -x } else { x };
                let hat = hold == Hold::Rigid;
                let (s, c) = if hat { (sin, cos) } else { (yaw_sin, yaw_cos) };
                let deep = z * c - x * s;
                if !always && self.rear != (deep < 0.0) {
                    return Vec::new();
                }
                let (to, thin) = (x * c + z * s, flipped(c, least));
                each(&|p| {
                    let p = pos2(
                        200.0 + to * R + (p.x - 200.0 - x * R) * thin,
                        p.y + (deep - z) * dip,
                    );
                    if hat { self.nod(p) } else { p }
                })
            }
            (Hold::Ball, _) | (_, Some(Axis::Skin)) if let Some(middle) = piece.motif => {
                pinned(middle)
            }
            (_, Some(Axis::Skin)) => self.hide.lay(points, side == Side::Rear, ink, false),
            (Hold::Ball, _) => {
                let points: Vec<Pos2> = points.iter().map(|p| self.lean(*p)).collect();
                self.hide.lay(&points, side == Side::Rear, ink, false)
            }
            (Hold::Glass, _) => {
                let points: Vec<Pos2> = points.iter().map(|p| self.lean(*p)).collect();
                // Une monture : presque plate devant, puis ses branches filent le long de la
                // tête. Un verre reste plat, même large.
                let deep = |x: f32, _: Pos2| {
                    let far = x.abs();
                    if far < 0.84 || piece.lens {
                        0.05 + 0.93 * self.wide * (1.0 - (0.78 * x).powi(2)).max(0.0).sqrt()
                    } else {
                        lerp(
                            0.05 + 0.93 * self.wide * 0.755,
                            0.0,
                            cl((far - 0.84) / 0.13),
                        )
                    }
                };
                let Some(middle) = piece.motif.map(|p| self.lean(p)) else {
                    return self.spun(&points, &deep, ink, &|_| 0.0);
                };
                // Un éclat ou une aile, à côté de la monture : d'un bloc.
                let x = (middle.x - CX) / BODY;
                let z = deep(x, middle);
                if self.rear != (z * yaw_cos < x * yaw_sin) {
                    return Vec::new();
                }
                let round = 0.8 * yaw_sin * cl((x.abs() - 0.7) / 0.27);
                let (to, thin) = (x * yaw_cos + z * yaw_sin, yaw_cos.hypot(round));
                let put = |p: &Pos2| pos2(CX + to * BODY + (p.x - middle.x) * thin, p.y);
                vec![Line::whole(points.iter().map(put).collect())]
            }
            (Hold::Lips, _) => {
                let points: Vec<Pos2> = points.iter().map(|p| self.lean(*p)).collect();
                self.spun(&points, &|_, p| self.beard(p), ink, &|_| 0.0)
            }
            (Hold::Beard, _) => {
                // Une mèche étroite est ronde : de profil, elle garde de l'épaisseur.
                let [from, to] = piece.span;
                let slim = 1.0 - cl((to - from - 60.0) / 90.0);
                let deep = |_: f32, p: Pos2| self.beard(p);
                let round = 0.7 * slim;
                let thick = yaw_cos.hypot(round * yaw_sin).copysign(yaw_cos) - yaw_cos;
                let own = (from + to) / 2.0;
                let more = |p: Pos2| (p.x - own) * thick * cl((p.y - 330.0) / 20.0);
                self.spun(points, &deep, ink, &more)
            }
            // Une aile part en arrière, une cape tombe autour du corps : de profil, on les voit
            // encore.
            (_, Some(Axis::Wing { back, slope, seen })) => {
                let mut out = each(&|p| {
                    let x = (p.x - 200.0) / R;
                    let far = match seen {
                        Seen::Behind => 0.45 + x.abs() * 0.91,
                        _ => x.abs(),
                    };
                    let own = match seen {
                        Seen::Front if x != 0.0 => {
                            x - 0.42 * x.signum() * (1.2 * sin.abs()).min(1.0)
                        }
                        // Une queue est ronde : elle garde de l'épaisseur.
                        Seen::Everywhere if x != 0.0 => {
                            let thin = cos - slope * x.signum() * sin;
                            let wide = thin.abs().max(0.24).copysign(thin);
                            return pos2(200.0 + (x * wide - back * sin) * R, p.y);
                        }
                        _ => x,
                    };
                    pos2(200.0 + (own * cos - (back + slope * far) * sin) * R, p.y)
                });
                out.iter_mut().for_each(|l| l.thinned(points));
                out
            }
            (_, Some(Axis::Cape)) => each(&|p| {
                let x = (p.x - 200.0) / R;
                let far = 0.3 + (1.05 - x * x * 0.55).max(0.02).sqrt();
                pos2(200.0 + (x * cos - far * sin * 0.8) * R, p.y)
            }),
            (Hold::Back, _) => {
                let wide = cos.abs().max(0.34);
                each(&|p| pos2(200.0 + (p.x - 200.0) * wide - 93.0 * sin, p.y))
            }
            _ if side == Side::Chin => {
                each(&|p| pos2(200.0 + (p.x - 200.0) * cos + 38.0 * sin, p.y))
            }
            (Hold::Suit | Hold::Neck, _)
                if self.still || matches!(side, Side::Both | Side::Beyond) =>
            {
                still()
            }
            (Hold::Suit, _) => self.around(points, side, ink, 0.5, 0.0),
            (Hold::Neck, _) => self.around(points, side, ink, 0.74, 0.0),
            (Hold::Rigid, _) => {
                // Un chapeau est rond : de profil, il est à peine plus étroit. Ce qui penche
                // d'un côté passe de l'autre, sans se retourner d'un coup.
                let mut out = match side {
                    Side::Both => {
                        let slim = 0.95 + 0.05 * cos.abs();
                        each(&|p| {
                            let m = skin::midline(piece.midline, p.y);
                            pos2(200.0 + (p.x - 200.0 - m) * slim + m * cos, p.y)
                        })
                    }
                    _ if self.still => still(),
                    _ => self.around(points, side, ink, 0.42, 0.12),
                };
                let all = out.iter_mut().flat_map(|l| &mut l.points);
                all.for_each(|p| *p = self.nod(*p));
                out
            }
        }
    }

    /// La profondeur d'une barbe : elle suit la joue, puis pend devant.
    fn beard(&self, p: Pos2) -> f32 {
        let down = cl((p.y - self.middle - 20.0) / 60.0);
        let hang = cl((p.y - 345.0) / 50.0);
        let x = (p.x - CX) / BODY;
        let round = (1.0 - (x / self.wide / 1.02).powi(2)).max(0.0).sqrt();
        let round = 0.95 * self.wide * round;
        let under = lerp(round, 0.55 * self.wide + round * 0.42, hang);
        let soft = down * down * (3.0 - 2.0 * down);
        lerp(self.hide.depth(p) + 0.015, under, soft)
    }

    /// Un chapeau penche avec la tête.
    fn nod(&self, p: Pos2) -> Pos2 {
        let ((x, y), z) = (((p.x - 200.0) / R, (p.y - self.middle) / R), 0.35);
        let ((s, c), (up, flat)) = (self.look.sin_cos(), self.pitch.sin_cos());
        let (x, z) = (x * c + z * s, z * c - x * s);
        pos2(200.0 + x * R, self.middle + (y * flat + z * up) * R)
    }

    /// Le visage se penche un peu, sans quitter la peau.
    fn lean(&self, p: Pos2) -> Pos2 {
        let (x, y) = ((p.x - 200.0) / R, (p.y - self.middle) / R);
        let z = (1.0 - x * x - y * y).max(0.05).sqrt();
        let (up, flat) = self.pitch.sin_cos();
        pos2(p.x, self.middle + (y * flat + z * up) * R)
    }

    /// Des points qui ont leur propre profondeur, en rayons de flamme : ce qu'on en voit.
    /// `more` : ce qui s'ajoute de côté.
    fn spun(&self, points: &[Pos2], deep: Deep, ink: Ink, more: &dyn Fn(Pos2) -> f32) -> Vec<Line> {
        let (s, c) = (self.facing + self.look).sin_cos();
        let line = ink.width > 0.0;
        let put = |p: Pos2| {
            let x = (p.x - CX) / BODY;
            let z = deep(x, p);
            let at = pos2(CX + (x * c + z * s) * BODY + more(p), p.y);
            (at, z * c - x * s)
        };
        let all: Vec<_> = dense(points, line, ink.closed)
            .into_iter()
            .map(put)
            .collect();
        halves(&all, line, self.rear)
    }

    /// Posé tout autour, à la profondeur `deep`. Un point passé de l'autre côté s'arrête au
    /// bord par où il est sorti, et un trait se coupe. Il faut en voir au moins `least`.
    fn around(&self, points: &[Pos2], side: Side, ink: Ink, deep: f32, least: f32) -> Vec<Line> {
        let turn = self.facing + if side == Side::Rear { PI } else { 0.0 };
        let turn = turn - TAU * (turn / TAU).round();
        let (sin, cos) = turn.sin_cos();
        let line = ink.width > 0.0;
        let mut seen = false;
        let put = |p: Pos2| {
            let x = (p.x - 200.0) / R;
            let z = (deep - x * x).max(0.0).sqrt();
            let near = z * cos - x * sin;
            seen |= near > least;
            let to = match near < 0.0 && !line {
                true => x.hypot(z).copysign(turn + x.atan2(z)),
                false => x * cos + z * sin,
            };
            (pos2(200.0 + to * R, p.y), near)
        };
        let all = dense(points, line, ink.closed).into_iter().map(put);
        let all: Vec<_> = all.collect();
        if !seen {
            return Vec::new();
        }
        if line {
            return halves(&all, true, false);
        }
        let mut out = Line::whole(all.into_iter().map(|p| p.0).collect());
        out.thinned(points);
        vec![out]
    }
}

impl Flame<'_> {
    /// Agrandissement et tremblement d'un cri.
    fn shaken(&self, at: Pos2, size: f32) -> (Pos2, f32) {
        let (shout, t) = (self.now.shout, self.now.t);
        let u = size / 400.0 * (1.0 + 0.38 * shout);
        let shake = (t * 53.0).sin() + (t * 31.0).sin() * 0.6;
        (at + vec2(shake * shout * 7.0 * u, 0.0), u)
    }

    /// Le même corps et les mêmes mèches, en volume.
    pub fn volume(&self, at: Pos2, size: f32) -> Volume {
        let (at, u) = self.shaken(at, size);
        let (_, bones) = grow(self.form, self.now);
        let tall = BASE - bones.roof;
        let middle = bones.roof + tall * 0.4917;
        let side = if self.form.mirror { -1.0 } else { 1.0 };
        let facing = self.facing();
        let yaw = facing + turned(self.gaze).0 * facing.cos().max(0.0);
        let (sin, cos) = yaw.sin_cos();
        let turn = |[x, y, z]: [f32; 3], w| [x * cos + z * sin, y, z * cos - x * sin, w];
        let count = bones.tips.len().min(5);
        let thick = [0.84, 0.84, 0.60, 0.45, 0.39, 0.35][count];
        // Entre plusieurs mèches, le crâne s'abaisse et les creux se voient.
        let high = if count > 1 { 0.44 } else { 0.50 };
        let floor = (middle - BASE) / BODY;
        let mut v = Volume {
            count,
            body: [bones.wide, tall * high / BODY, 0.94 * bones.wide],
            floor: floor + 0.02,
            center: at + vec2((CX - 200.0) * u, (middle - BASE) * u),
            unit: BODY * u,
            axes: [vec2(1.0, 0.0), vec2(0.0, -1.0)],
            around: [-1.2, floor - 0.05, 1.2, 1.0],
            color: skin::base_color(self.color, self.form.skin),
            ends: skin::ends(self.form.skin),
            cut: [sin, cos, f32::from(skin::gem(self.form.skin))],
            ..Default::default()
        };
        for (i, m) in bones.tips.iter().take(5).enumerate() {
            // Une mèche sur deux part un peu en arrière.
            let z = match (count, i % 2) {
                (1, _) => 0.0,
                (_, 1) => -0.22,
                _ => 0.20,
            };
            let (x, y) = ((m.x - CX) / BODY * side, (middle - m.y) / BODY);
            let (sin, cos) = (m.angle.to_radians() * side).sin_cos();
            let root = [x * 0.66, (y * 0.3).min(0.30), z * 0.7];
            let long = (x - root[0]).hypot(y - root[1]);
            let tip = [x - sin * 0.07, y - cos * 0.085, z * 1.3];
            let bend = [tip[0] - sin * long * 0.42, tip[1] - cos * long * 0.42, z];
            v.tips[i] = turn(tip, 0.085 * m.out);
            v.bends[i] = turn(bend, thick * bones.wide * (0.35 + 0.65 * m.out));
            v.roots[i] = turn(root, m.out);
            let far = v.tips[i][0].abs() + 0.3;
            v.around[0] = v.around[0].min(-far);
            v.around[2] = v.around[2].max(far);
            v.around[3] = v.around[3].max(y + 0.2);
        }
        v
    }

    /// Ce qui se dessine par-dessus le volume : le visage, tourné avec la tête,
    /// et les flammèches.
    pub fn over(&self, art: &mut Art, at: Pos2, size: f32, pixel: f32) {
        let (at, u) = self.shaken(at, size);
        let feather = pixel * 0.6;
        let place = |p: Pos2| at + vec2((p.x - 200.0) * u, (p.y - BASE) * u);
        let (curves, bones) = grow(self.form, self.now);
        let shown = cl(self.now.life * 9.0);
        let bright = mix(self.color, Color32::from_rgb(0xff, 0xe0, 0xa0), 0.35);
        let mut points = Vec::new();
        for curve in curves.iter().skip(1) {
            flatten(curve, 4, &mut points);
            points.iter_mut().for_each(|p| *p = place(*p));
            fill(
                &mut art.mesh,
                &points,
                bright.gamma_multiply(shown),
                feather,
            );
        }
        let hull = hull(self.form);
        let turn = self.turning(&hull, &bones, false);
        let on = |piece: &Piece, points: &[Pos2]| -> Vec<Line> {
            let mut all = turn.of(piece, points);
            let points = all.iter_mut().flat_map(|l| &mut l.points);
            points.for_each(|p| *p = place(*p));
            all
        };
        self.dress(art, When::Under, &on, None, u, feather);
        let open = cl((self.now.life - 0.5) * 2.6);
        // De profil, un œil se voit encore un peu après le quart de tour.
        if !(self.back && self.spin == 0.0) && open > 0.02 {
            self.face(
                &mut art.mesh,
                &|points, part| {
                    let face = Piece {
                        width: part.width,
                        hold: if part.lips { Hold::Lips } else { Hold::Ball },
                        side: Side::Front,
                        ..Default::default()
                    };
                    on(&face, points)
                },
                u,
                feather,
                open,
                true,
            );
        }
        self.dress(art, When::Over, &on, None, u, feather);
        self.snore(&mut art.mesh, &place, u, feather);
    }

    /// Ce qui passe derrière le volume : cornes, oreilles, dos d'une couronne.
    pub fn behind(&self, art: &mut Art, at: Pos2, size: f32, pixel: f32) {
        let (at, u) = self.shaken(at, size);
        let place = |p: Pos2| at + vec2((p.x - 200.0) * u, (p.y - BASE) * u);
        if self.form.skin == Skin::default() {
            return;
        }
        let (hull, bones) = (hull(self.form), grow(self.form, self.now).1);
        let turn = self.turning(&hull, &bones, true);
        let on = |piece: &Piece, points: &[Pos2]| -> Vec<Line> {
            let mut all = turn.of(piece, points);
            let points = all.iter_mut().flat_map(|l| &mut l.points);
            points.for_each(|p| *p = place(*p));
            all
        };
        self.dress(art, When::Behind, &on, None, u, pixel * 0.6);
    }

    /// De combien elle est tournée : zéro de face, un demi-tour de dos.
    fn facing(&self) -> f32 {
        self.spin + if self.back { PI } else { 0.0 }
    }

    /// Ce qui fait tourner les formes à cet instant. `rear` : on peint ce qui passe derrière.
    fn turning<'a>(&self, hull: &'a Hull, bones: &Bones, rear: bool) -> Turning<'a> {
        let facing = self.facing();
        let near = facing.cos().max(0.0);
        let (look, pitch) = turned(self.gaze);
        let (look, pitch) = (look * near, pitch * near);
        let tall = BASE - bones.roof;
        let middle = bones.roof + tall * 0.4917;
        let high = if bones.tips.len() > 1 { 0.44 } else { 0.50 };
        let body = [bones.wide, tall * high / BODY];
        Turning {
            hide: Hide::new(hull, middle, body, facing + look),
            facing,
            still: self.spin == 0.0,
            look,
            pitch,
            middle,
            wide: bones.wide,
            rear,
        }
    }

    /// La force de sa voix : de 0 à 1, et jusqu'à 2 quand elle crie.
    fn voice(&self) -> f32 {
        if self.mood == Mood::Talking {
            cl(self.now.level) + self.now.shout
        } else {
            0.0
        }
    }

    /// Ses objets en vrai volume, du plus loin au plus proche. `rear` : ceux, ou les parties
    /// de ceux, qui passent derrière elle.
    fn carved(&self, rear: bool) -> Vec<Piece> {
        use zogmate_proto::skin as slots;
        let (form, now) = (self.form, self.now);
        let mouth = skin::mouth(form.skin).map_or(0, |m| m.2);
        let worn = [
            (slots::MOUTH, mouth),
            (slots::HEAD, form.skin.get(slots::HEAD)),
            (slots::TRIM, form.skin.get(slots::TRIM)),
            (slots::TRIM, form.skin.get(slots::TRIM_2)),
        ];
        let mut out = Vec::new();
        for (slot, item) in worn {
            let parts = skin::carved(slot, item).unwrap_or_default();
            let jets = if slot == slots::MOUTH {
                skin::jets(item)
            } else {
                &[]
            };
            if parts.is_empty() && jets.is_empty() {
                continue;
            }
            let (hull, bones) = (hull(form), grow(form, now).1);
            let turn = self.turning(&hull, &bones, rear);
            let own = turn.facing + if slot == slots::TRIM { 0.0 } else { turn.look };
            let mut at = carved::Place {
                by: [0.0; 3],
                turn: own.sin_cos(),
                wide: bones.wide,
                closed: None,
                gum: (now.gum, self.mood == Mood::Talking),
            };
            if slot == slots::MOUTH {
                let held = features(form, self.mood, now, self.gaze, true).1;
                let Some((p, closed)) = held.filter(|_| self.mood != Mood::Away) else {
                    continue;
                };
                let deep = 1.0 - ((p.y - turn.middle) / R).powi(2);
                let y = p.y + deep.max(0.05).sqrt() * turn.pitch.sin() * R;
                let on = pos2(p.x, y);
                let near = match skin::mouth_in_beard(form.skin) {
                    true => turn.beard(on),
                    false => turn.hide.face(on),
                };
                at.by = [p.x - CX, y, near * BODY];
                (at.wide, at.closed) = (1.0, Some(closed));
            } else if slot == slots::HEAD {
                // Il suit la tête, frémit avec la voix et saute quand on crie.
                let talking = self.mood == Mood::Talking;
                let said = |v: f32| if talking { v } else { 0.0 };
                let jump = said(now.shout) * (8.0 + 22.0 * (now.t * 13.0).sin().abs());
                let up = self.gaze.aim * 9.0 + said(cl(now.level)) * 5.0 + jump + now.shock * 24.0;
                at.by = [
                    self.gaze.x * self.gaze.aim * 8.0,
                    now.pose.sag * 250.0 - up,
                    0.0,
                ];
            }
            carved::pieces(parts, at, now.t, rear, &mut out);
            // Un jet passe d'un bloc devant ou derrière : on n'en coupe pas le feu en deux.
            let (sin, cos) = at.turn;
            let front = (at.by[2] + 40.0) * cos - at.by[0] * sin;
            if jets.is_empty() || (front < 0.0) != rear {
                continue;
            }
            let put = |[x, y, z]: [f32; 3]| {
                let [x, y, z] = [at.by[0] + x, at.by[1] + y, at.by[2] + z];
                [CX + x * cos + z * sin, y, z * cos - x * sin]
            };
            let mut shapes = Vec::new();
            for jet in jets {
                jet.shapes(now.t, self.voice(), &put, &mut shapes);
            }
            out.extend(shapes.into_iter().map(|s| {
                let piece = Piece {
                    color: Some(s.color),
                    alpha: s.alpha,
                    glow: true,
                    hair: true,
                    closed: true,
                    hold: Hold::Still,
                    points: s.points,
                    ..Default::default()
                };
                (front, piece)
            }));
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|p| p.1).collect()
    }

    /// Les accessoires qui se peignent à ce moment. `outline` : le contour à l'écran
    /// d'une flamme à plat, où s'arrêtent ses facettes ; rien, si elle est en volume.
    fn dress(
        &self,
        art: &mut Art,
        when: When,
        place: &impl Fn(&Piece, &[Pos2]) -> Vec<Line>,
        outline: Option<&[Pos2]>,
        u: f32,
        feather: f32,
    ) {
        let solid = outline.is_none();
        let open = cl((self.now.life - 0.5) * 2.6);
        if open <= 0.02 || self.form.skin == Skin::default() {
            return;
        }
        let wearer = skin::Wearer {
            skin: self.form.skin,
            one: self.form.one_eyed(),
            wide: self.form.wide,
            phase: self.form.phase,
            mood: self.mood,
            back: self.back,
            spin: self.spin,
            solid,
        };
        let mut pieces = skin::pieces(wearer, when, self.now, self.gaze);
        if solid && when != When::Under {
            pieces.extend(self.carved(when == When::Behind));
        }
        for p in pieces {
            let sum = p.points.iter().fold(vec2(0.0, 0.0), |a, b| a + b.to_vec2());
            let middle = (sum / p.points.len().max(1) as f32).to_pos2();
            // La couleur de la flamme à cet endroit : une matière la fait varier.
            let own = || skin::body_color(self.color, self.form.skin, middle.y);
            let mut color = p.color.unwrap_or_else(own);
            if let Some(light) = self.light.as_ref().filter(|_| !p.glow) {
                let low = self.now.pose.sag * 150.0;
                color = if p.hair || p.hold == Hold::Back {
                    light.on_hair(color, middle, low)
                } else {
                    light.on_piece(color, middle, low)
                };
                if p.image.is_some() {
                    // Un outil a déjà son relief : le lieu le teinte à moitié.
                    color = mix(color, Color32::WHITE, 0.5);
                }
            }
            let color = color.gamma_multiply(p.alpha * open);
            let grown = |q: &Pos2| pos2(200.0, 270.0).lerp(*q, open);
            let points: Vec<Pos2> = p.points.iter().map(grown).collect();
            for line in place(&p, &points) {
                let (points, torn) = (line.points, line.open);
                let color = color.gamma_multiply(1.0 - line.faded);
                if let (Some(frame), [a, b, c, d]) = (p.image, &points[..]) {
                    art.image(frame, [*a, *b, *c, *d], color, 400.0 * u);
                    continue;
                }
                // Le catalogue est dessiné pour une grande flamme.
                let line = p.width > 0.0;
                let closed = p.closed && !torn;
                if p.facet {
                    facet(&mut art.mesh, &points, color, feather);
                    continue;
                }
                let shapes = match outline {
                    Some(outline) if p.cut && !line => clipped(outline, &points),
                    Some(outline) if p.inked => vec![tucked(outline, points)],
                    _ => vec![points],
                };
                for points in shapes {
                    let points = thinned(points, closed || !line, feather * 0.2);
                    let mesh = &mut art.mesh;
                    if line {
                        ribbon(mesh, &points, p.width * u * open, color, feather, closed);
                    } else {
                        fill(mesh, &points, color, feather);
                    }
                }
            }
        }
    }

    pub fn mesh(&self, art: &mut Art, at: Pos2, size: f32, pixel: f32) {
        let (at, u) = self.shaken(at, size);
        // Une flamme plate se retourne comme une carte.
        let thin = self.spin.cos().max(0.05);
        let place = |p: Pos2| at + vec2((p.x - 200.0) * u * thin, (p.y - BASE) * u);
        // De dos, sa silhouette est le reflet de celle de face.
        let across = if self.back { -thin } else { thin };
        let outline = |p: Pos2| at + vec2((p.x - 200.0) * u * across, (p.y - BASE) * u);
        let feather = pixel * 0.6;
        // Assez de points pour la taille, pas plus.
        let steps = ((size / pixel / 5.0).sqrt().ceil() as usize).clamp(3, 12);
        let shown = cl(self.now.life * 9.0);
        if shown <= 0.0 {
            return;
        }
        let flat = |piece: &Piece, points: &[Pos2]| -> Vec<Line> {
            let up = |p: Pos2| at + vec2((p.x - 200.0) * u, (p.y - BASE) * u);
            let side = piece.side;
            vec![Line::whole(match piece.hold {
                Hold::Hand => {
                    let points = handed(points, 0.0, self.facing().cos());
                    points.into_iter().map(up).collect()
                }
                Hold::OtherHand => {
                    let points = other_handed(points, 0.0, self.facing().cos());
                    points.into_iter().map(up).collect()
                }
                Hold::Still => points.iter().map(|p| up(*p)).collect(),
                Hold::Rigid if side == Side::Both => points.iter().map(|p| outline(*p)).collect(),
                _ if side == Side::Chin => points.iter().map(|p| outline(*p)).collect(),
                _ => points.iter().map(|p| place(*p)).collect(),
            })]
        };
        self.dress(art, When::Behind, &flat, Some(&[]), u, feather);
        let color = self.color.gamma_multiply(shown);
        let matter = self.form.skin.get(zogmate_proto::skin::MATTER) != 0;
        let from = |p: Pos2| pos2(200.0 + (p.x - at.x) / (u * across), BASE + (p.y - at.y) / u);
        let mut points = Vec::new();
        let mut body = Vec::new();
        for curve in trace(self.form, self.now) {
            flatten(&curve, steps, &mut points);
            points.iter_mut().for_each(|p| *p = outline(*p));
            if self.back {
                points.reverse();
            }
            // Le corps d'abord, puis ses flammèches.
            if body.is_empty() {
                body.clone_from(&points);
            }
            if let Some(light) = &self.light {
                let low = self.now.pose.sag * 150.0;
                let lit = |p: Pos2| {
                    let p = from(p);
                    let body = skin::body_color(self.color, self.form.skin, p.y);
                    light.on(body, p, low).gamma_multiply(shown)
                };
                fill_lit(&mut art.mesh, &points, lit, feather, 46.0 * u);
            } else if matter {
                let body = |p: Pos2| {
                    let y = from(p).y;
                    let body = skin::body_color(self.color, self.form.skin, y);
                    body.gamma_multiply(shown)
                };
                fill_lit(&mut art.mesh, &points, body, feather, 46.0 * u);
            } else {
                fill(&mut art.mesh, &points, color, feather);
            }
        }
        self.dress(art, When::Under, &flat, Some(&body), u, feather);
        let open = cl((self.now.life - 0.5) * 2.6);
        if !self.back && open > 0.02 {
            let face = |points: &[Pos2], _: &Part| -> Vec<Line> {
                vec![Line::whole(points.iter().map(|p| place(*p)).collect())]
            };
            self.face(&mut art.mesh, &face, u, feather, open, false);
        }
        self.dress(art, When::Over, &flat, Some(&[]), u, feather);
        self.snore(&mut art.mesh, &place, u, feather);
    }

    /// Les Z d'un dormeur, au-dessus de lui.
    fn snore(&self, mesh: &mut Mesh, place: &impl Fn(Pos2) -> Pos2, u: f32, feather: f32) {
        let open = cl((self.now.life - 0.5) * 2.6);
        for (points, width) in snores(self.now, open) {
            let points: Vec<Pos2> = points.into_iter().map(place).collect();
            for (width, color) in [(width * 2.0, INK), (width, SNORE)] {
                stroke(mesh, &points, width * u, color, feather);
            }
        }
    }

    fn face(
        &self,
        mesh: &mut Mesh,
        place: &impl Fn(&[Pos2], &Part) -> Vec<Line>,
        u: f32,
        feather: f32,
        open: f32,
        shine: bool,
    ) {
        let tongue = Color32::from_rgb(0xff, 0x6f, 0x61);
        let blush = Color32::from_rgb(0xff, 0x4a, 0x5e);
        let grown = |p: &Pos2| pos2(200.0, 270.0).lerp(*p, open);
        for part in features(self.form, self.mood, self.now, self.gaze, shine).0 {
            let color = match part.tint {
                Tint::Own(color) => color,
                Tint::Skin => {
                    let middle = egui::Rect::from_points(&part.points).center();
                    let own = skin::body_color(self.color, self.form.skin, middle.y);
                    let low = self.now.pose.sag * 150.0;
                    (self.light.as_ref()).map_or(own, |l| l.on_piece(own, middle, low))
                }
                Tint::Ink => INK,
                Tint::White => Color32::WHITE,
                Tint::Tongue => tongue,
                Tint::Blush => blush.gamma_multiply(0.38),
                Tint::Red => Color32::from_rgb(0xe2, 0x26, 0x4d),
                Tint::Gold => Color32::from_rgb(0xff, 0xd3, 0x4f),
                Tint::Green => Color32::from_rgb(0xa8, 0xe0, 0x5f),
                Tint::Plaster => Color32::from_rgb(0xff, 0xe3, 0xcf),
                Tint::Pad => Color32::from_rgb(0xf3, 0xb9, 0x9b),
            };
            let color = color.gamma_multiply(open);
            let points: Vec<Pos2> = part.points.iter().map(grown).collect();
            let mut whole = Vec::new();
            for Line { points, faded, .. } in place(&points, &part) {
                let color = color.gamma_multiply(1.0 - faded);
                if part.width > 0.0 {
                    stroke(mesh, &points, part.width * u * open, color, feather);
                } else {
                    fill(mesh, &points, color, feather);
                }
                whole = points;
            }
            let points = whole;
            // Un œil est une bille : la lumière s'y reflète.
            if shine && part.tint == Tint::Ink && part.width == 0.0 && part.points.len() == EYE {
                let all = egui::Rect::from_points(&points);
                let h = all.height();
                if h > 14.0 * u && all.width() > h * 0.5 {
                    let at = pos2(all.center().x - h * 0.2, all.top() + h * 0.17);
                    let spot = |i: usize| {
                        let (sin, cos) = (i as f32 / 16.0 * TAU).sin_cos();
                        at + vec2(
                            cos * h * 0.13 + sin * h * 0.03,
                            sin * h * 0.075 - cos * h * 0.05,
                        )
                    };
                    let spot: Vec<Pos2> = (0..16).map(spot).collect();
                    let color = Color32::from_rgb(0x8c, 0x93, 0xa6).gamma_multiply(open);
                    fill(mesh, &spot, color, feather);
                }
            }
        }
    }
}

/// Nombre de points du contour d'un œil.
const EYE: usize = 28;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tint {
    /// Sa propre couleur.
    Own(Color32),
    /// La peau de la flamme : ce que montre l'ouverture d'une barbe.
    Skin,
    Ink,
    White,
    Tongue,
    Blush,
    Red,
    Gold,
    Green,
    Plaster,
    Pad,
}

/// Un morceau de visage : une forme pleine, ou un trait si `width` compte.
struct Part {
    tint: Tint,
    points: Vec<Pos2>,
    width: f32,
    /// Au milieu d'une barbe : il la suit au lieu de la peau.
    lips: bool,
}

const SNORE: Color32 = Color32::from_rgb(0xcf, 0xd8, 0xff);

/// Trois Z qui montent en grandissant : contour et épaisseur. Ils viennent et
/// s'en vont avec l'affaissement du corps. Le client web dessine les mêmes
/// (`snores` dans `lobby.js`).
fn snores(now: Now, open: f32) -> Vec<(Vec<Pos2>, f32)> {
    let there = cl((now.pose.sag - 0.04) / 0.09) * open;
    if there <= 0.0 {
        return Vec::new();
    }
    let one = |i: i32| {
        let f = (now.t * 0.2 + 0.2 + i as f32 / 3.0).rem_euclid(1.0);
        let sway = f * 6.0 + i as f32;
        let middle = pos2(270.0 + 78.0 * f + 5.0 * sway.sin(), 160.0 - 140.0 * f);
        let (sin, cos) = (0.14 + 0.12 * sway.cos()).sin_cos();
        // Il naît et disparaît en changeant de taille.
        let shown = there * cl(f * 6.0) * cl((1.0 - f) * 8.0);
        let h = (10.0 + 14.0 * f) * shown;
        let corner = |(x, y): (f32, f32)| middle + vec2(x * cos - y * sin, x * sin + y * cos) * h;
        let points = [(-0.85, -1.0), (0.85, -1.0), (-0.85, 1.0), (0.85, 1.0)];
        (points.map(corner).to_vec(), (6.0 + 5.0 * f) * shown)
    };
    (0..3).map(one).collect()
}

/// Le visage d'un instant, dans le repère de la flamme. Le client web dessine
/// exactement le même (`flameFace` dans `lobby.js`).
///
/// Puis où tenir un objet dans sa bouche, et si elle est fermée. `solid` : en volume.
fn features(
    form: &Form,
    mood: Mood,
    now: Now,
    gaze: Gaze,
    solid: bool,
) -> (Vec<Part>, Option<(Pos2, bool)>) {
    let look = &LOOKS[usize::from(form.face).clamp(1, LOOKS.len()) - 1];
    let Gaze { x, y, aim, blink } = gaze;
    let (t, talking) = (now.t, mood == Mood::Talking);
    let shout = if talking { now.shout } else { 0.0 };
    let level = if talking { cl(now.level) } else { 0.0 };
    // Le corps affaissé emporte le visage avec lui.
    let moved = vec2(x * aim * 16.0, -aim * 18.0 + now.pose.sag * 150.0);
    let bearded = skin::mouth_in_beard(form.skin);
    let lips = std::cell::Cell::new(false);
    let mut parts = Vec::new();
    let mut add = |tint, width, points: Vec<Pos2>| {
        let points = points.into_iter().map(|p| p + moved).collect();
        parts.push(Part {
            tint,
            points,
            width,
            lips: lips.get(),
        });
    };
    let one = form.one_eyed();
    let eyes = skin::eyes(form.skin).unwrap_or(Eyes::Pair(look.eyes[0], look.eyes[1]));
    // Une bouche choisie garde ses propres détails.
    let (own_mouth, extra, drawn_mouth) =
        skin::mouth(form.skin).unwrap_or((look.mouth, look.extra, 0));
    let hidden = one && mood != Mood::Away && skin::eye_hidden(form.skin);
    let high = 246.0 - 14.0 * shout;
    let arc = |c: f32, w: f32, from: f32, by: f32| -> Vec<Pos2> {
        let at = |i: i32| {
            let k = i as f32 / 10.0;
            pos2(c - w + 2.0 * w * k, from + 4.0 * by * k * (1.0 - k))
        };
        (0..=10).map(at).collect()
    };
    let covered = skin::eyes_hidden(form.skin);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        if hidden || one && i == 1 {
            break;
        }
        if !one && covered[i] {
            continue;
        }
        let c = if one { 200.0 } else { 200.0 + s * 62.0 };
        let (mut e, drawn) = match eyes {
            Eyes::Pair(a, b) => ([a, b][i], None),
            Eyes::Drawn(kind) => (ROUND, Some(kind)),
            Eyes::Layers(_) => (ROUND, None),
        };
        if one {
            e.r = 56.0;
            e.pupil = 26.0;
        }
        match mood {
            Mood::Away => add(Tint::Ink, 15.0, arc(c, 40.0, high + 6.0, 20.0)),
            Mood::Deaf => {
                let (from, tip) = (c + s * 34.0, c - s * 24.0);
                let line = [
                    pos2(from, high - 24.0),
                    pos2(tip, high),
                    pos2(from, high + 24.0),
                ];
                add(Tint::Ink, 16.0, line.to_vec());
            }
            _ if matches!(eyes, Eyes::Layers(_)) => {
                if let Eyes::Layers(n) = eyes {
                    skin::layered_eye(n, &mut add, pos2(c, high), s, gaze, t, level, shout);
                }
            }
            _ if drawn.is_some_and(|k| k != Drawn::Lash) => {
                if let Some(kind) = drawn {
                    drawn_eye(kind, &mut add, pos2(c, high), s, gaze, t, level, shout);
                }
            }
            _ if e.r == 0.0 => {
                // Un œil qui rit : fermé, en arc ; il se plisse quand il crie.
                add(
                    Tint::Ink,
                    16.0,
                    arc(c, 36.0, high + 12.0, -26.0 - 10.0 * shout),
                );
            }
            _ => {
                if drawn.is_some() && !blink {
                    drawn_eye(
                        Drawn::Lash,
                        &mut add,
                        pos2(c, high),
                        s,
                        gaze,
                        t,
                        level,
                        shout,
                    );
                }
                let wide = if talking { 0.45 - 0.2 * level } else { 1.0 } * (1.0 - shout);
                let r = e.r * (1.0 + 0.05 * level + 0.10 * shout);
                let shut = if blink { 0.12 } else { 1.0 };
                let (lid, cheek) = (e.lid * wide, e.cheek * wide);
                let ball = |r: f32, o: egui::Vec2, edge: f32| -> Vec<Pos2> {
                    let whole = e.r * (1.0 + 0.05 * level + 0.10 * shout);
                    (0..EYE)
                        .map(|i| {
                            let (sin, cos) = (i as f32 / EYE as f32 * TAU).sin_cos();
                            let (px, py) = (o.x + cos * r, o.y + sin * r);
                            let top = -whole + 2.0 * whole * lid + e.tilt * wide * px / whole * s;
                            let low = whole - 2.0 * whole * cheek;
                            let py = if lid > 0.0 { py.max(top + edge) } else { py };
                            let py = if cheek > 0.0 { py.min(low - edge) } else { py };
                            pos2(c + px, high + py * shut)
                        })
                        .collect()
                };
                add(Tint::Ink, 0.0, ball(r, vec2(0.0, 0.0), 0.0));
                let pupil = e.pupil * (1.0 - 0.45 * shout);
                let far = (r - pupil - 5.0).max(0.0);
                let tremble = vec2((t * 41.0).sin(), (t * 37.0).cos()) * 3.0 * shout;
                let lid_down = r * lid * 0.9 - r * cheek * 0.9;
                let to = vec2(x * far, y * far * (1.0 - lid - cheek) + lid_down) + tremble;
                let edge = if blink { 60.0 } else { 0.0 };
                add(Tint::White, 0.0, ball(pupil, to, edge));
            }
        }
    }
    if look.extra == Extra::Blush && mood != Mood::Away {
        for s in [-1.0, 1.0] {
            let c = pos2(200.0 + s * 98.0, 298.0);
            let at = |i: i32| {
                let (sin, cos) = (i as f32 / 20.0 * TAU).sin_cos();
                c + vec2(cos * 20.0, sin * 12.0)
            };
            add(Tint::Blush, 0.0, (0..20).map(at).collect());
        }
    }

    // La bouche.
    let [w, smile, skew, rest] = own_mouth;
    let my = if one { 320.0 } else { 313.0 };
    // Un petit sourire reste un sourire, pas un V.
    let smile = smile * (w / 32.0).min(1.0);
    lips.set(bearded);
    // Les poils s'ouvrent autour d'elle : on la voit sur une barbe de toutes les couleurs.
    let parting = |up: &dyn Fn(f32) -> f32, down: &dyn Fn(f32) -> f32, w: f32| -> Vec<Pos2> {
        let at = |i: i32| {
            let (s, k) = (i as f32 / 36.0 * TAU).sin_cos();
            let y = if s < 0.0 { up(k) } else { down(k) };
            pos2(200.0 + k * (w + 15.0), y + s * 14.0)
        };
        (0..36).map(at).collect()
    };
    match mood {
        Mood::Mute => {
            // Un pansement posé un peu de travers.
            let at = pos2(200.0, my + 5.0);
            add(Tint::Ink, 0.0, plaster(at, vec2(47.0, 21.0), 13.0));
            add(Tint::Plaster, 0.0, plaster(at, vec2(42.0, 16.0), 9.0));
            add(Tint::Pad, 0.0, plaster(at, vec2(15.0, 16.0), 2.0));
            for (x, y) in [(-28.0, -6.0), (-28.0, 6.0), (28.0, -6.0), (28.0, 6.0)] {
                let hole = at + vec2(x, y - x * 0.1);
                add(Tint::Ink, 0.0, plaster(hole, vec2(2.7, 2.7), 2.7));
            }
            return (parts, None);
        }
        Mood::Deaf => {
            let at = |i: i32| {
                let k = i as f32 / 16.0;
                pos2(
                    168.0 + 64.0 * k,
                    my + 5.0 + 6.0 * (k * TAU * 1.5 + t * 3.0).sin(),
                )
            };
            if bearded {
                let flat = |_: f32| my + 5.0;
                add(Tint::Skin, 0.0, parting(&flat, &flat, 32.0));
            }
            add(Tint::Ink, 10.0, (0..=16).map(at).collect());
            return (parts, None);
        }
        _ => {}
    }
    // Une voix ne fait pas que s'ouvrir : elle s'arrondit et s'étire aussi.
    let beat = 0.5 + 0.5 * (t * 13.0 + form.phase).sin();
    let vowel = 0.5 + 0.5 * (t * 5.3 + form.phase * 2.0).sin();
    let spoken = if talking {
        0.16 + level.powf(0.8) * (0.42 + 0.5 * beat)
    } else {
        0.0
    };
    let (w, smile, skew, open) = if mood == Mood::Away {
        let breath = 0.5 + 0.5 * (t * 1.6).sin();
        (8.0 + 3.0 * breath, 0.0, 0.0, 0.28 + 0.16 * breath)
    } else if talking {
        let w = lerp(w.max(26.0), 42.0, 0.5) * (1.0 - 0.38 * vowel * level);
        (
            lerp(w, 60.0, shout),
            lerp(smile * 0.8, 0.35, shout),
            skew * (1.0 - shout),
            spoken.max(rest * 0.6),
        )
    } else {
        (w, smile, skew, rest)
    };
    let tall = lerp(open * 54.0, 66.0 + 6.0 * (t * 27.0).sin(), shout);
    let tall = if one { tall * 0.8 } else { tall };
    let my = my - 6.0 * shout;
    let middle =
        |k: f32| my + smile * (9.0 - 20.0 * k * k) + skew * k * -7.0 + (1.0 - k.abs()) * 0.5;
    let line = |f: &dyn Fn(f32) -> f32, w: f32, back: bool| -> Vec<Pos2> {
        (0..=16)
            .map(|i| {
                let k = i as f32 / 8.0 - 1.0;
                let k = if back { -k } else { k };
                pos2(200.0 + k * w, f(k))
            })
            .collect()
    };
    // Une bouche du catalogue : ce qu'elle ajoute, sous le trait puis par-dessus.
    let shown = if mood == Mood::Away { 0 } else { drawn_mouth };
    let wide_open = tall >= if extra == Extra::Grin { 40.0 } else { 5.0 };
    let (at, opened) = (pos2(200.0, my), (tall, wide_open));
    let held = Some((at + moved, tall < 5.0));
    let bulge = |k: f32| (1.0 - k * k).max(0.0).sqrt();
    let part = 0.42 - 0.27 * smile.max(0.0);
    let top = |k: f32| middle(k) - tall * part * bulge(k);
    let low = |k: f32| middle(k) + tall * (1.0 - part) * bulge(k);
    // Des lèvres épousent les bords de la bouche ouverte ; au-delà du coin, on le suit d'un bloc.
    let lip = |upper: bool, p: Pos2| {
        let from = own_mouth[0] + 8.0;
        let k = (p.x / from).clamp(-1.0, 1.0);
        let y = if upper {
            top(k) + p.y * 0.8
        } else {
            low(k) - 3.0 * bulge(k) + p.y * 0.75
        };
        pos2(200.0 + k * (w + 11.0) + p.x - k * from, y)
    };
    if bearded {
        add(Tint::Skin, 0.0, parting(&top, &low, w));
    }
    skin::mouth_layers(shown, &mut add, true, at, opened, &lip, (t, solid));
    let finish = |mut parts: Vec<Part>| {
        let mut add = |tint, width, points: Vec<Pos2>| {
            let points = points.into_iter().map(|p| p + moved).collect();
            parts.push(Part {
                tint,
                points,
                width,
                lips: bearded,
            });
        };
        skin::mouth_layers(shown, &mut add, false, at, opened, &lip, (t, solid));
        // À plat, sa bulle de chewing-gum : en volume, `carved` la peint.
        let worn = skin::carved(zogmate_proto::skin::MOUTH, shown).filter(|_| !solid);
        let blown = worn.into_iter().flatten().find_map(carved::Part::gum);
        if let Some((lip, middle, r)) = blown {
            for d in gum::shapes(at + lip, at + middle, r, now.gum, talking, t) {
                add(
                    Tint::Own(d.color.gamma_multiply(d.alpha)),
                    d.width,
                    d.points,
                );
            }
        }
        // En volume, `carved` peint le jet.
        let mut shapes = Vec::new();
        for jet in skin::jets(shown).iter().filter(|_| !solid) {
            let put = |[x, y, z]: [f32; 3]| [at.x + x, at.y + y, z];
            jet.shapes(t, level + shout, &put, &mut shapes);
        }
        for s in shapes {
            add(Tint::Own(s.color.gamma_multiply(s.alpha)), 0.0, s.points);
        }
        (parts, held)
    };
    if tall < 5.0 {
        if extra == Extra::Cat {
            let nose = [(190.0, -17.0), (210.0, -17.0), (200.0, -7.0)];
            let nose = nose.map(|(x, y)| pos2(x, my + y));
            add(Tint::Tongue, 0.0, nose.to_vec());
            let at = |i: i32| {
                let k = i as f32 / 12.0 - 1.0;
                pos2(
                    200.0 + k * w,
                    my + 13.0 * (k * PI).sin().abs() - 3.0 * k.abs(),
                )
            };
            add(Tint::Ink, 9.0, (0..=24).map(at).collect());
            return finish(parts);
        }
        if extra == Extra::Lips {
            let round = |k: f32| (1.0 - k * k).max(0.0).sqrt();
            let bow = |k: f32| 1.0 - 0.45 * (-(k / 0.17).powi(2)).exp();
            let up = |k: f32| middle(k) - 13.0 * round(k) * bow(k);
            let mut lips = line(&up, w + 6.0, false);
            let down = line(&|k| middle(k) + 15.0 * round(k), w + 6.0, true);
            lips.extend(down.into_iter().skip(1).take(15));
            add(Tint::Red, 0.0, lips);
            add(Tint::Ink, 4.5, line(&middle, w * 0.9, false));
            return finish(parts);
        }
        if extra == Extra::Tongue {
            let c = 200.0 + w * 0.35;
            let top = middle(0.35);
            let mut lick = vec![pos2(c - 13.0, top), pos2(c + 13.0, top)];
            lick.extend((0..=10).map(|i| {
                let (sin, cos) = (i as f32 / 10.0 * PI).sin_cos();
                pos2(c + cos * 13.0, top + 9.0 + sin * 13.0)
            }));
            add(Tint::Tongue, 0.0, lick);
        }
        if extra != Extra::Blank {
            add(Tint::Ink, 10.0, line(&middle, w, false));
        }
        if extra == Extra::Rabbit {
            let b = middle(0.0) + 1.0;
            let gum = [(183.0, b), (217.0, b), (215.0, b + 25.0), (185.0, b + 25.0)];
            add(Tint::Ink, 0.0, gum.map(|(x, y)| pos2(x, y)).to_vec());
            for x in [187.0, 201.5] {
                add(Tint::White, 0.0, tooth(x, b + 2.0, 11.5, 19.0));
            }
        }
        if extra == Extra::Fangs {
            for k in [-0.55, 0.55] {
                let (x, y) = (200.0 + k * w, middle(k) + 2.0);
                add(
                    Tint::White,
                    0.0,
                    vec![pos2(x - 7.5, y), pos2(x + 7.5, y), pos2(x, y + 17.0)],
                );
            }
        }
        return finish(parts);
    }
    let mut lips = line(&top, w + 5.0, false);
    lips.extend(line(&low, w + 5.0, true).into_iter().skip(1).take(15));
    if extra == Extra::Lips {
        let mut red = line(&|k| top(k) - 9.0 * bulge(k), w + 14.0, false);
        let under = line(&|k| low(k) + 11.0 * bulge(k), w + 14.0, true);
        red.extend(under.into_iter().skip(1).take(15));
        add(Tint::Red, 0.0, red);
    }
    add(Tint::Ink, 0.0, lips);
    if mood == Mood::Away || tall < 16.0 {
        return finish(parts);
    }
    if extra == Extra::Grin && tall < 40.0 {
        let upper = |k: f32| top(k * 0.86) + 4.5;
        let under = |k: f32| upper(k).max(low(k * 0.86) - 4.5);
        let mut teeth = line(&upper, w * 0.9, false);
        teeth.extend(line(&under, w * 0.9, true).into_iter().skip(1).take(15));
        add(Tint::White, 0.0, teeth);
        let half = |k: f32| (upper(k) + under(k)) / 2.0;
        add(Tint::Ink, 3.0, line(&half, w * 0.86, false));
        for k in [-0.5, 0.0, 0.5] {
            let x = 200.0 + k * w * 0.9;
            add(Tint::Ink, 3.0, vec![pos2(x, upper(k)), pos2(x, under(k))]);
        }
        skin::teeth_layers(shown, &mut add, w * 0.9, &upper, &|k| half(k) - 1.5, t);
        return finish(parts);
    }
    // La langue, posée au fond.
    let deep = |k: f32| low(k * 0.74) - 4.5;
    let back = |k: f32| (deep(0.0) - tall * 0.36 * bulge(k)).max(top(k * 0.74) + 4.0);
    let mut inside = line(&|k| back(k).min(deep(k)), w * 0.74, false);
    inside.extend(line(&deep, w * 0.74, true).into_iter().skip(1).take(15));
    add(Tint::Tongue, 0.0, inside);
    // Les dents : deux crocs, ou une rangée quand la bouche est grande.
    if extra == Extra::Fangs {
        for k in [-0.5, 0.5] {
            let (x, y) = (200.0 + k * w, top(k) + 3.0);
            let h = (tall * 0.36).min(20.0);
            add(
                Tint::White,
                0.0,
                vec![pos2(x - 8.0, y), pos2(x + 8.0, y), pos2(x, y + h)],
            );
        }
    } else if extra == Extra::Rabbit {
        for x in [186.0, 201.0] {
            let h = (tall * 0.42).min(24.0);
            add(Tint::White, 0.0, tooth(x, top(0.0) + 4.0, 13.0, h));
        }
    } else if tall > 30.0 {
        let h = ((tall - 30.0) * 0.5).min(13.0);
        let row = |k: f32| top(k * 0.8) + 4.5;
        let mut teeth = line(&row, w * 0.8, false);
        let under = |k: f32| row(k) + h * bulge(k).powf(0.5);
        teeth.extend(line(&under, w * 0.8, true).into_iter().skip(1).take(15));
        add(Tint::White, 0.0, teeth);
        skin::teeth_layers(shown, &mut add, w * 0.8, &row, &under, t);
    }
    finish(parts)
}

/// Un rectangle aux coins ronds, penché comme un pansement ; `half` : ses
/// demi-côtés.
fn plaster(at: Pos2, half: egui::Vec2, round: f32) -> Vec<Pos2> {
    let (sin, cos) = (-0.1f32).sin_cos();
    let corners = [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)];
    let point = |i: usize| {
        let ((x, y), q) = (corners[i / 6], (i / 6) as f32 - 1.0 + (i % 6) as f32 / 5.0);
        let p = vec2(x * (half.x - round), y * (half.y - round))
            + egui::Vec2::angled(q * PI / 2.0) * round;
        at + vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos)
    };
    (0..24).map(point).collect()
}

/// Une dent carrée, depuis son coin en haut à gauche.
fn tooth(x: f32, y: f32, w: f32, h: f32) -> Vec<Pos2> {
    let at = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    at.map(|(x, y)| pos2(x, y)).to_vec()
}

/// Les yeux qui ont leur propre dessin, autour de `c` ; `s` : le côté.
#[allow(clippy::too_many_arguments)]
fn drawn_eye(
    kind: Drawn,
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
    let put = |a: f32, b: f32| c + vec2(a * big, b * big * shut);
    let oval = |rx: f32, ry: f32, ox: f32, oy: f32, n: usize| -> Vec<Pos2> {
        let at = |i: usize| {
            let (sin, cos) = (i as f32 / n as f32 * TAU).sin_cos();
            put(ox + cos * rx, oy + sin * ry)
        };
        (0..n).map(at).collect()
    };
    // Une boule d'encre de `EYE` points reçoit un reflet en volume ; les autres non.
    const DULL: usize = EYE - 1;
    match kind {
        Drawn::Heart => {
            let beat = 1.0 + 0.07 * (t * 5.0).sin();
            let heart = |r: f32| -> Vec<Pos2> {
                let at = |i: i32| {
                    let a = i as f32 / 32.0 * TAU;
                    let y = 13.0 * a.cos()
                        - 5.0 * (2.0 * a).cos()
                        - 2.0 * (3.0 * a).cos()
                        - (4.0 * a).cos();
                    put(a.sin().powi(3) * r * beat, -y / 16.0 * r * beat + r * 0.05)
                };
                (0..32).map(at).collect()
            };
            add(Tint::Ink, 0.0, heart(52.0));
            add(Tint::Red, 0.0, heart(40.0));
            let shine = oval(8.0, 6.0, -17.0 + x * 4.0, -15.0 + y * 4.0, 14);
            add(Tint::White, 0.0, shine);
        }
        Drawn::Star => {
            let star = |r: f32| -> Vec<Pos2> {
                let at = |i: i32| {
                    let a = i as f32 / 10.0 * TAU - TAU / 4.0 + 0.1 * (t * 2.0).sin();
                    let q = if i % 2 == 1 { r * 0.56 } else { r };
                    put(a.cos() * q + x * 3.0, a.sin() * q + 3.0 + y * 3.0)
                };
                (0..10).map(at).collect()
            };
            add(Tint::Ink, 0.0, star(60.0));
            add(Tint::Gold, 0.0, star(43.0));
        }
        Drawn::Cat => {
            add(Tint::Ink, 0.0, oval(45.0, 45.0, 0.0, 0.0, EYE));
            add(Tint::Green, 0.0, oval(37.0, 37.0, 0.0, 0.0, DULL));
            let slit = 7.0 + 9.0 * level + 8.0 * shout;
            add(Tint::Ink, 0.0, oval(slit, 30.0, x * 16.0, y * 5.0, 20));
            add(Tint::White, 0.0, oval(7.0, 6.0, -14.0, -17.0, 14));
        }
        Drawn::Spiral => {
            add(Tint::Ink, 0.0, oval(45.0, 45.0, 0.0, 0.0, DULL));
            add(Tint::White, 0.0, oval(38.0, 38.0, 0.0, 0.0, DULL));
            let at = |i: i32| {
                let k = i as f32 / 33.0;
                let (sin, cos) = (k * TAU * 2.3 - t * 2.4 * s).sin_cos();
                put(cos * (2.0 + 29.0 * k), sin * (2.0 + 29.0 * k))
            };
            add(Tint::Ink, 6.0, (0..34).map(at).collect());
        }
        Drawn::Sparkle => {
            add(Tint::Ink, 0.0, oval(46.0, 46.0, 0.0, 0.0, DULL));
            let (x, y) = (x * 7.0, y * 7.0);
            add(Tint::White, 0.0, oval(16.0, 17.0, x - 13.0, y - 14.0, 18));
            add(Tint::White, 0.0, oval(8.0, 8.0, x + 15.0, y + 14.0, 14));
            add(Tint::White, 0.0, oval(4.0, 4.0, x + 19.0, y - 13.0, 10));
        }
        Drawn::Pearl => {
            let (x, y) = (x * 12.0, y * 10.0);
            add(Tint::Ink, 0.0, oval(22.0, 23.0, x, y, 26));
            add(Tint::White, 0.0, oval(6.5, 6.5, x - 7.0, y - 8.0, 14));
        }
        Drawn::Lash => {
            for a in [-0.35f32, -0.75, -1.15] {
                let b = a + 0.12;
                let lash = vec![
                    put(a.cos() * 40.0 * s, a.sin() * 40.0),
                    put(b.cos() * 60.0 * s, b.sin() * 60.0),
                ];
                add(Tint::Ink, 9.0, lash);
            }
        }
    }
}

/// Une face d'un objet en volume : pleine jusqu'à son bord, puis fondue au-delà. Sans cela,
/// un joint clair la séparerait de ses voisines.
fn facet(mesh: &mut Mesh, points: &[Pos2], color: Color32, feather: f32) {
    let sum = points.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2());
    let middle = (sum / points.len().max(1) as f32).to_pos2();
    let grown = |p: &Pos2| *p + (*p - middle).normalized() * feather * 1.6;
    let first = mesh.vertices.len() as u32;
    let n = points.len() as u32;
    if n == 4 {
        for p in points {
            mesh.colored_vertex(*p, color);
            mesh.colored_vertex(grown(p), Color32::TRANSPARENT);
        }
        mesh.add_triangle(first, first + 2, first + 4);
        mesh.add_triangle(first, first + 4, first + 6);
        for i in 0..n {
            let (a, b) = (first + i * 2, first + (i + 1) % n * 2);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
    } else {
        fill(
            mesh,
            &points.iter().map(grown).collect::<Vec<_>>(),
            color,
            feather,
        );
    }
}

/// À plat, ce qui est dans la peau et dépasse de la flamme se range à son bord.
fn tucked(outline: &[Pos2], mut points: Vec<Pos2>) -> Vec<Pos2> {
    for p in &mut points {
        let mut ends: Option<[f32; 2]> = None;
        for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            if (a.y > p.y) != (b.y > p.y) {
                let x = lerp(a.x, b.x, (p.y - a.y) / (b.y - a.y));
                ends = Some(ends.map_or([x; 2], |[l, r]| [l.min(x), r.max(x)]));
            }
        }
        if let Some([left, right]) = ends {
            p.x = p.x.clamp(left, right);
        }
    }
    points
}

/// Un trait d'un seul tenant : ses morceaux ne se recouvrent pas, et une forme
/// fermée se referme sans joint.
fn ribbon(
    mesh: &mut Mesh,
    points: &[Pos2],
    width: f32,
    color: Color32,
    feather: f32,
    closed: bool,
) {
    let n = points.len();
    if n < 2 {
        return;
    }
    let r = width / 2.0;
    let first = mesh.vertices.len() as u32;
    let normal = |a: Pos2, b: Pos2| (b - a).normalized().rot90();
    for i in 0..n {
        let before = (closed || i > 0).then(|| normal(points[(i + n - 1) % n], points[i]));
        let after = (closed || i + 1 < n).then(|| normal(points[i], points[(i + 1) % n]));
        let sum = before.or(after).unwrap_or_default() + after.or(before).unwrap_or_default();
        // Au coin, le trait garde son épaisseur, sans pointe démesurée.
        let out = sum * 2.0 / sum.length_sq().max(1.6);
        for (far, ink) in [
            (-r - feather, Color32::TRANSPARENT),
            ((feather - r).min(0.0), color),
            ((r - feather).max(0.0), color),
            (r + feather, Color32::TRANSPARENT),
        ] {
            mesh.colored_vertex(points[i] + out * far, ink);
        }
    }
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b) = (first + i as u32 * 4, first + ((i + 1) % n) as u32 * 4);
        for k in 0..3 {
            mesh.add_triangle(a + k, a + k + 1, b + k);
            mesh.add_triangle(b + k, a + k + 1, b + k + 1);
        }
    }
    if closed {
        return;
    }
    for (end, other) in [(points[0], points[1]), (points[n - 1], points[n - 2])] {
        // Un demi-disque ferme chaque bout.
        let side = normal(end, other);
        let from = side.angle();
        let cap = |i: i32| end + egui::Vec2::angled(from + i as f32 / 8.0 * PI) * r;
        fill(mesh, &(0..=8).map(cap).collect::<Vec<_>>(), color, feather);
    }
}

/// Un trait à bouts ronds.
fn stroke(mesh: &mut Mesh, points: &[Pos2], width: f32, color: Color32, feather: f32) {
    let r = width / 2.0;
    let dot: [egui::Vec2; 12] = std::array::from_fn(|i| {
        let (sin, cos) = (i as f32 / 12.0 * TAU).sin_cos();
        vec2(cos, sin) * r
    });
    for p in points {
        fill(mesh, &dot.map(|d| *p + d), color, feather);
    }
    for w in points.windows(2) {
        let n = (w[1] - w[0]).normalized().rot90() * r;
        fill(
            mesh,
            &[w[0] - n, w[1] - n, w[1] + n, w[0] + n],
            color,
            feather,
        );
    }
}

/// Braises : une voix se voit partout de la même façon, des points qui
/// s'allument de bas en haut.
pub fn embers(
    painter: &egui::Painter,
    rect: egui::Rect,
    (cols, rows): (usize, usize),
    t: f32,
    level: f32,
    off: Color32,
) {
    let step = vec2(rect.width() / cols as f32, rect.height() / rows as f32);
    let beat = (t * 14.0).floor();
    for i in 0..cols * rows {
        let (col, row) = (i % cols, i / cols);
        let x = if cols > 1 {
            col as f32 / (cols - 1) as f32
        } else {
            0.5
        };
        let shape = 0.42 + 0.58 * (-(x - 0.42).powi(2) / 0.07).exp();
        let h = level
            * shape
            * (0.62 + 0.38 * (beat * 0.9 + col as f32 * 2.3).sin())
            * (rows as f32 + 0.6);
        let k = cl(h - row as f32);
        let lit = k > 0.1 || (row == 0 && level > 0.03);
        let at = pos2(
            rect.left() + (col as f32 + 0.5) * step.x,
            rect.bottom() - (row as f32 + 0.5) * step.y,
        );
        let color = if lit {
            mix(
                Color32::from_rgb(0xff, 0x50, 0x2b),
                Color32::from_rgb(0xff, 0xd0, 0x8a),
                cl(row as f32 / (rows as f32 - 0.4)),
            )
        } else {
            off
        };
        let r = step.x.min(step.y) * if lit { 0.3 + 0.12 * k.max(0.3) } else { 0.2 };
        painter.circle_filled(at, r, color);
    }
}

/// Les braises en couronne, au bord d'un bouton rond : elles s'allument du bas vers le
/// haut, des deux côtés à la fois, avec la force de la voix.
pub fn ember_ring(painter: &egui::Painter, center: Pos2, radius: f32, level: f32, off: Color32) {
    const COUNT: usize = 18;
    let away = radius * 0.82;
    for i in 0..COUNT {
        let turn = (i as f32 + 0.5) / COUNT as f32 * std::f32::consts::TAU;
        // 0 tout en bas, 1 tout en haut.
        let height = (1.0 - turn.cos()) / 2.0;
        let k = cl((level - height) * 6.0 + 0.5);
        let low = Color32::from_rgb(0xff, 0x50, 0x2b);
        let high = Color32::from_rgb(0xff, 0xd0, 0x8a);
        let color = mix(off, mix(low, high, height), k);
        let at = center + vec2(turn.sin(), turn.cos()) * away;
        painter.circle_filled(at, radius * (0.045 + 0.035 * k), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Le raccourci des contours sans creux donne les mêmes triangles que la recherche.
    #[test]
    fn a_round_shape_is_cut_the_same_way() {
        let mut found = 0;
        for n in 3..40u32 {
            for turns in 1..3u32 {
                for lean in [0.0, 0.3] {
                    let pts: Vec<Pos2> = (0..n)
                        .map(|i| {
                            let a = i as f32 / n as f32 * TAU * turns as f32 + lean;
                            pos2(80.0 + 40.0 * a.cos(), 70.0 + 25.0 * a.sin())
                        })
                        .collect();
                    assert!(turns == 1 || !round(&pts), "{n} coins, {turns} tours");
                    if !round(&pts) {
                        continue;
                    }
                    found += 1;
                    let (mut quick, mut slow) = (Mesh::default(), Mesh::default());
                    fill(&mut quick, &pts, Color32::WHITE, 0.5);
                    ears(&mut slow, 0, &pts);
                    // On compare les triangles, pas le coin par lequel chacun commence.
                    let all = |m: &[u32]| -> HashSet<[u32; 3]> {
                        (m.as_chunks::<3>().0.iter())
                            .map(|t| {
                                let mut t = *t;
                                let least = (0..3).min_by_key(|i| t[*i]).unwrap();
                                t.rotate_left(least);
                                t
                            })
                            .collect()
                    };
                    assert_eq!(all(&quick.indices[n as usize * 6..]), all(&slow.indices));
                }
            }
        }
        assert!(found > 60, "{found}");
        let hollow = [(0.0, 0.0), (9.0, 0.0), (3.0, 3.0), (0.0, 9.0)];
        assert!(!round(&hollow.map(|(x, y)| pos2(x, y))));
    }

    fn area(mesh: &Mesh) -> f32 {
        let at = |i: u32| mesh.vertices[i as usize].pos;
        let one = |t: &[u32]| {
            let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
            ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() / 2.0
        };
        mesh.indices.chunks(3).map(one).sum()
    }

    /// Le remplissage couvre toute la forme et rien d'autre, creux compris.
    #[test]
    fn every_flame_is_filled() {
        for shape in 1..=zogmate_proto::SHAPES {
            for mood in [Mood::Calm, Mood::Mute, Mood::Deaf, Mood::Away] {
                for step in 0..40 {
                    let level = (step % 5) as f32 / 4.0;
                    let now = Now {
                        t: step as f32 * 0.37,
                        level: if mood == Mood::Calm { level } else { 0.0 },
                        pose: Pose::of(mood),
                        ..Default::default()
                    };
                    let form = Form::new(&format!("p{step}"), shape);
                    let mut points = Vec::new();
                    flatten(&trace(&form, now)[0], 6, &mut points);
                    assert!(points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
                    let n = points.len();
                    let whole: f32 = (0..n)
                        .map(|i| {
                            let (a, b) = (points[i], points[(i + 1) % n]);
                            a.x * b.y - b.x * a.y
                        })
                        .sum::<f32>()
                        .abs()
                        / 2.0;
                    let mut mesh = Mesh::default();
                    fill(&mut mesh, &points, Color32::WHITE, 0.0);
                    let got = area(&mesh);
                    assert!(
                        (got - whole).abs() < whole * 0.05,
                        "{shape} {mood:?} {step} : {got} au lieu de {whole}"
                    );
                }
            }
        }
    }

    /// En tournant, un maquillage ou un tatouage se replie au bord de la flamme : on n'en
    /// peint que l'intérieur, jamais un grand aplat en travers du visage.
    #[test]
    fn a_folded_shape_never_spills() {
        use zogmate_proto::skin::{MAKEUP, PLACES, TATTOO, count};
        let clean = |points: &[Pos2], what: &str| {
            let sides = || points.iter().zip(points.iter().cycle().skip(1));
            let inside = |p: Pos2| {
                let around = sides().map(|(a, b)| {
                    let turn = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
                    i32::from(a.y <= p.y && b.y > p.y && turn > 0.0)
                        - i32::from(b.y <= p.y && a.y > p.y && turn < 0.0)
                });
                around.sum::<i32>() != 0
            };
            let near = |p: Pos2| {
                sides().any(|(a, b)| {
                    let along = *b - *a;
                    let k = cl((p - *a).dot(along) / along.length_sq().max(1e-9));
                    p.distance(*a + along * k) < 1.5
                })
            };
            let mut mesh = Mesh::default();
            let rim = filled(&mut mesh, points, Color32::WHITE, 0.6);
            assert!(mesh.is_valid());
            for t in mesh.indices[rim..].as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| mesh.vertices[i as usize].pos.to_vec2());
                let middle = ((a + b + c) / 3.0).to_pos2();
                assert!(inside(middle) || near(middle), "{what} : {middle:?}");
            }
            area(&mesh)
        };
        // Un nœud : ses deux moitiés tournent en sens contraire, et toutes deux sont pleines.
        let knot = [(0.0, 0.0), (40.0, 30.0), (40.0, 0.0), (0.0, 30.0)];
        let got = clean(&knot.map(|(x, y)| pos2(x, y)), "nœud");
        assert!((600.0..700.0).contains(&got), "{got}");
        for place in [MAKEUP, TATTOO] {
            for item in 1..=count(place) {
                let mut skin = [0; PLACES];
                skin[place] = item;
                let form = Form::new("abc", 2).dressed(&skin);
                for step in 0..12 {
                    let (back, spin) = turned_by(step as f32 / 12.0 * TAU);
                    let flame = Flame {
                        form: &form,
                        now: Now::default(),
                        mood: Mood::Calm,
                        color: Color32::RED,
                        gaze: Gaze::default(),
                        back,
                        spin,
                        light: None,
                    };
                    let (hull, bones) = (hull(&form), grow(&form, flame.now).1);
                    let turn = flame.turning(&hull, &bones, false);
                    let wearer = skin::Wearer {
                        skin: form.skin,
                        one: false,
                        wide: form.wide,
                        phase: form.phase,
                        mood: Mood::Calm,
                        back,
                        spin,
                        solid: true,
                    };
                    let pieces = skin::pieces(wearer, When::Under, flame.now, flame.gaze);
                    for p in pieces.iter().filter(|p| p.width == 0.0) {
                        for l in turn.of(p, &p.points) {
                            clean(
                                &thinned(l.points, true, 0.12),
                                &format!("{place} {item} {step}"),
                            );
                        }
                    }
                }
            }
        }
    }

    /// Éclairée, une flamme garde le même contour, sans trou ni recouvrement.
    #[test]
    fn a_lit_flame_has_the_same_shape() {
        let light = Light {
            sky: [0.8, 0.9, 1.2],
            day: 0.4,
            fire: vec2(0.6, 0.8),
            behind: false,
            warm: 0.7,
            own: 0.0,
        };
        for shape in 1..=zogmate_proto::SHAPES {
            let form = Form::new("abc", shape);
            let mut points = Vec::new();
            flatten(&trace(&form, Now::default())[0], 8, &mut points);
            let (mut flat, mut lit) = (Mesh::default(), Mesh::default());
            fill(&mut flat, &points, Color32::WHITE, 0.4);
            let color = |p: Pos2| light.on(Color32::from_rgb(0xe8, 0xb0, 0x4a), p, 0.0);
            fill_lit(&mut lit, &points, color, 0.4, 46.0);
            assert!((area(&flat) - area(&lit)).abs() < area(&flat) * 0.001);
            assert!(lit.vertices.len() < 3500, "{}", lit.vertices.len());
        }
    }

    /// Au pied d'une flamme, dans l'ombre, une barbe blanche reste blanche et une noire
    /// reste noire.
    #[test]
    fn a_beard_keeps_its_color_in_the_shade() {
        for (day, warm) in [(0.0, 0.0), (0.0, 0.7), (1.0, 0.0)] {
            let light = Light {
                sky: [1.0; 3],
                day,
                fire: vec2(0.6, 0.8),
                behind: false,
                warm,
                own: 0.0,
            };
            for at in [pos2(110.0, 330.0), pos2(200.0, 340.0), pos2(290.0, 330.0)] {
                let white = light.on_hair(Color32::from_rgb(0xf4, 0xf1, 0xea), at, 0.0);
                assert!(white.r().min(white.g()).min(white.b()) > 200, "{white:?}");
                let black = light.on_hair(Color32::from_rgb(0x1f, 0x1b, 0x1e), at, 0.0);
                assert!(black.r().max(black.g()).max(black.b()) < 80, "{black:?}");
            }
        }
    }

    /// Où que soit le feu, deux ailes blanches sont du même blanc, et deux oreilles de la
    /// même couleur.
    #[test]
    fn both_halves_of_a_pair_are_lit_alike() {
        for (day, warm, x, behind) in [
            (0.0, 0.0, 0.0, false),
            (0.2, 0.7, -0.8, true),
            (0.2, 0.7, 0.8, false),
            (1.0, 0.3, 0.6, false),
        ] {
            let light = Light {
                sky: [0.8, 0.9, 1.2],
                day,
                fire: vec2(x, -0.6),
                behind,
                warm,
                own: 0.0,
            };
            for y in [80.0, 240.0, 330.0] {
                let [left, right] = [pos2(80.0, y), pos2(320.0, y)];
                let gap = |a: Color32, b: Color32| {
                    let far = |i: usize| a[i].abs_diff(b[i]);
                    far(0).max(far(1)).max(far(2))
                };
                let ear = |at| light.on_piece(Color32::from_rgb(0xe8, 0xb0, 0x4a), at, 0.0);
                assert!(gap(ear(left), ear(right)) <= 1);
                let wing = |at| light.on_hair(Color32::WHITE, at, 0.0);
                assert!(gap(wing(left), wing(right)) <= 1);
                let white = wing(left);
                assert!(white.r().min(white.g()).min(white.b()) > 215, "{white:?}");
            }
        }
    }

    /// Une même personne garde sa flamme, deux voisines n'ont pas la même.
    /// Un dessin en petit perd des points, jamais sa forme.
    #[test]
    fn a_small_drawing_keeps_its_shape_with_fewer_points() {
        let circle = |n: usize| -> Vec<Pos2> {
            let at =
                |i: usize| pos2(50.0, 50.0) + 10.0 * egui::Vec2::angled(i as f32 / n as f32 * TAU);
            (0..n).map(at).collect()
        };
        let few = thinned(circle(400), true, 0.1);
        assert!((12..60).contains(&few.len()), "{}", few.len());
        for (i, a) in few.iter().enumerate() {
            let middle = a.lerp(few[(i + 1) % few.len()], 0.5);
            assert!(middle.distance(pos2(50.0, 50.0)) > 9.85, "{middle}");
        }
        // Un trait garde ses deux bouts, un angle franc reste, et une forme écrasée
        // ne casse rien.
        let line: Vec<Pos2> = (0..20)
            .map(|i| pos2(i as f32, (i as f32 - 9.0).max(0.0)))
            .collect();
        let ends = [pos2(0.0, 0.0), pos2(9.0, 0.0), pos2(19.0, 10.0)];
        assert_eq!(thinned(line, false, 0.1), ends);
        assert!(!thinned(vec![pos2(3.0, 3.0); 9], true, 0.1).is_empty());
    }

    #[test]
    fn a_flame_belongs_to_someone() {
        assert_eq!(Form::new("abc", 3), Form::new("abc", 3));
        assert_ne!(Form::new("abc", 3), Form::new("abd", 3));
        assert_ne!(Form::new("abc", 3), Form::new("abc", 4));
    }

    /// Chaque visage se dessine sans point perdu, à toute humeur et à tout
    /// volume, et reste sur le corps.
    #[test]
    fn every_face_holds_on_its_flame() {
        assert_eq!(LOOKS.len(), usize::from(zogmate_proto::FACES));
        let moods = [
            Mood::Calm,
            Mood::Talking,
            Mood::Mute,
            Mood::Deaf,
            Mood::Away,
        ];
        for face in 1..=zogmate_proto::FACES {
            let form = Form::new("abc", zogmate_proto::join_shape(3, face));
            assert_eq!(form.face(), face);
            for (mood, step) in moods.into_iter().flat_map(|m| (0..30).map(move |i| (m, i))) {
                let part = step as f32 / 29.0;
                let now = Now {
                    t: step as f32 * 0.21,
                    level: part,
                    shout: (part * 2.0 - 1.0).max(0.0),
                    pose: Pose::of(mood),
                    ..Default::default()
                };
                let gaze = Gaze {
                    x: part * 2.0 - 1.0,
                    y: 1.0 - part * 2.0,
                    aim: 0.0,
                    blink: step % 7 == 0,
                };
                let parts = features(&form, mood, now, gaze, false).0;
                assert!(parts.len() >= 2, "{face} {mood:?}");
                let low = now.pose.sag * 150.0;
                for p in parts.iter().flat_map(|p| &p.points) {
                    let inside =
                        (75.0..=325.0).contains(&p.x) && (165.0..=366.0 + low).contains(&p.y);
                    assert!(inside, "{face} {mood:?} {step} : {p:?}");
                }
            }
        }
    }

    /// Des lèvres bordent toute la bouche qui parle, du murmure au cri.
    #[test]
    fn lips_follow_the_mouth_they_frame() {
        use zogmate_proto::skin::{self as slots, PLACES, count};
        let holds = |shape: &[Pos2], p: Pos2| {
            let after = shape.iter().cycle().skip(1);
            let crossed = shape.iter().zip(after).filter(|(a, b)| {
                (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
            });
            crossed.count() % 2 == 1
        };
        for name in ["Gloss", "Gothique", "Bisou"] {
            let item =
                (1..=count(slots::MOUTH)).find(|n| skin::item_name(slots::MOUTH, *n) == name);
            let mut worn = [0; PLACES];
            worn[slots::MOUTH] = item.unwrap();
            for (face, step) in [1, 8]
                .into_iter()
                .flat_map(|f| (0..60).map(move |i| (f, i)))
            {
                let form = Form::new("abc", zogmate_proto::join_shape(3, face)).dressed(&worn);
                let part = step as f32 / 59.0;
                let now = Now {
                    t: step as f32 * 0.17,
                    level: part,
                    shout: (part * 2.0 - 1.0).max(0.0),
                    ..Default::default()
                };
                let parts = features(&form, Mood::Talking, now, Gaze::default(), false).0;
                // Le seul tracé plein à 32 points : un œil en a 28.
                let mouth =
                    |p: &Part| p.tint == Tint::Ink && p.width == 0.0 && p.points.len() == 32;
                let at = parts.iter().position(mouth).unwrap();
                let lips: Vec<_> = parts[..at]
                    .iter()
                    .filter(|p| matches!(p.tint, Tint::Own(_)))
                    .collect();
                assert_eq!(lips.len(), 2, "{name}");
                for p in &parts[at].points {
                    let framed = lips.iter().any(|l| holds(&l.points, *p));
                    assert!(framed, "{name} {face} {step} : {p:?}");
                }
            }
        }
    }

    /// Une barbe s'ouvre autour de la bouche, et la bouche y reste quand la tête tourne.
    #[test]
    fn a_mouth_stays_in_its_beard() {
        use zogmate_proto::skin::{self as slots, BEARD, MOUTH, PLACES, count};
        let named = |name| (1..=count(BEARD)).find(|n| slots::name(BEARD, *n) == Some(name));
        let dressed = |beard: u8, mouth: u8| {
            let mut worn = [0; PLACES];
            (worn[BEARD], worn[MOUTH]) = (beard, mouth);
            Form::new("abc", 3).dressed(&worn)
        };
        // Une moustache ou un bouc laissent la bouche libre.
        for name in ["Moustache", "Bouc", "Collier", "Barbe de 3 jours"] {
            let form = dressed(named(name).unwrap(), 0);
            assert!(!skin::mouth_in_beard(form.skin), "{name}");
        }
        for name in ["Barbe étoilée", "Barbe bouclée", "Barbe longue"] {
            for (mouth, step) in (1..=count(MOUTH)).flat_map(|m| (-6..=6).map(move |i| (m, i))) {
                let form = dressed(named(name).unwrap(), mouth);
                let flame = Flame {
                    form: &form,
                    now: Now::default(),
                    mood: Mood::Calm,
                    color: Color32::RED,
                    gaze: Gaze::default(),
                    back: false,
                    spin: step as f32 * 0.2,
                    light: None,
                };
                let (hull, bones) = (hull(&form), grow(&form, flame.now).1);
                let turn = flame.turning(&hull, &bones, false);
                let parts = features(&form, flame.mood, flame.now, flame.gaze, true).0;
                let all: Vec<_> = parts.iter().filter(|p| p.lips).collect();
                assert_eq!(all[0].tint, Tint::Skin, "{name} {mouth}");
                // Son milieu est posé sur la barbe, devant la joue, jusqu'au profil.
                let middle = egui::Rect::from_points(&all[0].points).center();
                let near = turn.beard(middle);
                assert!(near > turn.hide.face(middle), "{name} {mouth}");
                let piece = Piece {
                    hold: Hold::Lips,
                    ..Default::default()
                };
                let seen = turn.of(&piece, &all[0].points);
                let seen: Vec<_> = seen.iter().flat_map(|l| l.points.clone()).collect();
                let to = CX + near * BODY * flame.spin.sin();
                let wide = egui::Rect::from_points(&seen);
                assert!(wide.expand(20.0).x_range().contains(to), "{name} {step}");
            }
        }
    }

    /// Taillées dans une flamme, ses facettes la couvrent toute, sans en dépasser.
    #[test]
    fn a_gem_is_cut_to_the_shape_of_its_flame() {
        use zogmate_proto::skin::{MATTER, SLOTS, count, name};
        let gems = [
            "Rubis",
            "Diamant",
            "Saphir",
            "Émeraude",
            "Topaze",
            "Améthyste",
        ]
        .map(|gem| {
            let item = (1..=count(MATTER)).find(|n| name(MATTER, *n) == Some(gem));
            let mut skin = [0; SLOTS.len()];
            skin[MATTER] = item.unwrap();
            skin
        });
        let shapes = 1..=zogmate_proto::SHAPES;
        for (shape, skin) in shapes.flat_map(|s| gems.map(|skin| (s, skin))) {
            let form = Form::new("abc", shape).dressed(&skin);
            assert_eq!(skin::gem(form.skin), 1);
            let now = Now::default();
            let mut outline = Vec::new();
            flatten(&trace(&form, now)[0], 8, &mut outline);
            let wearer = skin::Wearer {
                skin: form.skin,
                one: false,
                wide: form.wide,
                phase: form.phase,
                mood: Mood::Calm,
                back: false,
                spin: 0.0,
                solid: false,
            };
            let size = |points: &[Pos2]| {
                let next = points.iter().cycle().skip(1);
                let twice: f32 = points
                    .iter()
                    .zip(next)
                    .map(|(a, b)| a.x * b.y - b.x * a.y)
                    .sum();
                twice.abs() / 2.0
            };
            let facets = skin::pieces(wearer, When::Under, now, Gaze::default());
            // Le fond de la pierre se devine au travers de sa table : il ne compte pas.
            let covered: f32 = (facets.iter())
                .filter(|p| p.cut && p.width == 0.0 && p.alpha == 1.0)
                .flat_map(|p| clipped(&outline, &p.points))
                .map(|points| size(&points))
                .sum();
            let whole = size(&outline);
            assert!(
                (covered / whole - 1.0).abs() < 0.01,
                "{shape}: {covered} / {whole}"
            );
        }
    }

    /// Chaque objet se dessine à toute humeur, à plat comme en volume, sans point
    /// perdu ni forme démesurée.
    #[test]
    fn every_item_holds_on_its_flame() {
        use zogmate_proto::skin::{SLOTS, count};
        let items = (0..SLOTS.len()).flat_map(|s| (1..=count(s)).map(move |n| (s, n)));
        // Un outil est tenu à côté du corps, ou tourne autour, et une
        // longue barbe pend sous lui ; le reste s'en éloigne peu.
        let twice = |(slot, item)| {
            let second = zogmate_proto::skin::second(slot).map(|place| (place, item));
            std::iter::once((slot, item)).chain(second)
        };
        for (place, item) in items.flat_map(twice) {
            let slot = zogmate_proto::skin::family(place);
            let mut skin = [0; zogmate_proto::skin::PLACES];
            skin[place] = item;
            for face in [1, 8] {
                let shape = zogmate_proto::join_shape(1 + item % 9, face);
                let form = Form::new("abc", shape).dressed(&skin);
                assert_ne!(form, Form::new("abc", shape), "{slot} {item}");
                for mood in [
                    Mood::Calm,
                    Mood::Talking,
                    Mood::Mute,
                    Mood::Deaf,
                    Mood::Away,
                ] {
                    for (step, back, spin) in [
                        (0, false, 0.0),
                        (3, true, 0.0),
                        (7, false, 0.0),
                        (9, true, 0.0),
                        (2, true, 1.5),
                        (4, false, -1.2),
                        (6, true, -0.4),
                    ] {
                        let part = step as f32 / 9.0;
                        let flame = Flame {
                            form: &form,
                            now: Now {
                                t: step as f32 * 0.31,
                                level: part,
                                shout: part,
                                pose: Pose::of(mood),
                                ..Default::default()
                            },
                            mood,
                            color: Color32::RED,
                            gaze: Gaze {
                                x: part * 2.0 - 1.0,
                                y: 0.5,
                                aim: part,
                                blink: step == 7,
                            },
                            back,
                            spin,
                            light: None,
                        };
                        let mut art = Art::default();
                        flame.mesh(&mut art, Pos2::ZERO, 400.0, 1.0);
                        flame.behind(&mut art, Pos2::ZERO, 400.0, 1.0);
                        flame.over(&mut art, Pos2::ZERO, 400.0, 1.0);
                        for p in art.vertices().map(|v| v.pos) {
                            let far = if slot == zogmate_proto::skin::TOOL {
                                500.0
                            } else {
                                // Une queue s'étire quand on tourne autour d'elle.
                                400.0
                            };
                            let near = p.x.abs() < far && (-900.0..130.0).contains(&p.y);
                            assert!(near, "{slot} {item} {mood:?} {step} : {p:?}");
                        }
                    }
                }
            }
        }
    }

    /// Sa main gauche passe de droite à gauche quand elle se retourne, et rien ne
    /// saute au moment où elle est de profil.
    #[test]
    fn a_turn_carries_the_hand_and_never_jumps() {
        let form = Form::new("abc", 3);
        let turned = |back: bool, spin: f32| Flame {
            form: &form,
            now: Now::default(),
            mood: Mood::Calm,
            color: Color32::RED,
            gaze: Gaze::default(),
            back,
            spin,
            light: None,
        };
        let at = |f: &Flame, x: f32, hold, side| -> Vec<Vec<Pos2>> {
            let (hull, bones) = (hull(f.form), grow(f.form, f.now).1);
            let piece = Piece {
                hold,
                side,
                ..Default::default()
            };
            let corners = [(-6.0, 240.0), (6.0, 240.0), (6.0, 252.0), (-6.0, 252.0)];
            let points = corners.map(|(a, y)| pos2(x + a, y));
            let all = f.turning(&hull, &bones, false).of(&piece, &points);
            all.into_iter().map(|l| l.points).collect()
        };
        let hand = |back| at(&turned(back, 0.0), 334.0, Hold::Hand, Side::Both)[0][0].x;
        assert!(hand(false) > 320.0 && hand(true) < 80.0);
        let (before, after) = (
            turned(true, PI / 2.0 - 0.001),
            turned(false, 0.001 - PI / 2.0),
        );
        for (hold, x) in [
            (Hold::Hand, 334.0),
            (Hold::Back, 210.0),
            (Hold::Ball, 210.0),
            (Hold::Neck, 210.0),
            (Hold::Suit, 210.0),
        ] {
            let sides = [&before, &after].map(|f| at(f, x, hold, Side::Front));
            let [a, b] = sides.map(|s| s.first().map(|p| p[0].x));
            assert_eq!(a.is_some(), b.is_some(), "{hold:?}");
            assert!(
                (a.unwrap_or(0.0) - b.unwrap_or(0.0)).abs() < 8.0,
                "{hold:?} {a:?} {b:?}"
            );
        }
        for (a, b) in
            (before.volume(Pos2::ZERO, 400.0).tips.iter()).zip(after.volume(Pos2::ZERO, 400.0).tips)
        {
            assert!((a[0] - b[0]).abs() < 0.02 && (a[2] - b[2]).abs() < 0.02);
        }
    }

    /// Un tatouage, un maquillage et une matière sont dans la peau : d'où qu'on regarde,
    /// aucun de leurs points ne sort de la flamme.
    #[test]
    fn what_is_in_the_skin_stays_on_it() {
        use zogmate_proto::skin::{MAKEUP, MATTER, PLACES, TATTOO, TATTOO_BACK, count, family};
        for (place, shape) in [(MATTER, 2), (TATTOO, 5), (TATTOO_BACK, 7), (MAKEUP, 9)] {
            for item in 1..=count(family(place)) {
                let mut skin = [0; PLACES];
                skin[place] = item;
                let form = Form::new("abc", shape).dressed(&skin);
                for step in 0..16 {
                    let (back, spin) = turned_by(step as f32 / 16.0 * TAU);
                    let flame = Flame {
                        form: &form,
                        now: Now::default(),
                        mood: Mood::Calm,
                        color: Color32::RED,
                        gaze: Gaze::default(),
                        back,
                        spin,
                        light: None,
                    };
                    let (hull, bones) = (hull(&form), grow(&form, flame.now).1);
                    let turn = flame.turning(&hull, &bones, false);
                    let wearer = skin::Wearer {
                        skin: form.skin,
                        one: false,
                        wide: form.wide,
                        phase: form.phase,
                        mood: Mood::Calm,
                        back,
                        spin,
                        solid: true,
                    };
                    for p in skin::pieces(wearer, When::Under, flame.now, flame.gaze) {
                        for q in turn.of(&p, &p.points).iter().flat_map(|l| &l.points) {
                            let [left, right] = turn.hide.sides(q.y);
                            let on = (left - 0.5..=right + 0.5).contains(&q.x);
                            assert!(on, "{place} {item} {step} : {q:?} {left} {right}");
                        }
                    }
                }
            }
        }
    }

    /// Un petit motif tourne d'un bloc : jamais étiré, et jamais sous le pied de la flamme.
    #[test]
    fn a_small_motif_is_never_stretched() {
        use zogmate_proto::skin::{MATTER, PLACES, count};
        let size = |all: &[Pos2]| egui::Rect::from_points(all).size();
        let mut seen = 0;
        for item in 1..=count(MATTER) {
            let mut skin = [0; PLACES];
            skin[MATTER] = item;
            let form = Form::new("abc", 4).dressed(&skin);
            for step in 0..16 {
                let (back, spin) = turned_by(step as f32 / 16.0 * TAU);
                let flame = Flame {
                    form: &form,
                    now: Now::default(),
                    mood: Mood::Calm,
                    color: Color32::RED,
                    gaze: Gaze::default(),
                    back,
                    spin,
                    light: None,
                };
                let (hull, bones) = (hull(&form), grow(&form, flame.now).1);
                let turn = flame.turning(&hull, &bones, false);
                let wearer = skin::Wearer {
                    skin: form.skin,
                    one: false,
                    wide: form.wide,
                    phase: form.phase,
                    mood: Mood::Calm,
                    back,
                    spin,
                    solid: true,
                };
                let all = skin::pieces(wearer, When::Under, flame.now, flame.gaze);
                for p in all.iter().filter(|p| p.motif.is_some()) {
                    for l in turn.of(p, &p.points) {
                        let (own, now) = (size(&p.points), size(&l.points));
                        // Le bord le resserre en biais : à quelques points près.
                        let whole = now.x <= own.x + 4.0 && now.y <= own.y + 4.0;
                        assert!(whole, "{item} {step} : {own:?} {now:?}");
                        let low = turn.hide.foot() + 0.5;
                        assert!(l.points.iter().all(|q| q.y <= low), "{item} {step}");
                        seen += 1;
                    }
                }
            }
        }
        assert!(seen > 0);
    }

    /// De dos, le corps cache un nœud papillon et le visage d'une barbe : on n'en peint
    /// rien par-dessus lui.
    #[test]
    fn the_body_hides_what_is_in_front_of_it() {
        use zogmate_proto::skin::{BEARD, GLASSES, HEAD, PLACES, TRIM, count, name};
        for (place, own) in [
            (TRIM, "Papillon"),
            (TRIM, "Médaille"),
            (BEARD, "Barbe à papa"),
            (GLASSES, "Monocle"),
            (HEAD, "Nœud"),
        ] {
            let mut skin = [0; PLACES];
            let item = (1..=count(place)).find(|n| name(place, *n) == Some(own));
            skin[place] = item.unwrap();
            let form = Form::new("abc", 3).dressed(&skin);
            for (back, seen) in [(false, true), (true, false)] {
                let flame = Flame {
                    form: &form,
                    now: Now::default(),
                    mood: Mood::Calm,
                    color: Color32::RED,
                    gaze: Gaze::default(),
                    back,
                    spin: 0.0,
                    light: None,
                };
                let mut art = Art::default();
                flame.over(&mut art, Pos2::ZERO, 400.0, 1.0);
                let form = Form::new("abc", 3);
                let mut bare = Art::default();
                Flame {
                    form: &form,
                    ..flame
                }
                .over(&mut bare, Pos2::ZERO, 400.0, 1.0);
                let more = art.mesh.vertices.len() > bare.mesh.vertices.len();
                assert_eq!(more, seen, "{own} {back}");
            }
        }
    }

    /// Un objet en vrai volume se voit de face et de profil : il ne devient jamais une
    /// ligne. Le dessin à plat s'efface devant lui.
    #[test]
    fn a_carved_object_is_never_flat() {
        use zogmate_proto::skin::{HEAD, MOUTH, PLACES, TRIM, count, name};
        for (place, names) in [
            (MOUTH, ["Pipe à bulles", "Chewing-gum", "Sucette"]),
            (HEAD, ["Canard", "Casque", "Licorne"]),
            (TRIM, ["Jetpack", "Sac à dos", "Sac à dos"]),
        ] {
            for own in names {
                let mut skin = [0; PLACES];
                let item = (1..=count(place)).find(|n| name(place, *n) == Some(own));
                skin[place] = item.unwrap();
                let form = Form::new("abc", 3).dressed(&skin);
                for spin in [0.0, 0.8, 1.5, -1.5] {
                    let flame = Flame {
                        form: &form,
                        now: Now::default(),
                        mood: Mood::Calm,
                        color: Color32::RED,
                        gaze: Gaze::default(),
                        back: false,
                        spin,
                        light: None,
                    };
                    let all = [false, true].map(|rear| flame.carved(rear));
                    let points = || all.iter().flatten().flat_map(|p| &p.points);
                    let box_ = egui::Rect::from_points(&points().copied().collect::<Vec<_>>());
                    assert!(box_.width() > 24.0, "{own} {spin} : {box_:?}");
                    assert!(box_.height() > 24.0, "{own} {spin} : {box_:?}");
                }
            }
        }
    }

    /// Qui crie voit sa flamme grandir pour de bon.
    #[test]
    fn a_shout_makes_the_flame_bigger() {
        let form = Form::new("abc", 1);
        let tall = |shout: f32| {
            let size = |i: i32| {
                let flame = Flame {
                    form: &form,
                    now: Now {
                        t: i as f32 * 0.13,
                        level: 1.0,
                        shout,
                        ..Default::default()
                    },
                    mood: Mood::Talking,
                    color: Color32::WHITE,
                    gaze: Gaze::default(),
                    back: false,
                    spin: 0.0,
                    light: None,
                };
                let mut art = Art::default();
                flame.mesh(&mut art, Pos2::ZERO, 200.0, 1.0);
                let mesh = art.mesh;
                -(mesh.vertices.iter()).map(|v| v.pos.y).fold(0.0, f32::min)
            };
            (1..30).map(size).sum::<f32>() / 29.0
        };
        assert!(tall(1.0) > tall(0.0) * 1.4);
    }

    /// Une voix fait vraiment changer le contour, et la pose fixe ne bouge pas.
    #[test]
    fn the_voice_moves_the_flame() {
        let form = Form::new("abc", 1);
        let top = |t: f32, level: f32| {
            let now = Now {
                t,
                level,
                ..Default::default()
            };
            let mut points = Vec::new();
            flatten(&trace(&form, now)[0], 6, &mut points);
            points.iter().map(|p| p.y).fold(f32::MAX, f32::min)
        };
        let calm = (1..60).map(|i| top(i as f32 * 0.1, 0.0));
        let loud = (1..60).map(|i| top(i as f32 * 0.1, 1.0));
        assert!(loud.fold(f32::MAX, f32::min) + 25.0 < calm.fold(f32::MAX, f32::min));
        assert_eq!(top(0.0, 0.0), top(0.0, 0.0));
    }
}

//! Détoure la personne devant la webcam : la part, de 0 à 1, que chaque point a
//! d'être elle. Le modèle vient de MediaPipe (voir `tools/gen-webcam.py`) et n'a
//! besoin que de quelques opérations simples, calculées ici sur le processeur.
//! Rien n'est chargé tant que personne ne demande d'arrière-plan.

use anyhow::{Result, bail, ensure};

/// Taille de l'image que lit le modèle, et de ce qu'il rend.
pub const WIDTH: usize = 256;
pub const HEIGHT: usize = 144;

static MODEL: &[u8] = include_bytes!("../../assets/webcam/detourage.bin");

/// Dans l'ordre de `tools/gen-webcam.py`.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Conv,
    Depth,
    Unpool,
    HardSwish,
    Relu,
    Sigmoid,
    Mean,
    Mul,
    Add,
    Double,
}

struct Step {
    kind: Kind,
    out: usize,
    a: usize,
    b: usize,
    /// Côté du filtre, et son pas.
    k: usize,
    stride: usize,
    /// Canaux en entrée et en sortie.
    cin: usize,
    cout: usize,
    weights: Vec<f32>,
    bias: Vec<f32>,
}

/// Une image intermédiaire : lignes, points, puis canaux.
#[derive(Default, Clone)]
struct Map {
    w: usize,
    h: usize,
    c: usize,
    data: Vec<f32>,
}

impl Map {
    fn shape(&mut self, w: usize, h: usize, c: usize) {
        (self.w, self.h, self.c) = (w, h, c);
        self.data.resize(w * h * c, 0.0);
    }
}

pub struct Cutout {
    steps: Vec<Step>,
    maps: Vec<Map>,
}

/// Nombre à virgule sur 16 bits. Le modèle n'a ni infini ni valeur invalide.
fn half(bits: u16) -> f32 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let (exp, frac) = ((bits >> 10 & 31) as i32, (bits & 1023) as f32 / 1024.0);
    sign * match exp {
        0 => frac * 2f32.powi(-14),
        _ => (1.0 + frac) * 2f32.powi(exp - 15),
    }
}

impl Cutout {
    pub fn new() -> Result<Self> {
        let Some((head, mut rest)) = MODEL.split_at_checked(6) else {
            bail!("modèle de détourage vide");
        };
        ensure!(&head[..4] == b"ZCAM", "modèle de détourage inconnu");
        let mut take = |n: usize| -> Result<&[u8]> {
            let Some((now, after)) = rest.split_at_checked(n) else {
                bail!("modèle de détourage incomplet");
            };
            rest = after;
            Ok(now)
        };
        let mut steps = Vec::new();
        for _ in 0..head[5] {
            let s = take(10)?;
            use Kind::*;
            let kinds = [
                Conv, Depth, Unpool, HardSwish, Relu, Sigmoid, Mean, Mul, Add, Double,
            ];
            let kind = kinds[s[0] as usize];
            let k = s[4] as usize;
            let (cin, cout) = (
                u16::from_le_bytes([s[6], s[7]]) as usize,
                u16::from_le_bytes([s[8], s[9]]) as usize,
            );
            let sizes = match kind {
                Conv => (k * k * cin * cout, cout),
                Depth => (k * k * cin, cin),
                Unpool => (k * k * cin, 1),
                _ => (0, 0),
            };
            let mut floats = |n: usize| -> Result<Vec<f32>> {
                let pairs = take(n * 2)?.as_chunks::<2>().0;
                Ok(pairs.iter().map(|b| half(u16::from_le_bytes(*b))).collect())
            };
            steps.push(Step {
                kind,
                out: s[1] as usize,
                a: s[2] as usize,
                b: s[3] as usize,
                k,
                stride: s[5] as usize,
                cin,
                cout,
                weights: floats(sizes.0)?,
                bias: floats(sizes.1)?,
            });
        }
        let maps = vec![Map::default(); head[4] as usize];
        Ok(Self { steps, maps })
    }

    /// `rgb` : `WIDTH` × `HEIGHT` points, chaque couleur de 0 à 1.
    pub fn run(&mut self, rgb: &[f32]) -> &[f32] {
        self.maps[0].shape(WIDTH, HEIGHT, 3);
        self.maps[0].data.copy_from_slice(rgb);
        for s in &self.steps {
            // La sortie n'est jamais une entrée de la même étape.
            let mut out = std::mem::take(&mut self.maps[s.out]);
            step(s, &self.maps[s.a], &self.maps[s.b], &mut out);
            self.maps[s.out] = out;
        }
        let last = self.steps.last().map_or(0, |s| s.out);
        &self.maps[last].data
    }
}

/// Les processeurs d'après 2013 calculent huit nombres à la fois.
fn step(s: &Step, a: &Map, b: &Map, out: &mut Map) {
    #[cfg(target_arch = "x86_64")]
    {
        #[target_feature(enable = "avx2,fma")]
        fn wide(s: &Step, a: &Map, b: &Map, out: &mut Map) {
            plain::<true>(s, a, b, out);
        }
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY : ce processeur a ces instructions, on vient de le vérifier.
            return unsafe { wide(s, a, b, out) };
        }
    }
    // Un processeur ARM de 64 bits a toujours cette instruction.
    plain::<{ cfg!(target_arch = "aarch64") }>(s, a, b, out);
}

/// `FMA` : multiplier et ajouter d'un coup. Sans l'instruction, ce serait très lent.
#[inline(always)]
fn add_to<const FMA: bool>(sum: &mut [f32], x: f32, weights: &[f32]) {
    for (s, w) in sum.iter_mut().zip(weights) {
        *s = if FMA { w.mul_add(x, *s) } else { *s + w * x };
    }
}

#[inline(always)]
fn plain<const FMA: bool>(s: &Step, a: &Map, b: &Map, out: &mut Map) {
    let each = |out: &mut Map, f: fn(f32) -> f32| {
        out.shape(a.w, a.h, a.c);
        for (o, x) in out.data.iter_mut().zip(&a.data) {
            *o = f(*x);
        }
    };
    match s.kind {
        Kind::Relu => each(out, |x| x.max(0.0)),
        Kind::HardSwish => each(out, |x| x * (x + 3.0).clamp(0.0, 6.0) / 6.0),
        Kind::Sigmoid => each(out, |x| 1.0 / (1.0 + (-x).exp())),
        Kind::Add => {
            out.shape(a.w, a.h, a.c);
            for ((o, x), y) in out.data.iter_mut().zip(&a.data).zip(&b.data) {
                *o = x + y;
            }
        }
        // Un facteur par canal.
        Kind::Mul => {
            out.shape(a.w, a.h, a.c);
            let lines = out.data.chunks_exact_mut(a.c).zip(a.data.chunks_exact(a.c));
            for (o, x) in lines {
                for ((o, x), y) in o.iter_mut().zip(x).zip(&b.data) {
                    *o = x * y;
                }
            }
        }
        Kind::Mean => {
            out.shape(1, 1, a.c);
            out.data.fill(0.0);
            for px in a.data.chunks_exact(a.c) {
                add_to::<false>(&mut out.data, 1.0, px);
            }
            let n = (a.w * a.h) as f32;
            out.data.iter_mut().for_each(|o| *o /= n);
        }
        Kind::Double => double(a, out),
        Kind::Conv if s.k == 1 => {
            out.shape(a.w, a.h, s.cout);
            let points = a.data.chunks_exact(s.cin);
            for (o, px) in out.data.chunks_exact_mut(s.cout).zip(points) {
                o.copy_from_slice(&s.bias);
                for (x, w) in px.iter().zip(s.weights.chunks_exact(s.cout)) {
                    if *x != 0.0 {
                        add_to::<FMA>(o, *x, w);
                    }
                }
            }
        }
        Kind::Conv | Kind::Depth => {
            let (w, h) = (a.w.div_ceil(s.stride), a.h.div_ceil(s.stride));
            out.shape(w, h, s.cout);
            // Le bord manquant se partage, et le reste va à droite et en bas.
            let before = |n: usize, size: usize| {
                (((n - 1) * s.stride + s.k).saturating_sub(size) / 2) as isize
            };
            let (left, top) = (before(w, a.w), before(h, a.h));
            for (i, o) in out.data.chunks_exact_mut(s.cout).enumerate() {
                o.copy_from_slice(&s.bias);
                let x0 = (i % w * s.stride) as isize - left;
                let y0 = (i / w * s.stride) as isize - top;
                for ky in 0..s.k {
                    let y = y0 + ky as isize;
                    if y < 0 || y as usize >= a.h {
                        continue;
                    }
                    for kx in 0..s.k {
                        let x = x0 + kx as isize;
                        if x < 0 || x as usize >= a.w {
                            continue;
                        }
                        let px = &a.data[(y as usize * a.w + x as usize) * a.c..][..a.c];
                        let size = s.weights.len() / (s.k * s.k);
                        let filter = &s.weights[(ky * s.k + kx) * size..][..size];
                        if s.kind == Kind::Conv {
                            for (x, w) in px.iter().zip(filter.chunks_exact(s.cout)) {
                                add_to::<FMA>(o, *x, w);
                            }
                        } else {
                            for ((o, x), w) in o.iter_mut().zip(px).zip(filter) {
                                *o = if FMA { x.mul_add(*w, *o) } else { *o + x * w };
                            }
                        }
                    }
                }
            }
        }
        // Chaque point en donne quatre.
        Kind::Unpool => {
            out.shape(a.w * 2, a.h * 2, 1);
            for (i, px) in a.data.chunks_exact(a.c).enumerate() {
                let (x, y) = (i % a.w * 2, i / a.w * 2);
                for (k, w) in s.weights.chunks_exact(a.c).enumerate() {
                    let sum: f32 = px.iter().zip(w).map(|(x, w)| x * w).sum();
                    out.data[(y + k / 2) * a.w * 2 + x + k % 2] = sum + s.bias[0];
                }
            }
        }
    }
}

/// Deux fois plus grand, en mélangeant les points voisins.
#[inline(always)]
fn double(a: &Map, out: &mut Map) {
    out.shape(a.w * 2, a.h * 2, a.c);
    // Les deux voisins d'un point, et la part du second.
    let near = |i: usize, size: usize| {
        let at = (i as f32 + 0.5) / 2.0 - 0.5;
        let low = at.floor();
        let clamp = |v: f32| (v.max(0.0) as usize).min(size - 1);
        (clamp(low), clamp(low + 1.0), at - low)
    };
    for y in 0..out.h {
        let (y0, y1, fy) = near(y, a.h);
        for x in 0..out.w {
            let (x0, x1, fx) = near(x, a.w);
            let px = |x: usize, y: usize| &a.data[(y * a.w + x) * a.c..][..a.c];
            let (p, q, r, s) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
            let to = &mut out.data[(y * a.w * 2 + x) * a.c..][..a.c];
            for (i, o) in to.iter_mut().enumerate() {
                let high = p[i] + (q[i] - p[i]) * fx;
                let low = r[i] + (s[i] - r[i]) * fx;
                *o = high + (low - high) * fy;
            }
        }
    }
}

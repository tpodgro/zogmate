//! Le style de chaque jeu : ses couleurs, la police de ses titres, le motif de son
//! fond et ses bruitages. Tout est dans `assets/jeux/styles.json`, que le client web
//! lit aussi (`web/styles.js`) : un jeu a le même air et les mêmes sons partout.

use crate::sounds::{Layer, compose};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use zogmate_proto::SAMPLE_RATE;
use zogmate_proto::games::Kind;

#[derive(Debug, Deserialize)]
pub struct Style {
    /// Le nom de son univers, pour qui le dessine.
    #[serde(rename = "univers")]
    pub world: String,
    /// La police de ses titres (`theme::install_fonts`).
    #[serde(rename = "police")]
    pub font: String,
    #[serde(rename = "sombre")]
    pub dark: bool,
    /// Les couleurs du thème de l'application, dans la version du jeu, et deux de
    /// plus : `strip`, le bandeau, et `edge`, le liseré des cadres.
    #[serde(rename = "couleurs")]
    colors: HashMap<String, String>,
    /// Ce qu'un jeu clair devient quand l'application est sombre.
    #[serde(rename = "nuit")]
    night: Option<Night>,
    #[serde(rename = "motif")]
    pub pattern: Pattern,
    /// La pièce où l'on entend ses bruitages : force de l'écho, et sa taille.
    #[serde(rename = "salle")]
    room: [f32; 2],
    #[serde(rename = "sons")]
    sounds: HashMap<String, Effect>,
}

#[derive(Debug, Deserialize)]
struct Night {
    #[serde(rename = "couleurs")]
    colors: HashMap<String, String>,
    /// La couleur du motif.
    #[serde(rename = "motif")]
    pattern: String,
}

/// Des traits qui se répètent sur le fond, tous les `step` points.
#[derive(Debug, Deserialize)]
pub struct Pattern {
    #[serde(rename = "couleur")]
    color: String,
    #[serde(rename = "trait")]
    pub width: f32,
    #[serde(rename = "pas")]
    pub step: [f32; 2],
    #[serde(rename = "formes")]
    pub shapes: Vec<Vec<[f32; 2]>>,
}

#[derive(Debug, Deserialize)]
struct Effect {
    /// De 0 à 1, à côté des autres bruitages.
    #[serde(rename = "force")]
    level: f32,
    #[serde(rename = "couches")]
    layers: Vec<Layer>,
}

/// Le bruitage le plus fort reste sous les voix.
const PEAK: f32 = 0.26;

fn hex(color: &str) -> u32 {
    u32::from_str_radix(color.trim_start_matches('#'), 16).expect("couleur")
}

/// Le style de ce jeu.
pub fn of(kind: Kind) -> &'static Style {
    let name = match kind {
        Kind::Draw => "Draw",
        Kind::Poker => "Poker",
        Kind::Refuge => "Refuge",
    };
    &all()[name]
}

/// Tous les styles, par nom de jeu. Un jeu qui arrive peut y avoir le sien d'avance.
fn all() -> &'static HashMap<String, Style> {
    static STYLES: OnceLock<HashMap<String, Style>> = OnceLock::new();
    STYLES.get_or_init(|| {
        let file = zogmate_server::scenes::game("styles.json").expect("styles des jeux");
        serde_json::from_slice(file).expect("styles des jeux")
    })
}

impl Style {
    /// Le jeu est-il sombre, dans une application sombre ou claire ?
    pub fn is_dark(&self, app: bool) -> bool {
        self.dark || app && self.night.is_some()
    }

    fn night(&self, dark: bool) -> Option<&Night> {
        self.night.as_ref().filter(|_| dark)
    }

    /// Une couleur, 0xRRGGBB, de sa version sombre ou claire s'il a les deux.
    pub fn color(&self, name: &str, dark: bool) -> u32 {
        hex(&self.night(dark).map_or(&self.colors, |n| &n.colors)[name])
    }

    /// La couleur des traits de son fond.
    pub fn pattern_color(&self, dark: bool) -> u32 {
        hex(self.night(dark).map_or(&self.pattern.color, |n| &n.pattern))
    }

    /// Un bruitage de ce jeu, ou celui du poker : ses objets lancés servent partout.
    fn effect(&self, name: &str) -> Option<&Effect> {
        let shared = || all().get("Poker")?.sounds.get(name);
        self.sounds.get(name).or_else(shared)
    }

    /// Quand un bruitage laisse la place au suivant, en échantillons.
    fn turn(&self, name: &str) -> usize {
        let ends = |e: &Effect| e.layers.iter().map(|l| l.3 + l.4).max();
        let ms = self.effect(name).and_then(ends).unwrap_or(0) as f32;
        ((ms * 0.6).min(420.0) / 1000.0 * SAMPLE_RATE as f32) as usize
    }

    /// Plusieurs bruitages d'affilée, chacun un peu avant la fin du précédent.
    pub fn chain(&self, names: &[&str]) -> Vec<f32> {
        let (mut out, mut at) = (vec![], 0);
        for name in names {
            let Some(data) = self.render(name) else {
                continue;
            };
            out.resize(out.len().max(at + data.len()), 0.0);
            for (o, v) in out[at..].iter_mut().zip(data.iter()) {
                *o += v;
            }
            at += self.turn(name);
        }
        out
    }

    /// Calcule un bruitage (mono, 48 kHz).
    pub fn render(&self, name: &str) -> Option<Arc<[f32]>> {
        let effect = self.effect(name)?;
        let mut out = compose(&effect.layers);
        let [wet, size] = self.room;
        echo(&mut out, wet, size);
        let peak = out.iter().fold(1e-6f32, |m, v| m.max(v.abs()));
        let gain = PEAK * effect.level / peak;
        out.iter_mut().for_each(|v| *v *= gain);
        Some(out.into())
    }
}

/// Les murs renvoient le son, de plus en plus sourd.
fn echo(out: &mut Vec<f32>, wet: f32, size: f32) {
    let rate = SAMPLE_RATE as f32;
    let dry = out.len();
    let tail = (0.45 * size * rate) as usize;
    out.resize(dry + tail, 0.0);
    let source = out.clone();
    for ms in [29.7f32, 37.1, 41.1, 53.3] {
        let mut line = vec![0f32; (ms * size / 1000.0 * rate) as usize];
        let (mut at, mut dull) = (0, 0f32);
        for (i, x) in source.iter().enumerate() {
            let back = line[at];
            dull += 0.35 * (back - dull);
            line[at] = x + dull * 0.72;
            at = (at + 1) % line.len();
            // Les derniers instants s'éteignent : pas de clic au bout.
            let end = ((source.len() - i) as f32 / tail as f32).min(1.0);
            out[i] += back * wet * end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_are_short_soft_and_end_quietly() {
        for style in all().values() {
            for name in style.sounds.keys() {
                let data = style.render(name).unwrap();
                let secs = data.len() as f32 / SAMPLE_RATE as f32;
                assert!((0.05..3.2).contains(&secs), "{name} dure {secs} s");
                let peak = data.iter().fold(0f32, |m, v| m.max(v.abs()));
                assert!((0.05..=0.27).contains(&peak), "{name} crête {peak}");
                assert!(data[data.len() - 1].abs() < 0.004, "{name}");
            }
        }
    }

    /// Le fond, les cadres et le bandeau portent tous un texte : il doit se lire.
    #[test]
    fn every_ink_reads_on_every_ground() {
        let light = |c: u32| {
            let part = |shift: u32| {
                let v = ((c >> shift) & 255) as f32 / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        };
        let both = all().iter().flat_map(|s| [(s, false), (s, true)]);
        for ((game, style), dark) in both {
            let reads = |ink: &str, ground: &str| {
                let (a, b) = (style.color(ink, dark), style.color(ground, dark));
                let (a, b) = (light(a), light(b));
                let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(
                    contrast >= 4.5,
                    "{game} (sombre : {dark}) {ink} sur {ground} : {contrast}"
                );
            };
            for ground in ["chat", "panel", "raised", "rail"] {
                for ink in ["text", "strong", "dim", "accent", "green", "red", "gold"] {
                    reads(ink, ground);
                }
            }
            for ink in ["text", "strong", "dim"] {
                reads(ink, "strip");
            }
        }
    }
}

//! Un PC qui n'arrive pas à suivre. Zogmate mesure ce que ses images lui coûtent, et
//! s'allège de lui-même : d'abord les flammes à plat, puis moins d'images par seconde.
//! Un PC qui suit ne perd rien.
//!
//! Le choix tient jusqu'à la fermeture : une fois allégé, tout redevient facile, et
//! revenir en arrière ferait changer le décor sans cesse.

use super::i18n::tr;
use eframe::egui;
use eframe::glow::{self, HasContext as _};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use zogmate_client::front;

/// Au-delà, la carte ne tient pas 60 images par seconde.
const CARD: f32 = 0.014;
/// Au-delà, le processeur non plus, avec la voix et le reste à faire.
const CORE: f32 = 0.012;

/// Mesures de la carte, deux par seconde, avant de juger : environ quatre secondes.
const PAINTS: usize = 8;
/// Images avant de juger le processeur.
const FRAMES: usize = 180;

const LOOK: Duration = Duration::from_secs(1);

static FLAT: AtomicBool = AtomicBool::new(false);
static SLOW: AtomicBool = AtomicBool::new(false);
static WANTED: AtomicBool = AtomicBool::new(false);

/// Les flammes en volume demandent trop à cette carte graphique.
pub fn flat() -> bool {
    FLAT.load(Relaxed) && !WANTED.load(Relaxed)
}

/// Ce PC ne tient pas 60 images par seconde : 30 bien régulières valent mieux.
pub fn slow() -> bool {
    SLOW.load(Relaxed)
}

/// L'utilisateur vient de demander les flammes en volume : il les a.
pub fn insist() {
    WANTED.store(true, Relaxed);
}

/// Ce que dit le réglage des flammes en volume, activé ou non.
pub fn hint(on: bool) -> &'static str {
    match on && flat() {
        true => tr(
            "À plat pour l'instant : ce PC ne suivait pas. Coupe puis réactive pour les garder en 3D",
        ),
        false => tr("Demande un peu plus à la carte graphique"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Card,
    Core,
}

#[derive(Default)]
struct Watch {
    paints: Vec<f32>,
    frames: Vec<f32>,
    /// Un jeu en plein écran, même sur un autre écran, et quand on l'a cherché.
    game: front::Fullscreen,
    looked: Option<Instant>,
    gaming: bool,
}

/// La valeur du milieu : un à-coup isolé ne compte pas.
fn middle(all: &mut Vec<f32>) -> f32 {
    all.sort_by(f32::total_cmp);
    let middle = all[all.len() / 2];
    all.clear();
    middle
}

impl Watch {
    fn forget(&mut self) {
        self.paints.clear();
        self.frames.clear();
    }

    fn gaming(&mut self) -> bool {
        if self.looked.is_none_or(|at| at.elapsed() > LOOK) {
            self.looked = Some(Instant::now());
            self.gaming = self.game.there();
        }
        self.gaming
    }

    fn note(&mut self, paint: Option<f32>, core: Option<f32>) -> Option<Verdict> {
        self.paints.extend(paint);
        self.frames.extend(core);
        if self.paints.len() >= PAINTS && middle(&mut self.paints) > CARD {
            return Some(Verdict::Card);
        }
        if self.frames.len() >= FRAMES && middle(&mut self.frames) > CORE {
            return Some(Verdict::Core);
        }
        None
    }
}

thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
}

/// À appeler à chaque image, avec ce qu'a coûté la précédente.
pub fn tick(ctx: &egui::Context, info: &eframe::IntegrationInfo) {
    if slow() {
        return;
    }
    let verdict = WATCH.with_borrow_mut(|w| {
        // Un jeu, ou une autre fenêtre, prend sa part : la mesure ne dirait rien de ce PC.
        if w.gaming() || !ctx.input(|i| i.focused) {
            w.forget();
            return None;
        }
        let verdict = w.note(info.paint_time, info.cpu_usage);
        if verdict.is_some() {
            w.forget();
        }
        verdict
    });
    let Some(verdict) = verdict else { return };
    if verdict == Verdict::Card && !FLAT.swap(true, Relaxed) && !WANTED.load(Relaxed) {
        tracing::info!("carte graphique trop lente : flammes à plat");
    } else {
        SLOW.store(true, Relaxed);
        tracing::info!("PC trop lent ({verdict:?}) : 30 images par seconde");
    }
}

/// Une carte graphique absente : c'est le processeur qui dessine.
fn drawn_by_hand(renderer: &str) -> bool {
    let name = renderer.to_ascii_lowercase();
    [
        "basic render",
        "llvmpipe",
        "softpipe",
        "swiftshader",
        "gdi generic",
    ]
    .iter()
    .any(|soft| name.contains(soft))
}

/// Ce qu'on sait dès le lancement, d'après ce qui dessine la fenêtre.
pub fn look(cc: &eframe::CreationContext<'_>) {
    let Some(gl) = &cc.gl else { return };
    // SAFETY : au lancement, ce contexte est celui du fil en cours.
    let [renderer, version] =
        [glow::RENDERER, glow::VERSION].map(|what| unsafe { gl.get_parameter_string(what) });
    tracing::info!("affichage : {renderer}, OpenGL {version}");
    if drawn_by_hand(&renderer) {
        tracing::info!("sans carte graphique : flammes à plat, 30 images par seconde");
        FLAT.store(true, Relaxed);
        SLOW.store(true, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(w: &mut Watch, paint: f32, core: f32) -> Option<Verdict> {
        // Cinq secondes à 60 images par seconde.
        (0..300).find_map(|n| w.note((n % 30 == 0).then_some(paint), Some(core)))
    }

    #[test]
    fn a_pc_that_keeps_up_is_left_alone() {
        let mut w = Watch::default();
        for _ in 0..20 {
            assert_eq!(run(&mut w, 0.006, 0.004), None);
        }
    }

    #[test]
    fn a_slow_card_or_core_is_noticed() {
        assert_eq!(run(&mut Watch::default(), 0.03, 0.004), Some(Verdict::Card));
        assert_eq!(run(&mut Watch::default(), 0.004, 0.02), Some(Verdict::Core));
    }

    /// Un décor qui se charge fait quelques images très lourdes.
    #[test]
    fn a_few_heavy_pictures_do_not_count() {
        let mut w = Watch::default();
        for n in 0..1000 {
            let cost = if n % 4 == 0 { 0.2 } else { 0.005 };
            assert_eq!(w.note(Some(cost), Some(cost)), None);
        }
    }

    #[test]
    fn a_missing_card_is_known_by_name() {
        assert!(drawn_by_hand("llvmpipe (LLVM 17.0.6, 256 bits)"));
        assert!(drawn_by_hand(
            "ANGLE (Microsoft, Microsoft Basic Render Driver Direct3D11 vs_5_0 ps_5_0, D3D11)"
        ));
        assert!(!drawn_by_hand("Intel(R) HD Graphics 3000"));
        assert!(!drawn_by_hand(
            "ANGLE (Intel, Intel(R) HD Graphics 3000 Direct3D11 vs_4_1 ps_4_1, D3D11)"
        ));
    }
}

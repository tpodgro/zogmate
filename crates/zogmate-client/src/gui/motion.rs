//! Les mouvements de l'interface. Chacun répond à une question : mon clic a-t-il
//! compté, qui arrive, où est parti mon message ? Ils sont courts, ne demandent
//! d'images que le temps de se jouer, et se taisent avec « Réduire les animations ».

use super::{pace, theme};
use eframe::egui::{
    self, Color32, Context, Id, LayerId, Order, Pos2, Rect, Shape, Vec2, emath::TSTransform,
    layers::ShapeIdx, vec2,
};
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicBool, Ordering};

/// Survol, appui.
pub const QUICK: f32 = 0.12;
/// Changement d'état.
pub const NORMAL: f32 = 0.22;
/// Le fond d'un choix qui passe à un autre.
pub const SLIDE: f32 = 0.30;
/// Déplacement, compteur qui naît.
pub const AMPLE: f32 = 0.45;
/// Une flamme qui prend ou qui s'éteint.
pub const KINDLE: f32 = 0.55;
pub const FADE_OUT: f32 = 0.34;

static CALM: AtomicBool = AtomicBool::new(false);

/// « Réduire les animations » : chaque état s'affiche aussitôt.
pub fn set_calm(ctx: &Context, calm: bool) {
    if CALM.swap(calm, Ordering::Relaxed) != calm || ctx.style().animation_time == 0.0 && !calm {
        let time = if calm { 0.0 } else { QUICK };
        ctx.all_styles_mut(|s| s.animation_time = time);
    }
}

pub fn calm() -> bool {
    CALM.load(Ordering::Relaxed)
}

/// Freine sans rebond : ce qui se déplace.
pub fn glide(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// Dépasse un peu puis revient : ce qui arrive.
pub fn bounce(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * k.powi(3) + 1.4 * k.powi(2)
}

/// De 0 à 1 quand `on` devient vrai, et retour.
pub fn toward(ctx: &Context, id: Id, on: bool, secs: f32) -> f32 {
    if calm() {
        return f32::from(u8::from(on));
    }
    ctx.animate_bool_with_time(id, on, secs)
}

/// Survol d'une commande, adouci.
pub fn hover(ui: &egui::Ui, r: &egui::Response) -> f32 {
    let on = ui.is_enabled() && r.hovered();
    toward(ui.ctx(), r.id.with("survol"), on, QUICK)
}

fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

/// Lance le mouvement nommé `id`.
pub fn kick(ctx: &Context, id: Id) {
    if !calm() {
        // L'heure se lit avant : `data_mut` tient déjà le contexte.
        let at = At(now(ctx));
        ctx.data_mut(|d| d.insert_temp(id, at));
        ctx.request_repaint();
    }
}

#[derive(Clone, Copy)]
struct At(f64);

/// Où en est ce mouvement, de 0 à 1 ; `None` quand il n'y en a pas.
pub fn since(ctx: &Context, id: Id, secs: f32) -> Option<f32> {
    let At(at) = ctx.data(|d| d.get_temp(id))?;
    let k = (now(ctx) - at) as f32 / secs;
    if k >= 1.0 || calm() {
        ctx.data_mut(|d| d.remove::<At>(id));
        return None;
    }
    pace::animate(ctx, pace::LIVELY);
    Some(k.max(0.0))
}

/// Comme [`since`], pour un mouvement lancé quand `value` change. La première
/// valeur vue ne bouge pas : rien ne saute quand une page s'ouvre.
pub fn changed(ctx: &Context, id: Id, value: impl Hash, secs: f32) -> Option<f32> {
    let value = Id::new(value);
    let before: Option<Id> = ctx.data(|d| d.get_temp(id));
    if before != Some(value) {
        ctx.data_mut(|d| d.insert_temp(id, value));
        if before.is_some() {
            kick(ctx, id);
        }
    }
    since(ctx, id, secs)
}

/// Taille d'une chose qui vient de changer : elle gonfle et se pose.
pub fn pop(k: Option<f32>, by: f32) -> f32 {
    k.map_or(1.0, |k| 1.0 + by * (glide(k) * std::f32::consts::PI).sin())
}

/// Un « non » de la tête : trois allers-retours qui s'éteignent.
pub fn shake(k: Option<f32>, by: f32) -> f32 {
    k.map_or(0.0, |k| {
        (k * std::f32::consts::TAU * 3.0).sin() * by * (1.0 - k)
    })
}

/// Tout ce qui sera peint dans cette zone à partir d'ici.
pub struct Painted {
    layer: LayerId,
    from: ShapeIdx,
}

pub fn painted(ui: &egui::Ui) -> Painted {
    let layer = ui.layer_id();
    let from = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
    Painted { layer, from }
}

impl Painted {
    /// Agrandit ou réduit autour de `center`. Seul le dessin bouge : le clic
    /// vise toujours la même place.
    pub fn scale(self, ui: &egui::Ui, center: Pos2, by: f32) {
        if by != 1.0 {
            transform(ui.ctx(), self.layer, self.from.0, around(center, by), None);
        }
    }

    /// Les deux à la fois.
    pub fn place(self, ui: &egui::Ui, center: Pos2, by: f32, shift: Vec2) {
        let to = TSTransform::from_translation(shift) * around(center, by);
        transform(ui.ctx(), self.layer, self.from.0, to, None);
    }

    pub fn shift(self, ui: &egui::Ui, by: Vec2) {
        if by != Vec2::ZERO {
            let to = TSTransform::from_translation(by);
            transform(ui.ctx(), self.layer, self.from.0, to, None);
        }
    }
}

fn around(center: Pos2, by: f32) -> TSTransform {
    TSTransform::new(center.to_vec2() * (1.0 - by), by)
}

/// `veil` : ce qui couvre tout l'écran reste en place.
fn transform(ctx: &Context, layer: LayerId, from: usize, by: TSTransform, veil: Option<Rect>) {
    ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        for i in from..list.next_idx().0 {
            list.mutate_shape(ShapeIdx(i), |s| {
                let whole = |v: Rect| s.shape.visual_bounding_rect().contains_rect(v);
                if !matches!(s.shape, Shape::Noop) && !veil.is_some_and(whole) {
                    s.shape.transform(by);
                }
            });
        }
    });
}

/// L'enfoncement d'un bouton : son dessin se resserre sous le doigt.
pub fn press(ui: &egui::Ui, r: &egui::Response, painted: Painted, depth: f32) {
    let down = r.is_pointer_button_down_on();
    let k = toward(ui.ctx(), r.id.with("appui"), down, 0.08);
    painted.scale(ui, r.rect.center(), 1.0 - depth * k);
}

#[derive(Clone, Copy)]
struct Slide {
    key: Id,
    from: Rect,
    shown: Rect,
    at: f64,
    pass: u64,
}

/// Le fond de ce qui est choisi : il glisse jusqu'à sa nouvelle place quand le
/// choix change, et suit sans retard quand c'est la page qui bouge. Donne où il
/// est, d'où il vient, et où il en est. Quelques images d'absence ne comptent pas :
/// la souris passe entre deux lignes d'un menu.
pub fn sliding(ui: &egui::Ui, id: Id, key: impl Hash, to: Rect) -> (Rect, Rect, f32) {
    let (ctx, key) = (ui.ctx(), Id::new(key));
    let (time, pass) = (now(ctx), ctx.cumulative_pass_nr());
    let rest = Slide {
        key,
        from: to,
        shown: to,
        at: f64::NEG_INFINITY,
        pass,
    };
    let before = ctx.data(|d| d.get_temp::<Slide>(id));
    let mut s = before
        .filter(|s| !calm() && pass <= s.pass + 6)
        .unwrap_or(rest);
    if s.key != key {
        (s.key, s.from, s.at) = (key, s.shown, time);
    }
    let k = (((time - s.at) as f32) / SLIDE).min(1.0);
    s.shown = if k < 1.0 {
        pace::animate(ctx, pace::LIVELY);
        s.from.lerp_towards(&to, glide(k))
    } else {
        to
    };
    s.pass = pass;
    ctx.data_mut(|d| d.insert_temp(id, s));
    (s.shown, s.from, k)
}

/// L'arrivée de ce qui n'était pas là à l'image d'avant.
pub fn appears(ctx: &Context, id: Id, secs: f32) -> Option<f32> {
    let pass = ctx.cumulative_pass_nr();
    let seen: Option<u64> = ctx.data(|d| d.get_temp(id));
    ctx.data_mut(|d| d.insert_temp(id, pass));
    if seen.is_none_or(|s| pass > s + 1) {
        kick(ctx, id);
    }
    since(ctx, id, secs)
}

/// Un compteur : il naît, puis gonfle à chaque nouvelle valeur.
pub fn badge(ctx: &Context, id: Id, value: &str) -> f32 {
    let born = appears(ctx, id.with("naissance"), AMPLE);
    let grown = changed(ctx, id, value, AMPLE);
    born.map_or_else(|| pop(grown, 0.28), bounce)
}

/// Retient qu'on vient de copier ici.
pub fn copy(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(id, std::time::Instant::now()));
}

/// Vient-on de copier ici ? Vrai le temps de le lire, même sans animation.
pub fn copied(ctx: &Context, id: Id) -> bool {
    const SHOWN: std::time::Duration = std::time::Duration::from_millis(1700);
    let at: Option<std::time::Instant> = ctx.data(|d| d.get_temp(id));
    let left = at.and_then(|at| SHOWN.checked_sub(at.elapsed()));
    if let Some(left) = left {
        ctx.request_repaint_after(left + std::time::Duration::from_millis(20));
    }
    left.is_some()
}

/// Des étincelles qui s'échappent de `at`.
pub fn sparks(painter: &egui::Painter, at: Pos2, k: f32, reach: f32, count: usize) {
    for i in 0..count {
        let q = i as f32;
        let turn = -std::f32::consts::FRAC_PI_2
            + (q / (count.max(2) - 1) as f32 - 0.5) * 3.6
            + (q * 12.9).sin() * 0.2;
        let far = reach * (0.65 + 0.35 * (q * 7.3).sin().abs());
        let place = at + Vec2::angled(turn) * far * glide(k) + vec2(0.0, 9.0 * k * k);
        let color = theme::mix(
            Color32::from_rgb(0xff, 0xd0, 0x8a),
            theme::ORANGE,
            (q * 0.37).fract(),
        );
        let size = (1.1 + 1.3 * (q * 3.1).sin().abs()) * (1.0 - k).sqrt();
        painter.circle_filled(place, size, color.gamma_multiply(1.0 - k * k));
    }
}

/// Fenêtres et menus s'ouvrent depuis l'endroit du clic. À appeler une fois par
/// image, quand tout est peint.
pub fn openings(ctx: &Context) {
    type Open = HashMap<LayerId, (f64, Pos2)>;
    const SPAN: f32 = 0.18;
    let id = Id::new("ouvertures");
    let time = now(ctx);
    let (seen, modal) = ctx.memory(|m| (m.areas().visible_layer_ids(), m.top_modal_layer()));
    let screen = ctx.screen_rect();
    let mut open: Open = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let (before, had) = (open.len(), !open.is_empty());
    open.retain(|l, _| seen.contains(l));
    let mut news = before != open.len();
    for layer in seen {
        // Ceux-là ont leur propre arrivée, ou sont posés dans la scène.
        let own = ["toasts", "visite-voile", "visite-offre"].map(Id::new);
        if layer.order != Order::Foreground || own.contains(&layer.id) {
            continue;
        }
        let (at, from) = *open.entry(layer).or_insert_with(|| {
            news = true;
            let rect = ctx.memory(|m| m.area_rect(layer.id)).unwrap_or(screen);
            let click = ctx.input(|i| i.pointer.interact_pos());
            let from = match click {
                Some(pos) if modal != Some(layer) => pos.clamp(rect.min, rect.max),
                _ => screen.center(),
            };
            (time, from)
        });
        let k = (time - at) as f32 / SPAN;
        // Le clic qui ouvre un menu fait aussi remonter la fenêtre où il est : la
        // deuxième fois, le menu resterait caché dessous.
        if k < 1.0 && modal.is_some_and(|m| m != layer) {
            ctx.move_to_top(layer);
            ctx.request_repaint();
        }
        if k < 1.0 && !calm() {
            let by = around(from, 0.94 + 0.06 * bounce(k));
            transform(ctx, layer, 0, by, Some(screen));
            ctx.request_repaint();
        }
    }
    if news || had && open.is_empty() {
        ctx.data_mut(|d| d.insert_temp(id, open));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &Context, time: f64, run: impl FnMut(&Context)) -> egui::FullOutput {
        let input = egui::RawInput {
            time: Some(time),
            focused: true,
            ..Default::default()
        };
        ctx.run(input, run)
    }

    #[test]
    fn curves_start_and_end_in_place() {
        for curve in [glide, bounce] {
            assert!(curve(0.0).abs() < 1e-4);
            assert!((curve(1.0) - 1.0).abs() < 1e-4);
        }
        assert!((1..20).any(|i| bounce(i as f32 / 20.0) > 1.02));
        assert_eq!((pop(None, 0.3), shake(None, 6.0)), (1.0, 0.0));
        assert!(shake(Some(1.0), 6.0).abs() < 1e-4);
    }

    #[test]
    fn a_change_moves_once_and_the_first_sight_does_not() {
        let ctx = Context::default();
        let id = Id::new("essai");
        let see = |time, value: u32| {
            let mut k = None;
            let _ = frame(&ctx, time, |ctx| k = changed(ctx, id, value, 0.2));
            k
        };
        assert!(see(1.0, 1).is_none());
        assert!(see(1.1, 1).is_none());
        assert!(see(1.2, 2).is_some());
        assert!(see(1.3, 2).is_some());
        assert!(see(1.5, 2).is_none());
        assert!(see(1.6, 2).is_none());
    }

    #[test]
    fn the_choice_slides_then_follows_the_page() {
        let ctx = Context::default();
        let place = |y: f32| Rect::from_min_size(egui::pos2(0.0, y), vec2(10.0, 10.0));
        let see = |time, key: u32, y: f32| {
            let mut top = 0.0;
            let _ = frame(&ctx, time, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    top = sliding(ui, Id::new("choix"), key, place(y)).0.top();
                });
            });
            top
        };
        assert_eq!(see(1.0, 1, 0.0), 0.0);
        let halfway = see(1.01, 2, 100.0);
        assert!(halfway < 60.0, "{halfway}");
        assert!(see(1.06, 2, 100.0) > halfway);
        assert_eq!(see(1.4, 2, 100.0), 100.0);
        // Même choix, la page défile : aucun retard.
        assert_eq!(see(1.42, 2, 40.0), 40.0);
    }
}

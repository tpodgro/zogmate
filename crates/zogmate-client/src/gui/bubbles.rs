//! Les bulles : en bas à droite de la fenêtre ou, quand elle est réduite ou en
//! arrière-plan, dans un coin de l'écran. On les jette en les faisant glisser
//! hors de l'écran.

use super::theme::{self, pal};
use super::{App, Toast, alerts, emoji, icons, motion, sparks};
use eframe::egui::{self, ViewportCommand};
use std::time::{Duration, Instant};
use zogmate_client::sounds::Sound;

/// Largeur d'une bulle, au plus.
const WIDE: f32 = 380.0;
/// Glissée de plus que ça, une bulle lâchée s'en va.
const ENOUGH: f32 = 90.0;
/// Lancée plus vite que ça (points par seconde), aussi.
const QUICK: f32 = 600.0;
/// Une fois si loin, on ne la voit plus.
const GONE: f32 = WIDE + 40.0;
/// Autour des bulles, dans leur propre fenêtre.
const PAD: f32 = 12.0;

/// Le geste qui jette une bulle.
#[derive(Default)]
pub(super) struct Swipe {
    /// De combien elle a glissé vers la droite.
    x: f32,
    thrown: bool,
}

impl Swipe {
    /// La souris ou le doigt l'emmène. Vers la gauche, elle résiste.
    fn pull(&mut self, by: f32) {
        self.x += if self.x + by < 0.0 { by * 0.15 } else { by };
    }

    /// Lâchée : assez loin ou assez vite, elle part ; sinon elle revient.
    fn release(&mut self, speed: f32) {
        self.thrown = self.x > ENOUGH && speed > -QUICK || speed > QUICK && self.x > 0.0;
    }

    /// Continue sur sa lancée. Vrai tant qu'elle bouge.
    fn step(&mut self, dt: f32) -> bool {
        if self.thrown {
            self.x += if motion::calm() { GONE } else { 2600.0 * dt };
        } else if self.x != 0.0 {
            self.x *= if motion::calm() {
                0.0
            } else {
                (-14.0 * dt).exp()
            };
            if self.x.abs() < 0.5 {
                self.x = 0.0;
            }
        }
        self.x != 0.0
    }

    fn done(&self) -> bool {
        self.thrown && self.x >= GONE
    }
}

impl Toast {
    /// Elle attend qu'on revienne, si on n'est pas devant la fenêtre.
    fn waits(&self) -> bool {
        self.alert.is_some() || !self.gains.is_empty()
    }
}

/// Ce qu'on a cliqué, et où sont les bulles.
#[derive(Default)]
struct Shown {
    clicked: Option<usize>,
    rects: Vec<egui::Rect>,
}

impl App {
    /// Les alertes s'affichent-elles hors de la fenêtre en ce moment ?
    pub(super) fn alerts_go_out(&self) -> bool {
        self.settings.alerts_outside && !self.focused
    }

    pub(super) fn ui_toasts(&mut self, ctx: &egui::Context) {
        let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
        let outside = self.alerts_go_out();
        // Les alertes et les Sparks gagnés attendent qu'on revienne. Sur un
        // deuxième écran, on les voit : sans bulles au dehors, elles passent.
        if minimized || outside {
            let held = self.toasts.iter_mut().filter(|t| t.waits());
            held.for_each(|t| t.at = Instant::now());
        }
        self.drop_read_alerts();
        // La carte du poke ou de l'appel prend le relais dans la fenêtre.
        let (poked, called) = (self.extras.poked(), self.calls.ringing());
        let here = !outside;
        self.drop_alerts(|(sound, _)| match sound {
            Sound::Poke => here && poked,
            Sound::Ring => here || !called,
            _ => false,
        });
        self.toasts
            .retain(|t| t.at.elapsed() < t.life() && !t.swipe.done());
        if outside {
            self.ui_outside(ctx);
        }
        let inside: Vec<usize> = (0..self.toasts.len())
            .filter(|n| !outside || !self.toasts[*n].waits())
            .collect();
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if inside.is_empty() {
            return;
        }
        let shown = egui::Area::new(egui::Id::new("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, -60.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| self.bubbles(ui, &inside, false))
            .inner;
        if let Some(n) = shown.clicked {
            match self.toasts[n].go {
                Some(go) => self.follow_alert(go),
                None => drop(self.toasts.remove(n)),
            }
        }
    }

    /// Les bulles dans leur propre fenêtre, dans un coin de l'écran.
    fn ui_outside(&mut self, ctx: &egui::Context) {
        use zogmate_client::front;
        let hidden = front::exclusive() || !self.settings.alerts_full && front::busy();
        if hidden {
            return;
        }
        let mut list = Vec::new();
        for (n, t) in self.toasts.iter_mut().enumerate() {
            let life = t.life();
            if t.waits() && t.out.get_or_insert_with(Instant::now).elapsed() < life {
                list.push(n);
            }
        }
        if list.is_empty() {
            return;
        }
        let title = place::title();
        let builder = egui::ViewportBuilder::default()
            .with_title(&title)
            .with_decorations(false)
            // Sous Windows, elle est découpée à la forme des bulles.
            .with_transparent(cfg!(not(windows)))
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop)
            .with_inner_size([WIDE + 2.0 * PAD, 80.0]);
        let id = egui::ViewportId::from_hash_of("alertes");
        let shown = ctx.show_viewport_immediate(id, builder, |ctx, _| {
            let shown = egui::Area::new(egui::Id::new("toasts"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-PAD, -PAD))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| self.bubbles(ui, &list, true))
                .inner;
            // La fenêtre prend la taille des bulles, au ras du coin.
            let all = shown.rects.iter();
            let high: f32 = all.fold(0.0, |h, r| h + r.height() + 6.0) - 6.0 + 2.0 * PAD;
            let size = egui::vec2(WIDE + 2.0 * PAD, high.ceil().max(40.0));
            let scale = ctx.pixels_per_point();
            if let Some(corner) = corner(ctx) {
                let at = egui::pos2(corner.x / scale, corner.y / scale) - size;
                let now = ctx.input(|i| i.viewport().clone());
                if now
                    .inner_rect
                    .is_none_or(|r| (r.size() - size).length() > 1.0)
                {
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                    ctx.request_repaint();
                }
                if now.outer_rect.is_none_or(|r| r.min.distance(at) > 1.0) {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
                    ctx.request_repaint();
                }
            }
            place::shape(&title, &shown.rects, scale);
            shown
        });
        if let Some(n) = shown.clicked {
            let go = self.toasts[n].go;
            self.toasts.remove(n);
            self.come_forward(ctx);
            if let Some(go) = go {
                self.follow_alert(go);
            }
        }
    }

    /// Dessine ces bulles l'une sous l'autre.
    fn bubbles(&mut self, ui: &mut egui::Ui, list: &[usize], outside: bool) -> Shown {
        let mut out = Shown::default();
        let coin = self.coin();
        let ctx = ui.ctx().clone();
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        ui.set_max_width(WIDE);
        ui.spacing_mut().item_spacing.y = 6.0;
        for &n in list {
            let t = &mut self.toasts[n];
            // Elle entre par le bord, et s'efface en y retournant.
            let since = t.out.filter(|_| outside).unwrap_or(t.at);
            let age = since.elapsed().as_secs_f32();
            let (come, go_away) = (age / 0.34, (t.life().as_secs_f32() - age) / 0.22);
            let still = motion::calm() || come >= 1.0 && go_away >= 1.0;
            if !still && (self.focused || outside) {
                ctx.request_repaint();
            } else if !still {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            let (come, stay) = match still {
                true => (1.0, 1.0),
                false => (motion::bounce(come), motion::glide(go_away)),
            };
            let painted = motion::painted(ui);
            let whole = ui.opacity();
            let fade = 1.0 - (t.swipe.x / GONE).clamp(0.0, 1.0);
            ui.multiply_opacity(come.min(1.0) * stay * fade);
            let rect = match t.gains.is_empty() {
                true => bubble(ui, t, outside),
                false => sparks::ui_gains(ui, &coin, &t.gains, age),
            };
            ui.set_opacity(whole);

            let id = ui.id().with(("bulle", t.alert, &t.text, t.gains.len()));
            let r = ui
                .interact(rect, id, egui::Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.dragged() {
                t.swipe.pull(r.drag_delta().x);
            } else {
                if r.drag_stopped() {
                    t.swipe.release(ctx.input(|i| i.pointer.velocity().x));
                }
                if t.swipe.step(dt) {
                    ctx.request_repaint();
                }
            }
            if r.clicked() {
                out.clicked = Some(n);
            }
            // Sous la souris, elle ne part pas toute seule.
            if r.hovered() || r.dragged() {
                let more = Duration::from_secs_f32(dt);
                t.at = (t.at + more).min(Instant::now());
                t.out = t.out.map(|at| (at + more).min(Instant::now()));
                ctx.request_repaint();
            }
            let shift = 70.0 * (1.0 - come.min(stay)) + t.swipe.x;
            painted.shift(ui, egui::vec2(shift, 0.0));
            out.rects.push(rect.translate(egui::vec2(shift, 0.0)));
        }
        out
    }
}

fn bubble(ui: &mut egui::Ui, t: &Toast, outside: bool) -> egui::Rect {
    let p = pal();
    let (icon, tint) = if let Some((sound, _)) = t.alert {
        (alerts::icon(sound), p.accent)
    } else if t.error {
        (icons::INFO, p.red)
    } else {
        (icons::CHECK, theme::ONLINE)
    };
    let mut frame = egui::Frame::new()
        .fill(theme::floating())
        .corner_radius(18)
        .inner_margin(egui::Margin::symmetric(16, 12));
    // Au dehors, l'ombre serait coupée avec la fenêtre.
    if !outside {
        frame = frame.shadow(theme::shadow());
    }
    let shown = frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(icons::text_sized(icon, "", 18.0, Some(tint)));
            emoji::paragraph(ui, &t.text, 15.0, p.strong);
        });
    });
    shown.response.rect
}

/// Le bas à droite de l'écran principal, au-dessus de la barre des tâches, en
/// pixels.
fn corner(ctx: &egui::Context) -> Option<egui::Pos2> {
    let screens = super::overlay::screen_rects(ctx.pixels_per_point());
    let [_, _, right, bottom] = *screens.first()?;
    Some(egui::pos2(right as f32, bottom as f32))
}

/// La forme de la fenêtre des bulles.
#[cfg(windows)]
mod place {
    use eframe::egui;
    use std::ptr::null;
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Un titre à nous, pour retrouver cette fenêtre.
    pub fn title() -> String {
        format!("Zogmate alertes {}", std::process::id())
    }

    /// Ne garde de la fenêtre que les bulles : entre elles, les clics vont à ce
    /// qu'il y a dessous. Elle ne prend jamais la main sur ce qu'on fait.
    pub fn shape(title: &str, bubbles: &[egui::Rect], scale: f32) {
        let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        // SAFETY : notre fenêtre, sur son propre fil. Windows garde la région
        // qu'on lui donne ; les autres sont rendues ici.
        unsafe {
            let hwnd = FindWindowW(null(), title.as_ptr());
            if hwnd.is_null() {
                return;
            }
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let wanted = (style | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
            if style != wanted {
                SetWindowLongW(hwnd, GWL_EXSTYLE, wanted as i32);
            }
            let whole = CreateRectRgn(0, 0, 0, 0);
            for r in bubbles {
                let px = |v: f32| (v * scale).round() as i32;
                let round = px(36.0);
                let (right, bottom) = (px(r.right()) + 1, px(r.bottom()) + 1);
                let one =
                    CreateRoundRectRgn(px(r.left()), px(r.top()), right, bottom, round, round);
                CombineRgn(whole, whole, one, RGN_OR);
                DeleteObject(one);
            }
            if SetWindowRgn(hwnd, whole, 1) == 0 {
                DeleteObject(whole);
            }
        }
    }
}

#[cfg(not(windows))]
mod place {
    use eframe::egui;

    pub fn title() -> String {
        "Zogmate alertes".into()
    }

    pub fn shape(_: &str, _: &[egui::Rect], _: f32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(s: &mut Swipe) {
        for _ in 0..200 {
            s.step(0.016);
        }
    }

    #[test]
    fn a_bubble_leaves_only_when_thrown() {
        // Un peu tirée puis lâchée : elle revient.
        let mut s = Swipe::default();
        s.pull(40.0);
        s.release(0.0);
        settle(&mut s);
        assert!(s.x == 0.0 && !s.done());
        // Loin, ou d'un geste vif : elle part.
        for (by, speed) in [(ENOUGH + 10.0, 0.0), (20.0, QUICK + 100.0)] {
            let mut s = Swipe::default();
            s.pull(by);
            s.release(speed);
            settle(&mut s);
            assert!(s.done());
        }
        // Ramenée d'un geste vif, elle reste. Vers la gauche, elle résiste.
        let mut s = Swipe::default();
        s.pull(ENOUGH + 10.0);
        s.release(-QUICK - 100.0);
        assert!(!s.thrown);
        let mut s = Swipe::default();
        s.pull(-100.0);
        assert!(s.x > -20.0);
    }
}

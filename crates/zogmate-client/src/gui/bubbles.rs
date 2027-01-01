//! Les bulles : dans un coin de l'écran, par-dessus les autres fenêtres, ou en bas
//! à droite de celle de Zogmate si on préfère. On les jette en les faisant glisser
//! hors de l'écran.

use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, Toast, alerts, emoji, icons, motion, pace, sparks};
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
/// Côté de la zone où un clic vise la croix.
const REACH: f32 = 36.0;
/// Taille de leur fenêtre avant de les avoir dessinées.
const FIRST: egui::Vec2 = egui::vec2(WIDE + 2.0 * PAD, 80.0);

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
    /// Si on n'est pas devant Zogmate, elle attend qu'on revienne.
    fn waits(&self) -> bool {
        self.alert.is_some() || !self.gains.is_empty()
    }

    /// Une image de plus. `outside` : elle est sur le bureau ; `hidden` : un jeu en
    /// plein écran l'y cache ; `away` : je ne suis pas devant Zogmate.
    fn tick(&mut self, outside: bool, hidden: bool, away: bool) {
        let now = Instant::now();
        if self.missed && !away {
            (self.missed, self.out, self.at) = (false, None, now);
        }
        if outside && !hidden {
            let since = *self.out.get_or_insert(now);
            self.missed |= away && self.waits() && since.elapsed() >= self.life();
        }
    }

    fn over(&self, outside: bool) -> bool {
        let since = self.out.filter(|_| outside).unwrap_or(self.at);
        !self.missed && since.elapsed() >= self.life()
    }
}

/// Ce qu'on a cliqué, et où sont les bulles.
#[derive(Default)]
struct Shown {
    clicked: Option<usize>,
    /// Sa croix : elle se ferme, sans mener nulle part.
    closed: Option<usize>,
    rects: Vec<egui::Rect>,
}

impl App {
    /// Les bulles s'affichent-elles hors de la fenêtre en ce moment ?
    pub(super) fn alerts_go_out(&self) -> bool {
        self.settings.alerts_outside && (place::free() || !self.focused)
    }

    pub(super) fn ui_toasts(&mut self, ctx: &egui::Context) {
        self.ui_corner(ctx);
        self.lobby.perched.clear();
    }

    fn ui_corner(&mut self, ctx: &egui::Context) {
        if self.toasts.is_empty() {
            return;
        }
        use zogmate_client::front;
        let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
        let (outside, away) = (self.alerts_go_out(), !self.focused);
        let full = self.settings.alerts_full;
        // Quand l'explorateur de Windows est bloqué, elles attendent aussi : ouvrir leur
        // fenêtre gèlerait Zogmate avec lui.
        let hidden =
            outside && (front::shell_stuck() || front::exclusive() || !full && front::busy());
        for t in &mut self.toasts {
            // Les alertes et les Sparks gagnés attendent qu'on puisse les voir. Sur
            // un deuxième écran, on les voit : sans bulles au dehors, elles passent.
            if t.waits() && (hidden || !outside && minimized) {
                t.at = Instant::now();
            }
            // Vue dans la scène, elle ne recommence pas son temps ailleurs.
            if t.alert.is_some_and(|key| self.lobby.perched.contains(&key)) {
                t.out = Some(t.at);
            }
            t.tick(outside, hidden, away);
        }
        self.drop_read_alerts();
        // Sans bulles au dehors, la carte du poke ou de l'appel suffit.
        let (poked, called) = (self.extras.poked(), self.calls.ringing());
        let on_scene = (self.lobby.perched.iter()).any(|(sound, _)| *sound == Sound::Poke);
        self.hide_alerts(|(sound, _)| match sound {
            Sound::Poke => poked && (!outside || on_scene),
            Sound::Ring => !outside || !called,
            _ => false,
        });
        let thrown = self.toasts.iter().filter(|t| t.swipe.done());
        let thrown: Vec<String> = thrown.map(|t| t.text.clone()).collect();
        for text in thrown {
            self.see_note(&text);
        }
        self.toasts.retain(|t| !t.over(outside) && !t.swipe.done());
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        if outside {
            if !hidden {
                self.ui_outside(ctx);
            }
            return;
        }
        let all: Vec<usize> = (0..self.toasts.len())
            .filter(|n| !self.on_scene(*n))
            .collect();
        let shown = egui::Area::new(egui::Id::new("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, -60.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| self.bubbles(ui, &all, false))
            .inner;
        if let Some(n) = shown.closed {
            self.close_bubble(n);
        } else if let Some(n) = shown.clicked {
            let text = self.toasts[n].text.clone();
            self.see_note(&text);
            match self.toasts[n].go.clone() {
                Some(go) => self.follow_alert(go),
                None => drop(self.toasts.remove(n)),
            }
        }
    }

    fn close_bubble(&mut self, n: usize) {
        let t = self.toasts.remove(n);
        self.see_note(&t.text);
        self.ctx.request_repaint();
    }

    /// La scène montre cette bulle au-dessus d'une flamme.
    fn on_scene(&self, n: usize) -> bool {
        self.toasts[n].alert.is_some_and(|key| self.perched(key))
    }

    /// Les bulles dans leur propre fenêtre, dans un coin de l'écran.
    fn ui_outside(&mut self, ctx: &egui::Context) {
        let list: Vec<usize> = (0..self.toasts.len())
            .filter(|n| !self.toasts[*n].missed && !self.on_scene(*n))
            .collect();
        if list.is_empty() {
            return;
        }
        // Devant Zogmate, sur le même écran que lui ; sinon, sur le principal.
        let near = ctx.input(|i| i.viewport().outer_rect.filter(|_| i.focused));
        let near = near.map(|r| r.center() * ctx.pixels_per_point());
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
            .with_inner_size(FIRST);
        // Tout de suite au bon endroit, avant de connaître sa vraie taille.
        let builder = match corner(ctx, near) {
            Some(c) => builder.with_position(c / ctx.pixels_per_point() - FIRST),
            None => builder,
        };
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
            if let Some(corner) = corner(ctx, near) {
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
        if let Some(n) = shown.closed {
            self.close_bubble(n);
        } else if let Some(n) = shown.clicked {
            let t = self.toasts.remove(n);
            self.see_note(&t.text);
            // Un simple message (« Profil enregistré ») ne mène nulle part.
            if t.waits() || t.go.is_some() {
                self.come_forward(ctx);
            }
            if let Some(go) = t.go {
                self.follow_alert(go);
            }
        }
    }

    /// Dessine ces bulles l'une sous l'autre.
    fn bubbles(&mut self, ui: &mut egui::Ui, list: &[usize], outside: bool) -> Shown {
        let mut out = Shown::default();
        let coin = self.coin();
        let ctx = ui.ctx().clone();
        let dt = pace::dt(&ctx, 0.05);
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
            let (rect, cross) = match t.gains.is_empty() {
                true => (bubble(ui, t, outside), None),
                false => {
                    let (rect, cross) = sparks::ui_gains(ui, &coin, &t.gains, age);
                    (rect, Some(cross))
                }
            };
            let id = ui.id().with(("bulle", t.alert, &t.text, t.gains.len()));
            let (r, x) = touch(ui, rect, cross, id);
            ui.set_opacity(whole);
            if x.as_ref().is_some_and(|x| x.clicked()) {
                out.closed = Some(n);
            }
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
            if r.hovered() || r.dragged() || x.is_some_and(|x| x.hovered()) {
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

/// Ce que la souris fait à une bulle, et à sa croix si elle en a une. Posée par-dessus,
/// la croix garde ses clics pour elle ; la bulle se jette quand même en partant d'elle.
fn touch(
    ui: &egui::Ui,
    rect: egui::Rect,
    cross: Option<egui::Rect>,
    id: egui::Id,
) -> (egui::Response, Option<egui::Response>) {
    let hand = egui::CursorIcon::PointingHand;
    let r = ui.interact(rect, id, egui::Sense::click_and_drag());
    let x = cross.map(|at| {
        // Plus large que son dessin, pour ne pas la manquer.
        let spot = egui::Rect::from_center_size(at.center(), egui::Vec2::splat(REACH));
        let x = ui.interact(spot, id.with("croix"), egui::Sense::click());
        x.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr("Fermer")));
        let p = pal();
        if x.hovered() {
            ui.painter().circle_filled(spot.center(), 14.0, p.hover);
        }
        let ink = if x.hovered() { p.strong } else { p.dim };
        let (at, ink) = (at.shrink(1.5), egui::Stroke::new(1.5_f32, ink));
        let line = |from, to| ui.painter().line_segment([from, to], ink);
        line(at.left_top(), at.right_bottom());
        line(at.right_top(), at.left_bottom());
        x.on_hover_cursor(hand)
    });
    (r.on_hover_cursor(hand), x)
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

/// Le bas à droite de l'écran où se trouve `near`, ou de l'écran principal,
/// au-dessus de la barre des tâches. Tout est en pixels.
fn corner(ctx: &egui::Context, near: Option<egui::Pos2>) -> Option<egui::Pos2> {
    let screens = super::overlay::screen_rects(ctx.pixels_per_point());
    let holds = |s: &&[i32; 4]| {
        near.is_some_and(|p| {
            let [left, top, right, bottom] = s.map(|v| v as f32);
            (left..right).contains(&p.x) && (top..bottom).contains(&p.y)
        })
    };
    let [_, _, right, bottom] = *screens.iter().find(holds).or(screens.first())?;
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

    /// Leur fenêtre se place où on veut, sans prendre la main sur Zogmate.
    pub fn free() -> bool {
        true
    }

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

    /// Ailleurs que sous Windows, leur fenêtre prendrait le clavier pendant qu'on
    /// écrit : elles ne sortent que si on n'est pas devant Zogmate.
    pub fn free() -> bool {
        false
    }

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

    fn toast(alert: Option<alerts::Key>) -> Toast {
        Toast {
            text: String::new(),
            go: None,
            alert,
            swipe: Swipe::default(),
            out: None,
            missed: false,
            volume: false,
            error: false,
            gains: Vec::new(),
            at: Instant::now(),
        }
    }

    #[test]
    fn the_cross_closes_and_the_rest_leads_somewhere() {
        let rect = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(300.0, 64.0));
        let middle = egui::pos2(rect.right() - 22.0, rect.center().y);
        let cross = egui::Rect::from_center_size(middle, egui::Vec2::splat(12.0));
        // Ce qu'un clic à cet endroit touche : la bulle, sa croix.
        let click = |at: egui::Pos2, cross: Option<egui::Rect>| {
            let ctx = egui::Context::default();
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let moved = egui::Event::PointerMoved(at);
            let mut hit = (false, false);
            for events in [vec![], vec![moved], vec![button(true)], vec![button(false)]] {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    egui::Area::new(egui::Id::new("essai"))
                        .fixed_pos(rect.min)
                        .show(ctx, |ui| {
                            ui.allocate_space(rect.size());
                            let (r, x) = touch(ui, rect, cross, egui::Id::new("bulle"));
                            hit.0 |= r.clicked();
                            hit.1 |= x.is_some_and(|x| x.clicked());
                        });
                });
            }
            hit
        };
        assert_eq!(click(middle, Some(cross)), (false, true));
        // Juste à côté de son dessin, c'est encore elle.
        let beside = middle + egui::vec2(12.0, 12.0);
        assert_eq!(click(beside, Some(cross)), (false, true));
        assert_eq!(click(rect.center(), Some(cross)), (true, false));
        assert_eq!(click(middle, None), (true, false));
    }

    #[test]
    fn what_i_missed_comes_back_with_me() {
        let long_ago = Instant::now() - Duration::from_secs(60);
        let mut t = toast(Some((Sound::Private, 1)));
        t.tick(true, false, true);
        assert!(t.out.is_some() && !t.over(true));
        // Elle a fait son temps sans moi : elle attend, puis revient.
        t.out = Some(long_ago);
        t.tick(true, false, true);
        assert!(t.missed && !t.over(true));
        t.tick(true, false, false);
        assert!(!t.missed && !t.over(true));
        // Vue, elle s'en va.
        t.out = Some(long_ago);
        t.tick(true, false, false);
        assert!(t.over(true));
        // Un simple message n'attend personne.
        let mut t = toast(None);
        t.out = Some(long_ago);
        t.tick(true, false, true);
        assert!(t.over(true));
        // Cachée par un jeu, elle n'a pas commencé son temps.
        let mut t = toast(Some((Sound::Private, 1)));
        t.tick(true, true, true);
        assert!(t.out.is_none() && !t.over(true));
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

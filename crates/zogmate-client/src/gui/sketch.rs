//! Gribouille : la feuille, les outils du dessinateur et les propositions.
//!
//! La feuille est une image de numéros de couleur. Chaque trait se calcule en
//! nombres entiers, exactement comme dans `web/games.js` : tout le monde voit le
//! même dessin, et un remplissage s'arrête aux mêmes bords partout.

use super::games::{Line, Seats};
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, blaze, emoji, form, icons, look, motion};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, pos2, vec2};
use std::time::{Duration, Instant};
use zogmate_proto::games::{
    Act, DrawPhase, DrawView, INKS, Ink, MAX_GUESS, MAX_POINTS, SHEET, WIDTHS,
};

const W: usize = SHEET.0 as usize;
const H: usize = SHEET.1 as usize;
/// Un trait part par petits morceaux pendant qu'il se dessine.
const PACE: Duration = Duration::from_millis(60);

/// Lumière de la feuille dans le thème sombre (`--sheet-light` dans `style.css`).
const DIMMED: f32 = 0.82;

/// Ce qui a changé depuis la dernière image : gauche, haut, droite, bas.
type Dirty = [usize; 4];

/// La feuille et tout ce qui y a été dessiné.
pub struct Sheet {
    pixels: Vec<u8>,
    strokes: Vec<Ink>,
    /// Dernier point du trait en cours.
    end: Option<(i64, i64)>,
    dirty: Option<Dirty>,
    texture: Option<egui::TextureHandle>,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            pixels: vec![0; W * H],
            strokes: vec![],
            end: None,
            dirty: None,
            texture: None,
        }
    }
}

impl Sheet {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
    }

    pub fn clear(&mut self) {
        self.strokes.clear();
        self.blank();
    }

    fn blank(&mut self) {
        self.pixels.fill(0);
        self.end = None;
        self.dirty = Some([0, 0, W, H]);
    }

    pub fn add(&mut self, ink: Ink) {
        if !ink.valid() {
            return;
        }
        match &ink {
            Ink::Undo | Ink::Clear => {
                ink.add_to(&mut self.strokes);
                self.blank();
                for ink in std::mem::take(&mut self.strokes) {
                    self.paint(&ink);
                    self.strokes.push(ink);
                }
            }
            _ => {
                self.paint(&ink);
                self.strokes.push(ink);
            }
        }
    }

    fn touch(&mut self, [x0, y0, x1, y1]: Dirty) {
        let d = self.dirty.get_or_insert([x0, y0, x1, y1]);
        *d = [d[0].min(x0), d[1].min(y0), d[2].max(x1), d[3].max(y1)];
    }

    fn paint(&mut self, ink: &Ink) {
        match ink {
            Ink::Line {
                start,
                ink,
                width,
                points,
            } => {
                if *start {
                    self.end = None;
                }
                for (x, y) in points {
                    let to = (i64::from(*x), i64::from(*y));
                    let from = self.end.unwrap_or(to);
                    self.capsule(from, to, i64::from(*width), *ink);
                    self.end = Some(to);
                }
            }
            Ink::Fill { ink, at } => {
                self.end = None;
                self.fill((at.0.into(), at.1.into()), *ink);
            }
            Ink::Undo | Ink::Clear => {}
        }
    }

    /// Tous les points à moins d'une demi-largeur du segment.
    fn capsule(&mut self, a: (i64, i64), b: (i64, i64), width: i64, ink: u8) {
        let reach = width / 2 + 1;
        let x0 = (a.0.min(b.0) - reach).max(0);
        let y0 = (a.1.min(b.1) - reach).max(0);
        let x1 = (a.0.max(b.0) + reach + 1).min(W as i64);
        let y1 = (a.1.max(b.1) + reach + 1).min(H as i64);
        let d = (b.0 - a.0, b.1 - a.1);
        let long = d.0 * d.0 + d.1 * d.1;
        let wide = width * width;
        for y in y0..y1 {
            let row = y as usize * W;
            for x in x0..x1 {
                let p = (x - a.0, y - a.1);
                let along = p.0 * d.0 + p.1 * d.1;
                let inside = if along <= 0 {
                    4 * (p.0 * p.0 + p.1 * p.1) <= wide
                } else if along >= long {
                    let q = (x - b.0, y - b.1);
                    4 * (q.0 * q.0 + q.1 * q.1) <= wide
                } else {
                    let off = p.0 * d.1 - p.1 * d.0;
                    4 * off * off <= wide * long
                };
                if inside {
                    self.pixels[row + x as usize] = ink;
                }
            }
        }
        self.touch([x0 as usize, y0 as usize, x1 as usize, y1 as usize]);
    }

    /// Remplit tout ce qui se touche et a la même couleur.
    fn fill(&mut self, (x, y): (usize, usize), ink: u8) {
        let old = self.pixels[y * W + x];
        if old == ink {
            return;
        }
        let mut todo = vec![(x, y)];
        while let Some((x, y)) = todo.pop() {
            let row = y * W;
            if self.pixels[row + x] != old {
                continue;
            }
            let (mut from, mut to) = (x, x + 1);
            while from > 0 && self.pixels[row + from - 1] == old {
                from -= 1;
            }
            while to < W && self.pixels[row + to] == old {
                to += 1;
            }
            self.pixels[row + from..row + to].fill(ink);
            self.touch([from, y, to, y + 1]);
            for next in [y.wrapping_sub(1), y + 1] {
                if next >= H {
                    continue;
                }
                let mut before = false;
                for x in from..to {
                    let here = self.pixels[next * W + x] == old;
                    if here && !before {
                        todo.push((x, next));
                    }
                    before = here;
                }
            }
        }
    }

    /// L'image à montrer. Seul ce qui a changé repart vers la carte graphique.
    fn texture(&mut self, ctx: &egui::Context) -> egui::TextureId {
        let color = |i: &u8| look::rgb(INKS[usize::from(*i)]);
        let options = egui::TextureOptions::LINEAR;
        let dirty = self.dirty.take();
        if let Some(texture) = &mut self.texture {
            if let Some([x0, y0, x1, y1]) = dirty.filter(|d| d[0] < d[2] && d[1] < d[3]) {
                let rows = (y0..y1).flat_map(|y| &self.pixels[y * W + x0..y * W + x1]);
                let part = egui::ColorImage::new([x1 - x0, y1 - y0], rows.map(color).collect());
                texture.set_partial([x0, y0], part, options);
            }
            return texture.id();
        }
        let whole = egui::ColorImage::new([W, H], self.pixels.iter().map(color).collect());
        let texture = ctx.load_texture("feuille", whole, options);
        let id = texture.id();
        self.texture = Some(texture);
        id
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Brush,
    Fill,
}

/// Mes outils, et le trait que je suis en train de tracer.
pub struct Pen {
    tool: Tool,
    ink: u8,
    width: u8,
    /// Points tracés, pas encore envoyés.
    points: Vec<(u16, u16)>,
    /// Le prochain envoi commence un trait.
    start: bool,
    down: bool,
    sent: Instant,
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            tool: Tool::Brush,
            ink: 1,
            width: WIDTHS[1],
            points: vec![],
            start: true,
            down: false,
            sent: Instant::now(),
        }
    }
}

impl Pen {
    /// Le morceau de trait à envoyer.
    fn cut(&mut self) -> Option<Ink> {
        if self.points.is_empty() {
            return None;
        }
        self.sent = Instant::now();
        Some(Ink::Line {
            start: std::mem::take(&mut self.start),
            ink: self.ink,
            width: self.width,
            points: std::mem::take(&mut self.points),
        })
    }
}

/// Une couleur de la feuille, telle qu'on la voit. Dans le thème sombre, la lumière
/// baisse sur toute la feuille : le blanc n'éblouit plus, et chaque couleur garde sa
/// place parmi les autres, donc le dessin reste celui que voient les autres joueurs.
pub fn lit(c: Color32) -> Color32 {
    if pal().dark {
        theme::mix(Color32::BLACK, c, DIMMED)
    } else {
        c
    }
}

/// Un mot à trouver, une case par lettre, centré ici.
pub fn word(ui: &egui::Ui, center: Pos2, room: f32, word: &str, ink: Color32) {
    let chars: Vec<char> = word.chars().collect();
    let units: f32 = chars
        .iter()
        .map(|c| if *c == ' ' { 0.6 } else { 1.0 })
        .sum();
    let step = (room / units.max(1.0)).min(28.0);
    let mut x = center.x - units * step / 2.0;
    let p = ui.painter();
    for c in chars {
        if c == ' ' {
            x += step * 0.6;
            continue;
        }
        let middle = x + step / 2.0;
        if c != '_' {
            let font = theme::bold_font((step * 0.95).min(24.0));
            let text = c.to_uppercase().to_string();
            p.text(
                pos2(middle, center.y),
                egui::Align2::CENTER_CENTER,
                text,
                font,
                ink,
            );
        }
        if c.is_alphanumeric() || c == '_' {
            let y = center.y + 13.0;
            let half = step * 0.36;
            let line = egui::Stroke::new(3.0_f32, ink.gamma_multiply(0.55));
            p.line_segment([pos2(middle - half, y), pos2(middle + half, y)], line);
        }
        x += step;
    }
}

/// Trois colonnes, ou tout empilé quand la feuille y gagne.
fn in_columns(all: egui::Vec2) -> bool {
    all.x >= 860.0 || all.x >= 700.0 && all.x > all.y * 1.25
}

impl App {
    /// La partie de dessin : les joueurs, la feuille, et ce qui se propose.
    pub(super) fn ui_sketch(&mut self, ui: &mut egui::Ui, d: &DrawView, seats: &Seats) {
        let all = ui.available_rect_before_wrap().shrink2(vec2(14.0, 0.0));
        let all = Rect::from_min_max(all.min + vec2(0.0, 10.0), all.max - vec2(0.0, 14.0));
        let me = seats.me;
        let drawing = me == Some(usize::from(d.artist)) && d.phase == DrawPhase::Drawing;
        let tools = if drawing {
            self.tools_height(all.size())
        } else {
            0.0
        };
        let gap = 12.0;
        let place = |r: Rect| egui::UiBuilder::new().max_rect(r);
        let ratio = W as f32 / H as f32;
        let (sheet, people, talk);
        if in_columns(all.size()) {
            // Trois colonnes : la feuille prend tout ce qu'elle peut.
            let left = 172.0;
            let right = (all.width() * 0.2).clamp(200.0, 300.0);
            let room = vec2(all.width() - left - right - gap * 2.0, all.height() - tools);
            let size = vec2(room.x.min(room.y * ratio), room.y.min(room.x / ratio));
            let spare = room.x - size.x;
            let x = all.left() + left + gap + spare / 2.0;
            sheet = Rect::from_min_size(pos2(x, all.top()), size);
            people = all.with_max_x(sheet.left() - gap);
            talk = all.with_min_x(sheet.right() + gap);
        } else {
            let strip = 66.0;
            let least = 150.0;
            let room = vec2(
                all.width(),
                (all.height() - strip - tools - least - gap).max(120.0),
            );
            let size = vec2(room.x.min(room.y * ratio), room.y.min(room.x / ratio));
            people = all.with_max_y(all.top() + strip);
            let corner = pos2(all.center().x - size.x / 2.0, people.bottom());
            sheet = Rect::from_min_size(corner, size);
            talk = all.with_min_y(sheet.bottom() + tools + gap);
        }
        ui.scope_builder(place(people), |ui| {
            if in_columns(all.size()) {
                ui_people(ui, d, seats);
            } else {
                ui_people_strip(ui, d, seats);
            }
        });
        self.ui_sheet(ui, sheet, d, seats);
        if drawing {
            let low = Rect::from_min_max(
                pos2(sheet.left().min(all.left()), sheet.bottom()),
                pos2(all.right(), sheet.bottom() + tools),
            );
            let low = if in_columns(all.size()) {
                low.with_min_x(people.right() + gap)
                    .with_max_x(talk.left() - gap)
            } else {
                low
            };
            ui.scope_builder(place(low), |ui| self.ui_tools(ui));
        }
        ui.scope_builder(place(talk), |ui| self.ui_guesses(ui, d, seats));
    }

    fn tools_height(&self, all: egui::Vec2) -> f32 {
        let width = all.x;
        // La colonne de la feuille est plus étroite que la page.
        let room = if in_columns(all) {
            width - 172.0 - (width * 0.2).clamp(200.0, 300.0) - 24.0
        } else {
            width
        };
        if room >= 645.0 { 68.0 } else { 126.0 }
    }

    fn ui_sheet(&mut self, ui: &mut egui::Ui, rect: Rect, d: &DrawView, seats: &Seats) {
        let me = seats.me;
        let mine = me == Some(usize::from(d.artist));
        let drawing = mine && d.phase == DrawPhase::Drawing;
        let r = ui.interact(rect, ui.id().with("feuille"), egui::Sense::drag());
        if drawing {
            self.trace(ui, rect, &r);
        } else {
            self.play.pen.points.clear();
            self.play.pen.down = false;
        }
        let texture = self.play.sheet.texture(ui.ctx());
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        // Une feuille posée sur l'établi, tenue par deux bouts de ruban.
        let under = rect.translate(vec2(3.0, 5.0));
        ui.painter().rect_filled(under, 6.0, pal().hover);
        let paper = egui::epaint::RectShape::filled(rect, 6.0, lit(Color32::WHITE));
        ui.painter().add(paper.with_texture(texture, whole));
        let shown = &self.play.sheet;
        if drawing && shown.is_empty() {
            let text = tr("Dessine ici, sans lettres ni chiffres");
            let font = FontId::proportional(16.0);
            let ink = look::rgb(if pal().dark { 0x4a4b54 } else { 0x6d6f7a });
            let middle = egui::Align2::CENTER_CENTER;
            ui.painter().text(rect.center(), middle, text, font, ink);
        }
        match d.phase {
            DrawPhase::Choosing => {
                let artist = usize::from(d.artist);
                let words = mine.then_some(&d.choices[..]);
                let title = if mine {
                    tr("À toi de dessiner ! Choisis ton mot").to_string()
                } else {
                    tf!("{} choisit un mot", seats.name(artist))
                };
                if let Some(n) = self.ui_atelier(ui, rect, (artist, seats), words, &title) {
                    self.act(Act::Pick(n));
                }
            }
            DrawPhase::Reveal => ui_reveal(ui, rect, d, seats),
            DrawPhase::Drawing => {
                let k = motion::changed(ui.ctx(), ui.id().with("trouvé"), &d.found, 0.7);
                if let (Some(k), Some(last)) = (k.filter(|_| !motion::calm()), d.found.last())
                    && me == Some(usize::from(*last))
                {
                    motion::sparks(ui.painter(), rect.center(), k, rect.height() * 0.5, 22);
                }
            }
        }
        tape(ui.painter(), rect.left_top() + vec2(8.0, 6.0), -0.7);
        tape(ui.painter(), rect.right_top() + vec2(-8.0, 6.0), 0.7);
    }

    /// Suit la souris et envoie ce qu'elle trace.
    fn trace(&mut self, ui: &mut egui::Ui, rect: Rect, r: &egui::Response) {
        let inside = |at: Pos2| {
            let x = (at.x - rect.left()) / rect.width() * W as f32;
            let y = (at.y - rect.top()) / rect.height() * H as f32;
            let keep = |v: f32, max: usize| v.clamp(0.0, max as f32 - 1.0) as u16;
            (keep(x, W), keep(y, H))
        };
        let mut out = vec![];
        let pen = &mut self.play.pen;
        let events = ui.input(|i| i.events.clone());
        let press = r.contains_pointer() || pen.down;
        for e in events.iter().filter(|_| press) {
            match e {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } => {
                    if *pressed && rect.contains(*pos) {
                        if pen.tool == Tool::Fill {
                            let (ink, at) = (pen.ink, inside(*pos));
                            out.push(Ink::Fill { ink, at });
                        } else {
                            (pen.down, pen.start) = (true, true);
                            pen.points = vec![inside(*pos)];
                        }
                    } else if !*pressed {
                        pen.down = false;
                        out.extend(pen.cut());
                    }
                }
                egui::Event::PointerMoved(pos) if pen.down => {
                    let at = inside(*pos);
                    if pen.points.last() != Some(&at) {
                        pen.points.push(at);
                    }
                    if pen.points.len() >= MAX_POINTS {
                        out.extend(pen.cut());
                    }
                }
                _ => {}
            }
        }
        // Le bouton a pu être relâché hors de la fenêtre.
        if pen.down && !ui.input(|i| i.pointer.primary_down()) {
            pen.down = false;
        }
        if !pen.points.is_empty() {
            if !pen.down || pen.sent.elapsed() >= PACE {
                out.extend(pen.cut());
            } else {
                ui.ctx().request_repaint_after(PACE);
            }
        }
        let undo = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Z);
        let writing = ui.ctx().wants_keyboard_input();
        if !writing && ui.input_mut(|i| i.consume_shortcut(&undo)) {
            out.push(Ink::Undo);
        }
        if let Some(at) = r.hover_pos().filter(|at| rect.contains(*at)) {
            if pen.tool == Tool::Brush {
                // Le bout du pinceau, à sa taille.
                ui.ctx().set_cursor_icon(egui::CursorIcon::None);
                let radius = f32::from(pen.width) / 2.0 * rect.width() / W as f32;
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    ui.id().with("pinceau"),
                ));
                let radius = radius.max(2.5);
                painter.circle_stroke(at, radius + 1.0, (2.0, Color32::WHITE));
                painter.circle_stroke(at, radius, (1.5, theme::INK));
            } else {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
        }
        self.ink(out);
    }

    /// Dessine chez moi, puis chez les autres.
    fn ink(&mut self, strokes: Vec<Ink>) {
        if strokes.is_empty() {
            return;
        }
        for ink in &strokes {
            match ink {
                Ink::Fill { .. } => self.effects(&["remplit"]),
                Ink::Clear => self.effects(&["efface"]),
                _ => {}
            }
            self.play.sheet.add(ink.clone());
        }
        self.act(Act::Ink(strokes));
    }

    fn ui_tools(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let mut strokes = vec![];
        ui.add_space(8.0);
        let pen = &mut self.play.pen;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let group = |ui: &mut egui::Ui, width: f32, content: &mut dyn FnMut(&mut egui::Ui)| {
                let (rect, _) = ui.allocate_exact_size(vec2(width, 52.0), egui::Sense::hover());
                form::card(ui.painter(), rect, 16.0, p.panel);
                let inner = rect.shrink2(vec2(6.0, 4.0));
                let line = egui::Layout::left_to_right(egui::Align::Center);
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(line));
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                content(&mut ui);
            };
            group(ui, 100.0, &mut |ui| {
                for (tool, icon, tip) in [
                    (Tool::Brush, icons::BRUSH, tr("Pinceau")),
                    (Tool::Fill, icons::FILL, tr("Remplir")),
                ] {
                    let on = pen.tool == tool;
                    let ink = on.then_some(p.strong);
                    if icons::button_with(ui, icon, tip, 44.0, ink, on).clicked() {
                        pen.tool = tool;
                    }
                }
            });
            // Deux rangées de dix couleurs ; la première est la gomme.
            group(ui, 252.0, &mut |ui| {
                let corner = ui.max_rect().left_top();
                for (i, color) in INKS.iter().enumerate() {
                    let at =
                        corner + vec2(12.0 + (i % 10) as f32 * 24.0, 11.0 + (i / 10) as f32 * 22.0);
                    let area = Rect::from_center_size(at, vec2(24.0, 22.0));
                    let r = ui.interact(area, ui.id().with(("encre", i)), egui::Sense::click());
                    let on = usize::from(pen.ink) == i;
                    let hot = motion::hover(ui, &r);
                    if on {
                        ui.painter().circle_filled(at, 11.0, p.strong);
                        ui.painter().circle_filled(at, 9.0, p.panel);
                    }
                    let radius = if on { 7.0 } else { 8.0 + hot };
                    ui.painter()
                        .circle_filled(at, radius, lit(look::rgb(*color)));
                    if i == 0 {
                        // Du blanc sur du papier : un trait le cerne.
                        ui.painter().circle_stroke(at, radius, (1.5, p.dim));
                    }
                    if r.clicked() {
                        pen.ink = i as u8;
                    }
                    let name = if i == 0 {
                        tr("Blanc : la gomme")
                    } else {
                        tr("Couleur du pinceau")
                    };
                    r.widget_info(|| {
                        let kind = egui::WidgetType::RadioButton;
                        egui::WidgetInfo::selected(kind, true, on, name)
                    });
                    if i == 0 {
                        r.on_hover_text(name);
                    }
                }
            });
            group(ui, 172.0, &mut |ui| {
                for (n, width) in WIDTHS.into_iter().enumerate() {
                    let (rect, r) = ui.allocate_exact_size(vec2(32.0, 44.0), egui::Sense::click());
                    let on = pen.width == width;
                    blaze::body(
                        ui,
                        &r,
                        (rect, 10.0),
                        (if on { p.raised } else { p.panel }, p.hover),
                    );
                    let radius = [2.5, 4.0, 6.0, 8.5, 11.0][n];
                    let ink = if on { p.strong } else { p.dim };
                    ui.painter().circle_filled(rect.center(), radius, ink);
                    if r.on_hover_text(tr("Épaisseur du trait")).clicked() {
                        pen.width = width;
                        pen.tool = Tool::Brush;
                    }
                }
            });
            group(ui, 100.0, &mut |ui| {
                let tip = tr("Annuler le dernier trait (Ctrl+Z)");
                if icons::button_with(ui, icons::UNDO, tip, 44.0, None, false).clicked() {
                    strokes.push(Ink::Undo);
                }
                let tip = tr("Effacer toute la feuille");
                if icons::button_with(ui, icons::DELETE, tip, 44.0, None, false).clicked() {
                    strokes.push(Ink::Clear);
                }
            });
        });
        self.ink(strokes);
    }

    /// Ce que tout le monde propose, et mon champ.
    fn ui_guesses(&mut self, ui: &mut egui::Ui, d: &DrawView, seats: &Seats) {
        let p = pal();
        let all = ui.max_rect();
        form::card(ui.painter(), all, 14.0, p.panel);
        // Un carnet à spirale : ses trous et ses anneaux dépassent du haut.
        let rings = ((all.width() - 36.0) / 24.0).floor().max(1.0);
        for n in 0..=rings as usize {
            let x = all.left() + 18.0 + n as f32 * (all.width() - 36.0) / rings;
            let hole = pos2(x, all.top() + 11.0);
            ui.painter().circle_filled(hole, 3.5, p.hover);
            let ring = Rect::from_min_max(hole - vec2(1.5, 15.0), hole + vec2(1.5, 1.0));
            ui.painter().rect_filled(ring, 1.5, p.dim);
        }
        let all = all.with_min_y(all.top() + 16.0);
        let me = seats.me;
        let knows = me.is_some_and(|m| m == usize::from(d.artist) || d.found.contains(&(m as u8)));
        let foot = if me.is_some() { 64.0 } else { 0.0 };
        let list = Rect::from_min_max(all.min, all.max - vec2(0.0, foot)).shrink2(vec2(14.0, 10.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("propositions")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    if self.play.said.is_empty() {
                        form::note(ui, tr("Les propositions s'affichent ici."));
                    }
                    for line in &self.play.said {
                        ui_line(ui, line);
                    }
                });
        });
        if me.is_none() {
            return;
        }
        let low = all.with_min_y(all.bottom() - foot).shrink2(vec2(10.0, 9.0));
        let hint = if knows && d.phase == DrawPhase::Drawing {
            tr("En secret")
        } else {
            tr("Ta proposition")
        };
        let mut send = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(low), |ui| {
            let edit = egui::TextEdit::singleline(&mut self.play.guess)
                .hint_text(hint)
                .char_limit(MAX_GUESS)
                .desired_width(f32::INFINITY)
                .font(FontId::proportional(16.0))
                .margin(vec2(14.0, 13.0));
            let r = ui.add(edit);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                send = true;
                r.request_focus();
            }
            // Un tour commence : on peut taper sans cliquer.
            let turn = (d.round, d.artist, d.phase == DrawPhase::Drawing);
            if self.play.turn != Some(turn) {
                self.play.turn = Some(turn);
                if turn.2 && !knows && self.focused {
                    r.request_focus();
                }
            }
        });
        let text = self.play.guess.trim().to_string();
        if send {
            self.play.guess.clear();
            if !text.is_empty() {
                self.act(Act::Guess(text));
            }
        }
    }
}

fn ui_line(ui: &mut egui::Ui, line: &Line) {
    let p = pal();
    let small = FontId::proportional(15.0);
    let block = |ui: &mut egui::Ui, text: &str, ink: Color32| {
        ui.add(
            egui::Label::new(
                RichText::new(text)
                    .color(ink)
                    .family(egui::FontFamily::Name("bold".into()))
                    .size(14.5),
            )
            .wrap(),
        );
    };
    match line {
        Line::Said {
            name,
            text,
            secret,
            color,
        } => {
            let ink = if *secret { p.green } else { p.text };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                emoji::line(
                    ui,
                    name,
                    theme::bold_font(14.5),
                    theme::readable(*color),
                    egui::Sense::hover(),
                );
                ui.add(egui::Label::new(RichText::new(text).color(ink).font(small)).wrap());
            });
        }
        Line::Found(name) => block(ui, &tf!("{} a trouvé !", name), p.green),
        Line::Near(text) => block(ui, &tf!("« {} » : tu y es presque !", text), p.gold),
        Line::Word(word) => block(ui, &tf!("Le mot était : {}", word), p.strong),
    }
}

/// Un bout de ruban adhésif, de travers.
fn tape(p: &egui::Painter, center: Pos2, angle: f32) {
    let turn = egui::emath::Rot2::from_angle(angle);
    let corner = |x: f32, y: f32| center + turn * vec2(x, y);
    let points = vec![
        corner(-24.0, -8.0),
        corner(24.0, -8.0),
        corner(24.0, 8.0),
        corner(-24.0, 8.0),
    ];
    let fill = Color32::from_rgba_unmultiplied(0xf2, 0xb8, 0x4b, 215);
    p.add(egui::Shape::convex_polygon(
        points,
        fill,
        egui::Stroke::NONE,
    ));
}

/// Le mot, et ce que chacun a marqué.
fn ui_reveal(ui: &egui::Ui, rect: Rect, d: &DrawView, seats: &Seats) {
    let k = motion::changed(ui.ctx(), ui.id().with("réponse"), (d.round, d.artist), 0.35);
    let k = k.map_or(1.0, motion::glide);
    let mut gains = d.gains.clone();
    gains.sort_by_key(|g| std::cmp::Reverse(g.1));
    let rows = gains.len().clamp(1, 6);
    let size = vec2((rect.width() - 24.0).min(330.0), 96.0 + rows as f32 * 32.0);
    let at = rect.center() + vec2(0.0, 24.0 * (1.0 - k));
    let card = Rect::from_center_size(at, size);
    let p = ui.painter();
    p.add(theme::shadow().as_shape(card, 22.0));
    let ink = pal();
    form::card(p, card, 22.0, ink.panel);
    let middle = egui::Align2::CENTER_CENTER;
    let top = card.center_top();
    let label = FontId::proportional(14.0);
    p.text(
        top + vec2(0.0, 22.0),
        middle,
        tr("Le mot était"),
        label,
        ink.dim,
    );
    let font = theme::title_font(if d.word.chars().count() > 16 {
        20.0
    } else {
        27.0
    });
    p.text(top + vec2(0.0, 52.0), middle, &d.word, font, ink.accent);
    if gains.is_empty() {
        let font = FontId::proportional(15.0);
        let at = top + vec2(0.0, 98.0);
        p.text(at, middle, tr("Personne n'a trouvé."), font, ink.strong);
    }
    for (i, (seat, points)) in gains.iter().take(rows).enumerate() {
        let y = card.top() + 98.0 + i as f32 * 32.0;
        let seat = usize::from(*seat);
        seats.flame(ui, seat, pos2(card.left() + 32.0, y), 12.0);
        let font = theme::bold_font(15.0);
        let at = pos2(card.left() + 54.0, y);
        emoji::paint_line(ui, at, &seats.name(seat), font.clone(), ink.strong, 180.0);
        let right = egui::Align2::RIGHT_CENTER;
        let at = pos2(card.right() - 22.0, y);
        ui.painter()
            .text(at, right, format!("+{points}"), font, ink.accent);
    }
}

/// Du premier au dernier, avec leurs points.
fn ranking(seats: &Seats) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..seats.all.len()).filter(|i| seats.playing(*i)).collect();
    order.sort_by_key(|i| std::cmp::Reverse(seats.all[*i].score));
    let mut out: Vec<(usize, usize)> = vec![];
    for (n, i) in order.into_iter().enumerate() {
        // À égalité, le même rang.
        let same = out
            .last()
            .filter(|(_, j)| seats.all[*j].score == seats.all[i].score);
        out.push((same.map_or(n + 1, |(rank, _)| *rank), i));
    }
    out
}

fn ui_people(ui: &mut egui::Ui, d: &DrawView, seats: &Seats) {
    let p = pal();
    egui::ScrollArea::vertical()
        .id_salt("joueurs")
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (rank, i) in ranking(seats) {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 56.0), egui::Sense::hover());
                let found = d.found.contains(&(i as u8));
                let artist = usize::from(d.artist) == i;
                let k = motion::toward(ui.ctx(), ui.id().with(("trouvé", i)), found, 0.3);
                let fill = theme::mix(p.panel, theme::ONLINE, 0.32 * k);
                form::card(ui.painter(), rect, 16.0, fill);
                let at = pos2(rect.left() + 30.0, rect.center().y + 2.0);
                seats.flame(ui, i, at, 18.0);
                seats.spot(ui.painter(), i, at, 18.0, false);
                let left = rect.left() + 56.0;
                let room = rect.width() - 56.0 - 34.0;
                let ink = if seats.me == Some(i) {
                    p.accent
                } else {
                    p.strong
                };
                let font = theme::bold_font(14.5);
                let at = pos2(left, rect.center().y - 9.0);
                emoji::paint_line(ui, at, &seats.name(i), font, ink, room);
                let points = tf!("{} points", seats.all[i].score);
                let at = pos2(left, rect.center().y + 10.0);
                let font = FontId::proportional(13.5);
                ui.painter()
                    .text(at, egui::Align2::LEFT_CENTER, points, font, p.text);
                let at = pos2(rect.right() - 20.0, rect.center().y);
                if artist {
                    icons::paint(ui.painter(), icons::BRUSH, at, 21.0, p.accent);
                } else if found {
                    icons::paint(ui.painter(), icons::CHECK, at, 21.0, p.green);
                } else if seats.all[i].score > 0 {
                    let font = theme::bold_font(13.0);
                    let middle = egui::Align2::CENTER_CENTER;
                    ui.painter()
                        .text(at, middle, format!("{rank}"), font, p.dim);
                }
            }
        });
}

/// Les mêmes, côte à côte, quand la place manque.
fn ui_people_strip(ui: &mut egui::Ui, d: &DrawView, seats: &Seats) {
    let p = pal();
    egui::ScrollArea::horizontal()
        .id_salt("joueurs")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (_, i) in ranking(seats) {
                    let (rect, r) = ui.allocate_exact_size(vec2(58.0, 58.0), egui::Sense::hover());
                    let found = d.found.contains(&(i as u8));
                    let fill = if found {
                        theme::mix(p.panel, theme::ONLINE, 0.32)
                    } else {
                        p.panel
                    };
                    form::card(ui.painter(), rect, 14.0, fill);
                    let at = rect.center() - vec2(0.0, 7.0);
                    seats.flame(ui, i, at, 15.0);
                    seats.spot(ui.painter(), i, at, 15.0, false);
                    let score = seats.all[i].score.to_string();
                    let at = rect.center_bottom() - vec2(0.0, 10.0);
                    let font = theme::bold_font(12.0);
                    ui.painter()
                        .text(at, egui::Align2::CENTER_CENTER, score, font, p.strong);
                    if usize::from(d.artist) == i {
                        let at = rect.right_top() + vec2(-11.0, 12.0);
                        icons::paint(ui.painter(), icons::BRUSH, at, 16.0, p.accent);
                    }
                    r.on_hover_text(seats.name(i));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(points: Vec<(u16, u16)>, width: u8, start: bool) -> Ink {
        Ink::Line {
            start,
            ink: 1,
            width,
            points,
        }
    }

    /// Les mêmes coups de pinceau donnent le même dessin que `web/games.js`, dont
    /// le test calcule la même empreinte.
    #[test]
    fn the_drawing_is_the_same_everywhere() {
        let mut s = Sheet::default();
        s.add(line(vec![(100, 100), (700, 130)], 12, true));
        s.add(line(vec![(650, 600), (90, 620), (100, 100)], 12, false));
        s.add(line(vec![(1199, 899)], 80, true));
        s.add(Ink::Fill {
            ink: 7,
            at: (300, 300),
        });
        s.add(line(vec![(0, 0), (1199, 899)], 5, true));
        s.add(Ink::Undo);
        let print = s.pixels.iter().fold(0u32, |h, p| {
            h.wrapping_mul(31).wrapping_add(u32::from(*p) + 1)
        });
        assert_eq!(print, 2_483_276_295);
    }

    #[test]
    fn a_fill_stops_at_the_lines() {
        let mut s = Sheet::default();
        let round = vec![(200, 200), (600, 200), (600, 600), (200, 600), (200, 200)];
        s.add(line(round, 5, true));
        s.add(Ink::Fill {
            ink: 8,
            at: (400, 400),
        });
        assert_eq!(s.pixels[300 * W + 300], 8);
        assert_eq!(s.pixels[100 * W + 100], 0);
        s.add(Ink::Clear);
        assert!(s.is_empty() && s.pixels.iter().all(|p| *p == 0));
    }
}

//! Émojis en couleur : une planche d'images (Twemoji) et sa table, le
//! sélecteur du tchat, et l'affichage dans les messages comme dans la zone
//! de saisie.
//!
//! Le texte reste du texte Unicode ordinaire : les caractères d'un émoji sont
//! mis en page de façon invisible, et l'image est peinte par-dessus.

use super::i18n::{self, tr};
use super::motion;
use super::theme::pal;
use eframe::egui::{self, Color32, FontId, RichText, text::LayoutJob};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use zogmate_proto::format::{Block, BlockKind, Style};
use zogmate_proto::syntax::Token;

const SHEET: &[u8] = include_bytes!("../../assets/emoji.png");
const DATA: &str = include_str!("../../assets/emoji.tsv");
/// Géométrie de la planche (voir `tools/gen-emoji.py`).
const COLS: usize = 44;
const CELL: f32 = 32.0;
const PAD: f32 = 1.0;
/// Nombre d'émojis gardés dans « Récents ».
pub const RECENT: usize = 27;

pub struct Entry {
    pub category: u8,
    pub chars: &'static str,
    title_fr: &'static str,
    title_en: &'static str,
    /// Mots-clés en minuscules (français et anglais).
    keys: &'static str,
}

impl Entry {
    pub fn title(&self) -> &'static str {
        if i18n::lang() == i18n::Lang::En {
            self.title_en
        } else {
            self.title_fr
        }
    }
}

struct Table {
    entries: Vec<Entry>,
    /// Suite de caractères (sans sélecteur de variante) -> rang dans la planche.
    by_chars: HashMap<String, u16>,
    first: HashSet<char>,
    /// Plus longue suite connue, en caractères.
    longest: usize,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let mut entries = Vec::new();
    let mut by_chars = HashMap::new();
    let mut first = HashSet::new();
    let mut longest = 1;
    for line in DATA.lines() {
        let mut parts = line.splitn(5, '\t');
        let (Some(category), Some(chars), Some(title_fr), Some(title_en), Some(keys)) = (
            parts.next().and_then(|c| c.parse().ok()),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            continue;
        };
        let key: String = chars.chars().filter(|c| *c != VARIANT).collect();
        longest = longest.max(key.chars().count());
        if let Some(c) = key.chars().next() {
            first.insert(c);
        }
        by_chars.insert(key, entries.len() as u16);
        entries.push(Entry {
            category,
            chars,
            title_fr,
            title_en,
            keys,
        });
    }
    Table {
        entries,
        by_chars,
        first,
        longest,
    }
});

const VARIANT: char = '\u{fe0f}';

fn skin_tone(c: char) -> bool {
    ('\u{1f3fb}'..='\u{1f3ff}').contains(&c)
}

/// Un émoji trouvé dans un texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Octets occupés dans le texte.
    pub bytes: std::ops::Range<usize>,
    /// Rang du premier caractère dans le texte.
    pub char_index: usize,
    /// Rang dans la planche.
    pub index: u16,
}

/// Repère les émojis d'un texte. Les teintes de peau ne sont pas dessinées :
/// l'émoji de base est affiché à la place.
pub fn find(text: &str) -> Vec<Span> {
    let table = &*TABLE;
    let mut out = Vec::new();
    let mut key = String::new();
    let mut iter = text.char_indices().enumerate().peekable();
    while let Some((char_index, (start, c))) = iter.next() {
        if !table.first.contains(&c) {
            continue;
        }
        // Plus longue suite connue qui commence ici.
        key.clear();
        let mut best: Option<(usize, usize, u16)> = None; // (fin en octets, caractères, rang)
        let (mut taken, mut kept) = (0usize, 0usize);
        for (pos, ch) in text[start..].char_indices() {
            taken += 1;
            let end = start + pos + ch.len_utf8();
            if ch != VARIANT && !(skin_tone(ch) && kept > 0) {
                key.push(ch);
                kept += 1;
                if kept > table.longest {
                    break;
                }
            }
            if let Some(&index) = table.by_chars.get(key.as_str()) {
                // Une variante ou une teinte de peau qui suit est avalée avec.
                best = Some((end, taken, index));
            }
        }
        let Some((end, chars, index)) = best else {
            continue;
        };
        // Les signes qui sont d'abord du texte (©, ®, chiffres…) ne deviennent
        // une image que s'ils sont suivis du sélecteur de variante.
        if (c as u32) < 0x2190 && chars == 1 {
            continue;
        }
        out.push(Span {
            bytes: start..end,
            char_index,
            index,
        });
        for _ in 1..chars {
            iter.next();
        }
    }
    out
}

fn texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("planche-emoji");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let image = image::load_from_memory(SHEET)
        .map(|i| i.to_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    let t = ctx.load_texture("emoji", color, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Peint l'émoji de rang `index` dans `rect`.
pub fn paint(ui: &egui::Ui, index: u16, rect: egui::Rect, tint: Color32) {
    paint_with(ui.painter(), index, rect, tint);
}

/// Peint l'émoji `chars` (par exemple « 📂 ») dans `rect`. Faux s'il est inconnu.
pub fn paint_named(ui: &egui::Ui, chars: &str, rect: egui::Rect, tint: Color32) -> bool {
    match index_of(chars) {
        Some(i) => {
            paint(ui, i, rect, tint);
            true
        }
        None => false,
    }
}

fn paint_with(painter: &egui::Painter, index: u16, rect: egui::Rect, tint: Color32) {
    let t = texture(painter.ctx());
    painter.image(t.id(), rect, cell(&t, index), tint);
}

/// Où est un émoji sur la planche.
fn cell(t: &egui::TextureHandle, index: u16) -> egui::Rect {
    let [w, h] = t.size();
    let step = CELL + 2.0 * PAD;
    let (col, row) = (index as usize % COLS, index as usize / COLS);
    let min = egui::pos2(col as f32 * step + PAD, row as f32 * step + PAD);
    egui::Rect::from_min_size(
        egui::pos2(min.x / w as f32, min.y / h as f32),
        egui::vec2(CELL / w as f32, CELL / h as f32),
    )
}

/// Le même, de côté `side` autour de `center`, et tourné de `angle`.
pub fn paint_turned(
    p: &egui::Painter,
    chars: &str,
    (center, side, angle): (egui::Pos2, f32, f32),
    tint: Color32,
) {
    let Some(index) = index_of(chars) else { return };
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(side));
    let t = texture(p.ctx());
    let mut mesh = egui::Mesh::with_texture(t.id());
    mesh.add_rect_with_uv(rect, cell(&t, index), tint);
    mesh.rotate(egui::emath::Rot2::from_angle(angle), center);
    p.add(mesh);
}

/// Mise en page d'un texte dont les émojis seront peints en couleur.
pub struct Laid {
    pub galley: Arc<egui::Galley>,
    spans: Vec<Span>,
    size: f32,
}

/// Prépare la mise en page de `text`. Sans émoji, c'est une mise en page
/// ordinaire.
pub fn layout(ui: &egui::Ui, text: &str, font: FontId, color: Color32, wrap_width: f32) -> Laid {
    layout_with(ui, text, &[], &[], font, color, wrap_width)
}

/// Donne à un morceau de texte l'aspect de son style.
fn dress(format: &mut egui::TextFormat, style: &Style) {
    if let Some(token) = style.token {
        format.color = super::theme::token(token);
    }
    if let Some(ink) = style.ink {
        format.color = super::theme::ink(ink);
    }
    let line = egui::Stroke::new(1.0_f32, format.color);
    if style.bold {
        format.font_id.family = egui::FontFamily::Name("bold".into());
    }
    if style.code {
        format.font_id = FontId::monospace(format.font_id.size * 0.92);
        format.background = pal().rail;
    }
    if let Some(back) = style.back {
        format.background = super::theme::ink(back).gamma_multiply(0.38);
    }
    format.italics |= style.italic;
    if style.underline {
        format.underline = line;
    }
    if style.strike {
        format.strikethrough = line;
    }
}

/// Comme [`layout`], pour un message en cours d'écriture : le texte a déjà
/// l'allure qu'il aura, et ses marques s'effacent un peu.
pub fn draft(ui: &egui::Ui, text: &str, font: FontId, color: Color32, wrap_width: f32) -> Laid {
    if !text.contains(['*', '_', '~', '`', '[']) {
        return layout(ui, text, font, color, wrap_width);
    }
    let styles = ui.memory_mut(|m| m.caches.cache::<Sketched>().get(text));
    layout_with(ui, text, &[], &styles, font, color, wrap_width)
}

type Sketched = egui::util::cache::FrameCache<Arc<Vec<Styled>>, Sketcher>;

#[derive(Default)]
struct Sketcher;

impl egui::util::cache::ComputerMut<&str, Arc<Vec<Styled>>> for Sketcher {
    fn compute(&mut self, text: &str) -> Arc<Vec<Styled>> {
        let mark = Style {
            token: Some(Token::Comment),
            ..Style::default()
        };
        let found = zogmate_proto::format::sketch(text).into_iter();
        Arc::new(found.map(|(r, style)| (r, style.unwrap_or(mark))).collect())
    }
}

/// Comme [`layout`], avec des adresses web soulignées et des personnes taguées.
fn layout_with(
    ui: &egui::Ui,
    text: &str,
    links: &[Link],
    styles: &[Styled],
    font: FontId,
    color: Color32,
    wrap_width: f32,
) -> Laid {
    let spans = find(text);
    let size = (font.size * 1.22).round();
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let plain = egui::TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    let accent = pal().accent;
    let blue = egui::TextFormat {
        color: accent,
        underline: egui::Stroke::new(1.0_f32, accent),
        ..plain.clone()
    };
    let tag = [(0.2, accent), (1.0, Color32::WHITE)].map(|(fill, color)| egui::TextFormat {
        font_id: FontId::new(font.size, egui::FontFamily::Name("bold".into())),
        color,
        background: accent.gamma_multiply(fill),
        ..Default::default()
    });
    // Ajoute `bytes` du texte, les adresses et les tags dans leur couleur.
    let write = |job: &mut LayoutJob, bytes: std::ops::Range<usize>, mut gap: f32| {
        let mut at = bytes.start;
        while at < bytes.end {
            let link = links.iter().find(|(r, _)| r.end > at);
            let style = styles.get(styles.partition_point(|(r, _)| r.end <= at));
            // Le morceau s'arrête au premier changement d'aspect.
            let edges = [link.map(|l| &l.0), style.map(|s| &s.0)];
            let next = edges.into_iter().flatten().flat_map(|r| [r.start, r.end]);
            let end = next.filter(|e| *e > at).min().unwrap_or(bytes.end);
            let end = end.min(bytes.end);
            let mut format = match link.filter(|(r, _)| r.start <= at) {
                None => plain.clone(),
                Some((_, Target::Web(_))) => blue.clone(),
                Some((_, Target::Person(_, me))) => tag[usize::from(*me)].clone(),
            };
            if let Some((_, style)) = style.filter(|(r, _)| r.start <= at) {
                dress(&mut format, style);
            }
            job.append(&text[at..end], std::mem::take(&mut gap), format);
            at = end;
        }
    };
    if spans.is_empty() {
        write(&mut job, 0..text.len(), 0.0);
    } else {
        let hidden = egui::TextFormat {
            font_id: font.clone(),
            color: Color32::TRANSPARENT,
            ..Default::default()
        };
        // La suite d'un émoji composé ne doit prendre aucune place.
        let tail = egui::TextFormat {
            font_id: FontId::new(0.5, font.family.clone()),
            color: Color32::TRANSPARENT,
            line_height: Some(1.0),
            ..Default::default()
        };
        let mut at = 0;
        // Espace à laisser avant le morceau suivant, pour la largeur de l'image.
        let mut gap = 0.0;
        for span in &spans {
            if span.bytes.start > at {
                write(&mut job, at..span.bytes.start, gap);
                gap = 0.0;
            }
            let first = text[span.bytes.clone()].chars().next().unwrap_or(' ');
            let first_end = span.bytes.start + first.len_utf8();
            let width = ui.fonts(|f| f.glyph_width(&font, first));
            job.append(&text[span.bytes.start..first_end], gap, hidden.clone());
            gap = (size - width).max(0.0);
            if first_end < span.bytes.end {
                job.append(&text[first_end..span.bytes.end], gap, tail.clone());
                gap = 0.0;
            }
            at = span.bytes.end;
        }
        if at < text.len() {
            write(&mut job, at..text.len(), gap);
        } else if gap > 0.0 {
            // Un émoji en fin de texte : la place de l'image compte dans la largeur.
            job.append("\u{200b}", gap, tail);
        }
    }
    Laid {
        galley: ui.fonts(|f| f.layout_job(job)),
        spans,
        size,
    }
}

impl Laid {
    /// Peint les images par-dessus le texte posé en `pos`.
    pub fn paint(&self, ui: &egui::Ui, pos: egui::Pos2) {
        self.paint_clipped(ui, pos, ui.clip_rect());
    }

    /// Comme `paint`, sans déborder de `clip` (zone de saisie qui défile).
    pub fn paint_clipped(&self, ui: &egui::Ui, pos: egui::Pos2, clip: egui::Rect) {
        let painter = ui.painter().with_clip_rect(clip);
        if self.spans.is_empty() {
            return;
        }
        let mut wanted = self.spans.iter().peekable();
        let mut char_index = 0;
        for placed in &self.galley.rows {
            let rect = placed.rect();
            for glyph in &placed.row.glyphs {
                let Some(span) = wanted.peek() else { return };
                if span.char_index == char_index {
                    let center = egui::pos2(
                        pos.x + placed.pos.x + glyph.pos.x + self.size / 2.0,
                        pos.y + rect.center().y,
                    );
                    let target = egui::Rect::from_center_size(center, egui::Vec2::splat(self.size));
                    if clip.intersects(target) {
                        paint_with(&painter, span.index, target, Color32::WHITE);
                    }
                    wanted.next();
                }
                char_index += 1;
            }
            if placed.row.ends_with_newline {
                char_index += 1;
            }
        }
    }
}

/// Partie d'un texte qui réagit au clic.
enum Target {
    Web(String),
    /// Personne taguée : son rang dans la liste, et si c'est moi.
    Person(usize, bool),
}

type Link = (std::ops::Range<usize>, Target);
type Styled = (std::ops::Range<usize>, Style);

/// Un texte de message, sélectionnable, avec ses émojis en couleur. Un clic
/// sur une adresse web l'ouvre dans le navigateur ; un clic sur une personne
/// taguée rend son rang dans `people`.
pub fn message(ui: &mut egui::Ui, text: &str, people: &[super::mentions::Person]) -> Option<usize> {
    let p = pal();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let ink = ui.visuals().text_color();
    // Sans marque, rien à mettre en forme : c'est le cas le plus courant.
    if !text.contains(['*', '_', '~', '`', '>', '[']) {
        return linked(ui, text, &[], font, ink, people, true);
    }
    let blocks = ui.memory_mut(|m| m.caches.cache::<Formatted>().get(text));
    let mut clicked = None;
    for block in blocks.iter() {
        let styles = &block.styles;
        let hit = match block.kind {
            BlockKind::Text => linked(ui, &block.text, styles, font.clone(), ink, people, true),
            BlockKind::Quote => {
                let margin = egui::Margin {
                    left: 12,
                    ..Default::default()
                };
                let shown = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                    let ink = super::theme::mix(p.text, p.dim, 0.45);
                    linked(ui, &block.text, styles, font.clone(), ink, people, true)
                });
                let mut bar = shown.response.rect;
                bar.set_width(3.0);
                ui.painter().rect_filled(bar, 1.5, p.dim);
                shown.inner
            }
            BlockKind::Code => {
                code_block(ui, block, font.size);
                None
            }
        };
        clicked = clicked.or(hit);
    }
    clicked
}

/// Messages mis en forme, gardés d'une image à l'autre.
type Formatted = egui::util::cache::FrameCache<Arc<Vec<Block>>, Formatter>;

#[derive(Default)]
struct Formatter;

impl egui::util::cache::ComputerMut<&str, Arc<Vec<Block>>> for Formatter {
    fn compute(&mut self, text: &str) -> Arc<Vec<Block>> {
        Arc::new(zogmate_proto::format::format_text(text))
    }
}

/// Lignes montrées d'un long bloc de code, tant qu'on n'en demande pas plus.
const CODE_LINES: usize = 22;

/// Bloc de code : son langage, de quoi le copier, et ses couleurs.
fn code_block(ui: &mut egui::Ui, block: &Block, size: f32) {
    let p = pal();
    let code = block.text.as_str();
    let copied_for = std::time::Duration::from_secs(2);
    egui::Frame::new()
        .fill(p.rail)
        .stroke(egui::Stroke::new(1.0_f32, p.line))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 6.0).max(40.0));
            ui.spacing_mut().item_spacing.y = 4.0;
            let copy = ui.horizontal(|ui| {
                let lang = match block.lang.as_str() {
                    "" => tr("Code").to_string(),
                    lang => lang.to_lowercase(),
                };
                let font = FontId::monospace(11.5);
                ui.label(egui::RichText::new(lang).font(font).color(p.dim));
                let side = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(side, |ui| {
                    // Le temps de lire « Copié », puis le bouton revient.
                    let id = ui.next_auto_id();
                    let since: Option<std::time::Instant> = ui.data(|d| d.get_temp(id));
                    let done = since.is_some_and(|t| t.elapsed() < copied_for);
                    let (icon, text, ink) = if done {
                        (super::icons::CHECK, tr("Copié"), p.green)
                    } else {
                        (super::icons::COPY, tr("Copier"), p.dim)
                    };
                    let text = super::icons::text_sized(icon, text, 12.0, Some(ink));
                    let button = egui::Button::new(text).small();
                    let r = super::tinted(ui, true, Color32::TRANSPARENT, button);
                    if r.on_hover_text(tr("Copier le code")).clicked() {
                        ui.ctx().copy_text(code.to_string());
                        ui.data_mut(|d| d.insert_temp(id, std::time::Instant::now()));
                        ui.ctx().request_repaint_after(copied_for);
                    }
                    id
                })
                .inner
            });
            let opened = copy.inner.with("tout");
            let total = code.lines().count();
            // Pas de repli pour cacher deux lignes.
            let folds = total > CODE_LINES + 4;
            let open = !folds || ui.data(|d| d.get_temp(opened).unwrap_or(false));
            let end = match open {
                true => code.len(),
                false => code
                    .match_indices('\n')
                    .nth(CODE_LINES - 1)
                    .map_or(code.len(), |(i, _)| i),
            };
            let font = FontId::monospace(size * 0.92);
            let width = ui.available_width();
            let laid = layout_with(ui, &code[..end], &[], &block.styles, font, p.text, width);
            let r = ui.add(egui::Label::new(laid.galley.clone()).selectable(true));
            laid.paint(ui, r.rect.min);
            if folds {
                let text = if open {
                    tr("Réduire").to_string()
                } else {
                    tf!("Afficher les {} lignes", total)
                };
                if ui.add(egui::Button::new(text).small()).clicked() {
                    ui.data_mut(|d| d.insert_temp(opened, !open));
                }
            }
        });
}

fn linked(
    ui: &mut egui::Ui,
    text: &str,
    styles: &[Styled],
    font: FontId,
    color: Color32,
    people: &[super::mentions::Person],
    in_message: bool,
) -> Option<usize> {
    let mut links: Vec<Link> = zogmate_proto::find_web_links(text)
        .into_iter()
        .map(|(range, url)| (range, Target::Web(url)))
        .collect();
    if text.contains('@') {
        for (range, i) in zogmate_proto::find_mentions(text, people) {
            if !links.iter().any(|(r, _)| r.contains(&range.start)) {
                links.push((range, Target::Person(i, people[i].me)));
            }
        }
        links.sort_by_key(|(range, _)| range.start);
    }
    // Dans du code, une adresse ou un « @ » n'est que du texte.
    links.retain(|(link, _)| {
        let mut code = styles.iter().filter(|(_, s)| s.code);
        !code.any(|(r, _)| r.start < link.end && link.start < r.end)
    });
    let width = ui.available_width();
    let laid = layout_with(ui, text, &links, styles, font, color, width);
    let mut label = egui::Label::new(laid.galley.clone()).selectable(true);
    if !links.is_empty() {
        label = label.sense(egui::Sense::click());
    }
    let r = ui.add(label);
    laid.paint(ui, r.rect.min);
    if links.is_empty() {
        return None;
    }
    // L'adresse sous la souris, si elle y est vraiment (et pas au bout de la
    // ligne, dans le vide).
    let under = r.hover_pos().and_then(|pos| {
        let at = pos - r.rect.min;
        let on_text = laid
            .galley
            .rows
            .iter()
            .any(|row| row.rect().contains(at.to_pos2()));
        let index = laid.galley.cursor_from_pos(at).index;
        let byte = text.char_indices().nth(index).map_or(text.len(), |c| c.0);
        let mut found = links.iter().filter(|_| on_text);
        found.find(|(range, _)| range.contains(&byte))
    });
    let target = under.map(|(_, target)| target);
    // Le menu reste ouvert quand la souris quitte l'adresse pour l'atteindre :
    // on retient celle sur laquelle on a cliqué.
    let kept = r.id.with("adresse");
    if in_message {
        // Le menu du message s'en charge.
        if let Some(Target::Web(url)) = target.filter(|_| r.secondary_clicked()) {
            super::copy::note_link(ui.ctx(), url);
        }
    } else if r.secondary_clicked() {
        ui.data_mut(|d| match target {
            Some(Target::Web(url)) => d.insert_temp(kept, url.clone()),
            _ => d.remove::<String>(kept),
        });
    }
    if let Some(url) = ui.data(|d| d.get_temp::<String>(kept)) {
        r.context_menu(|ui| {
            if super::icons::item(ui, super::icons::COPY, tr("Copier le lien")).clicked() {
                ui.ctx().copy_text(url);
                ui.close();
            }
        });
    }
    let target = target?;
    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    match target {
        Target::Person(i, _) => r.clicked().then_some(*i),
        Target::Web(url) => {
            if r.clicked() {
                let _ = open::that_detached(url);
            }
            None
        }
    }
}

/// Coupe un texte (avec « … ») pour qu'il tienne sur une ligne de `width`.
pub fn fit(ui: &egui::Ui, text: &str, font: &FontId, color: Color32, width: f32) -> Laid {
    let full = layout(ui, text, font.clone(), color, f32::INFINITY);
    if full.galley.size().x <= width || text.is_empty() {
        return full;
    }
    // Position du caractère qui déborde, puis recul jusqu'à ce que « … » tienne.
    let room = (width - ui.fonts(|f| f.glyph_width(font, '…')) - 1.0).max(0.0);
    let cut = full.galley.cursor_from_pos(egui::vec2(room, 1.0)).index;
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let mut cut = cut.min(ends.len());
    loop {
        // Jamais au milieu d'un émoji composé.
        let at = ends.get(cut).copied().unwrap_or(text.len());
        if let Some(s) = full
            .spans
            .iter()
            .find(|s| s.bytes.start < at && at < s.bytes.end)
        {
            cut = s.char_index;
        }
        let at = ends.get(cut).copied().unwrap_or(text.len());
        let short = format!("{}…", text[..at].trim_end());
        let laid = layout(ui, &short, font.clone(), color, f32::INFINITY);
        if laid.galley.size().x <= width || cut == 0 {
            return laid;
        }
        cut -= 1;
    }
}

/// Peint un texte d'une ligne, émojis en couleur, centré en hauteur sur
/// `left_center` et coupé à `width`. Renvoie la place occupée.
pub fn paint_line(
    ui: &egui::Ui,
    left_center: egui::Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> egui::Rect {
    let laid = fit(ui, text, &font, color, width.max(0.0));
    let size = laid.galley.size();
    let pos = egui::pos2(left_center.x, left_center.y - size.y / 2.0);
    ui.painter().galley(pos, laid.galley.clone(), color);
    laid.paint(ui, pos);
    egui::Rect::from_min_size(pos, size)
}

/// Un nom ou un titre sur une ligne, émojis en couleur, coupé s'il est trop
/// long pour la place disponible.
pub fn line(
    ui: &mut egui::Ui,
    text: &str,
    font: FontId,
    color: Color32,
    sense: egui::Sense,
) -> egui::Response {
    let laid = fit(ui, text, &font, color, ui.available_width());
    let (rect, r) = ui.allocate_exact_size(laid.galley.size(), sense);
    ui.painter().galley(rect.min, laid.galley.clone(), color);
    laid.paint(ui, rect.min);
    r
}

/// Titre en gras, émojis en couleur.
pub fn title(ui: &mut egui::Ui, text: &str, size: f32) -> egui::Response {
    let font = FontId::new(size, egui::FontFamily::Name("bold".into()));
    line(ui, text, font, pal().strong, egui::Sense::hover())
}

/// Texte de plusieurs lignes, émojis en couleur.
pub fn paragraph(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) -> egui::Response {
    let width = ui.available_width();
    let laid = layout(ui, text, FontId::proportional(size), color, width);
    let r = ui.add(egui::Label::new(laid.galley.clone()).selectable(true));
    laid.paint(ui, r.rect.min);
    r
}

/// Texte de plusieurs lignes dont les adresses web s'ouvrent d'un clic.
pub fn rich(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) {
    linked(ui, text, &[], FontId::proportional(size), color, &[], false);
}

/// Ligne de menu dont le texte peut contenir des émojis.
pub fn item(ui: &mut egui::Ui, icon: &str, text: &str) -> egui::Response {
    let font = FontId::proportional(14.5);
    let ink = pal().text;
    let laid = fit(ui, text, &font, ink, 220.0);
    let size = egui::vec2(laid.galley.size().x + 40.0, 26.0);
    let size = size.max(egui::vec2(ui.available_width().min(260.0), 0.0));
    let r = ui.add(egui::Button::new("").min_size(size));
    let y = r.rect.center().y;
    super::icons::paint(
        ui.painter(),
        icon,
        egui::pos2(r.rect.left() + 16.0, y),
        17.0,
        ink,
    );
    paint_line(
        ui,
        egui::pos2(r.rect.left() + 32.0, y),
        text,
        font,
        ink,
        r.rect.width() - 36.0,
    );
    r
}

/// Infobulle, émojis en couleur.
pub fn tip(r: egui::Response, text: impl Into<String>) -> egui::Response {
    let text = text.into();
    r.on_hover_ui(|ui| {
        let ink = ui.visuals().text_color();
        let width = ui.available_width();
        let laid = layout(ui, &text, FontId::proportional(13.0), ink, width);
        // Pas sélectionnable : la souris la traverse et trouve la ligne du dessous.
        let r = ui.add(egui::Label::new(laid.galley.clone()).selectable(false));
        laid.paint(ui, r.rect.min);
    })
}

// ---------------------------------------------------------------------------
// Saisie
// ---------------------------------------------------------------------------

/// Émojis récents, partagés par tous les champs de l'application.
#[derive(Clone, Default)]
struct Shared {
    recent: Arc<Vec<String>>,
    used: Vec<&'static str>,
}

/// À appeler à chaque image : donne les émojis récents aux champs de saisie et
/// renvoie ceux qui viennent d'être choisis.
pub fn sync(ctx: &egui::Context, recent: &[String]) -> Vec<&'static str> {
    ctx.data_mut(|d| {
        let shared = d.get_temp_mut_or_default::<Shared>(egui::Id::new("emojis-communs"));
        if shared.recent.as_slice() != recent {
            shared.recent = Arc::new(recent.to_vec());
        }
        std::mem::take(&mut shared.used)
    })
}

/// Insère `add` à l'endroit du curseur du champ `id` (à la fin s'il n'en a pas).
pub fn insert(ctx: &egui::Context, id: egui::Id, value: &mut String, add: &str, limit: usize) {
    if value.chars().count() + add.chars().count() > limit {
        return;
    }
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let count = value.chars().count();
    let range = state.cursor.char_range();
    let (from, to) = match range {
        Some(r) => {
            let r = r.as_sorted_char_range();
            (r.start.min(count), r.end.min(count))
        }
        None => (count, count),
    };
    let byte = |n: usize| value.char_indices().nth(n).map_or(value.len(), |(i, _)| i);
    let (a, b) = (byte(from), byte(to));
    value.replace_range(a..b, add);
    let at = egui::text::CCursor::new(from + add.chars().count());
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(at)));
    state.store(ctx, id);
}

/// Champ d'une ligne dont les émojis s'affichent en couleur, avec le bouton
/// qui les propose.
pub fn field(
    ui: &mut egui::Ui,
    key: &str,
    value: &mut String,
    limit: usize,
    hint: &str,
) -> egui::Response {
    entry(ui, key, value, limit, hint, 1)
}

/// Comme [`field`], sur `rows` lignes.
pub fn entry(
    ui: &mut egui::Ui,
    key: &str,
    value: &mut String,
    limit: usize,
    hint: &str,
    rows: usize,
) -> egui::Response {
    const BUTTON: f32 = 28.0;
    let p = pal();
    let id = ui.make_persistent_id(("saisie-emoji", key));
    let ctx = ui.ctx().clone();
    let picker = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<std::sync::Mutex<Picker>>>(id)
            .clone()
    });
    let recent = ctx.data(|d| {
        d.get_temp::<Shared>(egui::Id::new("emojis-communs"))
            .unwrap_or_default()
            .recent
    });
    let back = ui.painter().add(egui::Shape::Noop);
    let inner = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let font = egui::TextStyle::Body.resolve(ui.style());
            let ink = ui.visuals().text_color();
            let mut laid: Option<Laid> = None;
            let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                let wrap = if rows > 1 { wrap } else { f32::INFINITY };
                let l = layout(ui, text.as_str(), font.clone(), ink, wrap);
                let galley = l.galley.clone();
                laid = Some(l);
                galley
            };
            let width = (ui.available_width() - BUTTON - 36.0).max(40.0);
            let edit = if rows > 1 {
                egui::TextEdit::multiline(value).desired_rows(rows)
            } else {
                egui::TextEdit::singleline(value)
            };
            let out = edit
                .id(id.with("texte"))
                .char_limit(limit)
                .hint_text(hint)
                .frame(false)
                .margin(egui::vec2(14.0, 13.0))
                .desired_width(width)
                .layouter(&mut layouter)
                .show(ui);
            if let Some(l) = &laid {
                l.paint_clipped(ui, out.galley_pos, out.text_clip_rect);
            }
            let mut response = out.response;
            // Le bouton reste collé au bord droit, quelle que soit la saisie.
            let line = egui::TextStyle::Body.resolve(ui.style()).size;
            let height =
                (ui.fonts(|f| f.row_height(&egui::FontId::proportional(line))) + 26.0).max(BUTTON);
            let rest = egui::vec2(ui.available_width().max(BUTTON + 6.0), height);
            let right = egui::Layout::right_to_left(egui::Align::Center);
            let chosen = ui
                .allocate_ui_with_layout(rest, right, |ui| {
                    ui.add_space(6.0);
                    picker_button(
                        ui,
                        &mut *picker.lock().ok()?,
                        &recent,
                        super::icons::MOOD,
                        tr("Émojis"),
                        egui::vec2(BUTTON, BUTTON),
                    )
                })
                .inner;
            if let Some(e) = chosen {
                insert(&ctx, response.id, value, e, limit);
                ctx.data_mut(|d| {
                    d.get_temp_mut_or_default::<Shared>(egui::Id::new("emojis-communs"))
                        .used
                        .push(e)
                });
                response.request_focus();
                response.mark_changed();
            }
            response
        })
        .response;
    // Le cadre englobe le texte et son bouton.
    let r = ui.ctx().read_response(id.with("texte"));
    if let Some(r) = &r {
        super::blaze::frame_of(ui.ctx(), r.id, Some((inner.rect, 14)));
    }
    ui.painter().set(
        back,
        egui::Shape::Rect(egui::epaint::RectShape::new(
            inner.rect,
            14.0,
            p.rail,
            egui::Stroke::NONE,
            egui::StrokeKind::Inside,
        )),
    );
    r.unwrap_or(inner)
}

/// Zone de texte sans bouton, émojis en couleur : Entrée valide, Maj+Entrée
/// va à la ligne.
pub fn composer(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash,
    value: &mut String,
    limit: usize,
) -> egui::Response {
    let send = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter);
    lines(ui, key, value, limit, 1, send)
}

/// Zone de texte de plusieurs lignes, émojis en couleur : Entrée va à la ligne.
pub fn area(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash,
    value: &mut String,
    limit: usize,
    rows: usize,
) -> egui::Response {
    let enter = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Enter);
    lines(ui, key, value, limit, rows, enter)
}

fn lines(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash,
    value: &mut String,
    limit: usize,
    rows: usize,
    newline: egui::KeyboardShortcut,
) -> egui::Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let mut laid: Option<Laid> = None;
    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let l = layout(ui, text.as_str(), font.clone(), ink, wrap);
        let galley = l.galley.clone();
        laid = Some(l);
        galley
    };
    ui.visuals_mut().selection.stroke.color = pal().accent;
    let out = egui::TextEdit::multiline(value)
        .id(egui::Id::new(("saisie-libre", key)))
        .char_limit(limit)
        .desired_rows(rows)
        .return_key(newline)
        .margin(egui::vec2(10.0, 7.0))
        .desired_width(f32::INFINITY)
        .layouter(&mut layouter)
        .show(ui);
    if let Some(l) = &laid {
        l.paint_clipped(ui, out.galley_pos, out.text_clip_rect);
    }
    super::copy::field_menu(ui, &out.response);
    out.response
}

// ---------------------------------------------------------------------------
// Sélecteur
// ---------------------------------------------------------------------------

/// Rubriques du sélecteur : icône, nom, et catégories de la planche.
const SECTIONS: [(&str, &str, &[u8]); 8] = [
    (super::icons::MOOD, "Émojis et personnes", &[0, 1]),
    (super::icons::NATURE, "Animaux et nature", &[2]),
    (super::icons::FOOD, "Nourriture et boissons", &[3]),
    (super::icons::SPORT, "Activités", &[5]),
    (super::icons::TRAVEL, "Voyages et lieux", &[4]),
    (super::icons::OBJECTS, "Objets", &[6]),
    (super::icons::SYMBOLS, "Symboles", &[7]),
    (super::icons::FLAGS, "Drapeaux", &[8]),
];

#[derive(Default)]
pub struct Picker {
    search: String,
    /// Hauteur déjà défilée, pour savoir quelle rubrique est affichée.
    offset: f32,
    opened: bool,
}

impl Picker {
    pub fn is_open(&self) -> bool {
        self.opened
    }
    /// Le sélecteur vient de se fermer.
    pub fn closed(&mut self) {
        *self = Self::default();
    }
}

fn index_of(chars: &str) -> Option<u16> {
    let key: String = chars.chars().filter(|c| *c != VARIANT).collect();
    TABLE.by_chars.get(&key).copied()
}

/// Bouton qui ouvre un panneau. Vrai tant qu'il est ouvert.
pub fn panel_button(
    ui: &mut egui::Ui,
    face: &str,
    tip: &str,
    size: egui::Vec2,
    content: impl FnOnce(&mut egui::Ui),
) -> bool {
    let p = pal();
    let config = egui::containers::menu::MenuConfig::default()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let button = egui::Button::new("")
        .min_size(size)
        .corner_radius(7)
        .fill(Color32::TRANSPARENT);
    let mut open = false;
    let (response, _) = egui::containers::menu::MenuButton::from_button(button)
        .config(config)
        .ui(ui, |ui| {
            open = true;
            content(ui);
        });
    // `Button::fill` fige le fond : le survol est peint ici.
    let lit = response.hovered() || open;
    if lit {
        ui.painter().rect_filled(response.rect, 7.0, p.hover);
    }
    super::icons::paint(
        ui.painter(),
        face,
        response.rect.center(),
        20.0,
        if lit {
            p.strong
        } else {
            super::theme::mix(p.dim, p.text, 0.35)
        },
    );
    response.on_hover_text(tip);
    open
}

/// Bouton qui ouvre le sélecteur d'émojis, avec l'icône `face`.
pub fn picker_button(
    ui: &mut egui::Ui,
    picker: &mut Picker,
    recent: &[String],
    face: &str,
    tip: &str,
    size: egui::Vec2,
) -> Option<&'static str> {
    let mut chosen = None;
    let open = panel_button(ui, face, tip, size, |ui| {
        chosen = panel(ui, picker, recent, egui::vec2(324.0, 300.0));
    });
    if !open && picker.opened {
        picker.closed();
    }
    chosen
}

/// Rangée d'icônes en haut d'un panneau, celle qui est affichée soulignée.
/// Rend l'onglet cliqué.
pub fn icon_tabs(
    ui: &mut egui::Ui,
    tabs: &[(&str, &'static str)],
    current: Option<usize>,
) -> Option<usize> {
    let p = pal();
    let mut clicked = None;
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::hover());
    let step = width / tabs.len() as f32;
    for (i, (icon, name)) in tabs.iter().enumerate() {
        let min = egui::pos2(row.left() + step * i as f32, row.top());
        let rect = egui::Rect::from_min_size(min, egui::vec2(step, row.height()));
        let r = ui.interact(rect, ui.id().with(("onglet", i)), egui::Sense::click());
        let on = current == Some(i);
        let color = if on {
            p.accent
        } else if r.hovered() {
            p.strong
        } else {
            p.dim
        };
        super::icons::paint(
            ui.painter(),
            icon,
            rect.center() - egui::vec2(0.0, 2.0),
            20.0,
            color,
        );
        if on {
            let size = egui::vec2(24.0, 3.0);
            let at = egui::pos2(rect.center().x, rect.bottom() - 1.5);
            ui.painter()
                .rect_filled(egui::Rect::from_center_size(at, size), 1.5, p.accent);
        }
        if r.on_hover_text(tr(name)).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Champ de recherche arrondi, avec sa loupe.
pub fn search_field(ui: &mut egui::Ui, value: &mut String, hint: &str) -> egui::Response {
    let p = pal();
    let back = ui.painter().add(egui::Shape::Noop);
    let edit = egui::TextEdit::singleline(value)
        .hint_text(hint)
        .frame(false)
        .desired_width(f32::INFINITY)
        .margin(egui::Margin {
            left: 34,
            right: 12,
            top: 7,
            bottom: 7,
        });
    let r = ui.add(edit);
    let line = p.line;
    let frame = Some((r.rect, (r.rect.height() / 2.0) as u8));
    super::blaze::frame_of(ui.ctx(), r.id, frame);
    ui.painter().set(
        back,
        egui::Shape::Rect(egui::epaint::RectShape::new(
            r.rect,
            r.rect.height() / 2.0,
            p.rail,
            egui::Stroke::new(1.0_f32, line),
            egui::StrokeKind::Inside,
        )),
    );
    super::icons::paint(
        ui.painter(),
        super::icons::SEARCH,
        egui::pos2(r.rect.left() + 18.0, r.rect.center().y),
        17.0,
        p.dim,
    );
    r
}

/// Le sélecteur lui-même : rubriques, recherche, et tous les émojis à la
/// suite. `size` : largeur, et hauteur de la liste.
pub fn panel(
    ui: &mut egui::Ui,
    picker: &mut Picker,
    recent: &[String],
    size: egui::Vec2,
) -> Option<&'static str> {
    const TITLE: f32 = 26.0;
    let p = pal();
    let table = &*TABLE;
    let mut chosen = None;
    ui.set_min_width(size.x);
    ui.set_max_width(size.x);
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 6.0);

    // Ce qui est affiché, rubrique par rubrique.
    let query = picker.search.trim().to_lowercase();
    let mut groups: Vec<(&str, Vec<u16>)> = Vec::new();
    let of = |keep: &dyn Fn(&Entry) -> bool| -> Vec<u16> {
        let all = table.entries.iter().enumerate();
        all.filter(|(_, e)| keep(e))
            .map(|(i, _)| i as u16)
            .collect()
    };
    if query.is_empty() {
        groups.push((
            tr("Récents"),
            recent.iter().filter_map(|c| index_of(c)).collect(),
        ));
        for (_, name, categories) in SECTIONS {
            groups.push((tr(name), of(&|e| categories.contains(&e.category))));
        }
    } else {
        let words: Vec<&str> = query.split_whitespace().collect();
        let found = of(&|e| words.iter().all(|w| e.keys.contains(w)));
        groups.push((tr("Résultats"), found));
    }
    let columns = ((size.x - 10.0) / 35.0).floor().max(1.0) as usize;
    let tile = (size.x - 10.0) / columns as f32;
    let height = |list: &Vec<u16>| match list.len() {
        0 => 0.0,
        n => TITLE + n.div_ceil(columns) as f32 * tile,
    };
    let mut tops = Vec::with_capacity(groups.len());
    let mut total = 0.0;
    for (_, list) in &groups {
        tops.push(total);
        total += height(list);
    }

    let mut jump = None;
    let mut tabs = vec![(super::icons::RECENT, "Récents")];
    tabs.extend(SECTIONS.iter().map(|(icon, name, _)| (*icon, *name)));
    let current = query.is_empty().then(|| {
        let at = picker.offset + 4.0;
        let shown = tops
            .iter()
            .zip(&groups)
            .rposition(|(top, (_, list))| *top <= at && !list.is_empty());
        shown.unwrap_or(0)
    });
    if let Some(i) = icon_tabs(ui, &tabs, current) {
        picker.search.clear();
        jump = tops.get(i).copied().filter(|_| query.is_empty());
    }
    let search = search_field(ui, &mut picker.search, tr("Rechercher un émoji"));
    if !picker.opened {
        picker.opened = true;
        search.request_focus();
    }
    if search.changed() {
        jump = Some(0.0);
    }

    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("emojis")
        .max_height(size.y)
        .min_scrolled_height(size.y)
        .auto_shrink([false, false]);
    if let Some(top) = jump {
        scroll = scroll.vertical_scroll_offset(top);
    }
    let out = scroll.show_viewport(ui, |ui, view| {
        ui.set_height(total.max(size.y));
        let origin = ui.max_rect().min;
        if total == 0.0 {
            ui.label(RichText::new(tr("Aucun émoji ne correspond.")).color(p.dim));
        }
        for ((name, list), top) in groups.iter().zip(&tops) {
            if list.is_empty() || *top > view.max.y || top + height(list) < view.min.y {
                continue;
            }
            ui.painter().text(
                origin + egui::vec2(4.0, top + TITLE / 2.0),
                egui::Align2::LEFT_CENTER,
                *name,
                FontId::new(12.5, egui::FontFamily::Name("bold".into())),
                p.dim,
            );
            for (n, &i) in list.iter().enumerate() {
                let y = top + TITLE + (n / columns) as f32 * tile;
                if y > view.max.y || y + tile < view.min.y {
                    continue;
                }
                let min = origin + egui::vec2((n % columns) as f32 * tile, y);
                let rect = egui::Rect::from_min_size(min, egui::Vec2::splat(tile));
                let r = ui.interact(rect, ui.id().with((*name, n)), egui::Sense::click());
                if r.hovered() {
                    ui.painter().rect_filled(rect.shrink(1.0), 8.0, p.hover);
                }
                let side = if r.hovered() { 28.0 } else { 25.0 };
                let inner = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(side));
                paint(ui, i, inner, Color32::WHITE);
                let e = &table.entries[i as usize];
                if r.on_hover_text(e.title()).clicked() {
                    chosen = Some(e.chars);
                }
            }
        }
    });
    picker.offset = out.state.offset.y;
    chosen
}

/// Petit bouton portant un émoji en couleur. Vrai si cliqué.
pub fn emoji_button(ui: &mut egui::Ui, chars: &str, side: f32, tip: &str) -> bool {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(side + 8.0), egui::Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 6.0, p.hover);
    }
    let s = if r.hovered() { side + 2.0 } else { side };
    let inner = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(s));
    if !paint_named(ui, chars, inner, Color32::WHITE) {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            chars,
            FontId::proportional(side * 0.8),
            p.text,
        );
    }
    r.on_hover_text(tip).clicked()
}

/// Une réaction vient de changer.
pub fn reacted(message: u64, emoji: &str) -> egui::Id {
    egui::Id::new(("reaction", message, emoji))
}

/// Réactions sous un message : une pastille par émoji avec son nombre,
/// mise en avant si j'en suis. Renvoie l'émoji cliqué (ajout ou retrait).
pub fn reactions(
    ui: &mut egui::Ui,
    message: u64,
    list: &[zogmate_proto::Reaction],
    me: &str,
) -> Option<String> {
    let p = pal();
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for r in list {
            let mine = r.by.iter().any(|b| b == me);
            let count = r.by.len().to_string();
            let font = FontId::proportional(12.5);
            let color = if mine { p.strong } else { p.text };
            let galley = ui.painter().layout_no_wrap(count, font, color);
            let size = egui::vec2(8.0 + 16.0 + 5.0 + galley.size().x + 9.0, 24.0);
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            // Une réaction de plus : l'emoji rebondit, le nombre le suit.
            let grown = motion::since(ui.ctx(), reacted(message, &r.emoji), motion::AMPLE);
            let hot = motion::hover(ui, &resp);
            let fill = if mine {
                super::theme::mix(p.raised, p.accent, 0.28)
            } else {
                super::theme::mix(p.raised, p.hover, hot)
            };
            let whole = motion::painted(ui);
            ui.painter().rect_filled(rect, 12.0, fill);
            if mine {
                ui.painter().rect_stroke(
                    rect,
                    12.0,
                    egui::Stroke::new(1.0_f32, p.accent),
                    egui::StrokeKind::Inside,
                );
            }
            let icon = egui::Rect::from_center_size(
                egui::pos2(rect.left() + 8.0 + 8.0, rect.center().y),
                egui::Vec2::splat(16.0),
            );
            let painted = motion::painted(ui);
            if !paint_named(ui, &r.emoji, icon, Color32::WHITE) {
                ui.painter().text(
                    icon.center(),
                    egui::Align2::CENTER_CENTER,
                    &r.emoji,
                    FontId::proportional(13.0),
                    p.text,
                );
            }
            let big = motion::pop(grown, 0.42) * (1.0 + 0.1 * hot);
            painted.scale(ui, icon.center(), big);
            let late = grown.map_or(0.0, |k| (1.0 - motion::glide(k * 1.6)) * 7.0);
            let y = rect.center().y - galley.size().y / 2.0 + late;
            let text_pos = egui::pos2(icon.right() + 5.0, y);
            ui.painter().galley(text_pos, galley, color);
            motion::press(ui, &resp, whole, 0.08);
            let names = r.names.join(", ");
            let tip = if mine {
                tf!("{} · clique pour retirer ta réaction", names)
            } else {
                tf!("{} · clique pour réagir aussi", names)
            };
            if resp.on_hover_text(tip).clicked() {
                clicked = Some(r.emoji.clone());
            }
        }
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars_of(text: &str) -> Vec<String> {
        find(text)
            .into_iter()
            .map(|s| TABLE.entries[s.index as usize].chars.to_string())
            .collect()
    }

    #[test]
    fn the_table_is_complete() {
        assert!(TABLE.entries.len() > 1800, "{}", TABLE.entries.len());
        assert!(TABLE.entries.iter().all(|e| e.category < 9));
        // Chaque catégorie de la planche a sa rubrique, une seule fois.
        let mut all: Vec<u8> = SECTIONS.iter().flat_map(|s| s.2).copied().collect();
        all.sort_unstable();
        assert!(all.iter().copied().eq(0..9), "{all:?}");
    }

    #[test]
    fn finds_emojis_in_a_sentence() {
        let spans = find("Salut 😀 ça va ? 👍");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].char_index, 6);
        assert_eq!(&"Salut 😀 ça va ? 👍"[spans[0].bytes.clone()], "😀");
        assert_eq!(spans[1].char_index, 16);
    }

    #[test]
    fn sequences_count_as_one() {
        // Drapeau (deux caractères), famille (suite jointe), cœur avec variante.
        assert_eq!(chars_of("🇫🇷"), ["🇫🇷"]);
        assert_eq!(find("👨‍👩‍👧").len(), 1);
        assert_eq!(find("❤\u{fe0f}").len(), 1);
        assert_eq!(find("❤").len(), 1);
        let s = find("a❤\u{fe0f}b");
        assert_eq!(s[0].bytes, 1..7);
    }

    #[test]
    fn skin_tones_fall_back_to_the_base_emoji() {
        let spans = find("👍🏽 ok");
        assert_eq!(spans.len(), 1);
        assert_eq!(&"👍🏽 ok"[spans[0].bytes.clone()], "👍🏽");
        assert_eq!(chars_of("👍🏽"), ["👍"]);
        assert_eq!(find("👩🏽‍💻").len(), 1);
    }

    #[test]
    fn plain_text_signs_stay_text() {
        assert!(find("Article #1, 2 * 3 © 2026").is_empty());
        assert_eq!(find("©\u{fe0f}").len(), 1);
        assert_eq!(find("1\u{fe0f}\u{20e3}").len(), 1);
    }
}

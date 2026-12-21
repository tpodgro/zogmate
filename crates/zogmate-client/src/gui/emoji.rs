//! Émojis en couleur : une planche d'images (Twemoji) et sa table, le
//! sélecteur du tchat, et l'affichage dans les messages comme dans la zone
//! de saisie.
//!
//! Le texte reste du texte Unicode ordinaire : les caractères d'un émoji sont
//! mis en page de façon invisible, et l'image est peinte par-dessus.

use super::i18n::{self, tr};
use super::theme::pal;
use eframe::egui::{self, Color32, FontId, RichText, text::LayoutJob};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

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

/// Vrai si ce texte contient au moins un émoji connu.
pub fn any(text: &str) -> bool {
    let table = &*TABLE;
    text.chars().any(|c| table.first.contains(&c)) && !find(text).is_empty()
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
    let [w, h] = t.size();
    let step = CELL + 2.0 * PAD;
    let (col, row) = (index as usize % COLS, index as usize / COLS);
    let min = egui::pos2(col as f32 * step + PAD, row as f32 * step + PAD);
    let uv = egui::Rect::from_min_size(
        egui::pos2(min.x / w as f32, min.y / h as f32),
        egui::vec2(CELL / w as f32, CELL / h as f32),
    );
    painter.image(t.id(), rect, uv, tint);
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
    let spans = find(text);
    let size = (font.size * 1.22).round();
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let plain = egui::TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    if spans.is_empty() {
        job.append(text, 0.0, plain);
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
                job.append(&text[at..span.bytes.start], gap, plain.clone());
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
            job.append(&text[at..], gap, plain);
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

/// Un texte de message, sélectionnable, avec ses émojis en couleur.
pub fn label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    if !any(text) {
        return ui.add(egui::Label::new(text).wrap().selectable(true));
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = ui.visuals().text_color();
    let laid = layout(ui, text, font, color, ui.available_width());
    let r = ui.add(egui::Label::new(laid.galley.clone()).selectable(true));
    laid.paint(ui, r.rect.min);
    r
}

// ---------------------------------------------------------------------------
// Sélecteur
// ---------------------------------------------------------------------------

/// Icône et nom de chaque catégorie, dans l'ordre de la planche.
const CATEGORIES: [(&str, &str); 9] = [
    ("😀", "Visages et émotions"),
    ("👋", "Personnes et gestes"),
    ("🐶", "Animaux et nature"),
    ("🍔", "Nourriture et boissons"),
    ("🚗", "Voyages et lieux"),
    ("⚽", "Activités"),
    ("💡", "Objets"),
    ("❤", "Symboles"),
    ("🏁", "Drapeaux"),
];

#[derive(Default)]
pub struct Picker {
    search: String,
    /// 0 = récents, puis les catégories.
    tab: usize,
    opened: bool,
}

impl Picker {
    pub fn is_open(&self) -> bool {
        self.opened
    }
}

fn index_of(chars: &str) -> Option<u16> {
    let key: String = chars.chars().filter(|c| *c != VARIANT).collect();
    TABLE.by_chars.get(&key).copied()
}

/// Bouton « émoji » du tchat. Renvoie l'émoji choisi.
pub fn button(ui: &mut egui::Ui, picker: &mut Picker, recent: &[String]) -> Option<&'static str> {
    picker_button(
        ui,
        picker,
        recent,
        "😀",
        tr("Émojis"),
        egui::vec2(28.0, 24.0),
    )
}

/// Bouton qui ouvre le sélecteur d'émojis, avec `face` pour visage.
pub fn picker_button(
    ui: &mut egui::Ui,
    picker: &mut Picker,
    recent: &[String],
    face: &str,
    tip: &str,
    size: egui::Vec2,
) -> Option<&'static str> {
    const COLUMNS: usize = 9;
    const TILE: f32 = 30.0;
    let p = pal();
    let table = &*TABLE;
    let mut chosen = None;
    let config = egui::containers::menu::MenuConfig::default()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let button = egui::Button::new("").min_size(size);
    let mut open = false;
    let (response, _) = egui::containers::menu::MenuButton::from_button(button)
        .config(config)
        .ui(ui, |ui| {
            open = true;
            let width = COLUMNS as f32 * TILE;
            ui.set_min_width(width);
            ui.set_max_width(width);
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 4.0);
            let search = ui.add(
                egui::TextEdit::singleline(&mut picker.search)
                    .hint_text(tr("Rechercher un émoji"))
                    .desired_width(f32::INFINITY),
            );
            if !picker.opened {
                search.request_focus();
            }
            if !picker.opened && picker.tab == 0 && recent.is_empty() {
                // Rien d'utilisé pour l'instant : on ouvre sur les visages.
                picker.tab = 1;
            }
            let query = picker.search.trim().to_lowercase();
            // Onglets : récents puis catégories.
            if query.is_empty() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let tab_w = width / (CATEGORIES.len() + 1) as f32;
                    for tab in 0..=CATEGORIES.len() {
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(tab_w, 26.0), egui::Sense::click());
                        let selected = picker.tab == tab;
                        if selected || r.hovered() {
                            let fill = if selected { p.hover } else { p.raised };
                            ui.painter().rect_filled(rect, 6.0, fill);
                        }
                        let tint = if selected || r.hovered() {
                            Color32::WHITE
                        } else {
                            Color32::from_gray(150)
                        };
                        let inner =
                            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(18.0));
                        let tip = if tab == 0 {
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "🕘",
                                FontId::proportional(15.0),
                                if selected { p.text } else { p.dim },
                            );
                            tr("Récents")
                        } else {
                            let (icon, name) = CATEGORIES[tab - 1];
                            if let Some(i) = index_of(icon) {
                                paint(ui, i, inner, tint);
                            }
                            tr(name)
                        };
                        if r.on_hover_text(tip).clicked() {
                            picker.tab = tab;
                        }
                    }
                });
            }
            let list: Vec<u16> = if !query.is_empty() {
                let words: Vec<&str> = query.split_whitespace().collect();
                table
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| words.iter().all(|w| e.keys.contains(w)))
                    .map(|(i, _)| i as u16)
                    .collect()
            } else if picker.tab == 0 {
                recent.iter().filter_map(|c| index_of(c)).collect()
            } else {
                table
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.category as usize == picker.tab - 1)
                    .map(|(i, _)| i as u16)
                    .collect()
            };
            if list.is_empty() {
                ui.add_space(8.0);
                let text = if query.is_empty() {
                    tr("Vos émojis récents apparaîtront ici.")
                } else {
                    tr("Aucun émoji ne correspond.")
                };
                ui.add(egui::Label::new(RichText::new(text).color(p.dim)).wrap());
            }
            let rows = list.len().div_ceil(COLUMNS);
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            egui::ScrollArea::vertical()
                .max_height(TILE * 6.0)
                .min_scrolled_height(TILE * 6.0)
                .auto_shrink([false, false])
                .id_salt((picker.tab, query.is_empty()))
                .show_rows(ui, TILE, rows, |ui, range| {
                    for row in range {
                        ui.horizontal(|ui| {
                            for &i in list.iter().skip(row * COLUMNS).take(COLUMNS) {
                                let (rect, r) = ui.allocate_exact_size(
                                    egui::Vec2::splat(TILE),
                                    egui::Sense::click(),
                                );
                                if r.hovered() {
                                    ui.painter().rect_filled(rect.shrink(1.0), 6.0, p.hover);
                                }
                                let side = if r.hovered() { 24.0 } else { 22.0 };
                                paint(
                                    ui,
                                    i,
                                    egui::Rect::from_center_size(
                                        rect.center(),
                                        egui::Vec2::splat(side),
                                    ),
                                    Color32::WHITE,
                                );
                                let e = &table.entries[i as usize];
                                if r.on_hover_text(e.title()).clicked() {
                                    chosen = Some(e.chars);
                                }
                            }
                        });
                    }
                });
        });
    picker.opened = open;
    if !open {
        picker.search.clear();
    }
    // Le visage du bouton est lui aussi en couleur.
    if let Some(i) = index_of(face) {
        let lit = response.hovered() || open;
        paint(
            ui,
            i,
            egui::Rect::from_center_size(response.rect.center(), egui::Vec2::splat(18.0)),
            if lit {
                Color32::WHITE
            } else {
                Color32::from_gray(190)
            },
        );
    }
    response.on_hover_text(tip);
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

/// Réactions sous un message : une pastille par émoji avec son nombre,
/// mise en avant si j'en suis. Renvoie l'émoji cliqué (ajout ou retrait).
pub fn reactions(
    ui: &mut egui::Ui,
    list: &[zogmate_proto::Reaction],
    me: &str,
    enabled: bool,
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
            let sense = if enabled {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let (rect, resp) = ui.allocate_exact_size(size, sense);
            let fill = if mine {
                super::theme::mix(p.raised, p.accent, 0.28)
            } else if resp.hovered() {
                p.hover
            } else {
                p.raised
            };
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
            if !paint_named(ui, &r.emoji, icon, Color32::WHITE) {
                ui.painter().text(
                    icon.center(),
                    egui::Align2::CENTER_CENTER,
                    &r.emoji,
                    FontId::proportional(13.0),
                    p.text,
                );
            }
            let text_pos = egui::pos2(icon.right() + 5.0, rect.center().y - galley.size().y / 2.0);
            ui.painter().galley(text_pos, galley, color);
            let names = r.names.join(", ");
            let tip = if mine && enabled {
                tf!("{} · cliquez pour retirer votre réaction", names)
            } else if enabled {
                tf!("{} · cliquez pour réagir aussi", names)
            } else {
                names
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
        for (icon, _) in CATEGORIES {
            assert!(index_of(icon).is_some(), "{icon}");
        }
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

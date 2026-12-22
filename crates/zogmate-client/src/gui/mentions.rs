//! Aides à la frappe d'un message : pseudos proposés après « @ », commandes
//! de mise en forme après « / », et raccourcis (Ctrl+B, Ctrl+I, Ctrl+U).

use super::i18n::tr;
use super::theme::pal;
use super::{ChatTab, Line, ServerView, avatar, emoji, icons, profile};
use eframe::egui;
use std::collections::HashSet;
use zogmate_proto::format::COMMANDS;

/// Quelqu'un qui peut être tagué dans la conversation affichée.
pub struct Person {
    name: String,
    identity: String,
    pub me: bool,
}

impl AsRef<str> for Person {
    fn as_ref(&self) -> &str {
        &self.name
    }
}

impl Person {
    /// Sa fiche, ouverte à côté de la souris.
    pub fn card(&self, ui: &egui::Ui) -> profile::Card {
        let at = ui.ctx().pointer_interact_pos().unwrap_or_default();
        profile::Card {
            identity: self.identity.clone(),
            name: self.name.clone(),
            anchor: egui::Rect::from_center_size(at, egui::Vec2::splat(20.0)),
        }
    }
}

impl ServerView {
    /// Personnes connectées, et auteurs de messages partis depuis.
    pub fn people(&self, lines: &[Line]) -> Vec<Person> {
        let mut seen: HashSet<&str> = HashSet::new();
        let here = self.clients.values().map(|c| (&c.nickname, &c.identity));
        let gone = lines.iter().filter_map(|l| match l {
            Line::Msg(m) => Some((&m.from_name, &m.from_identity)),
            _ => None,
        });
        let mine = self.clients.get(&self.me).map(|c| c.identity.as_str());
        here.chain(gone)
            .filter(|(name, _)| seen.insert(name.as_str()))
            .map(|(name, identity)| Person {
                name: name.clone(),
                identity: identity.clone(),
                me: mine == Some(identity),
            })
            .collect()
    }

    /// Ce texte me tague-t-il ? Les pseudos plus longs que le mien passent
    /// avant : « @Jean Luc » ne s'adresse pas à Jean.
    pub fn mentions_me(&self, text: &str) -> bool {
        if !text.contains('@') {
            return false;
        }
        let ids: Vec<_> = self.clients.values().collect();
        let names: Vec<&str> = ids.iter().map(|c| c.nickname.as_str()).collect();
        zogmate_proto::find_mentions(text, &names)
            .iter()
            .any(|(_, i)| ids[*i].id == self.me)
    }
}

/// Raccourcis de mise en forme et marque posée de chaque côté.
const SHORTCUTS: [(egui::Key, &str); 3] = [
    (egui::Key::B, "**"),
    (egui::Key::I, "*"),
    (egui::Key::U, "__"),
];

/// Liste des pseudos ou des commandes proposés pendant la frappe.
#[derive(Default)]
pub struct Picker {
    /// Pseudos affichés à l'image précédente.
    names: Vec<String>,
    /// Octet du « @ » en cours.
    at: usize,
    selected: usize,
    /// « @ » refermé avec Échap : ne plus rien proposer pour lui.
    closed: Option<usize>,
    /// Le champ de saisie, une fois affiché.
    field: Option<egui::Id>,
    /// La souris est sur la liste : un clic dessus ne la referme pas.
    hovered: bool,
}

const SHOWN: usize = 6;

/// Commande en cours de frappe : « /qu » en tout début de message.
fn command(text: &str) -> Option<&str> {
    let name = text.strip_prefix('/')?;
    name.chars().all(char::is_alphabetic).then_some(name)
}

/// Remplace des octets du champ `id`, puis y sélectionne `select` (en octets).
fn rewrite(
    ctx: &egui::Context,
    id: egui::Id,
    text: &mut String,
    bytes: std::ops::Range<usize>,
    new: &str,
    select: std::ops::Range<usize>,
) {
    text.replace_range(bytes, new);
    let place = |at: usize| egui::text::CCursor::new(text[..at].chars().count());
    let range = egui::text::CCursorRange::two(place(select.start), place(select.end));
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

/// Entoure la sélection de `mark`, ou l'en débarrasse si elle l'est déjà.
fn wrap(ctx: &egui::Context, id: egui::Id, text: &mut String, mark: &str) {
    let Some(range) = egui::TextEdit::load_state(ctx, id).and_then(|s| s.cursor.char_range())
    else {
        return;
    };
    let range = range.as_sorted_char_range();
    let byte = |n: usize| text.char_indices().nth(n).map_or(text.len(), |c| c.0);
    let (a, b) = (byte(range.start), byte(range.end));
    let n = mark.len();
    // « *mot* » dans « **mot** » : c'est du gras, pas de l'italique.
    let marked = text[..a].ends_with(mark)
        && text[b..].starts_with(mark)
        && (n > 1 || !text[..a].ends_with("**") || text[..a].ends_with("***"));
    let inside = text[a..b].to_string();
    if marked {
        rewrite(ctx, id, text, a - n..b + n, &inside, a - n..b - n);
    } else if text.chars().count() + 2 * n <= super::chat::MAX_TEXT {
        let new = format!("{mark}{inside}{mark}");
        rewrite(ctx, id, text, a..b, &new, a + n..b + n);
    }
}

/// Ce que propose la liste.
enum Choice<'a> {
    Person(&'a zogmate_proto::ClientInfo),
    Command(&'static (&'static str, &'static str, &'static str, &'static str)),
}

impl Choice<'_> {
    fn name(&self) -> String {
        match self {
            Choice::Person(c) => c.nickname.clone(),
            Choice::Command(c) if super::i18n::lang() == super::i18n::Lang::En => {
                format!("/{}", c.1)
            }
            Choice::Command(c) => format!("/{}", c.0),
        }
    }
}

/// Le « @ » en cours de frappe avant le curseur : son octet, et ce qui suit.
fn typed(text: &str) -> Option<(usize, &str)> {
    let at = text.rfind('@')?;
    let query = &text[at + 1..];
    let alone = !text[..at].ends_with(|c: char| c.is_alphanumeric());
    let short = query.chars().count() <= 32 && !query.contains('\n');
    (alone && short && !query.starts_with(' ')).then_some((at, query))
}

/// À quel point ce pseudo répond à la recherche (petit = mieux).
fn rank(name: &str, query: &str) -> Option<u8> {
    let (name, query) = (name.to_lowercase(), query.to_lowercase());
    if name.starts_with(&query) {
        Some(0)
    } else if name.split_whitespace().any(|w| w.starts_with(&query)) {
        Some(1)
    } else {
        (!query.is_empty() && name.contains(&query)).then_some(2)
    }
}

impl Picker {
    pub fn is_open(&self) -> bool {
        !self.names.is_empty()
    }

    /// Touches réservées à la liste ouverte, retirées avant que la zone de
    /// texte ne les voie. Vrai si un pseudo est choisi.
    pub fn keys(&mut self, ui: &egui::Ui, text: &mut String) -> bool {
        if let Some(id) = self.field.filter(|id| ui.memory(|m| m.has_focus(*id))) {
            for (key, mark) in SHORTCUTS {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                    wrap(ui.ctx(), id, text, mark);
                }
            }
        }
        if !self.is_open() {
            return false;
        }
        let n = self.names.len();
        ui.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            if i.consume_key(none, egui::Key::ArrowDown) {
                self.selected = (self.selected + 1) % n;
            }
            if i.consume_key(none, egui::Key::ArrowUp) {
                self.selected = (self.selected + n - 1) % n;
            }
            if i.consume_key(none, egui::Key::Escape) {
                self.closed = Some(self.at);
                self.names.clear();
                return false;
            }
            i.consume_key(none, egui::Key::Enter) || i.consume_key(none, egui::Key::Tab)
        })
    }

    /// Affiche la liste au-dessus de la zone de saisie, et écrit le pseudo
    /// choisi.
    pub fn show(
        &mut self,
        ui: &egui::Ui,
        field: &egui::Response,
        v: &ServerView,
        text: &mut String,
        mut picked: bool,
    ) {
        self.field = Some(field.id);
        let before = std::mem::take(&mut self.names);
        let hovered = std::mem::take(&mut self.hovered);
        if !field.has_focus() && !picked && !hovered {
            return;
        }
        let cursor = egui::TextEdit::load_state(ui.ctx(), field.id)
            .and_then(|s| s.cursor.char_range())
            .map_or(usize::MAX, |c| c.primary.index);
        let end = text.char_indices().nth(cursor).map_or(text.len(), |c| c.0);
        let wanted = command(&text[..end]).map(|query| (0, query));
        let commands = wanted.is_some();
        let Some((at, query)) = wanted.or_else(|| typed(&text[..end])) else {
            self.closed = None;
            return;
        };
        if self.closed == Some(at) {
            return;
        }
        self.closed = None;
        if self.at != at {
            self.selected = 0;
        }
        self.at = at;
        let list: Vec<Choice> = if commands {
            let query = query.to_lowercase();
            let known = COMMANDS.iter();
            known
                .filter(|c| c.0.starts_with(&query) || c.1.starts_with(&query))
                .map(Choice::Command)
                .collect()
        } else {
            // Ceux de mon canal d'abord ; en privé, l'autre personne.
            let near = match v.tab {
                ChatTab::Channel(c) => c,
                _ => v.my_channel(),
            };
            let mut found: Vec<_> = v
                .clients
                .values()
                .filter(|c| c.id != v.me)
                .filter(|c| !matches!(v.tab, ChatTab::Dm(other) if other != c.id))
                .filter_map(|c| Some((rank(&c.nickname, query)?, c.channel != near, c)))
                .collect();
            found.sort_by_cached_key(|(r, far, c)| (*r, *far, c.nickname.to_lowercase()));
            // Pseudo déjà écrit en entier : plus rien à proposer.
            if found.len() == 1 && found[0].2.nickname == query {
                return;
            }
            let found = found.into_iter().take(SHOWN);
            found.map(|(.., c)| Choice::Person(c)).collect()
        };
        if list.is_empty() {
            return;
        }
        self.names = list.iter().map(Choice::name).collect();
        if self.names != before {
            self.selected = self.selected.min(self.names.len() - 1);
        }
        let p = pal();
        let pos = field.rect.left_top() - egui::vec2(6.0, 12.0);
        let shown = egui::Area::new(egui::Id::new("pseudos-proposes"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(270.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let (icon, title) = if commands {
                        (icons::EDIT, tr("Mettre en forme"))
                    } else {
                        (icons::PERSON, tr("Taguer quelqu'un"))
                    };
                    ui.label(icons::text_sized(icon, title, 11.5, Some(p.dim)));
                    for (i, choice) in list.iter().enumerate() {
                        let size = egui::vec2(ui.available_width(), 32.0);
                        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
                        // La souris ne choisit que si elle bouge : la liste peut
                        // s'ouvrir sous elle.
                        if r.hovered() && ui.input(|i| i.pointer.is_moving()) {
                            self.selected = i;
                        }
                        if i == self.selected {
                            ui.painter().rect_filled(rect, 7.0, p.hover);
                        }
                        let bold = egui::FontFamily::Name("bold".into());
                        let bold = egui::FontId::new(14.0, bold);
                        let small = egui::FontId::proportional(11.5);
                        let left = egui::pos2(rect.left() + 38.0, rect.center().y);
                        let right = egui::pos2(rect.right() - 90.0, rect.center().y);
                        let width = rect.width() - 136.0;
                        match choice {
                            Choice::Person(c) => {
                                let face = egui::Rect::from_center_size(
                                    egui::pos2(rect.left() + 18.0, rect.center().y),
                                    egui::Vec2::splat(24.0),
                                );
                                ui.scope_builder(egui::UiBuilder::new().max_rect(face), |ui| {
                                    avatar(ui, &c.nickname, v.face(&c.identity), 24.0, false);
                                });
                                let place = v.channel_name(c.channel);
                                emoji::paint_line(ui, right, &place, small, p.dim, 84.0);
                                emoji::paint_line(ui, left, &c.nickname, bold, p.strong, width);
                            }
                            Choice::Command(c) => {
                                let left = egui::pos2(rect.left() + 10.0, rect.center().y);
                                let name = &self.names[i];
                                emoji::paint_line(ui, left, name, bold, p.strong, width);
                                let what = match c.0 {
                                    "quote" => tr("Citation"),
                                    "code" => tr("Bloc de code"),
                                    "gras" => tr("Gras (Ctrl+B)"),
                                    "italique" => tr("Italique (Ctrl+I)"),
                                    "souligne" => tr("Souligné (Ctrl+U)"),
                                    _ => tr("Barré"),
                                };
                                let place = egui::pos2(rect.right() - 128.0, rect.center().y);
                                emoji::paint_line(ui, place, what, small, p.dim, 122.0);
                            }
                        }
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.selected = i;
                            picked = true;
                        }
                    }
                });
            });
        self.hovered = shown.response.contains_pointer();
        if !picked {
            // Flèches, Tab et Échap vont à la liste, pas au champ.
            let filter = egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(field.id, filter));
            if self.names != before {
                ui.ctx().request_repaint();
            }
            return;
        }
        self.hovered = false;
        self.names.clear();
        let (new, caret) = match &list[self.selected] {
            Choice::Person(c) => {
                let after = if text[end..].starts_with(' ') {
                    ""
                } else {
                    " "
                };
                // Le curseur se place après le pseudo et son espace.
                (format!("@{}{after}", c.nickname), c.nickname.len() + 2)
            }
            Choice::Command(c) => (format!("{}{}", c.2, c.3), c.2.len()),
        };
        let count = text.chars().count() + new.chars().count();
        if count - text[at..end].chars().count() > super::chat::MAX_TEXT {
            return;
        }
        let caret = at + caret;
        rewrite(ui.ctx(), field.id, text, at..end, &new, caret..caret);
        field.request_focus();
        self.closed = Some(at);
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_at_sign_opens_the_list_only_where_a_name_can_start() {
        assert_eq!(typed("salut @"), Some((6, "")));
        assert_eq!(typed("salut @jean l"), Some((6, "jean l")));
        assert_eq!(typed("moi@jean"), None);
        assert_eq!(typed("@ jean"), None);
        assert_eq!(typed("rien"), None);
        assert_eq!(typed("@a\nb"), None);
    }

    #[test]
    fn names_are_ranked_by_how_they_start() {
        assert_eq!(rank("Jean Luc", "je"), Some(0));
        assert_eq!(rank("Jean Luc", "lu"), Some(1));
        assert_eq!(rank("Jean Luc", "ean"), Some(2));
        assert_eq!(rank("Jean Luc", "zo"), None);
    }
}

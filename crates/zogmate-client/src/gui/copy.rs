//! Copier et coller au clic droit : sur un message, et dans les zones de saisie.

use super::i18n::tr;
use super::icons;
use eframe::egui::text::CCursorRange;
use eframe::egui::text_selection::LabelSelectionState;
use eframe::egui::{self, Event, OutputCommand, PointerButton, ViewportCommand};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Texte sélectionné dans les messages
// ---------------------------------------------------------------------------

/// egui oublie la sélection dès qu'on appuie sur un bouton de la souris, et ne
/// dit pas ce qu'elle contient. Au clic droit, on la remet donc en place, et on
/// demande une copie qu'on garde pour nous au lieu du presse-papiers.
#[derive(Clone, Default)]
struct Kept {
    labels: Option<LabelSelectionState>,
    capturing: bool,
    /// Textes copiés par une zone de saisie avant celui des messages.
    others: usize,
    text: String,
}

fn kept_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("selection-gardee", ctx.viewport_id()))
}

/// À appeler une fois, au démarrage.
pub fn install(ctx: &egui::Context) {
    ctx.on_begin_pass("selection-gardee", Arc::new(begin));
    ctx.on_end_pass("selection-gardee", Arc::new(end));
}

fn begin(ctx: &egui::Context) {
    if let Some(field) = ctx.data_mut(|d| d.remove_temp::<Option<egui::Id>>(focus_id()).flatten()) {
        ctx.memory_mut(|m| m.request_focus(field));
    }
    let (pressed, down) = ctx.input(|i| {
        let p = &i.pointer;
        (
            p.button_pressed(PointerButton::Secondary),
            p.button_down(PointerButton::Secondary),
        )
    });
    let id = kept_id(ctx);
    if pressed {
        let labels = Some(LabelSelectionState::load(ctx)).filter(|l| l.has_selection());
        let kept = Kept {
            labels,
            ..Default::default()
        };
        ctx.data_mut(|d| d.insert_temp(id, kept));
        ctx.request_repaint();
        return;
    }
    let Some(mut kept) = ctx.data(|d| d.get_temp::<Kept>(id)) else {
        return;
    };
    let Some(labels) = kept.labels.clone() else {
        return;
    };
    // Bouton enfoncé, egui fait suivre la sélection à la souris : on attend.
    if down {
        return;
    }
    labels.store(ctx);
    kept.labels = None;
    kept.capturing = true;
    let field = ctx.memory(|m| m.focused());
    let range = field
        .and_then(|f| egui::TextEdit::load_state(ctx, f))
        .and_then(|s| s.cursor.char_range());
    kept.others = usize::from(range.is_some_and(|r| !r.is_empty()));
    ctx.input_mut(|i| i.events.push(Event::Copy));
    ctx.data_mut(|d| d.insert_temp(id, kept));
}

fn end(ctx: &egui::Context) {
    let id = kept_id(ctx);
    let Some(mut kept) = ctx.data(|d| d.get_temp::<Kept>(id)) else {
        return;
    };
    if !std::mem::take(&mut kept.capturing) {
        return;
    }
    let mut copied = Vec::new();
    ctx.output_mut(|o| {
        o.commands.retain(|c| match c {
            OutputCommand::CopyText(text) => {
                copied.push(text.clone());
                false
            }
            _ => true,
        });
    });
    kept.text = copied.into_iter().nth(kept.others).unwrap_or_default();
    ctx.data_mut(|d| d.insert_temp(id, kept));
    // Le menu est peut-être déjà ouvert.
    ctx.request_repaint();
}

/// Ce qui était sélectionné dans les messages au dernier clic droit.
fn selected(ctx: &egui::Context) -> Option<String> {
    let kept = ctx.data(|d| d.get_temp::<Kept>(kept_id(ctx)))?;
    Some(kept.text).filter(|t| !t.trim().is_empty())
}

// ---------------------------------------------------------------------------
// Menu d'un message
// ---------------------------------------------------------------------------

fn link_id() -> egui::Id {
    egui::Id::new("adresse-clic-droit")
}

/// Une adresse web vient de recevoir un clic droit : le menu du message la
/// proposera.
pub fn note_link(ctx: &egui::Context, url: &str) {
    ctx.data_mut(|d| d.insert_temp(link_id(), url.to_string()));
}

/// L'adresse web du message, s'il n'en a qu'une.
fn only_link(text: &str) -> Option<String> {
    let mut links = zogmate_proto::find_web_links(text).into_iter();
    let first = links.next().map(|(_, url)| url);
    first.filter(|_| links.next().is_none())
}

#[derive(Default)]
pub struct MessageMenu {
    /// Un numéro par ouverture : un clic droit sur un autre message ferme le
    /// menu précédent et en ouvre un neuf.
    count: u64,
    at: egui::Pos2,
    text: String,
    link: Option<String>,
}

impl MessageMenu {
    fn id(&self) -> egui::Id {
        egui::Id::new(("menu-message", self.count))
    }

    /// Affiche le menu. `clicked` : le texte du message qui vient de recevoir
    /// un clic droit.
    pub fn show(&mut self, ui: &egui::Ui, clicked: Option<&str>) {
        let ctx = ui.ctx();
        let link = ctx.data_mut(|d| d.remove_temp::<String>(link_id()));
        if let (Some(text), Some(at)) = (clicked, ctx.pointer_interact_pos()) {
            self.count += 1;
            self.at = at;
            self.text = text.to_string();
            // Les outils du message peuvent cacher l'adresse : s'il n'y en a
            // qu'une, elle est proposée d'où qu'on clique.
            self.link = link.or_else(|| only_link(text));
            if !text.trim().is_empty() || selected(ctx).is_some() {
                egui::Popup::open_id(ctx, self.id());
            }
        }
        let id = self.id();
        if !egui::Popup::is_id_open(ctx, id) {
            return;
        }
        egui::Popup::new(id, ctx.clone(), self.at, ui.layer_id())
            .kind(egui::PopupKind::Menu)
            .layout(egui::Layout::top_down_justified(egui::Align::Min))
            .style(egui::containers::menu::menu_style)
            .open_memory(None)
            .show(|ui| {
                // « Copier la sélection » peut n'arriver qu'à l'image suivante.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                let rows = [
                    (tr("Copier la sélection"), selected(ui.ctx())),
                    (
                        tr("Copier le message"),
                        Some(self.text.clone()).filter(|t| !t.trim().is_empty()),
                    ),
                    (tr("Copier le lien"), self.link.clone()),
                ];
                for (label, text) in rows {
                    if let Some(text) = text
                        && icons::item(ui, icons::COPY, label).clicked()
                    {
                        ui.ctx().copy_text(text);
                        ui.close();
                    }
                }
            });
    }
}

// ---------------------------------------------------------------------------
// Menu d'une zone de saisie
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct Held {
    last: Option<CCursorRange>,
    /// Sélection à garder tant que le bouton droit est enfoncé.
    fixed: Option<CCursorRange>,
}

/// La sélection après un clic droit au caractère `at` : inchangée si l'on a
/// cliqué dedans, sinon le curseur va là où l'on a cliqué.
fn after_click(last: Option<CCursorRange>, at: CCursorRange) -> CCursorRange {
    let index = at.primary.index;
    last.filter(|l| !l.is_empty() && l.as_sorted_char_range().contains(&index))
        .unwrap_or(CCursorRange::one(at.primary))
}

fn focus_id() -> egui::Id {
    egui::Id::new("champ-a-reprendre")
}

/// Le clic dans le menu fait quitter la zone de saisie : elle est reprise tout
/// de suite, et encore à l'image suivante, car egui la lâche après nous quand le
/// bouton est enfoncé et relâché dans la même image.
fn refocus(r: &egui::Response) {
    r.request_focus();
    r.ctx.data_mut(|d| d.insert_temp(focus_id(), Some(r.id)));
}

/// « Copier » et « Coller » au clic droit dans la zone de saisie `r`. Vrai si
/// l'on vient de choisir « Coller » : le texte arrive tout seul dans la zone, à
/// la prochaine image.
pub fn field_menu(ui: &egui::Ui, r: &egui::Response) -> bool {
    let ctx = ui.ctx();
    let id = r.id.with("clic-droit");
    let mut held: Held = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let (pressed, down) = ui.input(|i| {
        let p = &i.pointer;
        (
            p.button_pressed(PointerButton::Secondary),
            p.button_down(PointerButton::Secondary),
        )
    });
    if let Some(mut state) = egui::TextEdit::load_state(ctx, r.id) {
        let now = state.cursor.char_range();
        if pressed && r.contains_pointer() {
            held.fixed = now.map(|now| after_click(held.last, now));
        }
        held.last = held.fixed.or(now);
        if let Some(fixed) = held.fixed {
            state.cursor.set_char_range(Some(fixed));
            state.store(ctx, r.id);
        }
    }
    if !down {
        held.fixed = None;
    }
    let any = held.last.is_some_and(|l| !l.is_empty());
    ctx.data_mut(|d| d.insert_temp(id, held));

    let mut paste = false;
    r.context_menu(|ui| {
        if any && icons::item(ui, icons::COPY, tr("Copier")).clicked() {
            refocus(r);
            ui.ctx().send_viewport_cmd(ViewportCommand::RequestCopy);
            ui.close();
        }
        if icons::item(ui, icons::PASTE, tr("Coller")).clicked() {
            refocus(r);
            ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
            paste = true;
            ui.close();
        }
    });
    paste
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::text::CCursor;

    #[test]
    fn right_click_keeps_the_selection_under_it() {
        let at = |i| CCursorRange::one(CCursor::new(i));
        let sel = CCursorRange::two(CCursor::new(8), CCursor::new(3));
        assert_eq!(after_click(Some(sel), at(5)), sel);
        assert_eq!(after_click(Some(sel), at(12)), at(12));
        assert_eq!(after_click(Some(at(4)), at(4)), at(4));
        assert_eq!(after_click(None, at(2)), at(2));
    }

    #[test]
    fn a_single_link_is_offered() {
        let one = "Le site : https://zogmate.com/ à lire";
        assert_eq!(only_link(one).as_deref(), Some("https://zogmate.com/"));
        assert_eq!(only_link("https://a.fr/ et https://b.fr/"), None);
        assert_eq!(only_link("rien"), None);
    }

    /// Une image de l'interface : un seul texte, et ces évènements.
    fn frame(ctx: &egui::Context, events: Vec<Event>) -> (egui::Rect, Vec<String>) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut rect = egui::Rect::NOTHING;
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let label = egui::Label::new("bonjour").selectable(true);
                rect = ui.add(label).rect;
            });
        });
        let copied = out.platform_output.commands.into_iter();
        let copied = copied.filter_map(|c| match c {
            OutputCommand::CopyText(t) => Some(t),
            _ => None,
        });
        (rect, copied.collect())
    }

    #[test]
    fn right_click_reads_the_selection_without_copying_it() {
        let ctx = egui::Context::default();
        install(&ctx);
        let (rect, _) = frame(&ctx, vec![]);
        let press = |pos, button, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Default::default(),
        };
        let (a, b) = (
            rect.left_center(),
            rect.right_center() - egui::vec2(1.0, 0.0),
        );
        let middle = rect.center();
        let near = middle - egui::vec2(8.0, 0.0);
        let steps = [
            vec![Event::PointerMoved(a)],
            vec![press(a, PointerButton::Primary, true)],
            vec![Event::PointerMoved(b)],
            vec![press(b, PointerButton::Primary, false)],
            vec![Event::PointerMoved(middle)],
            vec![press(middle, PointerButton::Secondary, true)],
            vec![Event::PointerMoved(near)],
            vec![press(near, PointerButton::Secondary, false)],
            vec![],
        ];
        for events in steps {
            let (_, copied) = frame(&ctx, events);
            assert!(copied.is_empty(), "{copied:?}");
        }
        assert_eq!(selected(&ctx).as_deref(), Some("bonjour"));
        // La sélection est toujours là : Ctrl+C la copie encore.
        assert_eq!(frame(&ctx, vec![Event::Copy]).1, ["bonjour"]);
    }
}

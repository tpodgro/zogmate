//! Barre de mise en forme : elle apparaît au-dessus du texte sélectionné dans
//! une zone de saisie et l'entoure des marques choisies.

use super::i18n::tr;
use super::mentions::rewrite;
use super::theme;
use super::{icons, tinted};
use eframe::egui::{self, Color32};
use std::ops::Range;
use zogmate_proto::format::INKS;

/// Ce qu'on fait du texte sélectionné.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Entourer d'une marque, ou l'enlever si elle y est.
    Mark(&'static str),
    CodeBlock,
    Quote,
    /// Couleur du texte (« c ») ou du fond (« bg ») ; `None` l'enlève.
    Paint(&'static str, Option<usize>),
}

/// Le texte modifié, et ce qui y est sélectionné. Tout est en octets.
pub fn apply(text: &str, sel: Range<usize>, act: Act) -> (String, Range<usize>) {
    if act == Act::Quote {
        return quote(text, sel);
    }
    // Une marque collée à une espace n'en est pas une.
    let inside = &text[sel.clone()];
    let a = sel.start + inside.len() - inside.trim_start().len();
    let b = (sel.end - (inside.len() - inside.trim_end().len())).max(a);
    let (before, inside, after) = (&text[..a], &text[a..b], &text[b..]);
    let put = |before: &str, open: &str, inside: &str, close: &str, after: &str| {
        let start = before.len() + open.len();
        (
            format!("{before}{open}{inside}{close}{after}"),
            start..start + inside.len(),
        )
    };
    match act {
        Act::Mark(mark) => {
            // « *mot* » dans « **mot** » : c'est du gras, pas de l'italique.
            let whole = |s: &str| mark.len() > 1 || !s.ends_with("**") || s.ends_with("***");
            let marked = before.ends_with(mark) && after.starts_with(mark) && whole(before);
            if marked {
                let before = &before[..before.len() - mark.len()];
                put(before, "", inside, "", &after[mark.len()..])
            } else {
                put(before, mark, inside, mark, after)
            }
        }
        Act::CodeBlock => {
            let (open, close) = ("```\n", "\n```");
            if let (Some(before), Some(after)) =
                (before.strip_suffix(open), after.strip_prefix(close))
            {
                return put(before, "", inside, "", after);
            }
            let line = |free: bool| if free { "" } else { "\n" };
            let open = format!(
                "{}{open}",
                line(before.is_empty() || before.ends_with('\n'))
            );
            let close = format!(
                "{close}{}",
                line(after.is_empty() || after.starts_with('\n'))
            );
            put(before, &open, inside, &close, after)
        }
        Act::Paint(kind, ink) => {
            let opens = INKS.map(|i| format!("[{kind}={i}]"));
            let close = format!("[/{kind}]");
            // La nouvelle couleur remplace celles qui y étaient.
            let mut clean = inside.replace(&close, "");
            for open in &opens {
                clean = clean.replace(open, "");
            }
            let around = opens
                .iter()
                .find_map(|open| before.strip_suffix(open.as_str()));
            let (before, after) = match (around, after.strip_prefix(close.as_str())) {
                (Some(before), Some(after)) => (before, after),
                _ => (before, after),
            };
            match ink {
                Some(i) => put(before, &opens[i], &clean, &close, after),
                None => put(before, "", &clean, "", after),
            }
        }
        Act::Quote => unreachable!(),
    }
}

/// Les lignes touchées deviennent une citation, ou cessent de l'être.
fn quote(text: &str, sel: Range<usize>) -> (String, Range<usize>) {
    let a = text[..sel.start].rfind('\n').map_or(0, |i| i + 1);
    let b = text[sel.end..]
        .find('\n')
        .map_or(text.len(), |i| sel.end + i);
    let lines = || text[a..b].split('\n');
    let quoted = lines().all(|l| l.starts_with("> "));
    let new: Vec<String> = lines()
        .map(|l| match l.strip_prefix("> ") {
            Some(l) if quoted => l.to_string(),
            Some(_) => l.to_string(),
            None => format!("> {l}"),
        })
        .collect();
    let new = new.join("\n");
    let end = a + new.len();
    (format!("{}{new}{}", &text[..a], &text[b..]), a..end)
}

/// Le texte sélectionné dans le champ `id`, en octets.
fn selection(ctx: &egui::Context, id: egui::Id, text: &str) -> Option<Range<usize>> {
    let range = egui::TextEdit::load_state(ctx, id)?.cursor.char_range()?;
    let range = range.as_sorted_char_range();
    let byte = |n: usize| text.char_indices().nth(n).map_or(text.len(), |c| c.0);
    Some(byte(range.start)..byte(range.end))
}

/// Les outils qui entourent la sélection d'une marque.
fn tools(ui: &mut egui::Ui) -> Option<Act> {
    let mut act = None;
    for (icon, tip, a) in [
        (icons::BOLD, tr("Gras (Ctrl+B)"), Act::Mark("**")),
        (icons::ITALIC, tr("Italique (Ctrl+I)"), Act::Mark("*")),
        (icons::UNDERLINE, tr("Souligné (Ctrl+U)"), Act::Mark("__")),
        (icons::STRIKE, tr("Barré"), Act::Mark("~~")),
        (icons::CODE, tr("Code"), Act::Mark("`")),
        (icons::CODE_BLOCK, tr("Bloc de code"), Act::CodeBlock),
        (icons::QUOTE, tr("Citation"), Act::Quote),
    ] {
        if icons::button_with(ui, icon, tip, 28.0, None, false).clicked() {
            act = Some(a);
        }
    }
    act
}

/// Les couleurs du texte (« c ») ou du fond (« bg »).
fn colors(ui: &mut egui::Ui, kind: &'static str) -> Option<Act> {
    let mut act = None;
    ui.horizontal(|ui| {
        for (i, _) in INKS.iter().enumerate() {
            let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(26.0), egui::Sense::click());
            let radius = if r.hovered() { 11.0 } else { 9.0 };
            let color = theme::ink(i as u8);
            ui.painter().circle_filled(rect.center(), radius, color);
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                act = Some(Act::Paint(kind, Some(i)));
            }
        }
        let none = egui::Button::new(tr("Aucune")).small();
        if tinted(ui, true, Color32::TRANSPARENT, none).clicked() {
            act = Some(Act::Paint(kind, None));
        }
    });
    act
}

/// Le bouton de mise en forme, à côté des émojis : son menu s'applique à la
/// sélection du champ `field`, ou à ce qu'on va y écrire.
pub fn button(ui: &mut egui::Ui, field: &egui::Response, text: &mut String, limit: usize) {
    let r = icons::button_with(ui, icons::STYLE, tr("Mise en forme"), 30.0, None, false);
    let chosen = egui::Popup::menu(&r)
        .id(egui::Id::new(MENU))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 5.0);
            let mut act = ui.horizontal(tools).inner;
            for (title, kind) in [(tr("Couleur du texte"), "c"), (tr("Couleur de fond"), "bg")] {
                let title = egui::RichText::new(title).color(theme::pal().dim).small();
                ui.label(title);
                act = colors(ui, kind).or(act);
            }
            act
        })
        .and_then(|shown| shown.inner);
    if let Some(act) = chosen {
        let ctx = ui.ctx();
        egui::Popup::close_all(ctx);
        run(ctx, field.id, text, act, limit);
        field.request_focus();
        ctx.request_repaint();
    }
}

/// Met en forme la sélection du champ `id`, si le résultat tient dans `limit`.
pub fn run(ctx: &egui::Context, id: egui::Id, text: &mut String, act: Act, limit: usize) {
    // Un champ où l'on n'a pas encore écrit n'a pas de curseur.
    let sel = selection(ctx, id, text).unwrap_or(text.len()..text.len());
    let (new, select) = apply(text, sel, act);
    let count = new.chars().count();
    if count <= limit || count <= text.chars().count() {
        let all = 0..text.len();
        rewrite(ctx, id, text, all, &new, select);
    }
}

const MENU: &str = "menu-style";

#[derive(Default)]
pub struct StyleBar {
    /// La souris est dessus : un clic ne la referme pas.
    hovered: bool,
    /// Couleurs proposées : celles du texte ou celles du fond.
    palette: Option<&'static str>,
}

impl StyleBar {
    /// Affiche la barre si du texte est sélectionné. `above` : ce qu'elle ne
    /// doit pas cacher.
    pub fn show(
        &mut self,
        ui: &egui::Ui,
        field: &egui::Response,
        above: egui::Pos2,
        text: &mut String,
        limit: usize,
    ) {
        let ctx = ui.ctx();
        let hovered = std::mem::take(&mut self.hovered);
        let selected = selection(ctx, field.id, text).is_some_and(|s| !text[s].trim().is_empty());
        // Pas pendant qu'on sélectionne : elle suivrait la souris.
        let busy = ui.input(|i| i.pointer.primary_down()) && !hovered
            || egui::Popup::is_id_open(ctx, egui::Id::new(MENU));
        if !selected || busy || !(field.has_focus() || hovered) {
            if !busy {
                self.palette = None;
            }
            return;
        }
        let mut act = None;
        let shown = egui::Area::new(egui::Id::new("barre-de-style"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(above - egui::vec2(8.0, 8.0))
            .constrain(true)
            .show(ctx, |ui| {
                let frame = egui::Frame::popup(ui.style()).inner_margin(5);
                frame.show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(2.0, 5.0);
                    ui.horizontal(|ui| {
                        act = tools(ui);
                        for (icon, tip, kind) in [
                            (icons::INK, tr("Couleur du texte"), "c"),
                            (icons::MARKER, tr("Couleur de fond"), "bg"),
                        ] {
                            let lit = self.palette == Some(kind);
                            if icons::button_with(ui, icon, tip, 28.0, None, lit).clicked() {
                                self.palette = (!lit).then_some(kind);
                                field.request_focus();
                            }
                        }
                    });
                    let Some(kind) = self.palette else { return };
                    act = colors(ui, kind).or(act);
                });
            });
        self.hovered = shown.response.contains_pointer();
        if let Some(act) = act {
            run(ctx, field.id, text, act, limit);
            field.request_focus();
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// « ‹ › » entoure la sélection, avant et après.
    fn check(before: &str, act: Act, after: &str) {
        let a = before.find('‹').unwrap();
        let b = before.find('›').unwrap() - '‹'.len_utf8();
        let (mut new, sel) = apply(&before.replace(['‹', '›'], ""), a..b, act);
        new.insert(sel.end, '›');
        new.insert(sel.start, '‹');
        assert_eq!(new, after, "{before} {act:?}");
    }

    #[test]
    fn marks_go_on_and_off() {
        check("un ‹mot › là", Act::Mark("**"), "un **‹mot›**  là");
        check("un **‹mot›**", Act::Mark("**"), "un ‹mot›");
        check("**‹mot›**", Act::Mark("*"), "***‹mot›***");
        check("‹é›", Act::Mark("`"), "`‹é›`");
    }

    #[test]
    fn colors_replace_each_other() {
        check("‹a›", Act::Paint("c", Some(0)), "[c=red]‹a›[/c]");
        check(
            "[c=red]‹a›[/c]",
            Act::Paint("c", Some(4)),
            "[c=blue]‹a›[/c]",
        );
        check("[c=red]‹a›[/c]", Act::Paint("c", None), "‹a›");
        check("‹x [c=red]a[/c]›", Act::Paint("c", None), "‹x a›");
        check(
            "[c=red]‹a›[/c]",
            Act::Paint("bg", Some(2)),
            "[c=red][bg=yellow]‹a›[/bg][/c]",
        );
    }

    #[test]
    fn whole_lines() {
        check("a\nb‹c\nd›e\nf", Act::Quote, "a\n‹> bc\n> de›\nf");
        check("‹> bc\n> de›", Act::Quote, "‹bc\nde›");
        check("va: ‹let a;›", Act::CodeBlock, "va: \n```\n‹let a;›\n```");
        check("```\n‹let a;›\n```", Act::CodeBlock, "‹let a;›");
    }
}

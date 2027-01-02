//! Notes de version, dans la page « Mises à jour ». Elles viennent de
//! `installer/notes` (français) et `installer/notes/en` (anglais), que
//! `build.rs` range dans l'application : rien n'est demandé au réseau.

use super::i18n::{self, Lang, tr};
use super::theme::{self, bold, bold_font, pal};
use super::{finder, form, icons, motion};
use eframe::egui::{self, FontId, RichText, text::LayoutJob};

// Numéro, notes en français, notes en anglais. La plus récente d'abord.
include!(concat!(env!("OUT_DIR"), "/notes.rs"));

/// Toutes les versions, pour qui veut remonter plus loin.
const ALL: &str = "https://github.com/tpodgro/zogmate/releases";

/// Une ligne d'une note, sans ses marques.
#[derive(Debug, PartialEq, Eq)]
enum Line<'a> {
    Title(&'a str),
    Section(&'a str),
    Point(&'a str),
    Text(&'a str),
}

fn lines(note: &str) -> impl Iterator<Item = Line<'_>> {
    note.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|line| {
            if let Some(title) = line.strip_prefix("# ") {
                Line::Title(title)
            } else if let Some(point) = line.strip_prefix("- ") {
                Line::Point(point)
            } else if let Some(name) = line
                .strip_prefix("**")
                .and_then(|l| l.strip_suffix("**"))
                .filter(|l| !l.contains("**"))
            {
                Line::Section(name)
            } else {
                Line::Text(line)
            }
        })
}

/// Le texte, avec ce qui est entre `**` en gras.
fn rich(text: &str) -> LayoutJob {
    let p = pal();
    let mut job = LayoutJob::default();
    for (i, part) in text.split("**").enumerate() {
        let (font, ink) = match i % 2 {
            0 => (FontId::proportional(14.5), p.text),
            _ => (bold_font(14.5), p.strong),
        };
        job.append(part, 0.0, egui::TextFormat::simple(font, ink));
    }
    job
}

fn body(ui: &mut egui::Ui, note: &str) {
    let p = pal();
    ui.spacing_mut().item_spacing.y = 6.0;
    for line in lines(note) {
        match line {
            // Déjà sur la ligne qui se déplie.
            Line::Title(_) => {}
            Line::Section(name) => {
                ui.add_space(6.0);
                ui.label(bold(name, 15.0));
            }
            Line::Point(text) => {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new("•").color(p.accent).size(14.5));
                    ui.add(egui::Label::new(rich(text)).wrap());
                });
            }
            Line::Text(text) => {
                ui.add(egui::Label::new(rich(text)).wrap());
            }
        }
    }
}

/// La ligne d'une version, qui la déplie d'un clic. Un long titre passe à la
/// ligne. Renvoie vrai si elle est dépliée.
fn header(ui: &mut egui::Ui, version: &str, title: &str, open: bool) -> bool {
    let p = pal();
    let key = ui.id().with(("nouveautes", version));
    let mut open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(open);
    let text = egui::WidgetText::from(bold(title, 14.5)).into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        ui.available_width() - 28.0,
        egui::TextStyle::Body,
    );
    let size = egui::vec2(ui.available_width(), text.size().y + 20.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, open, title)
    });
    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(key, open));
    }
    let turn = motion::toward(ui.ctx(), key.with("chevron"), open, motion::NORMAL);
    let at = egui::pos2(rect.left() + 8.0, rect.center().y);
    icons::chevron(ui.painter(), at, motion::glide(turn), p.dim);
    let at = rect.min + egui::vec2(28.0, 10.0);
    ui.painter().galley(at, text, p.strong);
    open
}

/// « Nouveautés » : la dernière version dépliée, les précédentes repliées.
pub fn show(ui: &mut egui::Ui) {
    ui.add_space(14.0);
    finder::title(ui, tr("Nouveautés"));
    ui.label(theme::title(tr("Nouveautés")));
    for (i, (version, fr, en)) in NOTES.iter().enumerate() {
        let note = match i18n::lang() {
            Lang::Fr => fr,
            Lang::En => en,
        };
        let title = lines(note).find_map(|l| match l {
            Line::Title(title) => Some(title),
            _ => None,
        });
        form::group(ui, "", |ui| {
            if header(ui, version, title.unwrap_or(version), i == 0) {
                body(ui, note);
                ui.add_space(12.0);
            }
        });
    }
    ui.hyperlink_to(tr("Voir toutes les versions"), ALL);
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_client::update::{CURRENT, newer};

    #[test]
    fn this_version_has_its_notes_in_both_languages() {
        assert_eq!(
            NOTES.first().map(|n| n.0),
            Some(CURRENT),
            "écris installer/notes/{CURRENT}.md et installer/notes/en/{CURRENT}.md"
        );
        assert!(NOTES.windows(2).all(|w| newer(w[1].0, w[0].0)));
    }

    /// La traduction suit l'original ligne à ligne, et les marques se ferment.
    #[test]
    fn both_languages_tell_the_same_things() {
        for (version, fr, en) in NOTES {
            let shape =
                |note| -> Vec<_> { lines(note).map(|l| std::mem::discriminant(&l)).collect() };
            assert_eq!(shape(fr), shape(en), "{version}");
            for note in [fr, en] {
                assert!(note.starts_with(&format!("# Zogmate {version}")));
                for line in note.lines() {
                    assert_eq!(line.matches("**").count() % 2, 0, "{version} : {line}");
                }
            }
        }
    }

    #[test]
    fn reads_the_marks() {
        let note = "# Titre\r\n\r\n**Partie**\r\n- **Un** : deux\r\n**Gras** et **gras**\r\n";
        let read: Vec<_> = lines(note).collect();
        assert_eq!(
            read,
            [
                Line::Title("Titre"),
                Line::Section("Partie"),
                Line::Point("**Un** : deux"),
                Line::Text("**Gras** et **gras**"),
            ]
        );
    }
}

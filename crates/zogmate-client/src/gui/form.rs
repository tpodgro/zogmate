//! Pièces communes à tous les réglages : la fenêtre à rubriques, les groupes,
//! les lignes « libellé à gauche, commande à droite » et les interrupteurs.
use super::emoji;
use super::i18n::tr;
use super::theme::{self, bold, pal};
use super::{icons, tinted};
use eframe::egui::{self, Color32, FontFamily, FontId, RichText};

/// Une rubrique de la colonne de gauche.
pub struct Page {
    pub id: usize,
    pub icon: &'static str,
    pub label: &'static str,
    /// Phrase sous le titre de la page.
    pub hint: &'static str,
}

pub type Section<'a> = (&'a str, Vec<Page>);

const SIDE: f32 = 236.0;
const FOOT: f32 = 58.0;

/// Ce que demande la barre du bas.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Foot {
    None,
    Save,
    Cancel,
}

/// Fenêtre de réglages au centre de l'application. `footer` : `None` quand tout
/// s'applique aussitôt, sinon faut-il montrer « Enregistrer », et le peut-on ?
/// Renvoie si elle reste ouverte, et le bouton choisi.
#[allow(clippy::too_many_arguments)]
pub fn window(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    sections: &[Section],
    tab: &mut usize,
    escape: bool,
    footer: Option<(bool, bool)>,
    content: impl FnOnce(&mut egui::Ui, usize),
) -> (bool, Foot) {
    let p = pal();
    let screen = ctx.screen_rect().size();
    let size = egui::vec2(
        (screen.x - 64.0).clamp(560.0, 960.0),
        (screen.y - 72.0).clamp(320.0, 700.0),
    );
    let (mut open, mut foot) = (true, Foot::None);
    let frame = egui::Frame::new()
        .fill(p.chat)
        .stroke(egui::Stroke::new(1.0_f32, p.line))
        .corner_radius(14);
    let modal = egui::Modal::new(egui::Id::new(id)).frame(frame);
    let modal = modal.show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let (side, main) = rect.split_left_right_at_x(rect.left() + SIDE);
        let left = egui::CornerRadius {
            nw: 14,
            sw: 14,
            ne: 0,
            se: 0,
        };
        ui.painter().rect_filled(side, left, p.panel);
        let inside = |r: egui::Rect| egui::UiBuilder::new().max_rect(r);
        let mut nav = ui.new_child(inside(side.shrink2(egui::vec2(12.0, 14.0))));
        nav.push_id("rubriques", |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| navigation(ui, title, sections, tab));
        });

        let page = sections
            .iter()
            .flat_map(|s| &s.1)
            .find(|page| page.id == *tab);
        let mut body = main.shrink2(egui::vec2(26.0, 0.0));
        let show_foot = footer.is_some_and(|f| f.0);
        if show_foot {
            body.max.y -= FOOT;
        }
        let head = body.with_max_y(body.top() + 66.0);
        let mut top = ui.new_child(inside(head.with_min_y(head.top() + 16.0)));
        if let Some(page) = page {
            top.label(bold(page.label, 19.0));
            top.add(egui::Label::new(RichText::new(page.hint).color(p.dim).size(12.5)).truncate());
        }
        let corner = egui::Rect::from_min_size(
            egui::pos2(main.right() - 44.0, main.top() + 12.0),
            egui::Vec2::splat(32.0),
        );
        let mut x = ui.new_child(inside(corner));
        if icons::button(&mut x, icons::CLOSE, tr("Fermer (Échap)")).clicked() {
            open = false;
        }

        let area = body.with_min_y(head.bottom() + 6.0);
        // La barre de défilement reste hors du contenu.
        let mut view = ui.new_child(inside(area.with_max_x(main.right() - 6.0)));
        view.push_id(("page", *tab), |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(area.width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    content(ui, *tab);
                    ui.add_space(20.0);
                });
        });

        if show_foot {
            foot = save_bar(ui, main.with_min_y(main.bottom() - FOOT), footer);
        }
    });
    if escape && modal.should_close() {
        open = false;
    }
    (open, foot)
}

fn navigation(ui: &mut egui::Ui, title: &str, sections: &[Section], tab: &mut usize) {
    let p = pal();
    ui.spacing_mut().item_spacing.y = 2.0;
    emoji::title(ui, title, 16.0);
    for (name, pages) in sections {
        ui.add_space(12.0);
        let name = name.to_uppercase();
        ui.label(RichText::new(name).color(p.dim).size(10.5).strong());
        ui.add_space(2.0);
        for page in pages {
            let on = page.id == *tab;
            let size = egui::vec2(ui.available_width(), 33.0);
            let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, page.label)
            });
            if on || r.hovered() {
                let fill = if on {
                    p.raised
                } else {
                    theme::mix(p.panel, p.raised, 0.6)
                };
                ui.painter().rect_filled(rect, 8.0, fill);
            }
            let ink = if on { p.accent } else { p.dim };
            let at = egui::pos2(rect.left() + 18.0, rect.center().y);
            icons::paint(ui.painter(), page.icon, at, 17.0, ink);
            let (family, ink) = if on {
                (FontFamily::Name("bold".into()), p.strong)
            } else {
                (FontFamily::Proportional, p.text)
            };
            ui.painter().text(
                egui::pos2(rect.left() + 36.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                page.label,
                FontId::new(13.5, family),
                ink,
            );
            if r.clicked() {
                *tab = page.id;
            }
        }
    }
}

fn save_bar(ui: &mut egui::Ui, rect: egui::Rect, footer: Option<(bool, bool)>) -> Foot {
    let p = pal();
    let corner = egui::CornerRadius {
        se: 14,
        ..egui::CornerRadius::ZERO
    };
    ui.painter().rect_filled(rect, corner, p.panel);
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(26.0, 0.0)))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let mut foot = Foot::None;
    let ready = footer.is_some_and(|f| f.1);
    if accent(&mut ui, tr("Enregistrer"), ready).clicked() {
        foot = Foot::Save;
    }
    if tinted(
        &mut ui,
        true,
        Color32::TRANSPARENT,
        egui::Button::new(tr("Annuler")),
    )
    .clicked()
    {
        foot = Foot::Cancel;
    }
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.label(RichText::new(tr("Modifications non enregistrées")).color(p.dim));
    });
    foot
}

pub fn accent(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(label).color(Color32::WHITE));
    tinted(ui, enabled, pal().accent, b)
}

/// Texte d'explication, discret.
pub fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(pal().dim).size(12.5)).wrap());
}

/// Des lignes qui vont ensemble, dans un même cadre.
pub fn group<R>(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = pal();
    if !title.is_empty() {
        ui.add_space(8.0);
        ui.label(bold(title, 13.5));
    }
    egui::Frame::new()
        .fill(theme::mix(p.chat, p.raised, 0.55))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui)
        })
        .inner
}

/// Une ligne : libellé et explication à gauche, commande à droite, dans une
/// place de `room` points.
pub fn row<R>(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    room: f32,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    row_from(ui, "", Color32::TRANSPARENT, label, hint, room, control)
}

/// Comme [`row`], avec une icône devant.
pub fn row_from<R>(
    ui: &mut egui::Ui,
    icon: &str,
    tint: Color32,
    label: &str,
    hint: &str,
    room: f32,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let p = pal();
    let width = ui.available_width();
    let lead = if icon.is_empty() { 0.0 } else { 30.0 };
    let wrap = (width - room - lead - 14.0).max(80.0);
    let ink = if ui.is_enabled() { p.text } else { p.dim };
    let lay = |text: &str, size: f32, color: Color32| {
        let font = FontId::proportional(size);
        ui.painter().layout(text.to_string(), font, color, wrap)
    };
    let title = emoji::layout(ui, label, FontId::proportional(14.0), ink, wrap);
    let sub = (!hint.is_empty()).then(|| lay(hint, 12.0, p.dim));
    let high = title.galley.size().y;
    let text = high + sub.as_ref().map_or(0.0, |s| s.size().y + 2.0);
    let height = (text + 18.0).max(46.0);
    let first = ui.min_rect().height() < 1.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    if !first {
        let line = egui::Stroke::new(1.0_f32, theme::mix(p.chat, p.line, 0.9));
        ui.painter().hline(rect.x_range(), rect.top(), line);
    }
    if !icon.is_empty() {
        let at = egui::pos2(rect.left() + 9.0, rect.center().y);
        icons::paint(ui.painter(), icon, at, 18.0, tint);
    }
    let at = egui::pos2(rect.left() + lead, rect.center().y - text / 2.0);
    let below = at + egui::vec2(0.0, high + 2.0);
    ui.painter().galley(at, title.galley.clone(), ink);
    title.paint(ui, at);
    if let Some(sub) = sub {
        ui.painter().galley(below, sub, p.dim);
    }
    let place = rect.with_min_x(rect.right() - room);
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("ligne", label))
            .max_rect(place)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    ui.spacing_mut().item_spacing.x = 6.0;
    // Tout ce qui tient dans une ligne a la hauteur d'un bouton : rien ne se décale.
    ui.spacing_mut().interact_size.y = 29.0;
    control(&mut ui)
}

/// Un interrupteur. Toute la ligne qui le porte répond au clic : voir [`toggle`].
pub fn switch(ui: &mut egui::Ui, on: bool) {
    let p = pal();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(38.0, 21.0), egui::Sense::hover());
    let id = ui.id().with("interrupteur");
    let t = ui.ctx().animate_bool_responsive(id, on);
    let off = theme::mix(p.raised, p.strong, 0.18);
    let mut fill = theme::mix(off, p.accent, t);
    if !ui.is_enabled() {
        fill = theme::mix(fill, p.chat, 0.55);
    }
    ui.painter().rect_filled(rect, 11.0, fill);
    let x = egui::lerp(rect.left() + 10.5..=rect.right() - 10.5, t);
    let knob = if ui.is_enabled() {
        Color32::WHITE
    } else {
        theme::mix(Color32::WHITE, p.chat, 0.5)
    };
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 7.5, knob);
}

/// Une ligne à interrupteur. Renvoie vrai si elle vient de changer.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, label: &str, hint: &str) -> bool {
    toggle_from(ui, "", Color32::TRANSPARENT, on, label, hint)
}

pub fn toggle_from(
    ui: &mut egui::Ui,
    icon: &str,
    tint: Color32,
    on: &mut bool,
    label: &str,
    hint: &str,
) -> bool {
    let top = ui.cursor().top();
    let left = ui.max_rect().x_range();
    row_from(ui, icon, tint, label, hint, 42.0, |ui| switch(ui, *on));
    let rect = egui::Rect::from_x_y_ranges(left, top..=ui.min_rect().bottom());
    let sense = if ui.is_enabled() {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let r = ui.interact(rect, ui.id().with(("bascule", label, hint)), sense);
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label)
    });
    let clicked = r.clicked();
    *on ^= clicked;
    clicked
}

/// Choix entre quelques valeurs, côte à côte.
pub fn segments<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    choices: &[(T, &str)],
) -> bool {
    let p = pal();
    let font = FontId::proportional(13.0);
    let widths: Vec<f32> = choices
        .iter()
        .map(|(_, label)| {
            let text = ui
                .painter()
                .layout_no_wrap(label.to_string(), font.clone(), p.text);
            text.size().x + 22.0
        })
        .collect();
    let size = egui::vec2(widths.iter().sum::<f32>() + 6.0, 30.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, 8.0, p.rail);
    let mut changed = false;
    let mut x = rect.left() + 3.0;
    for (i, ((this, label), w)) in choices.iter().zip(widths).enumerate() {
        let cell = egui::Rect::from_min_size(
            egui::pos2(x, rect.top() + 3.0),
            egui::vec2(w, rect.height() - 6.0),
        );
        x += w;
        let on = *this == *value;
        let r = ui.interact(cell, ui.id().with(("choix", i)), egui::Sense::click());
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, *label)
        });
        if on {
            ui.painter().rect_filled(cell, 6.0, theme::solid(p.accent));
        } else if r.hovered() {
            ui.painter().rect_filled(cell, 6.0, p.raised);
        }
        let ink = if on { Color32::WHITE } else { p.text };
        ui.painter().text(
            cell.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font.clone(),
            ink,
        );
        if r.clicked() && !on {
            *value = this.clone();
            changed = true;
        }
    }
    changed
}

/// Largeur qu'occupent des [`segments`].
pub fn segments_room(ui: &egui::Ui, labels: &[&str]) -> f32 {
    let font = FontId::proportional(13.0);
    let width = |label: &&str| {
        let text = ui
            .painter()
            .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
        text.size().x + 22.0
    };
    labels.iter().map(width).sum::<f32>() + 8.0
}

/// Une ligne de [`segments`].
pub fn pick<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut T,
    choices: &[(T, &str)],
) -> bool {
    let labels: Vec<&str> = choices.iter().map(|c| c.1).collect();
    let room = segments_room(ui, &labels);
    row(ui, label, hint, room, |ui| segments(ui, value, choices))
}

/// Une ligne à curseur.
pub fn slide(ui: &mut egui::Ui, label: &str, hint: &str, slider: egui::Slider<'_>) -> bool {
    row(ui, label, hint, 250.0, |ui| {
        ui.spacing_mut().slider_width = 170.0;
        ui.add(slider).changed()
    })
}

/// Champ de texte ordinaire, à la même hauteur que les autres commandes.
pub fn text<'a>(value: &'a mut String, hint: &str, width: f32) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(value)
        .hint_text(hint.to_string())
        .desired_width(width)
        .margin(egui::vec2(9.0, 6.0))
}

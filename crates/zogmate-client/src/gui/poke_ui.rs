//! Choisir l'animation d'un poke : un aperçu sur la flamme de qui le recevra, et
//! de quoi débloquer celles qui coûtent des Sparks.

use super::form::{self, Btn};
use super::i18n::tr;
use super::look::Stir;
use super::startle::Startle;
use super::theme::{self, pal};
use super::{App, blaze, flame::Mood, look, sparks};
use eframe::egui::{self, Align2, Rect, Sense, pos2, vec2};
use std::time::Instant;
use zogmate_proto::{ClientId, pokes};

const COLUMNS: usize = 3;
const GAP: f32 = 6.0;

/// L'animation choisie dans la boîte, et depuis quand son aperçu se joue.
pub struct Chosen {
    pub style: u8,
    since: Instant,
}

impl Chosen {
    pub fn new(style: u8) -> Self {
        Self {
            style: if usize::from(style) < pokes::STYLES.len() {
                style
            } else {
                0
            },
            since: Instant::now(),
        }
    }
}

impl App {
    /// Le serveur sait-il transmettre une animation ?
    pub(super) fn poke_styles(&self) -> bool {
        self.view.as_ref().is_some_and(|v| v.protocol >= 32)
    }

    /// Renvoie vrai si l'animation choisie est à moi.
    pub(super) fn ui_poke_styles(
        &mut self,
        ui: &mut egui::Ui,
        to: ClientId,
        chosen: &mut Chosen,
    ) -> bool {
        let p = pal();
        let wide = ui.available_width();
        ui.add_space(6.0);
        let (stage, _) = ui.allocate_exact_size(vec2(wide, 116.0), Sense::hover());
        ui.painter().rect_filled(stage, 16.0, p.rail);
        if let Some(v) = &self.view
            && let Some(c) = v.clients.get(&to)
        {
            let startle = Startle::since(chosen.style, chosen.since);
            let stir = Stir::default().startled(startle);
            let voice = startle.map(|_| 0.0);
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(stage));
            inside.set_clip_rect(stage.intersect(ui.clip_rect()));
            let place = (pos2(stage.center().x, stage.bottom() - 38.0), 24.0);
            let face = v.face(&c.identity);
            look::paint_with(&inside, place, &c.nickname, face, Mood::Calm, voice, stir);
        }
        ui.add_space(GAP);
        let coin = self.coin();
        let cell = vec2(
            (wide - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32,
            if wide < 330.0 { 48.0 } else { 44.0 },
        );
        let rows = pokes::STYLES.len().div_ceil(COLUMNS) as f32;
        let size = vec2(wide, rows * (cell.y + GAP) - GAP);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        for (n, (name, ..)) in (0u8..).zip(pokes::STYLES) {
            let (column, row) = (usize::from(n) % COLUMNS, usize::from(n) / COLUMNS);
            let at = vec2(column as f32, row as f32) * (cell + vec2(GAP, GAP));
            let rect = Rect::from_min_size(area.min + at, cell);
            let r = ui.interact(rect, ui.id().with(("animation", n)), Sense::click());
            let (on, label) = (n == chosen.style, tr(name));
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, label)
            });
            let painter = ui.painter();
            painter.rect_filled(rect, 12.0, if on { theme::firm() } else { p.rail });
            if !on {
                blaze::hover(ui, &r, rect, 12.0, p.raised);
            }
            let price = self.poke_price(n);
            let ink = if on { p.strong } else { p.text };
            let middle = rect.center();
            let font = theme::bold_font(13.5);
            let Some(price) = price else {
                painter.text(middle, Align2::CENTER_CENTER, label, font, ink);
                if r.clicked() {
                    *chosen = Chosen::new(n);
                    self.controls.sample_poke(n);
                    self.undo_forget();
                }
                continue;
            };
            painter.text(
                middle - vec2(0.0, 9.0),
                Align2::CENTER_CENTER,
                label,
                font,
                ink,
            );
            let text = painter.layout_no_wrap(price.to_string(), theme::bold_font(12.0), p.dim);
            let left = middle + vec2(-(text.size().x + 18.0) / 2.0, 10.0);
            sparks::paint_coin(ui, &coin, left + vec2(7.0, 0.0), 14.0);
            let at = left + vec2(18.0, -text.size().y / 2.0);
            painter.galley(at, text, p.dim);
            if r.clicked() {
                *chosen = Chosen::new(n);
                self.controls.sample_poke(n);
                self.undo_forget();
            }
        }
        // Toujours là : la boîte ne change pas de taille quand on en essaie une.
        ui.add_space(GAP);
        let price = self.poke_price(chosen.style);
        let balance = self.sparks_balance();
        let hint = match (price, balance) {
            (None, _) => tr("Elle se joue sur sa flamme, et son canal la voit aussi.").into(),
            (Some(_), _) if !sparks::live() => tr("Les Sparks arrivent bientôt.").into(),
            (Some(_), _) if self.settings.sparks_off => {
                tr("Pour en gagner, réactive-les dans Réglages, Sparks.").into()
            }
            (Some(_), None) => tr("Je demande ton solde…").into(),
            _ if self.sparks_veiled() => tr(sparks::VEILED).into(),
            (Some(p), Some(b)) if b < p => tf!("Il t'en manque {}.", p - b),
            (Some(_), Some(b)) => tf!("Tu en as {}.", b),
        };
        let bought = self.undo_item((pokes::FAMILY, chosen.style));
        let sure = bought.as_ref().and_then(|p| self.undo_back(p));
        // Ce qui s'est bien passé prend la place du texte : la boîte reste comme elle est.
        let said = self.sparks.message.as_ref();
        let said = said.filter(|(_, bad)| !bad).map(|(text, _)| text.clone());
        let fine = said.is_some();
        let hint = sure.or(said).unwrap_or(hint);
        let (mut buy, mut undo) = (false, None);
        ui.horizontal(|ui| {
            ui.set_min_height(40.0);
            // Les boutons d'abord : le texte passe à la ligne dans la place qui reste.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(price) = price {
                    let enough = balance.is_some_and(|b| b >= price);
                    let button = Btn::main(tr("Débloquer l'animation")).small();
                    buy = button.enabled(enough && !self.sparks_busy()).show(ui);
                } else if let Some(purchase) = &bought {
                    undo = self.undo_buttons(ui, purchase);
                }
                let rest = egui::Layout::left_to_right(egui::Align::Center);
                ui.with_layout(rest, |ui| form::note(ui, &hint));
            });
        });
        if buy {
            self.buy_poke(chosen.style);
        }
        if let (Some(purchase), Some(undo)) = (bought, undo) {
            self.undo(&purchase, undo);
        }
        if !fine {
            self.ui_sparks_message(ui);
        }
        price.is_none()
    }
}

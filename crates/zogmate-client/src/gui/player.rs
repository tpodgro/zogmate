//! Lecteur vidéo dans le fil de discussion (voir `zogmate_client::video`).

use super::theme::pal;
use crate::i18n::tr;
use eframe::egui::{self, Color32, RichText};
use std::path::Path;
use zogmate_client::video::Player;

pub struct VideoUi {
    pub file_id: String,
    player: Player,
    texture: Option<(u64, egui::TextureHandle)>,
    volume: f32,
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

impl VideoUi {
    pub fn open(
        file_id: &str,
        path: &Path,
        device: Option<String>,
        ctx: &egui::Context,
    ) -> anyhow::Result<Self> {
        let ctx = ctx.clone();
        let player = Player::open(path, device, 1.0, move || ctx.request_repaint())?;
        player.set_playing(true);
        Ok(Self {
            file_id: file_id.to_string(),
            player,
            texture: None,
            volume: 1.0,
        })
    }

    pub fn toggle(&self) {
        self.player.set_playing(!self.player.status().playing);
    }

    /// Dessine le lecteur. Renvoie `true` si l'utilisateur le ferme.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let p = pal();
        if let Some(frame) = self.player.frame()
            && self
                .texture
                .as_ref()
                .is_none_or(|(serial, _)| *serial != frame.serial)
        {
            let image =
                egui::ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.rgba);
            match &mut self.texture {
                Some((serial, tex)) => {
                    tex.set(image, egui::TextureOptions::LINEAR);
                    *serial = frame.serial;
                }
                None => {
                    let tex = ui
                        .ctx()
                        .load_texture("video", image, egui::TextureOptions::LINEAR);
                    self.texture = Some((frame.serial, tex));
                }
            }
        }
        let status = self.player.status();
        let ratio = self
            .texture
            .as_ref()
            .map(|(_, t)| t.size_vec2())
            .filter(|s| s.x > 0.0 && s.y > 0.0)
            .map_or(16.0 / 9.0, |s| s.x / s.y);
        let max = egui::vec2(ui.available_width().min(520.0), 320.0);
        let width = max.x.min(max.y * ratio).max(240.0);
        let size = egui::vec2(width, width / ratio);
        let mut close = false;
        ui.vertical(|ui| {
            ui.set_width(size.x);
            ui.spacing_mut().item_spacing.y = 0.0;
            let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
            let corners = egui::CornerRadius {
                nw: 10,
                ne: 10,
                sw: 0,
                se: 0,
            };
            ui.painter().rect_filled(rect, corners, Color32::BLACK);
            match &self.texture {
                Some((_, tex)) => {
                    egui::Image::new(tex)
                        .corner_radius(corners)
                        .paint_at(ui, rect);
                }
                None => {
                    ui.put(
                        egui::Rect::from_center_size(rect.center(), egui::vec2(24.0, 24.0)),
                        egui::Spinner::new(),
                    );
                }
            }
            if !status.playing && self.texture.is_some() {
                let c = rect.center();
                ui.painter()
                    .circle_filled(c, 26.0, Color32::from_black_alpha(150));
                ui.painter().text(
                    c + egui::vec2(2.0, 0.0),
                    egui::Align2::CENTER_CENTER,
                    if status.ended { "⟲" } else { "▶" },
                    egui::FontId::proportional(22.0),
                    Color32::WHITE,
                );
            }
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.toggle();
            }
            egui::Frame::new()
                .fill(p.raised)
                .corner_radius(egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 10,
                    se: 10,
                })
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let icon = if status.playing { "⏸" } else { "▶" };
                        if ui
                            .add(egui::Button::new(icon).frame(false))
                            .on_hover_text(tr("Lecture / pause"))
                            .clicked()
                        {
                            self.toggle();
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} / {}",
                                clock(status.position),
                                clock(status.duration)
                            ))
                            .size(11.5)
                            .color(p.dim),
                        );
                        // À droite : fermeture et volume ; la barre prend le reste.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new("✖").frame(false))
                                .on_hover_text(tr("Fermer la vidéo"))
                                .clicked()
                            {
                                close = true;
                            }
                            if let Some(v) = bar(ui, 54.0, self.volume, tr("Volume")) {
                                self.volume = v;
                                self.player.set_volume(v);
                            }
                            ui.label(RichText::new("🔊").size(12.0).color(p.dim));
                            let width = (ui.available_width() - 4.0).max(40.0);
                            let at = (status.position / status.duration.max(0.1)) as f32;
                            if let Some(v) = bar(ui, width, at, "") {
                                self.player.seek(v as f64 * status.duration);
                            }
                        });
                    });
                });
        });
        close
    }
}

/// Barre de progression cliquable et glissable. Renvoie la nouvelle valeur
/// (de 0 à 1) quand l'utilisateur la change.
pub(super) fn bar(ui: &mut egui::Ui, width: f32, value: f32, tip: &str) -> Option<f32> {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 16.0), egui::Sense::click_and_drag());
    let r = if tip.is_empty() {
        r
    } else {
        r.on_hover_text(tip)
    };
    let active = r.hovered() || r.dragged();
    let rail = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(width, if active { 6.0 } else { 4.0 }),
    );
    let value = value.clamp(0.0, 1.0);
    let mut done = rail;
    done.set_width(width * value);
    ui.painter()
        .rect_filled(rail, 3.0, p.dim.gamma_multiply(0.35));
    ui.painter().rect_filled(done, 3.0, p.accent);
    if active {
        ui.painter().circle_filled(
            egui::pos2(done.right(), rail.center().y),
            6.0,
            Color32::WHITE,
        );
    }
    let pos = r.interact_pointer_pos()?;
    (r.clicked() || r.dragged()).then(|| ((pos.x - rect.left()) / width).clamp(0.0, 1.0))
}

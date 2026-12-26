//! Lecteur de vidéos et de sons dans le fil de discussion (voir
//! `zogmate_client::video`).

use super::icons;
use super::theme::{bold, pal};
use crate::i18n::tr;
use eframe::egui::{self, Color32, RichText};
use std::path::Path;
use zogmate_client::video::{Player, Status};
use zogmate_proto::FileInfo;

pub struct VideoUi {
    pub file_id: String,
    player: Player,
    texture: Option<(u64, egui::TextureHandle)>,
    volume: f32,
    /// Nom d'un son : pas d'image, seulement les commandes.
    title: Option<String>,
}

/// Ce que la personne demande au lecteur.
#[derive(Default)]
pub struct Asked {
    pub close: bool,
    pub save: bool,
    /// Volume choisi, à garder pour la suite.
    pub volume: Option<f32>,
}

pub(super) fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// L'oreille juge le niveau par paliers : sans cette courbe, presque tout se
/// jouerait dans les premiers pour cent du curseur.
pub(super) fn gain(volume: f32) -> f32 {
    volume * volume
}

/// Envoie la dernière image du lecteur à la carte graphique, si elle est nouvelle.
pub(super) fn upload(
    ctx: &egui::Context,
    player: &Player,
    texture: &mut Option<(u64, egui::TextureHandle)>,
) {
    let Some(frame) = player.frame() else { return };
    if texture.as_ref().is_some_and(|(s, _)| *s == frame.serial) {
        return;
    }
    let size = [frame.width, frame.height];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &frame.rgba);
    let look = egui::TextureOptions::LINEAR;
    match texture {
        Some((serial, tex)) => {
            tex.set(image, look);
            *serial = frame.serial;
        }
        None => *texture = Some((frame.serial, ctx.load_texture("video", image, look))),
    }
}

impl VideoUi {
    pub fn open(
        file: &FileInfo,
        path: &Path,
        device: Option<String>,
        volume: f32,
        ctx: &egui::Context,
    ) -> anyhow::Result<Self> {
        let ctx = ctx.clone();
        let wake = move || ctx.request_repaint();
        let audio = file.mime.starts_with("audio/");
        let player = if audio {
            Player::open_audio(path, device, gain(volume), wake)?
        } else {
            Player::open(path, device, gain(volume), wake)?
        };
        player.set_playing(true);
        Ok(Self {
            file_id: file.id.clone(),
            player,
            texture: None,
            volume,
            title: audio.then(|| file.name.clone()),
        })
    }

    pub fn toggle(&self) {
        self.player.set_playing(!self.player.status().playing);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Asked {
        upload(ui.ctx(), &self.player, &mut self.texture);
        let status = self.player.status();
        let ratio = self
            .texture
            .as_ref()
            .map(|(_, t)| t.size_vec2())
            .filter(|s| s.x > 0.0 && s.y > 0.0)
            .map_or(16.0 / 9.0, |s| s.x / s.y);
        let max = egui::vec2(ui.available_width().min(520.0), 320.0);
        // Assez large pour toutes les commandes, même pour une vidéo debout.
        let width = max.x.min((max.y * ratio).max(420.0));
        let size = egui::vec2(width, (width / ratio).min(max.y));
        let mut asked = Asked::default();
        ui.vertical(|ui| {
            ui.set_width(size.x);
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.title.is_none() {
                self.picture(ui, size, &status);
            }
            self.controls(ui, &status, &mut asked);
        });
        asked
    }

    fn picture(&self, ui: &mut egui::Ui, size: egui::Vec2, status: &Status) {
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
                let s = tex.size_vec2();
                let shown = s * (rect.width() / s.x).min(rect.height() / s.y);
                let whole = (shown.x - rect.width()).abs() < 1.0;
                egui::Image::new(tex)
                    .corner_radius(if whole { corners } else { Default::default() })
                    .paint_at(ui, egui::Rect::from_center_size(rect.center(), shown));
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
            let icon = if status.ended {
                icons::REFRESH
            } else {
                icons::PLAY
            };
            icons::paint(ui.painter(), icon, c, 32.0, Color32::WHITE);
        }
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.toggle();
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, status: &Status, asked: &mut Asked) {
        let p = pal();
        let top = if self.title.is_some() { 10 } else { 0 };
        let frame = egui::Frame::new()
            .fill(p.raised)
            .corner_radius(egui::CornerRadius {
                nw: top,
                ne: top,
                sw: 10,
                se: 10,
            })
            .inner_margin(egui::Margin::symmetric(8, 5));
        frame.show(ui, |ui| {
            if let Some(title) = &self.title {
                ui.horizontal(|ui| {
                    ui.label(icons::text_sized(icons::MUSIC, "", 15.0, Some(p.accent)));
                    ui.add(egui::Label::new(bold(title.as_str(), 13.5)).truncate());
                });
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (icon, tip) = if status.playing {
                    (icons::PAUSE, tr("Mettre en pause"))
                } else {
                    (icons::PLAY, tr("Lire"))
                };
                if icons::button(ui, icon, tip).clicked() {
                    self.toggle();
                }
                let time = format!("{} / {}", clock(status.position), clock(status.duration));
                ui.label(RichText::new(time).size(13.0).color(p.dim));
                // À droite : fermer, télécharger, volume ; la barre prend le reste.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, icons::CLOSE, tr("Fermer le lecteur")).clicked() {
                        asked.close = true;
                    }
                    if icons::button(ui, icons::DOWNLOAD, tr("Télécharger")).clicked() {
                        asked.save = true;
                    }
                    if let Some(v) = volume(ui, 90.0, self.volume, 1.0) {
                        self.volume = v;
                        self.player.set_volume(gain(v));
                        asked.volume = Some(v);
                    }
                    ui.label(icons::text_sized(icons::VOLUME, "", 13.0, Some(p.dim)));
                    let width = (ui.available_width() - 4.0).max(40.0);
                    let at = (status.position / status.duration.max(0.1)) as f32;
                    if let Some(v) = bar(ui, width, at, 0.0, "") {
                        self.player.seek(v as f64 * status.duration);
                    }
                });
            });
        });
    }
}

/// Curseur de volume et son pourcentage, que l'on peut aussi écrire. À poser
/// dans une ligne remplie de droite à gauche. `max` : 1.0 pour 100 %.
pub(super) fn volume(ui: &mut egui::Ui, width: f32, value: f32, max: f32) -> Option<f32> {
    let mut new = None;
    let mut percent = (value * 100.0).round();
    ui.scope(|ui| {
        ui.style_mut().override_font_id = Some(egui::FontId::proportional(13.0));
        ui.spacing_mut().interact_size = egui::vec2(46.0, 20.0);
        let tip = tr("Volume : clique pour écrire un nombre, ou fais glisser");
        let number = egui::DragValue::new(&mut percent)
            .range(0.0..=max * 100.0)
            .speed(0.4)
            .fixed_decimals(0)
            .suffix(" %");
        if ui.add(number).on_hover_text(tip).changed() {
            new = Some(percent / 100.0);
        }
    });
    let tip = tr("Volume : glisse, ou tourne la molette pour avancer de 1 %");
    if let Some(v) = bar(ui, width, value / max, 0.01 / max, tip) {
        new = Some((v * max * 100.0).round() / 100.0);
    }
    new.filter(|v| (v - value).abs() > 0.001)
}

/// Barre de progression cliquable et glissable. Renvoie la nouvelle valeur
/// (de 0 à 1) quand l'utilisateur la change. `step` : ce que vaut un cran de
/// la molette (0 : elle fait défiler la page, comme ailleurs).
fn bar(ui: &mut egui::Ui, width: f32, value: f32, step: f32, tip: &str) -> Option<f32> {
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
    if step > 0.0 && r.hovered() {
        let turned = ui.input_mut(|i| {
            i.smooth_scroll_delta = egui::Vec2::ZERO;
            let wheel = |e: &egui::Event| match e {
                egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 => delta.y.signum(),
                _ => 0.0,
            };
            i.events.iter().map(wheel).sum::<f32>()
        });
        if turned != 0.0 {
            return Some((value + turned * step).clamp(0.0, 1.0));
        }
    }
    let pos = r.interact_pointer_pos()?;
    (r.clicked() || r.dragged()).then(|| ((pos.x - rect.left()) / width).clamp(0.0, 1.0))
}

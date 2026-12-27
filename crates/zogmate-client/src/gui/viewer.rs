//! Une image du tchat en grand, par-dessus l'application : molette pour
//! zoomer, glisser pour se déplacer, clic droit pour l'enregistrer.

use super::i18n::tr;
use super::pictures::{self, Picture};
use super::{App, FileAct, emoji, fmt_size, icons};
use eframe::egui::{self, Color32};
use zogmate_proto::FileInfo;

pub struct Viewer {
    pub file: FileInfo,
    picture: Picture,
    look: Zoom,
}

/// Une image agrandie et déplacée à la souris.
#[derive(Clone, Copy)]
pub(super) struct Zoom {
    /// 1 : l'image entière est visible.
    pub zoom: f32,
    /// Décalage du centre de l'image, en points.
    pub pan: egui::Vec2,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
        }
    }
}

const MAX_ZOOM: f32 = 12.0;

impl Zoom {
    /// Molette ou pincement. `mouse` : position depuis le centre de la zone.
    pub fn wheel(&mut self, ui: &egui::Ui, mouse: egui::Vec2) {
        let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = pinch * (wheel * 0.004).exp();
        if factor != 1.0 {
            self.zoom_at(self.zoom * factor, mouse);
        }
    }

    /// Change le zoom sans que le point sous la souris ne bouge.
    fn zoom_at(&mut self, zoom: f32, at: egui::Vec2) {
        let zoom = zoom.clamp(1.0, MAX_ZOOM);
        self.pan = at - (at - self.pan) * (zoom / self.zoom);
        self.zoom = zoom;
    }

    /// Garde toujours un bout de l'image à l'écran.
    pub fn hold(&mut self, image: egui::Vec2, room: egui::Vec2) {
        let max = ((image - room) / 2.0).max(egui::Vec2::ZERO);
        self.pan = self.pan.clamp(-max, max);
    }
}

/// Menu du clic droit sur une image.
pub(super) fn menu(ui: &mut egui::Ui, f: &FileInfo) -> Option<FileAct> {
    let mut act = None;
    if icons::item(ui, icons::DOWNLOAD, tr("Enregistrer l'image")).clicked() {
        act = Some(FileAct::Save);
    }
    if icons::item(ui, icons::COPY, tr("Copier l'image")).clicked() {
        act = Some(FileAct::Copy);
    }
    if f.mime == "image/gif" && icons::item(ui, icons::STAR, tr("Ajouter à mes GIF")).clicked() {
        act = Some(FileAct::KeepGif);
    }
    if icons::item(ui, icons::OPEN, tr("Ouvrir avec l'ordinateur")).clicked() {
        act = Some(FileAct::System);
    }
    if act.is_some() {
        ui.close();
    }
    act
}

impl App {
    pub(super) fn view_image(&mut self, file: &FileInfo) {
        match self.copy_of(file).and_then(Picture::large) {
            Some(picture) => {
                self.chat.viewer = Some(Viewer {
                    file: file.clone(),
                    picture,
                    look: Zoom::default(),
                });
            }
            None => self.open_file(file),
        }
    }

    pub(super) fn copy_image(&mut self, file: &FileInfo) {
        let whole = self.copy_of(file);
        let copied = whole
            .and_then(|s| pictures::reduced(&s, u32::MAX))
            .and_then(|img| {
                let img = img.into_rgba8();
                let data = arboard::ImageData {
                    width: img.width() as usize,
                    height: img.height() as usize,
                    bytes: img.into_raw().into(),
                };
                arboard::Clipboard::new().ok()?.set_image(data).ok()
            });
        match copied {
            Some(()) => self.toast(tr("Image copiée."), false),
            None => self.toast(tr("Impossible de copier cette image."), true),
        }
    }

    pub(super) fn ui_viewer(&mut self, ctx: &egui::Context) {
        const BAR: f32 = 52.0;
        let Some(mut viewer) = self.chat.viewer.take() else {
            return;
        };
        let mut act = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("image-agrandie"))
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_black_alpha(222))
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                let (_, back) =
                    ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
                let mut room = screen.shrink2(egui::vec2(28.0, 24.0));
                room.min.y = screen.top() + BAR;
                let size = viewer.picture.size;
                // Une petite image n'est pas étirée au point d'être floue.
                let fit = (room.width() / size.x).min(room.height() / size.y);
                let scale = fit.min(2.0);
                let mouse = back.hover_pos().map(|m| m - room.center());
                let look = &mut viewer.look;
                if let Some(at) = mouse {
                    look.wheel(ui, at);
                }
                if back.dragged_by(egui::PointerButton::Primary) {
                    look.pan += back.drag_delta();
                }
                let shown = size * scale * look.zoom;
                look.hold(shown, room.size());
                let rect = egui::Rect::from_center_size(room.center() + look.pan, shown);
                let on_image = |at: Option<egui::Pos2>| at.is_some_and(|at| rect.contains(at));
                if back.double_clicked() && on_image(back.interact_pointer_pos()) {
                    let zoom = if look.zoom > 1.0 { 1.0 } else { 2.5 };
                    look.zoom_at(zoom, mouse.unwrap_or_default());
                } else if back.clicked() && !on_image(back.interact_pointer_pos()) {
                    close = true;
                }
                if !viewer.picture.paint(ui, rect, 0) {
                    let spot = egui::Rect::from_center_size(room.center(), egui::Vec2::splat(32.0));
                    super::look::waiting_at(ui, spot.expand(8.0));
                }
                if on_image(back.hover_pos()) {
                    ui.ctx().set_cursor_icon(if back.dragged() {
                        egui::CursorIcon::Grabbing
                    } else if viewer.look.zoom > 1.0 {
                        egui::CursorIcon::Grab
                    } else {
                        egui::CursorIcon::ZoomIn
                    });
                }
                back.context_menu(|ui| {
                    if let Some(a) = menu(ui, &viewer.file) {
                        act = Some(a);
                    }
                });

                // Barre du haut : son nom, et les mêmes actions.
                let bar = egui::Rect::from_min_size(screen.min, egui::vec2(screen.width(), BAR));
                ui.painter()
                    .rect_filled(bar, 0.0, Color32::from_black_alpha(120));
                let mut bar_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(bar.shrink2(egui::vec2(16.0, 8.0)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                let ui = &mut bar_ui;
                let mut button = |icon, tip| {
                    icons::button_with(ui, icon, tip, 34.0, Some(Color32::WHITE), false).clicked()
                };
                close |= button(icons::CLOSE, tr("Fermer (Échap)"));
                if button(icons::OPEN, tr("Ouvrir avec l'ordinateur")) {
                    act = Some(FileAct::System);
                }
                if button(icons::COPY, tr("Copier l'image")) {
                    act = Some(FileAct::Copy);
                }
                if button(icons::DOWNLOAD, tr("Enregistrer l'image")) {
                    act = Some(FileAct::Save);
                }
                let text = format!(
                    "{}  ·  {} × {}  ·  {}",
                    viewer.file.name,
                    size.x,
                    size.y,
                    if viewer.picture.reduced {
                        tr("copie réduite").to_string()
                    } else {
                        fmt_size(viewer.file.size)
                    }
                );
                let left = bar.left_center() + egui::vec2(18.0, 0.0);
                let font = egui::FontId::proportional(13.5);
                emoji::paint_line(ui, left, &text, font, Color32::WHITE, bar.width() - 200.0);
            });
        close |= modal.should_close();
        let file = viewer.file.clone();
        if !close {
            self.chat.viewer = Some(viewer);
        }
        match act {
            Some(FileAct::Save) => self.save_file(&file),
            Some(FileAct::Copy) => self.copy_image(&file),
            Some(FileAct::KeepGif) => self.keep_gif(&file),
            Some(FileAct::System) => self.open_file(&file),
            _ => {}
        }
    }
}

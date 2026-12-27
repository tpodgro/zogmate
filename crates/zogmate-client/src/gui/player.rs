//! Lecteur de vidéos et de sons dans le fil de discussion (voir
//! `zogmate_client::video`).

use super::theme::{bold, pal};
use super::{App, icons};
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

/// Où se montre le lecteur : ses boutons en dépendent.
#[derive(Clone, Copy, PartialEq)]
pub enum Place {
    /// Dans le fil de discussion.
    Chat,
    /// Dans une fenêtre qui se ferme elle-même.
    Dialog,
    /// Par-dessus l'application ; `full` : sur tout l'écran.
    Big { full: bool },
}

/// Ce que la personne demande au lecteur.
#[derive(Default)]
pub struct Asked {
    pub close: bool,
    pub save: bool,
    /// Voir la vidéo en grand.
    pub big: bool,
    /// Passer en plein écran, ou en sortir.
    pub full: bool,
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

    /// Avance ou recule de quelques secondes.
    fn skip(&self, seconds: f64) {
        let s = self.player.status();
        self.player
            .seek((s.position + seconds).clamp(0.0, s.duration));
    }

    /// Largeur de l'image pour une hauteur de 1.
    fn ratio(&self) -> f32 {
        self.texture
            .as_ref()
            .map(|(_, t)| t.size_vec2())
            .filter(|s| s.x > 0.0 && s.y > 0.0)
            .map_or(16.0 / 9.0, |s| s.x / s.y)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, place: Place) -> Asked {
        upload(ui.ctx(), &self.player, &mut self.texture);
        let status = self.player.status();
        let ratio = self.ratio();
        let max = egui::vec2(ui.available_width().min(520.0), 320.0);
        // Assez large pour toutes les commandes, même pour une vidéo debout.
        let width = max.x.min((max.y * ratio).max(420.0));
        let size = egui::vec2(width, (width / ratio).min(max.y));
        let mut asked = Asked::default();
        ui.vertical(|ui| {
            ui.set_width(size.x);
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.title.is_none() {
                let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
                let corners = egui::CornerRadius {
                    nw: 10,
                    ne: 10,
                    sw: 0,
                    se: 0,
                };
                let twice = self.picture(ui, rect, r, corners, &status);
                asked.big = twice && place == Place::Chat;
            }
            self.controls(ui, &status, place, &mut asked);
        });
        asked
    }

    /// La vidéo aussi grande que possible dans `screen`. Sur tout l'écran, les
    /// commandes se posent sur l'image et s'effacent quand la souris ne bouge plus.
    pub fn ui_big(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        file: &FileInfo,
        full: bool,
    ) -> Asked {
        const TOP: f32 = 52.0;
        const BOTTOM: f32 = 64.0;
        upload(ui.ctx(), &self.player, &mut self.texture);
        let mut asked = Asked::default();
        let back = ui.allocate_rect(screen, egui::Sense::click());
        let mut room = screen;
        if !full {
            room = room.shrink2(egui::vec2(24.0, 0.0));
            room.min.y += TOP + 8.0;
            room.max.y -= BOTTOM + 8.0;
        }
        let ratio = self.ratio();
        let width = room.width().min(room.height() * ratio).max(1.0);
        let shown = egui::Rect::from_center_size(room.center(), egui::vec2(width, width / ratio));
        let r = ui.interact(shown, back.id.with("image"), egui::Sense::click());
        // Cliquer à côté de la vidéo la referme.
        asked.close = !full && back.clicked();
        let status = self.player.status();
        asked.full = self.picture(ui, shown, r, Default::default(), &status);

        ui.input_mut(|i| {
            let mut pressed = |key| i.consume_key(egui::Modifiers::NONE, key);
            if pressed(egui::Key::Space) {
                self.toggle();
            }
            if pressed(egui::Key::ArrowLeft) {
                self.skip(-5.0);
            }
            if pressed(egui::Key::ArrowRight) {
                self.skip(5.0);
            }
        });

        let top = egui::Rect::from_min_size(screen.min, egui::vec2(screen.width(), TOP));
        let mut bar = egui::Rect::from_center_size(
            screen.center_bottom() - egui::vec2(0.0, BOTTOM / 2.0),
            egui::vec2((screen.width() - 32.0).min(900.0), 40.0),
        );
        // La barre suit la vidéo tant qu'il reste de la place pour ses commandes.
        if !full {
            bar.set_width(shown.width().clamp(420.0_f32.min(bar.width()), bar.width()));
            bar.set_center(egui::pos2(
                screen.center().x,
                screen.bottom() - BOTTOM / 2.0,
            ));
        }
        let (idle, mouse, held) = ui.input(|i| {
            let p = &i.pointer;
            (p.time_since_last_movement(), p.latest_pos(), p.any_down())
        });
        let near = mouse.is_some_and(|m| top.contains(m) || bar.expand(12.0).contains(m));
        if full && status.playing && idle > 2.5 && !near && !held {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            return asked;
        }

        ui.painter()
            .rect_filled(top, 0.0, Color32::from_black_alpha(120));
        let mut line = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(top.shrink2(egui::vec2(16.0, 8.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let tip = tr("Fermer (Échap)");
        let white = Some(Color32::WHITE);
        asked.close |=
            icons::button_with(&mut line, icons::CLOSE, tip, 34.0, white, false).clicked();
        let text = format!("{}  ·  {}", file.name, super::fmt_size(file.size));
        let left = top.left_center() + egui::vec2(18.0, 0.0);
        let font = egui::FontId::proportional(13.5);
        super::emoji::paint_line(ui, left, &text, font, Color32::WHITE, top.width() - 90.0);

        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(bar));
        self.controls(&mut inside, &status, Place::Big { full }, &mut asked);
        asked
    }

    /// Dessine l'image dans `rect`. Un clic lit ou met en pause ; renvoie vrai
    /// pour un double clic, qui laisse la lecture comme elle était.
    fn picture(
        &self,
        ui: &egui::Ui,
        rect: egui::Rect,
        r: egui::Response,
        corners: egui::CornerRadius,
        status: &Status,
    ) -> bool {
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
                let at = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(36.0));
                super::look::waiting_at(ui, at);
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
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.clicked() {
            self.toggle();
        }
        r.double_clicked()
    }

    fn controls(&mut self, ui: &mut egui::Ui, status: &Status, place: Place, asked: &mut Asked) {
        let p = pal();
        // Sans image juste au-dessus, la barre est arrondie de partout.
        let alone = self.title.is_some() || matches!(place, Place::Big { .. });
        let top = if alone { 10 } else { 0 };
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
            // Tchat étroit : l'avancement et le volume passent sur leur propre ligne.
            let narrow = ui.available_width() < 340.0;
            if narrow {
                let line = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 20.0), line, |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    self.progress(ui, status, 0.0, asked);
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
                    if let Place::Big { full } = place {
                        let (icon, tip) = if full {
                            (icons::FULLSCREEN_EXIT, tr("Quitter le plein écran (Échap)"))
                        } else {
                            (icons::FULLSCREEN, tr("Plein écran"))
                        };
                        asked.full |= icons::button(ui, icon, tip).clicked();
                    } else if icons::button(ui, icons::CLOSE, tr("Fermer le lecteur")).clicked() {
                        asked.close = true;
                    }
                    if place == Place::Chat && self.title.is_none() {
                        let tip = tr("Regarder en grand");
                        asked.big |= icons::button(ui, icons::FULLSCREEN, tip).clicked();
                    }
                    if icons::button(ui, icons::DOWNLOAD, tr("Télécharger")).clicked() {
                        asked.save = true;
                    }
                    if !narrow {
                        self.progress(ui, status, 90.0, asked);
                    }
                });
            });
        });
    }

    /// Le volume, puis la barre d'avancement dans la place qui reste, de droite à
    /// gauche. `slider` : largeur du curseur de volume (0 : le nombre seul).
    fn progress(&mut self, ui: &mut egui::Ui, status: &Status, slider: f32, asked: &mut Asked) {
        if let Some(v) = volume(ui, slider, self.volume, 1.0) {
            self.volume = v;
            self.player.set_volume(gain(v));
            asked.volume = Some(v);
        }
        ui.label(icons::text_sized(icons::VOLUME, "", 13.0, Some(pal().dim)));
        let width = (ui.available_width() - 4.0).max(40.0);
        let at = (status.position / status.duration.max(0.1)) as f32;
        if let Some(v) = bar(ui, width, at, 0.0, "") {
            self.player.seek(v as f64 * status.duration);
        }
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
    if width <= 0.0 {
        return new.filter(|v| (v - value).abs() > 0.001);
    }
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

impl App {
    /// La vidéo du tchat en grand, par-dessus l'application.
    pub(super) fn ui_video_big(&mut self, ctx: &egui::Context) {
        let shown = self
            .chat
            .big
            .as_ref()
            .filter(|f| self.video.as_ref().is_some_and(|v| v.file_id == f.id))
            .cloned();
        let (Some(file), Some(video)) = (shown, &mut self.video) else {
            // Fermée, ou son message vient de disparaître.
            self.set_video_full(ctx, false);
            return;
        };
        let full = self.chat.big_full;
        // Échap quitte d'abord le plein écran, puis la vue en grand.
        let leave =
            full && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let shade = if full { 255 } else { 222 };
        let modal = egui::Modal::new(egui::Id::new("video-agrandie"))
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_black_alpha(shade))
            .show(ctx, |ui| video.ui_big(ui, ctx.screen_rect(), &file, full));
        let close = modal.should_close() || modal.inner.close;
        let asked = modal.inner;
        if let Some(v) = asked.volume {
            self.settings.media_volume = v;
            self.unsaved = Some(std::time::Instant::now());
        }
        if close {
            // Elle continue dans le fil, là où elle en est.
            self.chat.big = None;
            self.set_video_full(ctx, false);
        } else if asked.full || leave {
            self.set_video_full(ctx, !full);
        }
        if asked.save {
            self.save_file(&file);
        }
    }

    fn set_video_full(&mut self, ctx: &egui::Context, on: bool) {
        if self.chat.big_full == on {
            return;
        }
        self.chat.big_full = on;
        // Le lobby ou un partage déjà en plein écran le reste.
        let full = on || self.whole || self.stage.is_full();
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(full));
    }
}

//! Régler l'image de sa webcam, en la voyant : couleurs, cadrage, arrière-plan.
//! La webcam ne s'allume que pendant ce réglage, ou pendant un partage.

use super::form::{self, Btn};
use super::i18n::{te, tr};
use super::theme::pal;
use super::{App, icons};
use eframe::egui::{self, Color32};
use std::sync::Arc;
use std::time::Duration;
use zogmate_client::access::What;
use zogmate_client::camera::effects::{self, Behind, Filter, Look, Shape};
use zogmate_client::camera::{self, Feed};

/// Largeur de l'image montrée : inutile d'en envoyer plus à la carte graphique.
const SEEN: usize = 560;

pub struct Studio {
    feed: Result<Arc<Feed>, String>,
    seen: u64,
    texture: Option<egui::TextureHandle>,
    /// L'image choisie n'a pas pu être lue.
    unread: bool,
}

impl App {
    pub(super) fn open_studio(&mut self, id: u64) {
        self.stage.studio = Some(Studio {
            feed: camera::open(id).map_err(|e| format!("{e:#}")),
            seen: 0,
            texture: None,
            unread: false,
        });
    }

    /// La webcam que je partage, jointe ou seule.
    pub(super) fn shared_camera(&self) -> Option<u64> {
        let sharing = self.stage.sharing.as_ref()?;
        match sharing.source {
            zogmate_client::screen::Source::Camera(id) => Some(id),
            _ => sharing.camera.map(|c| c.id),
        }
    }

    pub(super) fn ui_studio(&mut self, ctx: &egui::Context) {
        let Some(mut studio) = self.stage.studio.take() else {
            return;
        };
        if self.view.is_none() {
            return;
        }
        studio.refresh(ctx);
        let before = self.settings.camera_look.clone();
        let mut look = before.clone();
        let mut done = false;
        let title = tr("L'image de ta webcam");
        let open = form::dialog(ctx, "studio-webcam", 660.0, title, "", |ui| {
            studio.picture(ui, &mut look);
            form::group(ui, "", |ui| {
                studio.behind(ui, &mut look);
                framing(ui, &mut look);
                colors(ui, &mut look);
            });
            form::ending(ui, |ui| {
                done = Btn::main(tr("C'est bon")).show(ui);
                let changed = look != Look::default();
                if Btn::quiet(tr("Tout remettre à zéro"))
                    .enabled(changed)
                    .show(ui)
                {
                    // L'image choisie reste sous la main.
                    look = Look {
                        picture: look.picture.take(),
                        ..Default::default()
                    };
                }
            });
        });
        if look != before {
            camera::set_look(&look);
            self.settings.camera_look = look;
        }
        if open && !done {
            self.stage.studio = Some(studio);
            return;
        }
        self.settings.save();
        if studio.error().is_some_and(|e| e.contains(camera::REFUSED)) {
            self.consent.card = Some(What::Camera);
        }
    }
}

impl Studio {
    fn error(&self) -> Option<String> {
        match &self.feed {
            Ok(feed) => feed.error(),
            Err(e) => Some(e.clone()),
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let Ok(feed) = &self.feed else { return };
        ctx.request_repaint_after(Duration::from_millis(33));
        let Some((seq, frame)) = feed.latest().filter(|(seq, _)| *seq != self.seen) else {
            return;
        };
        self.seen = seq;
        let (w, h) = (frame.width as usize, frame.height as usize);
        let step = w.div_ceil(SEEN).max(1);
        let (sw, sh) = (w / step, h / step);
        let points = frame.bgra.as_chunks::<4>().0;
        let mut pixels = Vec::with_capacity(sw * sh);
        for y in 0..sh {
            let line = &points[y * step * w..][..w];
            let some = line.iter().step_by(step).take(sw);
            pixels.extend(some.map(|p| Color32::from_rgb(p[2], p[1], p[0])));
        }
        let image = egui::ColorImage::new([sw, sh], pixels);
        let how = egui::TextureOptions::LINEAR;
        match &mut self.texture {
            Some(t) => t.set(image, how),
            None => self.texture = Some(ctx.load_texture("studio-webcam", image, how)),
        }
    }

    /// Ce que verront les autres. Recadrée, l'image se glisse.
    fn picture(&self, ui: &mut egui::Ui, look: &mut Look) {
        let p = pal();
        let most = egui::vec2(ui.available_width(), 270.0);
        let (row, _) = ui.allocate_exact_size(most, egui::Sense::hover());
        ui.painter()
            .rect_filled(row, 14.0, Color32::from_rgb(9, 9, 12));
        if let Some(e) = self.error() {
            let font = egui::FontId::proportional(14.5);
            let galley = ui
                .painter()
                .layout(te(&e), font, Color32::WHITE, row.width() - 60.0);
            let at = row.center() - galley.size() / 2.0;
            ui.painter().galley(at, galley, Color32::WHITE);
            return;
        }
        let Some(tex) = &self.texture else {
            let spot = egui::Rect::from_center_size(row.center(), egui::Vec2::splat(32.0));
            ui.put(spot, egui::Spinner::new());
            return;
        };
        let size = tex.size_vec2();
        let size = size * (most.x / size.x).min(most.y / size.y);
        let image = egui::Rect::from_center_size(row.center(), size);
        egui::Image::new((tex.id(), size))
            .corner_radius(10)
            .paint_at(ui, image);
        if !look.cropped() {
            return;
        }
        let Ok(feed) = &self.feed else { return };
        let (w, h) = feed.size();
        if w < 2 || h < 2 {
            return;
        }
        let id = ui.id().with("cadrer-webcam");
        let r = ui
            .interact(image, id, egui::Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        if r.hovered() && !r.dragged() {
            let corner = image.left_top() + egui::vec2(10.0, 10.0);
            let text = tr("Glisse l'image pour te cadrer");
            let font = egui::FontId::proportional(13.0);
            let galley = ui
                .painter()
                .layout_no_wrap(text.into(), font, Color32::WHITE);
            let back = egui::Rect::from_min_size(corner, galley.size() + egui::vec2(16.0, 8.0));
            ui.painter()
                .rect_filled(back, 10.0, Color32::from_black_alpha(190));
            ui.painter()
                .galley(corner + egui::vec2(8.0, 4.0), galley, Color32::WHITE);
        }
        if r.dragged() {
            ui.painter().rect_stroke(
                image,
                10.0,
                egui::Stroke::new(2.0_f32, p.accent),
                egui::StrokeKind::Inside,
            );
            let (vw, vh) = look.view(w as usize, h as usize);
            // L'image suit la main : le cadre va dans l'autre sens.
            let slide = |part: u32, moved: f32, seen: f32, view: usize, whole: u32| {
                let room = whole as f32 - view as f32;
                if room < 1.0 {
                    return part;
                }
                let more = moved / seen * view as f32 / room * 10_000.0;
                (part as f32 - more).round().clamp(0.0, 10_000.0) as u32
            };
            let d = r.drag_delta();
            look.at.0 = slide(look.at.0, d.x, size.x, vw, w);
            look.at.1 = slide(look.at.1, d.y, size.y, vh, h);
        }
    }

    fn behind(&mut self, ui: &mut egui::Ui, look: &mut Look) {
        let ways = [
            (Behind::Real, tr("Le mien")),
            (Behind::Blurred, tr("Flouté")),
            (Behind::Hidden, tr("Très flouté")),
            (Behind::Picture, tr("Une image")),
        ];
        let hint = match look.behind {
            Behind::Real => "",
            _ => tr("Demande un peu de processeur tant que la webcam filme"),
        };
        let was = look.behind;
        form::pick(ui, tr("Arrière-plan"), hint, &mut look.behind, &ways);
        if look.behind != Behind::Picture {
            self.unread = false;
            return;
        }
        let name = look.picture.as_deref().map(std::path::Path::new);
        let name = name
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy());
        let hint = match name {
            _ if self.unread => tr("Cette image n'a pas pu être lue. Essaie une autre.").into(),
            Some(n) => n.into_owned(),
            None => tr("Choisis une image").to_string(),
        };
        let mut ask = look.picture.is_none() && was != Behind::Picture;
        form::row(ui, tr("Quelle image"), &hint, 130.0, |ui| {
            ask |= Btn::plain(tr("Choisir…"))
                .icon(icons::IMAGE)
                .small()
                .show(ui);
        });
        if ask {
            let chosen = rfd::FileDialog::new()
                .set_title(tr("Choisis une image"))
                .add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file();
            if let Some(path) = chosen {
                let path = path.to_string_lossy().into_owned();
                self.unread = effects::load(&path, 16, 16).is_err();
                if !self.unread {
                    look.picture = Some(path);
                }
            }
            if look.picture.is_none() {
                look.behind = was;
            }
        }
    }
}

fn framing(ui: &mut egui::Ui, look: &mut Look) {
    let shapes = [
        (Shape::Whole, tr("Entière")),
        (Shape::Square, tr("Carrée")),
        (Shape::Tall, tr("Verticale")),
    ];
    form::pick(ui, tr("Forme"), "", &mut look.shape, &shapes);
    let zoom = egui::Slider::new(&mut look.zoom, 100..=300).suffix(" %");
    let hint = tr("Agrandie, l'image se glisse pour te cadrer");
    form::slide(ui, tr("Zoom"), hint, zoom);
}

fn colors(ui: &mut egui::Ui, look: &mut Look) {
    let filters = [
        (Filter::None, tr("Aucun")),
        (Filter::Warm, tr("Chaud")),
        (Filter::Cold, tr("Froid")),
        (Filter::Vivid, tr("Vif")),
        (Filter::Sepia, tr("Sépia")),
        (Filter::Gray, tr("Noir et blanc")),
    ];
    form::pick(ui, tr("Filtre"), "", &mut look.filter, &filters);
    let light = egui::Slider::new(&mut look.light, -50..=50);
    form::slide(ui, tr("Luminosité"), "", light);
    let contrast = egui::Slider::new(&mut look.contrast, -50..=50);
    form::slide(ui, tr("Contraste"), "", contrast);
}

/// La ligne qui ouvre ces réglages. Vrai au clic.
pub(super) fn entry(ui: &mut egui::Ui, look: &Look) -> bool {
    let hint = match look.plain() {
        true => tr("Filtres, cadrage, arrière-plan. Ta webcam s'allume pour te montrer"),
        false => tr("Réglée à ton goût"),
    };
    form::row(ui, tr("Son image"), hint, 110.0, |ui| {
        Btn::plain(tr("Régler")).icon(icons::TUNE).small().show(ui)
    })
}

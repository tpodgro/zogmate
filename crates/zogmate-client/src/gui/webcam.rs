//! Régler l'image de sa webcam, en la voyant : couleurs, cadrage, arrière-plan.
//! La webcam ne s'allume que pendant ce réglage, pendant qu'on la choisit, ou
//! pendant un partage.

use super::form::{self, Btn};
use super::i18n::{te, tr};
use super::theme::pal;
use super::{App, icons, lobby};
use eframe::egui::{self, Color32};
use std::sync::Arc;
use std::time::{Duration, Instant};
use zogmate_client::access::What;
use zogmate_client::camera::effects::{Behind, Filter, Look, Moment, Shape};
use zogmate_client::camera::{self, Feed};

/// Largeur de l'image montrée : inutile d'en envoyer plus à la carte graphique.
const SEEN: usize = 560;

/// Passé ce délai sans image, on le dit.
const SLOW: Duration = Duration::from_secs(10);

/// Ce que filme une webcam, vu par moi seul. Elle s'éteint avec cette valeur.
pub struct Studio {
    pub(super) id: u64,
    since: Instant,
    feed: Result<Arc<Feed>, String>,
    seen: u64,
    texture: Option<egui::TextureHandle>,
}

impl App {
    pub(super) fn open_studio(&mut self, id: u64) {
        self.stage.studio = Some(Studio::open(id));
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
        let minis = self.lobby.minis.get_or_insert_with(|| lobby::minis(ctx));
        let title = tr("L'image de ta webcam");
        let open = form::dialog(ctx, "studio-webcam", 660.0, title, "", |ui| {
            studio.picture(ui, &mut look);
            // L'image reste en vue quand les réglages défilent.
            let room = (ctx.screen_rect().height() - 190.0 - 80.0 - studio.tall(ctx)).max(150.0);
            egui::ScrollArea::vertical()
                .max_height(room)
                .min_scrolled_height(room)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    form::group(ui, "", |ui| {
                        behind(ui, &mut look, minis);
                        framing(ui, &mut look);
                        colors(ui, &mut look);
                    });
                });
            form::ending(ui, |ui| {
                done = Btn::main(tr("C'est bon")).show(ui);
                let changed = look != Look::default();
                if Btn::quiet(tr("Tout remettre à zéro"))
                    .enabled(changed)
                    .show(ui)
                {
                    look = Look::default();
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
    pub(super) fn open(id: u64) -> Self {
        Self {
            id,
            since: Instant::now(),
            feed: camera::open(id).map_err(|e| format!("{e:#}")),
            seen: 0,
            texture: None,
        }
    }

    pub(super) fn error(&self) -> Option<String> {
        let late = self.texture.is_none() && self.since.elapsed() > SLOW;
        match &self.feed {
            Ok(feed) => (feed.error()).or_else(|| late.then(|| camera::SILENT.into())),
            Err(e) => Some(e.clone()),
        }
    }

    pub(super) fn texture(&self) -> Option<&egui::TextureHandle> {
        self.texture.as_ref()
    }

    /// Le partage qui démarre la reprend sans qu'elle s'éteigne.
    pub(super) fn hand_over(self) {
        if let Ok(feed) = self.feed {
            camera::hand_over(feed);
        }
    }

    pub(super) fn refresh(&mut self, ctx: &egui::Context) {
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
            Some(t) => super::stage::repaint(t, image),
            None => self.texture = Some(ctx.load_texture("studio-webcam", image, how)),
        }
    }

    /// Hauteur de l'image montrée : moins dans une petite fenêtre.
    fn tall(&self, ctx: &egui::Context) -> f32 {
        (ctx.screen_rect().height() * 0.3).clamp(150.0, 270.0)
    }

    /// Ce que verront les autres. Recadrée, l'image se glisse.
    fn picture(&self, ui: &mut egui::Ui, look: &mut Look) {
        let p = pal();
        let most = egui::vec2(ui.available_width(), self.tall(ui.ctx()));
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
}

fn behind(ui: &mut egui::Ui, look: &mut Look, minis: &[Option<egui::TextureHandle>]) {
    let ways = [
        (Behind::Real, tr("Le mien")),
        (Behind::Blurred, tr("Flouté")),
        (Behind::Hidden, tr("Très flouté")),
        (Behind::Scene, tr("Une scène")),
    ];
    let hint = match look.behind {
        Behind::Real => "",
        _ => tr("Demande un peu de processeur tant que la webcam filme"),
    };
    form::pick(ui, tr("Arrière-plan"), hint, &mut look.behind, &ways);
    if look.behind != Behind::Scene {
        return;
    }
    const WIDE: usize = 5;
    ui.add_space(4.0);
    let width = ((ui.available_width() - 8.0 * (WIDE - 1) as f32) / WIDE as f32).floor();
    egui::Grid::new("scenes-webcam")
        .spacing([8.0, 8.0])
        .show(ui, |ui| {
            for (i, (_, name)) in lobby::NAMES.iter().enumerate() {
                let n = i as u8 + 1;
                let picture = minis.get(i).and_then(Option::as_ref);
                if lobby::place_card(ui, tr(name), picture, width, look.place == n) {
                    look.place = n;
                }
                if i % WIDE == WIDE - 1 {
                    ui.end_row();
                }
            }
        });
    ui.add_space(4.0);
    let moments = [
        (Moment::Now, tr("L'heure qu'il est")),
        (Moment::Morning, tr("Matin")),
        (Moment::Day, tr("Jour")),
        (Moment::Sunset, tr("Coucher")),
        (Moment::Night, tr("Nuit")),
    ];
    form::pick(ui, tr("Lumière"), "", &mut look.moment, &moments);
    let hint = tr("Neige, poissons, lumières. Éteint, la scène demande moins au processeur");
    form::toggle(ui, &mut look.moving, tr("Animer la scène"), hint);
}

fn framing(ui: &mut egui::Ui, look: &mut Look) {
    let mut mirror = look.mirror;
    let hint = tr("Comme dans un miroir. Les autres te voient inversé aussi");
    if form::toggle(ui, &mut mirror, tr("Inverser horizontalement"), hint) {
        look.flip();
    }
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

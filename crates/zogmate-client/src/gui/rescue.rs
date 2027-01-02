//! Réglages « Code de secours » : le créer, le noter, le changer, et tenir à jour la
//! copie du compte qu'il ouvre (voir `zogmate_client::rescue`).

use super::account_ui::{qr_image, show_qr, wiped_by_windows};
use super::form::Btn;
use super::i18n::tr;
use super::raster::Raster;
use super::theme::{bold, pal};
use super::{App, finder, sparks};
use eframe::egui::{self, Color32, RichText};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zogmate_client::account::Bundle;
use zogmate_client::rescue;
use zogmate_registre::signed::Action;

/// Le temps de démarrer, puis entre deux regards sur ce qui a changé.
const FIRST: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(10 * 60);
/// L'image à garder, en pixels, et un carreau de son QR code.
const SHEET: [usize; 2] = [760, 440];
const SQUARE: usize = 7;

/// Ce que le registre est en train de faire.
enum Job {
    /// Ranger la copie d'un nouveau code.
    Create(String),
    /// Remettre à jour celle du code actuel, avec ces réglages.
    Refresh(String, String),
    Delete,
}

#[derive(Default)]
pub struct Desk {
    job: Option<(Job, mpsc::Receiver<Result<(), String>>)>,
    next: Option<Instant>,
    /// Les réglages de la dernière copie envoyée.
    sent: String,
    /// Ce code ne vaut plus rien : un autre appareil l'a changé ou supprimé.
    replaced: String,
    shown: bool,
    /// Le code affiché, et son QR code.
    qr: Option<(String, egui::TextureHandle)>,
    /// J'ai cliqué pour le changer, ou pour le supprimer : il reste à confirmer.
    changing: bool,
    deleting: bool,
    message: Option<(String, bool)>,
}

fn reason(code: &str) -> String {
    match code {
        "rescue_unknown" => tr(
            "Aucun compte trouvé avec ce code. Vérifie-le : si tu en as créé un autre depuis, \
             seul le dernier marche.",
        ),
        "rescue_replaced" => {
            tr("Ce code a été changé ou supprimé depuis un autre de tes appareils.")
        }
        "too_many" => tr("Trop d'essais aujourd'hui. Réessaie demain."),
        "network" => tr("Zogmate ne répond pas. Vérifie ta connexion, puis réessaie."),
        _ => tr("Le code de secours n'est pas disponible pour l'instant. Réessaie plus tard."),
    }
    .to_string()
}

/// Le compte qu'ouvre ce code.
pub fn fetch(code: &str) -> Result<Bundle, String> {
    let sealed = sparks::seek_rescue(rescue::place(code)).map_err(|e| reason(&e))?;
    rescue::open(code, &sealed).map_err(|e| format!("{e:#}"))
}

/// Pareil, avec l'image du code ou une photo.
pub fn fetch_from(path: &Path) -> Result<Bundle, String> {
    let image = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .ok()
        .and_then(|r| r.decode().ok())
        .ok_or_else(|| tr("Cette image est illisible.").to_string())?;
    let code = rescue::read_image(&image).ok_or_else(|| {
        tr("Pas de code de secours lisible sur cette image. Tape plutôt ses lettres.").to_string()
    })?;
    fetch(&code)
}

/// L'image à garder : le code en lettres, et son QR code. Noir sur blanc, pour
/// s'imprimer et se relire.
fn sheet(name: &str, code: &str) -> Option<image::RgbaImage> {
    let [width, height] = SHEET;
    let size = egui::vec2(width as f32, height as f32);
    let area = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let ctx = egui::Context::default();
    super::theme::install_fonts(&ctx);
    let mut raster = Raster::default();
    let mut shapes = Vec::new();
    let qr = qr_image(code)?;
    let side = qr.size[0] * SQUARE;
    let (left, top) = (width - side - 24, (height - side) / 2);
    // Deux passages : les polices ne sont en place qu'au second.
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(area),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            let frame = egui::Frame::NONE.fill(Color32::WHITE);
            egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
                // Le texte s'arrête avant le QR code.
                let room = egui::vec2(left as f32 - 56.0, size.y - 60.0);
                let room = egui::Rect::from_min_size(egui::pos2(32.0, 40.0), room);
                let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(room));
                ui.spacing_mut().item_spacing.y = 14.0;
                let ink = |text: RichText| text.color(Color32::BLACK);
                ui.label(ink(bold(tr("Code de secours Zogmate"), 24.0)));
                ui.label(ink(RichText::new(name).size(17.0)));
                // En deux lignes : il se recopie mieux.
                for half in [&code[..14], &code[15..]] {
                    ui.label(ink(RichText::new(half).monospace().size(30.0)));
                }
                ui.label(ink(RichText::new(tr(
                    "Pour retrouver ton compte sur un nouveau PC : au premier lancement, choisis \
                     « J'ai déjà Zogmate », puis tape ce code ou ouvre cette image.",
                ))
                .size(15.0)));
                ui.label(ink(RichText::new(tr(
                    "Ce code donne accès à ton compte. Ne le donne à personne : Zogmate ne te le \
                     demandera jamais.",
                ))
                .size(15.0)));
            });
        });
        raster.update(&out.textures_delta);
        shapes = out.shapes;
    }
    let painted = raster.paint(&ctx.tessellate(shapes, 1.0), area, 1.0);
    let mut all = image::RgbaImage::new(width as u32, height as u32);
    for (pixel, seen) in all.pixels_mut().zip(&painted.pixels) {
        // Opaque : une visionneuse au fond sombre le rendrait illisible.
        let [r, g, b, a] = *seen;
        let [r, g, b] = [r, g, b].map(|c| c.saturating_add(255 - a));
        pixel.0 = [r, g, b, 255];
    }
    for y in 0..side {
        for x in 0..side {
            let [r, g, b, a] = qr[(x / SQUARE, y / SQUARE)].to_array();
            let at = ((left + x) as u32, (top + y) as u32);
            all.put_pixel(at.0, at.1, image::Rgba([r, g, b, a]));
        }
    }
    Some(all)
}

impl App {
    /// Envoie une copie chiffrée avec ce code, ou la supprime.
    fn rescue_job(&mut self, job: Job) {
        let action = match &job {
            Job::Delete => Ok(Action::DropRescue),
            Job::Create(code) | Job::Refresh(code, _) => {
                // Repris depuis cette copie, le compte connaît son code et se sait
                // sauvegardé.
                let code = code.clone();
                let before = std::mem::replace(&mut self.settings.rescue, code.clone());
                let saved = std::mem::replace(&mut self.settings.backed_up, true);
                let bundle = self.my_bundle();
                self.settings.rescue = before;
                self.settings.backed_up = saved;
                let sealed =
                    bundle.and_then(|b| rescue::seal(&code, &b).map_err(|e| format!("{e:#}")));
                sealed.map(|sealed| Action::KeepRescue {
                    place: rescue::place(&code),
                    sealed: zogmate_registre::rescue::pack(&sealed),
                    fresh: matches!(job, Job::Create(_)),
                })
            }
        };
        let action = match action {
            Ok(action) => action,
            Err(e) => {
                tracing::warn!("copie de secours : {e}");
                self.account.rescue.message = Some((e, true));
                return;
            }
        };
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let done = sparks::ask::<serde_json::Value>(&sparks::agent(), &mut 0, &action);
            let _ = tx.send(done.map(|_| ()));
            ctx.request_repaint();
        });
        self.account.rescue.job = Some((job, rx));
    }

    /// À appeler régulièrement : la copie suit mes amis, mes serveurs et mes
    /// préférences.
    pub(super) fn rescue_tick(&mut self, _ctx: &egui::Context) {
        let desk = &mut self.account.rescue;
        let done = desk.job.as_ref().and_then(|(_, rx)| match rx.try_recv() {
            Ok(done) => Some(done),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("network".into())),
        });
        if let Some(done) = done
            && let Some((job, _)) = desk.job.take()
        {
            self.rescue_done(job, done);
        }
        let code = &self.settings.rescue;
        let desk = &mut self.account.rescue;
        if code.is_empty() || *code == desk.replaced || desk.job.is_some() || self.account.adopted {
            return;
        }
        let now = Instant::now();
        if now < *desk.next.get_or_insert(now + FIRST) {
            return;
        }
        desk.next = Some(now + EVERY);
        let shared = self.settings.shared_toml();
        // Mes réglages peuvent être vieux : la synchronisation passe d'abord, si elle peut.
        let ready = self.in_step() || self.sync_stuck();
        if shared != self.account.rescue.sent && ready {
            self.rescue_job(Job::Refresh(self.settings.rescue.clone(), shared));
        }
    }

    fn rescue_done(&mut self, job: Job, done: Result<(), String>) {
        let desk = &mut self.account.rescue;
        match (job, done) {
            (Job::Refresh(_, shared), Ok(())) => desk.sent = shared,
            (Job::Refresh(code, _), Err(e)) => {
                tracing::warn!("copie de secours pas à jour : {e}");
                if e == "rescue_replaced" {
                    desk.replaced = code;
                }
            }
            (Job::Create(code), Ok(())) => {
                desk.shown = true;
                desk.message = None;
                self.settings.rescue = code;
                // Un nouveau code n'est encore noté nulle part.
                self.settings.save();
            }
            (Job::Delete, Ok(())) => {
                desk.shown = false;
                desk.qr = None;
                desk.message = Some((tr("Code supprimé : il n'ouvre plus rien.").into(), false));
                self.settings.rescue.clear();
                self.settings.save();
            }
            (Job::Create(_) | Job::Delete, Err(e)) => desk.message = Some((reason(&e), true)),
        }
    }

    pub(super) fn ui_rescue(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let dim = |text: &str| RichText::new(text).color(p.dim).size(13.0);
        finder::title(ui, tr("Code de secours"));
        ui.label(bold(tr("Code de secours"), 16.0));
        ui.label(dim(tr(
            "Il rend ton compte si tu perds ton PC et ton téléphone : ton tag, tes rôles, tes \
             amis, tes favoris et tes Sparks. Zogmate en garde une copie chiffrée, que seul ce \
             code peut ouvrir.",
        )));
        if !self.settings.backed_up && self.settings.rescue.is_empty() {
            ui.label(
                RichText::new(tr(
                    "Pas encore sauvegardé. Si ton PC tombe en panne, personne ne peut te \
                     rendre ton tag, tes rôles, tes amis et tes Sparks.",
                ))
                .color(p.red),
            );
        }
        if !self.settings.backed_up && wiped_by_windows() {
            ui.label(
                RichText::new(tr(
                    "Si tu désinstalles Zogmate, Windows efface ton compte sans prévenir. \
                     Sauvegarde-le avant.",
                ))
                .color(p.red),
            );
        }
        let code = self.settings.rescue.clone();
        let busy = matches!(
            self.account.rescue.job,
            Some((Job::Create(_) | Job::Delete, _))
        );
        // Une mise à jour en cours finit d'abord, sans rien montrer.
        let ready = self.account.rescue.job.is_none();
        let replaced = !code.is_empty() && code == self.account.rescue.replaced;
        if let Some((text, error)) = &self.account.rescue.message {
            ui.label(RichText::new(text).color(if *error { p.red } else { p.green }));
        }
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Un instant…"));
            });
            return;
        }
        if code.is_empty() || replaced {
            if replaced {
                ui.label(RichText::new(reason("rescue_replaced")).color(p.red));
            }
            let create = Btn::main(tr("Créer mon code de secours")).small();
            if create.enabled(ready).show(ui) {
                self.rescue_job(Job::Create(rescue::new_code()));
            }
            return;
        }
        if self.account.rescue.shown {
            self.ui_rescue_code(ui, &code);
            return;
        }
        let (text, ink) = match self.settings.backed_up {
            true => (
                tr("Tu as un code de secours. Sa copie se met à jour toute seule."),
                p.green,
            ),
            false => (
                tr(
                    "Ton code est créé, mais tu ne l'as pas encore noté. Affiche-le et garde-le \
                     ailleurs que sur ce PC.",
                ),
                p.red,
            ),
        };
        ui.label(RichText::new(text).color(ink));
        let desk = &mut self.account.rescue;
        if desk.changing || desk.deleting {
            ui.label(tr(
                "Ton code actuel ne marchera plus, même s'il est noté quelque part.",
            ));
        }
        let mut job = None;
        ui.horizontal_wrapped(|ui| {
            if desk.changing {
                let sure = Btn::danger(tr("Changer le code")).small();
                if sure.enabled(ready).show(ui) {
                    job = Some(Job::Create(rescue::new_code()));
                }
            } else if desk.deleting {
                let sure = Btn::danger(tr("Supprimer le code")).small();
                if sure.enabled(ready).show(ui) {
                    job = Some(Job::Delete);
                }
            } else {
                desk.shown = Btn::plain(tr("Voir mon code")).small().show(ui);
                desk.changing = Btn::quiet(tr("Le changer")).small().show(ui);
                desk.deleting = Btn::quiet(tr("Le supprimer")).small().show(ui);
                return;
            }
            if Btn::quiet(tr("Annuler")).small().show(ui) || job.is_some() {
                desk.changing = false;
                desk.deleting = false;
            }
        });
        if let Some(job) = job {
            self.account.rescue.message = None;
            self.rescue_job(job);
        }
    }

    /// Le code, et de quoi le garder ailleurs.
    fn ui_rescue_code(&mut self, ui: &mut egui::Ui, code: &str) {
        let p = pal();
        let tag = zogmate_proto::tag_of(&self.my_identity);
        let desk = &mut self.account.rescue;
        if desk.qr.as_ref().is_none_or(|(of, _)| of != code) {
            desk.qr = qr_image(code).map(|i| {
                let qr = (ui.ctx()).load_texture("secours", i, egui::TextureOptions::NEAREST);
                (code.to_string(), qr)
            });
        }
        ui.add_space(6.0);
        ui.label(RichText::new(code).monospace().size(20.0).color(p.strong));
        ui.add_space(4.0);
        if let Some((_, qr)) = &desk.qr {
            show_qr(ui, qr);
        }
        ui.add_space(4.0);
        ui.label(tr(
            "Prends-le en photo avec ton téléphone, ou range l'image ailleurs que sur ce PC.",
        ));
        ui.label(
            RichText::new(tr(
                "Ce code donne accès à ton compte. Ne le donne à personne : Zogmate ne te le \
                 demandera jamais.",
            ))
            .color(p.dim)
            .size(13.0),
        );
        ui.horizontal_wrapped(|ui| {
            if Btn::main(tr("C'est noté")).small().show(ui) {
                desk.shown = false;
                desk.qr = None;
                desk.message = None;
                self.settings.backed_up = true;
                self.settings.save();
            }
            if Btn::plain(tr("Enregistrer l'image")).small().show(ui)
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .set_file_name(tr("code-de-secours-zogmate.png"))
                    .save_file()
            {
                let name = format!("{}#{tag}", self.settings.nickname);
                let done = sheet(&name, code)
                    .and_then(|image| image.save_with_format(&path, image::ImageFormat::Png).ok());
                desk.message = Some(match done {
                    Some(()) => (
                        tr("Image enregistrée. Copie-la sur ton téléphone ou une clé USB.").into(),
                        false,
                    ),
                    None => (tr("L'image n'a pas pu être enregistrée.").into(), true),
                });
            }
            if Btn::plain(tr("Copier")).small().copies().show(ui) {
                ui.ctx().copy_text(code.to_string());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Enregistrée, puis photographiée de travers et agrandie, l'image rend le code.
    #[test]
    fn the_saved_image_gives_the_code_back() {
        let code = rescue::new_code();
        let sheet = sheet("Léa#ABCD-EFGH", &code).unwrap();
        if let Ok(path) = std::env::var("ZOGMATE_SHEET") {
            sheet.save(path).unwrap();
        }
        let image = image::DynamicImage::from(sheet);
        assert_eq!(rescue::read_image(&image), Some(code.clone()));
        let photo = image
            .resize(3000, 3000, image::imageops::FilterType::Triangle)
            .rotate90()
            .blur(2.0);
        assert_eq!(rescue::read_image(&photo), Some(code));
        assert_eq!(
            rescue::read_image(&image::DynamicImage::new_rgb8(200, 200)),
            None
        );
    }
}

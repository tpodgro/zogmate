//! Calibrage du micro : proposé une fois à chacun, au premier lancement comme
//! après une mise à jour, puis disponible dans les réglages.

use super::form;
use super::i18n::{self, te, tr};
use super::theme::{bold, pal};
use super::{App, device_combo, tinted};
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::Ordering;
use zogmate_client::audio;
use zogmate_client::mic::{Calibration, Step, Tuning};

pub(super) struct Calibrate {
    take: Calibration,
    inputs: Vec<String>,
}

enum Out {
    Close,
    Start,
    Reopen,
    Play(f32),
    Hush,
    Keep(Tuning),
}

/// Barre de niveau du micro, avec la zone où se trouve une voix normale.
pub(super) fn meter(ui: &mut egui::Ui, level: f32, width: f32) {
    let p = pal();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 10.0), egui::Sense::hover());
    let part = ((level + 70.0) / 65.0).clamp(0.0, 1.0);
    ui.painter().rect_filled(rect, 5.0, p.hover);
    if part > 0.02 {
        let full = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * part, 10.0));
        ui.painter().rect_filled(full, 5.0, p.green);
    }
}

impl App {
    pub(super) fn open_calibration(&mut self) {
        let ctx = self.ctx.clone();
        let take = Calibration::open(
            self.settings.input_device.clone(),
            self.settings.denoise,
            move || ctx.request_repaint(),
        );
        let inputs = match self.calibrate.take() {
            Some(c) => c.inputs,
            None => audio::device_names().0,
        };
        self.calibrate = Some(Calibrate { take, inputs });
    }

    /// Propose le calibrage à qui ne l'a jamais fait.
    pub(super) fn offer_calibration(&mut self) {
        if self.settings.mic_checked || self.calibrate.is_some() {
            return;
        }
        self.open_calibration();
    }

    pub(super) fn ui_calibration(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.calibrate else { return };
        let (step, part) = c.take.step();
        let error = c.take.error();
        let level = c.take.level();
        let waiting = c.take.waiting();
        let playing = c.take.playing();
        let mut out = None;
        let mut device = self.settings.input_device.clone();
        let p = pal();
        let frame = egui::Frame::popup(&ctx.style())
            .inner_margin(24)
            .corner_radius(14);
        // La fenêtre avale la touche : on la regarde avant.
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let modal = egui::Modal::new(egui::Id::new("calibrage"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.heading(tr("Régler votre micro"));
                let main = |ui: &mut egui::Ui, on: bool, text: &str| {
                    let text = RichText::new(text).color(Color32::WHITE);
                    tinted(ui, on, p.accent, egui::Button::new(text)).clicked()
                };
                let row = egui::Layout::right_to_left(egui::Align::Center);
                let foot = egui::vec2(480.0, 32.0);
                let db = |v: f32| match i18n::lang() {
                    i18n::Lang::En => v.to_string(),
                    _ => v.to_string().replace('.', ","),
                };
                match step {
                    Step::Ready => {
                        ui.label(tr(
                            "En dix secondes, Zogmate vérifie le volume de votre micro et ne le \
                             corrige que s'il est trop faible ou trop fort. Parlez comme \
                             d'habitude.",
                        ));
                        ui.add_space(4.0);
                        ui.label(RichText::new(tr("Micro")).color(p.dim).small());
                        if device_combo(ui, "calibrage", &mut device, &c.inputs) {
                            out = Some(Out::Reopen);
                        }
                        if let Some(e) = &error {
                            let text = tf!("Ce micro ne s'ouvre pas : {}", te(e));
                            ui.label(RichText::new(text).color(p.red));
                        } else {
                            meter(ui, level, 480.0);
                        }
                        ui.allocate_ui_with_layout(foot, row, |ui| {
                            if main(ui, error.is_none(), tr("Commencer")) {
                                out = Some(Out::Start);
                            }
                            if ui.button(tr("Plus tard")).clicked() {
                                out = Some(Out::Close);
                            }
                        });
                    }
                    Step::Silence => {
                        ui.label(bold(tr("Ne dites rien"), 16.0));
                        form::note(ui, tr("Zogmate écoute le bruit de la pièce."));
                        ui.add(egui::ProgressBar::new(part).desired_height(10.0));
                    }
                    Step::Speech => {
                        ui.label(bold(tr("Lisez à voix haute, comme avec vos amis"), 16.0));
                        egui::Frame::new()
                            .fill(p.raised)
                            .corner_radius(10)
                            .inner_margin(16)
                            .show(ui, |ui| {
                                let text = tr(
                                    "« Salut tout le monde, vous m'entendez bien ? Je règle mon \
                                     micro une bonne fois pour toutes. On se retrouve ce soir pour \
                                     une partie, et le dernier arrivé paie sa tournée. »",
                                );
                                ui.label(RichText::new(text).size(16.0).color(p.strong));
                            });
                        ui.add(egui::ProgressBar::new(part).desired_height(10.0));
                        meter(ui, level, 480.0);
                        if waiting {
                            let text = tr(
                                "On vous entend à peine. Rapprochez-vous du micro, ou vérifiez \
                                 qu'il s'agit du bon.",
                            );
                            ui.label(RichText::new(text).color(p.red));
                        }
                        ui.allocate_ui_with_layout(foot, row, |ui| {
                            if ui.button(tr("Annuler")).clicked() {
                                out = Some(Out::Reopen);
                            }
                        });
                    }
                    Step::TooQuiet => {
                        ui.label(bold(tr("On ne vous a pas assez entendu"), 16.0));
                        form::note(
                            ui,
                            tr("Vérifiez que le bon micro est choisi et qu'il n'est pas coupé."),
                        );
                        ui.allocate_ui_with_layout(foot, row, |ui| {
                            if main(ui, true, tr("Recommencer")) {
                                out = Some(Out::Reopen);
                            }
                            if ui.button(tr("Plus tard")).clicked() {
                                out = Some(Out::Close);
                            }
                        });
                    }
                    Step::Done(t) => {
                        ui.label(bold(tr("C'est réglé"), 16.0));
                        let changes = t.gain_db != 0.0;
                        ui.label(if !changes {
                            tr("Votre micro est déjà au bon niveau : son volume ne change pas.")
                                .to_string()
                        } else if t.gain_db > 0.0 {
                            tf!(
                                "Votre micro est un peu faible : il monte de {} dB.",
                                db(t.gain_db)
                            )
                        } else {
                            tf!(
                                "Votre micro est un peu fort : il baisse de {} dB.",
                                db(-t.gain_db)
                            )
                        });
                        if t.noisy {
                            form::note(
                                ui,
                                tr("La pièce est bruyante : un casque avec micro aiderait."),
                            );
                        }
                        let ltr = egui::Layout::left_to_right(egui::Align::Center);
                        ui.allocate_ui_with_layout(foot, ltr, |ui| {
                            if playing {
                                if ui.button(tr("Arrêter l'écoute")).clicked() {
                                    out = Some(Out::Hush);
                                }
                            } else if changes {
                                if ui.button(tr("Écouter sans réglage")).clicked() {
                                    out = Some(Out::Play(0.0));
                                }
                                if ui.button(tr("Écouter avec")).clicked() {
                                    out = Some(Out::Play(t.gain_db));
                                }
                            } else if ui.button(tr("M'écouter")).clicked() {
                                out = Some(Out::Play(0.0));
                            }
                        });
                        ui.allocate_ui_with_layout(foot, row, |ui| {
                            let keep = if changes {
                                tr("Garder ce réglage")
                            } else {
                                tr("Terminer")
                            };
                            if main(ui, true, keep) {
                                out = Some(Out::Keep(t));
                            }
                            if changes && ui.button(tr("Rester à 0 dB")).clicked() {
                                out = Some(Out::Keep(Tuning { gain_db: 0.0, ..t }));
                            }
                            if ui.button(tr("Recommencer")).clicked() {
                                out = Some(Out::Start);
                            }
                        });
                    }
                }
            });
        // Un clic à côté ne ferme pas : seule la touche Échap vaut « Plus tard ».
        if modal.should_close() && escape {
            out = Some(Out::Close);
        }
        self.settings.input_device = device;
        let Some(c) = &mut self.calibrate else { return };
        match out {
            Some(Out::Start) => c.take.start(),
            Some(Out::Reopen) => {
                self.settings.save();
                self.open_calibration();
            }
            Some(Out::Play(gain)) => {
                let ctx = ctx.clone();
                let output = self.settings.output_device.clone();
                c.take.play(output, gain, move || ctx.request_repaint());
            }
            Some(Out::Hush) => c.take.hush(),
            Some(Out::Keep(t)) => {
                self.settings.mic_gain = t.gain_db;
                self.settings.vad_db = t.vad_db;
                self.settings.mic_checked = true;
                self.settings.save();
                self.controls.set_mic_gain(t.gain_db);
                self.controls.vad_db.store(t.vad_db, Ordering::Relaxed);
                self.calibrate = None;
                self.toast(tr("Votre micro est réglé."), false);
            }
            Some(Out::Close) => {
                if !self.settings.mic_checked {
                    self.settings.mic_checked = true;
                    self.settings.save();
                    self.toast(
                        tr("Le calibrage reste dans Réglages, « Voix et micro »."),
                        false,
                    );
                }
                self.calibrate = None;
            }
            None => {}
        }
    }
}

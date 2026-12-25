//! Réglage du micro : on s'entend, on voit quand le micro s'ouvre et on
//! déplace le seuil soi-même. Proposé une fois à chacun, puis disponible dans
//! les réglages.

use super::form;
use super::i18n::{self, te, tr};
use super::icons;
use super::settings::Settings;
use super::theme::{bold, pal};
use super::{App, device_combo, tinted};
use eframe::egui::{self, RichText};
use std::sync::atomic::Ordering;
use zogmate_client::audio::{self, Controls, TransmitMode};
use zogmate_client::mic::{Calibration, GAINS, TARGET_DB};
use zogmate_client::voice::Gate;

pub(super) struct Calibrate {
    take: Calibration,
    inputs: Vec<String>,
    /// Réglages d'avant, pour « Annuler ».
    before: Mine,
    /// Le test simple : on parle, Zogmate règle. Sinon, tout à la main.
    simple: bool,
}

/// Ce que cette fenêtre règle.
#[derive(Clone, PartialEq)]
struct Mine {
    mode: TransmitMode,
    gate: Gate,
    vad_db: i32,
    mic_gain: f32,
    input: Option<String>,
}

impl Mine {
    fn of(s: &Settings) -> Self {
        Self {
            mode: s.mode,
            gate: s.gate,
            vad_db: s.vad_db,
            mic_gain: s.mic_gain,
            input: s.input_device.clone(),
        }
    }

    fn back(self, s: &mut Settings) {
        s.mode = self.mode;
        s.gate = self.gate;
        s.vad_db = self.vad_db;
        s.mic_gain = self.mic_gain;
        s.input_device = self.input;
    }
}

pub(super) enum Out {
    Cancel,
    Keep,
    Reopen,
    Live(bool),
    Play,
    Hush,
    /// Passer du test simple aux réglages à la main.
    Advanced,
}

/// Échelle du seuil, en décibels.
const SCALE: std::ops::RangeInclusive<i32> = -70..=-10;

/// Niveau du micro et seuil à déplacer, sur la même échelle. `open` : ce qu'on
/// dit part. Renvoie vrai si le seuil a bougé.
pub(super) fn threshold(
    ui: &mut egui::Ui,
    value: &mut i32,
    level: f32,
    open: bool,
    used: bool,
    width: f32,
) -> bool {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 44.0), egui::Sense::click_and_drag());
    let (low, high) = (*SCALE.start() as f32, 0.0);
    let bar = egui::Rect::from_min_max(
        rect.min + egui::vec2(0.0, 8.0),
        egui::pos2(rect.right(), rect.top() + 24.0),
    );
    let x_of = |db: f32| {
        let part = ((db - low) / (high - low)).clamp(0.0, 1.0);
        bar.left() + bar.width() * part
    };
    let old = *value;
    if used {
        if let Some(at) = r.interact_pointer_pos() {
            let part = (at.x - bar.left()) / bar.width();
            *value = (low + part * (high - low)).round() as i32;
        }
        if r.has_focus() {
            let step = ui.input(|i| {
                i.num_presses(egui::Key::ArrowRight) as i32
                    - i.num_presses(egui::Key::ArrowLeft) as i32
            });
            *value += step;
        }
        *value = (*value).clamp(*SCALE.start(), *SCALE.end());
    }
    let paint = ui.painter();
    paint.rect_filled(bar, 5.0, p.rail);
    let full = egui::Rect::from_min_max(bar.min, egui::pos2(x_of(level), bar.bottom()));
    if full.width() > 2.0 {
        let quiet = super::theme::mix(p.rail, p.text, 0.35);
        paint.rect_filled(full, 5.0, if open { p.green } else { quiet });
    }
    let font = egui::FontId::proportional(10.5);
    for db in (-70..=0).step_by(10) {
        let x = x_of(db as f32);
        paint.vline(
            x.clamp(bar.left() + 0.5, bar.right() - 0.5),
            bar.bottom() + 2.0..=bar.bottom() + 5.0,
            egui::Stroke::new(1.0_f32, p.line),
        );
        let align = match db {
            -70 => egui::Align2::LEFT_TOP,
            0 => egui::Align2::RIGHT_TOP,
            _ => egui::Align2::CENTER_TOP,
        };
        let at = egui::pos2(x, bar.bottom() + 6.0);
        paint.text(at, align, db.to_string(), font.clone(), p.dim);
    }
    if used {
        let x = x_of(*value as f32);
        let grip = egui::Rect::from_center_size(
            egui::pos2(x, bar.center().y),
            egui::vec2(6.0, bar.height() + 12.0),
        );
        let ink = if r.hovered() || r.dragged() {
            p.accent
        } else {
            p.strong
        };
        paint.rect_filled(grip, 3.0, ink);
        r.clone()
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    }
    r.widget_info(|| egui::WidgetInfo::slider(used, *value as f64, tr("Seuil de déclenchement")));
    *value != old
}

/// Choix de ce qui ouvre le micro, avec ce que ça veut dire.
pub(super) fn gates() -> [(Gate, &'static str); 3] {
    [
        (Gate::Hybrid, tr("Hybride")),
        (Gate::Volume, tr("Volume seul")),
        (Gate::Voice, tr("Automatique")),
    ]
}

pub(super) fn gate_hint(gate: Gate) -> &'static str {
    match gate {
        Gate::Hybrid => tr("S'ouvre si on reconnaît une voix et qu'elle dépasse le seuil"),
        Gate::Volume => tr("S'ouvre à tout ce qui dépasse le seuil, même un bruit"),
        Gate::Voice => tr("S'ouvre dès qu'on reconnaît une voix, sans seuil"),
    }
}

/// Applique les traitements choisis, tout de suite.
pub(super) fn apply_treatment(controls: &Controls, s: &Settings) {
    let t = &controls.treatment;
    let denoise = if s.denoise { s.denoise_level } else { 0 };
    t.denoise.store(denoise, Ordering::Relaxed);
    t.typing.store(s.typing, Ordering::Relaxed);
    t.echo.store(s.echo, Ordering::Relaxed);
    t.set_gate(s.gate);
    t.duck_db
        .store(if s.duck { s.duck_db } else { 0 }, Ordering::Relaxed);
}

impl App {
    fn apply_mic(&self) {
        let s = &self.settings;
        self.controls.set_mode(s.mode);
        self.controls.set_mic_gain(s.mic_gain);
        self.controls.vad_db.store(s.vad_db, Ordering::Relaxed);
        apply_treatment(&self.controls, s);
    }

    pub(super) fn open_calibration(&mut self, simple: bool) {
        let ctx = self.ctx.clone();
        let (inputs, before) = match self.calibrate.take() {
            Some(c) => (c.inputs, c.before),
            None => (audio::device_names().0, Mine::of(&self.settings)),
        };
        let take = Calibration::open(
            self.settings.input_device.clone(),
            self.settings.output_device.clone(),
            self.controls.clone(),
            move || ctx.request_repaint(),
        );
        self.calibrate = Some(Calibrate {
            take,
            inputs,
            before,
            simple,
        });
    }

    /// Propose le réglage à qui ne l'a jamais fait.
    pub(super) fn offer_calibration(&mut self) {
        if self.settings.mic_checked || self.calibrate.is_some() || self.welcome.is_some() {
            return;
        }
        self.open_calibration(true);
    }

    /// Le test simple : parler, et voir qu'on est entendu. Zogmate applique
    /// ce qu'il mesure, sans parler de décibels.
    pub(super) fn ui_mic_test(&mut self, ui: &mut egui::Ui) -> Option<Out> {
        let c = self.calibrate.as_mut()?;
        let now = c.take.reading();
        let error = c.take.error();
        let s = &mut self.settings;
        let p = pal();
        let mut out = None;
        if let Some(t) = now.tuning.filter(|_| c.simple) {
            s.mic_gain = t.gain_db;
            s.vad_db = t.vad_db;
        }
        let heard = now.tuning.is_some() && error.is_none();
        ui.label(bold(tr("Parlez, pour voir si on vous entend"), 22.0));
        form::note(
            ui,
            tr("Dites quelques mots comme avec vos amis. Personne ne vous entend pour l'instant."),
        );
        ui.add_space(6.0);
        let row = egui::vec2(ui.available_width(), 32.0);
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(row, ltr, |ui| {
            ui.label(tr("Micro"));
            if device_combo(ui, "test-micro", &mut s.input_device, &c.inputs) {
                out = Some(Out::Reopen);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            // Le rond grandit avec la voix.
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(76.0), egui::Sense::hover());
            let loud = ((now.level + 60.0) / 45.0).clamp(0.0, 1.0);
            let color = if now.voice || heard {
                p.green
            } else {
                p.accent
            };
            let halo = super::theme::mix(p.chat, color, 0.30);
            ui.painter()
                .circle_filled(rect.center(), 24.0 + 14.0 * loud, halo);
            ui.painter()
                .circle_filled(rect.center(), 24.0, super::theme::solid(color));
            let mark = if heard { icons::CHECK } else { icons::MIC };
            icons::paint(ui.painter(), mark, rect.center(), 26.0, super::theme::INK);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                if let Some(e) = &error {
                    let text =
                        tr("Ce micro ne s'ouvre pas. Branchez-en un, ou choisissez-en un autre.");
                    super::plain::show(
                        ui,
                        &super::plain::Problem {
                            text: text.into(),
                            detail: Some(te(e)),
                        },
                    );
                } else if heard {
                    ui.label(bold(tr("On vous entend bien."), 16.0).color(p.green));
                    form::note(ui, tr("Zogmate a réglé votre micro tout seul."));
                    if now.tuning.is_some_and(|t| t.noisy) {
                        form::note(
                            ui,
                            tr("La pièce est bruyante : un casque avec micro aiderait."),
                        );
                    }
                } else {
                    let text = if now.part > 0.0 {
                        tr("Continuez, encore quelques mots…")
                    } else {
                        tr("On vous écoute…")
                    };
                    ui.label(bold(text, 16.0));
                    ui.add(
                        egui::ProgressBar::new(now.part)
                            .desired_height(6.0)
                            .desired_width(ui.available_width().min(300.0)),
                    );
                }
            });
        });
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if super::welcome::big(ui, tr("Terminer"), heard) {
                out = Some(Out::Keep);
            }
            let later = egui::Button::new(tr("Plus tard")).min_size(egui::vec2(0.0, 38.0));
            if ui.add(later).clicked() {
                out = Some(Out::Cancel);
            }
            let more = RichText::new(tr("Régler à la main")).color(p.dim);
            if ui.add(egui::Button::new(more).frame(false)).clicked() {
                out = Some(Out::Advanced);
            }
        });
        out
    }

    pub(super) fn ui_calibration(&mut self, ctx: &egui::Context) {
        let simple = self.calibrate.as_ref().is_some_and(|c| c.simple);
        if simple && self.welcome.is_some() {
            // Le premier lancement le montre dans sa propre page.
            return;
        }
        if simple {
            let frame = egui::Frame::popup(&ctx.style())
                .inner_margin(24)
                .corner_radius(14);
            let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            let modal = egui::Modal::new(egui::Id::new("test-micro"))
                .frame(frame)
                .show(ctx, |ui| {
                    ui.set_width(460.0);
                    self.ui_mic_test(ui)
                });
            let close = modal.should_close() && escape;
            if let Some(out) = modal.inner.or(close.then_some(Out::Cancel)) {
                self.calibration_done(ctx, out);
            }
            return;
        }
        let Some(c) = &mut self.calibrate else { return };
        let now = c.take.reading();
        let error = c.take.error();
        let (live, playing) = (c.take.live(), c.take.playing());
        let mut out = None;
        let s = &mut self.settings;
        let p = pal();
        let frame = egui::Frame::popup(&ctx.style())
            .inner_margin(24)
            .corner_radius(14);
        // La fenêtre avale la touche : on la regarde avant.
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        const W: f32 = 560.0;
        let modal = egui::Modal::new(egui::Id::new("calibrage"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(W);
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.heading(tr("Régler votre micro"));
                form::note(
                    ui,
                    tr(
                        "Parlez comme avec vos amis, aussi longtemps que vous voulez. \
                        Personne ne vous entend pendant ce temps.",
                    ),
                );
                let row = egui::Layout::right_to_left(egui::Align::Center);
                let ltr = egui::Layout::left_to_right(egui::Align::Center);
                let line = egui::vec2(W, 32.0);
                ui.allocate_ui_with_layout(line, ltr, |ui| {
                    ui.label(tr("Micro"));
                    if device_combo(ui, "calibrage", &mut s.input_device, &c.inputs) {
                        out = Some(Out::Reopen);
                    }
                });
                if let Some(e) = &error {
                    let text = tf!("Ce micro ne s'ouvre pas : {}", te(e));
                    ui.label(RichText::new(text).color(p.red));
                }

                // S'entendre.
                ui.allocate_ui_with_layout(line, ltr, |ui| {
                    let label = if live {
                        tr("Arrêter le retour")
                    } else {
                        tr("M'entendre en direct")
                    };
                    let text = RichText::new(label).color(super::theme::INK);
                    let fill = if live { p.green } else { p.accent };
                    if tinted(ui, error.is_none(), fill, egui::Button::new(text))
                        .on_hover_text(tr(
                            "Avec un casque : sur haut-parleurs, le son tourne en boucle",
                        ))
                        .clicked()
                    {
                        out = Some(Out::Live(!live));
                    }
                    if playing {
                        if ui.button(tr("Arrêter l'écoute")).clicked() {
                            out = Some(Out::Hush);
                        }
                    } else if ui
                        .button(tr("Réécouter mes dernières phrases"))
                        .on_hover_text(tr("Exactement ce que les autres auraient entendu"))
                        .clicked()
                    {
                        out = Some(Out::Play);
                    }
                    ui.with_layout(row, |ui| {
                        let (text, ink) = if now.open {
                            (tr("On vous entend"), p.green)
                        } else {
                            (tr("Micro fermé"), p.dim)
                        };
                        ui.label(bold(text, 14.0).color(ink));
                    });
                });

                // Ce qui ouvre le micro.
                ui.add_space(2.0);
                if s.mode == TransmitMode::PushToTalk {
                    form::note(
                        ui,
                        tr("Vous parlez avec une touche : ici, votre voix suffit."),
                    );
                }
                ui.allocate_ui_with_layout(line, ltr, |ui| {
                    ui.label(bold(tr("Mon micro s'ouvre"), 14.0));
                    ui.with_layout(row, |ui| {
                        form::segments(ui, &mut s.gate, &gates());
                    });
                });
                form::note(ui, gate_hint(s.gate));
                threshold(
                    ui,
                    &mut s.vad_db,
                    now.level,
                    now.open,
                    s.gate != Gate::Voice,
                    W,
                );
                if s.gate != Gate::Voice {
                    let text = tr(
                        "Glissez le repère : la barre doit le dépasser quand vous parlez, et \
                         rester en dessous quand vous vous taisez.",
                    );
                    form::note(ui, text);
                }

                // Le volume.
                ui.add_space(2.0);
                ui.allocate_ui_with_layout(line, ltr, |ui| {
                    ui.label(bold(tr("Volume de mon micro"), 14.0));
                    ui.with_layout(row, |ui| {
                        ui.spacing_mut().slider_width = 230.0;
                        let slider = egui::Slider::new(&mut s.mic_gain, GAINS)
                            .step_by(0.5)
                            .suffix(tr(" dB"));
                        ui.add(slider);
                    });
                });
                ui.label(match now.speech.map(|v| v + s.mic_gain - TARGET_DB) {
                    None => RichText::new(tr("Parlez un peu pour savoir si on vous entend bien."))
                        .color(p.dim),
                    Some(off) if off < -7.0 => {
                        RichText::new(tr("On vous entendra faiblement.")).color(p.gold)
                    }
                    Some(off) if off > 7.0 => {
                        RichText::new(tr("Votre voix est trop forte.")).color(p.gold)
                    }
                    Some(_) => RichText::new(tr("Votre voix est au bon volume.")).color(p.green),
                });

                // Proposition.
                egui::Frame::new()
                    .fill(p.raised)
                    .corner_radius(10)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(W - 24.0);
                        let Some(t) = now.tuning else {
                            ui.label(tr(
                                "Pour un réglage automatique, continuez à parler ou lisez ceci :",
                            ));
                            let text = tr(
                                "« Salut tout le monde, vous m'entendez bien ? Je règle mon \
                                 micro une bonne fois pour toutes. On se retrouve ce soir pour \
                                 une partie, et le dernier arrivé paie sa tournée. »",
                            );
                            ui.label(RichText::new(text).color(p.strong));
                            ui.add(egui::ProgressBar::new(now.part).desired_height(6.0));
                            return;
                        };
                        let same = s.mic_gain == t.gain_db && s.vad_db == t.vad_db;
                        let db = |v: f32| match i18n::lang() {
                            i18n::Lang::En => v.to_string(),
                            _ => v.to_string().replace('.', ","),
                        };
                        ui.horizontal(|ui| {
                            ui.label(tf!(
                                "Zogmate propose : volume {} dB, seuil {} dB.",
                                db(t.gain_db),
                                t.vad_db
                            ));
                            ui.with_layout(row, |ui| {
                                let use_it = egui::Button::new(tr("Appliquer"));
                                if ui.add_enabled(!same, use_it).clicked() {
                                    s.mic_gain = t.gain_db;
                                    s.vad_db = t.vad_db;
                                }
                            });
                        });
                        if t.noisy {
                            form::note(
                                ui,
                                tr("La pièce est bruyante : un casque avec micro aiderait."),
                            );
                        }
                    });
                ui.allocate_ui_with_layout(line, row, |ui| {
                    let text = RichText::new(tr("Terminer")).color(super::theme::INK);
                    if tinted(ui, true, p.accent, egui::Button::new(text)).clicked() {
                        out = Some(Out::Keep);
                    }
                    if ui.button(tr("Annuler")).clicked() {
                        out = Some(Out::Cancel);
                    }
                });
            });
        // Un clic à côté ne ferme pas : seule la touche Échap vaut « Annuler ».
        if modal.should_close() && escape {
            out = Some(Out::Cancel);
        }
        self.apply_mic();
        if let Some(out) = out {
            self.calibration_done(ctx, out);
        }
    }

    /// Fait ce qui vient d'être demandé.
    pub(super) fn calibration_done(&mut self, ctx: &egui::Context, out: Out) {
        let Some(c) = &mut self.calibrate else { return };
        match out {
            Out::Reopen => {
                let simple = c.simple;
                self.open_calibration(simple);
            }
            Out::Advanced => c.simple = false,
            Out::Live(on) => c.take.set_live(on),
            Out::Play => {
                let ctx = ctx.clone();
                let output = self.settings.output_device.clone();
                c.take.play(output, move || ctx.request_repaint());
            }
            Out::Hush => c.take.hush(),
            Out::Keep => {
                self.settings.mic_checked = true;
                self.settings.save();
                self.calibrate = None;
                self.apply_mic();
                self.toast(tr("Votre micro est réglé."), false);
            }
            Out::Cancel => {
                c.before.clone().back(&mut self.settings);
                self.calibrate = None;
                self.apply_mic();
                if !self.settings.mic_checked {
                    self.settings.mic_checked = true;
                    self.toast(
                        tr("Le réglage du micro reste dans Réglages, « Voix et micro »."),
                        false,
                    );
                }
                self.settings.save();
            }
        }
    }
}

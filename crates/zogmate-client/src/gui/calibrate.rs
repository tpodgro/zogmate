//! Réglage du micro : on s'entend, on voit quand le micro s'ouvre et on
//! déplace le seuil soi-même. Proposé une fois à chacun, puis disponible dans
//! les réglages.

use super::alerts::Go;
use super::form::{self, Btn};
use super::i18n::{te, tr};
use super::settings::Settings;
use super::theme::{self, bold, pal};
use super::{App, consent, device_combo, icons, pace};
use eframe::egui::{self, RichText};
use std::sync::atomic::Ordering;
use zogmate_client::access::{Access, What};
use zogmate_client::audio::{self, Controls, TransmitMode};
use zogmate_client::mic::{Calibration, TARGET_DB};
use zogmate_client::voice::Gate;

pub(super) struct Calibrate {
    /// Fermé tant qu'on n'a pas prévenu que Windows va le demander.
    take: Option<Calibration>,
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
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 48.0), egui::Sense::click_and_drag());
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
        paint.rect_filled(full, 5.0, if open { p.accent } else { quiet });
    }
    let font = egui::FontId::proportional(13.0);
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
        paint.rect_filled(grip.expand(2.0), 5.0, p.panel);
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
    t.ease.store(s.denoise_auto(), Ordering::Relaxed);
    t.low_cut.store(s.low_cut, Ordering::Relaxed);
    t.clarity.store(s.clarity, Ordering::Relaxed);
    t.bass.store(s.bass, Ordering::Relaxed);
    t.treble.store(s.treble, Ordering::Relaxed);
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
        // Ouvrir le micro fait poser sa question à Windows : on l'explique avant.
        let wait = simple && !self.consent.told && self.mic_held_back();
        let take = (!wait).then(|| {
            Calibration::open(
                self.settings.input_device.clone(),
                self.settings.output_device.clone(),
                self.controls.clone(),
                move || ctx.request_repaint(),
            )
        });
        self.calibrate = Some(Calibrate {
            take,
            inputs,
            before,
            simple,
        });
    }

    /// Règle-t-on le micro, et avec le test simple ?
    pub(super) fn calibrating(&self) -> Option<bool> {
        self.calibrate.as_ref().map(|c| c.simple)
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
        let state = self.consent.mic;
        let Some(take) =
            (c.take.as_ref()).filter(|_| !matches!(state, Access::Ask | Access::Refused))
        else {
            return match consent::mic_page(ui, state, c.take.is_some())? {
                consent::Out::Open => {
                    self.open_consent(What::Mic);
                    None
                }
                consent::Out::Retry => {
                    self.consent.told = true;
                    Some(Out::Reopen)
                }
                consent::Out::Without => {
                    self.consent.explained();
                    Some(Out::Cancel)
                }
            };
        };
        let now = take.reading();
        let error = take.error();
        let s = &mut self.settings;
        let p = pal();
        let mut out = None;
        if let Some(t) = now.tuning.filter(|_| c.simple) {
            s.mic_gain = t.gain_db;
            s.vad_db = t.vad_db;
        }
        let heard = now.tuning.is_some() && error.is_none();
        form::subject(
            ui,
            tr("Dis quelques mots"),
            tr("Les braises montent quand on t'entend."),
            false,
        );
        // Ma flamme parle avec moi.
        let loud = audio::level_of(now.level);
        let nick = s.nickname.trim();
        let face = super::look::Face {
            key: &self.my_identity,
            shape: s.shape,
            skin: &s.skin,
            ..Default::default()
        };
        let mood = if now.voice {
            super::flame::Mood::Talking
        } else {
            super::flame::Mood::Calm
        };
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            let size = egui::Vec2::splat(110.0);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let level = loud.max(0.05);
            super::look::paint_flame(ui, rect.center(), 55.0, nick, face, mood, level);
            let size = egui::vec2(150.0, 36.0);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let t = pace::clock(ui.ctx());
            super::flame::embers(ui.painter(), rect, (18, 5), t, loud, p.raised);
            if error.is_none() {
                let (text, ink) = if heard {
                    (tr("On t'entend bien."), p.green)
                } else if now.part > 0.0 {
                    (tr("Continue, encore quelques mots…"), p.strong)
                } else {
                    (tr("On t'écoute…"), p.strong)
                };
                ui.label(bold(text, 16.0).color(ink));
            }
        });
        if let Some(e) = &error {
            let text = tr("Ce micro ne s'ouvre pas. Branches-en un, ou choisis-en un autre.");
            super::plain::show(
                ui,
                &super::plain::Problem {
                    text: text.into(),
                    detail: Some(te(e)),
                },
            );
        } else if now.tuning.is_some_and(|t| t.noisy) {
            form::note(
                ui,
                tr("La pièce est bruyante : un casque avec micro aiderait."),
            );
        }
        ui.label(bold(tr("Micro"), 14.0));
        if device_combo(ui, "test-micro", &mut s.input_device, &c.inputs) {
            out = Some(Out::Reopen);
        }
        let first = self.welcome.is_some();
        let lobby = self.welcome.as_ref().is_some_and(|w| !w.for_a_friend());
        form::ending(ui, |ui| {
            let label = if lobby {
                tr("Entrer dans le lobby")
            } else if first {
                tr("Continuer")
            } else {
                tr("Terminer")
            };
            if form::Btn::main(label).enabled(heard).show(ui) {
                out = Some(Out::Keep);
            }
            if form::Btn::quiet(tr("Plus tard")).show(ui) {
                out = Some(Out::Cancel);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let more = RichText::new(tr("Régler à la main")).color(p.dim);
                if ui.add(egui::Button::new(more).frame(false)).clicked() {
                    out = Some(Out::Advanced);
                }
            });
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
                .inner_margin(28)
                .corner_radius(26);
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
        // À la main, c'est dans les réglages : les quitter garde ce qu'on a fait.
        if self.calibrate.is_some() && !self.on_voice_page() {
            self.calibration_done(ctx, Out::Keep);
        }
    }

    /// Le réglage à la main, dans la page « Voix et micro ».
    pub(super) fn ui_mic_desk(&mut self, ui: &mut egui::Ui) {
        let Some(take) = self.calibrate.as_ref().and_then(|c| c.take.as_ref()) else {
            return;
        };
        let now = take.reading();
        let error = take.error().filter(|_| self.consent.mic != Access::Refused);
        let (live, playing) = (take.live(), take.playing());
        let mut out = None;
        let s = &mut self.settings;
        let p = pal();
        egui::Frame::new()
            .fill(p.panel)
            .corner_radius(22)
            .inner_margin(20)
            .show(ui, |ui| {
                let width = ui.available_width();
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 10.0;
                let row = egui::Layout::right_to_left(egui::Align::Center);
                let line = egui::vec2(width, 32.0);
                ui.allocate_ui_with_layout(line, row, |ui| {
                    let (text, ink) = if now.open {
                        (tr("On t'entend"), theme::ONLINE)
                    } else {
                        (tr("Micro fermé"), p.dim)
                    };
                    ui.label(bold(text, 15.0).color(ink));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(theme::title(tr("Personne ne t'entend pendant ce réglage")));
                    });
                });
                if let Some(e) = &error {
                    let text = tr("Ce micro ne s'ouvre pas. Branches-en un, ou choisis-en un autre.");
                    super::plain::show(
                        ui,
                        &super::plain::Problem {
                            text: text.into(),
                            detail: Some(te(e)),
                        },
                    );
                }
                let used = s.gate != Gate::Voice;
                threshold(ui, &mut s.vad_db, now.level, now.open, used, width);
                if used {
                    form::note(
                        ui,
                        tr("Parle : ta voix doit dépasser le repère. Tais-toi : rien ne doit le dépasser."),
                    );
                }
                match now.speech.map(|v| v + s.mic_gain - TARGET_DB) {
                    None => form::note(ui, tr("Parle un peu pour savoir si on t'entend bien.")),
                    Some(off) if off < -7.0 => {
                        ui.label(bold(tr("On t'entendra faiblement."), 15.0));
                    }
                    Some(off) if off > 7.0 => {
                        ui.label(bold(tr("Ta voix est trop forte."), 15.0));
                    }
                    Some(_) => {
                        ui.label(bold(tr("Ta voix est au bon volume."), 15.0));
                    }
                }
                if let Some(t) = now.tuning {
                    if s.mic_gain != t.gain_db || s.vad_db != t.vad_db {
                        let use_it = Btn::plain(tr("Régler tout seul")).small();
                        let tip = tr("Zogmate choisit le volume et le repère d'après ta voix");
                        if use_it.ui(ui).on_hover_text(tip).clicked() {
                            s.mic_gain = t.gain_db;
                            s.vad_db = t.vad_db;
                        }
                    }
                    if t.noisy {
                        form::note(
                            ui,
                            tr("La pièce est bruyante : un casque avec micro aiderait."),
                        );
                    }
                }
                form::ending(ui, |ui| {
                    if Btn::main(tr("Terminer")).show(ui) {
                        out = Some(Out::Keep);
                    }
                    if Btn::quiet(tr("Annuler")).show(ui) {
                        out = Some(Out::Cancel);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let label = if live {
                            tr("Arrêter le retour")
                        } else {
                            tr("M'écouter")
                        };
                        let tip = tr("Avec un casque : sur haut-parleurs, le son tourne en boucle");
                        let b = Btn::plain(label).icon(icons::HEADSET);
                        if b.enabled(error.is_none()).ui(ui).on_hover_text(tip).clicked() {
                            out = Some(Out::Live(!live));
                        }
                        if playing {
                            if Btn::quiet(tr("Arrêter l'écoute")).show(ui) {
                                out = Some(Out::Hush);
                            }
                        } else {
                            let tip = tr("Exactement ce que les autres auraient entendu");
                            let b = Btn::quiet(tr("Me réécouter")).enabled(error.is_none());
                            if b.ui(ui).on_hover_text(tip).clicked() {
                                out = Some(Out::Play);
                            }
                        }
                    });
                });
            });
        self.apply_mic();
        if let Some(out) = out {
            self.calibration_done(&ui.ctx().clone(), out);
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
            Out::Advanced => {
                c.simple = false;
                self.welcome = None;
                self.settings_tab = super::prefs::VOICE;
                self.settings_open = true;
            }
            Out::Live(on) => {
                if let Some(take) = &mut c.take {
                    take.set_live(on);
                }
            }
            Out::Play => {
                let ctx = ctx.clone();
                let output = self.settings.output_device.clone();
                if let Some(take) = &mut c.take {
                    take.play(output, move || ctx.request_repaint());
                }
            }
            Out::Hush => {
                if let Some(take) = &mut c.take {
                    take.hush();
                }
            }
            Out::Keep => {
                self.settings.mic_checked = true;
                self.settings.save();
                self.calibrate = None;
                self.apply_mic();
                self.toast_to(
                    tr("Ton micro est réglé."),
                    false,
                    Go::Settings(super::prefs::VOICE),
                );
            }
            Out::Cancel => {
                c.before.clone().back(&mut self.settings);
                self.calibrate = None;
                self.apply_mic();
                if !self.settings.mic_checked {
                    self.settings.mic_checked = true;
                    self.toast_to(
                        tr("Le réglage du micro reste dans Réglages, « Voix et micro »."),
                        false,
                        Go::Settings(super::prefs::VOICE),
                    );
                }
                self.settings.save();
            }
        }
    }
}

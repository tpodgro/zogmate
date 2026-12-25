//! Réglages personnels : une fenêtre à rubriques, tout s'applique aussitôt.
use super::form::{self, Page, Section};
use super::i18n::{self, tr};
use super::theme::{self, pal};
use super::{App, calibrate, icons, profile, update_ui};
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::Ordering;
use zogmate_client::audio::{self, TransmitMode};
use zogmate_client::sounds::Sound;
use zogmate_client::voice::Gate;
use zogmate_proto::ClientMsg;

pub const LOOK: usize = 0;
const NOTICES: usize = 1;
const VOICE: usize = 2;
const SCREEN: usize = 3;
pub const CHAT: usize = 4;
const DEVICES: usize = 5;
pub const PROFILE: usize = 6;
const KEYS: usize = 7;
const OVERLAY: usize = 8;
const UPDATES: usize = 9;
const CONTACTS: usize = 10;
const REPORT: usize = 11;

fn sections() -> Vec<Section<'static>> {
    let page = |id, icon, label, hint| Page {
        id,
        icon,
        label,
        hint,
    };
    vec![
        (
            tr("Compte"),
            vec![
                page(
                    PROFILE,
                    icons::PERSON,
                    tr("Mon profil"),
                    tr("Ton image et ton texte, vus d'un clic sur ton nom"),
                ),
                page(
                    DEVICES,
                    icons::DEVICES,
                    tr("Mes appareils"),
                    tr("Le même compte sur plusieurs appareils, et sa sauvegarde"),
                ),
            ],
        ),
        (
            tr("Voix et écran"),
            vec![
                page(
                    VOICE,
                    icons::MIC,
                    tr("Voix et micro"),
                    tr("Comment on t'entend et comment tu entends"),
                ),
                page(
                    SCREEN,
                    icons::SCREEN,
                    tr("Partage d'écran"),
                    tr("La qualité de ce que tu partages"),
                ),
                page(
                    OVERLAY,
                    icons::MONITOR,
                    tr("Overlay"),
                    tr("Qui parle, affiché par-dessus tes jeux"),
                ),
            ],
        ),
        (
            tr("Tchat et contacts"),
            vec![
                page(CHAT, icons::FORUM, tr("Tchat"), tr("Images et GIF")),
                page(
                    CONTACTS,
                    icons::POKE,
                    tr("Pokes et appels"),
                    tr("Qui peut te déranger, et comment"),
                ),
            ],
        ),
        (
            tr("Application"),
            vec![
                page(
                    LOOK,
                    icons::PALETTE,
                    tr("Apparence"),
                    tr("La langue et les couleurs"),
                ),
                page(
                    NOTICES,
                    icons::VOLUME,
                    tr("Sons"),
                    tr("Ce qui se signale par un son"),
                ),
                page(
                    KEYS,
                    icons::KEY,
                    tr("Raccourcis"),
                    tr("Des touches qui marchent partout, même en jeu"),
                ),
                page(
                    UPDATES,
                    icons::DOWNLOAD,
                    tr("Mises à jour"),
                    tr("Garder Zogmate à jour"),
                ),
                page(
                    REPORT,
                    icons::INFO,
                    tr("Signaler un problème"),
                    tr("Un rapport à relire, puis à transmettre toi-même"),
                ),
            ],
        ),
    ]
}

/// Ce qu'une page a changé.
#[derive(Default)]
struct Changed {
    any: bool,
    theme: bool,
    preview: Option<Sound>,
}

impl App {
    pub(super) fn ui_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open || self.settings_tab != REPORT {
            self.report = None;
        }
        if !self.settings_open {
            return;
        }
        if self.devices.is_none() {
            self.devices = Some(audio::device_names());
        }
        let mut changed = Changed::default();
        let mut tab = self.settings_tab;
        let (open, _) = form::window(
            ctx,
            "reglages",
            tr("Réglages"),
            &sections(),
            &mut tab,
            !self.keys.capturing(),
            None,
            |ui, tab| match tab {
                Some(tab) => self.prefs_page(ui, tab, &mut changed),
                None => self.ui_desk_bar(ui),
            },
        );
        self.settings_tab = tab;
        if changed.theme {
            theme::apply(ctx, &self.settings.theme);
        }
        self.controls
            .set_sfx_voice(self.settings.sound_voice, i18n::lang() == i18n::Lang::En);
        if let Some(sound) = changed.preview {
            self.controls.play_now(sound);
        }
        if changed.any {
            self.controls.set_sfx_volume(if self.settings.sounds {
                self.settings.sound_volume
            } else {
                0.0
            });
            let s = &self.settings;
            self.controls
                .set_quiet(s.quiet_deaf, s.quiet_live, s.quiet_full);
            self.controls.set_mode(self.settings.mode);
            self.controls
                .vad_db
                .store(self.settings.vad_db, Ordering::Relaxed);
            self.controls.set_volume(self.settings.volume);
            self.controls.set_voice_volume(self.settings.voice_volume);
            self.controls
                .even_voices
                .store(self.settings.even_voices, Ordering::Relaxed);
            self.controls.set_mic_gain(self.settings.mic_gain);
            super::calibrate::apply_treatment(&self.controls, &self.settings);
            self.keys.set_ptt(self.settings.ptt_key);
            self.settings.save();
            if self.view.is_some() {
                self.send(ClientMsg::SetPrefs {
                    accept_pokes: self.settings.accept_pokes,
                });
            }
        }
        if !open {
            self.settings_open = false;
            self.devices = None;
        }
    }

    fn prefs_page(&mut self, ui: &mut egui::Ui, tab: usize, changed: &mut Changed) {
        match tab {
            LOOK => self.look_page(ui, changed),
            NOTICES => self.sounds_page(ui, changed),
            VOICE => self.voice_page(ui, changed),
            SCREEN => {
                let s = &mut self.settings;
                form::group(ui, "", |ui| {
                    let heights = [(720, "720p"), (1080, "1080p"), (0, tr("Native"))];
                    let hint = tr("Native : celle de ton écran, plus nette mais plus lourde");
                    changed.any |=
                        form::pick(ui, tr("Résolution"), hint, &mut s.share_height, &heights);
                    let rates = [
                        (5, "5"),
                        (10, "10"),
                        (15, "15"),
                        (30, "30"),
                        (45, "45"),
                        (60, "60"),
                    ];
                    let hint = tr("Plus il y en a, plus c'est fluide et plus il faut de débit");
                    changed.any |=
                        form::pick(ui, tr("Images par seconde"), hint, &mut s.share_fps, &rates);
                });
            }
            CHAT => self.chat_page(ui, changed),
            CONTACTS => {
                self.contacts_page(ui, changed);
                self.ui_blocked(ui);
            }
            DEVICES => self.ui_account(ui),
            OVERLAY => self.ui_overlay_settings(ui),
            KEYS => self.ui_keys(ui),
            REPORT => self.ui_report(ui),
            UPDATES => {
                let s = &mut self.settings;
                changed.any |= update_ui::settings_section(
                    ui,
                    &mut s.check_updates,
                    &mut s.auto_update,
                    &mut self.updates,
                );
            }
            _ => self.ui_profile_settings(ui),
        }
    }

    fn look_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let s = &mut self.settings;
        form::group(ui, "", |ui| {
            let langs = [
                ("auto".to_string(), tr("Comme Windows")),
                ("fr".to_string(), "Français"),
                ("en".to_string(), "English"),
            ];
            if form::pick(ui, tr("Langue"), "", &mut s.language, &langs) {
                i18n::set(&s.language);
                changed.any = true;
            }
        });
        ui.add_space(8.0);
        ui.label(theme::bold(tr("Thème"), 13.5));
        let gap = 10.0;
        let width = ((ui.available_width() - gap * 2.0) / 3.0).floor();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(gap);
            let [dark, light] = &theme::THEMES;
            for (id, name, a, b) in [
                (dark.id, tr(dark.name), dark, dark),
                (light.id, tr(light.name), light, light),
                (theme::SYSTEM, tr("Comme Windows"), dark, light),
            ] {
                let known = [light.id, theme::SYSTEM].contains(&s.theme.as_str());
                let on = s.theme == id || !known && id == dark.id;
                if theme_card(ui, name, [a, b], on, width).clicked() && !on {
                    s.theme = id.to_string();
                    changed.theme = true;
                    changed.any = true;
                }
            }
        });
    }

    fn sounds_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let connected = self.view.is_some();
        let s = &mut self.settings;
        form::group(ui, "", |ui| {
            changed.any |= form::toggle(ui, &mut s.sounds, tr("Activer les sons"), "");
            ui.add_enabled_ui(s.sounds, |ui| {
                let slider = egui::Slider::new(&mut s.sound_volume, 0.1..=1.5)
                    .custom_formatter(|v, _| format!("{:.0} %", v * 100.0));
                changed.any |= form::slide(ui, tr("Volume des sons"), "", slider);
                changed.any |= form::toggle(
                    ui,
                    &mut s.sound_presence,
                    tr("Arrivées et départs dans mon canal"),
                    "",
                );
                changed.any |= form::toggle(ui, &mut s.sound_messages, tr("Nouveaux messages"), "");
                changed.any |= form::toggle(
                    ui,
                    &mut s.sound_voice,
                    tr("Une voix annonce les évènements"),
                    tr("Comme sur TeamSpeak. Les messages et les pokes gardent leur son."),
                );
            });
        });
        ui.add_enabled_ui(s.sounds, |ui| {
            form::group(ui, tr("Aucun son de notification"), |ui| {
                let label = tr("Quand j'ai coupé le son");
                changed.any |= form::toggle(ui, &mut s.quiet_deaf, label, "");
                let label = tr("Quand je partage mon écran");
                let hint = tr("Tes spectateurs ne les entendent pas non plus");
                changed.any |= form::toggle(ui, &mut s.quiet_live, label, hint);
                if cfg!(windows) {
                    let label = tr("Quand une application est en plein écran");
                    let hint = tr("Un jeu ou un film par exemple");
                    changed.any |= form::toggle(ui, &mut s.quiet_full, label, hint);
                }
            });
            form::note(
                ui,
                tr("Couper ou rouvrir ton micro et ton son garde sa confirmation sonore."),
            );
        });
        ui.add_space(8.0);
        ui.label(theme::bold(tr("Écouter chaque son"), 13.5));
        ui.add_enabled_ui(s.sounds && connected, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (sound, label) in [
                    (Sound::Join, tr("arrivée")),
                    (Sound::Leave, tr("départ")),
                    (Sound::Message, "message"),
                    (Sound::Mention, tr("tag")),
                    (Sound::Moved, tr("changement de canal")),
                    (Sound::Mute, tr("micro coupé")),
                    (Sound::Unmute, tr("micro activé")),
                    (Sound::Deafen, tr("son coupé")),
                    (Sound::Undeafen, tr("son activé")),
                    (Sound::ShareStart, tr("partage d'écran")),
                    (Sound::Friend, tr("ami")),
                    (Sound::Poke, "poke"),
                    (Sound::Ring, tr("appel")),
                    (Sound::Connected, tr("connexion")),
                    (Sound::Disconnected, tr("déconnexion")),
                ] {
                    if ui.button(label).clicked() {
                        changed.preview = Some(sound);
                    }
                }
            });
        });
        if !connected {
            form::note(
                ui,
                tr("L'écoute fonctionne une fois connecté à un serveur."),
            );
        }
    }

    fn voice_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let mut calibrate = false;
        let s = &mut self.settings;
        form::group(ui, tr("Me faire entendre"), |ui| {
            let modes = [
                (TransmitMode::Vad, tr("Quand je parle")),
                (TransmitMode::PushToTalk, tr("Avec une touche")),
                (TransmitMode::Continuous, tr("Toujours")),
            ];
            let hint = tr("Écoute-toi en direct et ajuste l'activation de ta voix");
            calibrate |= form::row(ui, tr("Test et réglage du micro"), hint, 160.0, |ui| {
                ui.button(tr("Régler mon micro")).clicked()
            });
            let slider = egui::Slider::new(&mut s.mic_gain, zogmate_client::mic::GAINS)
                .step_by(0.5)
                .suffix(tr(" dB"));
            let hint = tr("0 : tel que Windows le donne");
            changed.any |= form::slide(ui, tr("Volume de mon micro"), hint, slider);
            changed.any |= form::pick(ui, tr("Mon micro s'ouvre"), "", &mut s.mode, &modes);
            if s.mode == TransmitMode::Vad {
                let hint = calibrate::gate_hint(s.gate);
                let label = tr("Activation vocale");
                changed.any |= form::pick(ui, label, hint, &mut s.gate, &calibrate::gates());
                let level = self.controls.input_level_db.load(Ordering::Relaxed) as f32;
                let open = self.controls.transmitting.load(Ordering::Relaxed);
                let used = s.gate != Gate::Voice;
                let hint = tr("Glisse le repère. Le niveau s'affiche une fois connecté");
                changed.any |= form::row(ui, tr("Seuil de déclenchement"), hint, 270.0, |ui| {
                    calibrate::threshold(ui, &mut s.vad_db, level, open, used, 262.0)
                });
            }
        });
        form::group(ui, tr("Traitement de ma voix"), |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.denoise,
                tr("Éliminer le bruit de fond"),
                tr("Ventilateur, souffle, rue. Calculé sur ton PC"),
            );
            if s.denoise {
                let slider = egui::Slider::new(&mut s.denoise_level, 10..=100).suffix(" %");
                let hint = tr("À baisser si ta voix paraît étouffée");
                changed.any |= form::slide(ui, tr("Force"), hint, slider);
            }
            changed.any |= form::toggle(ui, &mut s.typing, tr("Atténuer la frappe au clavier"), "");
            changed.any |= form::toggle(
                ui,
                &mut s.echo,
                tr("Annuler l'écho"),
                tr("Retire de ton micro les voix que jouent tes haut-parleurs"),
            );
            changed.any |= form::toggle(
                ui,
                &mut s.duck,
                tr("Baisser les autres quand je parle"),
                tr("Utile sur haut-parleurs, si on s'entend encore chez toi"),
            );
            if s.duck {
                let slider = egui::Slider::new(&mut s.duck_db, 3..=30).suffix(tr(" dB"));
                changed.any |= form::slide(ui, tr("De combien"), "", slider);
            }
        });
        if calibrate {
            self.open_calibration(false);
        }
        if self.settings.mode == TransmitMode::PushToTalk {
            form::group(ui, "", |ui| self.ui_talk_key(ui));
        }
        let s = &mut self.settings;
        form::group(ui, tr("Entendre les autres"), |ui| {
            let slider = profile::percent(&mut s.volume, 2.0);
            changed.any |= form::slide(ui, tr("Volume général"), "", slider);
            let hint =
                tr("Toutes les personnes d'un coup, sans toucher au son des partages d'écran");
            let slider = profile::percent(&mut s.voice_volume, 2.0);
            changed.any |= form::slide(ui, tr("Volume des voix"), hint, slider);
            changed.any |= form::toggle(
                ui,
                &mut s.even_voices,
                tr("Même volume pour tout le monde"),
                tr("Baisse ceux qui sont trop forts et remonte ceux qu'on entend mal"),
            );
        });
        form::group(ui, tr("Matériel et qualité"), |ui| {
            if let Some((inputs, outputs)) = &self.devices {
                let hint = tr("Pris en compte à la prochaine connexion");
                for (label, value, names) in [
                    (tr("Micro"), &mut s.input_device, inputs),
                    (tr("Casque ou haut-parleurs"), &mut s.output_device, outputs),
                ] {
                    changed.any |= form::row(ui, label, hint, 300.0, |ui| {
                        super::device_combo(ui, label, value, names)
                    });
                }
            }
            let rates = [
                (24_000, "24"),
                (48_000, "48"),
                (64_000, "64"),
                (96_000, "96"),
            ];
            let hint = tr("En kbit/s. 48 convient à la voix, 96 à la musique");
            changed.any |= form::pick(ui, tr("Qualité de la voix"), hint, &mut s.bitrate, &rates);
        });
    }

    fn chat_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let s = &mut self.settings;
        form::group(ui, "", |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.auto_download_images,
                tr("Afficher automatiquement les images"),
                tr("Sinon, un clic les affiche"),
            );
        });
        form::group(ui, tr("GIF"), |ui| {
            let state = match (
                zogmate_client::giphy::key(&s.giphy_key),
                s.giphy_key.trim().is_empty(),
            ) {
                (Some(_), true) => tr("Zogmate en fournit une : laisse vide"),
                (Some(_), false) => tr("Ta clé est utilisée"),
                (None, true) => {
                    tr("Aucune clé : colle la tienne, gratuite sur developers.giphy.com")
                }
                (None, false) => tr("Cette clé n'est pas valide"),
            };
            changed.any |= form::row(ui, tr("Clé GIPHY"), state, 260.0, |ui| {
                let edit = form::text(&mut s.giphy_key, "", 240.0);
                ui.add(edit.char_limit(64).password(true)).changed()
            });
        });
        form::note(ui, tr("La recherche de GIF passe par GIPHY."));
    }

    fn contacts_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let s = &mut self.settings;
        form::group(ui, tr("Pokes"), |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.accept_pokes,
                tr("Accepter les pokes"),
                tr("Sinon, personne ne peut te poker"),
            );
            ui.add_enabled_ui(s.accept_pokes, |ui| {
                changed.any |= form::toggle(
                    ui,
                    &mut s.poke_shake,
                    tr("Un poke fait trembler la fenêtre"),
                    "",
                );
                changed.any |= form::toggle(
                    ui,
                    &mut s.poke_speech,
                    tr("Lire à voix haute le message d'un poke"),
                    tr("Quand celui qui te poke l'a demandé"),
                );
            });
        });
        let (ok, status) = self.calls.status();
        form::group(ui, tr("Appels directs"), |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.direct_calls,
                tr("Appels directs entre amis"),
                tr(
                    "Sans serveur, d'un PC à l'autre, chiffrés de bout en bout. Seuls tes amis peuvent appeler.",
                ),
            );
        });
        ui.label(
            RichText::new(status)
                .color(if ok { pal().green } else { pal().dim })
                .size(12.5),
        );
        form::note(ui, tr("Pour appeler : accueil, double-clic sur un ami."));
    }
}

/// Un thème, montré en réduction.
/// Une fenêtre en réduction. Avec deux thèmes, chacun en montre une moitié.
fn theme_card(
    ui: &mut egui::Ui,
    name: &str,
    halves: [&theme::Theme; 2],
    on: bool,
    width: f32,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 126.0), egui::Sense::click());
    let paint = ui.painter();
    let shape = rect.with_max_y(rect.bottom() - 28.0);
    for (i, t) in halves.into_iter().enumerate() {
        let half = if i == 0 {
            shape
        } else {
            shape.with_min_x(shape.center().x)
        };
        let paint = paint.with_clip_rect(half.intersect(ui.clip_rect()));
        paint.rect_filled(shape, 12.0, t.chat);
        let left = egui::CornerRadius {
            nw: 12,
            sw: 12,
            ne: 0,
            se: 0,
        };
        let column = |x: f32, w: f32| {
            let size = egui::vec2(w, shape.height());
            egui::Rect::from_min_size(shape.min + egui::vec2(x, 0.0), size)
        };
        paint.rect_filled(column(0.0, 16.0), left, t.rail);
        paint.rect_filled(column(16.0, 40.0), 0.0, t.panel);
        let line = |x: f32, y: f32, w: f32, color: Color32| {
            let at = shape.min + egui::vec2(x, y);
            let bar = egui::Rect::from_min_size(at, egui::vec2(w, 6.0));
            paint.rect_filled(bar, 3.0, color);
        };
        line(22.0, 14.0, 26.0, t.dim);
        line(22.0, 28.0, 18.0, t.dim);
        line(22.0, 42.0, 24.0, t.dim);
        line(66.0, 16.0, width * 0.34, t.strong);
        line(66.0, 30.0, width * 0.5, t.text);
        line(66.0, 58.0, width * 0.3, theme::ORANGE);
    }
    let p = pal();
    if on || r.hovered() {
        let line = egui::Stroke::new(2.0_f32, if on { p.strong } else { p.hover });
        paint.rect_stroke(shape, 12.0, line, egui::StrokeKind::Outside);
    }
    paint.text(
        egui::pos2(rect.center().x, rect.bottom() - 11.0),
        egui::Align2::CENTER_CENTER,
        name,
        theme::bold_font(14.0),
        if on { p.strong } else { p.text },
    );
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name));
    r
}

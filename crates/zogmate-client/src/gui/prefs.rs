//! Réglages personnels : une fenêtre à rubriques, tout s'applique aussitôt.
use super::form::{self, Btn, Page, Section};
use super::i18n::{self, tr};
use super::settings::Voicing;
use super::theme::{self, pal};
use super::{App, alerts, calibrate, finder, icons, profile, sparks, update_ui};
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::Ordering;
use zogmate_client::access::Access;
use zogmate_client::announcer::Announcer;
use zogmate_client::audio::{self, TransmitMode};
use zogmate_client::sounds::{Notice, Sound};
use zogmate_proto::ClientMsg;
use zogmate_server::chimes::{SETS, Set};
use zogmate_server::voices;

pub const LOOK: usize = 0;
pub const NOTICES: usize = 1;
pub const VOICE: usize = 2;
/// Le groupe des droits donnés par Windows, page [`VOICE`].
pub const CONSENT: &str = "Autorisations de Windows";
pub const SCREEN: usize = 3;
pub const CHAT: usize = 4;
pub const DEVICES: usize = 5;
pub const PROFILE: usize = 6;
pub const KEYS: usize = 7;
pub const OVERLAY: usize = 8;
pub const UPDATES: usize = 9;
pub const CONTACTS: usize = 10;
pub const REPORT: usize = 11;
pub const SPARKS: usize = 12;
pub const FEEDBACK: usize = 13;
pub const DEVELOPER: usize = 14;
pub const SAVER: usize = 15;

fn sections() -> Vec<Section<'static>> {
    let page = |id, icon, label, hint| Page {
        id,
        icon,
        label,
        hint,
        wide: id == PROFILE,
    };
    let mut all = vec![
        (
            tr("Moi"),
            vec![
                page(
                    PROFILE,
                    icons::PERSON,
                    tr("Mon profil"),
                    tr("Ta flamme et ton texte, vus d'un clic sur ton nom"),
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
                    tr("Qui parle, par-dessus tes jeux ou dans OBS"),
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
                    tr("Les couleurs, la langue et le lobby"),
                ),
                page(
                    NOTICES,
                    icons::VOLUME,
                    tr("Sons et alertes"),
                    tr("Ce qui s'entend et ce qui s'affiche"),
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
                    SAVER,
                    icons::LEAF,
                    tr("Économie"),
                    tr("Ménager ta connexion et ton ordinateur"),
                ),
                page(
                    DEVELOPER,
                    icons::CODE,
                    tr("Développeur"),
                    tr("Ajouter des bots et des fonctions à ton serveur"),
                ),
                page(
                    REPORT,
                    icons::INFO,
                    tr("Signaler un problème"),
                    tr("Un rapport à relire, puis à transmettre toi-même"),
                ),
            ],
        ),
    ];
    if sparks::live() {
        let hint = tr("Ce que tu gagnes en parlant avec tes amis");
        all[0]
            .1
            .insert(1, page(SPARKS, icons::BOLT, "Sparks", hint));
        // Le registre des Sparks reçoit aussi les feedbacks.
        let hint = tr("Une idée, un problème : les meilleurs rapportent des Sparks");
        let page = page(FEEDBACK, icons::MEGAPHONE, "Feedback", hint);
        if let Some((_, app)) = all.last_mut() {
            app.insert(app.len() - 1, page);
        }
    }
    all
}

/// Ce qu'une page a changé.
#[derive(Default)]
struct Changed {
    any: bool,
    theme: bool,
    preview: Option<Sound>,
    /// Son son, même quand la voix le dit.
    sample: Option<Sound>,
}

impl App {
    pub(super) fn ui_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open || self.settings_tab != REPORT {
            self.report = None;
        }
        if !self.settings_open {
            self.settings_query.clear();
            return;
        }
        if self.devices.is_none() {
            self.devices = Some(audio::device_names());
        }
        let mut changed = Changed::default();
        let mut tab = self.settings_tab;
        let sections = sections();
        let entries = self.findable(&sections);
        let mut query = std::mem::take(&mut self.settings_query);
        let mut picked = None;
        let (open, _) = form::window(
            ctx,
            "reglages",
            tr("Réglages"),
            &sections,
            &mut tab,
            !self.keys.capturing(),
            None,
            Some(form::Search {
                query: &mut query,
                entries: &entries,
                picked: &mut picked,
            }),
            |ui, tab| match tab {
                Some(tab) => self.prefs_page(ui, tab, &mut changed),
                None => self.ui_desk_bar(ui),
            },
        );
        self.settings_tab = tab;
        self.settings_query = query;
        if let Some(to) = picked.and_then(|entry| entry.to) {
            if tab == OVERLAY {
                self.overlay_ui.obs = to.1 == finder::OBS;
            }
            finder::aim(ctx, to);
        }
        if changed.theme {
            theme::apply(ctx, &self.settings.theme);
        }
        self.voice_tick();
        if let Some(sound) = changed.preview {
            self.controls.preview(sound);
        }
        if let Some(sound) = changed.sample {
            self.controls.sample(sound);
        }
        // Un curseur qu'on tire change à chaque image : le son suit tout de suite, mais
        // écrire sur le disque et prévenir le serveur attendent qu'il soit lâché.
        let sliding = changed.any && ctx.input(|i| i.pointer.primary_down());
        if changed.any {
            if !sliding {
                zogmate_client::saver::choose(self.settings.saver, self.settings.saver_game);
            }
            self.controls.set_sfx_volume(if self.settings.sounds {
                self.settings.sound_volume
            } else {
                0.0
            });
            let s = &self.settings;
            self.controls
                .set_quiet(s.quiet_deaf, s.quiet_live, s.quiet_full, s.presence_kept);
            self.controls.set_effects(s.game_loudness());
            self.controls.set_sfx_device(s.output_device.clone());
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
            if sliding {
                self.unsaved = Some(std::time::Instant::now());
            } else {
                self.settings.save();
            }
            if self.view.is_some() && !sliding {
                self.send(ClientMsg::SetPrefs {
                    accept_pokes: self.settings.accept_pokes,
                });
                self.send_poke_limit();
            }
        }
        if !open {
            self.settings_open = false;
            self.devices = None;
        }
    }

    /// Dit au serveur ma limite de pokes, s'il connaît ce réglage.
    pub(super) fn send_poke_limit(&self) {
        if self.view.as_ref().is_some_and(|v| v.protocol >= 38) {
            self.send(ClientMsg::LimitPokes(self.settings.poke_limit));
        }
    }

    /// Tout ce que la recherche peut trouver : les pages, puis leurs lignes.
    fn findable(&self, sections: &[Section]) -> Vec<finder::Entry> {
        let mut all = Vec::new();
        for (section, pages) in sections {
            let page = |p: &Page| finder::Entry::page(p.id, p.label, section, p.hint);
            all.extend(pages.iter().map(page));
        }
        for spot in finder::SPOTS {
            // Une page absente n'a rien à montrer.
            let Some(name) = finder::page_name(sections, spot.page) else {
                continue;
            };
            let group = match spot.scope {
                finder::ADVANCED => tr("Réglages avancés"),
                finder::OBS => "OBS",
                _ => "",
            };
            if let Some(to) = self.way_to(spot) {
                all.push(finder::Entry::line(spot, name, group, to));
            }
        }
        let name = finder::page_name(sections, NOTICES).unwrap_or_default();
        let entry = |label, group: &str, to| finder::Entry {
            page: NOTICES,
            label,
            place: format!("{name} · {group}"),
            words: "notification",
            to: Some(to),
        };
        for (title, sounds) in notices() {
            for (sound, label) in sounds {
                all.push(entry(label, title, (label, "")));
                if alerts::by_default(sound).is_some() {
                    let to = if self.settings.alerts {
                        (label, finder::ALERTS)
                    } else {
                        (tr("Alertes à l'écran"), "")
                    };
                    all.push(entry(label, tr("Alertes à l'écran"), to));
                }
            }
        }
        all
    }

    /// La ligne à montrer pour ce réglage, et son volet. Quand il est caché, c'est
    /// celle qui le fait apparaître. Rien s'il n'existe pas ici.
    fn way_to(&self, spot: &finder::Spot) -> Option<(&'static str, &'static str)> {
        let s = &self.settings;
        let there = |on: bool, other: &'static str| {
            if on {
                (tr(spot.label), spot.scope)
            } else {
                (tr(other), "")
            }
        };
        let store = self.updates.store();
        Some(match (spot.page, spot.label) {
            (VOICE, "Touche pour parler") => {
                there(s.mode == TransmitMode::PushToTalk, "Mon micro s'ouvre")
            }
            // Sur la page des raccourcis, rien ne la fait apparaître.
            (KEYS, "Touche pour parler") if s.mode != TransmitMode::PushToTalk => return None,
            (_, "Ce qui ouvre le micro") => there(s.mode == TransmitMode::Vad, "Mon micro s'ouvre"),
            (_, "Force contre le bruit") => there(s.denoise, "Éliminer le bruit de fond"),
            (_, "Hors de Zogmate, sur le bureau") => there(s.alerts, "Alertes à l'écran"),
            (
                _,
                "Par-dessus une application en plein écran"
                | "Quand une application est en plein écran",
            ) if !cfg!(windows) => return None,
            (LOOK, "Fermeture directe") if !cfg!(windows) => return None,
            (
                _,
                "Économiser en plein écran"
                | "Réseau en jeu"
                | "Processeur en jeu"
                | "Mémoire en jeu",
            ) if !cfg!(windows) => {
                return None;
            }
            (_, "Réseau en jeu" | "Processeur en jeu" | "Mémoire en jeu") => {
                there(s.saver_game.on, "Économiser en plein écran")
            }
            (_, "Par-dessus une application en plein écran") if s.alerts => {
                there(s.alerts_outside, "Hors de Zogmate, sur le bureau")
            }
            (_, "Par-dessus une application en plein écran") => (tr("Alertes à l'écran"), ""),
            // Un volet se montre par son nom de code : son titre peut changer.
            (_, "Choisir les alertes") if s.alerts => (finder::ALERTS, ""),
            (_, "Choisir les alertes") => (tr("Alertes à l'écran"), ""),
            (_, "Quelle voix") if s.sounds => (finder::VOICES, ""),
            (_, "Quelle voix") => (tr("Activer les sons"), ""),
            (OVERLAY, "Écran") => (tr("Place à l'écran"), ""),
            (OVERLAY, "Opacité du fond") => there(s.overlay.has_back(), "Style"),
            (OVERLAY, _) if spot.scope == finder::OBS && !s.obs.on => {
                (tr("Afficher qui parle dans OBS"), finder::OBS)
            }
            (_, "Installer les mises à jour dès qu'elles arrivent") if !store => return None,
            (
                UPDATES,
                "Installer les mises à jour dès qu'elles arrivent"
                | "Vérifier maintenant"
                | "Nouveautés",
            ) if store => there(true, ""),
            (UPDATES, _) if store => return None,
            (_, "L'installer automatiquement" | "Limiter la vitesse de téléchargement")
                if !self.updates.installed() =>
            {
                return None;
            }
            _ => there(true, ""),
        })
    }

    fn prefs_page(&mut self, ui: &mut egui::Ui, tab: usize, changed: &mut Changed) {
        match tab {
            LOOK => self.look_page(ui, changed),
            NOTICES => self.sounds_page(ui, changed),
            VOICE => self.voice_page(ui, changed),
            SCREEN => self.screen_page(ui, changed),
            CHAT => self.chat_page(ui, changed),
            CONTACTS => {
                self.contacts_page(ui, changed);
                self.ui_blocked(ui);
            }
            DEVICES => self.ui_account(ui),
            OVERLAY => self.ui_overlay_settings(ui),
            KEYS => self.ui_keys(ui),
            REPORT => self.ui_report(ui),
            DEVELOPER => self.developer_page(ui, changed),
            SAVER => self.saver_page(ui, changed),
            FEEDBACK => self.ui_feedback(ui),
            SPARKS => self.ui_sparks(ui),
            UPDATES => {
                let s = &mut self.settings;
                changed.any |= update_ui::settings_section(
                    ui,
                    &mut s.check_updates,
                    &mut s.auto_update,
                    &mut s.limit_updates,
                    &mut self.updates,
                );
            }
            _ => self.ui_profile_settings(ui),
        }
    }

    /// Trois qualités en clair, les chiffres dessous.
    fn screen_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let s = &mut self.settings;
        for (icon, name, hint, height, fps) in [
            (
                icons::GAMEPAD,
                tr("Fluide"),
                tr("720p, 60 images par seconde. Pour les jeux rapides."),
                720,
                60,
            ),
            (
                icons::SCREEN,
                tr("Nette"),
                tr("1080p, 30 images par seconde. Convient presque toujours."),
                1080,
                30,
            ),
            (
                icons::FULLSCREEN,
                tr("Native"),
                tr("La taille de ton écran. Demande une bonne connexion."),
                0,
                30,
            ),
        ] {
            let on = (s.share_height, s.share_fps) == (height, fps);
            if form::choice(ui, icon, name, hint, Some(on)) && !on {
                (s.share_height, s.share_fps) = (height, fps);
                changed.any = true;
            }
            ui.add_space(4.0);
        }
        form::group(ui, "", |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.share_audio,
                tr("Partager aussi le son"),
                tr("Tout le son du PC, sauf les voix de Zogmate"),
            );
            changed.any |= form::toggle(
                ui,
                &mut s.share_stretched,
                tr("Étirer l'image"),
                tr("Un jeu en 4/3 remplit l'image, sans bandes noires"),
            );
            changed.any |= form::toggle(
                ui,
                &mut s.share_whispers,
                tr("Accepter les chuchotements"),
                tr("On peut te chuchoter pendant que tu partages ton écran"),
            );
            if !s.sparks_off {
                changed.any |= form::toggle(
                    ui,
                    &mut s.share_hides_sparks,
                    tr("Cacher mon solde de Sparks"),
                    tr("Il disparaît de Zogmate tant que tu partages ton écran"),
                );
            }
        });
        let more = tr("Choisir la résolution et les images par seconde");
        form::fold(ui, finder::QUALITY, more, |ui| {
            form::group(ui, "", |ui| {
                let heights = [(720, "720p"), (1080, "1080p"), (0, tr("Native"))];
                changed.any |= form::pick(ui, tr("Résolution"), "", &mut s.share_height, &heights);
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
        });
    }

    fn look_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let s = &mut self.settings;
        finder::title(ui, tr("Thème"));
        ui.label(theme::title(tr("Thème")));
        ui.add_space(4.0);
        let gap = 14.0;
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
        let mut tour = false;
        let playing = self.view.is_some();
        let (was_hidden, mut hid) = (s.scene_hidden, false);
        let here = self.view.as_ref();
        let locked = here.is_some_and(|v| super::lobby::place_locked(v, v.my_channel()));
        form::group(ui, tr("Application"), |ui| {
            let langs = [
                ("auto".to_string(), tr("Comme Windows")),
                ("fr".to_string(), "Français"),
                ("en".to_string(), "English"),
            ];
            if form::pick(ui, tr("Langue"), "", &mut s.language, &langs) {
                i18n::set(&s.language);
                changed.any = true;
            }
            // Ailleurs, il n'y a pas d'icône où se ranger : la croix ferme toujours.
            if cfg!(windows) {
                changed.any |= form::toggle(
                    ui,
                    &mut s.close_quits,
                    tr("Fermeture directe"),
                    tr(
                        "La croix ferme complètement Zogmate. Sinon, il reste ouvert près de l'horloge",
                    ),
                );
            }
            changed.any |= form::toggle(
                ui,
                &mut s.scene_hidden,
                tr("Masquer la scène du lobby"),
                tr("Seulement chez toi : le tchat prend toute la place, les membres à sa droite"),
            );
            hid |= s.scene_hidden && !was_hidden;
            let hint = if locked {
                tr("Un admin a verrouillé le lieu de ce canal")
            } else {
                tr("Seulement chez toi")
            };
            changed.any |= form::row(ui, tr("Lieu du lobby"), hint, 220.0, |ui| {
                let names = super::lobby::place_names();
                let now = names.get(s.lobby_place as usize).copied();
                let mut moved = false;
                egui::ComboBox::from_id_salt("lieu")
                    .width(200.0)
                    .selected_text(now.unwrap_or(names[0]))
                    .show_ui(ui, |ui| {
                        for (n, name) in names.iter().enumerate() {
                            let r = ui.selectable_value(&mut s.lobby_place, n as u8, *name);
                            moved |= r.changed();
                        }
                    });
                moved
            });
            let lights = [(0, tr("Ton heure")), (1, tr("Jour")), (2, tr("Nuit"))];
            let hint = tr("La lumière du lobby");
            changed.any |= form::pick(ui, tr("Jour et nuit"), hint, &mut s.lobby_light, &lights);
            changed.any |= form::toggle(ui, &mut s.calm, tr("Réduire les animations"), "");
            changed.any |= form::toggle(
                ui,
                &mut s.solid_flames,
                tr("Flammes en 3D dans le lobby"),
                tr("Demande un peu plus à la carte graphique"),
            );
            let hidden = s.scene_hidden;
            let hint = if playing && hidden {
                tr("Une minute. Réaffiche d'abord la scène")
            } else if playing {
                tr("Une minute")
            } else {
                tr("Une minute. Entre d'abord dans un lobby")
            };
            tour = form::row(ui, tr("Revoir la visite"), hint, 120.0, |ui| {
                Btn::plain(tr("Lancer"))
                    .small()
                    .enabled(playing && !hidden)
                    .show(ui)
            });
        });
        if hid {
            self.leave_scene();
        }
        if tour {
            self.settings_open = false;
            self.start_tour();
        }
    }

    /// La voix qui annonce : celle que j'ai choisie si elle est débloquée, sinon la
    /// première de ma langue, qui est gratuite.
    fn announcer(&self) -> &'static voices::Voice {
        let english = i18n::lang() == i18n::Lang::En;
        let voice = voices::chosen(&self.settings.sound_speaker, english);
        if self.voice_owned(voice.id) {
            voice
        } else {
            voices::chosen("", english)
        }
    }

    pub(super) fn voice_tick(&mut self) {
        if let Some(id) = self.take_bought_voice() {
            self.settings.sound_speaker = id.into();
            self.settings.save();
        }
        let voice = self.announcer();
        let s = &self.settings;
        self.controls.set_sfx_ways(|sound| s.notice(sound));
        if s.sounds {
            self.controls.set_sfx_sets(|sound| s.sound_set(sound));
        }
        self.controls
            .set_sfx_voice(s.sounds && s.some_voice(), voice.id, voice.english);
    }

    /// Les voix de ma langue : on les écoute toutes, on choisit parmi les siennes.
    fn voices_list(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let now = self.announcer();
        let balance = self.sparks_balance();
        let veiled = self.sparks_veiled();
        let ready = !self.sparks_busy();
        let (mut hear, mut choose, mut buy, mut undo) = (None, None, None, None);
        // Toujours là, repliée : les réglages dessous ne bougent pas quand on choisit « Voix ».
        form::fold(
            ui,
            finder::VOICES,
            &tf!("Quelle voix : {}", now.name),
            |ui| {
                form::group(ui, "", |ui| {
                    for v in voices::speaking(now.english) {
                        let owned = self.voice_owned(v.id);
                        let price = self.voice_price(v.id);
                        let hint = match (price, balance) {
                            (Some(p), Some(b)) if b < p && !veiled => {
                                format!(
                                    "{}. {}",
                                    tf!("{} Sparks", p),
                                    tf!("Il t'en manque {}.", p - b)
                                )
                            }
                            (Some(p), _) => tf!("{} Sparks", p),
                            (None, _) => String::new(),
                        };
                        let bought = self.undo_voice(v.id);
                        let sure = bought.as_ref().and_then(|p| self.undo_text(p));
                        let room = if bought.is_some() { 420.0 } else { 290.0 };
                        let hint = sure.unwrap_or(hint);
                        form::row(ui, v.name, &hint, room, |ui| {
                            if v.id == now.id {
                                Btn::quiet(tr("Choisie")).small().enabled(false).show(ui);
                            } else if owned {
                                if Btn::plain(tr("Choisir")).small().show(ui) {
                                    choose = Some(v.id);
                                }
                            } else {
                                let enough = price.zip(balance).is_some_and(|(p, b)| b >= p);
                                let button = Btn::main(tr("Débloquer la voix")).small();
                                if button.enabled(enough && ready).show(ui) {
                                    buy = Some(v.id);
                                }
                            }
                            if Btn::plain(tr("Écouter")).small().show(ui) {
                                hear = Some(v.id);
                            }
                            if let Some(bought) = bought
                                && let Some(clicked) = self.undo_buttons(ui, &bought)
                            {
                                undo = Some((bought, clicked));
                            }
                        });
                    }
                    self.ui_sparks_message(ui);
                });
            },
        );
        if let Some(id) = choose {
            self.settings.sound_speaker = id.into();
            changed.any = true;
            hear = Some(id);
        }
        if let Some(id) = buy {
            self.buy_voice(id);
        }
        if let Some((purchase, clicked)) = undo {
            self.undo(&purchase, clicked);
        }
        // Même hors connexion, et sans être à moi : c'est un essai.
        if let Some(phrase) = hear
            .and_then(|id| Announcer::load(id, now.english))
            .and_then(|a| a.phrase(Sound::Join))
        {
            let device = self.settings.output_device.clone();
            audio::play_standalone(device, phrase, self.settings.sound_volume);
        }
    }

    fn sounds_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let s = &mut self.settings;
        form::group(ui, "", |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.sounds,
                tr("Activer les sons"),
                tr("Le son d'un jeu se règle dans sa fenêtre"),
            );
            ui.add_enabled_ui(s.sounds, |ui| {
                let slider = egui::Slider::new(&mut s.sound_volume, 0.1..=1.5)
                    .custom_formatter(|v, _| format!("{:.0} %", v * 100.0));
                changed.any |= form::slide(ui, tr("Volume"), "", slider);
                // Rien de coché quand il y a un peu des deux.
                let ways = [
                    (Some(Notice::Voice), tr("Voix")),
                    (Some(Notice::Sound), tr("Son")),
                ];
                let mut all = s.common_notice();
                let hint = tr("Celles que tu as coupées le restent");
                if form::pick(ui, tr("Tout annoncer par"), hint, &mut all, &ways) {
                    s.set_notices(all.unwrap_or_default());
                    changed.any = true;
                }
                let mut set = s.common_set();
                let hint = tr("Puis change ceux que tu veux, un par un, dans les listes plus bas");
                if form::row(ui, tr("Style des sons"), hint, 160.0, |ui| {
                    sound_set(ui, "tous", &mut set, 150.0)
                }) && let Some(set) = set
                {
                    s.use_set(set);
                    changed.any = true;
                    // Un son entendu souvent, pour se faire une idée.
                    changed.sample = Some(Sound::Join);
                }
            });
        });
        form::group(ui, "", |ui| {
            let label = tr("Alertes à l'écran");
            let hint = tr(
                "Une bulle en bas à droite, ou au-dessus de la flamme dans le lobby. Un clic mène à ce qu'elle annonce",
            );
            changed.any |= form::toggle(ui, &mut s.alerts, label, hint);
            if s.alerts {
                let label = tr("Hors de Zogmate, sur le bureau");
                let hint = tr(
                    "En bas à droite de l'écran, même quand Zogmate est réduit. Glisse-les vers la droite pour les enlever",
                );
                changed.any |= form::toggle(ui, &mut s.alerts_outside, label, hint);
            }
            if cfg!(windows) && s.alerts && s.alerts_outside {
                let label = tr("Par-dessus une application en plein écran");
                let hint = tr("Un jeu ou un film par exemple. Sinon, elles attendent ton retour");
                changed.any |= form::toggle(ui, &mut s.alerts_full, label, hint);
            }
        });
        form::group(ui, "", |ui| {
            let hint = tr("Remet les sons et les alertes conseillés");
            let back = form::row(ui, tr("Ne garder que l'important"), hint, 120.0, |ui| {
                Btn::plain(tr("Remettre")).small().show(ui)
            });
            if back {
                s.usual_notices();
                changed.any = true;
            }
        });
        if s.alerts {
            form::fold(ui, finder::ALERTS, tr("Choisir les alertes"), |ui| {
                for (title, sounds) in notices() {
                    let shown = |s: &(Sound, _)| alerts::by_default(s.0).is_some();
                    let sounds: Vec<_> = sounds.into_iter().filter(shown).collect();
                    if sounds.is_empty() {
                        continue;
                    }
                    form::group(ui, title, |ui| {
                        for (sound, label) in sounds {
                            let mut on = s.alert_choice(sound);
                            if form::toggle(ui, &mut on, label, "") {
                                s.alert_choices.insert(sound.key().into(), on);
                                changed.any = true;
                            }
                        }
                    });
                }
            });
        }
        if s.sounds {
            self.voices_list(ui, changed);
        }
        let s = &mut self.settings;
        ui.add_enabled_ui(s.sounds, |ui| {
            for (title, sounds) in notices() {
                form::group(ui, title, |ui| {
                    for (sound, label) in sounds {
                        let (mut way, mut set) = (s.notice(sound), Some(s.sound_set(sound)));
                        let choice = (&mut way, &mut set);
                        if heard(ui, label, sound, choice, &mut changed.preview) {
                            if way != s.notice(sound) {
                                s.notices.insert(sound.key().into(), way);
                            }
                            if let Some(set) = set {
                                s.sound_choices.insert(sound.key().into(), set.id.into());
                            }
                            changed.any = true;
                        }
                    }
                });
            }
            form::group(ui, tr("Rester silencieux"), |ui| {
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
                let label = tr("Garder les arrivées et les départs");
                let hint = tr("On les entend quand même en jeu et pendant un partage");
                changed.any |= form::toggle(ui, &mut s.presence_kept, label, hint);
            });
            form::note(
                ui,
                tr("Même là, tu entends ce qui t'arrive à toi : micro, son, canal et connexion."),
            );
        });
    }

    pub(super) fn on_voice_page(&self) -> bool {
        self.settings_open && self.settings_tab == VOICE
    }

    fn voice_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        if self.consent.mic == Access::Refused {
            self.ui_consent_rows(ui);
            ui.add_space(12.0);
        }
        ui.label(theme::title(tr("Mon micro")));
        ui.add_space(4.0);
        let tuning = self.calibrate.is_some();
        if tuning {
            self.ui_mic_desk(ui);
        }
        let mut calibrate = false;
        let s = &mut self.settings;
        let next = tr("Pris en compte à la prochaine connexion");
        form::group(ui, "", |ui| {
            if let Some((inputs, _)) = &self.devices {
                let hint = if tuning { "" } else { next };
                changed.any |= form::row(ui, tr("Micro"), hint, 300.0, |ui| {
                    let moved = super::device_combo(ui, "Micro", &mut s.input_device, inputs);
                    calibrate |= moved && tuning;
                    moved
                });
            }
            if !tuning {
                let hint = tr("Écoute-toi et vois quand ton micro s'ouvre");
                calibrate |= form::row(ui, tr("On t'entend bien ?"), hint, 200.0, |ui| {
                    Btn::main(tr("Régler mon micro")).small().show(ui)
                });
            }
            let modes = [
                (TransmitMode::Vad, tr("Quand je parle")),
                (TransmitMode::PushToTalk, tr("Avec une touche")),
                (TransmitMode::Continuous, tr("Toujours")),
            ];
            changed.any |= form::pick(ui, tr("Mon micro s'ouvre"), "", &mut s.mode, &modes);
            let slider = egui::Slider::new(&mut s.mic_gain, zogmate_client::mic::GAINS)
                .step_by(0.5)
                .suffix(tr(" dB"));
            let hint = tr("0 : tel que Windows le donne");
            changed.any |= form::slide(ui, tr("Volume de mon micro"), hint, slider);
        });
        form::group(ui, tr("Le son de ma voix"), |ui| {
            let mut way = s.voicing();
            let ways = [
                (Voicing::Auto, tr("Automatique")),
                (Voicing::Natural, tr("Naturel")),
                (Voicing::Noisy, tr("Pièce bruyante")),
            ];
            let hint = match way {
                Voicing::Auto => tr("Conseillé : s'adapte à ton micro et à ta pièce"),
                Voicing::Natural => tr("Presque aucun traitement, pour un bon micro au calme"),
                Voicing::Noisy => tr("Le plus possible contre le bruit"),
                Voicing::Custom => tr("Réglé à la main. Automatique est conseillé"),
            };
            if form::pick(ui, tr("Traitement"), hint, &mut way, &ways) {
                s.set_voicing(way);
                changed.any = true;
            }
            changed.any |= form::toggle(
                ui,
                &mut s.clarity,
                tr("Voix plus claire"),
                tr("Rend des aigus à un micro qui en manque"),
            );
            for (value, label) in [(&mut s.bass, tr("Graves")), (&mut s.treble, tr("Aigus"))] {
                let slider = egui::Slider::new(value, -8..=8).suffix(tr(" dB"));
                changed.any |= form::slide(ui, label, "", slider);
            }
            changed.any |= form::toggle(
                ui,
                &mut s.low_cut,
                tr("Couper les chocs et le ronflement"),
                tr("Tout ce qui est plus grave que la voix"),
            );
            changed.any |= form::toggle(
                ui,
                &mut s.denoise,
                tr("Éliminer le bruit de fond"),
                tr("Ventilateur, souffle, rue. Calculé sur ton PC"),
            );
            changed.any |= form::toggle(ui, &mut s.typing, tr("Atténuer la frappe au clavier"), "");
            changed.any |= form::toggle(
                ui,
                &mut s.echo,
                tr("Annuler l'écho"),
                tr("Retire les voix que jouent tes haut-parleurs"),
            );
        });
        if self.settings.mode == TransmitMode::PushToTalk {
            form::group(ui, "", |ui| self.ui_talk_key(ui));
        }
        let s = &mut self.settings;
        form::group(ui, tr("Ce que j'entends"), |ui| {
            if let Some((_, outputs)) = &self.devices {
                changed.any |= form::row(ui, tr("Sortie"), next, 300.0, |ui| {
                    super::device_combo(ui, "Sortie", &mut s.output_device, outputs)
                });
            }
            let hint = tr("Sans toucher au son des partages d'écran");
            let slider = profile::percent(&mut s.voice_volume, 2.0);
            changed.any |= form::slide(ui, tr("Volume des voix"), hint, slider);
            changed.any |= form::toggle(
                ui,
                &mut s.even_voices,
                tr("Même volume pour tout le monde"),
                tr("Baisse ceux qui sont trop forts et remonte ceux qu'on entend mal"),
            );
        });
        form::fold(ui, finder::ADVANCED, tr("Réglages avancés"), |ui| {
            form::group(ui, "", |ui| {
                let slider = profile::percent(&mut s.volume, 2.0);
                changed.any |= form::slide(ui, tr("Volume général"), "", slider);
                if s.mode == TransmitMode::Vad {
                    let hint = calibrate::gate_hint(s.gate);
                    let label = tr("Ce qui ouvre le micro");
                    changed.any |= form::pick(ui, label, hint, &mut s.gate, &calibrate::gates());
                }
                if s.denoise {
                    let mut auto = s.denoise_auto();
                    let ways = [(true, tr("Automatique")), (false, tr("À la main"))];
                    let hint = tr("Automatique : douce dans une pièce calme, forte dans le bruit");
                    let label = tr("Force contre le bruit");
                    if form::pick(ui, label, hint, &mut auto, &ways) {
                        s.denoise_auto = Some(auto);
                        s.denoise_level = 100;
                        changed.any = true;
                    }
                    if !auto {
                        let slider = egui::Slider::new(&mut s.denoise_level, 10..=100).suffix(" %");
                        let hint = tr("À baisser si ta voix paraît étouffée");
                        if form::slide(ui, tr("De combien"), hint, slider) {
                            s.denoise_auto = Some(false);
                            changed.any = true;
                        }
                    }
                }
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
                let rates = [
                    (24_000, "24"),
                    (48_000, "48"),
                    (64_000, "64"),
                    (96_000, "96"),
                ];
                let hint = tr("En kbit/s. 64 convient à la voix, 96 à la musique");
                let label = tr("Qualité de la voix");
                changed.any |= form::pick(ui, label, hint, &mut s.bitrate, &rates);
            });
        });
        if self.consent.mic != Access::Refused {
            self.ui_consent_rows(ui);
        }
        if calibrate {
            self.open_calibration(false);
        }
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

    fn saver_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let s = &mut self.settings.saver;
        form::group(ui, "", |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.network,
                tr("Économiser le réseau"),
                tr(
                    "Voix à 24 kbit/s, partage d'écran en 720p et 15 images par seconde, fichiers envoyés doucement. Les images du tchat s'affichent d'un clic, et les mises à jour ne se téléchargent que si tu le demandes",
                ),
            );
            changed.any |= form::toggle(
                ui,
                &mut s.cpu,
                tr("Économiser le processeur"),
                tr("Animations réduites, 30 images par seconde au plus, flammes sans 3D"),
            );
            changed.any |= form::toggle(
                ui,
                &mut s.memory,
                tr("Économiser la mémoire"),
                tr("Décor du lobby et images du tchat moins détaillés, flammes sans 3D"),
            );
        });
        if cfg!(windows) {
            self.saver_game(ui, changed);
        }
        form::note(
            ui,
            tr(
                "Tes autres réglages ne changent pas : ils reviennent dès que tu coupes l'économie. Un partage d'écran déjà lancé garde sa qualité.",
            ),
        );
    }

    /// Les mêmes économies, seulement pendant un jeu.
    fn saver_game(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let always = self.settings.saver;
        let s = &mut self.settings.saver_game;
        let hint = |already: bool, hint| {
            if already {
                tr("Déjà économisé en permanence")
            } else {
                hint
            }
        };
        form::group(ui, tr("Pendant un jeu"), |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.on,
                tr("Économiser en plein écran"),
                tr(
                    "Quand un jeu ou une autre application prend tout l'écran. Tout revient quelques secondes après sa fermeture",
                ),
            );
            if !s.on {
                return;
            }
            changed.any |= form::toggle(
                ui,
                &mut s.network,
                tr("Réseau en jeu"),
                hint(
                    always.network,
                    tr("Voix, partages, fichiers, images et mises à jour"),
                ),
            );
            changed.any |= form::toggle(
                ui,
                &mut s.cpu,
                tr("Processeur en jeu"),
                hint(always.cpu, tr("Animations et flammes en 3D")),
            );
            changed.any |= form::toggle(
                ui,
                &mut s.memory,
                tr("Mémoire en jeu"),
                hint(
                    always.memory,
                    tr("Décor du lobby, images du tchat et flammes en 3D"),
                ),
            );
        });
    }

    fn developer_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        form::group(ui, "", |ui| {
            changed.any |= form::toggle(
                ui,
                &mut self.settings.developer,
                tr("Mode Développeur"),
                tr(
                    "Montre la page « Bots » des réglages du serveur, et « Copier l'identifiant » au clic droit",
                ),
            );
        });
        if let Some(v) = &mut self.view {
            v.developer = self.settings.developer;
        }
        form::note(
            ui,
            tr(
                "Un bot est un programme que tu écris et que tu fais tourner toi-même. Il lit le tchat, y répond, et agit avec les droits du rôle que tu lui donnes. Seul un administrateur peut en ajouter un à un serveur.",
            ),
        );
        ui.add_space(8.0);
        ui.hyperlink_to(tr("Écrire son premier bot"), super::server_ui::BOT_GUIDE);
    }

    fn contacts_page(&mut self, ui: &mut egui::Ui, changed: &mut Changed) {
        let server = self.view.as_ref().and_then(|v| v.poke_limit);
        let s = &mut self.settings;
        form::group(ui, tr("Pokes"), |ui| {
            changed.any |= form::toggle(
                ui,
                &mut s.accept_pokes,
                tr("Accepter les pokes"),
                tr("Sinon, personne ne peut te poker"),
            );
            ui.add_enabled_ui(s.accept_pokes, |ui| {
                let hint = match server {
                    Some(0) => tr("De la même personne. Ce serveur n'a pas de limite.").into(),
                    Some(n) => tf!("De la même personne. Limite de ce serveur : {}.", n),
                    None => tr("De la même personne").to_string(),
                };
                let own = s.poke_limit.unwrap_or_default().to_string();
                let mut limits = vec![(None, tr("Celle du serveur"))];
                limits.extend(POKE_LIMITS.map(|(n, label)| (Some(n), tr(label))));
                if !limits.iter().any(|(n, _)| *n == s.poke_limit) {
                    limits.push((s.poke_limit, own.as_str()));
                }
                let label = tr("Pokes par minute, au plus");
                changed.any |= form::pick(ui, label, &hint, &mut s.poke_limit, &limits);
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
                .color(if ok { theme::ONLINE } else { pal().dim })
                .size(13.0),
        );
        form::note(
            ui,
            tr("Pour appeler : accueil, le téléphone au bout de la ligne d'un ami."),
        );
    }
}

/// Limites de pokes proposées, pour soi comme pour un serveur.
pub(super) const POKE_LIMITS: [(u16, &str); 5] =
    [(1, "1"), (3, "3"), (5, "5"), (10, "10"), (0, "Sans limite")];

/// Toutes les notifications, rangées comme on les cherche.
fn notices() -> Vec<(&'static str, Vec<(Sound, &'static str)>)> {
    vec![
        (
            tr("Dans mon canal"),
            vec![
                (Sound::Join, tr("Quelqu'un arrive")),
                (Sound::Leave, tr("Quelqu'un s'en va")),
                (Sound::ShareStart, tr("Partage d'écran")),
                (Sound::ShareStop, tr("Fin d'un partage d'écran")),
                (Sound::Live, tr("Direct sur Twitch")),
            ],
        ),
        (
            tr("Amis"),
            vec![
                (Sound::Request, tr("Demande d'ami")),
                (Sound::Accepted, tr("Demande d'ami acceptée")),
                (Sound::Gift, tr("Objet offert")),
            ],
        ),
        (
            tr("Messages et pokes"),
            vec![
                (Sound::Message, tr("Nouveau message")),
                (Sound::Private, tr("Message privé")),
                (Sound::Mention, tr("On me mentionne")),
                (Sound::Whisper, tr("On me chuchote")),
                (Sound::WhisperFailed, tr("Chuchotement impossible")),
                (Sound::Poke, tr("Poke")),
            ],
        ),
        (
            tr("Appels"),
            vec![
                (Sound::Ring, tr("Appel")),
                (Sound::Missed, tr("Appel manqué")),
                (Sound::CallEnd, tr("Fin d'un appel")),
            ],
        ),
        (
            tr("Jeux"),
            vec![
                (Sound::GameNew, tr("On propose une partie")),
                (Sound::GameTurn, tr("À moi de jouer")),
                (Sound::GameDraw, tr("À moi de dessiner")),
                (Sound::GameFound, tr("Mot trouvé")),
                (Sound::GameOver, tr("Fin de la partie")),
            ],
        ),
        (
            tr("Mon micro et mon son"),
            vec![
                (Sound::Mute, tr("Micro coupé")),
                (Sound::Unmute, tr("Micro ouvert")),
                (Sound::Deafen, tr("Son coupé")),
                (Sound::Undeafen, tr("Son remis")),
                (Sound::MicBlocked, tr("Un modérateur bloque mon micro")),
                (Sound::MicFreed, tr("Un modérateur débloque mon micro")),
            ],
        ),
        (
            tr("Ma connexion"),
            vec![
                (Sound::Connected, tr("Connexion")),
                (Sound::Disconnected, tr("Déconnexion")),
                (Sound::Moved, tr("Changement de canal")),
                (Sound::Lost, tr("Connexion perdue")),
                (Sound::Back, tr("Connexion rétablie")),
                (Sound::Kicked, tr("Expulsion")),
                (Sound::Error, tr("Erreur")),
            ],
        ),
    ]
}

/// La liste des ensembles de sons. Elle reste ouverte tant qu'on essaie.
fn sound_set(ui: &mut egui::Ui, id: &str, set: &mut Option<&'static Set>, width: f32) -> bool {
    let mut moved = false;
    egui::ComboBox::from_id_salt(("ensemble", id))
        .width(width)
        .height(300.0)
        .selected_text(set.map_or(tr("Mélangé"), |s| tr(s.name)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            for one in &SETS {
                let on = set.is_some_and(|s| s.id == one.id);
                // Un second clic le fait réentendre.
                if ui.selectable_label(on, tr(one.name)).clicked() {
                    *set = Some(one);
                    moved = true;
                }
            }
        });
    moved
}

/// Une notification : la voix, le son (et lequel) ou rien, et de quoi l'écouter.
fn heard(
    ui: &mut egui::Ui,
    label: &str,
    sound: Sound,
    (way, set): (&mut Notice, &mut Option<&'static Set>),
    preview: &mut Option<Sound>,
) -> bool {
    let ways = [
        (Notice::Voice, tr("Voix")),
        (Notice::Sound, tr("Son")),
        (Notice::Off, tr("Rien")),
    ];
    let ways = if sound.is_spoken() {
        &ways[..]
    } else {
        &ways[1..]
    };
    let names: Vec<_> = ways.iter().map(|w| w.1).collect();
    let picks = *way == Notice::Sound;
    // Dans une fenêtre étroite, le style passe dessous : le nom garde sa place.
    let tight = ui.available_width() < 540.0;
    let beside = if tight { 0.0 } else { 126.0 };
    let room = form::segments_room(ui, &names) + 50.0 + beside;
    let mut moved = form::row(ui, label, "", room, |ui| {
        let mut moved = form::segments(ui, way, ways);
        ui.add_enabled_ui(*way != Notice::Off, |ui| {
            if icons::button(ui, icons::PLAY, tr("Écouter")).clicked() {
                *preview = Some(sound);
            }
        });
        if picks && !tight {
            moved |= sound_set(ui, sound.key(), set, 116.0);
        }
        moved
    });
    if picks && tight {
        moved |= form::slim(ui, "", "", 130.0, |ui| {
            sound_set(ui, sound.key(), set, 116.0)
        });
    }
    // On entend tout de suite ce qu'on vient de choisir.
    if moved && *way != Notice::Off {
        *preview = Some(sound);
    }
    moved
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_has_its_setting() {
        let all: Vec<_> = notices().into_iter().flat_map(|(_, s)| s).collect();
        assert_eq!(all.len(), Sound::ALL.len());
        for sound in Sound::ALL {
            assert!(all.iter().any(|(s, _)| *s == sound), "{sound:?}");
        }
    }
}

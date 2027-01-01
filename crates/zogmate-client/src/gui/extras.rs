//! Compléments de l'interface : amis à gauche, pokes, collage, émojis, GIF,
//! aperçu du partage d'écran, réglages du serveur, barre de titre.

use super::alerts::{Alert, Go};
use super::emoji;
use super::form::Btn;
use super::i18n::tr;
use super::icons;
use super::look::Face;
use super::theme::{self, bold, pal};
use super::{Action, App, Page, avatar, fmt_time, person_row, settings};
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use zogmate_client::net;
use zogmate_client::screen::Source;
use zogmate_client::share_audio::Hearing;
use zogmate_client::sounds::{Notice, Sound};
use zogmate_proto::{ClientId, ClientInfo, Reach, pokes};

struct PokeBanner {
    /// Rien si le poke vient d'un autre serveur.
    who: Option<ClientId>,
    from: String,
    message: String,
    at: Instant,
}

impl PokeBanner {
    fn text(&self) -> String {
        match self.message.is_empty() {
            true => tf!("{} t'a poké", self.from),
            false => tf!("{} t'a poké : {}", self.from, self.message),
        }
    }
}

/// Le temps de lire un poke.
const POKE_LIFE: Duration = Duration::from_secs(12);

/// Où pousse un tremblement, `t` secondes après son début. Rien : il est fini.
pub(super) fn tremor(t: f32) -> Option<egui::Vec2> {
    let strength = 12.0 * (1.0 - t / 0.7);
    (t <= 0.7).then(|| {
        egui::vec2(
            (t * 95.0).sin() * strength,
            (t * 71.0).cos() * strength * 0.6,
        )
    })
}

#[derive(Default)]
pub struct Extras {
    /// Texture de l'aperçu de mon partage d'écran et sa version.
    pub preview: Option<(egui::TextureHandle, u64)>,
    /// Où ma webcam est posée sur cet aperçu, en parts de l'image.
    pub preview_camera: Option<[f32; 4]>,
    poke: Option<PokeBanner>,
    /// Tremblement de la fenêtre : début et position d'origine.
    shake: Option<(Instant, egui::Pos2)>,
    /// Thème déjà appliqué à la barre de titre.
    titlebar: String,
    paste_down: bool,
    /// La zone de saisie du tchat a le focus.
    pub chat_focused: bool,
    pub gifs: super::gifs::Gifs,
    /// Dernier passage pour oublier les images qu'on ne voit plus.
    swept: Option<Instant>,
    /// Sélecteur d'émojis pour réagir à un message, et ce message.
    pub react_picker: super::emoji::Picker,
    pub react_for: Option<u64>,
}

impl Extras {
    pub fn poked(&self) -> bool {
        self.poke.is_some()
    }

    /// Le poke à montrer dans la scène : de qui, son texte, son âge et ce qui lui reste, en
    /// secondes.
    pub(super) fn poke_note(&self) -> Option<(ClientId, String, f32, f32)> {
        let b = self.poke.as_ref()?;
        let age = b.at.elapsed();
        let left = POKE_LIFE.saturating_sub(age);
        Some((b.who?, b.text(), age.as_secs_f32(), left.as_secs_f32()))
    }

    /// On répond déjà à cette personne : son poke a été vu.
    pub(super) fn drop_poke_of(&mut self, who: ClientId) {
        self.poke.take_if(|b| b.who == Some(who));
    }

    pub(super) fn hold_poke(&mut self, more: Duration) {
        if let Some(b) = &mut self.poke {
            b.at = (b.at + more).min(Instant::now());
        }
    }
}

/// Dossier des fichiers créés pour un collage (vidé à chaque démarrage).
fn paste_dir() -> PathBuf {
    net::config_dir().join("cache").join("collage")
}

/// Crayon posé en bas à droite de l'aperçu de mon partage. Vrai au clic.
fn edit_badge(ui: &egui::Ui, image: egui::Rect, camera: egui::Rect) -> bool {
    let tip = tr("Changer de fenêtre ou d'écran");
    let side = egui::Vec2::splat(34.0);
    let mut spot =
        egui::Rect::from_min_size(image.right_bottom() - side - egui::Vec2::splat(8.0), side);
    // Jamais sur la webcam, qui se glisse : il passe en haut.
    if spot.intersects(camera) {
        spot = egui::Rect::from_min_size(image.right_top() + egui::vec2(-42.0, 8.0), side);
    }
    let r = ui
        .interact(spot, ui.id().with("share-edit"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    let fill = if r.hovered() {
        pal().accent
    } else {
        Color32::from_black_alpha(190)
    };
    ui.painter().circle_filled(spot.center(), 17.0, fill);
    icons::paint(
        ui.painter(),
        icons::EDIT,
        spot.center(),
        19.0,
        Color32::WHITE,
    );
    r.clicked()
}

impl App {
    // -----------------------------------------------------------------------
    // Suivi à chaque image : barre de titre, tremblement, collage
    // -----------------------------------------------------------------------

    pub(super) fn extras_tick(&mut self, ctx: &egui::Context) {
        // Les images qu'on ne voit plus sont rendues à la mémoire.
        if self
            .extras
            .swept
            .is_none_or(|t| t.elapsed() > Duration::from_secs(1))
        {
            self.extras.swept = Some(Instant::now());
            let chat = self.images.values().filter_map(|s| match s {
                super::ImgState::Ready(picture) => Some(&**picture),
                _ => None,
            });
            for picture in chat.chain(self.extras.gifs.pictures()) {
                picture.sweep();
            }
        }
        if self.extras.titlebar != self.settings.theme {
            if self.extras.titlebar.is_empty() {
                // Premier passage : on en profite pour vider les anciens collages.
                let _ = std::fs::remove_dir_all(paste_dir());
            }
            self.extras.titlebar = self.settings.theme.clone();
            tint_titlebars();
        }

        // Tremblement de la fenêtre après un poke.
        if let Some((start, origin)) = self.extras.shake {
            if let Some(offset) = tremor(start.elapsed().as_secs_f32()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(origin + offset));
                ctx.request_repaint();
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(origin));
                self.extras.shake = None;
            }
        }

        let in_chat = self.page == Page::Server
            && self.extras.chat_focused
            && matches!(self.dialog, super::Dialog::None)
            && !self.settings_open;
        // Un texte très long collé dans le tchat part comme fichier texte.
        if in_chat {
            // S'il ne tient plus dans un message (comme sur Discord).
            let limit = zogmate_proto::MAX_CHAT;
            let room = limit.saturating_sub(self.chat_input.chars().count());
            let mut long: Option<String> = None;
            ctx.input_mut(|i| {
                i.events.retain(|e| match e {
                    egui::Event::Paste(text) if text.chars().count() > room => {
                        long = Some(text.clone());
                        false
                    }
                    _ => true,
                })
            });
            // Du code collé devient un bloc de code, sauf si on est déjà dans un bloc.
            let draft = &self.chat_input;
            if draft.matches("```").count().is_multiple_of(2) {
                let line = ["", "\n"][usize::from(!draft.is_empty() && !draft.ends_with('\n'))];
                ctx.input_mut(|i| {
                    for e in &mut i.events {
                        if let egui::Event::Paste(text) = e
                            && text.chars().count() + 10 <= room
                            && zogmate_proto::syntax::is_code(text)
                        {
                            *text = format!("{line}```\n{}\n```\n", text.trim());
                        }
                    }
                });
            }
            if let Some(text) = long {
                self.send_text_file(&text);
            }
        }
        // Ctrl+V sans texte (image, fichiers) : egui ne le signale pas, on
        // surveille donc la combinaison nous-mêmes (Windows).
        let down = super::ptt::is_down(0x11) && super::ptt::is_down(0x56);
        let pressed = down && !self.extras.paste_down;
        self.extras.paste_down = down;
        if pressed && in_chat && self.focused {
            self.paste_clipboard();
        } else if pressed && self.focused && self.takes_picture() {
            self.paste_picture(false);
        }
    }

    // -----------------------------------------------------------------------
    // Collage
    // -----------------------------------------------------------------------

    pub(super) fn paste_file(name: &str) -> Option<PathBuf> {
        let dir = paste_dir().join(net::random_hex(6));
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir.join(name))
    }

    fn send_text_file(&mut self, text: &str) {
        let Some(path) = Self::paste_file("message.txt") else {
            return;
        };
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.send_files(vec![path]);
                self.toast_to(
                    tr("Texte long : envoyé comme fichier « message.txt »."),
                    false,
                    Go::Chat,
                );
            }
            Err(e) => self.toast(tf!("Collage impossible : {}", e), true),
        }
    }

    /// Envoie ce que contient le presse-papiers : fichiers copiés, image, et
    /// (si `with_text`) texte. Sans `with_text`, le texte est laissé à la
    /// zone de saisie, qui le colle elle-même.
    pub(super) fn paste_clipboard(&mut self) {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return;
        };
        if clipboard.get_text().is_ok_and(|t| !t.is_empty()) {
            return;
        }
        if let Ok(files) = clipboard.get().file_list() {
            let files: Vec<PathBuf> = files.into_iter().filter(|f| f.is_file()).collect();
            if !files.is_empty() {
                self.send_files(files);
                return;
            }
        }
        if let Ok(img) = clipboard.get_image() {
            let (w, h) = (img.width as u32, img.height as u32);
            let saved = image::RgbaImage::from_raw(w, h, img.bytes.into_owned())
                .zip(Self::paste_file("image.png"))
                .and_then(|(rgba, path)| rgba.save(&path).ok().map(|_| path));
            match saved {
                Some(path) => self.send_files(vec![path]),
                None => self.toast(tr("Impossible de lire l'image du presse-papiers."), true),
            }
        }
    }

    // -----------------------------------------------------------------------
    // Poke
    // -----------------------------------------------------------------------

    /// Fait trembler la fenêtre. Faux si elle ne peut pas bouger : réduite, agrandie ou
    /// en plein écran.
    pub(super) fn shake_window(&mut self, ctx: &egui::Context) -> bool {
        if self.extras.shake.is_some() {
            return true;
        }
        let free = ctx.input(|i| {
            let v = i.viewport();
            v.maximized != Some(true) && v.fullscreen != Some(true) && v.minimized != Some(true)
        });
        let place = ctx.input(|i| i.viewport().outer_rect).filter(|_| free);
        self.extras.shake = place.map(|rect| (Instant::now(), rect.min));
        place.is_some()
    }

    pub(super) fn receive_poke(
        &mut self,
        who: Option<ClientId>,
        from: String,
        message: String,
        voice: u8,
        style: u8,
    ) {
        if !self.settings.accept_pokes {
            return;
        }
        self.controls.play_poke(style);
        // Laisse finir la phrase, plus longue que le son, ou l'animation.
        let wait = match self.controls.sfx_way(Sound::Poke) {
            Notice::Voice => 1600,
            Notice::Sound => u64::from(pokes::style(style).2).max(900),
            Notice::Off => 0,
        };
        // Le petit mot est lu juste après le son, si l'expéditeur l'a demandé.
        if let Some(voice) = zogmate_client::tts::Voice::from_wire(voice)
            && self.settings.poke_speech
            && self.settings.sounds
            && !self.controls.hushed()
            && !message.is_empty()
        {
            zogmate_client::tts::speak(
                &message,
                voice,
                super::i18n::lang() == super::i18n::Lang::En,
                self.settings.sound_volume,
                Duration::from_millis(wait),
            );
        }
        let ctx = self.ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
            egui::UserAttentionType::Critical,
        ));
        if self.settings.poke_shake {
            self.shake_window(&ctx);
        }
        let banner = PokeBanner {
            who,
            from,
            message,
            at: Instant::now(),
        };
        let text = banner.text();
        if let Some(v) = &mut self.view {
            v.info(text.clone());
        }
        let mut alert = Alert::new(Sound::Poke, 0u64, text);
        alert.go = who.map(Go::Person);
        self.note_alert(&alert);
        if self.settings.alert(Sound::Poke) {
            // La carte, dans la fenêtre, permet de répondre.
            if self.alerts_go_out() {
                self.show_if_wanted(alert);
            }
            self.extras.poke = Some(banner);
        }
        ctx.request_repaint();
    }

    pub(super) fn ui_poke_banner(&mut self, ctx: &egui::Context) {
        let Some(b) = &self.extras.poke else { return };
        if b.at.elapsed() > POKE_LIFE {
            self.extras.poke = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        // La scène le montre au-dessus d'une flamme.
        if b.who
            .is_some_and(|who| self.perched((Sound::Poke, who.into())))
        {
            return;
        }
        let title = tf!("{} t'a poké", b.from);
        let who = b.who;
        let (close, opened) = notice(ctx, icons::POKE, &title, &b.message, tr("OK"));
        if close || opened {
            self.extras.poke = None;
        }
        if let Some(who) = who.filter(|_| opened && !close) {
            self.follow_alert(Go::Person(who));
        }
    }

    // -----------------------------------------------------------------------
    // Aperçu de mon partage d'écran
    // -----------------------------------------------------------------------

    pub(super) fn ui_share_preview(&mut self, ui: &mut egui::Ui) {
        let sharing = self.view.as_ref().is_some_and(|v| v.sharing);
        if !sharing {
            self.extras.preview = None;
            return;
        }
        let Some(session) = &self.session else { return };
        let hidden = self.settings.hide_share_preview;
        session
            .show_preview
            .store(!hidden, std::sync::atomic::Ordering::Relaxed);
        if hidden {
            self.extras.preview = None;
        } else if let Ok(view) = session.preview.lock()
            && view.width > 0
            && self
                .extras
                .preview
                .as_ref()
                .is_none_or(|(_, ver)| *ver != view.version)
        {
            self.extras.preview_camera = view.inset;
            let img =
                egui::ColorImage::from_rgba_premultiplied([view.width, view.height], &view.rgba);
            match &mut self.extras.preview {
                Some((tex, ver)) => {
                    tex.set(img, egui::TextureOptions::LINEAR);
                    *ver = view.version;
                }
                None => {
                    let tex =
                        ui.ctx()
                            .load_texture("share-preview", img, egui::TextureOptions::LINEAR);
                    self.extras.preview = Some((tex, view.version));
                }
            }
        }
        let p = pal();
        let mut stop = false;
        let mut change = false;
        let mut all_sound = false;
        let mut moved = None;
        let muted = self.share_muted();
        let mut unmute = false;
        let mut voices = self.settings.share_voices;
        let aimed = self.view.as_ref().is_some_and(|v| v.reaches.is_some());
        let shown_to = self.stage.sharing.as_ref().filter(|_| aimed);
        let mut reach = shown_to.map(|s| s.reach);
        // Réservé au canal, personne n'écoute d'ailleurs.
        let can_voice = self.can_voice_share() && reach != Some(Reach::Channel);
        let mut heard = self.settings.stream_voice;
        let can_heard = !self.controls.no_on_air.load(Ordering::Relaxed);
        let mut whispers = self.settings.share_whispers;
        let can_whisper = self.view.as_ref();
        let can_whisper = can_whisper.is_some_and(|v| v.share_no_whispers.is_some());
        let names = self.view.as_ref().and_then(|v| v.audience(v.me));
        let audience = names.map(|names| match names.is_empty() {
            true => tr("Personne ne regarde pour l'instant").to_string(),
            false => tf!("Regardé par : {}", names.join(", ")),
        });
        let state = self.stage.sharing.as_ref();
        let trouble = state.and_then(|s| match (&s.failed, s.hearing) {
            (Some(e), _) => Some((tf!("Ton partage n'a pas de son : {}", e), false)),
            _ if !s.sound => None,
            (_, Some(Hearing::Elsewhere)) => Some((
                tr("Aucun son ne vient de cette fenêtre, alors que l'ordinateur en joue.")
                    .to_string(),
                true,
            )),
            (_, Some(Hearing::Nothing))
                if s.all_sound || !matches!(s.source, Source::Window(_)) =>
            {
                Some((
                    tr("Ton ordinateur ne joue aucun son pour l'instant.").to_string(),
                    false,
                ))
            }
            (_, Some(Hearing::Nothing)) => Some((
                tr("Aucun son ne vient de cette fenêtre pour l'instant.").to_string(),
                false,
            )),
            _ => None,
        });
        // Le lobby garde de quoi se montrer en dessous.
        let max_h = (ui.available_height() * 0.26).clamp(110.0, 320.0);
        egui::Frame::new()
            .fill(p.panel)
            .corner_radius(18)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (title, sound) = match &self.stage.sharing {
                        Some(s) => (tf!("Tu montres {}", s.title), s.sound),
                        None => (tr("Tu montres ton écran").to_string(), false),
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        stop = Btn::plain(tr("Arrêter")).small().show(ui);
                        let label = if hidden {
                            tr("Afficher l'aperçu")
                        } else {
                            tr("Masquer l'aperçu")
                        };
                        if Btn::quiet(label)
                            .small()
                            .ui(ui)
                            .on_hover_text(tr("Masqué, l'aperçu ne consomme plus rien. Tes spectateurs voient toujours ton partage."))
                            .clicked()
                        {
                            self.settings.hide_share_preview = !hidden;
                            self.settings.save();
                        }
                        // Sans l'aperçu, le crayon se range ici.
                        if hidden
                            && icons::button(ui, icons::EDIT, tr("Changer de fenêtre ou d'écran"))
                                .clicked()
                        {
                            change = true;
                        }
                        if let Some(id) = self.shared_camera() {
                            let tip = tr("L'image de ta webcam");
                            if icons::button(ui, icons::CAMERA, tip).clicked() {
                                self.open_studio(id);
                            }
                        }
                        match &trouble {
                            Some((text, _)) if hidden => {
                                let icon = icons::text_sized(icons::VOLUME_OFF, "", 16.0, Some(p.gold));
                                ui.label(icon).on_hover_text(text);
                            }
                            _ if hidden && muted => {
                                let tip = tr("Partage sans son : clique pour l'activer");
                                unmute = icons::button_with(
                                    ui,
                                    icons::VOLUME_OFF,
                                    tip,
                                    30.0,
                                    Some(p.gold),
                                    false,
                                )
                                .clicked();
                            }
                            _ if sound => {
                                ui.label(icons::text_sized(icons::VOLUME, "", 14.0, Some(p.dim)))
                                    .on_hover_text(tr("avec le son"));
                            }
                            _ => {}
                        }
                        // Réduit, les choix deviennent des boutons allumés ou éteints.
                        if hidden {
                            let choice = |ui: &mut egui::Ui, icon, label: &str, on: &mut bool| {
                                let state = if *on { tr("activé") } else { tr("désactivé") };
                                let tip = format!("{label} : {state}");
                                let ink = on.then_some(p.accent);
                                *on ^= icons::button_with(ui, icon, &tip, 30.0, ink, *on).clicked();
                            };
                            if can_heard {
                                let label = tr("Mes spectateurs m'entendent toujours");
                                choice(ui, icons::MIC, label, &mut heard);
                            }
                            if can_whisper {
                                let label = tr("Accepter les chuchotements");
                                choice(ui, icons::WHISPER, label, &mut whispers);
                            }
                            if let Some(to) = &mut reach {
                                let mut only = *to == Reach::Channel;
                                let label = tr("Montrer à mon canal seulement");
                                choice(ui, icons::LOCKED, label, &mut only);
                                *to = if only { Reach::Channel } else { Reach::Server };
                            }
                            if can_voice {
                                let label = tr("Partager les voix de mon canal");
                                choice(ui, icons::PEOPLE, label, &mut voices);
                            }
                            if let Some(v) = self.view.as_ref().filter(|_| audience.is_some()) {
                                super::audience::eye(ui, v, v.me, "apercu", true);
                            }
                        }
                        // Le titre prend ce qui reste, et se coupe au besoin.
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(icons::text_sized(icons::SCREEN, "", 18.0, Some(p.accent)));
                            ui.add(egui::Label::new(bold(title, 14.5)).truncate());
                        });
                    });
                });
                if let Some(text) = audience.as_ref().filter(|_| !hidden) {
                    ui.horizontal(|ui| {
                        if let Some(v) = &self.view {
                            super::audience::eye(ui, v, v.me, "apercu", false);
                        }
                        emoji::paragraph(ui, text, 13.0, p.dim);
                    });
                }
                // Réduit, seul un son qui n'arrive pas vaut une deuxième ligne.
                if let Some((text, elsewhere)) = trouble.filter(|t| !hidden || t.1) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(icons::text_sized(icons::VOLUME_OFF, "", 14.0, Some(p.gold)));
                        ui.label(RichText::new(text).size(13.0));
                        all_sound = elsewhere
                            && super::plain(ui, tr("Partager tout le son de l'ordinateur")).clicked();
                    });
                }
                if muted && !hidden {
                    // La hauteur du bouton, pour que le texte soit à son niveau.
                    let row = egui::vec2(ui.available_width(), 34.0);
                    let middle = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(row, middle, |ui| {
                        ui.label(icons::text_sized(icons::VOLUME_OFF, "", 14.0, Some(p.gold)));
                        ui.label(RichText::new(tr("Partage sans son")).size(13.0));
                        unmute = super::plain(ui, tr("Activer le son")).clicked();
                    });
                }
                if let (Some(to), Some(v), false) = (&mut reach, &self.view, hidden) {
                    super::reach::choice(ui, v, to);
                }
                if let (true, Some(v), false) = (can_voice, &self.view, hidden) {
                    let label = tr("Partager les voix de mon canal");
                    let hint = super::reach::voices_hint(v, reach);
                    super::form::toggle(ui, &mut voices, label, hint);
                }
                if can_heard && !hidden {
                    let label = tr("Mes spectateurs m'entendent toujours");
                    let hint = tr("Même quand mon micro est coupé dans le canal");
                    super::form::toggle(ui, &mut heard, label, hint);
                }
                if can_whisper && !hidden {
                    let label = tr("Accepter les chuchotements");
                    let hint = tr("On peut te chuchoter pendant que tu partages ton écran");
                    super::form::toggle(ui, &mut whispers, label, hint);
                }
                if !hidden {
                    match &self.extras.preview {
                        Some((tex, _)) => {
                            let size = tex.size_vec2();
                            let scale =
                                (ui.available_width() / size.x).min(max_h / size.y).min(1.0);
                            ui.vertical_centered(|ui| {
                                let r = ui
                                    .add(
                                        egui::Image::new((tex.id(), size * scale)).corner_radius(14),
                                    )
                                    .on_hover_text(tr(
                                        "Ce que voient les personnes qui regardent ton partage",
                                    ));
                                let inset = self.extras.preview_camera;
                                let joined = self.stage.sharing.as_ref();
                                let joined = joined.is_some_and(|s| s.camera.is_some());
                                let mut camera = egui::Rect::NOTHING;
                                if let Some([x, y, w, h]) = inset.filter(|_| joined) {
                                    camera = egui::Rect::from_min_size(
                                        r.rect.min + egui::vec2(x, y) * r.rect.size(),
                                        egui::vec2(w, h) * r.rect.size(),
                                    );
                                    moved = super::stage::drag_camera(ui, r.rect, camera);
                                }
                                if moved.is_none() && ui.rect_contains_pointer(r.rect) {
                                    change |= edit_badge(ui, r.rect, camera);
                                }
                            });
                        }
                        None => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(tr("Préparation de l'aperçu…")).color(p.dim),
                                );
                            });
                        }
                    }
                }
            });
        ui.add_space(6.0);
        self.set_share_voices(voices);
        if let Some(reach) = reach {
            self.set_share_reach(reach);
        }
        if whispers != self.settings.share_whispers {
            self.settings.share_whispers = whispers;
            self.settings.save();
        }
        if heard != self.settings.stream_voice {
            self.settings.stream_voice = heard;
            self.settings.save();
        }
        if let Some((place, dropped)) = moved {
            self.place_camera(place, dropped);
        }
        if all_sound {
            self.change_share_sound(true);
        } else if unmute {
            self.share_with_sound();
        }
        if stop {
            self.apply(Action::ToggleShare);
        } else if change {
            self.open_share_picker();
        }
    }

    // -----------------------------------------------------------------------
    // Amis, à gauche sur l'accueil
    // -----------------------------------------------------------------------

    pub(super) fn ui_friends(&mut self, ctx: &egui::Context) {
        let p = pal();
        let mut actions: Vec<Action> = Vec::new();
        egui::SidePanel::left("friends")
            .resizable(true)
            .default_width(270.0)
            .width_range(220.0..=(ctx.screen_rect().width() - 66.0 - 420.0).clamp(220.0, 420.0))
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.panel))
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("friends_head")
                    .show_separator_line(false)
                    .exact_height(56.0)
                    .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin { left: 18, right: 10, top: 0, bottom: 0 }))
                    .show_inside(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.label(bold(tr("Amis"), 16.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if Btn::plain(tr("Ajouter")).icon(icons::ADD).small().ui(ui)
                                    .on_hover_text(tr("Ajouter un ami avec son code, même sans serveur commun"))
                                    .clicked()
                                {
                                    actions.push(Action::AskAddFriend);
                                }
                            });
                        });
                    });
                egui::TopBottomPanel::bottom("friends_self")
                    .show_separator_line(false)
                    .frame(egui::Frame::new().fill(p.rail).inner_margin(egui::Margin::symmetric(10, 8)))
                    .show_inside(ui, |ui| {
                        if self.view.is_some() {
                            self.ui_voice_block(ui, &mut actions);
                        } else {
                            let nick = self.settings.nickname.trim().to_string();
                            let tag = format!("#{}", zogmate_proto::tag_of(&self.my_identity));
                            let purse = self.purse();
                            ui.horizontal(|ui| {
                                avatar(ui, &nick, self.my_face(), 34.0, false);
                                let side = purse.as_ref().map_or(0.0, |s| s.width(ui) + 8.0);
                                ui.vertical(|ui| {
                                    ui.set_max_width((ui.available_width() - side - 80.0).max(40.0));
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    emoji::title(ui, &nick, 14.0);
                                    ui.label(RichText::new(&tag).color(p.dim).small());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if icons::button(ui, icons::EDIT, tr("Changer de pseudo")).clicked() {
                                        actions.push(Action::Rename);
                                    }
                                    if icons::button(ui, icons::COPY, tr("Copier mon code ami"))
                                        .on_hover_text(tr("Copier ton code ami : qui le reçoit peut t'ajouter de n'importe où"))
                                        .clicked()
                                    {
                                        actions.push(Action::CopyFriendCode);
                                    }
                                    if purse.is_some_and(|s| s.ui(ui)) {
                                        actions.push(Action::OpenSparks);
                                    }
                                });
                            });
                        }
                    });
                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        self.friends_list(ui, &mut actions);
                    });
                });
            });
        for a in actions {
            self.apply_ctx(ctx, a);
        }
    }

    fn friends_list(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let p = pal();
        let connected = self.view.is_some();
        // Un message privé demande un serveur : ailleurs, le double-clic appelle.
        let can_write = connected && !self.in_call();
        let call_label = if self.in_call() {
            tr("Inviter dans l'appel")
        } else {
            tr("Appeler")
        };
        if let Some(v) = &self.view {
            for id in &v.friend_requests {
                let Some(c) = v.clients.get(id) else { continue };
                if let Some(yes) = friend_ask(ui, &c.nickname, &c.identity) {
                    actions.push(Action::AnswerFriend(*id, yes));
                }
            }
        }
        // Demandes reçues grâce à mon code ami, sans serveur commun.
        for ask in &self.settings.asks {
            if let Some(yes) = friend_ask(ui, &ask.name, &ask.identity) {
                actions.push(Action::AnswerAsk(ask.identity.clone(), yes));
            }
        }
        // Mes demandes sans réponse : personnes pas encore retrouvées, puis
        // celles qui n'ont pas encore accepté.
        for invite in &self.settings.invites {
            let tip = tr(
                "Ta demande partira dès que son application, à jour, sera ouverte. Tu n'as rien \
                 à renvoyer.",
            );
            if awaited_row(ui, &invite.label(), tip) {
                actions.push(Action::DropInvite(invite.code.clone()));
            }
        }
        for f in self.settings.friends.iter().filter(|f| f.awaited()) {
            let tip = tf!(
                "{}#{} n'a pas encore accepté ta demande. Tu n'as rien à renvoyer.",
                f.name,
                f.tag()
            );
            if awaited_row(ui, &f.name, &tip) {
                actions.push(Action::RemoveFriend(f.identity.clone()));
            }
        }
        if self.settings.friends.is_empty() && self.settings.invites.is_empty() {
            ui.add_space((ui.available_height() / 2.0 - 90.0).max(12.0));
            let hint = tr("Échangez vos codes amis, ou clique sur quelqu'un dans un lobby.");
            super::home::nothing(ui, tr("Pas encore d'amis"), hint);
        }
        // En ligne sur ce serveur, puis les autres.
        let online: Vec<(&settings::Friend, Option<&ClientInfo>)> = self
            .settings
            .friends
            .iter()
            .filter(|f| !f.awaited())
            .map(|f| {
                let c = self
                    .view
                    .as_ref()
                    .and_then(|v| v.clients.values().find(|c| c.identity == f.identity));
                (f, c)
            })
            .collect();
        let here = online.iter().filter(|(_, c)| c.is_some()).count();
        if here > 0 {
            ui.add_space(8.0);
            ui.label(theme::title(tf!("En ligne ici · {}", here)));
        }
        for (f, c) in online.iter().filter(|(_, c)| c.is_some()) {
            let (Some(c), Some(v)) = (c, &self.view) else {
                continue;
            };
            let sub = v.channel_name(c.channel);
            let ink = match v.key_of(c) {
                0 => p.text,
                key => v.role_color(key),
            };
            let face = v.face(&c.identity);
            let r = person_row(ui, &c.nickname, face, ink, &sub, false, Some(true));
            if !self.in_call() && call_button(ui, &r, tr("Appeler")) {
                actions.push(Action::Call(f.identity.clone()));
            }
            let r = r
                .on_hover_text(tf!("{}#{}\nClic : message privé", c.nickname, f.tag()))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.clicked() {
                shield_from_double_click(&r);
                actions.push(Action::OpenDm(c.id));
            }
            r.context_menu(|ui| {
                ui.label(
                    RichText::new(format!("{}#{}", c.nickname, f.tag()))
                        .color(p.dim)
                        .small(),
                );
                if icons::item(ui, icons::MAIL, tr("Message privé")).clicked() {
                    actions.push(Action::OpenDm(c.id));
                    ui.close();
                }
                if c.channel != v.my_channel()
                    && icons::line(ui, tr("Rejoindre son canal")).clicked()
                {
                    actions.push(Action::Join(c.channel));
                    ui.close();
                }
                if !self.in_call()
                    && icons::item(ui, icons::CALL, tr("Appeler"))
                        .on_hover_text(tr("Appel direct, sans passer par un serveur"))
                        .clicked()
                {
                    actions.push(Action::Call(f.identity.clone()));
                    ui.close();
                }
                if icons::line(ui, tr("Retirer des amis")).clicked() {
                    actions.push(Action::RemoveFriend(f.identity.clone()));
                    ui.close();
                }
            });
        }
        let away = online.len() - here;
        if away > 0 {
            ui.add_space(8.0);
            if connected {
                ui.label(theme::title(tf!("Ailleurs ou hors ligne · {}", away)));
            }
        }
        for (f, _) in online.iter().filter(|(_, c)| c.is_none()) {
            let sub = if f.pending && f.rendezvous.is_empty() {
                tr("Demande envoyée").to_string()
            } else if f.last_server_name.is_empty() {
                format!("#{}", f.tag())
            } else {
                tf!("vu sur {} · {}", f.last_server_name, fmt_time(f.last_seen))
            };
            let r = person_row(
                ui,
                &f.name,
                Face::default(),
                p.dim,
                &sub,
                false,
                Some(false),
            );
            if call_button(ui, &r, call_label) {
                actions.push(Action::Call(f.identity.clone()));
            }
            let elsewhere = !f.last_server.is_empty()
                && self
                    .view
                    .as_ref()
                    .is_none_or(|v| v.address != f.last_server);
            let tip = if can_write {
                tf!("{}#{}\nClic : message privé", f.name, f.tag())
            } else {
                let what = if self.in_call() {
                    tr("l'inviter dans l'appel")
                } else {
                    tr("l'appeler directement")
                };
                tf!("{}#{}\nDouble-clic : {}", f.name, f.tag(), what)
            };
            let r = r
                .on_hover_text(tip)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.double_clicked() && !can_write {
                actions.push(Action::Call(f.identity.clone()));
            } else if r.clicked() {
                if can_write {
                    shield_from_double_click(&r);
                }
                actions.push(Action::WriteTo(f.identity.clone()));
            }
            r.context_menu(|ui| {
                ui.label(
                    RichText::new(format!("{}#{}", f.name, f.tag()))
                        .color(p.dim)
                        .small(),
                );
                if can_write && icons::item(ui, icons::MAIL, tr("Message privé")).clicked() {
                    actions.push(Action::WriteTo(f.identity.clone()));
                    ui.close();
                }
                if icons::line(ui, call_label)
                    .on_hover_text(tr(
                        "Appel direct, chiffré de bout en bout, sans passer par un serveur",
                    ))
                    .clicked()
                {
                    actions.push(Action::Call(f.identity.clone()));
                    ui.close();
                }
                if elsewhere
                    && icons::line(ui, tf!("Aller sur {}", f.last_server_name))
                        .on_hover_text(tr("Dernier serveur où cet ami a été vu"))
                        .clicked()
                {
                    actions.push(Action::ConnectTo(f.last_server.clone()));
                    ui.close();
                }
                if icons::line(ui, tr("Retirer des amis")).clicked() {
                    actions.push(Action::RemoveFriend(f.identity.clone()));
                    ui.close();
                }
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Réglages du serveur (administrateur)
// ---------------------------------------------------------------------------

/// Prépare l'image d'un serveur : carré de 128 pixels, en PNG, dans un
/// fichier temporaire prêt à être envoyé.
pub fn prepare_icon(source: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let bytes = std::fs::read(source).map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&bytes)
        .map_err(|_| tr("ce fichier n'est pas une image lisible").to_string())?;
    let img = img.resize_to_fill(128, 128, image::imageops::FilterType::Lanczos3);
    let dir = net::config_dir().join("cache");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("icone-serveur.png");
    img.save_with_format(&path, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Barres de titre aux couleurs du thème
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub(super) fn tint_titlebars() {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::EnumThreadWindows;

    unsafe extern "system" fn tint(hwnd: HWND, _: LPARAM) -> BOOL {
        let p = pal();
        let colorref = |c: Color32| (c.r() as u32) | ((c.g() as u32) << 8) | ((c.b() as u32) << 16);
        // 20 : mode sombre (Windows 10 et 11). 34, 35, 36 : couleurs de la
        // bordure, de la barre et du titre (Windows 11 ; ignorés avant).
        let dark = p.dark as i32;
        unsafe {
            DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const _, 4);
            for (attr, color) in [(34u32, p.rail), (35, p.rail), (36, p.strong)] {
                let value = colorref(color);
                DwmSetWindowAttribute(hwnd, attr, &value as *const u32 as *const _, 4);
            }
        }
        1
    }
    // L'application et la fenêtre des partages sont sur ce même fil.
    unsafe {
        EnumThreadWindows(GetCurrentThreadId(), Some(tint), 0);
    }
}

#[cfg(not(windows))]
pub(super) fn tint_titlebars() {}

/// Une carte en haut de la fenêtre : quelqu'un demande mon attention. Renvoie
/// vrai quand on clique sur son bouton.
/// Vrai si on a cliqué sur son bouton, puis sur le reste de la carte.
fn notice(ctx: &egui::Context, icon: &str, title: &str, text: &str, action: &str) -> (bool, bool) {
    let p = pal();
    let mut done = false;
    let card = egui::Area::new(egui::Id::new(("carte", icon)))
        .sense(egui::Sense::click())
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-18.0, 70.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::floating())
                .corner_radius(20)
                .inner_margin(16)
                .shadow(theme::shadow())
                .show(ui, |ui| {
                    ui.set_width(330.0);
                    ui.horizontal(|ui| {
                        let size = egui::Vec2::splat(44.0);
                        let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        ui.painter().circle_filled(at.center(), 22.0, p.accent);
                        icons::paint(ui.painter(), icon, at.center(), 24.0, theme::INK);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.set_max_width(190.0);
                            emoji::title(ui, title, 15.5);
                            if !text.is_empty() {
                                emoji::paragraph(ui, text, 14.0, p.text);
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            done = Btn::plain(action).small().show(ui);
                        });
                    });
                });
        });
    let r = card
        .response
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    (done, r.clicked())
}

/// Ligne d'ami qu'on vient de cliquer, et quand.
type Clicked = (egui::Rect, std::time::Instant);

fn shield_id() -> egui::Id {
    egui::Id::new("ami-clique")
}

/// La conversation remplace la liste dès le premier clic : le second d'un
/// double-clic, par habitude, tomberait sur le canal arrivé à sa place.
fn shield_from_double_click(r: &egui::Response) {
    let clicked: Clicked = (r.rect, std::time::Instant::now());
    r.ctx.data_mut(|d| d.insert_temp(shield_id(), clicked));
}

/// Retient ce second clic, là où était la ligne et le temps d'un double-clic.
pub(super) fn friend_shield(ctx: &egui::Context) {
    let Some((rect, at)) = ctx.data(|d| d.get_temp::<Clicked>(shield_id())) else {
        return;
    };
    if at.elapsed() >= super::chat::DOUBLE_CLICK {
        ctx.data_mut(|d| d.remove::<Clicked>(shield_id()));
        return;
    }
    ctx.request_repaint_after(super::chat::DOUBLE_CLICK.saturating_sub(at.elapsed()));
    egui::Area::new(shield_id())
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(rect.size(), egui::Sense::click_and_drag());
        });
}

/// Une demande d'ami sans réponse. Vrai si on l'annule.
fn awaited_row(ui: &mut egui::Ui, name: &str, tip: &str) -> bool {
    let sub = tr("En attente");
    let row = person_row(ui, name, Face::default(), pal().dim, sub, false, None);
    let label = tr("Annuler la demande");
    let mut cancel = end_button(ui, &row, icons::CLOSE, label);
    row.on_hover_text(tip).context_menu(|ui| {
        if icons::line(ui, label).clicked() {
            cancel = true;
            ui.close();
        }
    });
    cancel
}

/// Le bouton d'appel au bout de la ligne d'un ami.
fn call_button(ui: &mut egui::Ui, row: &egui::Response, tip: &str) -> bool {
    end_button(ui, row, icons::CALL, tip)
}

fn end_button(ui: &mut egui::Ui, row: &egui::Response, icon: &str, tip: &str) -> bool {
    let at = egui::pos2(row.rect.right() - 24.0, row.rect.center().y);
    let rect = egui::Rect::from_center_size(at, egui::Vec2::splat(36.0));
    let r = ui.interact(rect, row.id.with("bout"), egui::Sense::click());
    if r.hovered() || r.has_focus() {
        ui.painter().circle_filled(at, 18.0, pal().hover);
    }
    let ink = if r.hovered() { pal().strong } else { pal().dim };
    icons::paint(ui.painter(), icon, at, 18.0, ink);
    r.on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// « Untel veut t'ajouter en ami » : la réponse, quand on la donne.
fn friend_ask(ui: &mut egui::Ui, name: &str, identity: &str) -> Option<bool> {
    let mut answer = None;
    ui.add_space(6.0);
    egui::Frame::new()
        .fill(pal().raised)
        .corner_radius(18)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let tag = zogmate_proto::tag_of(identity);
            ui.add(egui::Label::new(tf!("{}#{} veut t'ajouter en ami.", name, tag)).wrap());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if Btn::main(tr("Accepter")).small().show(ui) {
                    answer = Some(true);
                }
                if Btn::quiet(tr("Refuser")).small().show(ui) {
                    answer = Some(false);
                }
            });
        });
    answer
}

/// Pourquoi un tag court ne désigne personne.
#[derive(Debug, PartialEq, Eq)]
pub enum NotFound {
    /// Le tag seul : trop court pour être sûr de la personne.
    NameMissing,
    Nobody,
    Several,
}

/// Un pseudo sans le « (2) » que le serveur ajoute quand il est déjà pris.
fn own_name(nickname: &str) -> &str {
    let cut = nickname.strip_suffix(')').and_then(|n| n.rsplit_once(" ("));
    match cut {
        Some((name, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => nickname,
    }
}

/// La personne désignée par `Pseudo#TAG`. Il faut les deux, et qu'une seule
/// personne réponde : on ne choisit pas à la place de qui demande.
pub fn by_tag<'a>(
    input: &str,
    people: impl Iterator<Item = &'a ClientInfo>,
) -> Result<ClientId, NotFound> {
    let (name, tag) = input.trim().rsplit_once('#').unwrap_or(("", input));
    let (name, tag) = (
        name.trim().to_lowercase(),
        zogmate_proto::normalize_tag(tag),
    );
    if name.is_empty() {
        return Err(NotFound::NameMissing);
    }
    let named = |c: &ClientInfo| {
        let shown = c.nickname.to_lowercase();
        shown == name || own_name(&shown) == name
    };
    let mut found = people.filter(|c| zogmate_proto::tag_of(&c.identity) == tag && named(c));
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one.id),
        (Some(_), Some(_)) => Err(NotFound::Several),
        (None, _) => Err(NotFound::Nobody),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: ClientId, nickname: &str, identity: &str) -> ClientInfo {
        ClientInfo {
            id,
            nickname: nickname.into(),
            channel: 1,
            muted: false,
            deafened: false,
            role: Default::default(),
            sharing: false,
            identity: identity.into(),
        }
    }

    /// Le temps d'une animation de poke, sa bulle attend sans rien perdre du sien.
    #[test]
    fn a_waiting_poke_keeps_all_its_time() {
        let waited = Duration::from_millis(1300);
        let mut extras = Extras {
            poke: Some(PokeBanner {
                who: Some(2),
                from: "Léa".into(),
                message: String::new(),
                at: Instant::now().checked_sub(waited).unwrap(),
            }),
            ..Default::default()
        };
        let (_, _, age, _) = extras.poke_note().unwrap();
        assert!(age >= 1.3);
        extras.hold_poke(Duration::from_secs_f32(age));
        let (_, _, age, left) = extras.poke_note().unwrap();
        assert!(age < 0.5 && left > POKE_LIFE.as_secs_f32() - 0.5);
    }

    #[test]
    fn a_short_tag_needs_the_name() {
        let (lea, bob) = ("a3f09c1b77e2", "b3f09c1b77e2");
        let tag = zogmate_proto::tag_of(lea);
        let mut all = vec![person(1, "Léa", lea), person(2, "Bob", bob)];
        let ask = |all: &[ClientInfo], text: String| by_tag(&text, all.iter());
        assert_eq!(ask(&all, format!(" léa#{} ", tag.to_lowercase())), Ok(1));
        for alone in [tag.clone(), format!("#{tag}")] {
            assert_eq!(ask(&all, alone), Err(NotFound::NameMissing));
        }
        // Le bon tag avec un autre pseudo, ou l'inverse : personne.
        assert_eq!(ask(&all, format!("Bob#{tag}")), Err(NotFound::Nobody));
        all[0].nickname = "Léa (2)".into();
        assert_eq!(ask(&all, format!("Léa#{tag}")), Ok(1));
        // Quelqu'un d'autre a le même tag, et a copié le pseudo.
        all.push(person(3, "Léa", "a3f09c1b0000"));
        assert_eq!(ask(&all, format!("Léa#{tag}")), Err(NotFound::Several));
    }
}

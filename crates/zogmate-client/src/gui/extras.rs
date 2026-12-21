//! Compléments de l'interface : amis à gauche, pokes, collage, émojis, GIF,
//! aperçu du partage d'écran, réglages du serveur, barre de titre.

use super::i18n::tr;
use super::theme::{self, bold, pal};
use super::{Action, App, Page, avatar, fmt_time, ghost, person_row, settings, tinted};
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zogmate_client::net;
use zogmate_client::sounds::Sound;
use zogmate_proto::{ClientInfo, FileInfo, RolePerms, ServerSettings};

/// Au-delà, un texte collé part comme fichier `message.txt` (comme sur Discord).
const LONG_PASTE: usize = 1800;
const GIF_MAX: u64 = 12 * 1024 * 1024;

struct PokeBanner {
    from: String,
    message: String,
    at: Instant,
}

#[derive(Default)]
pub struct Extras {
    /// Texture de l'aperçu de mon partage d'écran et sa version.
    pub preview: Option<(egui::TextureHandle, u64)>,
    hide_preview: bool,
    poke: Option<PokeBanner>,
    /// Tremblement de la fenêtre : début et position d'origine.
    shake: Option<(Instant, egui::Pos2)>,
    /// Thème déjà appliqué à la barre de titre.
    titlebar: String,
    paste_down: bool,
    /// La zone de saisie du tchat a le focus.
    pub chat_focused: bool,
    /// Ma collection de GIF (chargée à l'ouverture du sélecteur).
    gifs: Option<Vec<(PathBuf, Arc<[u8]>)>>,
}

fn gif_dir() -> PathBuf {
    net::config_dir().join("gifs")
}

/// Dossier des fichiers créés pour un collage (vidé à chaque démarrage).
fn paste_dir() -> PathBuf {
    net::config_dir().join("cache").join("collage")
}

impl App {
    // -----------------------------------------------------------------------
    // Suivi à chaque image : barre de titre, tremblement, collage
    // -----------------------------------------------------------------------

    pub(super) fn extras_tick(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.extras.titlebar != self.settings.theme {
            if self.extras.titlebar.is_empty() {
                // Premier passage : on en profite pour vider les anciens collages.
                let _ = std::fs::remove_dir_all(paste_dir());
            }
            self.extras.titlebar = self.settings.theme.clone();
            let p = pal();
            tint_titlebar(frame, p.rail, p.strong, p.dark);
        }

        // Tremblement de la fenêtre après un poke.
        if let Some((start, origin)) = self.extras.shake {
            let t = start.elapsed().as_secs_f32();
            if t > 0.7 {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(origin));
                self.extras.shake = None;
            } else {
                let strength = 12.0 * (1.0 - t / 0.7);
                let offset = egui::vec2(
                    (t * 95.0).sin() * strength,
                    (t * 71.0).cos() * strength * 0.6,
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(origin + offset));
                ctx.request_repaint();
            }
        }

        let in_chat = self.page == Page::Server
            && self.extras.chat_focused
            && matches!(self.dialog, super::Dialog::None)
            && !self.settings_open;
        // Un texte très long collé dans le tchat part comme fichier texte.
        if in_chat {
            let mut long: Option<String> = None;
            ctx.input_mut(|i| {
                i.events.retain(|e| match e {
                    egui::Event::Paste(text) if text.chars().count() > LONG_PASTE => {
                        long = Some(text.clone());
                        false
                    }
                    _ => true,
                })
            });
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
            self.paste_clipboard(false);
        }
    }

    // -----------------------------------------------------------------------
    // Collage
    // -----------------------------------------------------------------------

    fn paste_file(name: &str) -> Option<PathBuf> {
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
                self.toast(
                    tr("Texte long : envoyé comme fichier « message.txt »."),
                    false,
                );
            }
            Err(e) => self.toast(tf!("Collage impossible : {}", e), true),
        }
    }

    /// Envoie ce que contient le presse-papiers : fichiers copiés, image, et
    /// (si `with_text`) texte. Sans `with_text`, le texte est laissé à la
    /// zone de saisie, qui le colle elle-même.
    pub(super) fn paste_clipboard(&mut self, with_text: bool) {
        let mut clipboard = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                if with_text {
                    self.toast(tf!("Presse-papiers inaccessible : {}", e), true);
                }
                return;
            }
        };
        if !with_text && clipboard.get_text().is_ok_and(|t| !t.is_empty()) {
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
            return;
        }
        if with_text {
            match clipboard.get_text() {
                Ok(text) if text.chars().count() > LONG_PASTE => self.send_text_file(&text),
                Ok(text) if !text.is_empty() => {
                    self.chat_input.push_str(&text);
                    if self.chat_input.chars().count() > 2000 {
                        self.chat_input = self.chat_input.chars().take(2000).collect();
                    }
                }
                _ => self.toast(
                    tr("Le presse-papiers ne contient ni image, ni fichier, ni texte."),
                    false,
                ),
            }
        }
    }

    // -----------------------------------------------------------------------
    // GIF
    // -----------------------------------------------------------------------

    /// Garde un GIF reçu dans ma collection.
    pub(super) fn keep_gif(&mut self, file: &FileInfo) {
        let src = Self::cache_path(file);
        let name: String = file
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let name = if name.to_lowercase().ends_with(".gif") {
            name
        } else {
            format!("{name}.gif")
        };
        let ok = std::fs::create_dir_all(gif_dir()).is_ok()
            && std::fs::copy(
                &src,
                gif_dir().join(format!("{}-{name}", &file.id[..file.id.len().min(6)])),
            )
            .is_ok();
        self.extras.gifs = None;
        if ok {
            self.toast(
                tr("GIF ajouté à votre collection (bouton GIF du tchat)."),
                false,
            );
        } else {
            self.toast(tr("Impossible d'enregistrer ce GIF."), true);
        }
    }

    /// Bouton « GIF » du tchat. Renvoie le GIF choisi, à envoyer.
    pub(super) fn gif_button(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let p = pal();
        let mut chosen = None;
        let mut add = false;
        let mut remove: Option<PathBuf> = None;
        let config = egui::containers::menu::MenuConfig::default()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let button = egui::Button::new(bold(tr("GIF"), 11.5).color(p.dim));
        let (response, inner) = egui::containers::menu::MenuButton::from_button(button)
            .config(config)
            .ui(ui, |ui| {
                ui.set_min_width(396.0);
                ui.set_max_width(396.0);
                ui.horizontal(|ui| {
                    ui.label(bold(tr("Mes GIF"), 15.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("➕  Ajouter…")).on_hover_text(tr("Ajouter des fichiers .gif à votre collection")).clicked() {
                            add = true;
                        }
                    });
                });
                let gifs = self.extras.gifs.get_or_insert_with(load_gifs);
                if gifs.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                tr("Votre collection est vide. Ajoutez des fichiers .gif, ou faites un clic droit \
                                 sur un GIF reçu puis « Ajouter à mes GIF »."),
                            )
                            .color(p.dim),
                        )
                        .wrap(),
                    );
                }
                egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                    for row in gifs.chunks(3) {
                        ui.horizontal(|ui| {
                            for (path, bytes) in row {
                                let uri = format!("bytes://gif-{}", path.display());
                                let (rect, r) = ui.allocate_exact_size(egui::vec2(124.0, 96.0), egui::Sense::click());
                                ui.painter().rect_filled(rect, 8.0, if r.hovered() { p.hover } else { p.raised });
                                egui::Image::from_bytes(uri, bytes.clone())
                                    .corner_radius(6)
                                    .maintain_aspect_ratio(true)
                                    .fit_to_exact_size(rect.shrink(3.0).size())
                                    .paint_at(ui, rect.shrink(3.0));
                                if r.hovered() {
                                    ui.painter().rect_stroke(rect, 8.0, egui::Stroke::new(2.0_f32, p.accent), egui::StrokeKind::Inside);
                                }
                                if r.clicked() {
                                    chosen = Some(path.clone());
                                }
                                r.context_menu(|ui| {
                                    if ui.button(tr("Retirer de ma collection")).clicked() {
                                        remove = Some(path.clone());
                                        ui.close();
                                    }
                                });
                            }
                        });
                    }
                });
                if chosen.is_some() {
                    ui.close();
                }
            });
        let _ = inner;
        response.on_hover_text(tr("Envoyer un GIF de votre collection"));
        if add
            && let Some(paths) = rfd::FileDialog::new()
                .set_title(tr("Ajouter des GIF"))
                .add_filter(tr("GIF"), &["gif"])
                .pick_files()
        {
            let _ = std::fs::create_dir_all(gif_dir());
            for src in paths {
                if let Some(name) = src.file_name() {
                    let _ = std::fs::copy(&src, gif_dir().join(name));
                }
            }
            self.extras.gifs = None;
        }
        if let Some(path) = remove {
            let _ = std::fs::remove_file(path);
            self.extras.gifs = None;
        }
        chosen
    }

    // -----------------------------------------------------------------------
    // Poke
    // -----------------------------------------------------------------------

    pub(super) fn receive_poke(&mut self, from: String, message: String) {
        if !self.settings.accept_pokes {
            return;
        }
        self.controls.play(Sound::Poke);
        let ctx = self.ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
            egui::UserAttentionType::Critical,
        ));
        if self.settings.poke_shake && self.extras.shake.is_none() {
            let free = ctx.input(|i| {
                let v = i.viewport();
                v.maximized != Some(true) && v.fullscreen != Some(true) && v.minimized != Some(true)
            });
            if let (true, Some(rect)) = (free, ctx.input(|i| i.viewport().outer_rect)) {
                self.extras.shake = Some((Instant::now(), rect.min));
            }
        }
        if let Some(v) = &mut self.view {
            let text = if message.is_empty() {
                tf!("👉 {} vous a poké", from)
            } else {
                tf!("👉 {} vous a poké : {}", from, message)
            };
            v.channel_log.push(super::Line::Info(text));
        }
        self.extras.poke = Some(PokeBanner {
            from,
            message,
            at: Instant::now(),
        });
        ctx.request_repaint();
    }

    pub(super) fn ui_poke_banner(&mut self, ctx: &egui::Context) {
        let Some(b) = &self.extras.poke else { return };
        if b.at.elapsed() > Duration::from_secs(12) {
            self.extras.poke = None;
            return;
        }
        let p = pal();
        let mut close = false;
        egui::Area::new(egui::Id::new("poke_banner"))
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(theme::mix(p.panel, p.accent, 0.30))
                    .stroke(egui::Stroke::new(2.0_f32, p.accent))
                    .corner_radius(14)
                    .inner_margin(egui::Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("👉").size(30.0));
                            ui.vertical(|ui| {
                                ui.label(bold(tf!("{} vous a poké !", b.from), 17.0));
                                if !b.message.is_empty() {
                                    ui.add(
                                        egui::Label::new(RichText::new(&b.message).color(p.text))
                                            .wrap(),
                                    );
                                }
                            });
                            ui.add_space(8.0);
                            if tinted(
                                ui,
                                true,
                                p.accent,
                                egui::Button::new(RichText::new(tr("OK")).color(Color32::WHITE)),
                            )
                            .clicked()
                            {
                                close = true;
                            }
                        });
                    });
            });
        if close {
            self.extras.poke = None;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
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
        if let Ok(view) = session.preview.lock()
            && view.width > 0
            && self
                .extras
                .preview
                .as_ref()
                .is_none_or(|(_, ver)| *ver != view.version)
        {
            let img =
                egui::ColorImage::from_rgba_unmultiplied([view.width, view.height], &view.rgba);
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
        // Aperçu plus petit quand on regarde aussi d'autres partages.
        let watching = self.view.as_ref().is_some_and(|v| !v.watching.is_empty());
        let max_h = if watching { 110.0 } else { 220.0 };
        egui::Frame::new()
            .fill(p.panel)
            .corner_radius(12)
            .stroke(egui::Stroke::new(1.0_f32, p.line))
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("●").color(p.red));
                    let (title, sound) = match &self.stage.sharing {
                        Some((title, sound)) => (tf!("Vous partagez : {}", title), *sound),
                        None => (tr("Vous partagez votre écran").to_string(), false),
                    };
                    ui.add(egui::Label::new(bold(title, 14.5)).truncate());
                    if sound {
                        ui.label(RichText::new(tr("🔊 avec le son")).color(p.dim).size(12.5));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if tinted(
                            ui,
                            true,
                            p.red,
                            egui::Button::new(RichText::new(tr("Arrêter")).color(Color32::WHITE)),
                        )
                        .clicked()
                        {
                            stop = true;
                        }
                        let label = if self.extras.hide_preview {
                            tr("Afficher l'aperçu")
                        } else {
                            tr("Masquer l'aperçu")
                        };
                        if ui.button(label).clicked() {
                            self.extras.hide_preview = !self.extras.hide_preview;
                        }
                    });
                });
                if !self.extras.hide_preview {
                    match &self.extras.preview {
                        Some((tex, _)) => {
                            let size = tex.size_vec2();
                            let scale =
                                (ui.available_width() / size.x).min(max_h / size.y).min(1.0);
                            ui.vertical_centered(|ui| {
                                ui.add(egui::Image::new((tex.id(), size * scale)).corner_radius(6))
                                    .on_hover_text(tr(
                                        "Ce que voient les personnes qui regardent votre partage",
                                    ));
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
        if stop {
            self.apply(Action::ToggleShare);
        }
    }

    // -----------------------------------------------------------------------
    // Amis, à gauche sur l'accueil
    // -----------------------------------------------------------------------

    pub(super) fn ui_friends(&mut self, ctx: &egui::Context) {
        let p = pal();
        let mut actions: Vec<Action> = Vec::new();
        let me_talking = self
            .controls
            .transmitting
            .load(std::sync::atomic::Ordering::Relaxed);
        egui::SidePanel::left("friends")
            .resizable(true)
            .default_width(270.0)
            .min_width(220.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.panel))
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("friends_head")
                    .show_separator_line(false)
                    .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(12, 10)))
                    .show_inside(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(bold(tr("Amis"), 16.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if tinted(ui, true, p.raised, egui::Button::new(tr("➕  Ajouter")))
                                    .on_hover_text(tr("Ajouter un ami avec son tag (PSEUDO#TAG)"))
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
                        if let Some(v) = &self.view {
                            // Toujours en vocal : rappel du serveur et retour en un clic.
                            let name = v.name.clone();
                            let channel = v.channel_name(v.my_channel());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("●").color(p.green));
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.add(egui::Label::new(bold(tr("Connecté en vocal"), 12.5).color(p.green)).truncate());
                                    ui.add(egui::Label::new(RichText::new(tf!("{} · # {}", name, channel)).color(p.dim).small()).truncate());
                                });
                            });
                            if tinted(ui, true, p.raised, egui::Button::new(tr("Revenir au serveur")).min_size(egui::vec2(ui.available_width(), 26.0))).clicked() {
                                actions.push(Action::OpenServer);
                            }
                            ui.add_space(4.0);
                            self.ui_self_bar(ui, me_talking, &mut actions);
                        } else {
                            let nick = self.settings.nickname.trim().to_string();
                            let tag = format!("#{}", zogmate_proto::tag_of(&self.my_identity));
                            ui.horizontal(|ui| {
                                avatar(ui, &nick, 34.0, false);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.add(egui::Label::new(bold(nick.as_str(), 14.0)).truncate());
                                    ui.label(RichText::new(&tag).color(p.dim).small());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if tinted(ui, true, p.raised, egui::Button::new(tr("Copier")))
                                        .on_hover_text(tr("Copier votre tag « pseudo#TAG » pour le donner à vos amis"))
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(format!("{nick}{tag}"));
                                        actions.push(Action::Toast(tr("Tag copié.").into()));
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
        let call_label = if self.in_call() {
            tr("📞  Inviter dans l'appel")
        } else {
            tr("📞  Appeler")
        };
        if let Some(v) = &self.view {
            for id in &v.friend_requests {
                let Some(c) = v.clients.get(id) else { continue };
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme::mix(p.panel, p.accent, 0.18))
                    .corner_radius(10)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(tf!(
                                "{}#{} veut vous ajouter en ami.",
                                c.nickname,
                                zogmate_proto::tag_of(&c.identity)
                            ))
                            .wrap(),
                        );
                        ui.horizontal(|ui| {
                            let ok = egui::Button::new(
                                RichText::new(tr("Accepter")).color(Color32::WHITE),
                            );
                            if tinted(ui, true, p.accent, ok).clicked() {
                                actions.push(Action::AnswerFriend(*id, true));
                            }
                            if ui.button(tr("Refuser")).clicked() {
                                actions.push(Action::AnswerFriend(*id, false));
                            }
                        });
                    });
            }
        }
        if self.settings.friends.is_empty() {
            ui.add_space(10.0);
            ui.add(
                egui::Label::new(
                    RichText::new(tr(
                        "Pas encore d'amis. Sur un serveur, faites un clic droit sur \
                             quelqu'un puis « Ajouter en ami », ou saisissez son tag.",
                    ))
                    .color(p.dim),
                )
                .wrap(),
            );
        }
        // En ligne sur ce serveur, puis les autres.
        let online: Vec<(&settings::Friend, Option<&ClientInfo>)> = self
            .settings
            .friends
            .iter()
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
            ui.label(
                RichText::new(tf!("EN LIGNE ICI · {}", here))
                    .color(p.dim)
                    .small(),
            );
        }
        for (f, c) in online.iter().filter(|(_, c)| c.is_some()) {
            let (Some(c), Some(v)) = (c, &self.view) else {
                continue;
            };
            let sub = v.channel_name(c.channel);
            let r = person_row(ui, &c.nickname, &sub, true, Some(true));
            if r.double_clicked() {
                actions.push(Action::OpenDm(c.id));
            }
            r.context_menu(|ui| {
                ui.label(
                    RichText::new(format!("{}#{}", c.nickname, f.tag()))
                        .color(p.dim)
                        .small(),
                );
                if ui.button(tr("✉  Message privé")).clicked() {
                    actions.push(Action::OpenDm(c.id));
                    ui.close();
                }
                if c.channel != v.my_channel() && ui.button(tr("Rejoindre son canal")).clicked() {
                    actions.push(Action::Join(c.channel));
                    ui.close();
                }
                if !self.in_call()
                    && ui
                        .button(tr("📞  Appeler"))
                        .on_hover_text(tr("Appel direct, sans passer par un serveur"))
                        .clicked()
                {
                    actions.push(Action::Call(f.identity.clone()));
                    ui.close();
                }
                if ui.button(tr("Retirer des amis")).clicked() {
                    actions.push(Action::RemoveFriend(f.identity.clone()));
                    ui.close();
                }
            });
        }
        let away = online.len() - here;
        if away > 0 {
            ui.add_space(8.0);
            let title = if connected {
                tr("AILLEURS OU HORS LIGNE")
            } else {
                tr("AMIS")
            };
            ui.label(
                RichText::new(tf!("{} · {}", title, away))
                    .color(p.dim)
                    .small(),
            );
        }
        for (f, _) in online.iter().filter(|(_, c)| c.is_none()) {
            let sub = if f.last_server_name.is_empty() {
                format!("#{}", f.tag())
            } else {
                tf!("vu sur {} · {}", f.last_server_name, fmt_time(f.last_seen))
            };
            let r = person_row(ui, &f.name, &sub, true, Some(false));
            let elsewhere = !f.last_server.is_empty()
                && self
                    .view
                    .as_ref()
                    .is_none_or(|v| v.address != f.last_server);
            let r = r.on_hover_text(tf!(
                "{}#{}\nDouble-clic : {}",
                f.name,
                f.tag(),
                if self.in_call() {
                    tr("l'inviter dans l'appel")
                } else {
                    tr("l'appeler directement")
                }
            ));
            if r.double_clicked() {
                actions.push(Action::Call(f.identity.clone()));
            }
            r.context_menu(|ui| {
                ui.label(
                    RichText::new(format!("{}#{}", f.name, f.tag()))
                        .color(p.dim)
                        .small(),
                );
                if ui
                    .button(call_label)
                    .on_hover_text(tr(
                        "Appel direct, chiffré de bout en bout, sans passer par un serveur",
                    ))
                    .clicked()
                {
                    actions.push(Action::Call(f.identity.clone()));
                    ui.close();
                }
                if elsewhere
                    && ui
                        .button(tf!("Aller sur {}", f.last_server_name))
                        .on_hover_text(tr("Dernier serveur où cet ami a été vu"))
                        .clicked()
                {
                    actions.push(Action::ConnectTo(f.last_server.clone()));
                    ui.close();
                }
                if ui.button(tr("Retirer des amis")).clicked() {
                    actions.push(Action::RemoveFriend(f.identity.clone()));
                    ui.close();
                }
            });
        }
    }
}

fn load_gifs() -> Vec<(PathBuf, Arc<[u8]>)> {
    let mut out = Vec::new();
    let Ok(dir) = std::fs::read_dir(gif_dir()) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif")))
        .collect();
    paths.sort();
    for path in paths.into_iter().take(60) {
        let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= GIF_MAX);
        if small && let Ok(bytes) = std::fs::read(&path) {
            out.push((path, bytes.into()));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Émojis
// ---------------------------------------------------------------------------

const EMOJIS: &[(&str, &str)] = &[
    (
        "Visages",
        "😀 😁 😂 😃 😄 😅 😆 😉 😊 😋 😎 😍 😘 😜 😝 😐 😒 😓 😔 😕 😖 😞 😠 😡 😢 😭 😨 😱 😳 😴 😷 😇 😈 👿 💀 👻 👽 💩",
    ),
    (
        "Gestes",
        "👍 👎 👌 👊 ✊ ✌ 👋 👏 🙏 💪 👉 👈 👆 👇 🙌 👀 💋 👑",
    ),
    (
        "Cœurs et symboles",
        "❤ 💔 💕 💖 💙 💚 💛 💜 ⭐ ✨ 🔥 💥 💯 ✔ ❌ ❗ ❓ 💤 💬 🎵 🎶",
    ),
    (
        "Jeux et fêtes",
        "🎮 🎲 🎯 🏆 🎉 🎁 🎂 🍺 🍻 🍕 🍔 ☕ 🚀 💣 💰 💡 📷 🎧 🎤 ⚽ 🏀",
    ),
    (
        "Animaux et nature",
        "🐶 🐱 🐭 🐰 🐻 🐼 🐸 🐵 🐔 🐧 🐢 🐍 🐟 🐝 🌙 ☀ ⚡ ❄ 🌈 🌹 🍀",
    ),
];

/// Bouton « émoji » du tchat. Renvoie l'émoji choisi.
pub fn emoji_button(ui: &mut egui::Ui) -> Option<&'static str> {
    let p = pal();
    let mut chosen = None;
    let config = egui::containers::menu::MenuConfig::default()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let button = egui::Button::new(RichText::new("😀").size(16.0));
    let (response, _) = egui::containers::menu::MenuButton::from_button(button)
        .config(config)
        .ui(ui, |ui| {
            ui.set_min_width(330.0);
            ui.set_max_width(330.0);
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for (title, list) in EMOJIS {
                        ui.label(RichText::new(tr(title).to_uppercase()).color(p.dim).small());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                            for e in list.split(' ') {
                                let b = egui::Button::new(RichText::new(e).size(20.0))
                                    .min_size(egui::vec2(34.0, 34.0));
                                if tinted(ui, true, Color32::TRANSPARENT, b).clicked() {
                                    chosen = Some(e);
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
        });
    response.on_hover_text(tr("Émojis"));
    chosen
}

// ---------------------------------------------------------------------------
// Réglages du serveur (administrateur)
// ---------------------------------------------------------------------------

/// Ce que l'administrateur demande pour l'image du serveur.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconAction {
    None,
    Pick,
    Remove,
}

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

/// Renvoie vrai quand l'administrateur enregistre.
pub fn server_settings_ui(
    ui: &mut egui::Ui,
    s: &mut ServerSettings,
    tab: &mut usize,
    keep: &mut bool,
    icon: Option<&egui::TextureHandle>,
    icon_action: &mut IconAction,
) -> bool {
    let p = pal();
    ui.heading(tr("Paramètres du serveur"));
    ui.horizontal(|ui| {
        for (i, label) in [tr("Général"), tr("Rôles"), tr("Permissions")]
            .iter()
            .enumerate()
        {
            let text = if *tab == i {
                bold(*label, 14.5)
            } else {
                RichText::new(*label).color(p.dim).size(14.5)
            };
            if tinted(ui, true, ghost(*tab == i), egui::Button::new(text)).clicked() {
                *tab = i;
            }
        }
    });
    ui.separator();
    egui::ScrollArea::vertical().max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.set_min_height(380.0);
        match *tab {
            0 => {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
                    match icon {
                        Some(texture) if s.icon.is_some() => {
                            egui::Image::new(texture).corner_radius(16).paint_at(ui, rect);
                        }
                        _ => {
                            ui.painter().rect_filled(rect, 16.0, p.raised);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                super::initials(&s.name),
                                egui::FontId::new(22.0, egui::FontFamily::Name("bold".into())),
                                p.strong,
                            );
                        }
                    }
                    ui.vertical(|ui| {
                        ui.label(bold(tr("Image du serveur"), 14.0));
                        ui.label(
                            RichText::new(tr("Affichée dans la barre des serveurs de chaque membre, à la place des initiales."))
                                .color(p.dim)
                                .small(),
                        );
                        ui.horizontal(|ui| {
                            if ui.button(tr("Choisir une image…")).clicked() {
                                *icon_action = IconAction::Pick;
                            }
                            if s.icon.is_some() && ui.button(tr("Retirer")).clicked() {
                                *icon_action = IconAction::Remove;
                            }
                        });
                    });
                });
                ui.add_space(6.0);
                ui.label(tr("Nom du serveur"));
                ui.add(egui::TextEdit::singleline(&mut s.name).char_limit(48).desired_width(f32::INFINITY));
                ui.label(tr("Message d'accueil"));
                ui.add(
                    egui::TextEdit::multiline(&mut s.motd)
                        .char_limit(500)
                        .desired_rows(2)
                        .hint_text(tr("Affiché à chaque personne qui arrive"))
                        .desired_width(f32::INFINITY),
                );
                ui.label(tr("Règlement (à accepter pour entrer, facultatif)"));
                ui.add(
                    egui::TextEdit::multiline(&mut s.rules)
                        .char_limit(4000)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY),
                );
                egui::Grid::new("srv_general").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                    ui.label(tr("Mot de passe du serveur"));
                    let mut pw = s.password.clone().unwrap_or_default();
                    if ui
                        .add(egui::TextEdit::singleline(&mut pw).char_limit(128).hint_text("aucun").desired_width(240.0))
                        .changed()
                    {
                        s.password = Some(pw).filter(|p| !p.is_empty());
                    }
                    ui.end_row();
                    ui.label(tr("Nombre de places"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut s.max_clients).range(0..=10_000));
                        if s.max_clients == 0 {
                            ui.label(RichText::new(tr("illimité")).color(p.dim));
                        }
                    });
                    ui.end_row();
                    ui.label(tr("Taille maximale d'un fichier"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut s.max_file_mb).range(0..=100_000).suffix(tr(" Mo")));
                        if s.max_file_mb == 0 {
                            ui.label(RichText::new(tr("illimitée")).color(p.dim));
                        }
                    });
                    ui.end_row();
                });
            }
            1 => {
                ui.label(RichText::new(tr("Donnez à chaque rôle le nom et la couleur de votre choix.")).color(p.dim));
                ui.add_space(4.0);
                let hints = [tr("Rôle de base, donné à tout le monde"), tr("Aide à la modération"), tr("Tous les droits")];
                for (i, role) in s.roles.iter_mut().enumerate().rev() {
                    egui::Frame::new().fill(p.raised).corner_radius(10).inner_margin(10).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let mut rgb = [(role.color >> 16) as u8, (role.color >> 8) as u8, role.color as u8];
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                role.color = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[2] as u32;
                            }
                            ui.add(egui::TextEdit::singleline(&mut role.name).char_limit(24).desired_width(200.0));
                            ui.label(
                                bold(role.name.as_str(), 14.0).color(Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
                            );
                            ui.label(RichText::new(hints.get(i).copied().unwrap_or_default()).color(p.dim).small());
                        });
                    });
                    ui.add_space(4.0);
                }
                ui.label(
                    RichText::new(tr("Pour donner un rôle : clic droit sur une personne, puis « Rôle »."))
                        .color(p.dim)
                        .small(),
                );
            }
            _ => {
                let names: Vec<String> = s.roles.iter().map(|r| r.name.clone()).collect();
                let name = |i: usize, d: &str| names.get(i).cloned().unwrap_or_else(|| d.to_string());
                egui::Grid::new("srv_perms").num_columns(4).spacing([22.0, 8.0]).show(ui, |ui| {
                    ui.label("");
                    ui.label(bold(name(0, tr("Membre")), 13.5));
                    ui.label(bold(name(1, tr("Modérateur")), 13.5));
                    ui.label(bold(name(2, tr("Administrateur")), 13.5));
                    ui.end_row();
                    type Field = fn(&mut RolePerms) -> &mut bool;
                    let rows: [(&str, &str, Field); 10] = [
                        (tr("Envoyer des fichiers"), tr("Images, vidéos, sons, documents"), |r| &mut r.upload),
                        (tr("Partager son écran"), "", |r| &mut r.screen_share),
                        (tr("Créer des canaux"), tr("Canaux temporaires"), |r| &mut r.create_channels),
                        (tr("Gérer les canaux"), tr("Créer, modifier, déplacer et supprimer les canaux permanents"), |r| &mut r.manage_channels),
                        (tr("Écrire dans le tchat global"), tr("L'onglet Global, lu par tout le serveur"), |r| &mut r.global_chat),
                        (tr("Poker"), tr("Envoyer un poke aux autres"), |r| &mut r.poke),
                        (tr("Déplacer des membres"), tr("Vers un autre canal"), |r| &mut r.move_users),
                        (tr("Expulser"), "", |r| &mut r.kick),
                        (tr("Bannir"), tr("Et gérer les bannissements"), |r| &mut r.ban),
                        (tr("Supprimer les messages"), tr("Ceux des autres (chacun peut supprimer les siens)"), |r| &mut r.delete_messages),
                    ];
                    for (label, hint, field) in rows {
                        let r = ui.label(label);
                        if !hint.is_empty() {
                            r.on_hover_text(hint);
                        }
                        ui.checkbox(field(&mut s.member), "");
                        ui.checkbox(field(&mut s.moderator), "");
                        let mut yes = true;
                        ui.add_enabled(false, egui::Checkbox::new(&mut yes, ""));
                        ui.end_row();
                    }
                });
                ui.add_space(10.0);
                ui.label(bold(tr("Force et protection"), 14.5));
                ui.label(
                    RichText::new(tr(
                        "Expulser, bannir ou déplacer quelqu'un demande une force supérieure à la \
                         protection de son rôle. Par défaut un modérateur (force 50) agit sur les \
                         membres (protection 0) mais pas sur un autre modérateur (protection 50) : \
                         montez sa force au-dessus de 50 pour le lui permettre. Un administrateur \
                         agit sur tous et reste intouchable.",
                    ))
                    .color(p.dim)
                    .small(),
                );
                ui.add_space(4.0);
                egui::Grid::new("srv_powers").num_columns(4).spacing([22.0, 8.0]).show(ui, |ui| {
                    ui.label("");
                    ui.label(bold(name(0, tr("Membre")), 13.5));
                    ui.label(bold(name(1, tr("Modérateur")), 13.5));
                    ui.label(bold(name(2, tr("Administrateur")), 13.5));
                    ui.end_row();
                    type Power = fn(&mut RolePerms) -> &mut u8;
                    let rows: [(&str, &str, Power, &str); 4] = [
                        (tr("Force d'expulsion"), tr("Sert si le rôle a le droit d'expulser"), |r| &mut r.kick_power, tr("maximale")),
                        (tr("Force de bannissement"), tr("Sert si le rôle a le droit de bannir"), |r| &mut r.ban_power, tr("maximale")),
                        (tr("Force de déplacement"), tr("Sert si le rôle a le droit de déplacer"), |r| &mut r.move_power, tr("maximale")),
                        (tr("Protection"), tr("Force qu'il faut dépasser pour agir sur ce rôle"), |r| &mut r.protection, tr("intouchable")),
                    ];
                    for (label, hint, field, admin) in rows {
                        ui.label(label).on_hover_text(hint);
                        ui.add(egui::DragValue::new(field(&mut s.member)).range(0..=zogmate_proto::MAX_POWER));
                        ui.add(egui::DragValue::new(field(&mut s.moderator)).range(0..=zogmate_proto::MAX_POWER));
                        ui.label(RichText::new(admin).color(p.dim));
                        ui.end_row();
                    }
                    ui.label(tr("Durée maximale d'un bannissement"))
                        .on_hover_text(tr("En heures. 0 : sans limite, bannissement définitif compris"));
                    for perms in [&mut s.member, &mut s.moderator] {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut perms.max_ban_hours).range(0..=87_600).suffix(" h"));
                            if perms.max_ban_hours == 0 {
                                ui.label(RichText::new(tr("sans limite")).color(p.dim).small());
                            }
                        });
                    }
                    ui.label(RichText::new(tr("sans limite")).color(p.dim));
                    ui.end_row();
                });
            }
        }
    });
    super::buttons(ui, tr("Enregistrer"), !s.name.trim().is_empty(), keep)
}

// ---------------------------------------------------------------------------
// Barre de titre de la fenêtre aux couleurs du thème
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn tint_titlebar(frame: &eframe::Frame, bg: Color32, text: Color32, dark: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return;
    };
    let hwnd = h.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    let colorref = |c: Color32| (c.r() as u32) | ((c.g() as u32) << 8) | ((c.b() as u32) << 16);
    // 20 : mode sombre (Windows 10 et 11). 34, 35, 36 : couleurs de la
    // bordure, de la barre et du titre (Windows 11 ; ignorés avant).
    let dark = dark as i32;
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const _, 4);
        for (attr, color) in [(34u32, bg), (35, bg), (36, text)] {
            let value = colorref(color);
            DwmSetWindowAttribute(hwnd, attr, &value as *const u32 as *const _, 4);
        }
    }
}

#[cfg(not(windows))]
fn tint_titlebar(_frame: &eframe::Frame, _bg: Color32, _text: Color32, _dark: bool) {}

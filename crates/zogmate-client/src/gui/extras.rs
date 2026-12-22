//! Compléments de l'interface : amis à gauche, pokes, collage, émojis, GIF,
//! aperçu du partage d'écran, réglages du serveur, barre de titre.

use super::emoji;
use super::i18n::tr;
use super::icons;
use super::pictures::Picture;
use super::rules;
use super::theme::{self, bold, pal};
use super::{Action, App, Page, avatar, fmt_time, ghost, person_row, settings, tinted};
use eframe::egui::{self, Color32, RichText};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use zogmate_client::net;
use zogmate_client::sounds::Sound;
use zogmate_proto::{ClientInfo, CustomRole, FileInfo, Role, RolePerms, RoleStyle, ServerSettings};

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
    poke: Option<PokeBanner>,
    /// Tremblement de la fenêtre : début et position d'origine.
    shake: Option<(Instant, egui::Pos2)>,
    /// Thème déjà appliqué à la barre de titre.
    titlebar: String,
    paste_down: bool,
    /// La zone de saisie du tchat a le focus.
    pub chat_focused: bool,
    /// Ma collection de GIF (chargée à l'ouverture du sélecteur).
    gifs: Option<Vec<(PathBuf, Picture)>>,
    /// Dernier passage pour oublier les images qu'on ne voit plus.
    swept: Option<Instant>,
    pub emoji_picker: super::emoji::Picker,
    /// Sélecteur d'émojis pour réagir à un message, et ce message.
    pub react_picker: super::emoji::Picker,
    pub react_for: Option<u64>,
    gif: GifPicker,
}

/// Ce que rapportent les téléchargements du sélecteur de GIF.
enum GifEvent {
    /// Réponse à la recherche numéro N.
    Results(u64, Result<Vec<zogmate_client::giphy::Gif>, String>),
    /// Une image de la grille : adresse et contenu.
    Image(String, Vec<u8>),
    /// Le GIF choisi est prêt à être envoyé.
    Ready(Result<PathBuf, String>),
}

struct GifPicker {
    /// 0 : GIPHY, 1 : ma collection.
    tab: usize,
    query: String,
    /// Dernière frappe, pour attendre la fin de la saisie.
    typed: Option<Instant>,
    /// Recherche déjà lancée pour ces mots.
    searched: Option<String>,
    generation: u64,
    loading: bool,
    error: Option<String>,
    results: Vec<zogmate_client::giphy::Gif>,
    images: std::collections::HashMap<String, Picture>,
    requested: std::collections::HashSet<String>,
    /// Identifiant du GIF en cours de téléchargement pour l'envoi.
    sending: Option<String>,
    open: bool,
    focused: bool,
    tx: std::sync::mpsc::Sender<GifEvent>,
    rx: std::sync::mpsc::Receiver<GifEvent>,
}

impl Default for GifPicker {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            tab: 0,
            query: String::new(),
            typed: None,
            searched: None,
            generation: 0,
            loading: false,
            error: None,
            results: Vec::new(),
            images: Default::default(),
            requested: Default::default(),
            sending: None,
            open: false,
            focused: false,
            tx,
            rx,
        }
    }
}

/// Une case de la grille de GIF : l'image, ou un fond en attendant.
fn gif_tile(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    image: Option<&Picture>,
    busy: bool,
) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    ui.painter()
        .rect_filled(rect, 8.0, if r.hovered() { p.hover } else { p.raised });
    if let Some(picture) = image {
        let size = picture.fit(rect.shrink(3.0).size());
        picture.paint(ui, egui::Rect::from_center_size(rect.center(), size), 6);
    }
    if busy {
        ui.painter()
            .rect_filled(rect, 8.0, Color32::from_black_alpha(140));
        egui::Spinner::new().paint_at(
            ui,
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(24.0)),
        );
    } else if r.hovered() {
        ui.painter().rect_stroke(
            rect,
            8.0,
            egui::Stroke::new(2.0_f32, p.accent),
            egui::StrokeKind::Inside,
        );
    }
    r
}

fn gif_dir() -> PathBuf {
    net::config_dir().join("gifs")
}

/// Dossier des fichiers créés pour un collage (vidé à chaque démarrage).
fn paste_dir() -> PathBuf {
    net::config_dir().join("cache").join("collage")
}

/// Crayon posé en bas à droite de l'aperçu de mon partage. Vrai au clic.
fn edit_badge(ui: &egui::Ui, image: egui::Rect) -> bool {
    let tip = tr("Changer de fenêtre ou d'écran");
    let spot = egui::Rect::from_min_size(
        image.right_bottom() - egui::Vec2::splat(42.0),
        egui::Vec2::splat(34.0),
    );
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

    pub(super) fn extras_tick(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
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
            let mine = self.extras.gifs.iter().flatten().map(|(_, p)| p);
            self.sweep_faces();
            for picture in chat.chain(mine).chain(self.extras.gif.images.values()) {
                picture.sweep();
            }
        }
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

    /// Bouton « GIF » du tchat : recherche sur GIPHY et collection
    /// personnelle. Renvoie le GIF choisi, à envoyer.
    pub(super) fn gif_button(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        const TILE: egui::Vec2 = egui::vec2(164.0, 112.0);
        const GAP: f32 = 6.0;
        let p = pal();
        let ctx = ui.ctx().clone();
        let mut chosen = None;
        let mut add = false;
        let mut remove: Option<PathBuf> = None;
        let mut open_settings = false;
        let mut error: Option<String> = None;

        // Ce que les téléchargements en cours ont rapporté.
        let events: Vec<GifEvent> = self.extras.gif.rx.try_iter().collect();
        for event in events {
            match event {
                GifEvent::Results(generation, result) => {
                    if generation != self.extras.gif.generation {
                        continue;
                    }
                    self.extras.gif.loading = false;
                    match result {
                        Ok(list) => {
                            self.extras.gif.error = None;
                            self.extras.gif.results = list;
                        }
                        Err(e) => self.extras.gif.error = Some(e),
                    }
                }
                GifEvent::Image(url, bytes) => {
                    if self.extras.gif.open
                        && let Some(picture) = Picture::from_bytes(bytes.into())
                    {
                        self.extras.gif.images.insert(url, picture);
                    }
                }
                GifEvent::Ready(result) => {
                    self.extras.gif.sending = None;
                    match result {
                        Ok(path) => chosen = Some(path),
                        Err(e) => error = Some(e),
                    }
                }
            }
        }

        let key = zogmate_client::giphy::key(&self.settings.giphy_key);
        let english = super::i18n::lang() == super::i18n::Lang::En;
        let mut open = false;
        let config = egui::containers::menu::MenuConfig::default()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let button = egui::Button::new(bold(tr("GIF"), 11.5).color(p.dim));
        let (response, _) = egui::containers::menu::MenuButton::from_button(button)
            .config(config)
            .ui(ui, |ui| {
                open = true;
                let width = TILE.x * 3.0 + GAP * 2.0;
                ui.set_min_width(width);
                ui.set_max_width(width);
                let gif = &mut self.extras.gif;
                ui.horizontal(|ui| {
                    for (tab, label) in [(0, tr("GIPHY")), (1, tr("Mes GIF"))] {
                        let selected = gif.tab == tab;
                        let text = if selected {
                            bold(label, 14.5)
                        } else {
                            RichText::new(label).color(p.dim).size(14.5)
                        };
                        if ui.selectable_label(selected, text).clicked() {
                            gif.tab = tab;
                        }
                    }
                    if gif.tab == 1 {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icons::item(ui, icons::ADD, tr("Ajouter…"))
                                .on_hover_text(tr("Ajouter des fichiers .gif à votre collection"))
                                .clicked()
                            {
                                add = true;
                            }
                        });
                    }
                });
                if gif.tab == 1 {
                    let gifs = self.extras.gifs.get_or_insert_with(load_gifs);
                    if gifs.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(tr(
                                    "Votre collection est vide. Ajoutez des fichiers .gif, ou faites un clic droit \
                                     sur un GIF reçu puis « Ajouter à mes GIF ».",
                                ))
                                .color(p.dim),
                            )
                            .wrap(),
                        );
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("mes-gifs")
                        .max_height(420.0)
                        .min_scrolled_height(420.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                            for row in gifs.chunks(3) {
                                ui.horizontal(|ui| {
                                    for (path, picture) in row {
                                        let r = gif_tile(ui, TILE, Some(picture), false);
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
                    return;
                }

                // --- GIPHY ---------------------------------------------------
                let Some(key) = &key else {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(tr(
                            "La recherche de GIF passe par GIPHY et demande une clé. Créez-en une \
                             gratuitement sur developers.giphy.com, puis collez-la dans Réglages, \
                             « Tchat et pokes ».",
                        ))
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    if icons::item(ui, icons::SETTINGS, tr("Ouvrir les réglages")).clicked() {
                        open_settings = true;
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr("Votre collection « Mes GIF » fonctionne sans clé."))
                            .color(p.dim)
                            .small(),
                    );
                    return;
                };
                let search = ui.add(
                    egui::TextEdit::singleline(&mut gif.query)
                        .hint_text(tr("Rechercher sur GIPHY"))
                        .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                );
                if !gif.focused {
                    gif.focused = true;
                    search.request_focus();
                }
                if search.changed() {
                    gif.typed = Some(Instant::now());
                }
                // La recherche part quand la frappe s'arrête un instant.
                let wanted = gif.query.trim().to_string();
                let settled = gif.typed.is_none_or(|t| t.elapsed() > Duration::from_millis(450));
                if gif.searched.as_deref() != Some(wanted.as_str()) {
                    if settled {
                        gif.searched = Some(wanted.clone());
                        gif.generation += 1;
                        gif.loading = true;
                        let (tx, generation, key, ctx) =
                            (gif.tx.clone(), gif.generation, key.clone(), ctx.clone());
                        std::thread::spawn(move || {
                            let result = zogmate_client::giphy::search(&key, &wanted, english, 0)
                                .map_err(|e| format!("{e:#}"));
                            let _ = tx.send(GifEvent::Results(generation, result));
                            ctx.request_repaint();
                        });
                    } else {
                        ctx.request_repaint_after(Duration::from_millis(120));
                    }
                }
                if let Some(e) = &gif.error {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tf!("Recherche impossible : {}", super::i18n::te(e)))
                                .color(p.red),
                        )
                        .wrap(),
                    );
                } else if gif.loading && gif.results.is_empty() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(tr("Recherche…")).color(p.dim));
                    });
                } else if !gif.loading && gif.results.is_empty() && gif.searched.is_some() {
                    ui.label(RichText::new(tr("Aucun GIF trouvé.")).color(p.dim));
                }
                let mut wanted_images: Vec<String> = Vec::new();
                let mut picked: Option<zogmate_client::giphy::Gif> = None;
                egui::ScrollArea::vertical()
                    .id_salt(("giphy", gif.generation))
                    .max_height(388.0)
                    .min_scrolled_height(388.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                        for row in gif.results.chunks(3) {
                            ui.horizontal(|ui| {
                                for g in row {
                                    let (rect, _) = ui.allocate_exact_size(TILE, egui::Sense::hover());
                                    if !ui.is_rect_visible(rect) {
                                        continue;
                                    }
                                    let hovered = ui.rect_contains_pointer(rect);
                                    // Image fixe dans la grille, animée au survol.
                                    let moving = hovered
                                        .then(|| gif.images.get(&g.preview))
                                        .flatten();
                                    let shown = moving.or_else(|| gif.images.get(&g.still));
                                    if hovered && !gif.images.contains_key(&g.preview) {
                                        wanted_images.push(g.preview.clone());
                                    }
                                    if shown.is_none() {
                                        wanted_images.push(g.still.clone());
                                    }
                                    let busy = gif.sending.as_deref() == Some(g.id.as_str());
                                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                                    let r = gif_tile(&mut child, TILE, shown, busy);
                                    if r.on_hover_text(if g.title.is_empty() { tr("Envoyer ce GIF") } else { g.title.as_str() }).clicked()
                                        && gif.sending.is_none()
                                    {
                                        picked = Some(g.clone());
                                    }
                                }
                            });
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Powered by GIPHY").color(p.dim).small());
                    if gif.loading && !gif.results.is_empty() {
                        ui.spinner();
                    }
                });
                // Téléchargements à lancer : aperçus, puis le GIF choisi.
                for url in wanted_images {
                    if gif.requested.len() < 400 && gif.requested.insert(url.clone()) {
                        let (tx, ctx) = (gif.tx.clone(), ctx.clone());
                        std::thread::spawn(move || {
                            if let Ok(bytes) = zogmate_client::giphy::fetch(&url, 3 * 1024 * 1024) {
                                let _ = tx.send(GifEvent::Image(url, bytes));
                                ctx.request_repaint();
                            }
                        });
                    }
                }
                if let Some(g) = picked {
                    gif.sending = Some(g.id.clone());
                    let (tx, ctx) = (gif.tx.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let result = zogmate_client::giphy::fetch(&g.full, zogmate_client::giphy::MAX_GIF)
                            .map_err(|e| format!("{e:#}"))
                            .and_then(|bytes| {
                                let path = App::paste_file(&format!("giphy-{}.gif", g.id))
                                    .ok_or_else(|| "dossier temporaire inaccessible".to_string())?;
                                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                                Ok(path)
                            });
                        let _ = tx.send(GifEvent::Ready(result));
                        ctx.request_repaint();
                    });
                }
            });
        // À la fermeture, les images téléchargées sont libérées.
        let gif = &mut self.extras.gif;
        if gif.open && !open {
            gif.images.clear();
            gif.requested.clear();
            gif.results.clear();
            gif.searched = None;
            gif.query.clear();
            gif.error = None;
            gif.focused = false;
            self.extras.gifs = None;
        }
        gif.open = open;
        if chosen.is_some() {
            egui::Popup::close_all(&ctx);
        }
        response.on_hover_text(tr("Chercher un GIF sur GIPHY ou dans votre collection"));
        if open_settings {
            self.settings_open = true;
            self.settings_tab = 4;
            egui::Popup::close_all(&ctx);
        }
        if let Some(e) = error {
            self.toast(tf!("GIF non envoyé : {}", super::i18n::te(e)), true);
        }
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

    pub(super) fn receive_poke(&mut self, from: String, message: String, voice: u8) {
        if !self.settings.accept_pokes {
            return;
        }
        self.controls.play(Sound::Poke);
        // Le petit mot est lu juste après le son, si l'expéditeur l'a demandé.
        let deafened = self
            .controls
            .deafened
            .load(std::sync::atomic::Ordering::Relaxed);
        if let Some(voice) = zogmate_client::tts::Voice::from_wire(voice)
            && self.settings.poke_speech
            && self.settings.sounds
            && !deafened
            && !message.is_empty()
        {
            zogmate_client::tts::speak(
                &message,
                voice,
                super::i18n::lang() == super::i18n::Lang::En,
                self.settings.sound_volume,
                Duration::from_millis(900),
            );
        }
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
                tf!("{} vous a poké", from)
            } else {
                tf!("{} vous a poké : {}", from, message)
            };
            v.info(text);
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
                            ui.label(icons::text_sized(icons::POKE, "", 28.0, Some(p.gold)));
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
        let max_h = 320.0;
        egui::Frame::new()
            .fill(p.panel)
            .corner_radius(12)
            .stroke(egui::Stroke::new(1.0_f32, p.line))
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (title, sound) = match &self.stage.sharing {
                        Some(s) => (tf!("Vous partagez : {}", s.title), s.sound),
                        None => (tr("Vous partagez votre écran").to_string(), false),
                    };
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
                        let label = if hidden {
                            tr("Afficher l'aperçu")
                        } else {
                            tr("Masquer l'aperçu")
                        };
                        if ui
                            .button(label)
                            .on_hover_text(tr("Masqué, l'aperçu ne consomme plus rien. Vos spectateurs voient toujours votre partage."))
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
                        if sound {
                            ui.label(icons::text_sized(icons::VOLUME, "", 14.0, Some(p.dim)))
                                .on_hover_text(tr("avec le son"));
                        }
                        // Le titre prend ce qui reste, et se coupe au besoin.
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new("●").color(p.red));
                            ui.add(egui::Label::new(bold(title, 14.5)).truncate());
                        });
                    });
                });
                let audience = self.view.as_ref().and_then(|v| v.audience(v.me));
                if let Some(names) = audience {
                    let text = if names.is_empty() {
                        tr("Personne ne regarde pour l'instant").to_string()
                    } else {
                        tf!("Regardé par : {}", names.join(", "))
                    };
                    ui.horizontal(|ui| {
                        let eye = icons::text_sized(icons::EYE, "", 14.0, Some(p.dim));
                        ui.label(eye);
                        emoji::paragraph(ui, &text, 13.0, p.dim);
                    });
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
                                        egui::Image::new((tex.id(), size * scale)).corner_radius(6),
                                    )
                                    .on_hover_text(tr(
                                        "Ce que voient les personnes qui regardent votre partage",
                                    ));
                                if ui.rect_contains_pointer(r.rect) {
                                    change |= edit_badge(ui, r.rect);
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
        let me_talking = self
            .controls
            .transmitting
            .load(std::sync::atomic::Ordering::Relaxed);
        egui::SidePanel::left("friends")
            .resizable(true)
            .default_width(270.0)
            .width_range(220.0..=(ctx.screen_rect().width() - 66.0 - 420.0).clamp(220.0, 420.0))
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
                                if tinted(ui, true, p.raised, egui::Button::new(icons::text(icons::ADD, tr("Ajouter"))))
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
                                    emoji::line(ui, &format!("{name} · {channel}"), egui::FontId::proportional(11.5), p.dim, egui::Sense::hover());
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
                                avatar(ui, &nick, self.my_face(), 34.0, false);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    emoji::title(ui, &nick, 14.0);
                                    ui.label(RichText::new(&tag).color(p.dim).small());
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if icons::button(ui, icons::EDIT, tr("Changer de pseudo")).clicked() {
                                        actions.push(Action::Rename);
                                    }
                                    if icons::button(ui, icons::COPY, tr("Copier votre tag"))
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
            tr("Inviter dans l'appel")
        } else {
            tr("Appeler")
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
        // Demandes reçues grâce à mon code ami, sans serveur commun.
        for ask in &self.calls.asks {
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
                            ask.name,
                            zogmate_proto::tag_of(&ask.identity)
                        ))
                        .wrap(),
                    );
                    ui.horizontal(|ui| {
                        let ok =
                            egui::Button::new(RichText::new(tr("Accepter")).color(Color32::WHITE));
                        if tinted(ui, true, p.accent, ok).clicked() {
                            actions.push(Action::AnswerAsk(ask.identity.clone(), true));
                        }
                        if ui.button(tr("Refuser")).clicked() {
                            actions.push(Action::AnswerAsk(ask.identity.clone(), false));
                        }
                    });
                });
        }
        if self.settings.friends.is_empty() {
            ui.add_space(10.0);
            ui.add(
                egui::Label::new(
                    RichText::new(tr(
                        "Pas encore d'amis. Cliquez sur ➕ et collez le code ami de quelqu'un, \
                             ou sur un serveur faites un clic droit sur lui puis « Ajouter en ami ».",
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
            let r = person_row(ui, &c.nickname, v.face(&c.identity), &sub, true, Some(true));
            if r.double_clicked() {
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
                if c.channel != v.my_channel() && ui.button(tr("Rejoindre son canal")).clicked() {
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
            let r = person_row(ui, &f.name, None, &sub, true, Some(false));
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

fn load_gifs() -> Vec<(PathBuf, Picture)> {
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
        if small && let Some(picture) = Picture::from_file(&path) {
            out.push((path, picture));
        }
    }
    out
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
#[allow(clippy::too_many_arguments)]
pub fn server_settings_ui(
    ui: &mut egui::Ui,
    s: &mut ServerSettings,
    tab: &mut usize,
    keep: &mut bool,
    icon: Option<&egui::TextureHandle>,
    icon_action: &mut IconAction,
    banner: Option<(
        &mut super::chat::BannerEdit,
        &HashMap<String, super::ImgState>,
    )>,
    pick_banner: &mut bool,
    mut extra: Option<&mut rules::Extra>,
) -> bool {
    let banner_ok = banner.as_ref().is_none_or(|(b, _)| b.valid());
    let p = pal();
    ui.heading(tr("Paramètres du serveur"));
    ui.horizontal(|ui| {
        let tabs = [tr("Général"), tr("Rôles"), tr("Permissions"), tr("Options")];
        // Un serveur plus ancien n'a pas d'options.
        let count = if extra.is_some() { 4 } else { 3 };
        for (i, label) in tabs.iter().take(count).enumerate() {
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
    let view = ui.available_width();
    egui::ScrollArea::new([*tab == 2, true]).max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.set_min_height(380.0);
        // Place de la barre de défilement.
        let width = view - 14.0;
        ui.set_max_width(if *tab == 2 { f32::INFINITY } else { width });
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
                ui.add(egui::TextEdit::singleline(&mut s.name).char_limit(48).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)));
                ui.label(tr("Message d'accueil"));
                emoji::entry(ui, "accueil", &mut s.motd, 500, tr("Affiché à chaque personne qui arrive"), 2);
                if let Some((banner, images)) = banner {
                    ui.add_space(4.0);
                    ui.label(bold(tr("Bannière du serveur"), 14.0));
                    ui.label(
                        RichText::new(tr("Affichée au-dessus de la liste des canaux et dans la discussion Global."))
                            .color(p.dim)
                            .small(),
                    );
                    *pick_banner |= banner.ui(ui, images);
                    ui.add_space(4.0);
                }
                ui.label(tr("Règlement (à accepter pour entrer, facultatif)"));
                emoji::entry(ui, "reglement", &mut s.rules, 4000, "", 5);
                egui::Grid::new("srv_general").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                    ui.label(tr("Mot de passe du serveur"));
                    let mut pw = s.password.clone().unwrap_or_default();
                    if ui
                        .add(egui::TextEdit::singleline(&mut pw).char_limit(128).hint_text("aucun").desired_width(240.0).margin(egui::vec2(8.0, 6.0)))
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
                let mut copy: Option<(Role, RoleStyle, RolePerms)> = None;
                let room = extra.as_ref().map(|x| rules::free_key(&x.roles).is_some());
                let perms = [s.member, s.moderator, RolePerms::ALL];
                for (i, base) in [(2, Role::Moderator), (1, Role::Moderator), (0, Role::Member)] {
                    let Some(style) = s.roles.get_mut(i) else { continue };
                    let act = rules::role_card(ui, &format!("role{i}"), style, hints[i], room, false);
                    if act.is_some() {
                        copy = Some((base, style.clone(), perms[i]));
                    }
                    // Les rôles ajoutés, sous celui dont ils partent.
                    if i == 2 {
                        continue;
                    }
                    let Some(x) = extra.as_deref_mut() else { continue };
                    let mut removed = None;
                    for r in x.roles.iter_mut().filter(|r| r.base == base) {
                        let hint = tr("Rôle ajouté : ses droits sont dans « Permissions »");
                        match rules::role_card(ui, &format!("role{}", r.id), &mut r.style, hint, room, true) {
                            Some(rules::RoleAct::Duplicate) => {
                                copy = Some((base, r.style.clone(), r.perms));
                            }
                            Some(rules::RoleAct::Remove) => removed = Some(r.id),
                            None => {}
                        }
                    }
                    if let Some(id) = removed {
                        x.roles.retain(|r| r.id != id);
                    }
                }
                if let (Some((base, mut style, perms)), Some(x)) = (copy, extra.as_deref_mut())
                    && let Some(id) = rules::free_key(&x.roles)
                {
                    let name = tf!("{} (copie)", style.name.trim_end_matches(tr(" (copie)")));
                    style.name = name.chars().take(24).collect();
                    x.roles.push(CustomRole { id, base, style, perms });
                }
                ui.label(
                    RichText::new(tr("Pour donner un rôle : clic droit sur une personne, puis « Rôle »."))
                        .color(p.dim)
                        .small(),
                );
            }
            3 => {
                if let Some(x) = extra {
                    x.ui(ui);
                }
            }
            _ => {
                // Une colonne par rôle : ceux d'origine, puis ceux ajoutés.
                let mut added: Vec<&mut CustomRole> = extra.map(|x| x.roles.iter_mut().collect()).unwrap_or_default();
                let columns = 4 + added.len();
                let names: Vec<String> = s.roles.iter().map(|r| r.name.clone()).collect();
                let name = |i: usize, d: &str| names.get(i).cloned().unwrap_or_else(|| d.to_string());
                egui::Grid::new("srv_perms").num_columns(columns).spacing([22.0, 8.0]).show(ui, |ui| {
                    ui.label("");
                    ui.label(bold(name(0, tr("Membre")), 13.5));
                    ui.label(bold(name(1, tr("Modérateur")), 13.5));
                    ui.label(bold(name(2, tr("Administrateur")), 13.5));
                    for r in &added {
                        ui.label(bold(&r.style.name, 13.5).color(rules::color_of(&r.style)));
                    }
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
                        (tr("Supprimer et épingler des messages"), tr("Supprimer ceux des autres (chacun peut supprimer les siens), épingler les messages importants"), |r| &mut r.delete_messages),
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
                        for r in &mut added {
                            ui.checkbox(field(&mut r.perms), "");
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(10.0);
                ui.label(bold(tr("Force et protection"), 14.5));
                ui.scope(|ui| {
 ui.set_max_width(width);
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
});
                ui.add_space(4.0);
                egui::Grid::new("srv_powers").num_columns(columns).spacing([22.0, 8.0]).show(ui, |ui| {
                    ui.label("");
                    ui.label(bold(name(0, tr("Membre")), 13.5));
                    ui.label(bold(name(1, tr("Modérateur")), 13.5));
                    ui.label(bold(name(2, tr("Administrateur")), 13.5));
                    for r in &added {
                        ui.label(bold(&r.style.name, 13.5).color(rules::color_of(&r.style)));
                    }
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
                        for r in &mut added {
                            ui.add(egui::DragValue::new(field(&mut r.perms)).range(0..=zogmate_proto::MAX_POWER));
                        }
                        ui.end_row();
                    }
                    ui.label(tr("Durée maximale d'un bannissement"))
                        .on_hover_text(tr("En heures. 0 : sans limite, bannissement définitif compris"));
                    let limit = |ui: &mut egui::Ui, perms: &mut RolePerms| {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut perms.max_ban_hours).range(0..=87_600).suffix(" h"));
                            if perms.max_ban_hours == 0 {
                                ui.label(RichText::new(tr("sans limite")).color(p.dim).small());
                            }
                        });
                    };
                    limit(ui, &mut s.member);
                    limit(ui, &mut s.moderator);
                    ui.label(RichText::new(tr("sans limite")).color(p.dim));
                    for r in &mut added {
                        limit(ui, &mut r.perms);
                    }
                    ui.end_row();
                });
            }
        }
    });
    super::buttons(
        ui,
        tr("Enregistrer"),
        banner_ok && !s.name.trim().is_empty(),
        keep,
    )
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

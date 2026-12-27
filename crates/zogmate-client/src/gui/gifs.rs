//! Le panneau du bouton « émoji » du tchat : les émojis, et les GIF (recherche
//! sur GIPHY et collection personnelle).

use super::emoji;
use super::i18n::tr;
use super::icons;
use super::pictures::Picture;
use super::theme::pal;
use super::*;
use zogmate_client::giphy::{self, Gif};

const GIF_MAX: u64 = 12 * 1024 * 1024;
/// Hauteur visée pour une rangée de GIF, et espace entre eux.
const ROW: f32 = 104.0;
const GAP: f32 = 5.0;
/// Au-delà, on ne va plus chercher la suite.
const MOST: usize = 144;

/// Onglets : icône, nom, et ce qu'on cherche (en français, en anglais).
const TOPICS: [(&str, &str, &str, &str); 7] = [
    (icons::TRENDING, "Tendances", "", ""),
    (icons::LAUGH, "Rire", "mort de rire", "lol"),
    (icons::SAD, "Triste", "triste", "sad"),
    (icons::LOVE, "Amour", "amour", "love"),
    (icons::THUMB, "Bravo", "bravo", "thumbs up"),
    (icons::SPORT, "Sport", "sport", "sports"),
    (icons::TV, "Séries et films", "série tv", "tv show"),
];

/// Ce que rapportent les téléchargements.
enum Event {
    /// Réponse à la recherche numéro N, et la suite de quoi elle est.
    Results(u64, usize, Result<Vec<Gif>, String>),
    /// Une image de la grille : adresse et contenu.
    Image(String, Vec<u8>),
    /// Le GIF choisi est prêt à être envoyé.
    Ready(Result<PathBuf, String>),
}

pub struct Gifs {
    pub picker: emoji::Picker,
    /// Le panneau montre les GIF plutôt que les émojis.
    shown: bool,
    open: bool,
    /// Rang dans `TOPICS` ; après le dernier : ma collection.
    tab: usize,
    query: String,
    /// Dernière frappe, pour attendre la fin de la saisie.
    typed: Option<Instant>,
    /// Recherche déjà lancée pour ces mots.
    searched: Option<String>,
    generation: u64,
    loading: bool,
    /// Il n'y a rien après ces résultats.
    complete: bool,
    error: Option<String>,
    results: Vec<Gif>,
    images: HashMap<String, Picture>,
    requested: HashSet<String>,
    /// Identifiant du GIF en cours de téléchargement pour l'envoi.
    sending: Option<String>,
    focused: bool,
    /// Ma collection (chargée à l'ouverture).
    mine: Option<Vec<(PathBuf, Picture)>>,
    tx: std::sync::mpsc::Sender<Event>,
    rx: std::sync::mpsc::Receiver<Event>,
}

impl Default for Gifs {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            picker: Default::default(),
            shown: false,
            open: false,
            tab: 0,
            query: String::new(),
            typed: None,
            searched: None,
            generation: 0,
            loading: false,
            complete: false,
            error: None,
            results: Vec::new(),
            images: HashMap::new(),
            requested: HashSet::new(),
            sending: None,
            focused: false,
            mine: None,
            tx,
            rx,
        }
    }
}

/// Ce qui a été choisi dans le panneau.
#[derive(Default)]
pub struct Chosen {
    pub emoji: Option<&'static str>,
    pub gif: Option<PathBuf>,
}

/// Ce qu'on demande depuis la page des GIF.
#[derive(Default)]
struct Asked {
    /// Un GIF de ma collection.
    file: Option<PathBuf>,
    add: bool,
    remove: Option<PathBuf>,
    settings: bool,
}

/// Range des images de proportions `ratios` en rangées pleines : nombre
/// d'images et hauteur de chacune.
fn rows(ratios: &[f32], width: f32) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    let (mut n, mut sum) = (0, 0.0);
    for r in ratios {
        n += 1;
        sum += r;
        let free = width - GAP * (n - 1) as f32;
        if sum * ROW >= free {
            out.push((n, free / sum));
            (n, sum) = (0, 0.0);
        }
    }
    if n > 0 {
        out.push((n, ROW));
    }
    out
}

/// Largeur rapportée à la hauteur, sans extrêmes.
fn ratio(width: f32, height: f32) -> f32 {
    (width / height.max(1.0)).clamp(0.6, 2.4)
}

/// La mosaïque : `cell` dessine l'image n dans sa case.
fn mosaic(ui: &mut egui::Ui, ratios: &[f32], mut cell: impl FnMut(&mut egui::Ui, usize)) {
    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
    let mut first = 0;
    for (n, height) in rows(ratios, ui.available_width()) {
        let range = first..first + n;
        first += n;
        let size = egui::vec2(ui.available_width(), height);
        let (row, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        if !ui.is_rect_visible(row) {
            continue;
        }
        let mut x = row.left();
        for i in range {
            let w = ratios[i] * height;
            let min = egui::pos2(x, row.top());
            let rect = egui::Rect::from_min_size(min, egui::vec2(w, height));
            x += w + GAP;
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(i));
            cell(&mut child, i);
        }
    }
}

/// Une case : l'image, ou un fond en attendant.
fn tile(ui: &mut egui::Ui, image: Option<&Picture>, busy: bool) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(ui.max_rect().size(), egui::Sense::click());
    ui.painter().rect_filled(rect, 6.0, p.raised);
    if let Some(picture) = image {
        picture.cover(ui, rect, 6);
    }
    if busy {
        ui.painter()
            .rect_filled(rect, 6.0, Color32::from_black_alpha(140));
        let spot = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(24.0));
        look::waiting_at(ui, spot.expand(4.0));
    } else if r.hovered() {
        let line = egui::Stroke::new(2.0_f32, p.accent);
        ui.painter()
            .rect_stroke(rect, 6.0, line, egui::StrokeKind::Inside);
    }
    r
}

/// Émojis ou GIF : les deux moitiés d'une pastille, au bas du panneau.
fn switch(ui: &mut egui::Ui, gifs: &mut bool) {
    const HALF: egui::Vec2 = egui::vec2(66.0, 30.0);
    let p = pal();
    let width = ui.available_width();
    let (line, _) = ui.allocate_exact_size(egui::vec2(width, HALF.y), egui::Sense::hover());
    let pill = egui::Rect::from_center_size(line.center(), egui::vec2(HALF.x * 2.0, HALF.y));
    ui.painter().rect_filled(pill, HALF.y / 2.0, p.rail);
    for (i, tip) in [tr("Émojis"), tr("GIF")].into_iter().enumerate() {
        let min = pill.min + egui::vec2(HALF.x * i as f32, 0.0);
        let rect = egui::Rect::from_min_size(min, HALF);
        let r = ui.interact(rect, ui.id().with(("panneau", i)), egui::Sense::click());
        let on = *gifs == (i == 1);
        if on {
            ui.painter()
                .rect_filled(rect.shrink(2.0), HALF.y / 2.0, p.hover);
        }
        let color = if on || r.hovered() { p.strong } else { p.dim };
        if i == 0 {
            icons::paint(ui.painter(), icons::MOOD, rect.center(), 19.0, color);
        } else {
            let font = egui::FontId::new(12.5, egui::FontFamily::Name("bold".into()));
            let middle = egui::Align2::CENTER_CENTER;
            ui.painter().text(rect.center(), middle, tip, font, color);
        }
        if r.on_hover_text(tip).clicked() {
            *gifs = i == 1;
        }
    }
}

impl Gifs {
    /// Images en mémoire, pour libérer celles qu'on ne voit plus.
    pub fn pictures(&self) -> impl Iterator<Item = &Picture> {
        let mine = self.mine.iter().flatten().map(|(_, p)| p);
        mine.chain(self.images.values())
    }

    /// À la fermeture, les images téléchargées sont libérées.
    fn closed(&mut self) {
        self.picker.closed();
        self.open = false;
        self.images.clear();
        self.requested.clear();
        self.results.clear();
        self.searched = None;
        self.query.clear();
        self.error = None;
        self.focused = false;
        self.mine = None;
    }

    /// Ce que les téléchargements en cours ont rapporté.
    fn receive(&mut self) -> Option<Result<PathBuf, String>> {
        let mut ready = None;
        for event in self.rx.try_iter() {
            match event {
                Event::Results(generation, offset, result) => {
                    if generation != self.generation {
                        continue;
                    }
                    self.loading = false;
                    match result {
                        Ok(list) => {
                            self.error = None;
                            self.complete = list.len() < giphy::PAGE / 2;
                            if offset == 0 {
                                self.results.clear();
                            }
                            let known: HashSet<String> =
                                self.results.iter().map(|g| g.id.clone()).collect();
                            let new = list.into_iter().filter(|g| !known.contains(&g.id));
                            self.results.extend(new);
                        }
                        Err(e) => {
                            self.complete = true;
                            // La suite manque : ce qui est déjà là reste.
                            if offset == 0 {
                                self.error = Some(e);
                            }
                        }
                    }
                }
                Event::Image(url, bytes) => {
                    if self.open
                        && let Some(picture) = Picture::from_bytes(bytes.into())
                    {
                        self.images.insert(url, picture);
                    }
                }
                Event::Ready(result) => {
                    self.sending = None;
                    ready = Some(result);
                }
            }
        }
        ready
    }

    fn search(&mut self, ctx: &egui::Context, key: &str, wanted: &str, offset: usize) {
        self.loading = true;
        let english = i18n::lang() == i18n::Lang::En;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let (generation, key, wanted) = (self.generation, key.to_string(), wanted.to_string());
        std::thread::spawn(move || {
            let result =
                giphy::search(&key, &wanted, english, offset).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::Results(generation, offset, result));
            ctx.request_repaint();
        });
    }

    fn page(&mut self, ui: &mut egui::Ui, key: Option<&str>, size: egui::Vec2) -> Asked {
        let p = pal();
        let ctx = ui.ctx().clone();
        let mut asked = Asked::default();
        ui.set_min_width(size.x);
        ui.set_max_width(size.x);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 6.0);
        let mine = TOPICS.len();
        let mut tabs: Vec<(&str, &'static str)> = TOPICS.iter().map(|t| (t.0, t.1)).collect();
        tabs.push((icons::STAR, "Mes GIF"));
        let current = (self.query.trim().is_empty() || self.tab == mine).then_some(self.tab);
        if let Some(i) = emoji::icon_tabs(ui, &tabs, current) {
            self.tab = i;
            self.query.clear();
            self.typed = None;
        }
        // Tout ce qui suit occupe la même place, quoi qu'il y ait à montrer.
        let left = size.y + 40.0;
        let (area, _) = ui.allocate_exact_size(egui::vec2(size.x, left), egui::Sense::hover());
        let down = egui::Layout::top_down(egui::Align::Min);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(down));
        let ui = &mut child;
        if self.tab == mine {
            self.collection(ui, &mut asked);
            return asked;
        }
        let Some(key) = key else {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(tr(
                    "La recherche de GIF passe par GIPHY et demande une clé. Crée-en une \
                     gratuitement sur developers.giphy.com, puis colle-la dans Réglages, « \
                     Tchat et pokes ».",
                ))
                .wrap(),
            );
            asked.settings = icons::item(ui, icons::SETTINGS, tr("Ouvrir les réglages")).clicked();
            let free = tr("Ta collection « Mes GIF » fonctionne sans clé.");
            ui.label(RichText::new(free).color(p.dim).small());
            return asked;
        };
        let field = emoji::search_field(ui, &mut self.query, tr("Rechercher des GIF via GIPHY"));
        if !self.focused {
            self.focused = true;
            field.request_focus();
        }
        if field.changed() {
            self.typed = Some(Instant::now());
        }
        // La recherche part quand la frappe s'arrête un instant.
        let (_, _, fr, en) = TOPICS[self.tab];
        let wanted = match self.query.trim() {
            "" if i18n::lang() == i18n::Lang::En => en.to_string(),
            "" => fr.to_string(),
            typed => typed.to_string(),
        };
        if self.searched.as_deref() != Some(wanted.as_str()) {
            let waited = |t: Instant| t.elapsed() > Duration::from_millis(450);
            if self.typed.is_none_or(waited) {
                self.searched = Some(wanted.clone());
                self.generation += 1;
                self.results.clear();
                self.complete = false;
                self.search(&ctx, key, &wanted, 0);
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
        if let Some(e) = &self.error {
            let text = tf!("Recherche impossible : {}", i18n::te(e));
            ui.add(egui::Label::new(RichText::new(text).color(p.red)).wrap());
        } else if self.loading && self.results.is_empty() {
            ui.add_space(size.y * 0.4);
            ui.vertical_centered(|ui| ui.spinner());
        } else if self.results.is_empty() && self.searched.is_some() {
            ui.label(RichText::new(tr("Aucun GIF trouvé.")).color(p.dim));
        }
        let mut wanted_images: Vec<String> = Vec::new();
        let mut picked: Option<Gif> = None;
        let ratios: Vec<f32> = self
            .results
            .iter()
            .map(|g| ratio(g.width as f32, g.height as f32))
            .collect();
        let height = (ui.available_height() - 20.0).max(60.0);
        let out = egui::ScrollArea::vertical()
            .id_salt(("giphy", self.generation))
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                mosaic(ui, &ratios, |ui, i| {
                    let g = &self.results[i];
                    // Image fixe dans la grille, animée au survol.
                    let hovered = ui.rect_contains_pointer(ui.max_rect());
                    let moving = hovered.then(|| self.images.get(&g.preview)).flatten();
                    let shown = moving.or_else(|| self.images.get(&g.still));
                    if hovered && !self.images.contains_key(&g.preview) {
                        wanted_images.push(g.preview.clone());
                    }
                    if shown.is_none() {
                        wanted_images.push(g.still.clone());
                    }
                    let busy = self.sending.as_deref() == Some(g.id.as_str());
                    let tip = match g.title.as_str() {
                        "" => tr("Envoyer ce GIF"),
                        title => title,
                    };
                    let clicked = tile(ui, shown, busy).on_hover_text(tip).clicked();
                    if clicked && self.sending.is_none() {
                        picked = Some(g.clone());
                    }
                });
            });
        let bottom = out.content_size.y - out.state.offset.y - out.inner_rect.height();
        let found = self.results.len();
        if bottom < ROW * 2.0
            && (1..MOST).contains(&found)
            && !self.loading
            && !self.complete
            && let Some(wanted) = self.searched.clone()
        {
            self.search(&ctx, key, &wanted, found.next_multiple_of(giphy::PAGE));
        }
        ui.label(RichText::new("Powered by GIPHY").color(p.dim).size(13.0));

        // Téléchargements à lancer : aperçus, puis le GIF choisi.
        for url in wanted_images {
            if self.requested.len() < 600 && self.requested.insert(url.clone()) {
                let (tx, ctx) = (self.tx.clone(), ctx.clone());
                std::thread::spawn(move || {
                    if let Ok(bytes) = giphy::fetch(&url, 3 * 1024 * 1024) {
                        let _ = tx.send(Event::Image(url, bytes));
                        ctx.request_repaint();
                    }
                });
            }
        }
        if let Some(g) = picked {
            self.sending = Some(g.id.clone());
            let (tx, ctx) = (self.tx.clone(), ctx);
            std::thread::spawn(move || {
                let result = giphy::fetch(&g.full, giphy::MAX_GIF)
                    .map_err(|e| format!("{e:#}"))
                    .and_then(|bytes| {
                        let path = App::paste_file(&format!("giphy-{}.gif", g.id))
                            .ok_or_else(|| "dossier temporaire inaccessible".to_string())?;
                        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                        Ok(path)
                    });
                let _ = tx.send(Event::Ready(result));
                ctx.request_repaint();
            });
        }
        asked
    }

    /// Ma collection.
    fn collection(&mut self, ui: &mut egui::Ui, asked: &mut Asked) {
        let mine = self.mine.get_or_insert_with(load_gifs);
        ui.horizontal(|ui| {
            ui.label(bold(tr("Mes GIF"), 13.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                asked.add = icons::item(ui, icons::ADD, tr("Ajouter"))
                    .on_hover_text(tr("Ajouter des fichiers .gif à ta collection"))
                    .clicked();
            });
        });
        if mine.is_empty() {
            let text = tr(
                "Ta collection est vide. Ajoute des fichiers .gif, ou fais un clic droit sur un \
                 GIF reçu puis « Ajouter à mes GIF ».",
            );
            ui.add(egui::Label::new(RichText::new(text).color(pal().dim)).wrap());
        }
        let shape = |p: &Picture| ratio(p.size.x, p.size.y);
        let ratios: Vec<f32> = mine.iter().map(|(_, p)| shape(p)).collect();
        egui::ScrollArea::vertical()
            .id_salt("mes-gifs")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                mosaic(ui, &ratios, |ui, i| {
                    let (path, picture) = &mine[i];
                    let r = tile(ui, Some(picture), false);
                    if r.clicked() {
                        asked.file = Some(path.clone());
                    }
                    r.context_menu(|ui| {
                        if icons::line(ui, tr("Retirer de ma collection")).clicked() {
                            asked.remove = Some(path.clone());
                            ui.close();
                        }
                    });
                });
            });
    }
}

impl App {
    /// Bouton de la zone de saisie : émojis et GIF. `gifs` : peut-on envoyer
    /// des fichiers ici ?
    pub(super) fn insert_button(&mut self, ui: &mut egui::Ui, gifs: bool) -> Chosen {
        let ctx = ui.ctx().clone();
        let mut chosen = Chosen::default();
        let mut asked = Asked::default();
        let ready = self.extras.gifs.receive();
        let key = giphy::key(&self.settings.giphy_key);
        let state = &mut self.extras.gifs;
        state.shown &= gifs;
        let recent = &self.settings.recent_emojis;
        let tip = if gifs {
            tr("Émojis et GIF")
        } else {
            tr("Émojis")
        };
        let room = (ctx.screen_rect().height() - 260.0).clamp(140.0, 310.0);
        let size = egui::vec2(404.0, room);
        let face = egui::Vec2::splat(30.0);
        let open = emoji::panel_button(ui, icons::MOOD, tip, face, |ui| {
            if state.shown {
                asked = state.page(ui, key.as_deref(), size);
            } else {
                chosen.emoji = emoji::panel(ui, &mut state.picker, recent, size);
            }
            if gifs {
                let before = state.shown;
                switch(ui, &mut state.shown);
                if before != state.shown {
                    // Le champ de recherche de l'autre page prend la main.
                    state.picker.closed();
                    state.focused = false;
                }
            }
        });
        if !open && state.open {
            state.closed();
        }
        state.open = open;
        chosen.gif = asked.file;
        match ready {
            Some(Ok(path)) => chosen.gif = Some(path),
            Some(Err(e)) => self.toast(tf!("GIF non envoyé : {}", i18n::te(&e)), true),
            None => {}
        }
        if chosen.gif.is_some() {
            egui::Popup::close_all(&ctx);
        }
        if asked.settings {
            self.settings_open = true;
            self.settings_tab = super::prefs::CHAT;
            egui::Popup::close_all(&ctx);
        }
        if asked.add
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
            self.extras.gifs.mine = None;
        }
        if let Some(path) = asked.remove {
            let _ = std::fs::remove_file(path);
            self.extras.gifs.mine = None;
        }
        chosen
    }

    /// Garde un GIF reçu dans ma collection.
    pub(super) fn keep_gif(&mut self, file: &FileInfo) {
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
            && self
                .copy_of(file)
                .and_then(|s| s.bytes().ok())
                // Réduite, ce n'est plus un GIF.
                .filter(|bytes| bytes.starts_with(b"GIF8"))
                .is_some_and(|bytes| {
                    let name = format!("{}-{name}", &file.id[..file.id.len().min(6)]);
                    std::fs::write(gif_dir().join(name), bytes).is_ok()
                });
        self.extras.gifs.mine = None;
        if ok {
            self.toast(
                tr("GIF ajouté à ta collection (bouton émoji du tchat, page GIF)."),
                false,
            );
        } else {
            self.toast(tr("Impossible d'enregistrer ce GIF."), true);
        }
    }
}

fn gif_dir() -> PathBuf {
    net::config_dir().join("gifs")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_fill_the_width() {
        let ratios = [1.8, 1.0, 1.4, 0.7, 1.3, 1.3, 1.6, 1.0];
        let out = rows(&ratios, 404.0);
        assert_eq!(out.iter().map(|(n, _)| n).sum::<usize>(), ratios.len());
        let mut first = 0;
        for (i, (n, height)) in out.iter().enumerate() {
            let sum: f32 = ratios[first..first + n].iter().sum();
            let width = sum * height + GAP * (n - 1) as f32;
            assert!(width < 404.5 && *height <= ROW + 0.1);
            assert!(i + 1 == out.len() || width > 403.5);
            first += n;
        }
        assert!(rows(&[], 404.0).is_empty());
    }
}

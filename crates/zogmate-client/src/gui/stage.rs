//! Partages d'écran : choix de ce qu'on partage (écran ou application) et
//! « scène » où l'on regarde un ou plusieurs partages avec une disposition
//! réglable (grille, colonnes, lignes, focus).

use super::form::{self, Btn};
use super::i18n::{te, tr};
use super::icons;
use super::player;
use super::theme::{self, bold, pal};
use super::viewer::Zoom;
use super::{App, tinted};
use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use zogmate_client::access::{Access, What};
use zogmate_client::camera;
use zogmate_client::screen::{
    self, CameraOptions, CameraPlace, CameraSize, ShareOptions, Source, SourceInfo,
};
use zogmate_client::session::Command;
use zogmate_client::share_audio::Hearing;
use zogmate_proto::{ClientId, ClientMsg, Reach};

/// Disposition des partages regardés en même temps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Layout {
    /// Mosaïque : toutes les tuiles à la même taille.
    #[default]
    Grid,
    /// Côte à côte, largeurs réglables.
    Columns,
    /// L'un au-dessus de l'autre, hauteurs réglables.
    Rows,
    /// Un partage en grand, les autres en vignettes sur le côté.
    Focus,
}

const LAYOUTS: [(Layout, &str, &str); 4] = [
    (Layout::Grid, "Grille", "Tous les partages à la même taille"),
    (
        Layout::Columns,
        "Colonnes",
        "Côte à côte : faites glisser les séparations pour régler les largeurs",
    ),
    (
        Layout::Rows,
        "Lignes",
        "L'un au-dessus de l'autre : faites glisser les séparations pour régler les hauteurs",
    ),
    (
        Layout::Focus,
        "Focus",
        "Un partage en grand, les autres en vignettes : clique sur une vignette pour l'agrandir",
    ),
];

/// Une webcam envoyée à part a sa propre tuile : celle de son partage, plus ce bit.
pub(super) const CAMERA: ClientId = 1 << 31;

/// Où se regardent les partages, dans la fenêtre de Zogmate.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Place {
    /// Sur le grand écran du lobby, au-dessus de la bande.
    #[default]
    Scene,
    /// En grand au centre, à la place du lobby.
    Center,
    /// Dans une fenêtre posée sur l'application.
    Float,
}

pub(super) fn is_camera(tile: ClientId) -> bool {
    tile & CAMERA != 0
}

/// À qui est cette tuile.
pub fn owner(tile: ClientId) -> ClientId {
    tile & !CAMERA
}

/// Place d'une webcam à côté de l'écran, tant qu'on ne l'a pas changée.
const CAMERA_WEIGHT: f32 = 0.35;
/// Arrondi d'un partage affiché en grand, au centre.
const TILE: f32 = 18.0;

/// Tuile en cours de déplacement (pour changer l'ordre).
struct DragTile(ClientId);

pub struct Stage {
    /// Ordre d'affichage des partages regardés.
    pub(super) order: Vec<ClientId>,
    /// L'image choisie : la prochaine chaîne prend sa place.
    pub(super) chosen: Option<ClientId>,
    /// Entendre tous les streams de ce multiplex, pas seulement l'image choisie.
    pub(super) all_sounds: bool,
    /// Couleur moyenne des dernières images reçues.
    light: Option<[f32; 3]>,
    /// Poids de chaque tuile (largeur en colonnes, hauteur en lignes).
    weights: HashMap<ClientId, f32>,
    /// Part de la largeur donnée au partage principal en mode Focus.
    focus_split: f32,
    /// Partage affiché seul (double clic).
    pub(super) solo: Option<ClientId>,
    /// Les partages sont réduits dans une bulle flottante.
    minimized: bool,
    /// Les partages ont leur place dans la page : sur l'écran du lobby ou au
    /// centre, sans fenêtre par-dessus.
    docked: bool,
    /// Centre de la bulle, une fois déplacée.
    bubble_at: Option<egui::Pos2>,
    /// Son image : le partage, et le moment où elle a été faite.
    bubble: Option<(ClientId, std::time::Instant, egui::TextureHandle)>,
    /// Fenêtre de choix de ce qu'on partage.
    picker: Option<Picker>,
    /// Ce que je partage en ce moment.
    pub sharing: Option<Sharing>,
    /// Ce qui le remplacera dès que la nouvelle source sera ouverte.
    pub next_sharing: Option<Sharing>,
    /// Mon partage, coupé avec la connexion : il reprendra avec elle.
    pub interrupted: Option<super::resume::Interrupted>,
    /// Ceux que je regardais quand leur connexion ou la mienne a coupé.
    pub missed: Vec<(String, std::time::Instant)>,
    /// Partage affiché en plein écran.
    pub(super) fullscreen: Option<ClientId>,
    /// Toutes les images ensemble, en plein écran.
    pub(super) whole: bool,
    /// Plusieurs images, à l'étroit sur l'écran du lobby : elles sont au centre.
    pub(super) raised: bool,
    /// Largeur que l'écran du lobby donne aux images.
    pub(super) scene_width: f32,
    /// Partages agrandis à la molette.
    zooms: HashMap<ClientId, Zoom>,
    /// Webcams que je ne veux pas voir.
    hidden_cameras: HashSet<ClientId>,
    /// Le réglage de l'image de ma webcam, ouvert.
    pub(super) studio: Option<super::webcam::Studio>,
    /// Où la souris emmène la fenêtre des partages.
    dragged_to: Option<egui::Pos2>,
    /// La fenêtre à part, tant qu'elle est ouverte.
    window: Option<Opened>,
}

/// Fenêtre à part des partages : une vraie fenêtre du système, qui va sur
/// n'importe quel écran.
struct Opened {
    /// Sa description ne change plus ensuite, sauf le titre : la répéter
    /// remettrait la fenêtre à sa place de départ.
    builder: egui::ViewportBuilder,
    /// Sa place en pixels, à appliquer une fois qu'elle connaît son échelle.
    place: Option<StageWindow>,
}

/// Dernière place de la fenêtre à part.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StageWindow {
    /// Coin haut gauche, en pixels : les écrans n'ont pas tous la même échelle.
    pub at: [i32; 2],
    /// Taille de l'intérieur, en points.
    pub size: [f32; 2],
    pub maximized: bool,
}

impl StageWindow {
    /// Sa barre de titre est sur un des écrans branchés, donc attrapable.
    fn reachable(&self, screens: &[[i32; 4]]) -> bool {
        let (x, y) = (self.at[0].saturating_add(80), self.at[1].saturating_add(14));
        screens.is_empty()
            || screens
                .iter()
                .any(|[l, t, r, b]| (*l..*r).contains(&x) && (*t..*b).contains(&y))
    }
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            order: Vec::new(),
            chosen: None,
            all_sounds: false,
            light: None,
            weights: HashMap::new(),
            focus_split: 0.76,
            solo: None,
            minimized: false,
            docked: false,
            bubble_at: None,
            bubble: None,
            picker: None,
            sharing: None,
            next_sharing: None,
            interrupted: None,
            missed: Vec::new(),
            fullscreen: None,
            whole: false,
            raised: false,
            scene_width: 0.0,
            zooms: HashMap::new(),
            hidden_cameras: HashSet::new(),
            studio: None,
            dragged_to: None,
            window: None,
        }
    }
}

impl Stage {
    /// Choisit-on en ce moment ce qu'on partage ?
    pub fn picking(&self) -> bool {
        self.picker.is_some()
    }

    /// Je ne partage plus rien, quelle que soit la façon dont ça s'est arrêté.
    pub fn unshare(&mut self) {
        self.sharing = None;
        self.next_sharing = None;
    }

    /// Les partages sont montrés en grand, plus dans la bulle.
    pub fn restore(&mut self) {
        self.minimized = false;
        self.bubble = None;
    }

    /// Les partages sont réduits dans leur bulle.
    pub fn reduced(&self) -> bool {
        self.minimized
    }

    /// Un partage, ou tous ensemble, en plein écran.
    pub fn is_full(&self) -> bool {
        self.fullscreen.is_some() || self.whole
    }
}

/// Ce que je partage.
pub struct Sharing {
    pub source: Source,
    pub title: String,
    pub sound: bool,
    /// Le son de tout l'ordinateur, pas celui de la seule fenêtre.
    pub all_sound: bool,
    /// Ce que capte le son, et pourquoi il manque.
    pub hearing: Option<Hearing>,
    pub failed: Option<String>,
    pub camera: Option<CameraOptions>,
    /// À qui je le montre, si le serveur connaît ce choix.
    pub reach: Reach,
}

impl Sharing {
    /// Sans le son par choix : une panne se dit autrement, et une webcam seule
    /// n'en a jamais.
    fn muted(&self) -> bool {
        !self.sound && self.failed.is_none() && sound_available(Some(self.source))
    }
}

struct Item {
    info: SourceInfo,
    texture: Option<egui::TextureHandle>,
}

/// Écrans, fenêtres et webcams, et la liste de ces dernières.
type Sources = (Vec<SourceInfo>, Vec<camera::CameraInfo>);

/// L'onglet où se range une source.
fn tab_of(source: Source) -> usize {
    match source {
        Source::Window(_) => 1,
        Source::Camera(_) => 2,
        _ => 0,
    }
}

struct Picker {
    rx: mpsc::Receiver<Sources>,
    items: Option<Vec<Item>>,
    cameras: Vec<camera::CameraInfo>,
    /// 0 = écrans, 1 = applications, 2 = webcam seule.
    tab: usize,
    selected: Option<Source>,
    audio: bool,
    all_sound: bool,
    voices: bool,
    reach: Reach,
    /// Ce que filme la webcam choisie, tant que son onglet est ouvert.
    preview: Option<super::webcam::Studio>,
    /// J'ai cliqué sur une webcam : Windows peut poser sa question.
    lit: bool,
    /// Webcam jointe à l'écran.
    with_camera: bool,
    camera: Option<u64>,
    place: CameraPlace,
    size: CameraSize,
    /// Remplace le partage en cours au lieu d'en démarrer un.
    change: bool,
}

/// Le son de l'ordinateur ne se capture pour l'instant que sous Windows
/// (la mire de test a son propre son, pour les essais).
fn sound_available(source: Option<Source>) -> bool {
    let camera = matches!(source, Some(Source::Camera(_)));
    !camera && (cfg!(windows) || source == Some(Source::Pattern))
}

fn load_sources(ctx: &egui::Context) -> mpsc::Receiver<Sources> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let cameras = std::thread::spawn(camera::list);
        let mut list = screen::list_sources();
        let cameras = cameras.join().unwrap_or_default();
        list.extend(cameras.iter().map(|c| SourceInfo {
            source: Source::Camera(c.id),
            title: c.name.clone(),
            detail: String::new(),
            pid: 0,
            minimized: false,
            thumb: None,
        }));
        if std::env::var_os("ZOGMATE_TEST_PATTERN").is_some() {
            list.insert(
                0,
                SourceInfo {
                    source: Source::Pattern,
                    title: tr("Mire de test").into(),
                    detail: "640 × 360".into(),
                    pid: 0,
                    minimized: false,
                    thumb: Some(screen::thumbnail(&screen::test_pattern(640, 360, 3), 320)),
                },
            );
        }
        let _ = tx.send((list, cameras));
        ctx.request_repaint();
    });
    rx
}

/// Lueur diffuse aux couleurs du thème, qui s'éteint vers le centre : en plein
/// écran, on ne confond plus le partage de quelqu'un avec son propre écran.
fn glow(painter: &egui::Painter, rect: egui::Rect) {
    const RINGS: u32 = 16;
    const STRENGTH: f32 = 0.34;
    let depth = rect.size().min_elem() * 0.09;
    let accent = pal().accent;
    let mut mesh = egui::Mesh::default();
    for ring in 0..=RINGS {
        let t = ring as f32 / RINGS as f32;
        let color = accent.gamma_multiply(STRENGTH * (1.0 - t).powf(2.2));
        let edge = rect.shrink(depth * t);
        for corner in [
            edge.left_top(),
            edge.right_top(),
            edge.right_bottom(),
            edge.left_bottom(),
        ] {
            mesh.colored_vertex(corner, color);
        }
        if ring > 0 {
            let (outer, inner) = (4 * (ring - 1), 4 * ring);
            for side in 0..4 {
                let next = (side + 1) % 4;
                mesh.add_triangle(outer + side, outer + next, inner + side);
                mesh.add_triangle(outer + next, inner + next, inner + side);
            }
        }
    }
    painter.add(mesh);
}

/// Change l'image d'une vidéo. À la même taille, elle prend la place de l'ancienne : en
/// donner une neuve à chaque fois fait réserver bien plus au pilote graphique, qui met
/// des minutes à le rendre.
pub(super) fn repaint(texture: &mut egui::TextureHandle, image: egui::ColorImage) {
    let options = egui::TextureOptions::LINEAR;
    if texture.size() == image.size {
        texture.set_partial([0, 0], image, options);
    } else {
        texture.set(image, options);
    }
}

impl App {
    // -----------------------------------------------------------------------
    // Choix de ce qu'on partage
    // -----------------------------------------------------------------------

    /// Joint ou non les voix de mon canal à mon partage.
    pub(super) fn set_share_voices(&mut self, on: bool) {
        if self.settings.share_voices == on || !self.can_voice_share() {
            return;
        }
        self.settings.share_voices = on;
        self.settings.save();
        self.send(ClientMsg::ShareVoices(on));
    }

    /// Dit au serveur si on peut me chuchoter pendant mes partages, dès que ce
    /// choix change, d'où qu'il vienne.
    pub(super) fn share_whispers_tick(&mut self) {
        let on = self.settings.share_whispers;
        let Some(v) = self.view.as_mut() else { return };
        if v.share_no_whispers.is_some() && v.whispers_told != on {
            v.whispers_told = on;
            self.send(ClientMsg::ShareWhispers(on));
        }
    }

    pub(super) fn can_voice_share(&self) -> bool {
        self.view.as_ref().is_some_and(|v| v.voiced.is_some())
    }

    /// Mon partage part sans le son parce que je l'ai décoché, et je peux
    /// encore l'ajouter. Rien pendant que la suite se prépare.
    pub(super) fn share_muted(&self) -> bool {
        self.stage.next_sharing.is_none() && self.stage.sharing.as_ref().is_some_and(Sharing::muted)
    }

    /// Ajoute le son décoché au départ, sans couper le partage. Le prochain
    /// partage l'aura aussi.
    pub(super) fn share_with_sound(&mut self) {
        self.settings.share_audio = true;
        self.settings.save();
        let sharing = self.stage.sharing.as_ref();
        let window = sharing.is_some_and(|s| matches!(s.source, Source::Window(_)));
        self.change_share_sound(window && self.settings.share_all_sound);
    }

    /// Change le son de mon partage sans le couper : celui de tout l'ordinateur,
    /// ou celui qui va avec ce que je montre.
    pub(super) fn change_share_sound(&mut self, all_sound: bool) {
        let Some(sharing) = &self.stage.sharing else {
            return;
        };
        let (source, camera, reach) = (sharing.source, sharing.camera, sharing.reach);
        let asked = self.reach_here(reach);
        self.stage.next_sharing = Some(Sharing {
            source,
            title: sharing.title.clone(),
            sound: true,
            all_sound,
            hearing: None,
            failed: None,
            camera,
            reach,
        });
        self.cmd(Command::ChangeShare(self.settings.saving().share(
            ShareOptions {
                source,
                audio: true,
                all_sound,
                max_height: self.settings.share_height,
                stretch: self.settings.share_stretched,
                fps: self.settings.share_fps,
                quality: 70,
                camera,
                reach: asked,
            },
        )));
    }

    /// Déplace la webcam de mon partage. Lâchée, sa place sert aussi la prochaine
    /// fois.
    pub(super) fn place_camera(&mut self, place: CameraPlace, dropped: bool) {
        let mut moved = false;
        let stage = &mut self.stage;
        for s in [&mut stage.sharing, &mut stage.next_sharing] {
            if let Some(c) = s.as_mut().and_then(|s| s.camera.as_mut()) {
                moved |= c.place != place;
                c.place = place;
            }
        }
        if moved {
            self.cmd(Command::PlaceCamera(place));
        }
        if dropped {
            self.settings.camera_place = place;
            self.settings.save();
        }
    }

    pub(super) fn open_share_picker(&mut self) {
        // Pendant un partage : part de ce qui est montré.
        let current = self.stage.sharing.as_ref().map(|s| s.source);
        self.stage.picker = Some(Picker {
            rx: load_sources(&self.ctx),
            items: None,
            cameras: Vec::new(),
            tab: current.map_or(0, tab_of),
            selected: current,
            preview: None,
            lit: false,
            audio: self.settings.share_audio,
            all_sound: self.settings.share_all_sound,
            voices: self.settings.share_voices,
            reach: match &self.stage.sharing {
                Some(s) => s.reach,
                None => self.first_reach(),
            },
            with_camera: match &self.stage.sharing {
                Some(s) => s.camera.is_some(),
                None => self.settings.share_camera,
            },
            camera: self.settings.camera_id,
            place: self.settings.camera_place,
            size: self.settings.camera_size,
            change: current.is_some(),
        });
    }

    pub(super) fn ui_share_picker(&mut self, ctx: &egui::Context) {
        // Le réglage de la webcam passe devant, et la rend en se fermant.
        if self.stage.studio.is_some() {
            return;
        }
        let Some(mut picker) = self.stage.picker.take() else {
            return;
        };
        if self.view.is_none() {
            return;
        }
        let can_voice = self.can_voice_share();
        if let Ok((list, cameras)) = picker.rx.try_recv() {
            if !cameras.iter().any(|c| Some(c.id) == picker.camera) {
                picker.camera = cameras.first().map(|c| c.id);
            }
            picker.cameras = cameras;
            let items: Vec<Item> = list
                .into_iter()
                .enumerate()
                .map(|(i, mut info)| {
                    let texture = info.thumb.take().map(|f| {
                        let mut rgba = f.bgra;
                        for px in rgba.as_chunks_mut::<4>().0 {
                            px.swap(0, 2);
                        }
                        ctx.load_texture(
                            format!("source-{i}"),
                            egui::ColorImage::from_rgba_unmultiplied(
                                [f.width as usize, f.height as usize],
                                &rgba,
                            ),
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    Item { info, texture }
                })
                .collect();
            // On garde le choix s'il existe toujours, sinon le premier écran.
            if !items.iter().any(|i| Some(i.info.source) == picker.selected) {
                picker.selected = items.first().map(|i| i.info.source);
                picker.tab = 0;
            }
            picker.items = Some(items);
        }

        let p = pal();
        let mut keep = true;
        let mut start = false;
        let mut reload = false;
        let mut fix_camera = false;
        let mut tune = None;
        let look = self.settings.camera_look.clone();
        let camera_access = self.consent.camera;
        // Une seule webcam s'allume, et seulement dans son onglet.
        let filmed = match picker.selected {
            Some(Source::Camera(id)) if picker.tab == 2 => Some(id),
            _ => None,
        };
        let filmed = filmed.filter(|_| match camera_access {
            Access::Refused => false,
            // Windows attend qu'on ait lu pourquoi il pose la question.
            Access::Ask => picker.lit,
            _ => true,
        });
        if picker.preview.as_ref().map(|s| s.id) != filmed {
            picker.preview = filmed.map(super::webcam::Studio::open);
        }
        if let Some(s) = &mut picker.preview {
            s.refresh(ctx);
        }
        let lost = picker.preview.as_ref().and_then(|s| s.error());
        let mut retry = false;
        let title = if picker.change {
            tr("Que veux-tu montrer à la place ?")
        } else {
            tr("Que veux-tu montrer ?")
        };
        let mut wanted = picker.voices;
        let open = form::dialog(ctx, "share-picker", 720.0, title, "", |ui| {
            let Some(items) = &picker.items else {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(tr("Recherche des écrans et des fenêtres…")).color(p.dim),
                    );
                });
                ui.add_space(40.0);
                form::ending(ui, |ui| {
                    if Btn::quiet(tr("Annuler")).show(ui) {
                        keep = false;
                    }
                });
                return;
            };
            let is_window = |s: Source| matches!(s, Source::Window(_));
            let count = |tab| {
                items
                    .iter()
                    .filter(|i| tab_of(i.info.source) == tab)
                    .count()
            };
            // Les boutons restent en vue : seul le reste défile dans une petite fenêtre.
            let tall = (ctx.screen_rect().height() - 190.0 - 64.0).max(160.0);
            let body = egui::ScrollArea::vertical()
                .id_salt("share-options")
                .max_height(tall)
                .min_scrolled_height(tall)
                .auto_shrink([false, true]);
            let ready = body.show(ui, |ui| {
                let labels = [tr("Écrans"), tr("Applications"), tr("Webcam")];
                let texts: Vec<String> = (0..3)
                    .map(|i| format!("{}  {}", labels[i], count(i)))
                    .collect();
                let tabs: Vec<(usize, &str)> =
                    texts.iter().map(String::as_str).enumerate().collect();
                ui.horizontal(|ui| {
                    if form::segments(ui, &mut picker.tab, &tabs) {
                        // Le choix suit l'onglet affiché.
                        picker.selected = items
                            .iter()
                            .find(|it| tab_of(it.info.source) == picker.tab)
                            .map(|it| it.info.source);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let tip = tr("Relire la liste des écrans et des fenêtres ouvertes");
                        let b = Btn::quiet(tr("Actualiser")).icon(icons::REFRESH).small();
                        reload = b.ui(ui).on_hover_text(tip).clicked();
                    });
                });
                if picker.tab == 2 || picker.with_camera {
                    match camera_access {
                        Access::Refused => {
                            let text = tr("Windows bloque ta webcam");
                            fix_camera = form::banner(ui, icons::CAMERA, text, tr("Réactiver"));
                        }
                        Access::Ask => form::note(
                            ui,
                            tr("Windows va te demander l'accès à ta webcam. Réponds « Oui » : si tu réponds « Non », personne ne te verra."),
                        ),
                        _ => {}
                    }
                }
                let shown: Vec<&Item> = items
                    .iter()
                    .filter(|i| tab_of(i.info.source) == picker.tab)
                    .collect();
                // Les options de la webcam prennent un peu de la place des vignettes.
                let lines = shown.len().div_ceil(3).max(1) as f32;
                let room = (ctx.screen_rect().height() - 540.0).clamp(182.0, 372.0);
                let room = room.min(lines * 182.0);
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .min_scrolled_height(room)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if shown.is_empty() {
                            ui.add_space(30.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                RichText::new(if picker.tab == 1 {
                                    tr("Aucune fenêtre ouverte à partager. Une fenêtre réduite \
                                     dans la barre des tâches n'apparaît pas : affiche-la puis \
                                     clique sur Actualiser.")
                                } else if picker.tab == 2 {
                                    tr("Aucune webcam trouvée. Branche-la puis clique sur \
                                     Actualiser.")
                                } else {
                                    tr("Aucun écran trouvé.")
                                })
                                .color(p.dim),
                            );
                            });
                            return;
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                            for item in shown {
                                let selected = picker.selected == Some(item.info.source);
                                let live = picker.preview.as_ref().filter(|s| {
                                    item.info.source == Source::Camera(s.id)
                                });
                                let r = source_card(ui, item, selected, live);
                                if r.clicked() {
                                    picker.selected = Some(item.info.source);
                                    picker.lit |= picker.tab == 2;
                                    retry = live.is_some() && lost.is_some();
                                }
                                if r.double_clicked() {
                                    picker.selected = Some(item.info.source);
                                    start = true;
                                }
                            }
                        });
                    });
                let chosen = items
                    .iter()
                    .find(|i| Some(i.info.source) == picker.selected);
                let can_sound = sound_available(picker.selected);
                let alone = picker.tab == 2;
                let one_app = chosen.is_some_and(|i| is_window(i.info.source));
                let hint = if !can_sound {
                    tr("Possible depuis Windows seulement, pour le moment").to_string()
                } else if one_app && !picker.all_sound {
                    match chosen.map(|i| i.info.detail.as_str()) {
                        Some(app) if !app.is_empty() => tf!("Seulement celui de {}", app),
                        _ => tr("Seulement celui de cette application").to_string(),
                    }
                } else {
                    tr("Tout le son du PC, sauf les voix de Zogmate").to_string()
                };
                form::group(ui, "", |ui| {
                    if alone {
                        let hint = match &picker.preview {
                            _ if lost.is_some() => {
                                tr("Pas d'image. Clique dessus pour réessayer")
                            }
                            Some(_) => tr("Toi seul la vois tant que tu ne partages pas"),
                            None if camera_access == Access::Ask => {
                                tr("Clique sur ta webcam pour te voir")
                            }
                            None => "",
                        };
                        form::row(ui, tr("Ta webcam seule"), hint, 10.0, |_| ());
                        if let Some(Source::Camera(id)) = picker.selected
                            && super::webcam::entry(ui, &look)
                        {
                            tune = Some(id);
                        }
                    } else {
                        ui.add_enabled_ui(can_sound, |ui| {
                            let mut on = picker.audio && can_sound;
                            if form::toggle(ui, &mut on, tr("Partager aussi le son"), &hint) {
                                picker.audio = on;
                            }
                        });
                        if one_app && can_sound && picker.audio {
                            let kinds =
                                [(false, tr("Cette application")), (true, tr("Tout le PC"))];
                            form::pick(ui, tr("Quel son"), "", &mut picker.all_sound, &kinds);
                        }
                        ui_camera_choice(
                            ui,
                            &mut picker.with_camera,
                            &mut picker.camera,
                            &mut picker.place,
                            &mut picker.size,
                            &picker.cameras,
                            (
chosen.and_then(|i| i.texture.as_ref()),
look.shape.ratio().unwrap_or(16.0 / 9.0),
),
                        );
                        if picker.with_camera
                            && let Some(id) = picker.camera
                            && super::webcam::entry(ui, &look)
                        {
                            tune = Some(id);
                        }
                    }
                    let v = self.view.as_ref();
                    let aimed = v.filter(|v| v.reaches.is_some());
                    if let Some(v) = aimed {
                        super::reach::choice(ui, v, &mut picker.reach);
                    }
                    let reach = aimed.map(|_| picker.reach);
                    // Réservé au canal, personne n'écoute d'ailleurs.
                    if can_voice
                        && reach != Some(Reach::Channel)
                        && let Some(v) = v
                    {
                        form::toggle(
                            ui,
                            &mut wanted,
                            tr("Partager les voix de mon canal"),
                            super::reach::voices_hint(v, reach),
                        );
                    }
                    let s = &mut self.settings;
                    if !alone
                        && !s.sparks_off
                        && form::toggle(
                            ui,
                            &mut s.share_hides_sparks,
                            tr("Cacher mon solde de Sparks"),
                            tr("Il disparaît de Zogmate tant que tu partages ton écran"),
                        )
                    {
                        s.save();
                    }
                    if super::prefs::share_quality(ui, s) {
                        s.save();
                    }
                    if !alone
                        && form::toggle(
                            ui,
                            &mut s.share_stretched,
                            tr("Étirer l'image"),
                            tr("Un jeu en 4/3 remplit l'image, sans bandes noires"),
                        )
                    {
                        s.save();
                    }
                });
                chosen.is_some()
            });
            form::ending(ui, |ui| {
                let label = if picker.change {
                    tr("Changer")
                } else {
                    tr("Partager")
                };
                let b = Btn::main(label).icon(icons::SCREEN).enabled(ready.inner);
                start |= b.show(ui);
                if Btn::quiet(tr("Annuler")).show(ui) {
                    keep = false;
                }
            });
        });
        picker.voices = wanted;
        keep &= open;
        if let Some(id) = tune {
            self.open_studio(id);
        }
        if fix_camera {
            self.consent.card = Some(What::Camera);
        }
        // Elle a pu se libérer depuis.
        if retry || reload && lost.is_some() {
            picker.preview = None;
        }
        if reload {
            picker.rx = load_sources(ctx);
            picker.items = None;
        }
        if start
            && let Some(item) = picker
                .items
                .as_ref()
                .and_then(|l| l.iter().find(|i| Some(i.info.source) == picker.selected))
        {
            let source = item.info.source;
            if let Some(s) = picker.preview.take() {
                s.hand_over();
            }
            let audio = picker.audio && sound_available(Some(source));
            if picker.tab != 2 {
                self.settings.share_audio = picker.audio;
            }
            let all_sound = picker.all_sound && matches!(source, Source::Window(_));
            if matches!(source, Source::Window(_)) {
                self.settings.share_all_sound = picker.all_sound;
            }
            if picker.tab != 2 {
                self.settings.share_camera = picker.with_camera;
            }
            self.settings.camera_id = picker.camera;
            self.settings.camera_place = picker.place;
            self.settings.camera_size = picker.size;
            self.settings.save();
            self.set_share_voices(picker.voices);
            let asked = self.reach_here(picker.reach);
            let camera = picker
                .camera
                .filter(|_| picker.with_camera && picker.tab != 2)
                .map(|id| CameraOptions {
                    id,
                    place: picker.place,
                    size: picker.size,
                });
            let sharing = Sharing {
                source,
                title: source_texts(&item.info).0,
                sound: audio,
                all_sound,
                hearing: None,
                failed: None,
                camera,
                reach: picker.reach,
            };
            let opts = self.settings.saving().share(ShareOptions {
                source,
                audio,
                all_sound,
                max_height: self.settings.share_height,
                stretch: self.settings.share_stretched,
                fps: self.settings.share_fps,
                quality: 70,
                camera,
                reach: asked,
            });
            // Le partage a pu s'arrêter pendant le choix : on en démarre un.
            if self.view.as_ref().is_some_and(|v| v.sharing) {
                self.set_share_reach(picker.reach);
                self.stage.next_sharing = Some(sharing);
                self.cmd(Command::ChangeShare(opts));
            } else {
                if asked.is_some() {
                    self.keep_reach(picker.reach);
                }
                self.stage.sharing = Some(sharing);
                self.cmd(Command::StartShare(opts));
            }
            return;
        }
        if keep {
            self.stage.picker = Some(picker);
        }
    }

    // -----------------------------------------------------------------------
    // Scène : les partages que je regarde
    // -----------------------------------------------------------------------

    /// Ne plus regarder ce partage. Une webcam seule est juste masquée.
    pub(super) fn unwatch(&mut self, id: ClientId) {
        self.stage.zooms.remove(&id);
        self.textures.remove(&id);
        if is_camera(id) {
            self.stage.hidden_cameras.insert(owner(id));
            return;
        }
        self.stage.hidden_cameras.remove(&id);
        self.textures.remove(&(id | CAMERA));
        if let Some(v) = &mut self.view {
            v.watching.remove(&id);
        }
        self.cmd(Command::Unwatch(id));
    }

    fn unwatch_all(&mut self) {
        for id in std::mem::take(&mut self.stage.order) {
            if !is_camera(id) {
                self.unwatch(id);
            }
        }
    }

    /// Nom affiché d'une tuile.
    pub(super) fn tile_name(&self, id: ClientId) -> String {
        let name = self.view.as_ref().map(|v| v.nick(owner(id)));
        let name = name.unwrap_or_default();
        if is_camera(id) {
            tf!("{}, webcam", name)
        } else {
            name
        }
    }

    /// Met à jour la texture d'un partage si une nouvelle image est arrivée.
    fn refresh_texture(&mut self, ctx: &egui::Context, id: ClientId) {
        // Personne ne voit une fenêtre réduite : l'image suivante attendra.
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            return;
        }
        let Some(session) = &self.session else { return };
        let screens = session.screens.lock().unwrap();
        let Some(view) = screens.get(&owner(id)) else {
            return;
        };
        let version = if is_camera(id) {
            view.camera_version
        } else {
            view.version
        };
        if self
            .textures
            .get(&id)
            .is_some_and(|(_, ver)| *ver == version)
        {
            return;
        }
        let Some((size, pixels)) = view.part(is_camera(id)) else {
            return;
        };
        let light = super::stand::mean(&pixels);
        let old = self.stage.light.unwrap_or(light);
        self.stage.light = Some(std::array::from_fn(|i| old[i] + (light[i] - old[i]) * 0.12));
        let img = egui::ColorImage::from_rgba_premultiplied(size, &pixels);
        match self.textures.get_mut(&id) {
            Some((tex, ver)) => {
                repaint(tex, img);
                *ver = version;
            }
            None => {
                let tex =
                    ctx.load_texture(format!("screen-{id}"), img, egui::TextureOptions::LINEAR);
                self.textures.insert(id, (tex, version));
            }
        }
    }

    /// Les partages regardés, dans une fenêtre posée sur l'application : elle
    /// se déplace, s'agrandit et reste là quand on change de canal ou de page.
    pub(super) fn ui_stage(&mut self, ctx: &egui::Context) {
        let was_apart = self.stage.window.is_some();
        // Sur une autre page, ces touches servent à autre chose.
        if self.page == super::Page::Server && !self.settings_open {
            self.remote_keys(ctx);
        }
        self.ui_stage_place(ctx);
        // Les deux fenêtres partagent la même carte graphique : seule
        // l'application attend l'écran, sinon les images iraient moitié moins vite.
        if was_apart || self.stage.window.is_some() {
            wait_for_screen(&ctx.layer_painter(egui::LayerId::background()), true);
        }
    }

    fn ui_stage_place(&mut self, ctx: &egui::Context) {
        if self.view.is_none() {
            self.close_stage_window();
        }
        let Some(v) = &self.view else { return };
        // L'ordre suit ce qu'on regarde : les nouveaux partages à la fin.
        let mut watched: Vec<ClientId> = v.watching.iter().copied().collect();
        watched.sort_unstable();
        self.stage.hidden_cameras.retain(|id| watched.contains(id));
        let cameras = self.cameras_apart(&watched);
        let hidden = &self.stage.hidden_cameras;
        self.stage.order.retain(|id| {
            let shown = !is_camera(*id) || cameras.contains(id) && !hidden.contains(&owner(*id));
            watched.contains(&owner(*id)) && shown
        });
        for id in watched {
            if !self.stage.order.contains(&id) {
                self.stage.order.push(id);
            }
        }
        // Chaque webcam se range à côté de son écran.
        for id in cameras {
            if !self.stage.order.contains(&id) && !self.stage.hidden_cameras.contains(&owner(id)) {
                let next = self.stage.order.iter().position(|o| *o == owner(id));
                let at = next.map_or(self.stage.order.len(), |i| i + 1);
                self.stage.order.insert(at, id);
            }
        }
        if self.stage.order.is_empty() {
            self.stage.restore();
            self.stage.solo = None;
            self.close_stage_window();
            return;
        }
        if self.settings.stage_apart {
            self.ui_stage_window(ctx);
            return;
        }
        self.close_stage_window();
        // Sur une autre page, ou si l'on ne voit pas le lobby qui le porte, le
        // partage attend dans sa bulle et reprend sa place au retour.
        let place = self.stage_place();
        let away = self.page != super::Page::Server
            || self.settings_open
            || self.desk.is_some()
            || self.room.is_some()
            || place == Place::Scene && !self.scene_visible();
        self.stage.docked = !away && place != Place::Float;
        if self.stage.docked && !self.stage.minimized {
            return;
        }
        if self.stage.minimized || away {
            self.ui_bubble(ctx);
            return;
        }
        let p = pal();
        let screen = ctx.screen_rect();
        let frame = egui::Frame::new()
            .fill(p.panel)
            .stroke(egui::Stroke::new(1.0_f32, p.line))
            .corner_radius(12)
            .shadow(ctx.style().visuals.window_shadow)
            .inner_margin(egui::Margin::symmetric(8, 6));
        // La taille d'une fenêtre se donne sans son cadre.
        let border = frame.total_margin().sum();
        let place = match self.settings.stage_rect {
            Some([x, y, w, h]) => egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h)),
            None => {
                let size = egui::vec2(screen.width() * 0.5, screen.height() * 0.52);
                let corner = screen.right_top() + egui::vec2(-size.x - 24.0, 56.0);
                egui::Rect::from_min_size(corner, size)
            }
        };
        let window = egui::Window::new("partages")
            .title_bar(false)
            .collapsible(false)
            .frame(frame)
            .min_size([300.0, 190.0])
            .default_rect(place.intersect(screen.shrink(8.0)))
            .resizable(true);
        let shown = window.show(ctx, |ui| self.stage_content(ui));
        let Some(shown) = shown else { return };
        // Les outils des messages passent dessous.
        if !self.settings_open {
            ctx.move_to_top(shown.response.layer_id);
        }
        // Lâchée hors de l'application : elle devient une fenêtre à part.
        // La souris n'est plus suivie dehors une fois le bouton relâché.
        if shown.response.dragged()
            && let Some(at) = ctx.input(|i| i.pointer.latest_pos())
        {
            self.stage.dragged_to = Some(at);
        }
        if !shown.response.dragged()
            && let Some(at) = self.stage.dragged_to.take()
            && !screen.expand(4.0).contains(at)
        {
            let size = shown.response.rect.size() - border;
            self.detach_stage(ctx, at - egui::vec2(size.x / 2.0, 14.0), size);
            return;
        }
        // Sa place est gardée une fois la souris relâchée.
        if !ctx.input(|i| i.pointer.any_down()) {
            let r = shown.response.rect;
            let size = r.size() - border;
            let now = [r.left(), r.top(), size.x, size.y].map(f32::round);
            let known = self.settings.stage_rect;
            if known.is_none_or(|k| k.iter().zip(now).any(|(a, b)| (a - b).abs() > 2.0)) {
                self.settings.stage_rect = Some(now);
                self.unsaved = Some(std::time::Instant::now());
            }
        }
    }

    /// Les partages regardés sont-ils au centre, à la place du lobby ?
    pub(super) fn stage_open(&self) -> bool {
        self.stage_place() == Place::Center && self.stage_docked()
    }

    /// Les partages regardés sont-ils sur l'écran du lobby ?
    pub(super) fn stage_in_scene(&self) -> bool {
        self.stage_place() == Place::Scene && self.stage_docked()
    }

    /// Où sont les partages en ce moment.
    pub(super) fn stage_place(&self) -> Place {
        match self.settings.stage_place {
            // Sans scène, pas d'écran dans le lobby : les partages vont au centre.
            Place::Scene if self.stage.raised || self.settings.scene_hidden => Place::Center,
            place => place,
        }
    }

    fn set_stage_place(&mut self, place: Place) {
        self.stage.raised = false;
        self.settings.stage_place = place;
        self.settings.save();
    }

    fn stage_docked(&self) -> bool {
        let s = &self.stage;
        s.docked && !s.order.is_empty() && !s.minimized && !self.settings.stage_apart
    }

    /// Le lobby est à l'écran : ni un tchat au centre, ni le panneau qui prend
    /// toute la place d'une fenêtre étroite.
    fn scene_visible(&self) -> bool {
        self.lobby_open() && (self.whole || !(self.narrow && self.side_open()))
    }

    /// Les partages montrés sur l'écran du lobby, puis ceux qu'on m'y propose.
    fn scene_shares(&self) -> (Vec<ClientId>, Vec<(ClientId, String)>) {
        let Some(v) = &self.view else {
            return Default::default();
        };
        let mine = v.my_channel();
        let mut waiting: Vec<(ClientId, String)> = v
            .clients
            .values()
            .filter(|c| c.sharing && c.id != v.me && c.channel == mine)
            .filter(|c| !v.watching.contains(&c.id))
            .map(|c| (c.id, c.nickname.clone()))
            .collect();
        waiting.sort_unstable();
        let shown = match (self.stage_in_scene(), self.stage.solo) {
            (false, _) => Vec::new(),
            (true, Some(id)) => vec![id],
            (true, None) => self.stage.order.clone(),
        };
        (shown, waiting)
    }

    /// Forme de l'écran du lobby, et s'il montre quelque chose ; rien quand
    /// personne ne partage.
    pub(super) fn scene_screen_shape(&self) -> Option<(f32, bool)> {
        let (shown, waiting) = self.scene_shares();
        if shown.is_empty() && waiting.is_empty() {
            return None;
        }
        // Un partage seul donne sa forme à l'écran.
        let ratio = match shown.as_slice() {
            [one] => self.textures.get(one).map(|(t, _)| t.size_vec2()),
            _ => None,
        };
        let ratio = ratio.map_or(16.0 / 9.0, |s| (s.x / s.y.max(1.0)).clamp(0.6, 3.6));
        Some((ratio, !shown.is_empty()))
    }

    /// Couleur de la lumière que l'image jette autour d'elle.
    pub(super) fn scene_light(&self) -> Color32 {
        super::stand::glare(self.stage.light.unwrap_or([150.0, 165.0, 210.0]))
    }

    /// L'écran du lobby : les partages que je regarde, et ceux que je peux
    /// regarder. Son cadre est déjà peint ; `full` est sa plus grande largeur.
    /// Renvoie son milieu quand on y regarde quelque chose.
    pub(super) fn ui_scene_screen(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        full: f32,
    ) -> Option<egui::Pos2> {
        let (shown, waiting) = self.scene_shares();
        for id in &shown {
            self.refresh_texture(ui.ctx(), *id);
        }
        let frame = screen.expand(super::stand::FRAME);
        // Tant qu'on ne regarde rien, il est plus petit qu'il ne le sera.
        self.stage.scene_width = if shown.is_empty() {
            screen.width().max(full * self.settings.screen_size)
        } else {
            screen.width()
        };
        if shown.is_empty() {
            let weights = vec![1.0; waiting.len()];
            let rects = tile_rects(Layout::Grid, screen, &weights, 0.5, 8.0);
            for ((id, name), rect) in waiting.iter().zip(rects) {
                if self.waiting_tile(ui, rect, *id, name) {
                    self.apply(super::Action::Watch(*id));
                }
            }
            if waiting.len() > 1 && !self.stage_docked() && self.stage.order.is_empty() {
                self.ui_watch_all(ui, screen, waiting.len());
            }
            // Regardé dans une autre fenêtre : le lobby ne le montre pas deux fois.
            return None;
        }

        let (layout, _, rects) = self.placed(&shown, self.settings.stage_layout, screen, 8.0);
        for (i, (id, rect)) in shown.iter().zip(rects).enumerate() {
            let name = self.tile_name(*id);
            let side = layout == Layout::Focus && i > 0;
            let act = self.stage_tile(ui, rect, *id, &name, side, super::stand::ROUND);
            self.tile_act(ui.ctx(), *id, act);
        }
        let over = ui.rect_contains_pointer(frame);
        if over {
            self.scene_tools(ui, screen, shown.len());
        }
        let tip = tr("Tire un coin pour changer la taille, double-clique pour la remettre");
        if let Some((size, done)) = super::stand::corners(ui, screen, full, over, tip) {
            self.set_screen_size(size, done);
        }
        Some(screen.center())
    }

    /// Pas la place d'un écran au-dessus des flammes : un bouton suffit.
    pub(super) fn ui_scene_buttons(&mut self, ui: &mut egui::Ui, room: egui::Rect) {
        let (_, waiting) = self.scene_shares();
        let size = egui::vec2(150.0, 34.0);
        for (i, (id, name)) in waiting.iter().take(2).enumerate() {
            let at = room.right_top() - egui::vec2(size.x, -(i as f32) * (size.y + 6.0));
            if self.waiting_tile(ui, egui::Rect::from_min_size(at, size), *id, name) {
                self.apply(super::Action::Watch(*id));
            }
        }
    }

    /// Sans la scène, les partages proposés dans mon canal s'annoncent au-dessus
    /// du tchat.
    pub(super) fn ui_share_offers(&mut self, ui: &mut egui::Ui) {
        if !self.chat_fills() {
            return;
        }
        let (_, waiting) = self.scene_shares();
        let mut watch = None;
        let mut all = false;
        match waiting.as_slice() {
            [] => return,
            [(id, name)] => {
                let text = tf!("{} partage son écran", name);
                if super::form::banner(ui, icons::SCREEN, &text, tr("Regarder")) {
                    watch = Some(*id);
                }
            }
            many => {
                let text = tf!("{} personnes partagent leur écran", many.len());
                let count = many.len().min(super::remote::MOST);
                let action = tf!("Regarder les {} à la fois", count);
                all = super::form::banner(ui, icons::SCREEN, &text, &action);
            }
        }
        if let Some(id) = watch {
            self.apply(super::Action::Watch(id));
        } else if all {
            self.divide(waiting.len().min(super::remote::MOST));
        }
        ui.add_space(4.0);
    }

    /// Un partage qu'on ne regarde pas encore : qui partage, et de quoi le
    /// regarder. Aucune image n'arrive avant qu'on le demande.
    fn waiting_tile(&self, ui: &mut egui::Ui, rect: egui::Rect, id: ClientId, name: &str) -> bool {
        let r = ui.interact(rect, ui.id().with(("ecran", id)), egui::Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let y = rect.center().y;
        let low = rect.height() < 90.0;
        if !low {
            painter.rect_filled(rect, super::stand::ROUND, Color32::from_rgb(9, 9, 12));
        }
        if !low {
            let text = tf!("{} partage son écran", name);
            let font = egui::FontId::proportional(14.0);
            let soft = Color32::from_gray(200);
            let mut job = egui::text::LayoutJob::simple_singleline(text, font, soft);
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 24.0);
            let galley = painter.layout_job(job);
            let at = egui::pos2(rect.center().x - galley.size().x / 2.0, y - 32.0);
            painter.galley(at, galley, soft);
        }
        let label = tr("Regarder");
        let font = theme::bold_font(14.0);
        // Trop étroit pour les deux : le nom dit lequel on ouvre.
        let what = if rect.width() < 170.0 {
            name.to_string()
        } else if low {
            format!("{label} : {name}")
        } else {
            label.to_string()
        };
        let mut job = egui::text::LayoutJob::simple_singleline(what, font, Color32::WHITE);
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 32.0).max(40.0));
        let text = painter.layout_job(job);
        let at = egui::pos2(rect.center().x, if low { y } else { y + 14.0 });
        let size = egui::vec2(text.size().x + 32.0, 34.0);
        let pill = egui::Rect::from_center_size(at, size);
        let (fill, ink) = if r.hovered() {
            (Color32::WHITE, theme::INK)
        } else {
            (theme::ORANGE, theme::INK)
        };
        painter.rect_filled(pill, 17.0, fill);
        painter.galley_with_override_text_color(pill.center() - text.size() / 2.0, text, ink);
        r.widget_info(|| {
            let what = format!("{label} : {name}");
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, what)
        });
        r.clicked()
    }

    /// Au survol de l'écran du lobby : où le mettre, et les autres partages.
    fn scene_tools(&mut self, ui: &mut egui::Ui, screen: egui::Rect, shown: usize) {
        if screen.width() < 300.0 {
            return;
        }
        let size = egui::vec2(124.0, 40.0);
        // Avec plusieurs images, leurs noms restent visibles au-dessus.
        let low = shown > 1 && screen.height() > 200.0;
        let top = screen.top() + if low { 52.0 } else { 8.0 };
        let at = egui::pos2(screen.center().x - size.x / 2.0, top);
        let bar = egui::Rect::from_min_size(at, size);
        ui.painter()
            .rect_filled(bar, 20.0, theme::INK.gamma_multiply(0.92));
        let row = egui::Layout::left_to_right(egui::Align::Center);
        let inner = bar.shrink2(egui::vec2(6.0, 3.0));
        let builder = egui::UiBuilder::new().max_rect(inner).layout(row);
        let mut place = None;
        let mut apart = false;
        ui.scope_builder(builder, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut button = |icon: &str, tip: &str| {
                let ink = Some(Color32::WHITE);
                icons::button_with(ui, icon, tip, 34.0, ink, false).clicked()
            };
            if button(icons::TV, tr("Afficher en grand, au centre")) {
                place = Some(Place::Center);
            }
            let tip = tr("Fenêtre flottante, par-dessus le lobby");
            if button(icons::FLOATING, tip) {
                place = Some(Place::Float);
            }
            let tip = tr("Ouvrir dans une fenêtre à part, à poser sur l'écran de ton choix");
            apart = button(icons::OPEN, tip);
        });
        if let Some(place) = place {
            self.set_stage_place(place);
        }
        if apart {
            self.settings.stage_apart = true;
            self.settings.save();
        }
        // Le lobby en plein écran n'a pas de bandeau.
        if self.whole {
            self.ui_remote_over(ui, screen, top + 46.0);
        }
    }

    /// Personne n'est encore regardé : de quoi voir tout le monde à la fois.
    fn ui_watch_all(&mut self, ui: &mut egui::Ui, screen: egui::Rect, sharing: usize) {
        if screen.width() < 300.0 || screen.height() < 150.0 {
            return;
        }
        let count = sharing.min(super::remote::MOST);
        let text = tf!("Regarder les {} à la fois", count);
        let galley = ui
            .painter()
            .layout_no_wrap(text.clone(), theme::bold_font(13.5), theme::INK);
        // Entre les tuiles, là où rien n'est écrit.
        let y = if sharing > 2 {
            screen.center().y
        } else {
            screen.bottom() - 28.0
        };
        let size = galley.size() + egui::vec2(28.0, 14.0);
        let pill = egui::Rect::from_center_size(egui::pos2(screen.center().x, y), size);
        let r = ui.interact(pill, ui.id().with("tout-regarder"), egui::Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = if r.hovered() {
            Color32::WHITE
        } else {
            Color32::from_gray(215)
        };
        ui.painter().rect_filled(pill, size.y / 2.0, fill);
        let at = pill.center() - galley.size() / 2.0;
        ui.painter().galley(at, galley, theme::INK);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &text));
        if r.clicked() {
            self.divide(count);
        }
    }

    /// Ce qu'on a demandé à une tuile.
    fn tile_act(&mut self, ctx: &egui::Context, id: ClientId, act: TileAct) {
        let pos = |all: &[ClientId], id| all.iter().position(|x| *x == id);
        match act {
            TileAct::None => {}
            TileAct::Close => self.unwatch(id),
            TileAct::Choose => self.choose(id),
            TileAct::Solo => {
                self.stage.solo = match self.stage.solo {
                    Some(_) => None,
                    None => Some(id),
                };
                self.choose(id);
            }
            TileAct::Front => {
                self.choose(id);
                if let Some(i) = pos(&self.stage.order, id) {
                    self.stage.order.swap(0, i);
                }
            }
            TileAct::Dropped(other) => {
                let all = &mut self.stage.order;
                if let (Some(i), Some(j)) = (pos(all, other), pos(all, id)) {
                    all.swap(i, j);
                }
            }
            TileAct::Fullscreen => {
                self.stage.fullscreen = Some(id);
                self.choose(id);
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            }
        }
    }

    /// Les partages au centre, et la bande dessous, qui continue de parler.
    pub(super) fn ui_stage_center(&mut self, ui: &mut egui::Ui, actions: &mut Vec<super::Action>) {
        let all = ui.available_rect_before_wrap();
        // Qui a masqué la scène ne veut pas de flammes au centre non plus.
        let band = all.height() > 360.0 && !self.settings.scene_hidden;
        let strip = if band { 104.0 } else { 0.0 };
        let place = |rect: egui::Rect| egui::UiBuilder::new().max_rect(rect);
        let top = all
            .with_max_y(all.bottom() - strip)
            .shrink2(egui::vec2(14.0, 4.0));
        ui.scope_builder(place(top), |ui| self.stage_content(ui));
        if strip > 0.0 {
            let low = all.with_min_y(all.bottom() - strip);
            ui.scope_builder(place(low), |ui| self.ui_band(ui, actions));
        }
    }

    /// Tuiles des webcams que ces partages envoient à part.
    fn cameras_apart(&self, watched: &[ClientId]) -> Vec<ClientId> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let screens = session.screens.lock().unwrap();
        let apart = |id: &&ClientId| screens.get(id).is_some_and(|s| s.pane.is_some());
        watched.iter().filter(apart).map(|id| id | CAMERA).collect()
    }

    /// Partages regardés, sans compter les webcams.
    pub(super) fn shares(&self) -> Vec<ClientId> {
        let all = self.stage.order.iter();
        all.copied().filter(|id| !is_camera(*id)).collect()
    }

    /// Passe les partages dans une fenêtre à part, posée à cet endroit de
    /// l'application (qui peut être en dehors).
    fn detach_stage(&mut self, ctx: &egui::Context, at: egui::Pos2, size: egui::Vec2) {
        let app = ctx.input(|i| i.viewport().inner_rect.map(|r| r.min));
        let at = (app.unwrap_or_default() + at.to_vec2()) * ctx.pixels_per_point();
        self.settings.stage_window = Some(StageWindow {
            at: [at.x as i32, at.y as i32],
            size: size.into(),
            maximized: false,
        });
        self.settings.stage_apart = true;
        self.settings.save();
        ctx.request_repaint();
    }

    fn close_stage_window(&mut self) {
        if self.stage.window.take().is_some() {
            self.stage.fullscreen = None;
            self.stage.whole = false;
        }
    }

    /// Un partage de plus à regarder : sa fenêtre revient devant si elle était
    /// réduite dans la barre des tâches.
    pub(super) fn raise_stage(&self) {
        if self.stage.window.is_some() {
            let show = egui::ViewportCommand::Minimized(false);
            self.ctx.send_viewport_cmd_to(stage_viewport(), show);
        }
    }

    /// Les partages regardés, dans leur propre fenêtre du système.
    fn ui_stage_window(&mut self, ctx: &egui::Context) {
        let title = match (self.shares().as_slice(), &self.view) {
            ([id], Some(v)) => tf!("Partage de {}", v.nick(*id)),
            (all, _) => tf!("{} partages d'écran", all.len()),
        };
        let opening = self.stage.window.is_none();
        if opening {
            let screens = super::overlay::screen_rects(ctx.pixels_per_point());
            let place = self.settings.stage_window;
            let mut builder = egui::ViewportBuilder::default()
                .with_min_inner_size([300.0, 190.0])
                .with_inner_size(place.map_or([800.0, 480.0], |p| p.size));
            if let Some(icon) = super::app_icon() {
                builder = builder.with_icon(icon);
            }
            let place = place.filter(|p| p.reachable(&screens));
            if let Some(p) = place {
                let scale = ctx.pixels_per_point();
                builder = builder.with_position([p.at[0] as f32 / scale, p.at[1] as f32 / scale]);
            }
            self.stage.window = Some(Opened { builder, place });
        }
        let Some(opened) = &mut self.stage.window else {
            return;
        };
        let builder = opened.builder.clone().with_title(&title);
        let place = opened.place.take();
        ctx.show_viewport_immediate(stage_viewport(), builder, |ctx, _| {
            if let Some(p) = place {
                // L'échelle de l'écran où elle s'est ouverte est connue.
                let scale = ctx.pixels_per_point();
                let at = egui::pos2(p.at[0] as f32 / scale, p.at[1] as f32 / scale);
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(at));
                if p.maximized {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                }
            }
            self.stage_window_content(ctx, place.is_some());
        });
        if opening {
            super::extras::tint_titlebars();
        }
    }

    fn stage_window_content(&mut self, ctx: &egui::Context, moving: bool) {
        let info = ctx.input(|i| i.viewport().clone());
        if info.close_requested() {
            self.unwatch_all();
            ctx.request_repaint();
            return;
        }
        // Réduite dans la barre des tâches : rien à dessiner, le son continue.
        if info.minimized == Some(true) {
            return;
        }
        self.remote_keys(ctx);
        if !self.stage_fullscreen_page(ctx) {
            let frame = egui::Frame::new()
                .fill(pal().panel)
                .inner_margin(egui::Margin::symmetric(8, 6));
            egui::CentralPanel::default()
                .frame(frame)
                .show(ctx, |ui| self.stage_content(ui));
        }
        wait_for_screen(&ctx.layer_painter(egui::LayerId::background()), false);

        // Sa place est gardée une fois la souris relâchée.
        let busy = moving || info.fullscreen == Some(true) || self.stage.is_full();
        if busy || !self.settings.stage_apart || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let (Some(outer), Some(inner)) = (info.outer_rect, info.inner_rect) else {
            return;
        };
        let corner = outer.min * ctx.pixels_per_point();
        let mut now = StageWindow {
            at: [corner.x.round() as i32, corner.y.round() as i32],
            size: [inner.width().round(), inner.height().round()],
            maximized: info.maximized == Some(true),
        };
        let known = self.settings.stage_window;
        if now.maximized {
            // Agrandie, elle garde la taille qu'elle retrouvera ensuite. Les
            // bords d'une fenêtre agrandie dépassent un peu de l'écran.
            now.at = now.at.map(|v| v + 40);
            if let Some(k) = known {
                now.size = k.size;
                let at = egui::pos2(k.at[0] as f32, k.at[1] as f32);
                if (outer * ctx.pixels_per_point()).contains(at) {
                    now.at = k.at;
                }
            }
        }
        if known != Some(now) {
            self.settings.stage_window = Some(now);
            self.unsaved = Some(std::time::Instant::now());
        }
    }

    /// Les partages réduits : une bulle ronde qui montre le premier. On la
    /// déplace en la faisant glisser, un clic rouvre la fenêtre.
    fn ui_bubble(&mut self, ctx: &egui::Context) {
        const SIDE: f32 = 88.0;
        let p = pal();
        let Some(&id) = self.shares().first() else {
            return;
        };
        self.refresh_bubble(ctx, id);
        // Les grandes images ne servent plus tant que la bulle est là.
        self.textures.clear();
        let screen = ctx.screen_rect().shrink(SIDE / 2.0 + 6.0);
        let home = screen.right_bottom() - egui::vec2(10.0, 78.0);
        let at = self.stage.bubble_at.unwrap_or(home);
        let at = at.clamp(screen.min, screen.max.max(screen.min));
        let names: Vec<String> = match &self.view {
            Some(_) => self.shares().iter().map(|id| self.tile_name(*id)).collect(),
            None => return,
        };
        let mut close = false;
        let mut open = false;
        let shown = egui::Area::new(egui::Id::new("partages-reduits"))
            .order(egui::Order::Foreground)
            .fixed_pos(at - egui::Vec2::splat(SIDE / 2.0))
            .show(ctx, |ui| {
                let size = egui::Vec2::splat(SIDE);
                let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
                let (c, radius) = (rect.center(), SIDE / 2.0);
                ui.painter().circle_filled(
                    c + egui::vec2(0.0, 3.0),
                    radius,
                    Color32::from_black_alpha(90),
                );
                ui.painter()
                    .circle_filled(c, radius, Color32::from_rgb(9, 9, 12));
                match &self.stage.bubble {
                    Some((_, _, texture)) => egui::Image::new((texture.id(), size))
                        .corner_radius(radius as u8)
                        .paint_at(ui, rect),
                    None => {
                        let gray = Color32::from_gray(170);
                        icons::paint(ui.painter(), icons::MONITOR, c, 30.0, gray);
                    }
                }
                let ring = if r.hovered() { p.strong } else { p.accent };
                ui.painter()
                    .circle_stroke(c, radius - 1.0, egui::Stroke::new(2.5_f32, ring));
                if names.len() > 1 {
                    let spot = c + egui::vec2(radius * 0.72, -radius * 0.72);
                    ui.painter().circle_filled(spot, 11.0, p.accent);
                    ui.painter().text(
                        spot,
                        egui::Align2::CENTER_CENTER,
                        names.len(),
                        egui::FontId::new(12.5, egui::FontFamily::Name("bold".into())),
                        Color32::WHITE,
                    );
                }
                r.widget_info(|| {
                    let label = tr("Rouvrir le partage d'écran");
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
                });
                r.context_menu(|ui| {
                    if icons::item(ui, icons::FULLSCREEN, tr("Rouvrir")).clicked() {
                        open = true;
                        ui.close();
                    }
                    if icons::danger(ui, icons::CLOSE, tr("Ne plus regarder")).clicked() {
                        close = true;
                        ui.close();
                    }
                });
                r.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tf!("{} : clique pour rouvrir", names.join(", ")))
            });
        let r = shown.inner;
        if r.dragged() {
            self.stage.bubble_at = Some(at + r.drag_delta());
        }
        if r.clicked() || open {
            // La rouvrir ramène là où elle se regarde.
            self.stage.restore();
            self.settings_open = false;
            self.desk = None;
            self.room = None;
            self.page = super::Page::Server;
            if self.stage_place() == Place::Scene {
                self.chat.centered = false;
                if self.narrow {
                    self.set_side_open(false);
                }
            }
        }
        if close {
            self.unwatch_all();
        }
    }

    /// Une petite image ronde suffit à la bulle : elle est refaite deux fois
    /// par seconde, sans charger le partage entier sur la carte graphique.
    fn refresh_bubble(&mut self, ctx: &egui::Context, id: ClientId) {
        const SIDE: usize = 176;
        let every = std::time::Duration::from_millis(500);
        if let Some((of, at, _)) = &self.stage.bubble
            && *of == id
            && at.elapsed() < every
        {
            return;
        }
        let Some(session) = &self.session else { return };
        let image = {
            let screens = session.screens.lock().unwrap();
            let Some(([w, h], pixels)) = screens.get(&id).and_then(|s| s.part(false)) else {
                return;
            };
            thumbnail(&pixels, w, h, SIDE)
        };
        let options = egui::TextureOptions::LINEAR;
        let texture = match self.stage.bubble.take() {
            Some((_, _, mut texture)) => {
                texture.set(image, options);
                texture
            }
            None => ctx.load_texture("partage-reduit", image, options),
        };
        self.stage.bubble = Some((id, std::time::Instant::now(), texture));
        ctx.request_repaint_after(every);
    }

    fn stage_content(&mut self, ui: &mut egui::Ui) {
        if self.view.is_none() {
            return;
        }
        let names: HashMap<ClientId, String> = self
            .stage
            .order
            .iter()
            .map(|id| (*id, self.tile_name(*id)))
            .collect();
        let hidden: Vec<(ClientId, String)> = self
            .stage
            .hidden_cameras
            .iter()
            .map(|id| (*id, self.tile_name(*id | CAMERA)))
            .collect();
        let shares = self.shares().len();
        for id in self.stage.order.clone() {
            self.refresh_texture(ui.ctx(), id);
        }
        if self
            .stage
            .solo
            .is_some_and(|s| !self.stage.order.contains(&s))
        {
            self.stage.solo = None;
        }

        let total = self.stage.order.len();
        let mut close_all = false;
        let mut layout = self.settings.stage_layout;

        let apart = self.settings.stage_apart;
        let mut detach = false;

        // ---- Barre de la scène ----
        ui.horizontal(|ui| {
            ui.set_min_height(40.0);
            // À part, la fenêtre a déjà sa barre de titre.
            if !apart {
                ui.label(bold(
                    match shares {
                        1 => tr("Partage d'écran").to_string(),
                        n => tf!("{} partages d'écran", n),
                    },
                    14.5,
                ));
            }
            if self.stage.solo.is_some() && total > 1 {
                if ui
                    .button(tr("Tout afficher"))
                    .on_hover_text(tr("Revenir à tous les partages"))
                    .clicked()
                {
                    self.stage.solo = None;
                }
            } else if total > 1 {
                ui.add_space(6.0);
                for (l, label, tip) in LAYOUTS {
                    if ui
                        .selectable_label(layout == l, tr(label))
                        .on_hover_text(tr(tip))
                        .clicked()
                    {
                        layout = l;
                    }
                }
            }
            for (id, name) in &hidden {
                let text = icons::text(icons::CAMERA, name);
                let again = super::plain(ui, text).on_hover_text(tr("Revoir cette webcam"));
                if again.clicked() {
                    self.stage.hidden_cameras.remove(id);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if apart {
                    let tip = tr("Les partages reviennent dans la fenêtre de Zogmate");
                    let back = super::plain(ui, tr("Remettre dans Zogmate"));
                    if back.on_hover_text(tip).clicked() {
                        self.settings.stage_apart = false;
                        self.settings.save();
                        ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                    }
                    return;
                }
                let tip = tr("Fermer : ne plus rien regarder");
                close_all = icons::button(ui, icons::CLOSE, tip).clicked();
                let tip = tr("Réduire dans une bulle : le son continue");
                if icons::button(ui, icons::MINIMIZE, tip).clicked() {
                    self.stage.minimized = true;
                }
                let tip = tr("Ouvrir dans une fenêtre à part, à poser sur l'écran de ton choix");
                detach = icons::button(ui, icons::OPEN, tip).clicked();
                for (place, icon, tip) in [
                    (
                        Place::Float,
                        icons::FLOATING,
                        tr("Fenêtre flottante, par-dessus le lobby"),
                    ),
                    (Place::Center, icons::TV, tr("Afficher en grand, au centre")),
                    (Place::Scene, icons::FIRE, tr("Sur l'écran du lobby")),
                ] {
                    if place == Place::Scene && self.settings.scene_hidden {
                        continue;
                    }
                    let on = self.stage_place() == place;
                    if icons::button_with(ui, icon, tip, 30.0, None, on).clicked() && !on {
                        self.set_stage_place(place);
                    }
                }
            });
        });
        if detach {
            let ctx = ui.ctx().clone();
            let spot = ui.min_rect();
            // Là où elle a déjà été, sinon sur place.
            if self.settings.stage_window.is_some() {
                self.settings.stage_apart = true;
                self.settings.save();
                ctx.request_repaint();
            } else {
                self.detach_stage(&ctx, spot.min, ui.max_rect().size());
            }
        }
        if layout != self.settings.stage_layout {
            self.settings.stage_layout = layout;
            self.settings.save();
        }

        // ---- Télécommande ----
        // Au centre, elle est déjà dans le bandeau du canal.
        let alone = apart || self.stage_place() == Place::Float;
        if alone && self.has_remote() {
            let size = egui::vec2(ui.available_width(), 38.0);
            let (bar, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            self.ui_remote(ui, bar.shrink2(egui::vec2(2.0, 2.0)), false);
        }

        // ---- Zone des tuiles ----
        let (area, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());

        let shown: Vec<ClientId> = match self.stage.solo {
            Some(id) => vec![id],
            None => self.stage.order.clone(),
        };
        let (layout, weights, rects) = self.placed(&shown, layout, area, 10.0);

        let mut acts = Vec::new();
        for (i, (id, rect)) in shown.iter().zip(&rects).enumerate() {
            let name = names.get(id).cloned().unwrap_or_default();
            let side = layout == Layout::Focus && i > 0 && shown.len() > 1;
            acts.push((*id, self.stage_tile(ui, *rect, *id, &name, side, TILE)));
        }

        // ---- Séparations réglables ----
        if self.stage.solo.is_none() && shown.len() > 1 {
            match layout {
                Layout::Columns | Layout::Rows => {
                    let horizontal = layout == Layout::Columns;
                    let sum: f32 = weights.iter().sum();
                    let length = if horizontal {
                        area.width()
                    } else {
                        area.height()
                    };
                    for i in 0..shown.len() - 1 {
                        let handle = if horizontal {
                            egui::Rect::from_min_max(
                                egui::pos2(rects[i].right() - 2.0, area.top()),
                                egui::pos2(rects[i + 1].left() + 2.0, area.bottom()),
                            )
                        } else {
                            egui::Rect::from_min_max(
                                egui::pos2(area.left(), rects[i].bottom() - 2.0),
                                egui::pos2(area.right(), rects[i + 1].top() + 2.0),
                            )
                        };
                        let moved = divider(ui, handle, horizontal, ("stage-div", i));
                        if moved != 0.0 {
                            let d = moved / length * sum;
                            let min = sum * 0.12;
                            let (a, b) = (weights[i], weights[i + 1]);
                            let d = d.clamp(min - a, b - min);
                            if d.is_finite() && a + d >= min && b - d >= min {
                                self.stage.weights.insert(shown[i], a + d);
                                self.stage.weights.insert(shown[i + 1], b - d);
                            }
                        }
                    }
                }
                Layout::Focus => {
                    let handle = egui::Rect::from_min_max(
                        egui::pos2(rects[0].right() - 2.0, area.top()),
                        egui::pos2(rects[1].left() + 2.0, area.bottom()),
                    );
                    let moved = divider(ui, handle, true, ("stage-div", 0));
                    if moved != 0.0 {
                        self.stage.focus_split =
                            (self.stage.focus_split + moved / area.width()).clamp(0.4, 0.9);
                    }
                }
                Layout::Grid => {}
            }
        }

        for (id, act) in acts {
            self.tile_act(ui.ctx(), id, act);
        }
        if close_all {
            self.unwatch_all();
        }
    }

    /// Partage en plein écran à la place de l'application. Dans une fenêtre à
    /// part, il ne prend que l'écran de celle-ci.
    pub(super) fn ui_stage_fullscreen(&mut self, ctx: &egui::Context) -> bool {
        if self.stage.window.is_some() {
            return false;
        }
        if self.stage.is_full() {
            self.remote_keys(ctx);
        }
        self.stage_fullscreen_page(ctx)
    }

    /// Partage en plein écran : il occupe toute la fenêtre, sans rien autour.
    /// Renvoie vrai tant qu'il est affiché.
    fn stage_fullscreen_page(&mut self, ctx: &egui::Context) -> bool {
        let Some(id) = self.stage.fullscreen else {
            return self.stage.whole && self.stage_whole_page(ctx);
        };
        let watching = self
            .view
            .as_ref()
            .is_some_and(|v| v.watching.contains(&owner(id)));
        let leave = |app: &mut Self| {
            app.stage.fullscreen = None;
            // Ouvert depuis toutes les images en plein écran, on y revient.
            if app.stage.whole && app.stage.order.len() > 1 {
                return;
            }
            app.stage.whole = false;
            // Ouvert depuis le lobby en plein écran, on y revient.
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.whole));
        };
        // Une webcam coupée ou jointe à l'écran n'a plus de tuile.
        if !watching || (is_camera(id) && self.cameras_apart(&[owner(id)]).is_empty()) {
            leave(self);
            return false;
        }
        let name = self.tile_name(id);
        // La touche ne sert qu'une fois : le lobby peut rester en plein écran.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            leave(self);
            return false;
        }
        self.refresh_texture(ctx, id);
        let mut act = TileAct::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                act = self.stage_tile(ui, rect, id, &name, false, 0.0);
                if self.settings.stage_glow {
                    glow(ui.painter(), rect);
                }
                if pointer_awake(ui) {
                    self.ui_remote_over(ui, rect, rect.top() + 8.0);
                }
            });
        self.ui_floating_camera(ctx, id);
        match act {
            TileAct::Close => {
                leave(self);
                self.unwatch(id);
            }
            TileAct::Fullscreen => leave(self),
            _ => {}
        }
        true
    }

    /// Toutes les images en plein écran, avec la télécommande dès que la souris
    /// bouge. Renvoie vrai tant qu'elles sont affichées.
    fn stage_whole_page(&mut self, ctx: &egui::Context) -> bool {
        let quit = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if quit || self.shares().is_empty() {
            self.stage.whole = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.whole));
            return false;
        }
        for id in self.stage.order.clone() {
            self.refresh_texture(ctx, id);
        }
        let order = &self.stage.order;
        let solo = self.stage.solo.filter(|id| order.contains(id));
        let shown = solo.map_or_else(|| order.clone(), |id| vec![id]);
        let mut acts = Vec::new();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let area = ui.max_rect();
                let layout = self.settings.stage_layout;
                let rects = self.placed(&shown, layout, area, 4.0).2;
                for (i, (id, rect)) in shown.iter().zip(rects).enumerate() {
                    let name = self.tile_name(*id);
                    let side = layout == Layout::Focus && i > 0;
                    acts.push((*id, self.stage_tile(ui, rect, *id, &name, side, 4.0)));
                }
                if self.settings.stage_glow {
                    glow(ui.painter(), area);
                }
                if pointer_awake(ui) {
                    self.ui_remote_over(ui, area, area.top() + 52.0);
                }
            });
        for (id, act) in acts {
            self.tile_act(ctx, id, act);
        }
        true
    }

    /// La disposition de ces images, leurs poids et leurs places.
    fn placed(
        &self,
        shown: &[ClientId],
        layout: Layout,
        area: egui::Rect,
        gap: f32,
    ) -> (Layout, Vec<f32>, Vec<egui::Rect>) {
        // Un écran et sa webcam : côte à côte, l'écran en grand.
        let layout = match (shown, layout) {
            ([a, b], Layout::Grid) if owner(*a) == owner(*b) => Layout::Columns,
            _ => layout,
        };
        let weight = |id: &ClientId| {
            let first = if is_camera(*id) { CAMERA_WEIGHT } else { 1.0 };
            self.stage.weights.get(id).copied().unwrap_or(first)
        };
        let weights: Vec<f32> = shown.iter().map(weight).collect();
        let rects = tile_rects(layout, area, &weights, self.stage.focus_split, gap);
        (layout, weights, rects)
    }

    /// En plein écran, la webcam du partage flotte par-dessus : on la déplace,
    /// ou on la masque.
    fn ui_floating_camera(&mut self, ctx: &egui::Context, id: ClientId) {
        let tile = id | CAMERA;
        let hidden = self.stage.hidden_cameras.contains(&owner(id));
        if is_camera(id) || hidden || self.cameras_apart(&[id]).is_empty() {
            return;
        }
        self.refresh_texture(ctx, tile);
        let Some((tex, _)) = self.textures.get(&tile) else {
            return;
        };
        let screen = ctx.screen_rect();
        let size = tex.size_vec2();
        let size = size * (screen.width() * 0.2 / size.x);
        let image = egui::Image::new((tex.id(), size)).corner_radius(10);
        let corner = screen.left_bottom() + egui::vec2(20.0, -20.0 - size.y);
        let hide = egui::Area::new(egui::Id::new(("webcam-flottante", id)))
            .order(egui::Order::Foreground)
            .default_pos(corner)
            .constrain_to(screen)
            .movable(true)
            .show(ctx, |ui| {
                let r = ui.add(image);
                let at = egui::Rect::from_min_size(
                    r.rect.right_top() + egui::vec2(-32.0, 4.0),
                    egui::Vec2::splat(28.0),
                );
                ui.rect_contains_pointer(r.rect) && {
                    ui.painter()
                        .rect_filled(at, 7.0, Color32::from_black_alpha(190));
                    let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(at));
                    icons::button(&mut corner, icons::CLOSE, tr("Masquer la webcam")).clicked()
                }
            })
            .inner;
        if hide {
            self.unwatch(tile);
        }
    }

    /// Une tuile : l'image du partage, son nom et ses commandes au survol.
    fn stage_tile(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        id: ClientId,
        name: &str,
        side: bool,
        round: f32,
    ) -> TileAct {
        let p = pal();
        let mut act = TileAct::None;
        let several = self.stage.order.len() > 1 && self.stage.fullscreen.is_none();
        let painter = ui.painter().clone();
        painter.rect_filled(rect, round, Color32::from_rgb(9, 9, 12));
        let mut look = self.stage.zooms.get(&id).copied().unwrap_or_default();
        let zoomed = look.zoom > 1.0;
        let r = ui.interact(
            rect,
            ui.id().with(("stage-tile", id)),
            // Seule et entière, elle laisse glisser la fenêtre.
            if several || zoomed {
                egui::Sense::click_and_drag()
            } else {
                egui::Sense::click()
            },
        );
        if several && !zoomed {
            r.dnd_set_drag_payload(DragTile(id));
        }

        match self.textures.get(&id) {
            Some((tex, _)) => {
                let size = tex.size_vec2();
                // Une tuile seule sur la page garde un fin bord noir ; l'écran
                // du lobby a son cadre, et le plein écran n'en veut pas.
                let edge = if round == TILE { 2.0 } else { 0.0 };
                let inner = rect.shrink(edge);
                let scale = (inner.width() / size.x).min(inner.height() / size.y);
                if !side {
                    // La molette sur les commandes du bas règle le volume.
                    let tools = egui::pos2(rect.right() - 440.0, rect.bottom() - 60.0);
                    let on_image = |m: &egui::Pos2| m.x < tools.x || m.y < tools.y;
                    if let Some(m) = r.hover_pos().filter(on_image) {
                        look.wheel(ui, m - inner.center());
                    }
                    if zoomed && r.dragged_by(egui::PointerButton::Primary) {
                        look.pan += r.drag_delta();
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                    look.hold(size * scale * look.zoom, inner.size());
                    if look.zoom > 1.0 {
                        self.stage.zooms.insert(id, look);
                    } else {
                        self.stage.zooms.remove(&id);
                    }
                }
                let img = egui::Rect::from_center_size(
                    inner.center() + look.pan,
                    size * scale * look.zoom,
                );
                // Seule la partie visible est peinte, et ses coins suivent
                // l'arrondi du cadre : l'image n'en dépasse jamais.
                let seen = img.intersect(inner);
                if seen.is_positive() {
                    let part = |p: egui::Pos2| ((p - img.min) / img.size()).to_pos2();
                    let uv = egui::Rect::from_min_max(part(seen.min), part(seen.max));
                    let gap = (seen.min - inner.min).max_elem();
                    let round = (round - edge - gap).max(round.min(4.0));
                    painter.add(
                        egui::epaint::RectShape::filled(seen, round, Color32::WHITE)
                            .with_texture(tex.id(), uv),
                    );
                }
            }
            None => {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    tr("En attente de l'image…"),
                    egui::FontId::proportional(13.0),
                    Color32::from_gray(170),
                );
            }
        }

        // L'image choisie : celle qu'on entend, et que la prochaine remplace.
        if several
            && self.stage.solo.is_none()
            && self.shares().len() > 1
            && self.chosen() == Some(id)
        {
            let ring = egui::Stroke::new(2.0_f32, theme::ORANGE);
            painter.rect_stroke(rect, round, ring, egui::StrokeKind::Inside);
        }

        // Une autre tuile est déposée ici : on échange les places.
        if let Some(d) = r.dnd_hover_payload::<DragTile>()
            && d.0 != id
        {
            painter.rect_stroke(
                rect,
                round,
                egui::Stroke::new(3.0_f32, p.accent),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(d) = r.dnd_release_payload::<DragTile>()
            && d.0 != id
        {
            act = TileAct::Dropped(d.0);
        }

        // Trop étroite pour un curseur couché, elle l'ouvre debout au-dessus de l'icône.
        let upright = egui::Id::new(("volume-debout", id));
        let hovered = ui.rect_contains_pointer(rect)
            || self.clips.menu == Some(id)
            || player::upright_open(ui, upright);
        let sounding = self
            .controls
            .share_sound
            .lock()
            .is_ok_and(|s| s.contains(&id));
        let volume = self.controls.share_volume(id);

        let audience = self
            .view
            .as_ref()
            .filter(|_| !is_camera(id))
            .and_then(|v| v.public(id))
            .map_or(0, |a| a.len());

        let mut new_volume = None;
        let mut sound_clicked = false;
        // Le nom en haut à gauche, qui regarde en haut à droite.
        let plate = |right: bool, icon: &str, tint: Color32, text: &str, room: f32| {
            let mut job = icons::text_sized(icon, text, 15.0, Some(tint));
            if let Some(last) = job.sections.last_mut().filter(|_| !text.is_empty()) {
                last.format.color = Color32::WHITE;
            }
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            let galley = painter.layout_job(job);
            let size = galley.size() + egui::vec2(24.0, 0.0);
            let size = egui::vec2(size.x, 32.0);
            let left = if right {
                rect.right() - 12.0 - size.x
            } else {
                rect.left() + 12.0
            };
            let at = egui::Rect::from_min_size(egui::pos2(left, rect.top() + 12.0), size);
            painter.rect_filled(at, 16.0, theme::INK.gamma_multiply(0.86));
            let pos = at.min + egui::vec2(12.0, (32.0 - galley.size().y) / 2.0);
            painter.galley(pos, galley, Color32::WHITE);
            at
        };
        let hushed = self.hushed(id);
        let muted = volume <= 0.0 || hushed;
        let icon = if is_camera(id) {
            icons::CAMERA
        } else if muted {
            icons::VOLUME_OFF
        } else if sounding {
            icons::VOLUME
        } else {
            icons::SCREEN
        };
        let tint = if sounding && !muted {
            theme::ORANGE
        } else {
            Color32::from_gray(200)
        };
        let small_tile = rect.width() < 220.0;
        plate(
            false,
            icon,
            tint,
            name,
            rect.width() - if small_tile { 48.0 } else { 150.0 },
        );
        if let Some(v) = self.view.as_ref().filter(|_| audience > 0 && !small_tile) {
            let gray = Color32::from_gray(220);
            let at = plate(true, icons::EYE, gray, &audience.to_string(), 80.0);
            let eye = ui
                .interact(at, r.id.with("public"), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if !super::audience::popup(ui, at, eye.clicked(), v, id, "scene") {
                super::audience::hover(eye, v, id);
            }
        }
        // En bas à gauche : le clip demandé.
        if let Some(note) = self.clip_note(id).filter(|_| rect.width() >= 220.0) {
            let job = icons::text_sized(icons::MOVIE, note, 14.0, Some(Color32::WHITE));
            let galley = painter.layout_job(job);
            let size = egui::vec2(galley.size().x + 24.0, 32.0);
            let up = if hovered { 98.0 } else { 44.0 };
            let at = rect.left_bottom() + egui::vec2(12.0, -up);
            let at = egui::Rect::from_min_size(at, size);
            painter.rect_filled(at, 16.0, theme::INK.gamma_multiply(0.92));
            let pos = at.min + egui::vec2(12.0, (32.0 - galley.size().y) / 2.0);
            painter.galley(pos, galley, Color32::WHITE);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }
        // En bas à droite, au survol : les commandes d'un lecteur.
        if hovered && rect.width() >= 150.0 && rect.height() >= 90.0 {
            // La webcam n'a pas de son à elle.
            let sound = !is_camera(id);
            let wide = sound && rect.width() >= 380.0;
            let zoom = Some(look.zoom).filter(|z| *z > 1.0);
            let clip = sound && rect.width() >= if several { 294.0 } else { 232.0 };
            let width: f32 = if sound { 165.0 } else { 92.0 }
                + if clip { 51.0 } else { 0.0 }
                + if wide { 148.0 } else { 0.0 }
                + if several { 62.0 } else { 0.0 }
                + if zoom.is_some() { 68.0 } else { 0.0 }
                + if self.stage.fullscreen == Some(id) {
                    40.0
                } else {
                    0.0
                };
            let width = width.min(rect.width() - 16.0);
            let bar_rect = egui::Rect::from_min_size(
                egui::pos2(rect.right() - width - 12.0, rect.bottom() - 56.0),
                egui::vec2(width, 44.0),
            );
            painter.rect_filled(bar_rect, 22.0, theme::INK.gamma_multiply(0.92));
            let mut bar_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(bar_rect.shrink2(egui::vec2(6.0, 4.0)))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            let ui = &mut bar_ui;
            ui.visuals_mut().override_text_color = Some(Color32::WHITE);
            ui.spacing_mut().item_spacing.x = 4.0;
            let glyph = |icon: &str| -> egui::WidgetText {
                icons::text_sized(icon, "", 16.0, Some(Color32::WHITE)).into()
            };
            let round = |ui: &mut egui::Ui, text: egui::WidgetText| {
                let b = egui::Button::new(text)
                    .corner_radius(18)
                    .min_size(egui::Vec2::splat(36.0));
                tinted(ui, true, Color32::TRANSPARENT, b)
            };
            let small = |ui: &mut egui::Ui, text: egui::WidgetText, tip: &str| {
                round(ui, text).on_hover_text(tip).clicked()
            };
            // Arrêter de regarder.
            let tip = if is_camera(id) {
                tr("Masquer la webcam")
            } else {
                tr("Arrêter de regarder")
            };
            if small(ui, glyph(icons::CLOSE), tip) {
                act = TileAct::Close;
            }
            // Plein écran.
            let full = self.stage.fullscreen == Some(id);
            if small(
                ui,
                glyph(if full {
                    icons::FULLSCREEN_EXIT
                } else {
                    icons::FULLSCREEN
                }),
                if full {
                    tr("Quitter le plein écran (Échap)")
                } else {
                    tr("Plein écran")
                },
            ) {
                act = TileAct::Fullscreen;
            }
            // Garder les derniers instants dans une vidéo.
            if clip {
                let tip = tr("Créer un clip des 90 dernières secondes");
                let b = egui::Button::new(glyph(icons::MOVIE))
                    .corner_radius(18)
                    .min_size(egui::Vec2::splat(36.0));
                let b = tinted(ui, true, Color32::TRANSPARENT, b).on_hover_text(tip);
                if b.clicked() {
                    self.make_clip(id);
                }
                let menu = b.context_menu(|ui| self.clip_menu(ui)).is_some();
                if menu {
                    self.clips.menu = Some(id);
                } else if self.clips.menu == Some(id) {
                    self.clips.menu = None;
                }
            }
            // Halo du plein écran.
            if full {
                let on = self.settings.stage_glow;
                let color = if on { pal().accent } else { Color32::WHITE };
                let icon = icons::text_sized(icons::GLOW, "", 14.0, Some(color));
                let tip = if on {
                    tr("Enlever le halo")
                } else {
                    tr("Halo : montre que ce n'est pas ton écran")
                };
                if small(ui, icon.into(), tip) {
                    self.settings.stage_glow = !on;
                    self.settings.save();
                }
            }
            // Agrandie : un clic revient à l'image entière.
            if let Some(zoom) = zoom {
                let text = format!("{:.0} %", zoom * 100.0);
                let text = RichText::new(text).color(Color32::WHITE);
                if small(ui, text.into(), tr("Revenir à l'image entière")) {
                    self.stage.zooms.remove(&id);
                }
            }
            if several {
                let (text, tip) = if self.stage.solo.is_some() {
                    (tr("Tous"), tr("Réafficher tous les partages"))
                } else {
                    (tr("Seul"), tr("Afficher ce partage seul (ou double clic)"))
                };
                if small(ui, RichText::new(text).color(Color32::WHITE).into(), tip) {
                    act = TileAct::Solo;
                }
            }
            // Volume : curseur, et l'icône coupe ou remet le son.
            if wide && let Some(v) = player::volume(ui, 84.0, volume, 1.5) {
                new_volume = Some(v);
            }
            if sound {
                let icon = match muted {
                    true => icons::VOLUME_OFF,
                    false => icons::VOLUME,
                };
                let tip = if hushed {
                    tr("Entendre ce stream")
                } else if muted {
                    tr("Réactiver le son de ce partage")
                } else {
                    tr("Couper le son de ce partage")
                };
                let b = round(ui, glyph(icon));
                if wide {
                    sound_clicked = b.on_hover_text(tip).clicked();
                } else {
                    b.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip)
                    });
                    sound_clicked = b.clicked();
                    new_volume = player::upright(ui, upright, &b, volume, 1.5);
                }
            }
        }
        if new_volume.is_some() || sound_clicked {
            // On règle le son de celui qu'on veut entendre.
            if hushed {
                act = TileAct::Choose;
            }
            if let Some(vol) = new_volume {
                self.controls.set_share_volume(id, vol);
            } else if !hushed || volume <= 0.0 {
                // Un stream tu par le multiplex garde son volume : le choisir suffit.
                self.controls.toggle_share_mute(id);
            }
            let identity = self
                .view
                .as_ref()
                .and_then(|v| v.clients.get(&id))
                .map(|c| c.identity.clone())
                .unwrap_or_default();
            let vol = self.controls.share_volume(id);
            let before = self.controls.muted_share(id);
            self.remember_volume(&identity, vol, before, true);
        }

        if matches!(act, TileAct::None) {
            if r.double_clicked() {
                act = if several {
                    TileAct::Solo
                } else {
                    TileAct::Fullscreen
                };
            } else if r.clicked() && side {
                act = TileAct::Front;
            } else if r.clicked() && several {
                act = TileAct::Choose;
            }
        }
        if side && hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        act
    }
}

/// La souris a bougé il y a peu : les commandes du plein écran se montrent.
fn pointer_awake(ui: &egui::Ui) -> bool {
    const AWAKE: f32 = 2.5;
    let still = ui.input(|i| i.pointer.time_since_last_movement());
    if still < AWAKE {
        let left = std::time::Duration::from_secs_f32(AWAKE - still + 0.05);
        ui.ctx().request_repaint_after(left);
    }
    still < AWAKE
}

fn stage_viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("partages")
}

/// Dit à la fenêtre en train d'être dessinée d'attendre ou non l'écran avant
/// de montrer chaque image.
#[cfg(windows)]
fn wait_for_screen(painter: &egui::Painter, wait: bool) {
    use eframe::egui_glow::CallbackFn;
    use windows_sys::Win32::Graphics::OpenGL::wglGetProcAddress;
    type SwapInterval = unsafe extern "system" fn(i32) -> i32;
    static SET: std::sync::OnceLock<Option<SwapInterval>> = std::sync::OnceLock::new();
    let callback = CallbackFn::new(move |_, _| {
        // SAFETY: egui appelle ceci avec le contexte OpenGL de la fenêtre
        // actif ; la fonction a cette signature quand le pilote la propose.
        unsafe {
            let set = SET.get_or_init(|| {
                let found = wglGetProcAddress(c"wglSwapIntervalEXT".as_ptr().cast());
                found.map(|f| std::mem::transmute::<_, SwapInterval>(f))
            });
            if let Some(set) = set {
                set(wait as i32);
            }
        }
    });
    painter.add(egui::PaintCallback {
        rect: painter.clip_rect(),
        callback: std::sync::Arc::new(callback),
    });
}

#[cfg(not(windows))]
fn wait_for_screen(_painter: &egui::Painter, _wait: bool) {}

/// Carré de `side` points pris au centre de l'image, chaque point étant la
/// moyenne de quelques-uns de ceux qu'il remplace.
fn thumbnail(rgba: &[u8], width: usize, height: usize, side: usize) -> egui::ColorImage {
    const TAPS: usize = 3;
    let crop = width.min(height);
    let (left, top) = ((width - crop) / 2, (height - crop) / 2);
    let source = |n: usize| (n * crop / (side * TAPS)).min(crop - 1);
    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let mut sum = [0u32; 3];
            for ty in 0..TAPS {
                for tx in 0..TAPS {
                    let sx = left + source(x * TAPS + tx);
                    let sy = top + source(y * TAPS + ty);
                    let at = (sy * width + sx) * 4;
                    if let Some(px) = rgba.get(at..at + 3) {
                        for (s, c) in sum.iter_mut().zip(px) {
                            *s += u32::from(*c);
                        }
                    }
                }
            }
            let [r, g, b] = sum.map(|s| (s / (TAPS * TAPS) as u32) as u8);
            pixels.push(Color32::from_rgb(r, g, b));
        }
    }
    egui::ColorImage::new([side, side], pixels)
}

enum TileAct {
    None,
    Close,
    /// Elle devient l'image choisie : on l'entend.
    Choose,
    Solo,
    /// Vignette cliquée en mode Focus : elle devient le partage principal.
    Front,
    /// Une autre tuile a été déposée sur celle-ci.
    Dropped(ClientId),
    /// Entrer en plein écran, ou en sortir.
    Fullscreen,
}

/// Séparation que l'on fait glisser. Renvoie le déplacement en pixels.
fn divider(ui: &mut egui::Ui, rect: egui::Rect, horizontal: bool, id: impl std::hash::Hash) -> f32 {
    let r = ui.interact(rect, ui.id().with(id), egui::Sense::drag());
    let active = r.hovered() || r.dragged();
    if active {
        ui.ctx().set_cursor_icon(if horizontal {
            egui::CursorIcon::ResizeHorizontal
        } else {
            egui::CursorIcon::ResizeVertical
        });
        let line = if horizontal {
            egui::Rect::from_center_size(rect.center(), egui::vec2(3.0, rect.height()))
        } else {
            egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 3.0))
        };
        ui.painter().rect_filled(line, 1.5, pal().accent);
    }
    if !r.dragged() {
        return 0.0;
    }
    if horizontal {
        r.drag_delta().x
    } else {
        r.drag_delta().y
    }
}

/// Emplacement de chaque tuile selon la disposition.
pub(super) fn tile_rects(
    layout: Layout,
    area: egui::Rect,
    weights: &[f32],
    focus_split: f32,
    gap: f32,
) -> Vec<egui::Rect> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![area];
    }
    // Partage d'une longueur selon les poids, séparations comprises.
    let split = |from: f32, length: f32, weights: &[f32]| -> Vec<(f32, f32)> {
        let usable = (length - gap * (weights.len() - 1) as f32).max(1.0);
        let sum: f32 = weights.iter().sum::<f32>().max(0.001);
        let mut at = from;
        weights
            .iter()
            .map(|w| {
                let size = usable * w / sum;
                let piece = (at, size);
                at += size + gap;
                piece
            })
            .collect()
    };
    match layout {
        Layout::Columns => split(area.left(), area.width(), weights)
            .into_iter()
            .map(|(x, w)| {
                egui::Rect::from_min_size(egui::pos2(x, area.top()), egui::vec2(w, area.height()))
            })
            .collect(),
        Layout::Rows => split(area.top(), area.height(), weights)
            .into_iter()
            .map(|(y, h)| {
                egui::Rect::from_min_size(egui::pos2(area.left(), y), egui::vec2(area.width(), h))
            })
            .collect(),
        Layout::Focus => {
            let main_w = (area.width() - gap) * focus_split.clamp(0.4, 0.9);
            let mut out = vec![egui::Rect::from_min_size(
                area.min,
                egui::vec2(main_w, area.height()),
            )];
            let x = area.left() + main_w + gap;
            let w = area.right() - x;
            let equal = vec![1.0; n - 1];
            for (y, h) in split(area.top(), area.height(), &equal) {
                out.push(egui::Rect::from_min_size(
                    egui::pos2(x, y),
                    egui::vec2(w, h),
                ));
            }
            out
        }
        Layout::Grid => {
            // Le nombre de colonnes qui donne les plus grandes images 16:9. À peu
            // de chose près, côte à côte plutôt que l'une sur l'autre.
            let shown = |cols: usize| {
                let rows = n.div_ceil(cols);
                let w = (area.width() - gap * (cols - 1) as f32) / cols as f32;
                let h = (area.height() - gap * (rows - 1) as f32) / rows as f32;
                w.min(h * 16.0 / 9.0)
            };
            let best = (1..=n).map(shown).fold(0.0, f32::max);
            let cols = (1..=n).rfind(|c| shown(*c) >= best * 0.9).unwrap_or(1);
            let rows = n.div_ceil(cols);
            let w = (area.width() - gap * (cols - 1) as f32) / cols as f32;
            let h = (area.height() - gap * (rows - 1) as f32) / rows as f32;
            (0..n)
                .map(|i| {
                    let (row, col) = (i / cols, i % cols);
                    // Dernière rangée incomplète : centrée.
                    let in_row = if row == rows - 1 {
                        n - row * cols
                    } else {
                        cols
                    };
                    let offset = (cols - in_row) as f32 * (w + gap) / 2.0;
                    egui::Rect::from_min_size(
                        egui::pos2(
                            area.left() + offset + col as f32 * (w + gap),
                            area.top() + row as f32 * (h + gap),
                        ),
                        egui::vec2(w, h),
                    )
                })
                .collect()
        }
    }
}

/// Joindre sa webcam à l'écran : laquelle, posée dessus ou à part, et sa taille.
fn ui_camera_choice(
    ui: &mut egui::Ui,
    on: &mut bool,
    camera: &mut Option<u64>,
    place: &mut CameraPlace,
    size: &mut CameraSize,
    all: &[camera::CameraInfo],
    // Ce qui est partagé, et la forme de la webcam.
    (behind, ratio): (Option<&egui::TextureHandle>, f32),
) {
    let hint = if all.is_empty() {
        tr("Aucune webcam trouvée")
    } else if *place == CameraPlace::Apart {
        tr("À part : chacun la place où il veut")
    } else if matches!(place, CameraPlace::Free(..)) {
        tr("Là où tu l'as posée")
    } else {
        tr("Dans un coin de l'image")
    };
    ui.add_enabled_ui(!all.is_empty(), |ui| {
        let mut ticked = *on && !all.is_empty();
        if form::toggle(ui, &mut ticked, tr("Ajouter ma webcam"), hint) {
            *on = ticked;
        }
    });
    if !*on || all.is_empty() {
        return;
    }
    if all.len() > 1
        && let Some(now) = all.iter().find(|c| Some(c.id) == *camera)
    {
        form::row(ui, tr("Quelle webcam"), "", 280.0, |ui| {
            egui::ComboBox::from_id_salt("webcam")
                .width(260.0)
                .selected_text(&now.name)
                .show_ui(ui, |ui| {
                    for c in all {
                        ui.selectable_value(camera, Some(c.id), &c.name);
                    }
                });
        });
    }
    let places = [
        (CameraPlace::TopLeft, "⬉"),
        (CameraPlace::TopRight, "⬈"),
        (CameraPlace::BottomLeft, "⬋"),
        (CameraPlace::BottomRight, "⬊"),
        (CameraPlace::Apart, tr("À part")),
    ];
    let hint = match *place {
        CameraPlace::Apart => "",
        _ => tr("Glisse-la où tu veux sur l'image, ou choisis un coin"),
    };
    form::pick(ui, tr("Sa place"), hint, place, &places);
    if *place != CameraPlace::Apart {
        place_pad(ui, place, *size, behind, ratio);
    }
    let sizes = [
        (CameraSize::Small, tr("Petite")),
        (CameraSize::Medium, tr("Moyenne")),
        (CameraSize::Large, tr("Grande")),
    ];
    form::pick(ui, tr("Sa taille"), "", size, &sizes);
}

/// Ce qui va être partagé, en petit, et la webcam à y glisser.
fn place_pad(
    ui: &mut egui::Ui,
    place: &mut CameraPlace,
    size: CameraSize,
    behind: Option<&egui::TextureHandle>,
    ratio: f32,
) {
    let p = pal();
    let most = egui::vec2(ui.available_width().min(320.0), 180.0);
    let shape = behind.map_or(egui::vec2(16.0, 9.0), |t| t.size_vec2());
    let image = shape * (most.x / shape.x).min(most.y / shape.y);
    let row = egui::vec2(ui.available_width(), image.y + 14.0);
    let (row, _) = ui.allocate_exact_size(row, egui::Sense::hover());
    let image =
        egui::Rect::from_min_size(egui::pos2(row.center().x - image.x / 2.0, row.top()), image);
    let painter = ui.painter();
    painter.rect_filled(image, 8.0, Color32::from_rgb(9, 9, 12));
    if let Some(tex) = behind {
        egui::Image::new((tex.id(), image.size()))
            .corner_radius(8)
            .paint_at(ui, image);
    }
    // Sa vraie forme n'est connue qu'une fois allumée : presque toujours du 16/9.
    let h = (image.width() * size.part() / ratio).min(image.height() * 0.6);
    let camera = egui::vec2(h * ratio, h);
    let room = image.size() - camera;
    let (x, y) = place.spot((room.x, room.y), image.width() / 60.0);
    let camera = egui::Rect::from_min_size(image.min + egui::vec2(x, y), camera);
    painter.rect_filled(camera, camera.width() / 18.0, p.accent);
    let side = camera.height() * 0.6;
    icons::paint(painter, icons::CAMERA, camera.center(), side, theme::INK);
    if let Some((to, _)) = drag_camera(ui, image, camera) {
        *place = to;
    }
}

/// La webcam `camera`, posée sur `image`, se glisse. Renvoie sa nouvelle place, et
/// si elle vient d'être lâchée.
pub(super) fn drag_camera(
    ui: &egui::Ui,
    image: egui::Rect,
    camera: egui::Rect,
) -> Option<(CameraPlace, bool)> {
    let id = ui.id().with("glisser-webcam");
    let r = ui
        .interact(camera, id, egui::Sense::drag())
        .on_hover_cursor(egui::CursorIcon::Grab);
    // Tenue, elle n'a plus besoin de conseil : il cacherait l'image.
    let r = match r.dragged() {
        true => r,
        false => r.on_hover_text(tr("Glisse ta webcam où tu veux")),
    };
    // Où elle est tenue : l'image de l'aperçu suit avec un peu de retard.
    if r.drag_started()
        && let Some(from) = ui.input(|i| i.pointer.press_origin())
    {
        ui.data_mut(|d| d.insert_temp(id, from - camera.min));
    }
    let edge = |rect: egui::Rect| {
        let line = egui::Stroke::new(2.0_f32, pal().accent);
        let round = rect.width() / 18.0;
        ui.painter()
            .rect_stroke(rect, round, line, egui::StrokeKind::Outside);
    };
    if !r.dragged() && !r.drag_stopped() {
        if r.hovered() {
            edge(camera);
        }
        return None;
    }
    let held: egui::Vec2 = ui.data(|d| d.get_temp(id))?;
    let at = r.interact_pointer_pos()? - held - image.min;
    let room = image.size() - camera.size();
    let place = CameraPlace::free((at.x, at.y), (room.x, room.y));
    let (x, y) = place.spot((room.x, room.y), 0.0);
    edge(egui::Rect::from_min_size(
        image.min + egui::vec2(x, y),
        camera.size(),
    ));
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    Some((place, r.drag_stopped()))
}

/// Carte d'un écran ou d'une fenêtre dans le choix du partage.
/// `live` : ce que filme cette webcam en ce moment.
fn source_card(
    ui: &mut egui::Ui,
    item: &Item,
    selected: bool,
    live: Option<&super::webcam::Studio>,
) -> egui::Response {
    let p = pal();
    let size = egui::vec2(216.0, 172.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let fill = if r.hovered() { p.hover } else { p.panel };
    let painter = ui.painter();
    painter.rect_filled(rect, 16.0, fill);
    if selected {
        let ring = egui::Stroke::new(3.0_f32, p.accent);
        painter.rect_stroke(rect, 16.0, ring, egui::StrokeKind::Inside);
    }
    let thumb =
        egui::Rect::from_min_size(rect.min + egui::vec2(8.0, 8.0), egui::vec2(200.0, 113.0));
    painter.rect_filled(thumb, 10.0, Color32::from_rgb(9, 9, 12));
    let lost = live.and_then(|s| s.error());
    let texture = live.map_or(item.texture.as_ref(), |s| s.texture());
    if let Some(e) = lost {
        let font = egui::FontId::proportional(13.0);
        let mut job =
            egui::text::LayoutJob::simple(te(&e), font, Color32::WHITE, thumb.width() - 20.0);
        job.halign = egui::Align::Center;
        job.wrap.max_rows = 5;
        let galley = painter.layout_job(job);
        let at = thumb.center() - egui::vec2(0.0, galley.size().y / 2.0);
        painter.galley(at, galley, Color32::WHITE);
    } else if let Some(tex) = texture {
        let s = tex.size_vec2();
        let scale = (thumb.width() / s.x).min(thumb.height() / s.y);
        painter.image(
            tex.id(),
            egui::Rect::from_center_size(thumb.center(), s * scale),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else if live.is_some() {
        let spot = egui::Rect::from_center_size(thumb.center(), egui::Vec2::splat(28.0));
        egui::Spinner::new().paint_at(ui, spot);
    } else if tab_of(item.info.source) == 2 {
        icons::paint(painter, icons::CAMERA, thumb.center(), 44.0, p.dim);
    } else if item.info.minimized {
        icons::paint(painter, icons::MINIMIZE, thumb.center(), 44.0, p.dim);
    }
    let text = |pos: egui::Pos2, s: &str, font: egui::FontId, color: Color32| {
        let galley = painter.layout_job({
            let mut job = egui::text::LayoutJob::single_section(
                s.to_string(),
                egui::TextFormat {
                    font_id: font,
                    color,
                    ..Default::default()
                },
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(200.0);
            job
        });
        painter.galley(pos, galley, color);
    };
    let (title, detail) = source_texts(&item.info);
    text(
        rect.min + egui::vec2(8.0, 127.0),
        &title,
        egui::FontId::new(13.5, egui::FontFamily::Name("bold".into())),
        p.strong,
    );
    text(
        rect.min + egui::vec2(8.0, 147.0),
        &detail,
        egui::FontId::proportional(13.0),
        p.dim,
    );
    r.on_hover_text(title)
}

/// Titre et détail d'une source dans la langue de l'interface. Les titres
/// de fenêtres appartiennent aux applications : on n'y touche pas.
fn source_texts(info: &screen::SourceInfo) -> (String, String) {
    if matches!(info.source, Source::Window(_) | Source::Camera(_)) {
        let mut detail = info.detail.clone();
        if info.minimized {
            if !detail.is_empty() {
                detail.push_str(" · ");
            }
            detail.push_str(tr("Réduite"));
        }
        return (info.title.clone(), detail);
    }
    (
        super::i18n::td(&info.title),
        info.detail.replace(" · principal", tr(" · principal")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(900.0, 500.0))
    }

    /// Les tuiles restent dans la zone et ne se chevauchent pas.
    fn check(rects: &[egui::Rect]) {
        let a = area().expand(0.01);
        for (i, r) in rects.iter().enumerate() {
            assert!(a.contains_rect(*r), "tuile {i} hors de la zone : {r:?}");
            assert!(r.width() > 20.0 && r.height() > 20.0);
            for other in &rects[i + 1..] {
                assert!(!r.shrink(0.5).intersects(other.shrink(0.5)));
            }
        }
    }

    /// « Partage sans son » ne se dit que d'un choix qu'on peut encore changer.
    #[test]
    fn only_an_unchecked_sound_is_muted() {
        let sharing = |source, sound, failed: Option<&str>| Sharing {
            source,
            title: String::new(),
            sound,
            all_sound: false,
            hearing: None,
            failed: failed.map(Into::into),
            camera: None,
            reach: Reach::Server,
        };
        assert!(sharing(Source::Pattern, false, None).muted());
        assert!(!sharing(Source::Pattern, true, None).muted());
        assert!(!sharing(Source::Pattern, false, Some("panne")).muted());
        assert!(!sharing(Source::Camera(1), false, None).muted());
        assert_eq!(sharing(Source::Primary, false, None).muted(), cfg!(windows));
    }

    /// Un écran débranché ne doit pas garder la fenêtre hors de portée.
    #[test]
    fn a_window_on_a_missing_screen_is_not_reachable() {
        let two = [[0, 0, 1920, 1040], [1920, 0, 4480, 1400]];
        let window = |at| StageWindow {
            at,
            size: [800.0, 480.0],
            maximized: false,
        };
        assert!(window([2000, 100]).reachable(&two));
        assert!(!window([2000, 100]).reachable(&two[..1]));
        assert!(window([-8, -8]).reachable(&two));
        assert!(!window([100, -500]).reachable(&two));
        assert!(window([2000, 100]).reachable(&[]));
    }

    #[test]
    fn every_layout_fits() {
        for layout in [Layout::Grid, Layout::Columns, Layout::Rows, Layout::Focus] {
            for n in 1..=7 {
                let rects = tile_rects(layout, area(), &vec![1.0; n], 0.76, 6.0);
                assert_eq!(rects.len(), n);
                check(&rects);
            }
        }
    }

    #[test]
    fn weights_change_the_split() {
        let r = tile_rects(Layout::Columns, area(), &[2.0, 1.0], 0.76, 6.0);
        assert!((r[0].width() - 2.0 * r[1].width()).abs() < 0.01);
        let r = tile_rects(Layout::Focus, area(), &[1.0, 1.0, 1.0], 0.6, 6.0);
        assert!(r[0].width() > r[1].width());
        assert!((r[1].height() - r[2].height()).abs() < 0.01);
    }
}

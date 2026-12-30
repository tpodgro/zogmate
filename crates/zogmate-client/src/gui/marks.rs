//! Messages éphémères (effacés au bout du temps choisi) et sensibles (contenu
//! caché tant qu'on ne demande pas à le voir).

use super::theme::pal;
use super::*;
use i18n::tr;
use zogmate_proto::{MAX_LIFETIME, Marks};

/// Ce qu'un message affiché a de particulier.
pub struct Known {
    /// Moment où il s'efface.
    until: Option<Instant>,
    sensitive: bool,
    /// J'ai demandé à voir son contenu.
    shown: bool,
}

impl Known {
    pub fn is_ephemeral(&self) -> bool {
        self.until.is_some()
    }

    pub fn marks(&self) -> Marks {
        Marks {
            lifetime: u32::from(self.is_ephemeral()),
            sensitive: self.sensitive,
        }
    }
}

/// Réglages du prochain message, gardés jusqu'à ce qu'on les retire.
#[derive(Default)]
pub struct Composer {
    pub marks: Marks,
    /// Durée libre : nombre, et unité en secondes.
    custom: (u32, u32),
    /// La durée libre est choisie : ses commandes se montrent.
    free: bool,
}

/// Largeur du menu d'envoi.
pub const MENU_WIDTH: f32 = 306.0;

/// Durées proposées, en secondes.
const LIFETIMES: [u32; 6] = [10, 60, 300, 3600, 86_400, 604_800];

/// « 5 min », « 2 h », « 3 j ».
pub fn human(secs: u32) -> String {
    match secs {
        0..60 => tf!("{} s", secs),
        60..3600 => tf!("{} min", secs.div_ceil(60)),
        3600..86_400 => tf!("{} h", secs.div_ceil(3600)),
        _ => tf!("{} j", secs.div_ceil(86_400)),
    }
}

/// Texte illisible de même allure : il ne dépend que de la forme du message,
/// jamais de ses lettres.
fn cipher(text: &str, id: u64) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789#%&@$+=";
    let mut seed = id.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    text.chars()
        .map(|c| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            if c.is_whitespace() {
                c
            } else {
                SIGNS[(seed >> 20) as usize % SIGNS.len()] as char
            }
        })
        .collect()
}

impl ServerView {
    pub fn learn_marks(&mut self, list: Vec<(u64, Marks)>) {
        for (id, m) in list {
            let shown = self.marks.get(&id).is_some_and(|k| k.shown);
            let left = Duration::from_secs(m.lifetime.into());
            self.marks.insert(
                id,
                Known {
                    until: (m.lifetime > 0).then(|| Instant::now() + left),
                    sensitive: m.sensitive,
                    shown,
                },
            );
        }
    }

    /// Ce message va-t-il s'effacer ?
    pub fn passing(&self, id: u64) -> bool {
        self.marks.get(&id).is_some_and(|k| k.until.is_some())
    }

    /// Le contenu de ce message est-il caché en ce moment ?
    pub fn veiled(&self, id: u64) -> bool {
        self.marks.get(&id).is_some_and(|k| k.sensitive && !k.shown)
    }

    pub fn toggle_veil(&mut self, id: u64) {
        if let Some(k) = self.marks.get_mut(&id) {
            k.shown = !k.shown;
        }
    }

    /// Images des conversations privées, à afficher sans qu'on les demande.
    pub fn dm_images(&self) -> Vec<FileInfo> {
        let lines = self.dms.values().flat_map(|d| &d.lines);
        let files = lines.filter_map(|l| match l {
            Line::Msg(m) => m.file.clone(),
            Line::Info(_) => None,
        });
        files
            .filter(|f| f.is_image() && f.size <= AUTO_IMAGE_MAX)
            .collect()
    }

    /// Retire un message de partout ; rend les fichiers qu'il portait.
    pub fn forget_message(&mut self, id: u64) -> Vec<FileInfo> {
        self.reactions.remove(&id);
        self.edited.remove(&id);
        self.marks.remove(&id);
        self.cards.remove(&id);
        if let Some(link) = self.links.get_mut(&id) {
            *link = Some(None);
        }
        let mut files = Vec::new();
        let mut keep = |l: &Line| match l {
            Line::Msg(m) if m.id == id => {
                files.extend(m.file.clone());
                false
            }
            _ => true,
        };
        for log in self.logs.values_mut() {
            log.lines.retain(&mut keep);
        }
        self.server_log.retain(&mut keep);
        for dm in self.dms.values_mut() {
            dm.lines.retain(&mut keep);
        }
        files
    }

    /// Ligne sous un message : temps restant, et de quoi recacher son contenu.
    /// Vrai si on demande à le recacher.
    pub fn marks_line(&self, ui: &mut egui::Ui, id: u64) -> bool {
        let Some(k) = self.marks.get(&id) else {
            return false;
        };
        if k.until.is_none() && !(k.sensitive && k.shown) {
            return false;
        }
        let p = pal();
        let mut hide = false;
        ui.horizontal(|ui| {
            if let Some(until) = k.until {
                let left = until.saturating_duration_since(Instant::now());
                let secs = left.as_secs_f32().ceil() as u32;
                let text = tf!("s'efface dans {}", human(secs.max(1)));
                ui.label(icons::text_sized(icons::RECENT, &text, 11.5, Some(p.dim)));
                let step = if secs <= 60 { 1 } else { 20 };
                ui.ctx().request_repaint_after(Duration::from_secs(step));
            }
            if k.sensitive && k.shown {
                let text = icons::text_sized(icons::EYE, tr("Masquer"), 11.5, Some(p.dim));
                let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                hide = r
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr("Contenu sensible : le cacher de nouveau"))
                    .clicked();
            }
        });
        hide
    }
}

/// Le message caché : texte chiffré, image floutée, et l'œil qui le montre.
/// Vrai quand on clique.
pub fn veil(
    ui: &mut egui::Ui,
    m: &ChatMessage,
    max_height: f32,
    images: &HashMap<String, ImgState>,
) -> bool {
    let p = pal();
    let tip = tr("Contenu sensible : cliquer pour l'afficher");
    let mut show = false;
    if !m.text.is_empty() {
        let r = ui
            .horizontal_top(|ui| {
                let eye = icons::button_with(ui, icons::EYE, tip, 20.0, None, false).clicked();
                let text = RichText::new(cipher(&m.text, m.id))
                    .monospace()
                    .color(p.dim);
                let label = egui::Label::new(text)
                    .wrap()
                    .selectable(false)
                    .sense(egui::Sense::click());
                eye || ui.add(label).on_hover_text(tip).clicked()
            })
            .inner;
        show |= r;
    }
    let Some(f) = &m.file else {
        return show;
    };
    let picture = match images.get(&f.id) {
        Some(ImgState::Ready(picture)) if f.is_image() => Some(picture),
        _ => None,
    };
    let room = ui.available_width();
    let media = f.is_image() || f.mime.starts_with("video/");
    let size = match picture {
        Some(picture) => picture.fit(egui::vec2(room.min(420.0), max_height)),
        None if media => egui::vec2(room.min(360.0), 150.0),
        None => egui::vec2(room.min(300.0), 54.0),
    };
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    ui.painter().rect_filled(rect, 8.0, p.raised);
    if let Some(picture) = picture {
        picture.paint_blurred(ui, rect, 8);
    }
    let shade = if r.hovered() { 90 } else { 130 };
    ui.painter()
        .rect_filled(rect, 8.0, Color32::from_black_alpha(shade));
    let what = if f.is_image() {
        tr("Image sensible")
    } else if f.mime.starts_with("video/") {
        tr("Vidéo sensible")
    } else {
        tr("Fichier sensible")
    };
    let c = rect.center();
    let wide = rect.height() < 80.0;
    let (eye, label, align) = if wide {
        let eye = egui::pos2(rect.left() + 26.0, c.y);
        let label = egui::pos2(rect.left() + 48.0, c.y);
        (eye, label, egui::Align2::LEFT_CENTER)
    } else {
        let label = c + egui::vec2(0.0, 26.0);
        (c - egui::vec2(0.0, 8.0), label, egui::Align2::CENTER_CENTER)
    };
    icons::paint(ui.painter(), icons::EYE, eye, 30.0, Color32::WHITE);
    let painter = ui.painter().with_clip_rect(rect.shrink(4.0));
    painter.text(label, align, what, bold_font(13.0), Color32::WHITE);
    let r = r
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip);
    show | r.clicked()
}

fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("bold".into()))
}

impl Composer {
    /// Bouton de la zone de saisie, et son menu.
    pub fn button(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let on = self.marks != Marks::default();
        let r = icons::button_with(
            ui,
            icons::RECENT,
            tr("Message éphémère ou sensible"),
            30.0,
            on.then_some(p.accent),
            false,
        );
        // Identité fixe : le rappel qui apparaît au-dessus ne doit pas fermer le menu.
        egui::Popup::menu(&r)
            .id(egui::Id::new("menu-marques"))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                egui::Frame::new().inner_margin(6).show(ui, |ui| {
                    ui.set_width(MENU_WIDTH);
                    self.items(ui);
                });
            });
    }

    /// Les mêmes choix, dans un menu déjà ouvert.
    pub fn items(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let m = &mut self.marks;
        ui.add_space(4.0);
        ui.label(super::theme::title(tr("Ton prochain message")));
        let tip = tr("Caché jusqu'à ce qu'on clique sur l'œil");
        form::toggle(ui, &mut m.sensitive, tr("Contenu sensible"), tip);
        ui.label(super::theme::bold(tr("S'efface après"), 14.5));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            if form::pill(ui, tr("Jamais"), m.lifetime == 0 && !self.free) {
                (m.lifetime, self.free) = (0, false);
            }
            for secs in LIFETIMES {
                if form::pill(ui, &human(secs), m.lifetime == secs && !self.free) {
                    (m.lifetime, self.free) = (secs, false);
                }
            }
            if form::pill(ui, tr("Autre"), self.free) {
                self.free = true;
                if self.custom.1 == 0 {
                    self.custom = (30, 60);
                }
                m.lifetime = self.custom.0 * self.custom.1;
            }
        });
        if self.free {
            let (n, unit) = &mut self.custom;
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let max = MAX_LIFETIME / *unit;
                egui::Frame::new()
                    .fill(p.rail)
                    .corner_radius(17)
                    .inner_margin(egui::Margin::symmetric(8, 7))
                    .show(ui, |ui| {
                        ui.add_sized(
                            [38.0, 20.0],
                            egui::DragValue::new(n).range(1..=max).speed(0.2),
                        );
                    });
                let units = [
                    (1, tr("s")),
                    (60, tr("min")),
                    (3600, tr("h")),
                    (86_400, tr("j")),
                ];
                form::segments(ui, unit, &units);
            });
            m.lifetime = (*n * *unit).clamp(1, MAX_LIFETIME);
        }
        ui.add_space(4.0);
    }

    /// Rappel au-dessus de la zone de saisie, tant qu'un mode est actif.
    pub fn reminder(&mut self, ui: &mut egui::Ui) {
        let m = &mut self.marks;
        if *m == Marks::default() {
            return;
        }
        let p = pal();
        ui.horizontal(|ui| {
            let mut chip = |icon, text: &str| {
                egui::Frame::new()
                    .fill(p.raised)
                    .corner_radius(9)
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(icons::text_sized(icon, text, 12.5, Some(p.text)));
                        let tip = tr("Désactiver pour les prochains messages");
                        icons::button_with(ui, icons::CLOSE, tip, 18.0, None, false).clicked()
                    })
                    .inner
            };
            if m.lifetime > 0 && chip(icons::RECENT, &tf!("Éphémère : {}", human(m.lifetime))) {
                (m.lifetime, self.free) = (0, false);
            }
            if m.sensitive && chip(icons::EYE, tr("Contenu sensible")) {
                m.sensitive = false;
            }
        });
        ui.add_space(3.0);
    }
}

// ---------------------------------------------------------------------------
// Copies sur le disque
// ---------------------------------------------------------------------------

/// Fichiers de messages éphémères présents dans le cache : un identifiant par
/// ligne, pour les retirer même si l'application est fermée entre-temps.
fn listing() -> PathBuf {
    net::config_dir().join("cache").join("ephemeres.txt")
}

pub fn note_file(file: &FileInfo) {
    use std::io::Write;
    let path = listing();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
    {
        let _ = writeln!(f, "{}", file.id);
    }
}

/// Au lancement : ce qui reste des messages éphémères de la dernière fois.
pub fn purge() {
    let path = listing();
    let Ok(ids) = std::fs::read_to_string(&path) else {
        return;
    };
    let ids: HashSet<&str> = ids.lines().collect();
    let Ok(dir) = std::fs::read_dir(net::config_dir().join("cache")) else {
        return;
    };
    for entry in dir.flatten() {
        let file = entry.path();
        let id = file.file_stem().and_then(|s| s.to_str());
        if id.is_some_and(|id| ids.contains(id)) {
            let _ = std::fs::remove_file(file);
        }
    }
    let _ = std::fs::remove_file(path);
}

impl App {
    /// Oublie un message, et la copie de son fichier sur ce PC.
    pub(super) fn drop_message(&mut self, id: u64) {
        self.forget_result(id);
        self.keep.remove(id);
        self.drop_message_alert(id);
        let Some(v) = &mut self.view else { return };
        for f in v.forget_message(id) {
            if self.video.as_ref().is_some_and(|p| p.file_id == f.id) {
                self.video = None;
            }
            self.images.remove(&f.id);
            self.chat.viewer.take_if(|w| w.file.id == f.id);
            let _ = std::fs::remove_file(Self::cache_path(&f));
        }
    }

    /// Messages dont l'heure est passée, même si le serveur ne l'a pas dit
    /// (connexion coupée entre-temps).
    pub(super) fn drop_expired(&mut self) {
        let Some(v) = &self.view else { return };
        let late = |k: &Known| {
            k.until
                .is_some_and(|u| u.elapsed() > Duration::from_secs(1))
        };
        let gone: Vec<u64> = v
            .marks
            .iter()
            .filter(|(_, k)| late(k))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            self.drop_message(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_text_says_nothing_of_its_letters() {
        let a = cipher("le code est 1234", 7);
        let b = cipher("un mot dit ABCD\u{e9}", 7);
        assert_eq!(a.chars().count(), 16);
        assert!(!a.contains("code") && !a.contains("1234"));
        // Même forme, mêmes signes : seule la place des espaces se devine.
        assert_eq!(&a[..2], &b[..2]);
        assert_eq!(a, cipher("xx yyyy zzz wwww", 7));
    }

    #[test]
    fn durations_are_short_to_read() {
        assert_eq!(human(10), "10 s");
        assert_eq!(human(61), "2 min");
        assert_eq!(human(3600), "1 h");
        assert_eq!(human(604_800), "7 j");
    }
}

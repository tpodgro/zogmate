//! Le tchat : onglets, messages, modification sur place, messages épinglés,
//! liens vers un message et bannières.

use super::alerts::Go;
use super::history::{Finder, Heights};
use super::i18n::tr;
use super::theme::{self, bold, pal};
use super::{
    Action, App, ChatTab, Dialog, FileAct, ImgState, Line, Page, ServerView, avatar, blaze,
    capitalize, draw_attachment, emoji, fmt_size, fmt_time, follow, icons, look, marks, motion,
    tinted,
};
use eframe::egui::{self, Color32, RichText};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use zogmate_client::session::{Command, Deposit};
use zogmate_proto::rights;
use zogmate_proto::{
    Banner, BannerRef, ChannelId, ChatMessage, ChatTarget, ClientMsg, FileInfo, MessageLink,
    ServerMsg,
};

/// Réactions proposées d'un clic sur un message.
const QUICK_REACTIONS: [&str; 4] = ["👍", "❤️", "😂", "😮"];
/// Un second clic dans ce délai entre dans le canal au lieu de le lire.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// Colonne laissée libre à droite des messages, pour le bouton de leurs outils :
/// il ne passe jamais sur le texte, ni sur le « Copier » d'un bloc de code.
const TOOLS_GUTTER: f32 = 32.0;

/// Une demande d'entrer dans un canal, ou de le lire, restée sans réponse.
pub(super) struct Knock {
    pub(super) channel: ChannelId,
    read: bool,
    /// Avec un mot de passe.
    given: bool,
    at: Instant,
}

impl Knock {
    /// Ce canal est celui que je quitte : le serveur m'en a peut-être déjà sorti.
    pub(super) fn leaves(&self, channel: ChannelId) -> bool {
        !self.read && self.channel != channel && self.at.elapsed() < super::history::PATIENCE
    }
}

/// Outils affichés d'un message : son bouton, et la barre qu'il déplie.
struct Tools {
    message: u64,
    button: egui::LayerId,
    /// Calque de la barre dépliée, et le passage du bouton jusqu'à elle : elle
    /// ne se replie pas quand la souris coupe par la première ligne.
    bar: Option<(egui::LayerId, egui::Rect)>,
}

impl Tools {
    /// La souris, sur le calque `top`, vise-t-elle ces outils ?
    fn aimed(&self, pos: egui::Pos2, top: Option<egui::LayerId>, chat: egui::LayerId) -> bool {
        top == Some(self.button)
            || self.bar.is_some_and(|(bar, way)| {
                top == Some(bar) || top.is_none_or(|l| l == chat) && way.contains(pos)
            })
    }
}

/// État du tchat propre à l'affichage.
#[derive(Default)]
pub struct ChatUi {
    /// Message dont les outils sont affichés, à l'image précédente.
    tools: Option<Tools>,
    /// Message en cours de modification et son nouveau texte.
    editing: Option<(u64, String)>,
    /// Donner le focus au champ de modification à la prochaine image.
    edit_focus: bool,
    /// Conversation privée qu'on vient d'ouvrir : prêt à y écrire.
    pub write_focus: bool,
    /// Message à montrer : arrivé quand, déjà affiché à l'écran ?
    highlight: Option<(u64, Instant, bool)>,
    /// Message demandé au serveur pour y aller.
    goto: Option<u64>,
    /// Canal ouvert par un clic simple (peut-être le premier d'un double clic).
    clicked: Option<(ChannelId, Instant)>,
    /// Canal protégé cliqué : son mot de passe est demandé si aucun second
    /// clic n'arrive.
    ask: Option<(ChannelId, Instant)>,
    /// Lien à suivre une fois connecté à cet autre serveur.
    pub after_join: Option<(String, u64)>,
    pins_open: bool,
    /// Éphémère ou sensible : modes du prochain message.
    pub next: marks::Composer,
    /// Pseudos proposés après un « @ ».
    mention: super::mentions::Picker,
    mention_edit: super::mentions::Picker,
    /// Barre de mise en forme de la zone de saisie, et celle d'une modification.
    style: super::style_bar::StyleBar,
    style_edit: super::style_bar::StyleBar,
    /// Hauteur du texte en cours d'écriture, à l'image précédente.
    input_height: f32,
    /// Recherche dans les messages.
    pub finder: Finder,
    pub(super) heights: Heights,
    /// Des messages plus anciens viennent d'arriver dans l'onglet affiché.
    pub grown: bool,
    /// Hauteur du fil à l'image précédente.
    fil: f32,
    /// Menu ouvert par un clic droit sur un message.
    menu: super::copy::MessageMenu,
    /// Image agrandie par-dessus l'application.
    pub viewer: Option<super::viewer::Viewer>,
    /// Vidéo à montrer en grand dès qu'elle est prête, et si c'est en plein écran.
    pub big: Option<zogmate_proto::FileInfo>,
    pub big_full: bool,
    /// Onglet affiché à l'image précédente.
    shown_tab: Option<ChatTab>,
    /// Le canal textuel lu a pris le centre, à la place du lobby.
    pub(super) centered: bool,
    /// Messages arrivés sans que je les voie, et depuis quand je les ai sous
    /// les yeux : ils restent surlignés jusque-là, puis s'estompent.
    fresh: BTreeMap<u64, Option<Instant>>,
    /// À l'image précédente, la fin de la discussion était sous mes yeux.
    pub looking: bool,
    /// Elle est affichée, même si la fenêtre n'est pas au premier plan.
    pub on_screen: bool,
}

impl super::ServerView {
    /// La discussion affichée n'a plus rien de nouveau.
    fn mark_read(&mut self) {
        match self.tab {
            ChatTab::Channel(c) => self.logs.entry(c).or_default().unread = 0,
            ChatTab::Server => self.server_unread = 0,
            ChatTab::Dm(id) => {
                if let Some(dm) = self.dms.get_mut(&id) {
                    dm.unread = 0;
                }
            }
        }
    }
}

/// Un message vu reste surligné un instant, puis s'estompe.
const FRESH_HOLD: f32 = 1.2;
const FRESH_FADE: f32 = 0.8;

/// Force du surlignage d'un message, selon le temps passé à l'avoir vu.
fn fresh_strength(seen: Option<Duration>) -> f32 {
    seen.map_or(1.0, |d| {
        (1.0 - (d.as_secs_f32() - FRESH_HOLD) / FRESH_FADE).clamp(0.0, 1.0)
    })
}

impl ChatUi {
    /// Ce canal vient-il d'être ouvert par le premier clic d'un double clic ?
    pub fn opened_by_double_click(&mut self, channel: ChannelId) -> bool {
        self.clicked
            .take_if(|(c, _)| *c == channel)
            .is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(2))
    }

    pub fn cancel_click(&mut self) {
        self.ask = None;
    }

    /// Ce message est arrivé hors de ma vue.
    pub fn note_fresh(&mut self, id: u64) {
        if id == 0 {
            return;
        }
        self.fresh.insert(id, None);
        // Une très longue absence : les plus anciens ne sont plus dans le fil.
        while self.fresh.len() > 500 {
            self.fresh.pop_first();
        }
    }

    /// Autre serveur, autres messages.
    pub fn forget_fresh(&mut self) {
        self.fresh.clear();
    }
}

/// Bannière en cours de réglage dans une boîte de dialogue.
#[derive(Default, Clone, PartialEq)]
pub struct BannerEdit {
    pub image: Option<FileInfo>,
    pub link: String,
}

impl BannerEdit {
    pub fn new(banner: Option<&Banner>) -> Self {
        match banner {
            Some(b) => Self {
                image: Some(b.image.clone()),
                link: b.link.clone(),
            },
            None => Self::default(),
        }
    }

    pub fn set_image(&mut self, file: FileInfo) {
        self.image = Some(file);
    }

    pub fn wanted(&self) -> Option<BannerRef> {
        self.image.as_ref().map(|f| BannerRef {
            file: f.id.clone(),
            link: self.link.trim().to_string(),
        })
    }

    pub fn valid(&self) -> bool {
        zogmate_proto::clean_link(&self.link).is_some()
    }

    /// Aperçu, choix de l'image et du lien. Vrai pour choisir une image.
    pub fn ui(&mut self, ui: &mut egui::Ui, images: &HashMap<String, ImgState>) -> bool {
        let p = pal();
        let mut pick = false;
        if let Some(file) = &self.image {
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 84.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 10.0, p.rail);
            if !paint_cover(ui, images, file, rect, 10) {
                icons::paint(ui.painter(), icons::BANNER, rect.center(), 28.0, p.dim);
            }
        }
        ui.horizontal(|ui| {
            let label = if self.image.is_some() {
                tr("Changer l'image")
            } else {
                tr("Choisir une image")
            };
            if ui
                .button(icons::text(icons::IMAGE_ADD, label))
                .on_hover_text(tr("Une image large, par exemple 1200 × 300"))
                .clicked()
            {
                pick = true;
            }
            if self.image.is_some() && icons::danger(ui, icons::DELETE, tr("Retirer")).clicked() {
                *self = Self::default();
            }
        });
        if self.image.is_some() {
            ui.label(tr("Lien ouvert d'un clic (facultatif)"));
            ui.add(
                egui::TextEdit::singleline(&mut self.link)
                    .char_limit(500)
                    .hint_text("https://…")
                    .desired_width(f32::INFINITY)
                    .margin(egui::vec2(8.0, 6.0)),
            );
            if !self.valid() {
                ui.label(
                    RichText::new(tr("Le lien doit commencer par https://"))
                        .color(p.red)
                        .small(),
                );
            }
        }
        pick
    }
}

/// Peint une image qui couvre tout `rect`, coupée au centre. Faux si elle
/// n'est pas encore chargée.
pub fn paint_cover(
    ui: &egui::Ui,
    images: &HashMap<String, ImgState>,
    file: &FileInfo,
    rect: egui::Rect,
    radius: u8,
) -> bool {
    match images.get(&file.id) {
        Some(ImgState::Ready(picture)) => picture.cover(ui, rect, radius),
        _ => false,
    }
}

/// Prépare une bannière : une image fixe trop grande est réduite, un GIF part
/// tel quel.
pub fn prepare_banner(source: &std::path::Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(source).map_err(|e| e.to_string())?;
    let max = zogmate_proto::MAX_BANNER_BYTES;
    let img = image::load_from_memory(&bytes)
        .map_err(|_| tr("ce fichier n'est pas une image lisible").to_string())?;
    let animated = bytes.starts_with(b"GIF8");
    if animated || (bytes.len() as u64 <= 512 * 1024 && img.width() <= 1600) {
        return if bytes.len() as u64 <= max {
            Ok(source.to_path_buf())
        } else {
            Err(tr("ce GIF est trop lourd (4 Mo au plus)").to_string())
        };
    }
    let img = img.resize(1600, 1600, image::imageops::FilterType::Lanczos3);
    let dir = zogmate_client::net::config_dir().join("cache");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Le JPEG ne garde pas la transparence : ces images-là restent en PNG.
    let opaque = !img.color().has_alpha() || img.to_rgba8().pixels().all(|px| px[3] == 255);
    let (path, format) = if opaque {
        (dir.join("banniere.jpg"), image::ImageFormat::Jpeg)
    } else {
        (dir.join("banniere.png"), image::ImageFormat::Png)
    };
    if opaque {
        img.to_rgb8().save_with_format(&path, format)
    } else {
        img.save_with_format(&path, format)
    }
    .map_err(|e| e.to_string())?;
    match std::fs::metadata(&path) {
        Ok(m) if m.len() > max => Err(tr("cette image est trop lourde").to_string()),
        _ => Ok(path),
    }
}

/// Rend l'image de l'auteur cliquable, pour ouvrir sa carte.
fn clickable(ui: &egui::Ui, r: &egui::Response, message: u64) -> bool {
    let id = ui.id().with(("auteur", message));
    let r = ui.interact(r.rect, id, egui::Sense::click());
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r.clicked()
}

fn card_of(m: &ChatMessage, anchor: egui::Rect) -> Action {
    Action::Card(super::profile::Card {
        identity: m.from_identity.clone(),
        name: m.from_name.clone(),
        anchor,
    })
}

/// Message prêt à partir : sans espaces autour, commande (« /quote … »)
/// remplacée par sa mise en forme.
pub fn written(text: &str, limit: usize) -> String {
    let text = text.trim();
    let full = zogmate_proto::format::expand_command(text);
    if full.chars().count() > limit {
        return text.to_string();
    }
    full
}

/// Un message cité hors du fil (épingles, recherche) : `place` est le nom de sa
/// conversation, `can_pin` propose de le détacher.
pub fn quoted(
    ui: &mut egui::Ui,
    v: &ServerView,
    m: &ChatMessage,
    place: Option<&str>,
    can_pin: bool,
    actions: &mut Vec<Action>,
) {
    let p = pal();
    let when = match place {
        Some(place) => format!("{place} · {}", fmt_time(m.time)),
        None => fmt_time(m.time),
    };
    egui::Frame::new()
        .fill(p.raised)
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                avatar(ui, &m.from_name, v.face(&m.from_identity), 24.0, false);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let width = (ui.available_width() - 64.0).max(60.0);
                    ui.set_max_width(width);
                    emoji::title(ui, &m.from_name, 13.5);
                    ui.label(RichText::new(&when).color(p.dim).small());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if can_pin
                        && icons::button(ui, icons::PIN_OFF, tr("Détacher ce message")).clicked()
                    {
                        actions.push(Action::Pin(m.id, false));
                    }
                    if icons::button(ui, icons::JOIN, tr("Aller à ce message")).clicked() {
                        actions.push(Action::GoTo(m.id));
                    }
                });
            });
            if v.veiled(m.id) {
                let text = tr("Contenu sensible");
                let text = icons::text(icons::EYE, text);
                if super::plain(ui, text).clicked() {
                    actions.push(Action::Reveal(m.id));
                }
                return;
            }
            if !m.text.is_empty() {
                let text = zogmate_proto::format::plain_text(&m.text);
                emoji::paragraph(ui, &text, 13.5, p.text);
            }
            if let Some(f) = &m.file {
                ui.label(icons::text_sized(icons::ATTACH, &f.name, 12.5, Some(p.dim)));
            }
        });
}

/// Première ligne d'un message, pour une citation.
pub(super) fn excerpt(v: &ServerView, m: &ChatMessage) -> String {
    if v.veiled(m.id) {
        return tr("Contenu sensible").to_string();
    }
    let line = zogmate_proto::format::plain_text(&m.text);
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match (&m.file, line.is_empty()) {
        (Some(f), true) => f.name.clone(),
        _ => line.chars().take(160).collect(),
    }
}

/// Texte d'un message, coupé autour de ses liens vers d'autres messages.
enum Part<'a> {
    Text(&'a str),
    Link(MessageLink),
}

fn parts(text: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let mut at = 0;
    for link in zogmate_proto::find_message_links(text) {
        let before = text[at..link.bytes.start].trim();
        if !before.is_empty() {
            out.push(Part::Text(before));
        }
        at = link.bytes.end;
        out.push(Part::Link(link));
    }
    let rest = if at == 0 { text } else { text[at..].trim() };
    if !rest.is_empty() {
        out.push(Part::Text(rest));
    }
    out
}

/// Bouton des outils d'un message, seul visible tant qu'on ne le vise pas.
fn more_button(ui: &mut egui::Ui, height: f32, lit: bool) {
    let p = pal();
    let size = egui::vec2(26.0, height);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr("Autres actions"))
    });
    let ink = if lit { p.strong } else { p.dim };
    icons::paint(ui.painter(), icons::MORE, rect.center(), 18.0, ink);
}

/// Citation d'un message : trait de couleur, lieu, auteur et début du texte.
fn quote(ui: &mut egui::Ui, v: &ServerView, link: &MessageLink) -> egui::Response {
    let p = pal();
    let here = link.tag == v.tag;
    let known = v
        .find(link.id)
        .map(|(_, m)| m)
        .or_else(|| v.links.get(&link.id).and_then(|l| l.as_ref()?.as_ref()));
    let width = ui.available_width().min(460.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 46.0), egui::Sense::click());
    let fill = if r.hovered() {
        p.hover
    } else {
        theme::mix(p.chat, p.raised, 0.8)
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let bar = egui::Rect::from_min_size(rect.min, egui::vec2(4.0, rect.height()));
    let round = egui::CornerRadius {
        nw: 8,
        sw: 8,
        ne: 0,
        se: 0,
    };
    ui.painter().rect_filled(bar, round, p.accent);
    icons::paint(
        ui.painter(),
        icons::FORUM,
        egui::pos2(rect.left() + 24.0, rect.center().y),
        20.0,
        p.accent,
    );
    let (head, body) = match (here, known) {
        (false, _) => (
            tr("Message d'un autre serveur").to_string(),
            link.address.clone(),
        ),
        (true, Some(m)) => {
            let place = match &m.target {
                ChatTarget::Channel(c) => format!("# {}", v.channel_name(*c)),
                ChatTarget::Server => tr("Global").to_string(),
                ChatTarget::Client(_) => tr("Message privé").to_string(),
            };
            (
                format!("{place} · {} · {}", m.from_name, fmt_time(m.time)),
                excerpt(v, m),
            )
        }
        (true, None) if matches!(v.links.get(&link.id), Some(Some(None))) => (
            tr("Message introuvable").to_string(),
            tr("Il a été supprimé, ou tu n'y as pas accès.").to_string(),
        ),
        (true, None) => (tr("Lien vers un message").to_string(), "…".to_string()),
    };
    let left = rect.left() + 42.0;
    let room = rect.right() - left - 10.0;
    let small = egui::FontId::proportional(13.0);
    let body_font = egui::FontId::proportional(13.5);
    emoji::paint_line(
        ui,
        egui::pos2(left, rect.top() + 14.0),
        &head,
        small,
        p.dim,
        room,
    );
    emoji::paint_line(
        ui,
        egui::pos2(left, rect.top() + 31.0),
        &body,
        body_font,
        p.text,
        room,
    );
    r.on_hover_text(tr("Aller à ce message"))
}

/// L'arrivée d'un message dans le fil.
pub fn arrival(message: u64) -> egui::Id {
    egui::Id::new(("message-arrive", message))
}

/// Mon message part : la flèche s'envole du bouton, la suivante remonte.
fn send_button(ui: &mut egui::Ui, color: Color32) -> bool {
    let flying = motion::since(ui.ctx(), sent(), motion::AMPLE);
    // Elle s'en va de la couleur qu'elle avait quand on a appuyé.
    let leaves = flying.is_some_and(|k| k < 0.4);
    let color = if leaves { theme::ORANGE } else { color };
    let painted = motion::painted(ui);
    let tip = tr("Envoyer (Entrée)");
    let r = icons::button_with(ui, icons::SEND, tip, 30.0, Some(color), false);
    if let Some(k) = flying {
        let (by, rise) = if k < 0.4 {
            let k = (k / 0.4).powi(2);
            (1.0 - k, -20.0 * k)
        } else {
            let k = motion::bounce((k - 0.4) / 0.6);
            (k, 14.0 * (1.0 - k))
        };
        painted.place(ui, r.rect.center(), by.max(0.01), egui::vec2(0.0, rise));
    }
    r.clicked()
}

fn sent() -> egui::Id {
    egui::Id::new("message-parti")
}

/// Onglet du tchat. Renvoie le clic sur l'onglet et sur sa croix.
fn tab_button(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    unread: u32,
    selected: bool,
    closable: bool,
    back: egui::layers::ShapeIdx,
) -> (egui::Response, bool) {
    let p = pal();
    let family = if selected || unread > 0 {
        egui::FontFamily::Name("bold".into())
    } else {
        egui::FontFamily::Proportional
    };
    let font = egui::FontId::new(14.0, family);
    let measured = emoji::layout(ui, label, font.clone(), p.text, f32::INFINITY)
        .galley
        .size()
        .x;
    let text_w = measured.min(150.0).ceil() + 2.0;
    let count = (unread > 0).then(|| unread.min(99).to_string());
    let extra = if count.is_some() { 24.0 } else { 0.0 } + if closable { 22.0 } else { 0.0 };
    let size = egui::vec2(10.0 + 18.0 + 5.0 + text_w + extra + 10.0, 32.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let hot = motion::hover(ui, &r);
    if selected {
        // Le fond glisse depuis l'onglet lu juste avant.
        let id = egui::Id::new("onglet-lu");
        blaze::chosen(ui, back, (id, r.id), (rect, 8.0), p.raised);
    } else if hot > 0.0 {
        let fill = theme::mix(p.chat, p.raised, 0.6 * hot);
        ui.painter().rect_filled(rect, 8.0, fill);
    }
    let ink = if selected || unread > 0 {
        p.strong
    } else {
        theme::mix(p.dim, p.text, hot)
    };
    let y = rect.center().y;
    let tint = if selected { p.accent } else { ink };
    icons::paint(
        ui.painter(),
        icon,
        egui::pos2(rect.left() + 19.0, y),
        17.0,
        tint,
    );
    emoji::paint_line(
        ui,
        egui::pos2(rect.left() + 33.0, y),
        label,
        font,
        ink,
        text_w,
    );
    let mut right = rect.right() - 6.0;
    let mut closed = false;
    if closable {
        let spot =
            egui::Rect::from_center_size(egui::pos2(right - 9.0, y), egui::Vec2::splat(20.0));
        let x = ui
            .interact(spot, r.id.with("fermer"), egui::Sense::click())
            .on_hover_text(tr("Fermer cet onglet"));
        if x.hovered() {
            ui.painter().rect_filled(spot, 6.0, p.hover);
        }
        let ink = if x.hovered() { p.strong } else { p.dim };
        icons::paint(ui.painter(), icons::CLOSE, spot.center(), 14.0, ink);
        closed = x.clicked();
        right -= 24.0;
    }
    if let Some(n) = count {
        let c = egui::pos2(right - 9.0, y);
        let pill = egui::Rect::from_center_size(c, egui::vec2(20.0, 17.0));
        let grown = motion::badge(ui.ctx(), r.id.with("non-lus"), &n);
        let painted = motion::painted(ui);
        ui.painter().rect_filled(pill, 8.5, theme::solid(p.accent));
        ui.painter().text(
            c,
            egui::Align2::CENTER_CENTER,
            n,
            egui::FontId::new(11.0, egui::FontFamily::Name("bold".into())),
            theme::INK,
        );
        painted.scale(ui, c, grown);
    }
    (r, closed)
}

impl App {
    // -----------------------------------------------------------------------
    // Messages du serveur
    // -----------------------------------------------------------------------

    /// Traite ce qui concerne le tchat ; rend les autres messages.
    pub(super) fn handle_chat(&mut self, msg: ServerMsg) -> Option<ServerMsg> {
        let Some(v) = &mut self.view else {
            return Some(msg);
        };
        let mut banners: Vec<FileInfo> = Vec::new();
        match msg {
            ServerMsg::MessageEdited { id, text } => {
                self.keep.edit(id, &text);
                v.edited.insert(id);
                let logs = v.logs.values_mut().map(|l| &mut l.lines);
                let dms = v.dms.values_mut().map(|d| &mut d.lines);
                for line in logs.chain(dms).chain([&mut v.server_log]).flatten() {
                    if let Line::Msg(m) = line
                        && m.id == id
                    {
                        m.text = text.clone();
                    }
                }
                if let Some(Some(Some(m))) = v.links.get_mut(&id) {
                    m.text = text;
                }
            }
            ServerMsg::Edited { ids } => v.edited.extend(ids),
            ServerMsg::Pins { channel, messages } => {
                v.pins.insert(channel, messages);
            }
            ServerMsg::Extras {
                tag,
                banner,
                channels,
            } => {
                v.tag = tag;
                banners.extend(banner.iter().map(|b| b.image.clone()));
                banners.extend(
                    channels
                        .iter()
                        .filter_map(|c| c.banner.as_ref())
                        .map(|b| b.image.clone()),
                );
                v.banner = banner;
                v.custom = channels.into_iter().map(|c| (c.id, c)).collect();
                // Lien suivi depuis un autre serveur : on y est.
                if let Some((tag, id)) = self.chat.after_join.take()
                    && tag == v.tag
                {
                    self.chat.goto = Some(id);
                    self.send(ClientMsg::FindMessage { id });
                }
            }
            ServerMsg::Activity { channel } => {
                if !v.reads(channel) {
                    v.activity.insert(channel);
                }
            }
            ServerMsg::ReadEnded { channel } => {
                let name = v.channel_name(channel);
                v.unlocked.remove(&channel);
                v.forget(channel);
                self.toast_to(
                    tf!("« {} » n'est plus accessible en lecture.", name),
                    false,
                    Go::Chat,
                );
            }
            ServerMsg::Found { id, message } => {
                v.links.insert(id, Some(message.clone()));
                if self.chat.goto == Some(id) {
                    self.chat.goto = None;
                    match message {
                        Some(m) => {
                            match m.target {
                                ChatTarget::Channel(c) => self.read_channel(c),
                                _ => v.tab = ChatTab::Server,
                            }
                            self.chat.highlight = Some((id, Instant::now(), false));
                            self.show_chat();
                        }
                        None => self.toast(
                            tr("Ce message n'existe plus, ou tu n'y as pas accès."),
                            true,
                        ),
                    }
                }
            }
            other => return Some(other),
        }
        for file in banners {
            self.ensure_image(&file);
        }
        None
    }

    /// Tâches du tchat à chaque image.
    pub(super) fn chat_tick(&mut self) {
        if let Some((ch, at)) = self.chat.ask {
            if at.elapsed() < DOUBLE_CLICK {
                self.ctx.request_repaint_after(DOUBLE_CLICK);
            } else {
                self.chat.ask = None;
                self.peek_channel(ch, None);
            }
        }
        // Les messages cités par un lien sont demandés au serveur une seule fois.
        let Some(v) = &mut self.view else {
            self.chat.editing = None;
            self.chat.highlight = None;
            return;
        };
        if v.tag.is_empty() {
            return;
        }
        let mut wanted = Vec::new();
        for line in v.lines(v.tab) {
            if let Line::Msg(m) = line
                && m.text.contains("zogmate://")
            {
                for link in zogmate_proto::find_message_links(&m.text) {
                    if link.tag == v.tag && !v.links.contains_key(&link.id) {
                        wanted.push(link.id);
                    }
                }
            }
        }
        for id in wanted.into_iter().take(20) {
            v.links.insert(id, None);
            if let Some(s) = &self.session {
                s.msg(ClientMsg::FindMessage { id });
            }
        }
    }

    /// Faut-il demander le mot de passe de ce canal ?
    pub(super) fn needs_password(&self, ch: ChannelId) -> bool {
        self.view.as_ref().is_some_and(|v| v.wants_password(ch))
    }

    /// Affiche le tchat d'un canal, sans y entrer.
    pub(super) fn read_channel(&mut self, ch: ChannelId) {
        self.page = Page::Server;
        let locked = self.needs_password(ch);
        let Some(v) = &mut self.view else { return };
        if !v.reads(ch) && v.locked_out(ch) {
            let why = v.why_locked_out(ch);
            self.toast(why, true);
            return;
        }
        if v.reads(ch) {
            v.tab = ChatTab::Channel(ch);
            if let Some(log) = v.logs.get_mut(&ch) {
                log.unread = 0;
            }
            self.scroll_to_bottom = true;
            self.show_chat();
            return;
        }
        if locked {
            self.chat.ask = Some((ch, Instant::now()));
            return;
        }
        self.chat.clicked = Some((ch, Instant::now()));
        self.open_channel(ch, None);
    }

    /// Entre dans un canal, avec le mot de passe s'il vient d'être donné. Sans
    /// lui, le serveur accepte ceux qui l'ont déjà donné, et le demande aux
    /// autres (voir [`Self::refused_password`]).
    pub(super) fn enter_channel(&mut self, channel: ChannelId, password: Option<String>) {
        self.knock(channel, false, &password);
        self.send(ClientMsg::JoinChannel { channel, password });
    }

    /// Retient à quelle porte je frappe, et avec quel mot de passe.
    fn knock(&mut self, channel: ChannelId, read: bool, password: &Option<String>) {
        self.knock = Some(Knock {
            channel,
            read,
            given: password.is_some(),
            at: Instant::now(),
        });
        if let Some(p) = password {
            self.channel_passwords.insert(channel, p.clone());
        }
    }

    /// Le serveur veut un mot de passe que je n'ai pas donné, ou pas le bon :
    /// lui seul sait s'il a changé, alors on le demande.
    pub(super) fn refused_password(&mut self) {
        let knock = self.knock.take();
        if knock.as_ref().is_none_or(|k| k.given) {
            self.controls.play(zogmate_client::sounds::Sound::Error);
            let why = super::i18n::td(zogmate_proto::WRONG_CHANNEL_PASSWORD);
            self.toast(super::capitalize(&why), true);
        }
        let Some(k) = knock else { return };
        self.channel_passwords.remove(&k.channel);
        let Some(v) = &mut self.view else { return };
        v.unlocked.remove(&k.channel);
        if k.read {
            v.forget(k.channel);
        }
        if matches!(self.dialog, Dialog::None) {
            self.dialog = Dialog::ChannelPassword {
                channel: k.channel,
                password: String::new(),
                read: k.read,
            };
        }
    }

    /// Ouvre l'onglet d'un canal et demande son contenu au serveur.
    pub(super) fn open_channel(&mut self, ch: ChannelId, password: Option<String>) {
        let Some(v) = &mut self.view else { return };
        v.activity.remove(&ch);
        v.opened.push(ch);
        v.logs.insert(ch, Default::default());
        v.tab = ChatTab::Channel(ch);
        self.scroll_to_bottom = true;
        self.show_chat();
        self.peek_channel(ch, password);
    }

    /// Demande à lire un canal. L'historique, s'il vient, ouvrira l'onglet.
    pub(super) fn peek_channel(&mut self, channel: ChannelId, password: Option<String>) {
        self.knock(channel, true, &password);
        self.send(ClientMsg::ReadChannel {
            channel,
            open: true,
            password,
        });
    }

    pub(super) fn go_to(&mut self, id: u64) {
        let Some(v) = &mut self.view else { return };
        self.chat.pins_open = false;
        self.page = Page::Server;
        if let Some((tab, _)) = v.find(id) {
            v.tab = tab;
            self.chat.highlight = Some((id, Instant::now(), false));
            self.show_chat();
        } else {
            self.chat.goto = Some(id);
            self.send(ClientMsg::FindMessage { id });
        }
    }

    pub(super) fn open_link(&mut self, link: MessageLink) {
        match &self.view {
            Some(v) if v.tag == link.tag => self.go_to(link.id),
            _ => self.dialog = Dialog::OtherServer(link),
        }
    }

    pub(super) fn copy_link(&mut self, id: u64) {
        let Some(v) = &self.view else { return };
        let address = self.invite_address().unwrap_or_else(|| v.address.clone());
        let link = zogmate_proto::message_link(&address.replace(' ', "-"), &v.tag, id);
        self.ctx.copy_text(link);
        self.toast(
            tr("Lien copié : colle-le dans un message pour citer celui-ci."),
            false,
        );
    }

    fn finish_edit(&mut self) {
        let Some((id, text)) = self.chat.editing.take() else {
            return;
        };
        let Some(v) = &self.view else { return };
        let text = written(&text, zogmate_proto::MAX_CHAT);
        let Some((_, m)) = v.find(id) else { return };
        if text == m.text {
            return;
        }
        if text.is_empty() && m.file.is_none() {
            self.toast(
                tr("Un message ne peut pas être vide : supprime-le plutôt."),
                true,
            );
            return;
        }
        self.send(ClientMsg::EditMessage { id, text });
    }

    /// Reprend mon dernier message de cette conversation pour le corriger.
    fn edit_last(&mut self) {
        let Some(v) = &self.view else { return };
        let last = v.lines(v.tab).iter().rev().find_map(|l| match l {
            Line::Msg(m)
                if m.from_identity == self.my_identity
                    && !m.text.is_empty()
                    && !v.cards.contains_key(&m.id) =>
            {
                Some(m)
            }
            _ => None,
        });
        if let Some(m) = last {
            self.chat.editing = Some((m.id, m.text.clone()));
            self.chat.edit_focus = true;
        }
    }

    // -----------------------------------------------------------------------
    // Affichage
    // -----------------------------------------------------------------------

    fn ui_chat_tabs(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let Some(v) = &self.view else { return };
        let mut go: Option<ChatTab> = None;
        let mut close: Option<ChatTab> = None;
        let shown = self.chat.shown_tab.replace(v.tab);
        let row = egui::vec2(ui.available_width(), 34.0);
        let center = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(row, center, |ui| {
            ui.set_height(34.0);
            let bar_w = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(bar_w, 34.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("onglets")
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let back = ui.painter().add(egui::Shape::Noop);
                                let mine = v.my_channel();
                                let mut tabs = vec![ChatTab::Server, ChatTab::Channel(mine)];
                                tabs.extend(
                                    v.opened
                                        .iter()
                                        .filter(|c| **c != mine)
                                        .map(|c| ChatTab::Channel(*c)),
                                );
                                tabs.extend(v.dms.keys().map(|d| ChatTab::Dm(*d)));
                                for tab in tabs {
                                    let selected = v.tab == tab;
                                    let (icon, label, unread, closable, tip) = match tab {
                                        ChatTab::Server => (
                                            icons::GLOBAL,
                                            tr("Global").to_string(),
                                            v.server_unread,
                                            false,
                                            tr("Tout le serveur : vu par toutes les personnes connectées")
                                                .to_string(),
                                        ),
                                        ChatTab::Channel(c) => {
                                            let topic = v
                                                .channels
                                                .get(&c)
                                                .map(|c| c.topic.clone())
                                                .unwrap_or_default();
                                            let what = if c == mine {
                                                tr("Le canal où tu es")
                                            } else {
                                                tr("Canal lu sans y être")
                                            };
                                            (
                                                if v.text_only(c) || c != mine {
                                                    icons::TAG
                                                } else {
                                                    icons::VOLUME
                                                },
                                                v.channel_name(c),
                                                v.logs.get(&c).map_or(0, |l| l.unread),
                                                c != mine,
                                                if topic.is_empty() {
                                                    what.to_string()
                                                } else {
                                                    format!("{topic}\n{what}")
                                                },
                                            )
                                        }
                                        ChatTab::Dm(id) => {
                                            let dm = &v.dms[&id];
                                            (
                                                icons::PERSON,
                                                dm.name.clone(),
                                                dm.unread,
                                                true,
                                                tf!("Conversation privée avec {}", dm.name),
                                            )
                                        }
                                    };
                                    let (r, closed) = ui
                                        .push_id(tab, |ui| {
                                            tab_button(
                                                ui, icon, &label, unread, selected, closable, back,
                                            )
                                        })
                                        .inner;
                                    // L'onglet qu'on vient d'ouvrir reste visible.
                                    if selected && shown != Some(tab) {
                                        r.scroll_to_me(None);
                                    }
                                    if closed || (closable && r.middle_clicked()) {
                                        close = Some(tab);
                                    } else if r.clicked() {
                                        go = Some(tab);
                                    }
                                    let r = emoji::tip(r, tip);
                                    if closable {
                                        r.context_menu(|ui| {
                                            if icons::item(ui, icons::CLOSE, tr("Fermer l'onglet"))
                                                .clicked()
                                            {
                                                close = Some(tab);
                                                ui.close();
                                            }
                                        });
                                    }
                                }
                            });
                        });
                },
            );
        });
        let (line, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter().rect_filled(line, 0.0, p.line);
        if let Some(tab) = go
            && let Some(v) = &mut self.view
        {
            v.tab = tab;
            v.mark_read();
            self.scroll_to_bottom = true;
        }
        match close {
            Some(ChatTab::Channel(c)) => self.apply(Action::Unread(c)),
            Some(ChatTab::Dm(id)) => {
                if let Some(v) = &mut self.view {
                    if let Some(dm) = v.dms.remove(&id) {
                        self.keep.set_closed(&dm.identity, true);
                    }
                    if v.tab == ChatTab::Dm(id) {
                        v.tab = ChatTab::Channel(v.my_channel());
                        self.scroll_to_bottom = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// Bannière du canal affiché (ou du serveur, dans Global).
    fn ui_banner(&self, ui: &mut egui::Ui) {
        let Some(v) = &self.view else { return };
        let banner = match v.tab {
            ChatTab::Server => v.banner.as_ref(),
            ChatTab::Channel(c) => v.custom.get(&c).and_then(|c| c.banner.as_ref()),
            ChatTab::Dm(_) => None,
        };
        let Some(b) = banner else { return };
        if self.banner_beside() {
            return;
        }
        // Les messages passent d'abord : pas de bannière sous un partage d'écran.
        let room = ui.available_height();
        if room < 340.0 {
            return;
        }
        let width = ui.available_width();
        let Some(ImgState::Ready(picture)) = self.images.get(&b.image.id) else {
            return;
        };
        let size = picture.size;
        let height = (width * size.y / size.x)
            .min(room * 0.28)
            .clamp(56.0, 190.0);
        ui.add_space(8.0);
        self.banner_image(ui, b, height);
    }

    /// Bannière sur toute la largeur ; un clic ouvre son lien.
    pub(super) fn banner_image(&self, ui: &mut egui::Ui, b: &Banner, height: f32) {
        let size = egui::vec2(ui.available_width(), height);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        if !paint_cover(ui, &self.images, &b.image, rect, 12) {
            ui.painter().rect_filled(rect, 12.0, pal().raised);
        }
        if b.link.is_empty() {
            return;
        }
        let p = pal();
        if r.hovered() {
            ui.painter().rect_stroke(
                rect,
                12.0,
                egui::Stroke::new(2.0_f32, p.accent),
                egui::StrokeKind::Inside,
            );
        }
        let spot = rect.right_top() + egui::vec2(-20.0, 20.0);
        ui.painter()
            .circle_filled(spot, 13.0, Color32::from_black_alpha(150));
        icons::paint(ui.painter(), icons::OPEN, spot, 15.0, theme::INK);
        let r = r.on_hover_text(tf!("Ouvrir {}", b.link));
        if r.clicked() {
            // Le serveur n'accepte que des liens web ; on ne lui fait pas confiance.
            if let Some(link) = zogmate_proto::clean_link(&b.link).filter(|l| !l.is_empty()) {
                let _ = open::that(link);
            }
        }
    }

    /// Rappel des messages épinglés, et leur liste d'un clic.
    fn ui_pins(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let p = pal();
        let Some(v) = &self.view else { return };
        let place = match v.tab {
            ChatTab::Channel(c) => Some(c),
            ChatTab::Server => None,
            ChatTab::Dm(_) => return,
        };
        let Some(pins) = v.pins.get(&place).filter(|l| !l.is_empty()) else {
            return;
        };
        let Some(last) = pins.last() else { return };
        ui.add_space(6.0);
        let width = ui.available_width();
        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
        let fill = if r.hovered() || self.chat.pins_open {
            theme::mix(p.raised, p.accent, 0.14)
        } else {
            theme::mix(p.chat, p.raised, 0.7)
        };
        ui.painter().rect_filled(rect, 8.0, fill);
        let y = rect.center().y;
        icons::paint(
            ui.painter(),
            icons::PIN,
            egui::pos2(rect.left() + 18.0, y),
            17.0,
            p.accent,
        );
        let count = if pins.len() > 1 {
            tf!("{} messages épinglés", pins.len())
        } else {
            tr("Message épinglé").to_string()
        };
        let side = ui.painter().text(
            egui::pos2(rect.right() - 12.0, y),
            egui::Align2::RIGHT_CENTER,
            count,
            egui::FontId::proportional(13.0),
            p.dim,
        );
        emoji::paint_line(
            ui,
            egui::pos2(rect.left() + 34.0, y),
            &format!("{} : {}", last.from_name, excerpt(v, last)),
            egui::FontId::proportional(13.0),
            p.text,
            side.left() - rect.left() - 46.0,
        );
        let r = r.on_hover_text(tr("Voir les messages épinglés"));
        if r.clicked() {
            self.chat.pins_open = !self.chat.pins_open;
        }
        let can_pin = v.may_at(v.tab, rights::PIN);
        let mut open = self.chat.pins_open;
        egui::Popup::from_response(&r)
            .open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(width.min(520.0))
            .show(|ui| {
                ui.label(bold(tr("Messages épinglés"), 15.0));
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for m in pins.iter().rev() {
                            quoted(ui, v, m, None, can_pin, actions);
                        }
                    });
            });
        self.chat.pins_open = open;
    }

    pub(super) fn ui_chat(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let mut file_actions: Vec<(FileAct, FileInfo)> = Vec::new();
        let mut pick_files = false;
        let mut card: Option<(ChatTarget, super::cards::Draft)> = None;
        let mut send_gif: Option<PathBuf> = None;
        let mut msg_actions: Vec<Action> = Vec::new();
        let mut send_now = false;
        let mut edit_last = false;
        let mut paste = false;

        self.ui_chat_tabs(ui);

        // Zone de saisie (en bas), transferts en cours juste au-dessus.
        egui::TopBottomPanel::bottom("chat_input")
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                ui.add_space(4.0);
                // Les petites images reçues (profils, bannières) passent sans bruit.
                let small = zogmate_proto::MAX_AVATAR_BYTES;
                for t in self
                    .transfers
                    .values()
                    .filter(|t| t.upload || t.total > small)
                {
                    let frac = if t.total == 0 {
                        1.0
                    } else {
                        t.done as f32 / t.total as f32
                    };
                    let verb = if t.upload {
                        tr("Envoi")
                    } else {
                        tr("Réception")
                    };
                    let text = tf!(
                        "{} de {} : {} / {}",
                        verb,
                        t.name,
                        fmt_size(t.done),
                        fmt_size(t.total)
                    );
                    ui.label(RichText::new(text).color(p.dim).size(13.0));
                    blaze::bar(ui, ("transfert", &t.name, t.total), frac, 8.0);
                }
                // Canal vocal lu de l'extérieur : le rappeler, et proposer d'y entrer.
                let visited = self.view.as_ref().and_then(|v| match v.tab {
                    ChatTab::Channel(c) if c != v.my_channel() && !v.text_only(c) => Some(c),
                    _ => None,
                });
                if let Some(c) = visited {
                    egui::Frame::new()
                        .fill(theme::mix(p.chat, p.raised, 0.55))
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(10, 3))
                        .show(ui, |ui| {
                            let row = egui::vec2(ui.available_width(), 28.0);
                            let ltr = egui::Layout::left_to_right(egui::Align::Center);
                            ui.allocate_ui_with_layout(row, ltr, |ui| {
                                ui.label(
                                    RichText::new(tr("Tu lis ce canal sans y être."))
                                        .size(13.0)
                                        .color(p.dim),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icons::item(ui, icons::JOIN, tr("Entrer")).clicked() {
                                            msg_actions.push(Action::Join(c));
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(4.0);
                }
                // Messages interdits ici : la zone de saisie laisse la place.
                let closed = self.view.as_ref().and_then(|v| v.text_closed(v.tab));
                let write = std::mem::take(&mut self.chat.write_focus);
                if let Some(why) = closed {
                    self.extras.chat_focused = false;
                    egui::Frame::new()
                        .fill(p.raised)
                        .corner_radius(12)
                        .inner_margin(egui::Margin::symmetric(12, 11))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(icons::text_sized(icons::LOCKED, why, 13.5, Some(p.dim)));
                        });
                    ui.add_space(4.0);
                    return;
                }
                let limit = zogmate_proto::MAX_CHAT;
                self.chat.next.reminder(ui);
                // Où envoyer un sondage ou un évènement.
                let card_target = self
                    .view
                    .as_ref()
                    .filter(|v| v.may_at(v.tab, rights::CARDS));
                let card_target = card_target.and_then(|v| match v.tab {
                    ChatTab::Dm(_) => None,
                    ChatTab::Server => Some(ChatTarget::Server),
                    ChatTab::Channel(c) => Some(ChatTarget::Channel(c)),
                });
                let mut typing = None;
                let framed = egui::Frame::new()
                    .fill(p.rail)
                    .corner_radius(20)
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            // Dans le panneau étroit, la mise en forme et l'heure d'envoi
                            // passent dans le menu « + ».
                            let tight = ui.available_width() < 420.0;
                            let can_upload = self
                                .view
                                .as_ref()
                                .is_some_and(|v| v.may_at(v.tab, rights::UPLOAD));
                            let can_add = can_upload || card_target.is_some();
                            if can_add || tight {
                                let r = icons::button_with(
                                    ui,
                                    icons::ADD,
                                    tr("Ajouter un fichier, un sondage ou un évènement"),
                                    30.0,
                                    None,
                                    false,
                                );
                                egui::Popup::menu(&r)
                                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                                    .show(|ui| {
                                        egui::Frame::new().inner_margin(6).show(ui, |ui| {
                                            ui.set_width(marks::MENU_WIDTH);
                                            let n = u8::from(can_upload)
                                                + 2 * u8::from(card_target.is_some());
                                            let width = (marks::MENU_WIDTH
                                                - 8.0 * f32::from(n.saturating_sub(1)))
                                                / f32::from(n.max(1));
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                let tile = |ui: &mut egui::Ui, icon, label| {
                                                    let hit =
                                                        super::form::tile(ui, icon, label, width);
                                                    if hit {
                                                        ui.close();
                                                    }
                                                    hit
                                                };
                                                pick_files |= can_upload
                                                    && tile(ui, icons::ATTACH, tr("Fichiers"));
                                                let Some(target) = &card_target else { return };
                                                if tile(ui, icons::POLL, tr("Sondage")) {
                                                    let draft = super::cards::Draft::poll();
                                                    card = Some((target.clone(), draft));
                                                }
                                                if tile(ui, icons::EVENT, tr("Évènement")) {
                                                    let draft = super::cards::Draft::event();
                                                    card = Some((target.clone(), draft));
                                                }
                                            });
                                            if tight {
                                                self.chat.next.items(ui);
                                            }
                                        });
                                    });
                            }
                            let area_max = (ui.ctx().screen_rect().height() * 0.35).max(80.0);
                            let area_max = self.chat.input_height.clamp(28.0, area_max);
                            let tools_w = if tight {
                                34.0 * 2.0 + 10.0
                            } else {
                                34.0 * 4.0 + 18.0
                            };
                            // Les émojis saisis s'affichent en couleur, comme dans les messages.
                            let font = egui::TextStyle::Body.resolve(ui.style());
                            let ink = ui.visuals().widgets.inactive.text_color();
                            let mut laid: Option<emoji::Laid> = None;
                            let mut layouter =
                                |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                                    let l =
                                        emoji::draft(ui, text.as_str(), font.clone(), ink, wrap);
                                    let galley = l.galley.clone();
                                    laid = Some(l);
                                    galley
                                };
                            let empty = self.chat_input.is_empty();
                            let picked = self.chat.mention.keys(ui, &mut self.chat_input, limit);
                            let edit = egui::TextEdit::multiline(&mut self.chat_input)
                                .char_limit(limit)
                                .frame(false)
                                .margin(egui::vec2(4.0, 5.0))
                                .desired_rows(1)
                                .return_key(Some(egui::KeyboardShortcut::new(
                                    egui::Modifiers::SHIFT,
                                    egui::Key::Enter,
                                )))
                                .desired_width((ui.available_width() - tools_w).max(60.0))
                                .layouter(&mut layouter);
                            // Un long message défile au lieu de prendre toute la place.
                            let edit = egui::ScrollArea::vertical()
                                .id_salt("saisie")
                                .max_height(area_max)
                                .min_scrolled_height(area_max)
                                .show(ui, |ui| edit.show(ui))
                                .inner;
                            let height = edit.response.rect.height();
                            if height != self.chat.input_height {
                                self.chat.input_height = height;
                                ui.ctx().request_repaint();
                            }
                            if let Some(l) = &laid {
                                l.paint_clipped(ui, edit.galley_pos, edit.text_clip_rect);
                            }
                            if empty {
                                let area = edit.text_clip_rect;
                                let font = egui::TextStyle::Body.resolve(ui.style());
                                let at = egui::pos2(area.left(), area.center().y);
                                emoji::paint_line(
                                    ui,
                                    at,
                                    if tight {
                                        tr("Écrire un message")
                                    } else {
                                        tr("Envoyer un message")
                                    },
                                    font,
                                    p.dim,
                                    area.width(),
                                );
                            }
                            let r = edit.response;
                            typing = Some(r.id);
                            paste = super::copy::field_menu(ui, &r);
                            if write {
                                r.request_focus();
                            }
                            if let Some(v) = &self.view {
                                let text = &mut self.chat_input;
                                self.chat.mention.show(ui, &r, v, text, picked);
                                let above = egui::pos2(r.rect.left(), ui.min_rect().top());
                                self.chat.style.show(ui, &r, above, text, limit);
                            }
                            self.extras.chat_focused = r.has_focus();
                            if r.has_focus() {
                                let (enter, up) = ui.input(|i| {
                                    (
                                        i.key_pressed(egui::Key::Enter) && !i.modifiers.shift,
                                        i.key_pressed(egui::Key::ArrowUp),
                                    )
                                });
                                send_now |= enter;
                                edit_last = up && empty;
                            }
                            let chosen = self.insert_button(ui, can_upload);
                            send_gif = chosen.gif;
                            if let Some(e) = chosen.emoji {
                                emoji::insert(ui.ctx(), r.id, &mut self.chat_input, e, limit);
                                self.settings.use_emoji(e);
                                r.request_focus();
                            }
                            if !tight {
                                super::style_bar::button(ui, &r, &mut self.chat_input, limit);
                                self.chat.next.button(ui);
                            }
                            let ready = !self.chat_input.trim().is_empty();
                            let color = if ready { theme::ORANGE } else { p.dim };
                            send_now |= send_button(ui, color);
                        });
                    });
                if let Some(id) = typing {
                    let frame = Some((framed.response.rect, 20));
                    blaze::frame_of(ui.ctx(), id, frame);
                }
                ui.add_space(4.0);
            });

        self.ui_banner(ui);
        self.ui_pins(ui, &mut msg_actions);
        self.ui_keep(ui);

        // Messages.
        if std::mem::take(&mut self.scroll_to_bottom) && self.chat.highlight.is_none() {
            self.follow.resume();
        }
        let mut done_edit = false;
        let mut start_edit: Option<(u64, String)> = None;
        let mut react_open: Option<u64> = None;
        let mut lost = false;
        let mut want_older = false;
        let loading = self.view.as_ref().is_some_and(|v| v.loading_older());
        // Seul sur le serveur : la première chose utile est d'inviter.
        let alone = !self.in_call()
            && self
                .view
                .as_ref()
                .is_some_and(|v| v.humans().count() == 1 && !matches!(v.tab, ChatTab::Dm(_)));
        let can_invite = self.invite_address().is_some();
        let access = self.access();
        let (mut invite, mut fix_access) = (false, false);
        if let Some(v) = &self.view {
            let lines = v.lines(v.tab);
            let empty_hint = match v.tab {
                ChatTab::Server => tr(
                    "Aucun message dans Global. Ce que tu écris ici est vu par tous les connectés au serveur.",
                ),
                ChatTab::Dm(_) => tr("Aucun message privé pour l'instant."),
                ChatTab::Channel(_) => tr("Aucun message pour l'instant. Dites bonjour !"),
            };
            let people = v.people(lines);
            let images = &self.images;
            let video = &mut self.video;
            let my_identity = self.my_identity.as_str();
            let can_pin = v.may_at(v.tab, rights::PIN) && !matches!(v.tab, ChatTab::Dm(_));
            let place = match v.tab {
                ChatTab::Channel(c) => Some(c),
                _ => None,
            };
            let pins = v.pins.get(&place);
            let chat = &mut self.chat;
            let focused = self.focused;
            // Rien ne réagit sous une fenêtre ouverte par-dessus la discussion.
            let top = ui
                .ctx()
                .pointer_hover_pos()
                .map(|pos| (pos, ui.ctx().layer_id_at(pos)));
            let pointer = top
                .filter(|(_, l)| l.is_none_or(|l| l == ui.layer_id()))
                .map(|(pos, _)| pos);
            // Sur les outils d'un message, c'est lui qui reste survolé, même
            // s'ils débordent sur son voisin.
            let on_tools = chat
                .tools
                .take()
                .filter(|t| top.is_some_and(|(pos, l)| t.aimed(pos, l, ui.layer_id())))
                .map(|t| t.message);
            let mut hovered_msg: Option<(egui::Rect, &ChatMessage)> = None;
            // Le sélecteur de réaction ouvert garde les outils de son message.
            let held = self
                .extras
                .react_for
                .filter(|_| self.extras.react_picker.is_open());
            let mut held_msg: Option<(egui::Rect, &ChatMessage)> = None;
            let target = chat.highlight.filter(|h| !h.2).map(|h| h.0);
            if target.is_some() {
                self.follow.release();
            }
            let mut found = false;
            let area = egui::ScrollArea::vertical()
                .id_salt(("fil", v.tab))
                .auto_shrink([false, false])
                .stick_to_bottom(chat.highlight.is_none());
            let image_h = follow::image_height(ui.available_height());
            let shown = area.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                // Le message d'accueil du serveur ne compte pas : personne n'a parlé.
                let unused = !lines.iter().any(|l| matches!(l, Line::Msg(_)));
                if lines.is_empty() || alone && unused {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        look::greeter(ui, 64.0, super::flame::Mood::Calm);
                        if alone {
                            ui.add_space(4.0);
                            ui.label(bold(tr("Invite tes amis"), 18.0));
                            ui.label(
                                RichText::new(tr(
                                    "Tu es seul ici pour l'instant. Envoie-leur l'invitation : ils n'ont qu'à la coller dans Zogmate.",
                                ))
                                .color(p.dim),
                            );
                            ui.add_space(8.0);
                            let label = RichText::new(tr("Copier l'invitation"))
                                .color(theme::INK)
                                .size(15.0);
                            let b = egui::Button::new(label).min_size(egui::vec2(180.0, 38.0));
                            if let Some(warning) = access.warning() {
                                ui.scope(|ui| {
                                    ui.set_max_width(460.0);
                                    ui.add(egui::Label::new(RichText::new(warning).color(p.gold)).wrap());
                                });
                                fix_access = super::plain(ui, tr("Voir comment faire")).clicked();
                                ui.add_space(6.0);
                            }
                            invite = tinted(ui, can_invite, p.accent, b).clicked();
                            if can_invite && access == super::welcome::Access::Unknown {
                                ui.label(
                                    RichText::new(tr("Zogmate vérifie si tes amis peuvent entrer depuis Internet…"))
                                        .color(p.dim)
                                        .small(),
                                );
                            }
                            if !can_invite {
                                ui.label(
                                    RichText::new(tr("Encore un instant : Zogmate cherche l'adresse à donner à tes amis."))
                                        .color(p.dim)
                                        .small(),
                                );
                            }
                        } else {
                            ui.label(RichText::new(empty_hint).color(p.dim));
                        }
                        ui.add_space(24.0);
                    });
                }
                if loading {
                    ui.vertical_centered(|ui| look::waiting(ui, 30.0));
                }
                chat.heights.begin(ui.available_width(), lines.len());
                let mut last_author: Option<(&str, u64)> = None;
                for line in lines {
                    let m = match line {
                        Line::Info(text) => {
                            ui.horizontal(|ui| {
                                ui.add_space(46.0);
                                emoji::paragraph(ui, text, 11.5, p.dim);
                            });
                            last_author = None;
                            continue;
                        }
                        Line::Msg(m) => m,
                    };
                    // Regroupe les messages successifs d'un même auteur.
                    let grouped = last_author
                        .is_some_and(|(n, t)| n == m.from_name && m.time.saturating_sub(t) < 300);
                    last_author = Some((&m.from_name, m.time));
                    if !grouped {
                        ui.add_space(8.0);
                    }
                    let shown = chat.highlight.is_some_and(|h| h.0 == m.id)
                        || chat.editing.as_ref().is_some_and(|e| e.0 == m.id);
                    if !shown
                        && let Some(h) = chat.heights.far(m.id, ui.cursor().top(), ui.clip_rect())
                    {
                        ui.allocate_space(egui::vec2(ui.available_width(), h));
                        continue;
                    }
                    let tag_back = ui.painter().add(egui::Shape::Noop);
                    let backdrop = ui.painter().add(egui::Shape::Noop);
                    // Il monte à sa place : on voit ce qui vient d'arriver.
                    let came = motion::since(ui.ctx(), arrival(m.id), motion::NORMAL);
                    let came = came.map_or(1.0, motion::glide);
                    let painted = motion::painted(ui);
                    let row = ui.horizontal_top(|ui| {
                        ui.multiply_opacity(came);
                        if grouped {
                            ui.add_space(38.0 + ui.spacing().item_spacing.x);
                        } else {
                            let face = v.face(&m.from_identity);
                            let r = avatar(ui, &m.from_name, face, 38.0, false);
                            if clickable(ui, &r, m.id) {
                                msg_actions.push(card_of(m, r.rect));
                            }
                        }
                        ui.vertical(|ui| {
                            ui.set_max_width((ui.available_width() - TOOLS_GUTTER).max(60.0));
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if !grouped {
                                ui.horizontal(|ui| {
                                    let font = egui::FontId::new(
                                        14.5,
                                        egui::FontFamily::Name("bold".into()),
                                    );
                                    let color =
                                        look::name_color(&m.from_name, v.look(&m.from_identity));
                                    let r = emoji::line(
                                        ui,
                                        &m.from_name,
                                        font,
                                        color,
                                        egui::Sense::click(),
                                    );
                                    if r.clicked() && !m.from_identity.is_empty() {
                                        msg_actions.push(card_of(m, r.rect));
                                    }
                                    if v.bot_ids.contains(&m.from_identity) {
                                        ui.label(
                                            theme::bold(tr("BOT"), 11.0)
                                                .color(p.strong)
                                                .background_color(p.hover),
                                        );
                                    }
                                    ui.label(RichText::new(fmt_time(m.time)).color(p.dim).small());
                                });
                            }
                            let veiled = v.veiled(m.id);
                            let editing = chat.editing.as_mut().filter(|(id, _)| *id == m.id);
                            if let Some((_, text)) = editing {
                                let picked =
                                    chat.mention_edit.keys(ui, text, zogmate_proto::MAX_CHAT);
                                let r = emoji::composer(
                                    ui,
                                    ("modifier", m.id),
                                    text,
                                    zogmate_proto::MAX_CHAT,
                                );
                                let above = r.rect.left_top();
                                chat.style_edit
                                    .show(ui, &r, above, text, zogmate_proto::MAX_CHAT);
                                chat.mention_edit.show(ui, &r, v, text, picked);
                                if std::mem::take(&mut chat.edit_focus) {
                                    r.request_focus();
                                    r.scroll_to_me(None);
                                }
                                let (enter, escape) = ui.input(|i| {
                                    (
                                        i.key_pressed(egui::Key::Enter) && !i.modifiers.shift,
                                        i.key_pressed(egui::Key::Escape),
                                    )
                                });
                                let mut cancel = escape;
                                done_edit |= enter && (r.has_focus() || r.lost_focus());
                                ui.horizontal(|ui| {
                                    let save = egui::Button::new(icons::text_sized(
                                        icons::CHECK,
                                        tr("Enregistrer"),
                                        12.5,
                                        Some(theme::INK),
                                    ))
                                    .small();
                                    done_edit |= tinted(ui, true, p.accent, save).clicked();
                                    cancel |=
                                        ui.add(egui::Button::new(tr("Annuler")).small()).clicked();
                                    ui.label(
                                        RichText::new(tr(
                                            "Entrée pour enregistrer, Échap pour annuler",
                                        ))
                                        .color(p.dim)
                                        .small(),
                                    );
                                });
                                if cancel {
                                    chat.editing = None;
                                }
                            } else if let Some(card) = v.cards.get(&m.id).filter(|_| !veiled) {
                                let may_end = m.from_identity == my_identity
                                    || v.may_at(v.tab, rights::DELETE);
                                if let Some(msg) =
                                    super::cards::show(ui, m.id, card, my_identity, may_end)
                                {
                                    msg_actions.push(Action::Send(msg));
                                }
                            } else if !veiled {
                                for part in parts(&m.text) {
                                    match part {
                                        Part::Text(t) => {
                                            if let Some(i) = emoji::message(ui, t, &people) {
                                                msg_actions.push(Action::Card(people[i].card(ui)));
                                            }
                                        }
                                        Part::Link(link) => {
                                            if quote(ui, v, &link).clicked() {
                                                msg_actions.push(Action::OpenLink(link));
                                            }
                                        }
                                    }
                                }
                                if v.edited.contains(&m.id) {
                                    ui.label(
                                        RichText::new(tr("(modifié)")).color(p.dim).size(13.0),
                                    );
                                }
                            }
                            if veiled {
                                if marks::veil(ui, m, image_h, images) {
                                    msg_actions.push(Action::Reveal(m.id));
                                }
                            } else if let Some(f) = &m.file {
                                draw_attachment(ui, f, image_h, images, video, &mut file_actions);
                            }
                            if v.marks_line(ui, m.id) {
                                msg_actions.push(Action::Reveal(m.id));
                            }
                            if let Some(list) = v.reactions.get(&m.id)
                                && let Some(e) = emoji::reactions(ui, m.id, list, my_identity)
                            {
                                msg_actions.push(Action::React(m.id, e));
                            }
                        });
                    });
                    painted.shift(ui, egui::vec2(0.0, 12.0 * (1.0 - came)));
                    let mut rect = row.response.rect;
                    chat.heights.note(m.id, rect.height());
                    rect.max.x = ui.max_rect().right();
                    // Message où je suis tagué : fond teinté et trait à gauche.
                    if m.from != v.me && v.mentions_me(&m.text) {
                        let area = rect.expand2(egui::vec2(6.0, 1.5));
                        let mut bar = area;
                        bar.set_width(3.0);
                        ui.painter().set(
                            tag_back,
                            egui::Shape::Vec(vec![
                                egui::Shape::rect_filled(area, 4.0, p.accent.gamma_multiply(0.1)),
                                egui::Shape::rect_filled(bar, 2.0, p.accent),
                            ]),
                        );
                    }
                    // Message montré : bandeau de couleur qui s'efface.
                    if let Some((id, at, seen)) = &mut chat.highlight
                        && *id == m.id
                    {
                        found = true;
                        if !*seen {
                            *seen = true;
                            *at = Instant::now();
                            ui.scroll_to_rect(rect, Some(egui::Align::Center));
                        }
                        let left = 1.0 - (at.elapsed().as_secs_f32() / 3.0).min(1.0);
                        ui.painter().set(
                            backdrop,
                            egui::Shape::rect_filled(
                                rect.expand2(egui::vec2(6.0, 3.0)),
                                8.0,
                                p.accent.gamma_multiply(0.30 * left),
                            ),
                        );
                        ui.ctx().request_repaint();
                    } else if let Some(seen) = chat.fresh.get_mut(&m.id) {
                        // Pas encore vu : surligné tant qu'il n'est pas à
                        // l'écran, l'application devant.
                        let clip = ui.clip_rect();
                        let end = rect.bottom().min(rect.top() + 60.0);
                        if focused && rect.top() < clip.bottom() && end > clip.top() {
                            seen.get_or_insert_with(Instant::now);
                            ui.ctx().request_repaint();
                        }
                        let strength = fresh_strength(seen.map(|at| at.elapsed()));
                        ui.painter().set(
                            backdrop,
                            egui::Shape::rect_filled(
                                rect.expand2(egui::vec2(6.0, 1.5)),
                                6.0,
                                p.accent.gamma_multiply(0.22 * strength),
                            ),
                        );
                    } else if (on_tools == Some(m.id)
                        || pointer.is_some_and(|pos| {
                            rect.expand(1.5).contains(pos) && ui.clip_rect().contains(pos)
                        }))
                        && ui.ctx().dragged_id().is_none()
                    {
                        ui.painter().set(
                            backdrop,
                            egui::Shape::rect_filled(
                                rect.expand2(egui::vec2(6.0, 1.5)),
                                6.0,
                                theme::mix(p.chat, p.raised, 0.35),
                            ),
                        );
                    }
                    if held == Some(m.id) {
                        held_msg = Some((rect, m));
                    }
                    if on_tools == Some(m.id)
                        || pointer.is_some_and(|pos| {
                            rect.expand(2.0).contains(pos) && ui.clip_rect().contains(pos)
                        })
                    {
                        hovered_msg = Some((rect, m));
                    }
                }
                ui.add_space(6.0);
            });
            let view = shown.inner_rect;
            let below = shown.content_size.y - shown.state.offset.y - view.height();
            chat.looking = focused && below < 40.0;
            chat.on_screen = true;
            chat.fresh
                .retain(|_, seen| fresh_strength(seen.map(|at| at.elapsed())) > 0.0);
            // Presque en haut : la suite est demandée au serveur.
            want_older = shown.state.offset.y < view.height() * 0.5;
            let before = std::mem::replace(&mut chat.fil, shown.content_size.y);
            if std::mem::take(&mut chat.grown) {
                self.follow
                    .keep_place(ui.ctx(), &shown, shown.content_size.y - before);
            } else {
                self.follow.update(ui.ctx(), shown);
            }
            match chat.highlight {
                Some((_, at, true)) if at.elapsed() > Duration::from_secs(3) => {
                    chat.highlight = None;
                }
                // Plus ancien que ce qui est affiché : on remonte jusqu'à lui.
                Some((id, _, false)) if !found && v.starts_after(id) => {
                    want_older = true;
                    chat.highlight = Some((id, Instant::now(), false));
                    ui.ctx().request_repaint_after(Duration::from_millis(200));
                }
                // Le fil est arrivé et le message n'y est pas.
                Some((_, at, false)) if !found && at.elapsed() > Duration::from_secs(2) => {
                    chat.highlight = None;
                    lost = true;
                }
                Some((_, _, false)) => ui.ctx().request_repaint_after(Duration::from_millis(200)),
                _ => {}
            }

            // Clic droit : copier le message.
            let clicked = hovered_msg.filter(|(_, m)| {
                ui.input(|i| i.pointer.secondary_clicked())
                    && !v.veiled(m.id)
                    && !v.cards.contains_key(&m.id)
                    && chat.editing.as_ref().is_none_or(|(id, _)| *id != m.id)
            });
            chat.menu.show(ui, clicked.map(|(_, m)| m.text.as_str()));

            // Outils du message survolé : un seul bouton à côté du texte, qui
            // déplie une barre au-dessus du message quand on le vise. Rien pendant qu'on sélectionne du texte.
            let tools = held_msg
                .or(hovered_msg.filter(|_| ui.ctx().dragged_id().is_none()))
                .filter(|(_, m)| chat.editing.as_ref().is_none_or(|(id, _)| *id != m.id));
            if let Some((rect, m)) = tools {
                let mine = !m.from_identity.is_empty() && m.from_identity == my_identity;
                let can_delete = mine || v.may_at(v.tab, rights::DELETE);
                let can_link = !v.tag.is_empty() && !matches!(v.tab, ChatTab::Dm(_));
                let closed = v.text_closed(v.tab).is_some();
                let can_edit = mine
                    && !m.text.is_empty()
                    && !closed
                    && !v.veiled(m.id)
                    && !v.cards.contains_key(&m.id);
                let unfolded = on_tools == Some(m.id) || held == Some(m.id);
                // À hauteur de la première ligne, ou de la première encore visible.
                let y = (rect.top() + 10.0)
                    .max(view.top() + 14.0)
                    .min(view.bottom() - 14.0);
                let button = egui::Area::new(egui::Id::new("msg_more"))
                    .order(egui::Order::Middle)
                    .pivot(egui::Align2::RIGHT_CENTER)
                    .fixed_pos(egui::pos2(rect.right() - 2.0, y))
                    .show(ui.ctx(), |ui| more_button(ui, 22.0, unfolded));
                // Posée sur le haut du message, ou de ce qu'on en voit : elle
                // n'en cache rien. Une zone par jeu de boutons : chacune garde
                // sa taille.
                let foot = rect.top().max(view.top());
                let buttons = (can_edit, can_link, can_pin, can_delete);
                let bar = unfolded.then(|| {
                    egui::Area::new(egui::Id::new(("msg_tools", buttons)))
                        .order(egui::Order::Middle)
                        .pivot(egui::Align2::RIGHT_BOTTOM)
                        .fixed_pos(egui::pos2(rect.right() - 2.0, foot))
                        .show(ui.ctx(), |ui| {
                            egui::Frame::new()
                                .fill(p.panel)
                                .stroke(egui::Stroke::new(1.0_f32, p.line))
                                .corner_radius(9)
                                .inner_margin(3)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 1.0;
                                        for q in QUICK_REACTIONS {
                                            if emoji::emoji_button(ui, q, 18.0, tr("Réagir")) {
                                                msg_actions
                                                    .push(Action::React(m.id, q.to_string()));
                                            }
                                        }
                                        if let Some(e) = emoji::picker_button(
                                            ui,
                                            &mut self.extras.react_picker,
                                            &self.settings.recent_emojis,
                                            icons::REACT,
                                            tr("Réagir avec un autre émoji"),
                                            egui::vec2(28.0, 28.0),
                                        ) {
                                            msg_actions.push(Action::React(m.id, e.to_string()));
                                        }
                                        if self.extras.react_picker.is_open() {
                                            react_open = Some(m.id);
                                        }
                                        if can_edit
                                            && icons::button(
                                                ui,
                                                icons::EDIT,
                                                tr("Modifier mon message"),
                                            )
                                            .clicked()
                                        {
                                            start_edit = Some((m.id, m.text.clone()));
                                        }
                                        if can_link
                                            && icons::button(
                                                ui,
                                                icons::LINK,
                                                tr("Copier le lien du message"),
                                            )
                                            .clicked()
                                        {
                                            msg_actions.push(Action::CopyLink(m.id));
                                        }
                                        if can_pin {
                                            let on = pins
                                                .is_some_and(|l| l.iter().any(|x| x.id == m.id));
                                            let (icon, tip) = if on {
                                                (icons::PIN_OFF, tr("Détacher ce message"))
                                            } else {
                                                (icons::PIN, tr("Épingler ce message"))
                                            };
                                            if icons::button(ui, icon, tip).clicked() {
                                                msg_actions.push(Action::Pin(m.id, !on));
                                            }
                                        }
                                        if can_delete
                                            && icons::button_with(
                                                ui,
                                                icons::DELETE,
                                                if mine {
                                                    tr("Supprimer mon message")
                                                } else {
                                                    tr("Supprimer ce message (modération)")
                                                },
                                                28.0,
                                                Some(p.red),
                                                false,
                                            )
                                            .clicked()
                                        {
                                            msg_actions.push(Action::DeleteMessage(m.id));
                                        }
                                    });
                                });
                        })
                        .response
                });
                chat.tools = Some(Tools {
                    message: m.id,
                    button: button.response.layer_id,
                    bar: bar.map(|r| {
                        let end = button.response.rect.right_bottom();
                        let way = egui::Rect::from_min_max(egui::pos2(r.rect.left(), foot), end);
                        (r.layer_id, way)
                    }),
                });
            }
        }

        // La fin de la discussion est sous mes yeux : tout y est lu.
        if self.chat.looking
            && let Some(v) = &mut self.view
        {
            v.mark_read();
        }
        if want_older {
            self.ask_older();
        }
        if lost {
            self.toast(
                tr("Ce message est trop ancien : il n'est plus dans la conversation."),
                false,
            );
        }
        if let Some(edit) = start_edit {
            self.chat.editing = Some(edit);
            self.chat.edit_focus = true;
        } else if edit_last {
            self.edit_last();
        }
        if done_edit {
            self.finish_edit();
        }
        if react_open.is_some() {
            self.extras.react_for = react_open;
        }
        if pick_files
            && let Some(paths) = rfd::FileDialog::new()
                .set_title(tr("Envoyer des fichiers"))
                .pick_files()
        {
            self.send_files(paths);
        }
        if paste {
            // Une image ou des fichiers partent aussitôt, comme avec Ctrl+V.
            self.paste_clipboard();
        }
        if send_now {
            if !self.chat_input.trim().is_empty() {
                motion::kick(ui.ctx(), sent());
            }
            self.send_chat();
        }
        if let Some((target, draft)) = card {
            self.dialog = super::Dialog::NewCard(target, draft);
        }
        if let Some(path) = send_gif {
            self.send_files(vec![path]);
        }
        if fix_access && access == super::welcome::Access::Firewall {
            self.consent.card = Some(zogmate_client::access::What::Guests);
        } else if fix_access
            && let Some(i) = self.view.as_ref().and_then(|v| self.hosted_at(&v.address))
        {
            self.show_hosting(i);
        }
        if invite {
            self.copy_invitation(&self.ctx.clone());
        }
        for a in msg_actions {
            self.apply(a);
        }
        for (act, file) in file_actions {
            match act {
                FileAct::Open => {
                    // Affichage d'une image non encore chargée, ou ouverture.
                    let ready = matches!(self.images.get(&file.id), Some(ImgState::Ready(_)));
                    if file.is_image() && !ready {
                        self.images.remove(&file.id);
                        self.ensure_image(&file);
                    } else if file.is_image() {
                        self.view_image(&file);
                    } else {
                        self.open_file(&file);
                    }
                }
                FileAct::System => self.open_file(&file),
                FileAct::Copy => self.copy_image(&file),
                FileAct::Play => self.play_video(&file),
                FileAct::Big => self.play_big(&file),
                FileAct::Save => self.save_file(&file),
                FileAct::Volume(v) => {
                    self.settings.media_volume = v;
                    self.unsaved = Some(Instant::now());
                }
                FileAct::KeepGif => self.keep_gif(&file),
            }
        }
    }

    /// Choisit une image de bannière et l'envoie au serveur.
    pub(super) fn pick_banner(&mut self) {
        // Essais sans fenêtre de choix de fichier.
        #[cfg(debug_assertions)]
        let preset = std::env::var_os("ZOGMATE_TEST_BANNER").map(PathBuf::from);
        #[cfg(not(debug_assertions))]
        let preset: Option<PathBuf> = None;
        let picked = preset.or_else(|| {
            rfd::FileDialog::new()
                .add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
                .pick_file()
        });
        let Some(source) = picked else { return };
        match prepare_banner(&source) {
            Ok(path) => self.cmd(Command::Upload {
                kind: Deposit::Banner,
                path,
            }),
            Err(e) => self.toast(capitalize(&tf!("image refusée : {}", e)), true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seen_message_fades_and_an_unseen_one_stays() {
        assert_eq!(fresh_strength(None), 1.0);
        assert_eq!(fresh_strength(Some(Duration::from_millis(500))), 1.0);
        let half = fresh_strength(Some(Duration::from_millis(1600)));
        assert!((0.4..0.6).contains(&half));
        assert_eq!(fresh_strength(Some(Duration::from_secs(3))), 0.0);

        let mut chat = ChatUi::default();
        chat.note_fresh(0);
        assert!(chat.fresh.is_empty());
        (1..=600).for_each(|id| chat.note_fresh(id));
        assert_eq!(chat.fresh.len(), 500);
        assert!(chat.fresh.contains_key(&600));
    }

    #[test]
    fn links_split_the_text() {
        let text = "regarde zogmate://a.fr/m/ab12-7 et dis-moi";
        let out: Vec<String> = parts(text)
            .into_iter()
            .map(|p| match p {
                Part::Text(t) => t.to_string(),
                Part::Link(l) => format!("<{}>", l.id),
            })
            .collect();
        assert_eq!(out, ["regarde", "<7>", "et dis-moi"]);
        // Sans lien, le texte garde sa mise en forme.
        assert!(matches!(parts("  a\n b")[..], [Part::Text("  a\n b")]));
    }

    /// Revenu tout seul, l'accueil s'affiche avant mon canal : on n'y demande rien.
    #[test]
    fn nothing_is_asked_of_the_channel_i_leave() {
        let knock = |read, at| Knock {
            channel: 2,
            read,
            given: false,
            at,
        };
        let now = Instant::now();
        assert!(knock(false, now).leaves(1));
        assert!(!knock(false, now).leaves(2));
        // Lire un autre canal ne me fait pas quitter le mien.
        assert!(!knock(true, now).leaves(1));
        // Refusé, je suis resté : ses vieux messages reviennent.
        std::thread::sleep(super::super::history::PATIENCE);
        assert!(!knock(false, now).leaves(1));
    }
}

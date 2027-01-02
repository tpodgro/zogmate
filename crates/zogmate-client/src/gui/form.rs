//! Pièces communes à toute l'interface : boutons, champs, cartes à choisir,
//! fenêtres et bandeaux, page de réglages, lignes « libellé à gauche, commande
//! à droite » et interrupteurs.
use super::emoji;
use super::i18n::tr;
use super::icons;
use super::theme::{self, bold, pal};
use super::{blaze, finder, motion};
use eframe::egui::{self, Color32, FontFamily, FontId, RichText};

/// Une rubrique de la colonne de gauche.
pub struct Page {
    pub id: usize,
    pub icon: &'static str,
    pub label: &'static str,
    /// Phrase sous le titre de la page.
    pub hint: &'static str,
    /// Prend plus de largeur que les autres, et garde son titre en vue : elle le pose
    /// avec [`tabbed`], et fait défiler le reste avec [`below`].
    pub wide: bool,
}

pub type Section<'a> = (&'a str, Vec<Page>);

/// La recherche en haut des rubriques : ce qui est tapé, tout ce qui se trouve,
/// et ce qui vient d'être choisi.
pub struct Search<'a> {
    pub query: &'a mut String,
    pub entries: &'a [finder::Entry],
    pub picked: &'a mut Option<finder::Entry>,
}

const FOOT: f32 = 68.0;

/// Ce que demande la barre du bas.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Foot {
    None,
    Save,
    Cancel,
}

/// Côté de la croix qui ferme une page de réglages.
const CROSS: f32 = 40.0;

/// Largeur la plus grande d'une page en deux colonnes.
const WIDE: f32 = 1100.0;

/// Page de réglages : les rubriques prennent la place des canaux, la page
/// occupe le centre. `content` reçoit la rubrique à montrer, ou `None` pour le
/// bas de la colonne (ma barre de voix). `footer` : `None` quand tout
/// s'applique aussitôt, sinon faut-il montrer « Enregistrer », et le peut-on ?
/// `search` : de quoi chercher un réglage par son nom.
/// Renvoie si elle reste ouverte, et le bouton choisi.
#[allow(clippy::too_many_arguments)]
pub fn window(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    sections: &[Section],
    tab: &mut usize,
    escape: bool,
    footer: Option<(bool, bool)>,
    mut search: Option<Search<'_>>,
    mut content: impl FnMut(&mut egui::Ui, Option<usize>),
) -> (bool, Foot) {
    let p = pal();
    let (mut open, mut foot) = (true, Foot::None);
    // Échap a servi à vider la recherche.
    let mut cleared = false;
    let spare = (ctx.screen_rect().width() - 66.0 - 360.0).max(420.0);
    egui::SidePanel::left("tree")
        .resizable(true)
        .default_width(270.0)
        .width_range(220.0..=(spare - 200.0).clamp(220.0, 420.0))
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(p.panel))
        .show(ctx, |ui| {
            egui::TopBottomPanel::bottom("ma-barre")
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(p.panel))
                .show_inside(ui, |ui| content(ui, None));
            let row = egui::vec2(ui.available_width(), 56.0);
            let line = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(row, line, |ui| {
                ui.set_height(56.0);
                ui.add_space(20.0);
                emoji::title(ui, title, 17.0);
            });
            let pad = egui::Margin::symmetric(8, 0);
            egui::Frame::new().inner_margin(pad).show(ui, |ui| {
                let mut first = false;
                if let Some(search) = &mut search {
                    (first, cleared) = search_line(ui, search.query, escape);
                    ui.add_space(4.0);
                }
                let searching = search.filter(|s| !s.query.trim().is_empty());
                egui::ScrollArea::vertical()
                    .id_salt((id, "rubriques", searching.is_some()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| match searching {
                        Some(search) => {
                            let found = finder::search(search.query, search.entries);
                            if let Some(entry) = results(ui, sections, &found, first) {
                                *tab = entry.page;
                                *search.picked = Some(entry.clone());
                            }
                        }
                        None => navigation(ui, sections, tab),
                    });
            });
        });
    let page = sections
        .iter()
        .flat_map(|s| &s.1)
        .find(|page| page.id == *tab);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.chat))
        .show(ctx, |ui| {
            // « Enregistrer » apparaît dès la première lettre. Montré avant la page, il
            // changerait l'identifiant des champs, et celui qu'on écrit se fermerait.
            let saving = footer.is_some_and(|f| f.0);
            let mut room = ui.available_rect_before_wrap();
            if saving {
                room.max.y -= FOOT;
            }
            let outer = ui;
            let ui = &mut outer.new_child(egui::UiBuilder::new().max_rect(room));
            // La croix reste en haut à droite pendant que la page défile : le
            // contenu lui laisse la place à côté, ou dessous s'il est étroit.
            let whole = ui.available_rect_before_wrap();
            let slim = whole.width() < 520.0;
            let gap = if slim { 8.0 } else { 20.0 };
            let wide = page.is_some_and(|p| p.wide);
            if slim && !wide {
                ui.add_space(CROSS + gap);
            }
            let most = if wide { WIDE } else { 700.0 };
            let width = if slim {
                most
            } else {
                (whole.width() - 2.0 * (CROSS + gap + 4.0)).min(most)
            };
            if wide {
                let width = width.min(whole.width() - 32.0);
                let size = egui::vec2(width, whole.height());
                let room = egui::Rect::from_min_size(
                    egui::pos2(whole.center().x - width / 2.0, whole.top()),
                    size,
                );
                let builder = egui::UiBuilder::new().id_salt((id, *tab)).max_rect(room);
                let mut ui = ui.new_child(builder);
                ui.spacing_mut().item_spacing.y = 8.0;
                content(&mut ui, Some(*tab));
            } else {
                sheet(ui, (id, *tab), width, |ui| {
                    if let Some(page) = page {
                        heading(ui, page.label, page.hint);
                    }
                    content(ui, Some(*tab));
                });
            }
            let at = whole.right_top() + egui::vec2(-CROSS - gap, gap);
            let corner = egui::Rect::from_min_size(at, egui::Vec2::splat(CROSS));
            let mut x = ui.new_child(egui::UiBuilder::new().max_rect(corner));
            let tip = tr("Fermer (Échap)");
            if icons::button_with(&mut x, icons::CLOSE, tip, CROSS, None, false).clicked() {
                open = false;
            }
            if saving {
                egui::TopBottomPanel::bottom("enregistrer")
                    .exact_height(FOOT)
                    .show_separator_line(false)
                    .frame(egui::Frame::new().fill(p.panel))
                    .show_inside(outer, |ui| foot = save_bar(ui, footer));
            }
        });
    // Échap ferme la page, sauf s'il sert déjà à autre chose.
    let busy = egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.focused().is_some());
    if escape
        && !busy
        && !cleared
        && ctx.memory(|m| m.top_modal_layer().is_none())
        && ctx.input(|i| i.key_pressed(egui::Key::Escape))
    {
        open = false;
    }
    (open, foot)
}

/// Une page qui défile, son contenu au milieu, large de `width` au plus.
pub fn sheet<R>(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    width: f32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let whole = ui.available_width();
            let side = if whole < 520.0 { 16.0 } else { 40.0 };
            let width = (whole - 2.0 * side).min(width);
            ui.horizontal_top(|ui| {
                ui.add_space((whole - width) / 2.0);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.add_space(26.0);
                    let out = content(ui);
                    ui.add_space(32.0);
                    out
                })
                .inner
            })
            .inner
        })
        .inner
}

/// Le titre d'une page `wide` et ses onglets, à côté s'il y a la place. Une fenêtre
/// basse garde ses pixels pour la page. Renvoie si l'onglet a changé.
pub fn tabbed<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    (title, hint): (&str, &str),
    tab: &mut T,
    tabs: &[(T, &str)],
) -> bool {
    let (panel, left) = (ui.clip_rect(), ui.cursor().left());
    let low = panel.height() < 600.0;
    ui.add_space(if low { 12.0 } else { 26.0 });
    // La croix de la fenêtre est dans le coin : rien ne passe dessous.
    let gap = if panel.width() < 520.0 { 8.0 } else { 20.0 };
    let right = ui.max_rect().right().min(panel.right() - CROSS - 2.0 * gap);
    let font = theme::title_font(28.0);
    let text = (ui.painter()).layout_no_wrap(title.to_string(), font, pal().strong);
    let labels: Vec<&str> = tabs.iter().map(|t| t.1).collect();
    let beside = text.size().x + 16.0 + segments_room(ui, &labels) <= right - left;
    let mut changed = false;
    let row = egui::vec2(right - left, if beside { 44.0 } else { 36.0 });
    let line = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(row, line, |ui| {
        ui.set_min_size(row);
        ui.label(text);
        if beside {
            let end = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(end, |ui| changed = segments(ui, tab, tabs));
        }
    });
    if !low && !hint.is_empty() {
        ui.add_space(-4.0);
        ui.add(egui::Label::new(RichText::new(hint).color(pal().dim).size(15.0)).wrap());
    }
    if !beside {
        changed = segments(ui, tab, tabs);
    }
    ui.add_space(if low { 2.0 } else { 10.0 });
    changed
}

/// Ce qui défile sous le reste d'une page `wide`. La molette marche sur toute la
/// largeur, et la barre est au bord, comme sur les autres pages.
pub fn below<R>(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let (column, panel) = (ui.available_rect_before_wrap(), ui.clip_rect());
    let room = egui::Rect::from_min_max(egui::pos2(panel.left(), column.top()), panel.max);
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("dessous").max_rect(room));
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(&mut ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.add_space(column.left() - panel.left());
                ui.vertical(|ui| {
                    ui.set_width(column.width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let out = content(ui);
                    ui.add_space(32.0);
                    out
                })
                .inner
            })
            .inner
        })
        .inner
}

/// Un seul sujet au milieu de l'écran, sans rien autour : le premier lancement,
/// la création d'un serveur.
pub fn alone(ctx: &egui::Context, mark: &egui::TextureHandle, content: impl FnOnce(&mut egui::Ui)) {
    let p = pal();
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(theme::page()))
        .show(ctx, |ui| {
            let whole = ui.max_rect();
            let size = mark.size_vec2();
            let logo = egui::Rect::from_min_size(
                whole.min + egui::vec2(30.0, 24.0),
                size * (34.0 / size.y.max(1.0)),
            );
            egui::Image::new((mark.id(), logo.size())).paint_at(ui, logo);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // La hauteur de l'image précédente sert à centrer celle-ci.
                    let key = egui::Id::new("carte-seule");
                    let last = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(420.0);
                    let room = whole.height() - last;
                    ui.add_space((room / 2.0).max(76.0_f32.min(room.max(20.0))));
                    let width = (whole.width() - 40.0).min(500.0);
                    let side = (ui.available_width() - width) / 2.0;
                    ui.horizontal_top(|ui| {
                        ui.add_space(side);
                        let shown = egui::Frame::new()
                            .fill(p.chat)
                            .corner_radius(26)
                            .inner_margin(32)
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(width - 64.0);
                                    ui.spacing_mut().item_spacing.y = 14.0;
                                    content(ui);
                                });
                            });
                        let height = shown.response.rect.height();
                        if (height - last).abs() > 0.5 {
                            ui.data_mut(|d| d.insert_temp(key, height));
                            ui.ctx().request_repaint();
                        }
                    });
                    ui.add_space(20.0);
                });
        });
}

/// Titre d'une carte seule à l'écran, au milieu quand un dessin est au-dessus.
pub fn subject(ui: &mut egui::Ui, title: &str, hint: &str, centered: bool) {
    let p = pal();
    let text = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let title = RichText::new(title)
            .font(theme::title_font(28.0))
            .color(p.strong);
        ui.add(egui::Label::new(title).wrap());
        if hint.is_empty() {
            return;
        }
        if centered {
            let hint = RichText::new(hint).color(p.dim).size(15.0);
            ui.add(egui::Label::new(hint).wrap());
        } else {
            // Un nom de serveur ou de canal peut avoir des émojis.
            emoji::paragraph(ui, hint, 15.0, p.dim);
        }
    };
    if centered {
        ui.vertical_centered(text);
    } else {
        ui.vertical(text);
    }
}

/// Titre d'une page, et la phrase qui dit à quoi elle sert.
pub fn heading(ui: &mut egui::Ui, title: &str, hint: &str) {
    let p = pal();
    let text = RichText::new(title)
        .font(theme::title_font(28.0))
        .color(p.strong);
    ui.add(egui::Label::new(text).wrap());
    if !hint.is_empty() {
        ui.add_space(-2.0);
        ui.add(egui::Label::new(RichText::new(hint).color(p.dim).size(15.0)).wrap());
    }
    ui.add_space(10.0);
}

fn navigation(ui: &mut egui::Ui, sections: &[Section], tab: &mut usize) {
    let p = pal();
    let back = ui.painter().add(egui::Shape::Noop);
    ui.spacing_mut().item_spacing.y = 2.0;
    for (name, pages) in sections {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new(*name).color(p.dim).size(13.0));
        });
        ui.add_space(3.0);
        for page in pages {
            let on = page.id == *tab;
            let size = egui::vec2(ui.available_width(), 40.0);
            let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, page.label)
            });
            let hot = motion::hover(ui, &r);
            if on {
                let id = ui.id().with("rubrique");
                blaze::chosen(ui, back, (id, page.id), (rect, 12.0), p.raised);
            } else if hot > 0.0 {
                let fill = p.raised.gamma_multiply(hot);
                ui.painter().rect_filled(rect, 12.0, fill);
            }
            let ink = if on { theme::ORANGE } else { p.dim };
            let at = egui::pos2(rect.left() + 21.0, rect.center().y);
            icons::paint(ui.painter(), page.icon, at, 19.0, ink);
            let (family, ink) = if on {
                (FontFamily::Name("bold".into()), p.strong)
            } else {
                (FontFamily::Proportional, p.text)
            };
            ui.painter().text(
                egui::pos2(rect.left() + 41.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                page.label,
                FontId::new(14.5, family),
                ink,
            );
            if r.clicked() {
                *tab = page.id;
            }
        }
    }
}

/// Le champ de recherche. Dit si Entrée vient d'être tapée, et si Échap l'a vidé.
fn search_line(ui: &mut egui::Ui, query: &mut String, keys: bool) -> (bool, bool) {
    let r = emoji::search_field(ui, query, tr("Chercher un réglage"));
    r.widget_info(|| {
        let name = tr("Chercher un réglage");
        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, name)
    });
    let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::F);
    if keys && ui.input_mut(|i| i.consume_shortcut(&shortcut)) {
        r.request_focus();
    }
    let left = |key| r.lost_focus() && ui.input(|i| i.key_pressed(key));
    let cleared = left(egui::Key::Escape) && !query.is_empty();
    if cleared {
        query.clear();
    }
    (left(egui::Key::Enter), cleared)
}

/// Les réglages trouvés, à la place des rubriques. `first` : choisir le premier.
fn results<'a>(
    ui: &mut egui::Ui,
    sections: &[Section],
    found: &[&'a finder::Entry],
    first: bool,
) -> Option<&'a finder::Entry> {
    let p = pal();
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.add_space(8.0);
    if found.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            note(ui, tr("Aucun réglage trouvé. Essaie un autre mot."));
        });
        return None;
    }
    let mut picked = found.first().copied().filter(|_| first);
    for entry in found {
        let width = ui.available_width();
        let room = (width - 41.0 - 10.0).max(60.0);
        let lay = |text: &str, size: f32, ink: Color32| {
            let font = FontId::proportional(size);
            ui.painter().layout(text.to_string(), font, ink, room)
        };
        let label = lay(entry.label, 14.5, p.strong);
        let place = lay(&entry.place, 12.5, p.dim);
        let high = label.size().y;
        let text = high + 1.0 + place.size().y;
        let size = egui::vec2(width, text + 14.0);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        r.widget_info(|| {
            let name = format!("{}, {}", entry.label, entry.place);
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
        });
        let hot = motion::hover(ui, &r).max(f32::from(u8::from(r.has_focus())));
        if hot > 0.0 {
            let fill = p.raised.gamma_multiply(hot);
            ui.painter().rect_filled(rect, 12.0, fill);
        }
        let mut pages = sections.iter().flat_map(|s| &s.1);
        if let Some(page) = pages.find(|page| page.id == entry.page) {
            let at = egui::pos2(rect.left() + 21.0, rect.center().y);
            icons::paint(ui.painter(), page.icon, at, 19.0, p.dim);
        }
        let at = rect.left_top() + egui::vec2(41.0, 7.0);
        ui.painter().galley(at, label, p.strong);
        let below = at + egui::vec2(0.0, high + 1.0);
        ui.painter().galley(below, place, p.dim);
        if r.clicked() {
            picked = Some(*entry);
        }
    }
    picked
}

fn save_bar(ui: &mut egui::Ui, footer: Option<(bool, bool)>) -> Foot {
    let p = pal();
    let mut foot = Foot::None;
    let ready = footer.is_some_and(|f| f.1);
    let pad = egui::Margin::symmetric(26, 0);
    egui::Frame::new().inner_margin(pad).show(ui, |ui| {
        let end = egui::Layout::right_to_left(egui::Align::Center);
        ui.with_layout(end, |ui| {
            if Btn::main(tr("Enregistrer")).enabled(ready).show(ui) {
                foot = Foot::Save;
            }
            if Btn::quiet(tr("Annuler")).show(ui) {
                foot = Foot::Cancel;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(RichText::new(tr("Modifications non enregistrées")).color(p.dim));
            });
        });
    });
    foot
}

/// Le rôle d'un bouton. Un seul bouton orange par écran.
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Main,
    Plain,
    Quiet,
    /// Fait quelque chose d'irréversible.
    Danger,
    /// Retire, mais on peut encore changer d'avis ensuite.
    Remove,
}

/// Un bouton en pilule.
#[derive(Clone, Copy)]
pub struct Btn<'a> {
    label: &'a str,
    icon: &'a str,
    tone: Tone,
    height: f32,
    wide: bool,
    enabled: bool,
    copies: bool,
    others: &'a [&'a str],
}

impl<'a> Btn<'a> {
    fn new(label: &'a str, tone: Tone) -> Self {
        Self {
            label,
            icon: "",
            tone,
            height: 44.0,
            wide: false,
            enabled: true,
            copies: false,
            others: &[],
        }
    }
    pub fn main(label: &'a str) -> Self {
        Self::new(label, Tone::Main)
    }
    pub fn plain(label: &'a str) -> Self {
        Self::new(label, Tone::Plain)
    }
    pub fn quiet(label: &'a str) -> Self {
        Self::new(label, Tone::Quiet)
    }
    pub fn danger(label: &'a str) -> Self {
        Self::new(label, Tone::Danger)
    }
    pub fn remove(label: &'a str) -> Self {
        Self::new(label, Tone::Remove)
    }
    pub fn icon(mut self, icon: &'a str) -> Self {
        self.icon = icon;
        self
    }
    pub fn small(mut self) -> Self {
        self.height = 36.0;
        self
    }
    pub fn big(mut self) -> Self {
        self.height = 52.0;
        self
    }
    /// Prend toute la largeur.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    /// Copie quelque chose : il le dit lui-même un instant.
    pub fn copies(mut self) -> Self {
        self.copies = true;
        self
    }

    /// Garde la place du plus long de ces textes : le bouton ne change pas de
    /// largeur quand le sien change.
    pub fn others(mut self, others: &'a [&'a str]) -> Self {
        self.others = others;
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> bool {
        self.ui(ui).clicked()
    }

    pub fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let p = pal();
        let small = self.height < 40.0;
        let size = if self.height > 48.0 {
            16.5
        } else if small {
            14.0
        } else {
            15.0
        };
        let font = theme::bold_font(size);
        let (fill, over, ink) = match self.tone {
            Tone::Main => (theme::ORANGE, theme::blaze(), theme::INK),
            Tone::Danger => {
                let over = theme::mix(theme::DANGER, Color32::WHITE, 0.16);
                (theme::DANGER, over, theme::INK)
            }
            Tone::Plain => (p.raised, p.hover, p.strong),
            Tone::Quiet => (Color32::TRANSPARENT, p.raised, p.text),
            Tone::Remove => {
                let soft = theme::danger_soft();
                (Color32::TRANSPARENT, soft, p.red)
            }
        };
        let lead = if self.icon.is_empty() {
            0.0
        } else {
            size + 11.0
        };
        // Un pseudo dans le bouton peut être long, ou contenir des émojis.
        let room = if self.wide {
            (ui.available_width() - lead - 16.0).max(24.0)
        } else {
            f32::INFINITY
        };
        let faded = if self.enabled && ui.is_enabled() {
            ink
        } else {
            ink.gamma_multiply(0.42)
        };
        let laid = emoji::fit(ui, self.label, &font, faded, room);
        let text = laid.galley.clone();
        let pad = if small { 16.0 } else { 22.0 };
        let mut width = text.size().x + lead + 2.0 * pad;
        for other in self.others {
            let laid = emoji::fit(ui, other, &font, faded, room);
            width = width.max(laid.galley.size().x + lead + 2.0 * pad);
        }
        if self.wide {
            // À l'étroit, les marges cèdent avant que le bouton déborde.
            let least = text.size().x + lead + 16.0;
            width = least.max(ui.available_width());
        }
        let sense = if self.enabled && ui.is_enabled() {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, self.height), sense);
        let on = self.enabled && ui.is_enabled();
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on, self.label));
        let fade = if on { 1.0 } else { 0.42 };
        let painted = motion::painted(ui);
        let radius = self.height / 2.0;
        if on {
            blaze::body(ui, &r, (rect, radius), (fill, over));
        } else {
            ui.painter()
                .rect_filled(rect, radius, fill.gamma_multiply(fade));
        }
        if r.has_focus() {
            let line = egui::Stroke::new(2.0_f32, p.accent);
            let around = rect.expand(3.0);
            ui.painter()
                .rect_stroke(around, 30.0, line, egui::StrokeKind::Inside);
        }
        // « Copier » répond sur place : une coche et « Copié », à la même largeur.
        let copy = r.id.with("copie");
        if self.copies && r.clicked() {
            motion::copy(ui.ctx(), copy);
        }
        let copied = self.copies && motion::copied(ui.ctx(), copy);
        let (text, icon, lead) = if copied {
            let font = theme::bold_font(size);
            let done = tr("Copié").to_string();
            let text = ui.painter().layout_no_wrap(done, font, ink);
            // Une coche seule quand le mot ne tient pas à côté d'elle.
            let room = width - 2.0 * pad.min(12.0) - text.size().x;
            let lead = if room > size + 7.0 { size + 7.0 } else { 0.0 };
            (text, if lead > 0.0 { icons::CHECK } else { "" }, lead)
        } else {
            (text, self.icon, lead)
        };
        let turned = motion::changed(ui.ctx(), copy.with("coche"), copied, motion::NORMAL);
        let grown = turned.map_or(1.0, |k| 0.7 + 0.3 * motion::bounce(k));
        let word = motion::painted(ui);
        let left = rect.center().x - (text.size().x + lead) / 2.0;
        let ink = ink.gamma_multiply(fade);
        if !icon.is_empty() {
            let at = egui::pos2(left + size / 2.0 + 1.0, rect.center().y);
            icons::paint(ui.painter(), icon, at, size + 4.0, ink);
        }
        let at = egui::pos2(left + lead, rect.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, ink);
        if !copied {
            laid.paint(ui, at);
        }
        word.scale(ui, rect.center(), grown);
        motion::press(ui, &r, painted, 0.04);
        if on {
            r.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            r
        }
    }
}

/// Des boutons rangés à droite, le principal au bord : `content` les pose dans
/// l'ordre inverse de la lecture.
pub fn ending<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(8.0);
    let row = egui::vec2(ui.available_width(), 44.0);
    let line = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, line, |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        content(ui)
    })
    .inner
}

/// Une grande carte à choisir. `radio` : l'état quand c'est un choix parmi
/// d'autres, `None` quand elle mène ailleurs.
pub fn choice(ui: &mut egui::Ui, icon: &str, title: &str, hint: &str, radio: Option<bool>) -> bool {
    let p = pal();
    let width = ui.available_width();
    let room = width - 18.0 - 56.0 - 16.0 - 44.0;
    let name = ui.painter().layout(
        title.to_string(),
        theme::title_font(17.0),
        p.strong,
        room.max(60.0),
    );
    let sub = ui.painter().layout(
        hint.to_string(),
        FontId::proportional(14.5),
        p.text,
        room.max(60.0),
    );
    let text = name.size().y + 3.0 + sub.size().y;
    let size = egui::vec2(width, text.max(56.0) + 34.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    r.widget_info(|| match radio {
        Some(on) => egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, title),
        None => egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title),
    });
    ui.painter().rect_filled(rect, 22.0, p.panel);
    let hot = blaze::hover(ui, &r, rect, 22.0, p.raised);
    let line = egui::Stroke::new(3.0_f32, theme::ORANGE);
    let lit = radio == Some(true) || r.has_focus();
    blaze::picked(ui, &r, 22.0, lit, line);
    let y = rect.center().y;
    let square = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 18.0 + 28.0, y),
        egui::Vec2::splat(56.0),
    );
    let back = theme::mix(p.raised, p.hover, hot);
    ui.painter().rect_filled(square, 18.0, back);
    icons::paint(ui.painter(), icon, square.center(), 29.0, p.accent);
    let at = egui::pos2(square.right() + 16.0, y - text / 2.0);
    let below = at + egui::vec2(0.0, name.size().y + 3.0);
    ui.painter().galley(at, name, p.strong);
    ui.painter().galley(below, sub, p.text);
    let end = egui::pos2(rect.right() - 28.0, y);
    match radio {
        None => {
            icons::paint(ui.painter(), icons::NEXT, end, 20.0, p.dim);
        }
        Some(on) => paint_radio(ui, end, r.id, on),
    }
    r.clicked()
}

/// Le rond prend feu : une pointe jaillit, puis se range dans le cercle.
fn paint_radio(ui: &egui::Ui, at: egui::Pos2, id: egui::Id, on: bool) {
    if !on {
        let line = egui::Stroke::new(2.0_f32, theme::outline());
        ui.painter().circle_stroke(at, 10.0, line);
    }
    let turned = motion::changed(ui.ctx(), id.with("rond"), on, motion::AMPLE);
    if on {
        let k = turned.unwrap_or(1.0);
        let grown = motion::bounce(k);
        let tip = egui::vec2(0.0, -11.0 * (k * std::f32::consts::PI).sin());
        blaze::drop(ui.painter(), at, 11.0 * grown, tip, theme::ORANGE);
        ui.painter().circle_filled(at, 4.5 * grown, theme::INK);
    }
}

/// Un champ avec son nom au-dessus. `error` : ce qui ne va pas, à la place de
/// l'aide.
pub fn field(
    ui: &mut egui::Ui,
    label: &str,
    error: &str,
    edit: egui::TextEdit<'_>,
) -> egui::Response {
    ui.vertical(|ui| labelled(ui, label, error, edit)).inner
}

fn labelled(
    ui: &mut egui::Ui,
    label: &str,
    error: &str,
    edit: egui::TextEdit<'_>,
) -> egui::Response {
    let p = pal();
    ui.spacing_mut().item_spacing.y = 7.0;
    if !label.is_empty() {
        ui.label(bold(label, 14.0));
    }
    let painted = motion::painted(ui);
    let r = ui.add(
        edit.desired_width(f32::INFINITY)
            .font(FontId::proportional(15.5))
            .margin(egui::vec2(14.0, 13.0)),
    );
    // Refusé : le champ secoue la tête, ce qui était tapé reste.
    let wrong = r.id.with("erreur");
    let turned = motion::changed(ui.ctx(), wrong, !error.is_empty(), 0.36);
    let turned = turned.or_else(|| motion::since(ui.ctx(), refused(), 0.36));
    let turned = turned.filter(|_| !error.is_empty());
    if !error.is_empty() {
        let line = egui::Stroke::new(2.0_f32, theme::DANGER);
        ui.painter()
            .rect_stroke(r.rect, 12.0, line, egui::StrokeKind::Inside);
        painted.shift(ui, egui::vec2(motion::shake(turned, 7.0), 0.0));
        ui.add(egui::Label::new(RichText::new(error).color(p.red).size(14.0)).wrap());
    }
    r
}

/// Le serveur a refusé ce qui était tapé : le prochain champ en erreur le montre.
pub fn refused() -> egui::Id {
    egui::Id::new("refus")
}

/// Où en est une étape d'un suivi.
#[derive(Clone, Copy, PartialEq)]
pub enum Done {
    Yes,
    Now,
    Later,
    Failed,
}

/// Un suivi : ce qui est fait, ce qui se fait, ce qui n'a pas marché.
pub fn progress(ui: &mut egui::Ui, steps: &[(&str, Done, &str)]) {
    let p = pal();
    let frame = egui::Frame::new()
        .fill(p.panel)
        .corner_radius(18)
        .inner_margin(egui::Margin::symmetric(20, 12));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (label, done, hint) in steps {
            ui.horizontal_top(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(32.0, 40.0), egui::Sense::hover());
                let at = egui::pos2(rect.left() + 13.0, rect.center().y);
                let (fill, icon) = match done {
                    Done::Yes => (theme::ONLINE, icons::CHECK),
                    Done::Now => (theme::ORANGE, ""),
                    Done::Later => (p.raised, ""),
                    Done::Failed => (theme::DANGER, icons::CLOSE),
                };
                let painted = motion::painted(ui);
                ui.painter().circle_filled(at, 13.0, fill);
                if *done == Done::Now {
                    let place = egui::Rect::from_center_size(at, egui::Vec2::splat(15.0));
                    egui::Spinner::new().color(theme::INK).paint_at(ui, place);
                } else if !icon.is_empty() {
                    icons::paint(ui.painter(), icon, at, 15.0, theme::INK);
                }
                let id = ui.id().with(("etape", *label));
                let turned = motion::changed(ui.ctx(), id, *done as u8, motion::AMPLE);
                painted.scale(ui, at, motion::pop(turned, 0.3));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(10.0);
                    let ink = if *done == Done::Later {
                        p.dim
                    } else {
                        p.strong
                    };
                    ui.label(bold(*label, 15.0).color(ink));
                    if !hint.is_empty() {
                        let text = RichText::new(*hint).color(p.text).size(14.0);
                        ui.add(egui::Label::new(text).wrap());
                    }
                    ui.add_space(4.0);
                });
            });
        }
    });
}

/// Une fenêtre au milieu de l'écran, le reste assombri. Renvoie faux quand on
/// la ferme avec la croix, Échap ou un clic à côté.
pub fn dialog(
    ctx: &egui::Context,
    id: &str,
    width: f32,
    title: &str,
    hint: &str,
    content: impl FnOnce(&mut egui::Ui),
) -> bool {
    let p = pal();
    let mut open = true;
    let frame = egui::Frame::new()
        .fill(p.chat)
        .corner_radius(22)
        .inner_margin(24)
        .shadow(theme::shadow());
    let screen = ctx.screen_rect().size();
    let width = width.min(screen.x - 80.0);
    let modal = egui::Modal::new(egui::Id::new(id))
        .frame(frame)
        .backdrop_color(theme::veil())
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 10.0;
            let top = ui.max_rect().right_top();
            let corner =
                egui::Rect::from_min_size(top + egui::vec2(-32.0, -7.0), egui::Vec2::splat(40.0));
            let mut x = ui.new_child(egui::UiBuilder::new().max_rect(corner));
            if icons::button_with(
                &mut x,
                icons::CLOSE,
                tr("Fermer (Échap)"),
                40.0,
                None,
                false,
            )
            .clicked()
            {
                open = false;
            }
            ui.scope(|ui| {
                ui.set_max_width(width - 40.0);
                emoji::title(ui, title, 21.0);
            });
            if !hint.is_empty() {
                ui.add_space(-4.0);
                ui.add(egui::Label::new(RichText::new(hint).color(p.text)).wrap());
            }
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .max_height((screen.y - 190.0).max(160.0))
                .min_scrolled_height((screen.y - 190.0).max(160.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    content(ui)
                });
        });
    open && !modal.should_close()
}

/// Un bandeau au-dessus du contenu.
/// Renvoie vrai si on a cliqué sur son bouton.
pub fn banner(ui: &mut egui::Ui, icon: &str, text: &str, action: &str) -> bool {
    let p = pal();
    let (fill, ink) = (p.raised, p.strong);
    let mut clicked = false;
    let frame = egui::Frame::new()
        .fill(fill)
        .corner_radius(16)
        .inner_margin(egui::Margin::symmetric(14, 6));
    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_height(36.0);
            if icon.is_empty() {
                super::look::waiting(ui, 24.0);
            } else {
                let (at, _) = ui.allocate_exact_size(egui::Vec2::splat(22.0), egui::Sense::hover());
                icons::paint(ui.painter(), icon, at.center(), 21.0, ink);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !action.is_empty() {
                    clicked = Btn::plain(action).small().show(ui);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let text = RichText::new(text).color(ink).size(14.5);
                    ui.add(egui::Label::new(text).truncate());
                });
            });
        });
    });
    clicked
}

/// Une étiquette discrète.
pub fn tag(ui: &mut egui::Ui, text: &str, ink: Color32) {
    // Mesurée d'abord : sans place au bout de la ligne, elle passe à la suivante.
    let text = egui::WidgetText::from(bold(text, 13.0).color(ink));
    let extend = Some(egui::TextWrapMode::Extend);
    let laid = text.into_galley(ui, extend, f32::INFINITY, egui::TextStyle::Body);
    let size = laid.size() + egui::vec2(20.0, 8.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 12.0, pal().raised);
    p.galley(rect.min + egui::vec2(10.0, 4.0), laid, ink);
}

/// Un volet replié : les réglages dont on se passe presque toujours.
pub fn fold(ui: &mut egui::Ui, id: &str, label: &str, content: impl FnOnce(&mut egui::Ui)) {
    let p = pal();
    let key = ui.id().with(("volet", id));
    let mut open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    // La recherche mène ici, ou à une ligne qu'il contient.
    if !open && finder::opens(ui.ctx(), id) {
        open = true;
        ui.data_mut(|d| d.insert_temp(key, open));
    }
    finder::title(ui, id);
    let text = theme::bold(label, 14.0).color(p.dim);
    ui.horizontal(|ui| {
        ui.set_height(44.0);
        let (at, _) = ui.allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
        // Le chevron pivote : à droite plié, vers le bas déplié.
        let turn = motion::toward(ui.ctx(), key.with("chevron"), open, motion::NORMAL);
        icons::chevron(ui.painter(), at.center(), motion::glide(turn), p.dim);
        let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_temp(key, open));
        }
    });
    if open {
        // Le contenu descend de sous son titre.
        let shown = motion::changed(ui.ctx(), key.with("contenu"), open, motion::NORMAL);
        let k = shown.map_or(1.0, motion::glide);
        let painted = motion::painted(ui);
        ui.scope(|ui| {
            ui.multiply_opacity(k);
            finder::within(ui, id, content)
        });
        painted.shift(ui, egui::vec2(0.0, -8.0 * (1.0 - k)));
    } else {
        motion::changed(ui.ctx(), key.with("contenu"), open, motion::NORMAL);
    }
}

/// Des étapes numérotées, à suivre dans l'ordre.
pub fn steps(ui: &mut egui::Ui, steps: &[impl AsRef<str>]) {
    for (n, text) in steps.iter().enumerate() {
        ui.horizontal_top(|ui| {
            let size = egui::Vec2::splat(28.0);
            let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            ui.painter().circle_filled(at.center(), 13.0, pal().raised);
            ui.painter().text(
                at.center(),
                egui::Align2::CENTER_CENTER,
                n + 1,
                theme::bold_font(14.0),
                pal().strong,
            );
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.add(egui::Label::new(text.as_ref()).wrap());
            });
        });
    }
}

/// Texte d'explication, discret.
pub fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(pal().dim).size(13.5)).wrap());
}

/// Un cadre plein, avec le liseré du jeu qui se peint.
pub fn card(p: &egui::Painter, rect: egui::Rect, radius: f32, fill: Color32) {
    p.rect_filled(rect, radius, fill);
    if let Some(edge) = pal().edge {
        let line = egui::Stroke::new(1.5_f32, edge);
        p.rect_stroke(rect, radius, line, egui::StrokeKind::Inside);
    }
}

/// Des lignes qui vont ensemble, dans un même cadre.
pub fn group<R>(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = pal();
    if !title.is_empty() {
        ui.add_space(12.0);
        finder::title(ui, title);
        ui.label(theme::title(title));
    }
    egui::Frame::new()
        .fill(p.panel)
        .stroke(
            p.edge
                .map_or(egui::Stroke::NONE, |c| egui::Stroke::new(1.5_f32, c)),
        )
        .corner_radius(16)
        .inner_margin(egui::Margin::symmetric(16, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            content(ui)
        })
        .inner
}

/// Une ligne : libellé et explication à gauche, commande à droite, dans une
/// place de `room` points.
pub fn row<R>(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    room: f32,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    row_from(ui, "", Color32::TRANSPARENT, label, hint, room, control)
}

/// Comme [`row`], mais moins haute : pour une longue liste sans gros boutons.
pub fn slim<R>(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    room: f32,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let none = Color32::TRANSPARENT;
    row_sized(ui, ("", none), label, hint, (room, 38.0, 12.0), control)
}

/// Comme [`row`], avec une icône devant.
pub fn row_from<R>(
    ui: &mut egui::Ui,
    icon: &str,
    tint: Color32,
    label: &str,
    hint: &str,
    room: f32,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    row_sized(ui, (icon, tint), label, hint, (room, 56.0, 20.0), control)
}

/// `room` : place de la commande ; `least` : hauteur minimale ; `air` : vide
/// au-dessus et au-dessous du texte, ensemble.
fn row_sized<R>(
    ui: &mut egui::Ui,
    (icon, tint): (&str, Color32),
    label: &str,
    hint: &str,
    (room, least, air): (f32, f32, f32),
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let p = pal();
    let width = ui.available_width();
    let lead = if icon.is_empty() { 0.0 } else { 34.0 };
    let wrap = (width - room - lead - 14.0).max(80.0);
    let ink = if ui.is_enabled() { p.strong } else { p.dim };
    let lay = |text: &str, size: f32, color: Color32| {
        let font = FontId::proportional(size);
        ui.painter().layout(text.to_string(), font, color, wrap)
    };
    let title = emoji::layout(ui, label, theme::bold_font(14.5), ink, wrap);
    let sub = (!hint.is_empty()).then(|| lay(hint, 13.5, p.dim));
    let high = title.galley.size().y;
    let text = high + sub.as_ref().map_or(0.0, |s| s.size().y + 2.0);
    let height = (text + air).max(least);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    finder::reached(ui, label, rect);
    if !icon.is_empty() {
        let at = egui::pos2(rect.left() + 9.0, rect.center().y);
        icons::paint(ui.painter(), icon, at, 20.0, tint);
    }
    let at = egui::pos2(rect.left() + lead, rect.center().y - text / 2.0);
    let below = at + egui::vec2(0.0, high + 2.0);
    ui.painter().galley(at, title.galley.clone(), ink);
    title.paint(ui, at);
    if let Some(sub) = sub {
        ui.painter().galley(below, sub, p.dim);
    }
    let place = rect.with_min_x(rect.right() - room);
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("ligne", label))
            .max_rect(place)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    ui.spacing_mut().item_spacing.x = 6.0;
    // Tout ce qui tient dans une ligne a la hauteur d'un bouton : rien ne se décale.
    ui.spacing_mut().interact_size.y = least.min(36.0);
    control(&mut ui)
}

/// Un interrupteur : une braise éteinte, ronde, à gauche ; elle prend feu en passant
/// à droite. Toute la ligne qui le porte répond au clic : voir [`toggle`].
pub fn switch(ui: &mut egui::Ui, on: bool) {
    let p = pal();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(52.0, 30.0), egui::Sense::hover());
    let t = ui
        .ctx()
        .animate_bool_responsive(ui.id().with("interrupteur"), on);
    let faded = |c: Color32| match ui.is_enabled() {
        true => c,
        false => theme::mix(c, p.chat, 0.55),
    };
    let rest = theme::mix(p.hover, p.strong, 0.06);
    let awake = theme::mix(p.chat, theme::ORANGE, 0.38);
    let r = rect.height() / 2.0;
    let painter = ui.painter();
    painter.rect_filled(rect, r, faded(rest));
    blaze::across(painter, rect, r, t, faded(awake));
    let x = egui::lerp(rect.left() + r..=rect.right() - r, t);
    // Allumée, elle descend un peu : sa pointe a besoin de place.
    let at = egui::pos2(x, rect.center().y + 2.6 * t);
    let asleep = theme::mix(p.dim, p.strong, 0.25);
    let body = theme::mix(asleep, theme::ORANGE, t);
    // En chemin, sa pointe traîne derrière elle.
    let side = if on { -1.0 } else { 1.0 };
    let lean = side * 0.55 * (t * std::f32::consts::PI).sin();
    blaze::flame(painter, at, egui::lerp(9.5..=9.2, t), t, lean, faded(body));
    // Le cœur, plus clair, prend en dernier.
    let heart = ((t - 0.35) / 0.65).max(0.0);
    if heart > 0.0 {
        let at = at + egui::vec2(0.2, 3.0);
        blaze::flame(painter, at, 4.7 * heart, t, lean, faded(theme::HEART));
    }
}

/// Un choix parmi d'autres, en pastille. Vrai au clic.
pub fn pill(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    let p = pal();
    let font = theme::bold_font(13.5);
    let galley = (ui.painter()).layout_no_wrap(label.to_string(), font, p.text);
    let size = egui::vec2(galley.size().x + 24.0, 34.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, label));
    let hot = f32::from(u8::from(r.has_focus()));
    let painted = motion::painted(ui);
    let fill = theme::mix(p.raised, p.hover, hot);
    if on {
        ui.painter().rect_filled(rect, 17.0, fill);
    } else {
        blaze::body(ui, &r, (rect, 17.0), (fill, p.hover));
    }
    // Choisie, elle se remplit du même feu.
    let chosen = motion::toward(ui.ctx(), r.id.with("choisi"), on, 0.30);
    blaze::across(ui.painter(), rect, 17.0, chosen, theme::firm());
    let ink = if on { p.strong } else { p.text };
    let at = rect.center() - galley.size() / 2.0;
    ui.painter()
        .galley_with_override_text_color(at, galley, ink);
    motion::press(ui, &r, painted, 0.05);
    r.clicked() && !on
}

/// Une action en tuile : l'icône au-dessus de son nom. Vrai au clic.
pub fn tile(ui: &mut egui::Ui, icon: &str, label: &str, width: f32) -> bool {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 74.0), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let painted = motion::painted(ui);
    let hot = blaze::body(ui, &r, (rect, 14.0), (p.raised, p.hover));
    let hot = hot.max(f32::from(u8::from(r.has_focus())));
    let ink = theme::mix(p.text, p.accent, hot);
    let at = rect.center_top() + egui::vec2(0.0, 27.0 - 2.0 * hot);
    icons::paint(ui.painter(), icon, at, 23.0, ink);
    let font = theme::bold_font(13.0);
    let galley = (ui.painter()).layout_no_wrap(label.to_string(), font, p.strong);
    let at = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 46.0);
    ui.painter().galley(at, galley, p.strong);
    motion::press(ui, &r, painted, 0.05);
    r.clicked()
}

/// Une ligne à interrupteur. Renvoie vrai si elle vient de changer.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, label: &str, hint: &str) -> bool {
    toggle_from(ui, "", Color32::TRANSPARENT, on, label, hint)
}

pub fn toggle_from(
    ui: &mut egui::Ui,
    icon: &str,
    tint: Color32,
    on: &mut bool,
    label: &str,
    hint: &str,
) -> bool {
    let top = ui.cursor().top();
    let left = ui.max_rect().x_range();
    row_from(ui, icon, tint, label, hint, 52.0, |ui| switch(ui, *on));
    let rect = egui::Rect::from_x_y_ranges(left, top..=ui.min_rect().bottom());
    let sense = if ui.is_enabled() {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let r = ui.interact(rect, ui.id().with(("bascule", label, hint)), sense);
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label)
    });
    let clicked = r.clicked();
    *on ^= clicked;
    clicked
}

/// Choix entre quelques valeurs, côte à côte.
pub fn segments<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    choices: &[(T, &str)],
) -> bool {
    let p = pal();
    let font = theme::bold_font(14.0);
    let widths: Vec<f32> = choices
        .iter()
        .map(|(_, label)| {
            let text = ui
                .painter()
                .layout_no_wrap(label.to_string(), font.clone(), p.text);
            text.size().x + 28.0
        })
        .collect();
    let size = egui::vec2(widths.iter().sum::<f32>() + 8.0, 44.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, 22.0, p.rail);
    let back = ui.painter().add(egui::Shape::Noop);
    let mut changed = false;
    // Deux choix peuvent se suivre dans le même panneau : leurs étiquettes les distinguent.
    let labels: Vec<&str> = choices.iter().map(|c| c.1).collect();
    let id = ui.id().with(("choix", labels));
    let mut x = rect.left() + 4.0;
    for (i, ((this, label), w)) in choices.iter().zip(widths).enumerate() {
        let cell = egui::Rect::from_min_size(
            egui::pos2(x, rect.top() + 4.0),
            egui::vec2(w, rect.height() - 8.0),
        );
        x += w;
        let on = *this == *value;
        let r = ui.interact(cell, id.with(i), egui::Sense::click());
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, *label)
        });
        if on {
            blaze::chosen(ui, back, (id, i), (cell, 18.0), theme::firm());
        } else {
            blaze::hover(ui, &r, cell, 18.0, p.raised);
        }
        let ink = if on { p.strong } else { p.text };
        ui.painter().text(
            cell.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font.clone(),
            ink,
        );
        if r.clicked() && !on {
            *value = this.clone();
            changed = true;
        }
    }
    changed
}

/// Largeur qu'occupent des [`segments`].
pub fn segments_room(ui: &egui::Ui, labels: &[&str]) -> f32 {
    let font = theme::bold_font(14.0);
    let width = |label: &&str| {
        let text = ui
            .painter()
            .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
        text.size().x + 28.0
    };
    labels.iter().map(width).sum::<f32>() + 8.0
}

/// Une ligne de [`segments`].
pub fn pick<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut T,
    choices: &[(T, &str)],
) -> bool {
    let labels: Vec<&str> = choices.iter().map(|c| c.1).collect();
    let room = segments_room(ui, &labels);
    row(ui, label, hint, room, |ui| segments(ui, value, choices))
}

/// Une ligne à curseur.
pub fn slide(ui: &mut egui::Ui, label: &str, hint: &str, slider: egui::Slider<'_>) -> bool {
    row(ui, label, hint, 250.0, |ui| {
        ui.spacing_mut().slider_width = 170.0;
        // Le nombre garde sa place : « 9 % » et « 100 % » ne poussent pas la barre.
        ui.spacing_mut().interact_size.x = 68.0;
        blaze::slider(ui, slider).changed()
    })
}

/// Champ de texte ordinaire, à la même hauteur que les autres commandes.
pub fn text<'a>(value: &'a mut String, hint: &str, width: f32) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(value)
        .hint_text(hint.to_string())
        .desired_width(width)
        .margin(egui::vec2(12.0, 9.0))
}

/// Champ de mot de passe, avec un œil pour le lire ou le cacher. Il se cache de
/// nouveau dès qu'il quitte l'écran.
pub fn secret(ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32) -> egui::Response {
    const SIDE: f32 = 28.0;
    let id = ui.next_auto_id().with("oeil");
    let pass = ui.ctx().cumulative_pass_nr();
    let seen: Option<u64> = ui.data(|d| d.get_temp(id));
    let mut shown = seen.is_some_and(|s| pass <= s + 1);
    // Le texte s'arrête avant l'œil, posé dans le champ.
    let margin = egui::Margin {
        left: 12,
        right: SIDE as i8 + 10,
        top: 9,
        bottom: 9,
    };
    let edit = text(value, hint, width).password(!shown).margin(margin);
    let r = ui.add(edit);
    let at = egui::pos2(r.rect.right() - 5.0 - SIDE / 2.0, r.rect.center().y);
    let spot = egui::Rect::from_center_size(at, egui::Vec2::splat(SIDE));
    let (icon, tip) = if shown {
        (icons::EYE_OFF, tr("Cacher le mot de passe"))
    } else {
        (icons::EYE, tr("Afficher le mot de passe"))
    };
    let eye = ui
        .scope_builder(egui::UiBuilder::new().max_rect(spot), |ui| {
            icons::button(ui, icon, tip)
        })
        .inner
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if eye.clicked() {
        shown = !shown;
        // On continue d'écrire là où l'on en était.
        r.request_focus();
    }
    ui.data_mut(|d| {
        if shown {
            d.insert_temp(id, pass);
        } else {
            d.remove_temp::<u64>(id);
        }
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, Rect};

    /// L'œil montre le mot de passe, le cache, et ne le laisse pas affiché pour la
    /// fois suivante.
    #[test]
    fn the_eye_shows_and_hides_the_password() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut word = String::from("braise42");
        let mut time = 0.0;
        // Une image : la place du champ, et le mot de passe s'y lit-il ?
        let mut see = |here: bool, events: Vec<Event>| {
            time += 0.1;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 200.0))),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut rect = Rect::NOTHING;
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if here {
                        rect = secret(ui, &mut word, "", 200.0).rect;
                    }
                });
            });
            let read = out.shapes.iter().any(|s| match &s.shape {
                egui::Shape::Text(t) => t.galley.text().contains("braise42"),
                _ => false,
            });
            (rect, read)
        };
        see(true, vec![]);
        let (rect, read) = see(true, vec![]);
        assert!(!read);
        let eye = egui::pos2(rect.right() - 19.0, rect.center().y);
        let button = |pressed| Event::PointerButton {
            pos: eye,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let press = |see: &mut dyn FnMut(bool, Vec<Event>) -> (Rect, bool)| {
            see(true, vec![Event::PointerMoved(eye), button(true)]);
            see(true, vec![button(false)]);
            see(true, vec![]).1
        };
        assert!(press(&mut see));
        assert!(see(true, vec![]).1);
        // On continue d'écrire dans le champ.
        assert!(ctx.wants_keyboard_input());
        assert!(!press(&mut see));
        assert!(press(&mut see));
        // La page se ferme, puis revient.
        see(false, vec![]);
        see(false, vec![]);
        assert!(!see(true, vec![]).1);
    }

    /// Deux choix à la suite dans le même panneau, comme Lumière et Lieu dans les
    /// réglages de la scène : chacun répond à son propre clic.
    #[test]
    fn two_choices_in_a_row_answer_separately() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let (mut light, mut for_all) = (2, false);
        let mut time = 0.0;
        // Une image : les deux valeurs, puis la place des deux choix.
        let mut see = |events: Vec<Event>| {
            time += 0.1;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut spots = [Rect::NOTHING; 2];
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    spots[0] = ui.cursor();
                    let lights = [(0, "Ton heure"), (1, "Jour"), (2, "Nuit")];
                    segments(ui, &mut light, &lights);
                    spots[1] = ui.cursor();
                    let whom = [(false, "Pour moi"), (true, "Pour tout le canal")];
                    segments(ui, &mut for_all, &whom);
                });
            });
            ((light, for_all), spots)
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        see(vec![]);
        let (_, spots) = see(vec![]);
        let mut click = |spot: Rect, x: f32| {
            let pos: Pos2 = spot.left_top() + egui::vec2(x, 22.0);
            see(vec![Event::PointerMoved(pos)]);
            see(vec![button(pos, true)]);
            see(vec![button(pos, false)]).0
        };
        assert_eq!(click(spots[0], 115.0), (1, false));
        assert_eq!(click(spots[0], 30.0), (0, false));
        assert_eq!(click(spots[1], 130.0), (0, true));
        assert_eq!(click(spots[1], 30.0), (0, false));
    }
}

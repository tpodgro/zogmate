//! Regarder les canaux d'un autre serveur en restant sur le sien : on ne le
//! quitte qu'en entrant dans un canal là-bas.

use super::form::{self, Btn};
use super::i18n::tr;
use super::look::{self, Face};
use super::theme::{self, pal};
use super::tree::{ROW, bold};
use super::{Action, App, Page, emoji, icons, motion, plain, server_ui, tree};
use eframe::egui::{self, FontId, RichText};
use std::sync::{Arc, Mutex};
use zogmate_client::{glance, net};
use zogmate_proto::{ChannelId, ChannelInfo, ClientInfo, Glance, rights};

#[derive(Default)]
struct State {
    seen: Option<Glance>,
    problem: Option<plain::Problem>,
}

/// Le serveur que je regarde. Lâché, il se referme.
pub(super) struct Looking {
    pub address: String,
    password: String,
    /// Son nom, tant qu'il n'a pas répondu.
    name: String,
    state: Arc<Mutex<State>>,
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl Looking {
    fn start(ctx: &egui::Context, address: String, password: String, name: String) -> Self {
        let state: Arc<Mutex<State>> = Arc::default();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (out, ctx, server) = (state.clone(), ctx.clone(), address.clone());
        let word = Some(password.clone()).filter(|p| !p.is_empty());
        std::thread::spawn(move || {
            let tell = |seen| {
                if let Ok(mut s) = out.lock()
                    && s.seen.as_ref() != Some(&seen)
                {
                    s.seen = Some(seen);
                    ctx.request_repaint();
                }
            };
            let home = net::config_dir();
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|rt| rt.block_on(glance::watch(&server, &home, word, stopped, tell)));
            if let Err(e) = result {
                let raw = format!("{e:#}");
                tracing::info!("coup d'œil à un serveur : {raw}");
                if let Ok(mut s) = out.lock() {
                    s.problem = Some(plain::connection(&raw, &server));
                }
                ctx.request_repaint();
            }
        });
        Self {
            address,
            password,
            name,
            state,
            _stop: stop,
        }
    }
}

/// Ce qu'on a demandé dans la liste.
type Ask = Option<ChannelId>;

impl App {
    /// Suis-je quelque part, où rester pendant que je regarde ailleurs ?
    pub(super) fn stays(&self) -> bool {
        self.view.is_some() && self.trial.is_none()
    }

    /// Montre les canaux de ce serveur sans quitter le mien.
    pub(super) fn look_at(
        &mut self,
        ctx: &egui::Context,
        address: String,
        password: String,
        name: String,
    ) {
        self.page = Page::Glance;
        let already = self.looking.as_ref().is_some_and(|l| {
            l.address == address && l.state.lock().is_ok_and(|s| s.problem.is_none())
        });
        if already {
            return;
        }
        if self.hosted_running(&address).is_some() {
            // Notre propre serveur : son identité est sûre, même réinstallé.
            net::forget_server(&net::config_dir(), &address);
        }
        self.looking = Some(Looking::start(ctx, address, password, name));
    }

    /// À chaque image : cesse de regarder dès qu'on est passé à autre chose.
    pub(super) fn glance_tick(&mut self) {
        self.note_admin();
        if self.page == Page::Glance && !(self.stays() && self.looking.is_some()) {
            self.page = Page::Home;
        }
        if self.page != Page::Glance {
            self.looking = None;
        }
    }

    /// Retient si j'administre le serveur où je suis : on propose ensuite ses
    /// réglages sans y être.
    pub(super) fn note_admin(&mut self) {
        if !self.stays() || self.in_call() {
            return;
        }
        let Some(v) = self.view.as_ref().filter(|v| v.described) else {
            return;
        };
        let admin = v.may(rights::SERVER | rights::ROLES);
        if admin == self.settings.admin_of.contains(&v.address) {
            return;
        }
        if admin {
            self.settings.admin_of.insert(v.address.clone());
        } else {
            self.settings.admin_of.remove(&v.address);
        }
        self.settings.save();
    }

    /// Ouvre les réglages du serveur où je suis, si j'y ai encore droit.
    pub(super) fn open_own_desk(&mut self) {
        let Some(v) = &self.view else { return };
        if v.may(rights::SERVER | rights::ROLES) {
            self.page = Page::Server;
            self.open_server_desk(server_ui::IDENTITY);
        } else {
            self.toast(tr("Tu n'es plus administrateur de ce serveur."), true);
        }
    }

    /// Ouvre les réglages de ce serveur, sans y entrer si je n'y suis pas.
    pub(super) fn settings_of(&mut self, address: String, password: String, name: String) {
        self.close_desks();
        if self.view.as_ref().is_some_and(|v| v.address == address) {
            return self.open_own_desk();
        }
        if let Some(h) = self.hosted_at(&address)
            && !self.hostings[h].active()
        {
            // Arrêté : sa page, pour le démarrer.
            return self.show_hosting(h);
        }
        self.manage(address, password, name);
    }

    /// Entre sur ce serveur, puis ouvre ses réglages : il ne sait pas encore les
    /// montrer autrement.
    pub(super) fn enter_for_settings(
        &mut self,
        ctx: &egui::Context,
        address: String,
        password: String,
    ) {
        self.disconnect();
        self.page = Page::Home;
        self.form_server = address.clone();
        self.form_password = password;
        self.open_settings_after_join = true;
        self.connect(ctx);
        // Il attendait la fin d'un appel : on y est déjà.
        if self.view.as_ref().is_some_and(|v| v.address == address) {
            self.open_settings_after_join = false;
            self.open_own_desk();
        }
    }

    /// Le menu du serveur que je regarde : ce qui se fait sans y être. Vrai si on
    /// veut ses réglages.
    fn glance_menu(&mut self, ui: &mut egui::Ui, address: &str, name: &str) -> bool {
        let mine = self.hosted_at(address).is_some();
        if !mine {
            let fav = self.settings.is_favorite(address);
            let (icon, label) = if fav {
                (icons::STAR, tr("Retirer des favoris"))
            } else {
                (icons::STAR_EMPTY, tr("Ajouter aux favoris"))
            };
            if icons::item(ui, icon, label).clicked() {
                self.settings.set_favorite(address, name, !fav);
                self.settings.save();
                ui.close();
            }
            let label = if address.contains('#') {
                tr("Copier le nom du serveur")
            } else {
                tr("Copier l'adresse d'invitation")
            };
            if icons::item(ui, icons::LINK, label).clicked() {
                ui.ctx().copy_text(address.to_string());
                self.toast(tr("Invitation copiée."), false);
                ui.close();
            }
        }
        let admin = mine || self.settings.admin_of.contains(address);
        let asked = admin && icons::item(ui, icons::SETTINGS, tr("Réglages du serveur")).clicked();
        if asked {
            ui.close();
        }
        asked
    }

    /// Quitte mon serveur pour celui que je regarde, dans ce canal s'il y en a un.
    fn enter_looked(&mut self, ctx: &egui::Context, channel: Option<ChannelId>) {
        let Some(l) = self.looking.take() else { return };
        self.disconnect();
        self.page = Page::Home;
        self.arrive = channel.map(|c| (l.address.clone(), c));
        self.form_server = l.address;
        self.form_password = l.password;
        self.connect(ctx);
    }

    /// Le serveur a tout dit : va dans le canal choisi avant d'y entrer.
    pub(super) fn arrived(&mut self) {
        let Some((address, channel)) = self.arrive.take() else {
            return;
        };
        let here = self.view.as_ref().is_some_and(|v| {
            v.address == address && v.channels.contains_key(&channel) && v.my_channel() != channel
        });
        if here {
            self.apply(Action::Join(channel));
        }
    }

    pub(super) fn ui_glance(&mut self, ctx: &egui::Context) {
        let p = pal();
        let Some(l) = &self.looking else { return };
        let Some(v) = &self.view else { return };
        let (mine, place) = (v.name.clone(), v.channel_name(v.my_channel()));
        let address = l.address.clone();
        let (seen, problem) = match l.state.lock() {
            Ok(s) => (s.seen.clone(), s.problem.clone()),
            Err(_) => (None, None),
        };
        let name = seen.as_ref().map_or(&l.name, |g| &g.name).clone();
        let count = seen.as_ref().map(|g| {
            let n = g.clients.len();
            tf!("{} connecté{}", n, if n > 1 { "s" } else { "" })
        });
        let mut actions: Vec<Action> = Vec::new();
        let mut ask: Ask = None;
        let (mut enter, mut back, mut again, mut desk) = (false, false, false, false);
        let spare = (ctx.screen_rect().width() - 66.0 - 360.0).max(420.0);
        egui::SidePanel::left("tree")
            .resizable(true)
            .default_width(270.0)
            .width_range(220.0..=(spare - 200.0).clamp(220.0, 420.0))
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.panel))
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("glance_head")
                    .show_separator_line(false)
                    .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 10)))
                    .show_inside(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 40.0).max(40.0));
                                emoji::title(ui, &name, 16.0);
                                let sub = count.as_deref().unwrap_or(tr("Coup d'œil"));
                                ui.label(RichText::new(sub).color(p.dim).small());
                            });
                            let side = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(side, |ui| {
                                let tip = tr("Menu du serveur");
                                let r = icons::button_with(ui, icons::MENU, tip, 32.0, None, false);
                                egui::Popup::menu(&r).show(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    enter = icons::item(ui, icons::JOIN, tr("Rejoindre")).clicked();
                                    desk = self.glance_menu(ui, &address, &name);
                                });
                            });
                        });
                    });
                egui::TopBottomPanel::bottom("glance_self")
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::new()
                            .fill(p.rail)
                            .inner_margin(egui::Margin::symmetric(10, 8)),
                    )
                    .show_inside(ui, |ui| self.ui_voice_block(ui, &mut actions));
                let Some(g) = &seen else { return };
                let friends = &self.settings.friends;
                let friend = |who: &str| friends.iter().any(|f| f.identity == who);
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("glance")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                channels(ui, g, None, 0, &friend, &mut ask);
                            });
                    });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.chat))
            .show(ctx, |ui| {
                form::sheet(ui, "coup-d-oeil", 560.0, |ui| {
                    ui.add_space((ui.available_height() * 0.12).clamp(0.0, 90.0));
                    self.server_avatar(ui, &address, &name, 76.0);
                    ui.add_space(6.0);
                    let hint = tf!(
                        "Tu regardes ce serveur sans y être. Ta voix reste sur {} ({}).",
                        mine,
                        place
                    );
                    form::subject(ui, &name, &hint, false);
                    ui.add_space(6.0);
                    if let Some(problem) = &problem {
                        plain::show(ui, problem);
                    } else if seen.is_none() {
                        form::banner(ui, "", tr("On regarde ses canaux…"), "");
                    } else {
                        let text = tf!(
                            "Double-clique sur un canal pour y entrer. C'est seulement là que tu quitteras {}.",
                            mine
                        );
                        emoji::paragraph(ui, &text, 15.0, p.text);
                    }
                    form::ending(ui, |ui| {
                        enter |= Btn::main(tr("Rejoindre")).show(ui);
                        back = Btn::plain(tr("Revenir au lobby")).show(ui);
                        again = problem.is_some() && Btn::quiet(tr("Réessayer")).show(ui);
                    });
                });
            });
        for a in actions {
            self.apply_ctx(ctx, a);
        }
        if desk {
            // On le regarde encore en refermant ses réglages.
            if let Some(l) = &self.looking {
                let (address, password) = (l.address.clone(), l.password.clone());
                self.settings_of(address, password, name);
            }
        } else if enter || ask.is_some() {
            self.enter_looked(ctx, ask);
        } else if back {
            self.page = Page::Server;
        } else if again && let Some(l) = self.looking.take() {
            self.look_at(ctx, l.address, l.password, l.name);
        }
    }
}

fn channels(
    ui: &mut egui::Ui,
    g: &Glance,
    parent: Option<ChannelId>,
    depth: usize,
    friend: &dyn Fn(&str) -> bool,
    ask: &mut Ask,
) {
    if depth > 12 {
        return;
    }
    let mut children: Vec<_> = g.channels.iter().filter(|c| c.parent == parent).collect();
    children.sort_by_key(|c| (c.position, c.id));
    for ch in children {
        let indent = depth as f32 * 14.0;
        channel(ui, g, ch, indent, ask);
        let mut here: Vec<_> = g.clients.iter().filter(|c| c.channel == ch.id).collect();
        here.sort_by_key(|c| c.nickname.to_lowercase());
        for c in here {
            person(ui, g, c, indent, friend(&c.identity));
        }
        channels(ui, g, Some(ch.id), depth + 1, friend, ask);
    }
}

fn channel(ui: &mut egui::Ui, g: &Glance, ch: &ChannelInfo, indent: f32, ask: &mut Ask) {
    let p = pal();
    let text_only = g.text_only.contains(&ch.id);
    let shut = g.shut.contains(&ch.id);
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), ROW));
    let id = egui::Id::new(("coup-d-oeil-canal", ch.id));
    let r = ui.interact(rect, id, egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, !shut, &ch.name));
    let row = rect.with_min_x(rect.left() + indent);
    let hot = motion::hover(ui, &r);
    if hot > 0.0 {
        let fill = theme::mix(p.panel, p.raised, 0.6 * hot);
        ui.painter().rect_filled(row, 12.0, fill);
    }
    let y = row.center().y;
    let ink = if r.hovered() && !shut { p.text } else { p.dim };
    let icon = if text_only { icons::TAG } else { icons::VOLUME };
    let at = egui::pos2(row.left() + 29.0, y);
    icons::paint(ui.painter(), icon, at, 18.0, ink);
    let mut right = row.right() - 10.0;
    if let Some(max) = ch.max_clients.filter(|_| !text_only) {
        let n = g.clients.iter().filter(|c| c.channel == ch.id).count();
        let end = egui::Align2::RIGHT_CENTER;
        let font = FontId::proportional(13.0);
        let text = format!("{n}/{max}");
        let r = (ui.painter()).text(egui::pos2(right, y), end, text, font, p.dim);
        right = r.left() - 6.0;
    }
    let mut mark = |icon, tint| {
        icons::paint(ui.painter(), icon, egui::pos2(right - 7.0, y), 15.0, tint);
        right -= 19.0;
    };
    if shut {
        mark(icons::LOCKED, p.red);
    } else if ch.has_password {
        mark(icons::LOCK, p.dim);
    }
    // Au survol : entrer, sans double clic.
    let over = !shut && ui.rect_contains_pointer(row);
    let button = over.then(|| {
        let at = egui::pos2(right - 9.0, y);
        let area = egui::Rect::from_center_size(at, egui::Vec2::splat(24.0));
        let b = ui.interact(area, id.with("entrer"), egui::Sense::click());
        let tint = if b.hovered() { p.strong } else { p.text };
        icons::paint(ui.painter(), icons::JOIN, at, 17.0, tint);
        right -= 26.0;
        b.on_hover_text(tr("Entrer dans le canal"))
    });
    let left = row.left() + 45.0;
    let font = FontId::proportional(14.5);
    emoji::paint_line(ui, egui::pos2(left, y), &ch.name, font, ink, right - left);
    let mut hint = ch.topic.clone();
    if !hint.is_empty() {
        hint.push('\n');
    }
    hint.push_str(if shut {
        tr("Tu ne peux pas entrer dans ce canal")
    } else if text_only {
        tr("Canal textuel : double-clique pour rejoindre le serveur et le lire")
    } else {
        tr("Double-clique pour y entrer et quitter ton serveur actuel")
    });
    let r = emoji::tip(r, hint);
    let on_button = button.as_ref().is_some_and(|b| b.contains_pointer());
    let twice = !on_button && tree::pressed_twice(ui, &r, "coup-d-oeil-appuye", ch.id);
    if !shut && (twice || button.is_some_and(|b| b.clicked())) {
        *ask = Some(ch.id);
    }
}

fn person(ui: &mut egui::Ui, g: &Glance, c: &ClientInfo, indent: f32, friend: bool) {
    let p = pal();
    let size = egui::vec2(ui.available_width(), ROW);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let row = rect.with_min_x(rect.left() + indent + 16.0);
    let y = row.center().y;
    let look = g.looks.iter().find(|l| l.identity == c.identity);
    let shape = g.shapes.iter().find(|(who, _)| *who == c.identity);
    let face = Face {
        look,
        key: &c.identity,
        shape: shape.map_or(0, |(_, s)| *s),
        skin: &[],
    };
    let center = egui::pos2(row.left() + 18.0, y);
    look::paint_badge(ui, center, 13.0, &c.nickname, face);
    let mut right = row.right() - 9.0;
    for (on, icon, tint) in [
        (c.deafened, icons::HEADSET_OFF, p.red),
        (c.muted, icons::MIC_OFF, p.red),
        (friend, icons::HEART, p.red),
        (c.sharing, icons::SCREEN, p.accent),
    ] {
        if on {
            icons::paint(ui.painter(), icon, egui::pos2(right - 8.0, y), 16.0, tint);
            right -= 20.0;
        }
    }
    let ink = look.and_then(|l| l.name).map_or(p.text, look::rgb);
    let left = row.left() + 38.0;
    let font = if friend {
        bold(14.0)
    } else {
        FontId::proportional(14.0)
    };
    emoji::paint_line(
        ui,
        egui::pos2(left, y),
        &c.nickname,
        font,
        ink,
        right - left,
    );
}

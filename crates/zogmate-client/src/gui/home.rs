//! L'accueil : revenir au dernier serveur en un clic, ses serveurs, et les deux
//! chemins pour en trouver un autre.

use super::form::{self, Btn};
use super::i18n::{self, tr};
use super::theme::{self, pal};
use super::welcome::{Check, Checked, Welcome};
use super::{App, Dialog, Page, emoji, icons, plain};
use eframe::egui::{self, RichText};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zogmate_client::net;

/// Quels serveurs répondent : demandé en arrivant sur l'accueil, puis de temps
/// en temps tant qu'on y reste.
#[derive(Default)]
pub(super) struct Presence(HashMap<String, (Instant, Check, Option<bool>)>);

const AGAIN: Duration = Duration::from_secs(60);
/// On n'interroge pas toute une collection de serveurs.
const ASKED: usize = 12;

impl Presence {
    /// `None` tant qu'on ne sait pas.
    fn of(&mut self, address: &str, ctx: &egui::Context) -> Option<bool> {
        if !self.0.contains_key(address) && self.0.len() >= ASKED {
            return None;
        }
        let (at, check, known) = self
            .0
            .entry(address.to_string())
            .or_insert_with(|| (Instant::now(), Check::start(address, ctx), None));
        match check.state() {
            Checked::Online => *known = Some(true),
            Checked::Failed(_) => *known = Some(false),
            _ => return *known,
        }
        if at.elapsed() > AGAIN {
            (*at, *check) = (Instant::now(), Check::start(address, ctx));
        }
        *known
    }
}

/// Ce qu'on a demandé sur la carte d'un serveur.
#[derive(Clone, Copy)]
enum Ask {
    Join(usize),
    /// Sa carte : le regarder si je suis déjà quelque part, le rejoindre sinon.
    Open(usize),
    Edit(usize),
    Favorite(usize),
    Forget(usize),
}

impl App {
    pub(super) fn ui_home(&mut self, ctx: &egui::Context) {
        let p = pal();
        let current = self.view.as_ref().map(|v| v.address.clone());
        let mut ask = None;
        let (mut paste, mut host, mut again, mut trust, mut stop) =
            (false, false, false, false, false);
        let mut trial = false;
        // Mes serveurs hébergés ici ont leur propre carte.
        let ours = |a: &str| self.hosted_at(a).is_some();
        let servers: Vec<usize> = (0..self.settings.servers.len())
            .filter(|i| !ours(&self.settings.servers[*i].address))
            .collect();
        let last = match &current {
            Some(here) => self
                .settings
                .servers
                .iter()
                .position(|b| b.address == *here),
            None => self
                .settings
                .servers
                .iter()
                .position(|b| b.address == self.settings.last_server),
        };
        let seen: HashMap<usize, Option<bool>> = servers
            .iter()
            .chain(last.iter())
            .map(|&i| {
                let address = self.settings.servers[i].address.clone();
                // Un serveur jamais créé n'est pas celui qui répond à cette adresse.
                let mine = self
                    .hosted_at(&address)
                    .filter(|&h| !self.hostings[h].is_draft());
                let on = match mine {
                    Some(h) => Some(self.hostings[h].running().is_some()),
                    None => self.presence.of(&address, ctx),
                };
                (i, on)
            })
            .collect();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.chat))
            .show(ctx, |ui| {
                form::sheet(ui, "accueil", 760.0, |ui| {
                    if self.connecting {
                        let text = tr("Connexion…");
                        stop = form::banner(ui, "", text, tr("Annuler"));
                        ui.add_space(12.0);
                    } else if let Some(err) = &self.connect_error {
                        egui::Frame::new()
                            .fill(theme::danger_soft())
                            .corner_radius(16)
                            .inner_margin(egui::Margin::symmetric(18, 14))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                plain::show(ui, err);
                                let changed = i18n::td(net::IDENTITY_CHANGED);
                                form::ending(ui, |ui| {
                                    if err.text.contains(changed.as_str()) {
                                        let label = tr("Faire confiance à la nouvelle identité");
                                        let r = Btn::plain(label).ui(ui).on_hover_text(tr(
                                            "Uniquement si tu sais que le serveur a été réinstallé",
                                        ));
                                        trust = r.clicked();
                                    }
                                    again = Btn::plain(tr("Réessayer")).show(ui);
                                });
                            });
                        ui.add_space(12.0);
                    }
                    let nothing = servers.is_empty() && last.is_none();
                    if nothing && self.hostings.iter().all(|h| h.is_draft()) {
                        self.ui_home_empty(ui, &mut paste, &mut host, &mut trial);
                        return;
                    }
                    if let Some(i) = last {
                        let on = seen.get(&i).copied().flatten();
                        self.ui_last(ui, i, current.is_some(), on, &mut ask);
                        ui.add_space(20.0);
                    }
                    let rest: Vec<usize> = servers
                        .iter()
                        .copied()
                        .filter(|i| Some(*i) != last)
                        .collect();
                    if !rest.is_empty() {
                        ui.label(theme::title(tr("Tes serveurs")));
                        ui.add_space(2.0);
                    }
                    let gap = 14.0;
                    let width = (ui.available_width() - gap) / 2.0;
                    // Les favoris d'abord, dans l'ordre de la barre de gauche.
                    let (stars, others): (Vec<_>, Vec<_>) = rest
                        .into_iter()
                        .partition(|i| self.settings.servers[*i].favorite);
                    let order: Vec<usize> = stars.into_iter().chain(others).collect();
                    for pair in order.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for &i in pair {
                                let on = seen.get(&i).copied().flatten();
                                self.ui_server_card(ui, i, width, on, &mut ask);
                            }
                        });
                        ui.add_space(gap - 8.0);
                    }
                    ui.add_space(18.0);
                    ui.columns(2, |c| {
                        paste = form::choice(
                            &mut c[0],
                            icons::PERSON_ADD,
                            tr("Rejoindre un serveur"),
                            tr("Colle l'adresse du serveur."),
                            None,
                        );
                        let lit = self.hostings.iter().any(|h| h.running().is_some());
                        let hint = if lit {
                            tr("Allumé. Vois qui y est.")
                        } else {
                            tr("Éteint. Allume-le pour ta bande.")
                        };
                        let fresh = self.hostings.iter().all(|h| h.is_draft());
                        let (title, hint) = if fresh {
                            (tr("Je crée mon serveur"), tr("Il tourne sur ton PC."))
                        } else {
                            (tr("Mon serveur"), hint)
                        };
                        host = form::choice(&mut c[1], icons::FIRE, title, hint, None);
                    });
                });
            });
        match ask {
            Some(Ask::Open(i)) if self.stays() => {
                let b = self.settings.servers[i].clone();
                let name = title_of(&b).to_string();
                self.look_at(ctx, b.address, b.password.unwrap_or_default(), name);
            }
            Some(Ask::Join(i) | Ask::Open(i)) => {
                let b = self.settings.servers[i].clone();
                if current.as_ref() == Some(&b.address) {
                    self.page = Page::Server;
                } else {
                    self.form_server = b.address;
                    self.form_password = b.password.unwrap_or_default();
                    again = true;
                }
            }
            Some(Ask::Edit(i)) => {
                let b = &self.settings.servers[i];
                self.dialog = Dialog::EditFavorite {
                    original: Some(b.address.clone()),
                    name: b.name.clone(),
                    address: b.address.clone(),
                    password: b.password.clone().unwrap_or_default(),
                };
            }
            Some(Ask::Favorite(i)) => {
                let b = self.settings.servers[i].clone();
                self.settings.set_favorite(&b.address, &b.name, !b.favorite);
                self.settings.save();
            }
            Some(Ask::Forget(i)) => {
                self.settings.servers.remove(i);
                self.settings.save();
            }
            None => {}
        }
        if stop {
            self.disconnect();
        }
        if trust {
            net::forget_server(&net::config_dir(), &self.form_server);
            again = true;
        }
        if again && !self.connecting {
            self.connect(ctx);
        }
        if paste {
            self.form_server.clear();
            self.form_password.clear();
            self.connect_error = None;
            self.welcome = Some(Welcome::paste());
        }
        if host {
            if self.hostings.iter().all(|h| h.is_draft()) {
                self.welcome = Some(Welcome::host());
            } else {
                self.page = Page::Host;
            }
        }
        if trial {
            self.start_trial();
        }
    }

    /// Aucun serveur encore : les deux chemins prennent toute la place.
    fn ui_home_empty(
        &self,
        ui: &mut egui::Ui,
        paste: &mut bool,
        host: &mut bool,
        trial: &mut bool,
    ) {
        ui.add_space((ui.available_height() * 0.16).clamp(0.0, 120.0));
        let nick = self.settings.nickname.trim();
        let title = tf!("Bienvenue, {}", nick);
        form::subject(ui, &title, tr("Par où commencer ?"), false);
        ui.add_space(12.0);
        *paste = form::choice(
            ui,
            icons::PERSON_ADD,
            tr("Rejoindre un serveur"),
            tr("Colle l'adresse du serveur."),
            None,
        );
        ui.add_space(4.0);
        *host = form::choice(
            ui,
            icons::FIRE,
            tr("Je crée mon serveur"),
            tr("Il tourne sur ton PC, tant que Zogmate est ouvert."),
            None,
        );
        form::ending(ui, |ui| {
            *trial = Btn::quiet(tr("Essayer le lobby")).show(ui);
        });
    }

    /// Le dernier serveur, en grand.
    fn ui_last(
        &self,
        ui: &mut egui::Ui,
        i: usize,
        here: bool,
        on: Option<bool>,
        ask: &mut Option<Ask>,
    ) {
        let b = &self.settings.servers[i];
        let name = title_of(b);
        egui::Frame::new()
            .fill(theme::SCENE)
            .corner_radius(24)
            .inner_margin(24)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    self.server_avatar(ui, &b.address, name, 76.0);
                    let sub = match (&self.view, here) {
                        (Some(v), true) => {
                            let friends: Vec<&str> = v
                                .clients
                                .values()
                                .filter(|c| {
                                    let known = &self.settings.friends;
                                    known.iter().any(|f| f.identity == c.identity)
                                })
                                .map(|c| c.nickname.as_str())
                                .take(2)
                                .collect();
                            let n = v.clients.len();
                            if n == 1 {
                                tr("Toi seulement").to_string()
                            } else if friends.is_empty() {
                                tf!("{} personnes", n)
                            } else {
                                tf!("{} personnes, dont {}", n, friends.join(", "))
                            }
                        }
                        _ => status(on).to_string(),
                    };
                    let end = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(end, |ui| {
                        let label = if here {
                            tr("Retourner")
                        } else {
                            tr("Rejoindre")
                        };
                        let free = here || !self.connecting;
                        if Btn::main(label).big().enabled(free).show(ui) {
                            *ask = Some(Ask::Join(i));
                        }
                        let room = ui.available_width();
                        let size = egui::vec2(room, 60.0);
                        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
                        let white = egui::Color32::WHITE;
                        let at = rect.left_center();
                        let font = theme::title_font(26.0);
                        emoji::paint_line(ui, at - egui::vec2(0.0, 13.0), name, font, white, room);
                        let font = egui::FontId::proportional(15.0);
                        let down = at + egui::vec2(0.0, 16.0);
                        emoji::paint_line(ui, down, &sub, font, theme::ON_SCENE, room);
                        r.context_menu(|ui| self.card_menu(ui, i, ask));
                    });
                });
            });
    }

    fn ui_server_card(
        &self,
        ui: &mut egui::Ui,
        i: usize,
        width: f32,
        on: Option<bool>,
        ask: &mut Option<Ask>,
    ) {
        let p = pal();
        let b = &self.settings.servers[i];
        let name = title_of(b);
        let size = egui::vec2(width, 84.0);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
        let fill = if r.hovered() { p.raised } else { p.panel };
        ui.painter().rect_filled(rect, 22.0, fill);
        let inside = rect.shrink2(egui::vec2(16.0, 14.0));
        let builder = egui::UiBuilder::new()
            .max_rect(inside)
            .layout(egui::Layout::left_to_right(egui::Align::Center));
        let mut line = ui.new_child(builder);
        line.spacing_mut().item_spacing.x = 14.0;
        self.server_avatar(&mut line, &b.address, name, 56.0);
        let left = inside.left() + 70.0;
        let room = inside.right() - left - 30.0;
        let y = rect.center().y;
        let ink = if on == Some(false) { p.dim } else { p.strong };
        let font = theme::title_font(16.0);
        emoji::paint_line(ui, egui::pos2(left, y - 11.0), name, font, ink, room);
        let font = egui::FontId::proportional(14.0);
        emoji::paint_line(
            ui,
            egui::pos2(left, y + 12.0),
            status(on),
            font,
            p.dim,
            room,
        );
        let star = egui::Rect::from_center_size(
            egui::pos2(inside.right() - 10.0, y),
            egui::Vec2::splat(36.0),
        );
        if b.favorite || r.hovered() || ui.rect_contains_pointer(star) {
            let id = ui.id().with(("etoile", i));
            let s = ui.interact(star, id, egui::Sense::click());
            let (icon, tip, ink) = if b.favorite {
                (icons::STAR, tr("Retirer des favoris"), p.gold)
            } else {
                (icons::STAR_EMPTY, tr("Ajouter aux favoris"), p.dim)
            };
            icons::paint(ui.painter(), icon, star.center(), 20.0, ink);
            if s.on_hover_text(tip).clicked() {
                *ask = Some(Ask::Favorite(i));
                return;
            }
        }
        if r.clicked() && !self.connecting {
            *ask = Some(Ask::Open(i));
        }
        r.context_menu(|ui| self.card_menu(ui, i, ask));
    }

    fn card_menu(&self, ui: &mut egui::Ui, i: usize, ask: &mut Option<Ask>) {
        let favorite = self.settings.servers[i].favorite;
        let mut entry = |ui: &mut egui::Ui, icon, label, what| {
            if icons::item(ui, icon, label).clicked() {
                *ask = Some(what);
                ui.close();
            }
        };
        entry(ui, icons::JOIN, tr("Rejoindre"), Ask::Join(i));
        entry(ui, icons::EDIT, tr("Modifier"), Ask::Edit(i));
        let (icon, label) = if favorite {
            (icons::STAR, tr("Retirer des favoris"))
        } else {
            (icons::STAR_EMPTY, tr("Ajouter aux favoris"))
        };
        entry(ui, icon, label, Ask::Favorite(i));
        entry(ui, icons::CLOSE, tr("Oublier ce serveur"), Ask::Forget(i));
    }
}

fn title_of(b: &super::settings::Bookmark) -> &str {
    if !b.name.is_empty() {
        return &b.name;
    }
    b.address.split('#').next().unwrap_or(&b.address)
}

fn status(on: Option<bool>) -> &'static str {
    match on {
        Some(true) => tr("Allumé"),
        Some(false) => tr("Éteint"),
        None => tr("On regarde s'il est allumé…"),
    }
}

/// Une phrase discrète, au milieu d'une colonne vide.
pub(super) fn nothing(ui: &mut egui::Ui, title: &str, hint: &str) {
    let p = pal();
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        super::look::greeter(ui, 64.0, super::flame::Mood::Calm);
        ui.label(theme::bold(title, 15.0));
        let hint = RichText::new(hint).color(p.dim).size(14.0);
        ui.add(egui::Label::new(hint).wrap());
    });
}

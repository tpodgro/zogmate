//! Le centre de notifications : la cloche de la bande de gauche garde ce que les
//! bulles ont annoncé, pour retrouver ce à côté de quoi on est passé. Rien n'est
//! écrit sur le disque : la liste repart de zéro avec Zogmate. `web/bell.js` fait
//! la même chose dans le navigateur.

use super::alerts::{self, Alert, Go, Key};
use super::form::Btn;
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, ChatTab, Page, ServerView, blaze, emoji, fmt_time, icons, motion, pace};
use eframe::egui::{self, Color32};
use std::time::{Duration, Instant};
use zogmate_client::sounds::Sound;

/// Au-delà, les plus anciennes s'en vont.
const MOST: usize = 100;
const WIDE: f32 = 350.0;
/// La taille des mèches : courtes, pour que le rond reste un rond.
const WARM: f32 = 0.65;
const YELLOW: Color32 = Color32::from_rgb(0xff, 0xe6, 0x80);
/// Elle se balance pendant tant de secondes, et recommence après tant d'autres.
const RINGS: f32 = 1.1;
const AGAIN: f32 = 6.0;

/// Un serveur : son adresse et son nom.
type Place = (String, String);

struct Note {
    /// L'évènement ; rien pour un simple message, ou une fois parti du serveur.
    key: Option<Key>,
    icon: &'static str,
    error: bool,
    text: String,
    go: Option<Go>,
    place: Option<Place>,
    /// Quand, en secondes depuis 1970.
    at: u64,
    /// Combien de fois de suite.
    times: u32,
    seen: bool,
    /// Pas encore vue quand la liste s'est ouverte : elle y reste marquée.
    fresh: bool,
    /// Les Sparks gagnés, réunis tant que je ne les ai pas vus.
    gains: Vec<(u32, String)>,
}

impl Note {
    fn new(icon: &'static str, text: String) -> Self {
        Note {
            key: None,
            icon,
            error: false,
            text,
            go: None,
            place: None,
            at: chrono::Utc::now().timestamp().max(0) as u64,
            times: 1,
            seen: false,
            fresh: false,
            gains: Vec::new(),
        }
    }

    fn at_place(&self, address: Option<&str>) -> bool {
        self.place.as_ref().map(|p| p.0.as_str()) == address
    }

    /// Où elle mène encore, d'ici. Ce qui est sur un autre serveur ne s'ouvre pas.
    fn way(&self, address: Option<&str>) -> Option<&Go> {
        let here = self.at_place(address);
        self.go.as_ref().filter(|go| here || !go.is_here())
    }

    /// La même chose s'est-elle déjà produite ? Une seule ligne suffit alors.
    fn repeats(&self, old: &Note) -> bool {
        let Some(key) = self.key.filter(|k| old.key == Some(*k)) else {
            return self.key.is_none() && old.key.is_none() && self.text == old.text;
        };
        // Sans numéro, seul le texte dit de qui il s'agit.
        let same = key.1 != 0 || about_game(key.0) || self.text == old.text;
        same && self.place == old.place
    }
}

fn about_game(sound: Sound) -> bool {
    use Sound::*;
    matches!(sound, GameNew | GameTurn | GameDraw | GameFound | GameOver)
}

#[derive(Default)]
pub(super) struct Bell {
    /// La plus récente d'abord.
    notes: Vec<Note>,
    open: bool,
    /// Quand elle a sonné, et pour combien de nouveautés.
    rung: (Option<Instant>, usize),
}

impl Bell {
    fn add(&mut self, mut n: Note) {
        if let Some(at) = self.notes.iter().position(|old| n.repeats(old)) {
            let old = self.notes.remove(at);
            if !old.seen {
                n.times = old.times + 1;
                n.seen = false;
            }
        }
        if self.open {
            n.fresh = !n.seen;
            n.seen = true;
        }
        self.notes.insert(0, n);
        self.notes.truncate(MOST);
    }

    fn add_gains(&mut self, new: &[(u32, String)], seen: bool) {
        let waiting = |n: &Note| !n.gains.is_empty() && !n.seen;
        let old = self.notes.iter().position(waiting);
        let mut gains = old.map_or(Vec::new(), |i| self.notes.remove(i).gains);
        for (n, why) in new {
            match gains.iter_mut().find(|(_, w)| w == why) {
                Some((total, _)) => *total += n,
                None => gains.push((*n, why.clone())),
            }
        }
        let total: u32 = gains.iter().map(|g| g.0).sum();
        let why: Vec<_> = gains.iter().map(|g| g.1.as_str()).collect();
        let mut n = Note::new(icons::BOLT, tf!("+{} Sparks : {}", total, why.join(", ")));
        n.go = Some(Go::Sparks);
        n.gains = gains;
        n.seen = seen && old.is_none();
        self.add(n);
    }

    fn unseen(&self) -> usize {
        self.notes.iter().filter(|n| !n.seen).count()
    }

    fn see(&mut self, which: impl Fn(&Note) -> bool) {
        for n in self.notes.iter_mut().filter(|n| !n.seen && which(n)) {
            n.seen = true;
        }
    }

    /// La liste s'ouvre ou se ferme : tout ce qu'elle montre est vu.
    fn show(&mut self, open: bool) {
        if open != self.open {
            for n in &mut self.notes {
                n.fresh = open && !n.seen;
                n.seen |= open;
            }
        }
        self.open = open;
    }

    /// Ce que ces alertes annonçaient sur ce serveur n'est plus vrai.
    pub(super) fn drop_stale(&mut self, address: Option<&str>, stale: impl Fn(Key) -> bool) {
        self.notes
            .retain(|n| !(n.at_place(address) && n.key.is_some_and(&stale)));
    }

    /// Ce message est effacé : son texte ne reste pas ici non plus.
    pub(super) fn drop_message(&mut self, address: Option<&str>, id: u64) {
        let about = |n: &Note| matches!(n.go, Some(Go::Talk(_, m)) if m == id && id != 0);
        self.notes.retain(|n| !(n.at_place(address) && about(n)));
    }

    /// Je quitte ce serveur : les numéros des gens et des parties y changent. Un
    /// message dans un canal garde le sien, et se retrouve en revenant. Un message
    /// éphémère, dont je ne saurai plus la fin, s'en va tout de suite.
    pub(super) fn leave(&mut self, v: &ServerView) {
        let here = |n: &Note| n.at_place(Some(&v.address));
        self.notes.retain(|n| {
            !(here(n) && matches!(n.go, Some(Go::Talk(_, id)) if v.passing(id))
                || here(n) && n.key.is_some_and(|k| about_game(k.0)))
        });
        for n in self.notes.iter_mut().filter(|n| here(n)) {
            n.key = None;
            let lasts = matches!(n.go, Some(Go::Talk(ChatTab::Channel(_) | ChatTab::Server, id)) if id != 0);
            n.go.take_if(|go| go.is_here() && !lasts);
        }
    }
}

/// Le nombre de nouveautés, dans une étincelle : un rond jaune à la pointe levée, et un
/// chiffre penché.
fn spark(ui: &egui::Ui, center: egui::Pos2, text: &str) {
    let painted = motion::painted(ui);
    let drop = |radius: f32, color: Color32| {
        let round = egui::CornerRadius {
            ne: 2,
            ..egui::CornerRadius::same(radius as u8)
        };
        let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(2.0 * radius));
        ui.painter().rect_filled(rect, round, color);
    };
    drop(11.0, pal().rail);
    drop(9.0, YELLOW);
    let size = if text.len() > 1 { 10.5 } else { 13.0 };
    let font = egui::FontId::new(size, egui::FontFamily::Name("bold".into()));
    let galley = ui.painter().layout_no_wrap(text.into(), font, theme::INK);
    let (angle, half) = (-0.16, galley.size() / 2.0);
    let at = center - egui::emath::Rot2::from_angle(angle) * half;
    ui.painter()
        .add(egui::epaint::TextShape::new(at, galley, theme::INK).with_angle(angle));
    let id = ui.id().with("etincelle");
    painted.scale(ui, center, motion::badge(ui.ctx(), id, text));
}

impl App {
    fn note(&mut self, mut n: Note) {
        // Pendant l'entraînement, tout le monde est inventé.
        if self.trial.is_some() {
            return;
        }
        let v = self.view.as_ref();
        n.place = v.map(|v| (v.address.clone(), v.name.clone()));
        self.bell.add(n);
    }

    /// Garde une alerte, même si sa bulle est coupée quand elle s'adresse à moi.
    pub(super) fn note_alert(&mut self, a: &Alert) {
        let sound = a.key.0;
        let to_me = alerts::by_default(sound) == Some(true);
        // Un appel qui sonne n'est pas encore manqué.
        if sound == Sound::Ring || !to_me && !self.settings.alert(sound) {
            return;
        }
        let mut n = Note::new(alerts::icon(sound), a.text.clone());
        n.key = Some(a.key);
        n.go = a.go.clone();
        // Ce qui est fréquent n'allume la cloche que si je n'étais pas là.
        n.seen = !to_me && self.focused;
        self.note(n);
    }

    /// Garde un simple message : une erreur, ou ce qui s'est dit en mon absence.
    pub(super) fn note_toast(&mut self, text: &str, error: bool, go: Option<Go>) {
        if !error && (self.focused || go.is_none()) {
            return;
        }
        let mut n = Note::new(icons::INFO, text.to_string());
        (n.error, n.go, n.seen) = (error, go, self.focused);
        self.note(n);
    }

    pub(super) fn note_gains(&mut self, new: &[(u32, String)]) {
        if self.trial.is_none() {
            self.bell.add_gains(new, self.focused);
        }
    }

    /// Une bulle cliquée ou jetée est vue.
    pub(super) fn see_note(&mut self, text: &str) {
        self.bell.see(|n| n.text == text);
    }

    /// Ce que je lis en ce moment n'a plus à être signalé.
    fn see_what_is_open(&mut self) {
        if !self.focused || self.bell.unseen() == 0 {
            return;
        }
        let desk = self.settings_open || self.desk.is_some() || self.room.is_some();
        let friends = self.page == Page::Home && !desk;
        let v = self.view.as_ref().filter(|_| self.chat.on_screen);
        let reading = v.map(|v| (v.address.as_str(), v.tab));
        self.bell.see(|n| match &n.go {
            Some(Go::Friends) => friends,
            Some(Go::Talk(tab, _)) => {
                reading.is_some_and(|(at, open)| open == *tab && n.at_place(Some(at)))
            }
            _ => false,
        });
    }

    /// La cloche sonne quand quelque chose arrive, puis de temps en temps tant que je
    /// ne l'ai pas ouverte.
    fn swing(&mut self, ctx: &egui::Context, unseen: usize) -> f32 {
        let more = unseen > std::mem::replace(&mut self.bell.rung.1, unseen);
        if more {
            self.bell.rung.0 = Some(Instant::now());
        }
        let Some(at) = self.bell.rung.0.filter(|_| unseen > 0) else {
            return 0.0;
        };
        let since = at.elapsed().as_secs_f32();
        // Derrière une autre fenêtre, un jeu peut-être : une seule fois suffit.
        if motion::calm() || !self.focused && since > RINGS {
            return 0.0;
        }
        let t = since % AGAIN;
        if t < RINGS {
            pace::animate(ctx, pace::LIVELY);
            return motion::shake(Some(t / RINGS), 0.42);
        }
        ctx.request_repaint_after(Duration::from_secs_f32(AGAIN - t));
        0.0
    }

    /// La cloche, dans la bande de gauche. Rend ce qu'on y a choisi.
    pub(super) fn ui_bell(&mut self, ui: &mut egui::Ui) -> Option<Go> {
        let p = pal();
        self.see_what_is_open();
        let (rect, r) = ui.allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click());
        let lit = self.bell.open || r.hovered();
        let unseen = self.bell.unseen();
        // Un rond gris au repos. Du nouveau : il devient orange, trois petites
        // mèches lui poussent, et la clochette est jaune.
        let (fill, ink) = match (unseen > 0, lit) {
            (true, false) => (theme::ORANGE, YELLOW),
            (true, true) => (theme::mix(theme::ORANGE, Color32::WHITE, 0.16), YELLOW),
            (false, true) => (theme::mix(p.hover, p.strong, 0.10), p.strong),
            (false, false) => (p.raised, p.dim),
        };
        let angle = self.swing(ui.ctx(), unseen);
        let k = motion::toward(ui.ctx(), r.id.with("feu"), unseen > 0, motion::KINDLE);
        let k = if unseen > 0 { motion::bounce(k) } else { k };
        // Les mèches dansent tant qu'il y a du nouveau et que je suis là pour les voir.
        let turn = (unseen > 0 && self.focused && !motion::calm()).then(|| {
            // Une si petite flamme se contente de 30 images par seconde.
            pace::animate(ui.ctx(), Duration::from_millis(33));
            (ui.input(|i| i.time) % f64::from(blaze::TURN)) as f32 / blaze::TURN
        });
        let painter = ui.painter();
        blaze::licks(
            painter,
            (rect.center(), 22.0),
            (WARM * k, -0.5 * angle),
            turn,
            fill,
        );
        icons::paint_swung(painter, icons::BELL, rect.center(), 23.0, ink, angle);
        if unseen > 0 {
            let at = rect.center() + egui::vec2(16.0, 16.0);
            spark(ui, at, &unseen.min(99).to_string());
        }
        let name = tr("Notifications");
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
        let r = if self.bell.open {
            r
        } else {
            r.on_hover_text(name)
        };

        let mut chosen = None;
        let address = self.view.as_ref().map(|v| v.address.clone());
        let high = (ui.ctx().screen_rect().height() - 150.0).clamp(120.0, 460.0);
        let shown = egui::Popup::menu(&r)
            .id(egui::Id::new("notifications"))
            .align(egui::RectAlign::RIGHT_END)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(WIDE);
                // Dessinée avant d'être marquée vue : la première image sait déjà
                // ce qui est nouveau.
                self.bell.show(true);
                chosen = self.bell.list(ui, address.as_deref(), high);
                if chosen.is_some() {
                    ui.close();
                }
            });
        if shown.is_none() {
            self.bell.show(false);
        }
        chosen
    }
}

impl Bell {
    fn list(&mut self, ui: &mut egui::Ui, address: Option<&str>, high: f32) -> Option<Go> {
        let p = pal();
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.set_min_height(34.0);
            ui.add_space(8.0);
            ui.label(theme::bold(tr("Notifications"), 16.0).color(p.strong));
            if !self.notes.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clear = Btn::quiet(tr("Vider la liste")).small().show(ui);
                });
            }
        });
        ui.add_space(4.0);
        if clear {
            self.notes.clear();
        }
        if self.notes.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(22.0);
                ui.label(icons::text_sized(icons::BELL, "", 34.0, Some(p.dim)));
                ui.add_space(6.0);
                ui.label(theme::bold(tr("Rien de neuf"), 15.0).color(p.strong));
                let hint = tr("Ce que tu manques t'attend ici.");
                ui.label(egui::RichText::new(hint).size(13.5).color(p.dim));
                ui.add_space(24.0);
            });
            return None;
        }
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .max_height(high)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for n in &self.notes {
                    if n.row(ui, address) {
                        chosen = n.way(address).cloned();
                    }
                }
            });
        chosen
    }
}

impl Note {
    /// Une ligne de la liste. Vrai si on clique dessus et qu'elle mène quelque part.
    fn row(&self, ui: &mut egui::Ui, address: Option<&str>) -> bool {
        let p = pal();
        let leads = self.way(address).is_some();
        let wide = ui.available_width();
        let ink = if self.fresh { p.strong } else { p.text };
        let font = egui::FontId::proportional(14.5);
        let text = emoji::layout(ui, &self.text, font, ink, wide - 82.0);
        let mut when = fmt_time(self.at);
        if let Some((at, name)) = &self.place
            && !at.starts_with("appel:")
        {
            when = format!("{when} · {name}");
        }
        if self.times > 1 {
            when = format!("{when} · ×{}", self.times);
        }
        let tall = text.galley.size().y;
        let sense = if leads {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(egui::vec2(wide, tall + 36.0), sense);
        if !ui.is_rect_visible(rect) {
            return r.clicked();
        }
        if leads && r.hovered() {
            ui.painter().rect_filled(rect, 12, p.hover);
        }
        let icon = rect.left_top() + egui::vec2(26.0, 27.0);
        ui.painter().circle_filled(icon, 17.0, p.raised);
        let tint = match (self.error, self.fresh) {
            (true, _) => p.red,
            (_, true) => p.accent,
            _ => p.dim,
        };
        icons::paint(ui.painter(), self.icon, icon, 18.0, tint);
        let at = rect.left_top() + egui::vec2(54.0, 8.0);
        ui.painter().galley(at, text.galley.clone(), ink);
        text.paint(ui, at);
        let under = egui::pos2(at.x, at.y + tall + 11.0);
        let small = egui::FontId::proportional(12.5);
        emoji::paint_line(ui, under, &when, small, p.dim, wide - 82.0);
        if self.fresh {
            let dot = egui::pos2(rect.right() - 14.0, rect.center().y);
            ui.painter().circle_filled(dot, 4.0, p.accent);
        }
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, leads, &self.text));
        r.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(sound: Sound, who: u64, text: &str, place: &str) -> Note {
        let mut n = Note::new(icons::INFO, text.into());
        n.key = Some((sound, who));
        n.place = Some((place.into(), place.into()));
        n
    }

    #[test]
    fn what_repeats_stays_on_one_line() {
        let mut b = Bell::default();
        b.add(note(Sound::Private, 4, "Ana : salut", "a"));
        b.add(note(Sound::Request, 0, "Bob veut t'ajouter", "a"));
        b.add(note(Sound::Private, 4, "Ana : ça va ?", "a"));
        assert_eq!((b.notes.len(), b.unseen()), (2, 2));
        assert_eq!(
            (b.notes[0].text.as_str(), b.notes[0].times),
            ("Ana : ça va ?", 2)
        );
        // Sans numéro, une autre personne garde sa ligne.
        b.add(note(Sound::Request, 0, "Léa veut t'ajouter", "a"));
        // Le même numéro ailleurs, c'est quelqu'un d'autre.
        b.add(note(Sound::Private, 4, "Zoé : coucou", "b"));
        assert_eq!(b.notes.len(), 4);
        // Vue entre-temps, elle recommence à compter.
        b.show(true);
        b.show(false);
        b.add(note(Sound::Private, 4, "Ana : toujours là ?", "a"));
        assert_eq!((b.notes[0].times, b.unseen()), (1, 1));
        for i in 0..200 {
            b.add(note(Sound::Mention, 100 + i, "tag", "a"));
        }
        assert_eq!(b.notes.len(), MOST);
    }

    #[test]
    fn opening_the_list_turns_the_bell_off() {
        let mut b = Bell::default();
        b.add(note(Sound::Poke, 1, "Ana t'a poké", "a"));
        b.show(true);
        assert!(b.unseen() == 0 && b.notes[0].fresh);
        // Arrivée sous mes yeux : marquée, mais la cloche reste éteinte.
        b.add(note(Sound::Poke, 2, "Bob t'a poké", "a"));
        assert!(b.unseen() == 0 && b.notes[0].fresh);
        b.show(false);
        assert!(b.notes.iter().all(|n| n.seen && !n.fresh));
    }

    #[test]
    fn what_is_no_longer_true_leaves() {
        let mut b = Bell::default();
        b.add(note(Sound::GameTurn, 0, "À toi de jouer", "a"));
        b.add(note(Sound::GameTurn, 0, "À toi de jouer", "b"));
        b.drop_stale(Some("a"), |k| k.0 == Sound::GameTurn);
        assert_eq!(b.notes.len(), 1);
        let mut n = note(Sound::Private, 4, "Ana : secret", "a");
        n.go = Some(Go::Talk(ChatTab::Dm(4), 12));
        b.add(n);
        // Le même numéro de message, sur un autre serveur.
        b.drop_message(Some("b"), 12);
        assert_eq!(b.notes.len(), 2);
        b.drop_message(Some("a"), 12);
        assert_eq!(b.notes.len(), 1);
    }

    #[test]
    fn a_note_leads_only_where_i_am() {
        let mut n = note(Sound::Mention, 9, "tag", "a");
        n.go = Some(Go::Talk(ChatTab::Channel(2), 9));
        assert!(n.way(Some("a")).is_some());
        assert!(n.way(Some("b")).is_none() && n.way(None).is_none());
        n.go = Some(Go::Friends);
        assert!(n.way(Some("b")).is_some() && n.way(None).is_some());
    }

    #[test]
    fn gains_add_up_until_seen() {
        let mut b = Bell::default();
        b.add_gains(&[(10, "en vocal".into())], false);
        b.add_gains(&[(10, "en vocal".into()), (50, "un défi".into())], true);
        assert_eq!((b.notes.len(), b.unseen()), (1, 1));
        assert!(b.notes[0].text.contains("70"));
        b.show(true);
        b.show(false);
        b.add_gains(&[(10, "en vocal".into())], true);
        assert_eq!((b.notes.len(), b.unseen()), (2, 0));
    }
}

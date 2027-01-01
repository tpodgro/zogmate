//! Le centre de notifications : la cloche de la bande de gauche garde ce que les
//! bulles ont annoncé, pour retrouver ce à côté de quoi on est passé. Ce qu'on enlève de sa liste reste dans
//! l'historique, une page à part. Rien n'est écrit sur le disque : tout repart de zéro
//! avec Zogmate. `web/bell.js` fait la même chose dans le navigateur.

use super::alerts::{self, Alert, Go, Key};
use super::form::{self, Btn};
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, ChatTab, Page, ServerView, blaze, emoji, fmt_time, icons, motion, pace};
use eframe::egui::{self, Color32};
use std::time::{Duration, Instant};
use zogmate_client::sounds::Sound;

/// Au-delà, les plus anciennes déjà vues s'en vont.
const MOST: usize = 100;
const WIDE: f32 = 370.0;
/// Côté de la zone où un clic vise la croix.
const REACH: f32 = 32.0;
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
    /// Enlevée de la cloche : elle n'est plus que dans l'historique.
    away: bool,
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
            away: false,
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

/// Ce qu'on a cliqué dans une ligne.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    /// La ligne : ouvrir ce qu'elle annonce.
    Row,
    /// Sa croix : l'enlever, et rien d'autre.
    Cross,
}

#[derive(Default)]
pub(super) struct Bell {
    /// La plus récente d'abord.
    notes: Vec<Note>,
    /// La liste ou l'historique est à l'écran.
    open: bool,
    /// Quand elle a sonné, et pour combien de nouveautés.
    rung: (Option<Instant>, usize),
}

impl Bell {
    fn add(&mut self, mut n: Note) {
        if let Some(at) = self.notes.iter().position(|o| !o.seen && n.repeats(o)) {
            n.times = self.notes.remove(at).times + 1;
            n.seen = false;
        }
        // Déjà vue, elle laisse sa place dans la cloche et reste dans l'historique,
        // sauf si elle disait la même chose.
        self.notes
            .retain(|old| !(n.repeats(old) && old.text == n.text));
        for old in self.notes.iter_mut().filter(|old| n.repeats(old)) {
            old.away = true;
        }
        self.notes.insert(0, n);
        while self.notes.len() > MOST {
            let old = self.notes.iter().rposition(|n| n.seen && !n.fresh);
            self.notes.remove(old.unwrap_or(self.notes.len() - 1));
        }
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

    /// La liste ou l'historique est-il à l'écran ? Ce qu'il montre est vu si je suis là
    /// pour le voir, et y reste marqué jusqu'à ce qu'il se ferme.
    fn show(&mut self, open: bool, here: bool) {
        for n in &mut self.notes {
            n.fresh &= open;
            if open && here && !n.seen {
                (n.seen, n.fresh) = (true, true);
            }
        }
        self.open = open;
    }

    /// Enlève celles-ci de la cloche, sans toucher à l'historique.
    fn put_away(&mut self, which: impl Fn(usize) -> bool) {
        for (_, n) in self.notes.iter_mut().enumerate().filter(|(i, _)| which(*i)) {
            (n.seen, n.away) = (true, true);
        }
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

/// Le nombre de nouveautés, dans un rond du même jaune que la clochette. Il s'allonge
/// à deux chiffres.
fn count(ui: &egui::Ui, center: egui::Pos2, text: &str) {
    let painted = motion::painted(ui);
    let font = egui::FontId::new(12.0, egui::FontFamily::Name("bold".into()));
    let galley = ui.painter().layout_no_wrap(text.into(), font, theme::INK);
    let size = egui::vec2((galley.size().x + 6.0).max(18.0), 18.0);
    let rect = egui::Rect::from_center_size(center, size);
    ui.painter().rect_filled(rect.expand(2.0), 11.0, pal().rail);
    ui.painter().rect_filled(rect, 9.0, YELLOW);
    // Au milieu de ses traits, et non de sa ligne, qui garde de la place en dessous.
    let at = center - galley.mesh_bounds.center().to_vec2() - egui::vec2(0.4, 0.4);
    ui.painter().galley(at, galley, theme::INK);
    let id = ui.id().with("compte");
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
        let desk = self.settings_open || self.desk.is_some() || self.room.is_some();
        let page = self.page == Page::Notes && !desk;
        let here = self.focused;
        // Ce qui vient d'arriver sous mes yeux ne fait pas sonner la cloche.
        self.bell.show(self.bell.open, here);
        let (rect, r) = ui.allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click());
        let lit = self.bell.open || page || r.hovered();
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
        // Au milieu de la flamme entière : ses mèches la font monter, la clochette suit.
        let middle = rect.center() - egui::vec2(0.0, 2.5 * k);
        icons::paint_swung(painter, icons::BELL, middle, 23.0, ink, angle);
        if unseen > 0 {
            let at = rect.center() + egui::vec2(16.0, 16.0);
            count(ui, at, &unseen.min(99).to_string());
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
                // La première image sait déjà ce qui est nouveau.
                self.bell.show(true, here);
                chosen = self.bell.list(ui, address.as_deref(), high);
                if chosen.is_some() {
                    ui.close();
                }
            });
        // De la liste à l'historique, les nouveautés restent marquées.
        self.bell.show(shown.is_some() || page, here);
        chosen
    }

    /// L'historique : les nouvelles, puis celles déjà vues.
    pub(super) fn ui_notes(&mut self, ctx: &egui::Context) {
        let address = self.view.as_ref().map(|v| v.address.clone());
        self.bell.show(true, self.focused);
        let chosen = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal().chat))
            .show(ctx, |ui| {
                form::sheet(ui, "notifications", 760.0, |ui| {
                    self.bell.history(ui, address.as_deref())
                })
            })
            .inner;
        if let Some(go) = chosen {
            self.follow_alert(go);
        }
    }
}

impl Bell {
    /// La liste de la cloche : ce que je n'en ai pas encore enlevé.
    fn list(&mut self, ui: &mut egui::Ui, address: Option<&str>, high: f32) -> Option<Go> {
        let p = pal();
        let mut clear = false;
        let any = self.notes.iter().any(|n| !n.away);
        ui.horizontal(|ui| {
            ui.set_min_height(34.0);
            ui.add_space(8.0);
            ui.label(theme::bold(tr("Notifications"), 16.0).color(p.strong));
            if any {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clear = Btn::quiet(tr("Vider la liste")).small().show(ui);
                });
            }
        });
        ui.add_space(4.0);
        if clear {
            self.put_away(|_| true);
        }
        let mut chosen = None;
        if any && !clear {
            let hit = egui::ScrollArea::vertical()
                .max_height(high)
                // Sans quoi la liste garde la petite taille de sa première image.
                .min_scrolled_height(high)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    self.rows(ui, address, |n| !n.away)
                })
                .inner;
            match hit {
                Some((i, Hit::Row)) => chosen = self.notes[i].way(address).cloned(),
                Some((i, Hit::Cross)) => self.put_away(|n| n == i),
                None => {}
            }
        } else {
            nothing(ui);
        }
        if !self.notes.is_empty() {
            ui.add_space(4.0);
            ui.vertical_centered(|ui| {
                if Btn::quiet(tr("Voir l'historique")).small().show(ui) {
                    chosen = Some(Go::Notes);
                }
            });
        }
        chosen
    }

    /// Le contenu de la page d'historique.
    fn history(&mut self, ui: &mut egui::Ui, address: Option<&str>) -> Option<Go> {
        let hint = tr(
            "Les 100 dernières, tant que Zogmate est ouvert. Les plus anciennes déjà vues s'effacent d'abord.",
        );
        form::heading(ui, tr("Historique des notifications"), hint);
        if self.notes.is_empty() {
            nothing(ui);
            return None;
        }
        let mut hit = None;
        for (title, new) in [(tr("Nouvelles"), true), (tr("Déjà vues"), false)] {
            let which = |n: &Note| (n.fresh || !n.seen) == new;
            let many = self.notes.iter().filter(|n| which(n)).count();
            if many > 0 {
                let rows = |ui: &mut egui::Ui| {
                    ui.add_space(4.0);
                    let out = self.rows(ui, address, which);
                    ui.add_space(4.0);
                    out
                };
                hit = form::group(ui, &format!("{title} ({many})"), rows).or(hit);
            }
        }
        ui.add_space(12.0);
        if Btn::quiet(tr("Vider l'historique")).show(ui) {
            self.notes.clear();
            return None;
        }
        match hit? {
            (i, Hit::Row) => self.notes[i].way(address).cloned(),
            (i, Hit::Cross) => {
                self.notes.remove(i);
                None
            }
        }
    }

    /// Ces lignes-là, et ce qu'on y a cliqué.
    fn rows(
        &self,
        ui: &mut egui::Ui,
        address: Option<&str>,
        which: impl Fn(&Note) -> bool,
    ) -> Option<(usize, Hit)> {
        let mut hit = None;
        for (i, n) in self.notes.iter().enumerate().filter(|(_, n)| which(n)) {
            hit = n.row(ui, address).map(|h| (i, h)).or(hit);
        }
        hit
    }
}

/// Une liste vide.
fn nothing(ui: &mut egui::Ui) {
    let p = pal();
    ui.vertical_centered(|ui| {
        ui.add_space(22.0);
        ui.label(icons::text_sized(icons::BELL, "", 34.0, Some(p.dim)));
        ui.add_space(6.0);
        ui.label(theme::bold(tr("Rien de neuf"), 15.0).color(p.strong));
        let hint = tr("Ce que tu manques t'attend ici.");
        ui.label(egui::RichText::new(hint).size(13.5).color(p.dim));
        ui.add_space(24.0);
    });
}

impl Note {
    /// Une ligne de la liste, avec sa croix. Rend ce qu'on y a cliqué.
    fn row(&self, ui: &mut egui::Ui, address: Option<&str>) -> Option<Hit> {
        let p = pal();
        let leads = self.way(address).is_some();
        let wide = ui.available_width();
        let ink = if self.fresh { p.strong } else { p.text };
        let font = egui::FontId::proportional(14.5);
        let text = emoji::layout(ui, &self.text, font, ink, wide - 98.0);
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
        // Posée par-dessus la ligne, la croix garde ses clics pour elle.
        let spot = egui::pos2(rect.right() - 22.0, rect.center().y);
        let reach = egui::Rect::from_center_size(spot, egui::Vec2::splat(REACH));
        let x = ui.interact(reach, r.id.with("croix"), egui::Sense::click());
        x.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                tr("Enlever la notification"),
            )
        });
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, leads, &self.text));
        let hit = match (x.clicked(), r.clicked()) {
            (true, _) => Some(Hit::Cross),
            (_, true) => Some(Hit::Row),
            _ => None,
        };
        if !ui.is_rect_visible(rect) {
            return hit;
        }
        if leads && (r.hovered() || x.hovered()) {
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
        emoji::paint_line(ui, under, &when, small, p.dim, wide - 98.0);
        if self.fresh {
            let dot = icon + egui::vec2(12.5, -12.5);
            ui.painter().circle_filled(dot, 4.5, p.accent);
        }
        if x.hovered() {
            let bed = theme::mix(p.hover, p.strong, 0.10);
            ui.painter().circle_filled(spot, 14.0, bed);
        }
        let ink = if x.hovered() { p.strong } else { p.dim };
        icons::paint(ui.painter(), icons::CLOSE, spot, 16.0, ink);
        x.on_hover_text(tr("Enlever la notification"));
        hit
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
        b.show(true, true);
        b.show(false, true);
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
        b.show(true, true);
        assert!(b.unseen() == 0 && b.notes[0].fresh);
        // Arrivée sous mes yeux : marquée, mais la cloche reste éteinte.
        b.add(note(Sound::Poke, 2, "Bob t'a poké", "a"));
        b.show(true, true);
        assert!(b.unseen() == 0 && b.notes[0].fresh);
        // Arrivée pendant que je suis sur une autre fenêtre : la cloche sonne.
        b.add(note(Sound::Poke, 3, "Léa t'a poké", "a"));
        b.show(true, false);
        assert!(b.unseen() == 1 && b.notes[1].fresh);
        b.show(true, true);
        assert!(b.unseen() == 0 && b.notes[0].fresh);
        b.show(false, true);
        assert!(b.notes.iter().all(|n| n.seen && !n.fresh));
    }

    #[test]
    fn what_is_put_away_stays_in_the_history() {
        let mut b = Bell::default();
        b.add(note(Sound::Private, 4, "Ana : salut", "a"));
        b.add(note(Sound::Private, 5, "Bob : yo", "a"));
        b.put_away(|i| i == 0);
        assert!(b.notes[0].away && !b.notes[1].away && b.unseen() == 1);
        // Un message déjà lu reste dans l'historique quand le suivant arrive.
        b.show(true, true);
        b.show(false, true);
        b.add(note(Sound::Private, 4, "Ana : ça va ?", "a"));
        b.add(note(Sound::Private, 5, "Bob : tu viens ?", "a"));
        let listed = b.notes.iter().filter(|n| !n.away).count();
        assert_eq!((b.notes.len(), listed, b.unseen()), (4, 2, 2));
    }

    #[test]
    fn the_oldest_seen_leave_first() {
        let mut b = Bell::default();
        b.add(note(Sound::Mention, 1, "pas vue", "a"));
        for i in 0..MOST as u64 {
            let mut n = note(Sound::Mention, 100 + i, "vue", "a");
            n.seen = true;
            b.add(n);
        }
        assert_eq!(b.notes.len(), MOST);
        assert_eq!(b.notes[MOST - 1].text, "pas vue");
        assert_eq!(b.notes[MOST - 2].key, Some((Sound::Mention, 101)));
    }

    /// La liste ouverte sous une souris : où elle mène, et la place qu'elle prend.
    fn popup(ctx: &egui::Context, b: &mut Bell, clicks: &[egui::Pos2]) -> (Option<Go>, egui::Rect) {
        let (mut went, mut rect) = (None, egui::Rect::NOTHING);
        let mut frames = vec![vec![]; if clicks.is_empty() { 1 } else { 3 }];
        for &pos in clicks {
            frames.push(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frames.push(vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
        }
        for events in frames {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                // Comme dans l'application : posée à droite de la cloche, elle grandit
                // vers le haut.
                let bell =
                    egui::Rect::from_min_size(egui::pos2(0.0, 560.0), egui::vec2(66.0, 46.0));
                let shown = egui::Popup::new(
                    egui::Id::new("essai"),
                    ctx.clone(),
                    bell,
                    egui::LayerId::background(),
                )
                .kind(egui::PopupKind::Menu)
                .align(egui::RectAlign::RIGHT_END)
                .open(true)
                .show(|ui| {
                    ui.set_width(WIDE);
                    went = b.list(ui, Some("a"), 460.0).or(went.take());
                })
                .unwrap();
                rect = shown.response.rect;
            });
        }
        (went, rect)
    }

    fn screen() -> egui::Context {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        ctx
    }

    fn three() -> Bell {
        let mut b = Bell::default();
        for i in 1..=3 {
            let mut n = note(Sound::Private, i, "Ana : une partie ?", "a");
            n.go = Some(Go::Talk(ChatTab::Dm(4), i));
            b.add(n);
        }
        b
    }

    #[test]
    fn the_list_is_as_tall_as_its_notes() {
        let ctx = screen();
        // Une fenêtre surgissante n'offre que sa taille d'avant : après une seule ligne,
        // la liste doit quand même montrer les trois, dès la première image.
        let mut one = three();
        one.notes.truncate(1);
        popup(&ctx, &mut one, &[]);
        let one = popup(&ctx, &mut one, &[]).1;
        let all = popup(&ctx, &mut three(), &[]).1;
        assert!(all.height() > one.height() + 90.0, "{one:?} {all:?}");
    }

    #[test]
    fn the_cross_only_closes() {
        let mut b = three();
        // La première ligne commence sous le titre.
        let ctx = screen();
        popup(&ctx, &mut three(), &[]);
        let list = popup(&ctx, &mut three(), &[]).1;
        let row = list.left_top() + egui::vec2(200.0, 75.0);
        let cross = egui::pos2(list.right() - 28.0, row.y);
        let (went, _) = popup(&screen(), &mut b, &[cross]);
        assert!(went.is_none() && b.notes[0].away && !b.notes[1].away);
        // Une ligne de moins : la liste est descendue d'autant.
        let ctx = screen();
        popup(&ctx, &mut b, &[]);
        let list = popup(&ctx, &mut b, &[]).1;
        let row = list.left_top() + egui::vec2(200.0, 75.0);
        let (went, _) = popup(&screen(), &mut b, &[row]);
        assert_eq!(went, Some(Go::Talk(ChatTab::Dm(4), 2)));
        assert!(!b.notes[1].away);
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
        b.show(true, true);
        b.show(false, true);
        b.add_gains(&[(10, "en vocal".into())], true);
        assert_eq!((b.notes.len(), b.unseen()), (2, 0));
    }
}

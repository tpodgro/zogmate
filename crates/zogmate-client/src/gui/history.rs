//! Messages plus anciens, chargés quand on remonte la conversation, et
//! recherche dans tout ce que le serveur a gardé.

use super::chat::Knock;
use super::form;
use super::i18n::tr;
use super::theme::pal;
use super::{Action, App, ChatTab, Line, MAX_LINES, ServerView, icons, keep, marks};
use eframe::egui::{self, RichText};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zogmate_proto::{ChannelId, ChatMessage, ClientMsg, MAX_SEARCH};

/// Sans réponse du serveur, on peut redemander.
pub(super) const PATIENCE: Duration = Duration::from_secs(4);
/// Un fil affiché ne dépasse pas ce nombre de lignes, même en remontant.
const MAX_LOADED: usize = 2500;

/// Où en est l'historique d'un canal ou de l'onglet Global.
#[derive(Default)]
pub struct Older {
    /// Le serveur a encore des messages d'avant.
    pub more: bool,
    asked: Option<Instant>,
}

impl Older {
    pub fn new(more: bool) -> Self {
        Self { more, asked: None }
    }

    pub fn waiting(&self) -> bool {
        self.asked.is_some_and(|at| at.elapsed() < PATIENCE)
    }
}

/// La fenêtre de recherche.
#[derive(Default)]
pub struct Finder {
    pub open: bool,
    text: String,
    /// Seulement dans la conversation affichée.
    here: bool,
    focus: bool,
    /// Ce qui a été demandé : les mots, et où.
    sent: Option<(String, Option<ChannelId>)>,
    waiting: Option<Instant>,
    results: Vec<ChatMessage>,
    more: bool,
}

/// Hauteur de chaque message déjà dessiné : loin de l'écran, un message garde
/// sa place sans être redessiné.
#[derive(Default)]
pub struct Heights {
    width: f32,
    rows: HashMap<u64, f32>,
}

impl Heights {
    /// Prépare une image de cette largeur.
    pub fn begin(&mut self, width: f32, lines: usize) {
        if (self.width - width).abs() > 0.5 || self.rows.len() > MAX_LOADED + lines {
            self.width = width;
            self.rows.clear();
        }
    }

    pub fn note(&mut self, id: u64, height: f32) {
        self.rows.insert(id, height);
    }

    /// Ce message a-t-il déjà été affiché ?
    pub fn drawn(&self, id: u64) -> bool {
        self.rows.contains_key(&id)
    }

    /// Hauteur à réserver, si ce message est à plus d'un écran de la vue.
    pub fn far(&self, id: u64, top: f32, clip: egui::Rect) -> Option<f32> {
        let h = *self.rows.get(&id)?;
        let margin = clip.height();
        (top + h < clip.top() - margin || top > clip.bottom() + margin).then_some(h)
    }
}

fn place(tab: ChatTab) -> Option<Option<ChannelId>> {
    match tab {
        ChatTab::Server => Some(None),
        ChatTab::Channel(c) => Some(Some(c)),
        ChatTab::Dm(_) => None,
    }
}

impl ServerView {
    /// Le plus ancien message affiché dans cet onglet.
    fn first_message(&self, tab: ChatTab) -> Option<u64> {
        self.lines(tab).iter().find_map(|l| match l {
            Line::Msg(m) => Some(m.id),
            Line::Info(_) => None,
        })
    }

    pub fn loading_older(&self) -> bool {
        place(self.tab)
            .and_then(|c| self.older.get(&c))
            .is_some_and(|o| o.more && o.waiting())
    }

    /// Ce message est-il plus ancien que ceux affichés, et encore à charger ?
    pub fn starts_after(&self, id: u64) -> bool {
        let more = place(self.tab).and_then(|c| self.older.get(&c));
        more.is_some_and(|o| o.more)
            && self.lines(self.tab).len() < MAX_LOADED
            && self.first_message(self.tab).is_some_and(|first| first > id)
    }

    /// Les fils très longs perdent leurs plus vieux messages : tout est gardé
    /// en mémoire. Celui qu'on est en train de remonter attend.
    pub fn trim(&mut self, reading: Option<ChatTab>) {
        fn cut(lines: &mut Vec<Line>, max: usize) -> bool {
            let cut = lines.len() > max + 50;
            if cut {
                lines.drain(..lines.len() - max);
            }
            cut
        }
        for (id, log) in &mut self.logs {
            if reading != Some(ChatTab::Channel(*id)) && cut(&mut log.lines, MAX_LINES) {
                self.older.insert(Some(*id), Older::new(self.can_search));
            }
        }
        for (id, dm) in &mut self.dms {
            if reading != Some(ChatTab::Dm(*id)) {
                // Le serveur ne les a pas : on ne pourrait pas les redemander.
                cut(&mut dm.lines, keep::MAX_SAVED);
            }
        }
        if reading != Some(ChatTab::Server) && cut(&mut self.server_log, MAX_LINES) {
            self.older.insert(None, Older::new(self.can_search));
        }
    }

    /// Range des messages plus anciens au début de leur fil.
    pub fn add_older(
        &mut self,
        channel: Option<ChannelId>,
        messages: Vec<ChatMessage>,
        more: bool,
    ) {
        let lines = match channel {
            None => &mut self.server_log,
            Some(c) => match self.logs.get_mut(&c) {
                Some(log) => &mut log.lines,
                // Onglet refermé entre-temps.
                None => return,
            },
        };
        let first = lines.iter().position(|l| matches!(l, Line::Msg(_)));
        let limit = first.map_or(u64::MAX, |i| match &lines[i] {
            Line::Msg(m) => m.id,
            Line::Info(_) => u64::MAX,
        });
        let at = first.unwrap_or(lines.len());
        let added = messages.into_iter().filter(|m| m.id < limit);
        lines.splice(at..at, added.map(Line::Msg));
        self.older.insert(channel, Older::new(more));
    }
}

impl App {
    /// Demande les messages d'avant ceux de l'onglet affiché. Vrai si une
    /// réponse est attendue.
    pub(super) fn ask_older(&mut self) -> bool {
        let Some(v) = &mut self.view else {
            return false;
        };
        let (Some(channel), Some(before)) = (place(v.tab), v.first_message(v.tab)) else {
            return false;
        };
        // De retour tout seul, je demande mon canal alors que l'accueil s'affiche
        // encore : le serveur refuserait ses vieux messages, avec le bruit d'erreur.
        let leaving = |k: &Knock| channel.is_some_and(|c| k.leaves(c));
        if self.knock.as_ref().is_some_and(leaving) {
            return false;
        }
        let full = v.lines(v.tab).len() >= MAX_LOADED;
        let Some(older) = v.older.get_mut(&channel).filter(|o| o.more && !full) else {
            return false;
        };
        if !older.waiting() {
            older.asked = Some(Instant::now());
            self.send(ClientMsg::LoadOlder { channel, before });
        }
        true
    }

    pub(super) fn open_finder(&mut self) {
        if self.view.as_ref().is_some_and(|v| v.can_search) {
            self.chat.finder.open = true;
            self.chat.finder.focus = true;
        }
    }

    /// Résultats reçus : ceux d'une recherche abandonnée sont ignorés.
    pub(super) fn found(&mut self, text: &str, messages: Vec<ChatMessage>, more: bool) {
        let finder = &mut self.chat.finder;
        if finder.sent.as_ref().is_some_and(|(t, _)| t == text) {
            finder.waiting = None;
            finder.results.extend(messages);
            finder.more = more;
        }
    }

    pub(super) fn ui_finder(&mut self, ctx: &egui::Context) {
        let Some(v) = &self.view else {
            self.chat.finder = Finder::default();
            return;
        };
        if !self.chat.finder.open {
            return;
        }
        let p = pal();
        let mut finder = std::mem::take(&mut self.chat.finder);
        let mut actions: Vec<Action> = Vec::new();
        let mut go = false;
        let mut next = false;
        let here = match v.tab {
            ChatTab::Channel(c) => Some(c),
            _ => None,
        };
        let frame = egui::Frame::popup(&ctx.style())
            .inner_margin(20)
            .corner_radius(14);
        let modal = egui::Modal::new(egui::Id::new("recherche"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 80.0).clamp(300.0, 600.0));
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.heading(tr("Rechercher dans les messages"));
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 110.0).max(120.0);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut finder.text)
                            .hint_text(tr("Un ou plusieurs mots"))
                            .char_limit(MAX_SEARCH)
                            .margin(egui::vec2(10.0, 7.0))
                            .desired_width(width),
                    );
                    if std::mem::take(&mut finder.focus) {
                        r.request_focus();
                    }
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let label = icons::text(icons::SEARCH, tr("Chercher"));
                    let ready = !finder.text.trim().is_empty();
                    let clicked = ui.add_enabled(ready, egui::Button::new(label)).clicked();
                    go = ready && (clicked || (r.lost_focus() && enter));
                });
                if let Some(c) = here {
                    let label = tf!("Seulement dans « {} »", v.channel_name(c));
                    form::toggle(ui, &mut finder.here, &label, "");
                }
                let waiting = finder.waiting.is_some_and(|at| at.elapsed() < PATIENCE);
                if let Some((sent, _)) = &finder.sent {
                    if !waiting && finder.results.is_empty() {
                        form::note(ui, &tf!("Aucun message trouvé pour « {} ».", sent));
                    }
                } else {
                    form::note(
                        ui,
                        tr("La recherche couvre l'onglet Global et les canaux que tu peux lire, sans tenir compte des majuscules ni des accents. Les messages privés ne sont pas gardés par le serveur."),
                    );
                }
                let height = (ctx.screen_rect().height() - 260.0).max(120.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| {
                        for m in &finder.results {
                            let at = match m.target {
                                zogmate_proto::ChatTarget::Channel(c) => v.channel_name(c),
                                _ => tr("Global").to_string(),
                            };
                            super::chat::quoted(ui, v, m, Some(&at), false, &mut actions);
                        }
                        if waiting {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new(tr("Recherche…")).color(p.dim));
                            });
                        } else if finder.more {
                            next = super::plain(ui, tr("Voir plus de résultats")).clicked();
                        }
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    super::plain(ui, tr("Fermer")).clicked()
                })
                .inner
            });
        if modal.inner || modal.should_close() {
            finder.open = false;
        }
        let mut ask = None;
        if go {
            let text = finder.text.trim().to_string();
            let channel = here.filter(|_| finder.here);
            finder.results.clear();
            finder.more = false;
            finder.sent = Some((text.clone(), channel));
            finder.focus = true;
            ask = Some((text, channel, None));
        } else if next && let Some((text, channel)) = finder.sent.clone() {
            ask = Some((text, channel, finder.results.last().map(|m| m.id)));
        }
        if let Some((text, channel, before)) = ask {
            finder.waiting = Some(Instant::now());
            self.send(ClientMsg::Search {
                text,
                channel,
                before,
            });
            ctx.request_repaint_after(PATIENCE);
        }
        if actions.iter().any(|a| matches!(a, Action::GoTo(_))) {
            finder.open = false;
        }
        self.chat.finder = finder;
        for a in actions {
            self.apply(a);
        }
    }

    /// Ces messages supprimés ne doivent plus apparaître dans les résultats.
    pub(super) fn forget_result(&mut self, id: u64) {
        self.chat.finder.results.retain(|m| m.id != id);
    }
}

/// Les fichiers de messages éphémères déjà téléchargés sont à effacer un jour.
pub fn note_ephemeral(v: &ServerView, messages: &[ChatMessage]) {
    for m in messages {
        if let Some(f) = &m.file
            && v.marks.get(&m.id).is_some_and(|k| k.is_ephemeral())
        {
            marks::note_file(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_distant_messages_are_skipped() {
        let mut h = Heights::default();
        h.begin(400.0, 10);
        h.note(1, 50.0);
        let clip = egui::Rect::from_min_max(egui::pos2(0.0, 1000.0), egui::pos2(400.0, 1500.0));
        assert_eq!(h.far(1, 0.0, clip), Some(50.0));
        assert_eq!(h.far(1, 600.0, clip), None);
        assert_eq!(h.far(1, 1200.0, clip), None);
        assert_eq!(h.far(1, 2100.0, clip), Some(50.0));
        // Inconnu : à dessiner une fois pour connaître sa hauteur.
        assert_eq!(h.far(2, 0.0, clip), None);
        // Une autre largeur change la hauteur de tous les messages.
        h.begin(300.0, 10);
        assert_eq!(h.far(1, 0.0, clip), None);
    }
}

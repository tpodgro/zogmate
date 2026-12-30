//! Sondages et évènements : les fenêtres qui les créent, et leur affichage
//! dans la discussion.

use super::i18n::tr;
use super::theme::{bold, mix, pal};
use super::*;
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, NaiveTime, TimeZone, Timelike};
use zogmate_proto::card::{
    Card, CardBody, GOING, MAX_ANSWER, MAX_ANSWERS, MAX_EVENT_ABOUT, MAX_EVENT_NAME,
    MAX_EVENT_PLACE, MAX_QUESTION, MAYBE, MIN_ANSWERS, Meeting, Poll,
};

/// Durées proposées pour un sondage, en heures (0 = sans limite).
const DURATIONS: [(u32, &str); 8] = [
    (1, "1 heure"),
    (4, "4 heures"),
    (8, "8 heures"),
    (24, "24 heures"),
    (72, "3 jours"),
    (168, "1 semaine"),
    (336, "2 semaines"),
    (0, "Sans limite"),
];

const DAYS: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
pub const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

fn now() -> u64 {
    Local::now().timestamp().max(0) as u64
}

pub(super) fn local(secs: u64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(secs as i64, 0).single()
}

/// « jeu. 24 décembre » ; l'année seulement si ce n'est pas la nôtre.
pub(super) fn day_name(day: NaiveDate) -> String {
    let week = tr(DAYS[day.weekday().num_days_from_monday() as usize]);
    let month = tr(MONTHS[day.month0() as usize]);
    if day.year() == Local::now().year() {
        tf!("{} {} {}", week, day.day(), month)
    } else {
        tf!("{} {} {} {}", week, day.day(), month, day.year())
    }
}

/// « déc. », « juil. », « mai ».
fn short(month: &str) -> String {
    let keep = if month.starts_with("juil") { 4 } else { 3 };
    if month.chars().count() <= 4 {
        return month.to_string();
    }
    month.chars().take(keep).chain(['.']).collect()
}

/// « jeu. 24 décembre, 20:00 – 22:00 ».
fn when(start: u64, end: u64) -> String {
    let Some(from) = local(start) else {
        return String::new();
    };
    let mut text = format!("{}, {}", day_name(from.date_naive()), from.format("%H:%M"));
    if let Some(to) = local(end).filter(|_| end > 0) {
        if to.date_naive() == from.date_naive() {
            text.push_str(&format!(" – {}", to.format("%H:%M")));
        } else {
            let day = day_name(to.date_naive());
            text.push_str(&format!(" – {day}, {}", to.format("%H:%M")));
        }
    }
    text
}

// ---------------------------------------------------------------------------
// Création
// ---------------------------------------------------------------------------

/// Un jour et une heure, choisis à part.
#[derive(Clone, Copy)]
pub struct Moment {
    day: NaiveDate,
    time: NaiveTime,
    /// Mois affiché par le calendrier.
    month: NaiveDate,
}

impl Moment {
    /// L'heure ronde qui vient, dans `hours` heures.
    fn from_now(hours: i64) -> Self {
        let at = Local::now() + chrono::Duration::hours(hours);
        let day = at.date_naive();
        Self {
            day,
            time: NaiveTime::from_hms_opt(at.hour(), 0, 0).unwrap_or_default(),
            month: day,
        }
    }

    fn secs(&self) -> u64 {
        // Une heure sautée au passage à l'heure d'été vaut la suivante.
        let at = self.day.and_time(self.time);
        Local
            .from_local_datetime(&at)
            .earliest()
            .or_else(|| {
                let later = at + chrono::Duration::hours(1);
                Local.from_local_datetime(&later).earliest()
            })
            .map_or(0, |t| t.timestamp().max(0) as u64)
    }

    /// Deux boutons : le jour (calendrier) et l'heure (liste).
    fn pick(&mut self, ui: &mut egui::Ui, id: &str) {
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            let r = wide_button(ui, icons::EVENT, &day_name(self.day), half);
            egui::Popup::menu(&r)
                .id(ui.id().with((id, "jour")))
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    if self.calendar(ui) {
                        ui.close();
                    }
                });
            let time = self.time.format("%H:%M").to_string();
            let r = wide_button(ui, icons::RECENT, &time, half);
            let opened = r.clicked();
            egui::Popup::menu(&r)
                .id(ui.id().with((id, "heure")))
                .show(|ui| {
                    ui.set_width(90.0);
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            for quarter in 0..96 {
                                let time =
                                    NaiveTime::from_hms_opt(quarter / 4, quarter % 4 * 15, 0)
                                        .unwrap_or_default();
                                let on = time == self.time;
                                let text = time.format("%H:%M").to_string();
                                let r = ui.selectable_label(on, text);
                                if on && opened {
                                    r.scroll_to_me(Some(egui::Align::Center));
                                }
                                if r.clicked() {
                                    self.time = time;
                                    ui.close();
                                }
                            }
                        });
                });
        });
    }

    /// Le mois, jour par jour. Vrai si un jour est choisi.
    fn calendar(&mut self, ui: &mut egui::Ui) -> bool {
        const CELL: f32 = 34.0;
        let p = pal();
        let today = Local::now().date_naive();
        let first = self.month.with_day(1).unwrap_or(self.month);
        let mut chosen = false;
        ui.set_width(CELL * 7.0);
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.horizontal(|ui| {
            let earlier = ui
                .add_enabled_ui(first > today, |ui| {
                    icons::button(ui, icons::BACK, tr("Mois précédent")).clicked()
                })
                .inner;
            if earlier {
                self.month = first.checked_sub_months(Months::new(1)).unwrap_or(first);
            }
            let title = format!("{} {}", tr(MONTHS[first.month0() as usize]), first.year());
            let size = egui::vec2(ui.available_width() - 28.0, 28.0);
            ui.add_sized(size, egui::Label::new(bold(capitalize(&title), 14.0)));
            if icons::button(ui, icons::NEXT, tr("Mois suivant")).clicked() {
                self.month = first.checked_add_months(Months::new(1)).unwrap_or(first);
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for day in DAYS {
                let text = RichText::new(tr(day)).color(p.dim).size(13.0);
                ui.add_sized([CELL, 18.0], egui::Label::new(text));
            }
        });
        let lead = u64::from(first.weekday().num_days_from_monday());
        let Some(start) = first.checked_sub_days(Days::new(lead)) else {
            return false;
        };
        for week in 0..6 {
            ui.horizontal(|ui| {
                for n in 0..7 {
                    let Some(day) = start.checked_add_days(Days::new(week * 7 + n)) else {
                        continue;
                    };
                    let size = egui::Vec2::splat(CELL);
                    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
                    let past = day < today;
                    let on = day == self.day;
                    let color = if on {
                        theme::INK
                    } else if past || day.month() != first.month() {
                        p.dim.gamma_multiply(if past { 0.5 } else { 0.8 })
                    } else {
                        p.text
                    };
                    let spot = rect.center();
                    if on {
                        ui.painter()
                            .circle_filled(spot, 15.0, theme::solid(p.accent));
                    } else if r.hovered() && !past {
                        ui.painter().circle_filled(spot, 15.0, p.hover);
                    }
                    if day == today && !on {
                        let line = egui::Stroke::new(1.0_f32, p.accent);
                        ui.painter().circle_stroke(spot, 15.0, line);
                    }
                    ui.painter().text(
                        spot,
                        egui::Align2::CENTER_CENTER,
                        day.day(),
                        egui::FontId::proportional(13.0),
                        color,
                    );
                    if r.clicked() && !past {
                        self.day = day;
                        self.month = day;
                        chosen = true;
                    }
                }
            });
        }
        chosen
    }
}

/// Bouton de formulaire : icône à gauche, valeur, sur `width`.
fn wide_button(ui: &mut egui::Ui, icon: &str, text: &str, width: f32) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
    let fill = if r.hovered() { p.hover } else { p.rail };
    ui.painter().rect_filled(rect, 8.0, fill);
    let y = rect.center().y;
    let left = rect.left();
    icons::paint(ui.painter(), icon, egui::pos2(left + 18.0, y), 17.0, p.dim);
    ui.painter().text(
        egui::pos2(left + 34.0, y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(14.0),
        p.text,
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    r
}

/// Ce qu'on est en train d'écrire.
pub enum Draft {
    Poll {
        question: String,
        answers: Vec<String>,
        /// Rang dans `DURATIONS`.
        duration: usize,
        multiple: bool,
    },
    Event {
        name: String,
        about: String,
        place: String,
        start: Moment,
        end: Option<Moment>,
    },
}

impl Draft {
    pub fn poll() -> Self {
        Draft::Poll {
            question: String::new(),
            answers: vec![String::new(); MIN_ANSWERS],
            duration: 3,
            multiple: false,
        }
    }

    pub fn event() -> Self {
        Draft::Event {
            name: String::new(),
            about: String::new(),
            place: String::new(),
            start: Moment::from_now(1),
            end: None,
        }
    }

    /// Titre du formulaire.
    pub fn title(&self) -> &'static str {
        match self {
            Draft::Poll { .. } => tr("Créer un sondage"),
            Draft::Event { .. } => tr("Créer un évènement"),
        }
    }

    /// Le formulaire. Rend ce qu'il faut envoyer une fois validé.
    pub fn form(&mut self, ui: &mut egui::Ui, first: bool, keep: &mut bool) -> Option<CardBody> {
        let p = pal();
        let body = match self {
            Draft::Poll {
                question,
                answers,
                duration,
                multiple,
            } => {
                ui.label(bold(tr("Question"), 13.5));
                let hint = tr("Quelle question veux-tu poser ?");
                let r = emoji::field(ui, "sondage", question, MAX_QUESTION, hint);
                if first {
                    r.request_focus();
                }
                let count = format!("{} / {MAX_QUESTION}", question.chars().count());
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.label(RichText::new(count).color(p.dim).size(13.0));
                });
                ui.label(bold(tr("Réponses"), 13.5));
                let mut remove = None;
                let removable = answers.len() > MIN_ANSWERS;
                for (i, answer) in answers.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        let rest = egui::vec2(ui.available_width() - 36.0, 32.0);
                        let down = egui::Layout::top_down(egui::Align::Min);
                        ui.allocate_ui_with_layout(rest, down, |ui| {
                            let hint = tf!("Réponse {}", i + 1);
                            emoji::field(ui, &format!("reponse-{i}"), answer, MAX_ANSWER, &hint);
                        });
                        ui.add_enabled_ui(removable, |ui| {
                            let tip = tr("Retirer cette réponse");
                            if icons::button(ui, icons::DELETE, tip).clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                }
                if let Some(i) = remove {
                    answers.remove(i);
                }
                if answers.len() < MAX_ANSWERS
                    && icons::item(ui, icons::ADD, tr("Ajouter une réponse")).clicked()
                {
                    answers.push(String::new());
                }
                ui.label(bold(tr("Durée"), 13.5));
                egui::ComboBox::from_id_salt("duree-sondage")
                    .width(ui.available_width() - 8.0)
                    .selected_text(tr(DURATIONS[*duration].1))
                    .show_ui(ui, |ui| {
                        for (i, (_, name)) in DURATIONS.iter().enumerate() {
                            ui.selectable_value(duration, i, tr(name));
                        }
                    });
                form::toggle(ui, multiple, tr("Autoriser plusieurs réponses"), "");
                CardBody::Poll(Poll {
                    question: question.clone(),
                    answers: answers.clone(),
                    multiple: *multiple,
                    duration: DURATIONS[*duration].0 * 3600,
                })
            }
            Draft::Event {
                name,
                about,
                place,
                start,
                end,
            } => {
                ui.label(bold(tr("Nom de l'évènement"), 13.5));
                let hint = tr("Par exemple : Soirée jeux");
                let r = emoji::field(ui, "evenement", name, MAX_EVENT_NAME, hint);
                if first {
                    r.request_focus();
                }
                ui.label(bold(tr("Description (facultative)"), 13.5));
                let hint = tr("Ce qu'il faut savoir avant de venir");
                emoji::entry(ui, "evenement-texte", about, MAX_EVENT_ABOUT, hint, 3);
                ui.label(bold(tr("Début"), 13.5));
                start.pick(ui, "debut");
                let mut drop_end = false;
                if let Some(end) = end {
                    ui.horizontal(|ui| {
                        ui.label(bold(tr("Fin"), 13.5));
                        drop_end = ui.small_button(tr("Retirer")).clicked();
                    });
                    end.pick(ui, "fin");
                    if end.secs() <= start.secs() {
                        let text = tr("La fin doit venir après le début.");
                        ui.label(RichText::new(text).color(p.red).size(13.0));
                    }
                } else if icons::item(ui, icons::ADD, tr("Ajouter une heure de fin")).clicked() {
                    let mut later = *start;
                    if let Some(t) = local(start.secs() + 2 * 3600) {
                        later.day = t.date_naive();
                        later.month = later.day;
                        later.time =
                            NaiveTime::from_hms_opt(t.hour(), t.minute(), 0).unwrap_or_default();
                    }
                    *end = Some(later);
                }
                if drop_end {
                    *end = None;
                }
                ui.label(bold(tr("Lieu (facultatif)"), 13.5));
                let hint = tr("Un canal, un jeu, une adresse…");
                emoji::field(ui, "evenement-lieu", place, MAX_EVENT_PLACE, hint);
                CardBody::Event(Meeting {
                    name: name.clone(),
                    about: about.clone(),
                    start: start.secs(),
                    end: end.map_or(0, |e| e.secs()),
                    place: place.clone(),
                })
            }
        };
        let in_order = match &body {
            CardBody::Event(e) => e.end == 0 || e.end > e.start,
            CardBody::Poll(_) => true,
        };
        let ready = body.sanitized().filter(|_| in_order);
        let ok = buttons(ui, tr("Envoyer"), ready.is_some(), keep);
        ready.filter(|_| ok)
    }
}

// ---------------------------------------------------------------------------
// Affichage
// ---------------------------------------------------------------------------

/// Mes choix `mine` une fois `clicked` cliqué.
fn toggled(mut mine: Vec<u8>, multiple: bool, clicked: u8) -> Vec<u8> {
    if mine.contains(&clicked) {
        mine.retain(|c| *c != clicked);
    } else {
        if !multiple {
            mine.clear();
        }
        mine.push(clicked);
    }
    mine
}

/// Pseudos de ceux qui ont choisi, ou une invitation à le faire.
fn voters(names: &[String]) -> String {
    if names.is_empty() {
        return tr("Personne pour l'instant").to_string();
    }
    names.join(", ")
}

/// Un sondage ou un évènement dans la discussion. Rend le message à envoyer
/// au serveur si on y répond.
pub fn show(ui: &mut egui::Ui, id: u64, card: &Card, me: &str, may_end: bool) -> Option<ClientMsg> {
    let p = pal();
    let mut out = None;
    let width = ui.available_width().min(440.0);
    ui.add_space(2.0);
    egui::Frame::new()
        .fill(mix(p.chat, p.raised, 0.7))
        .stroke(egui::Stroke::new(1.0_f32, p.line))
        .corner_radius(12)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(width - 26.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            out = match &card.body {
                CardBody::Poll(poll) => show_poll(ui, id, card, poll, me, may_end),
                CardBody::Event(event) => show_event(ui, id, card, event, me),
            };
        });
    out
}

fn show_poll(
    ui: &mut egui::Ui,
    id: u64,
    card: &Card,
    poll: &Poll,
    me: &str,
    may_end: bool,
) -> Option<ClientMsg> {
    let p = pal();
    let mut out = None;
    let closed = card.closed(now());
    let voted = card.locked(me);
    let open = !closed && !voted;
    // Ce que j'ai coché sans avoir encore voté.
    let key = egui::Id::new(("choix-sondage", id));
    let mut picks: Vec<u8> = if open {
        ui.data(|d| d.get_temp(key)).unwrap_or_default()
    } else {
        Vec::new()
    };
    emoji::paragraph(ui, &poll.question, 15.5, p.strong);
    let help = if closed {
        tr("Sondage terminé")
    } else if voted {
        tr("Tu as voté")
    } else if poll.multiple {
        tr("Choisis une ou plusieurs réponses, puis vote. Ton vote sera définitif.")
    } else {
        tr("Choisis une réponse, puis vote. Ton vote sera définitif.")
    };
    ui.label(RichText::new(help).color(p.dim).size(13.0));
    let total = card.voters();
    let best = card.votes.iter().map(|v| v.by.len()).max().unwrap_or(0);
    for (i, answer) in poll.answers.iter().enumerate() {
        let Some(votes) = card.votes.get(i) else {
            continue;
        };
        let n = votes.by.len();
        let picked = picks.contains(&(i as u8));
        let mine = picked || votes.by.iter().any(|b| b == me);
        let share = n as f32 / total.max(1) as f32;
        let size = egui::vec2(ui.available_width(), 34.0);
        let sense = if open {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(size, sense);
        let hot = r.hovered() && open;
        ui.painter()
            .rect_filled(rect, 8.0, if hot { p.hover } else { p.raised });
        // La barre avance en douceur quand un vote arrive.
        let share =
            ui.ctx()
                .animate_value_with_time(egui::Id::new(("sondage", id, i)), share, 0.25);
        if share > 0.0 {
            let mut bar = rect;
            bar.set_width((rect.width() * share).max(8.0));
            let ahead = mine || (closed && n == best);
            let color = if ahead { p.accent } else { p.dim };
            ui.painter().rect_filled(
                bar,
                8.0,
                color.gamma_multiply(if ahead { 0.38 } else { 0.22 }),
            );
        }
        let y = rect.center().y;
        let spot = egui::pos2(rect.left() + 18.0, y);
        if mine {
            icons::paint(ui.painter(), icons::DONE, spot, 19.0, p.accent);
        } else if open {
            let line = egui::Stroke::new(1.5_f32, p.dim);
            ui.painter().circle_stroke(spot, 7.0, line);
        }
        let percent = (n as f32 / total.max(1) as f32 * 100.0).round();
        let right = ui.painter().text(
            egui::pos2(rect.right() - 12.0, y),
            egui::Align2::RIGHT_CENTER,
            format!("{percent} %"),
            egui::FontId::proportional(13.0),
            if mine { p.strong } else { p.dim },
        );
        let left = if mine || open { 36.0 } else { 12.0 };
        let at = egui::pos2(rect.left() + left, y);
        let font = egui::FontId::proportional(14.0);
        emoji::paint_line(ui, at, answer, font, p.text, right.left() - at.x - 8.0);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, open, answer));
        let r = if open {
            r.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            r
        };
        let clicked = r.clicked();
        emoji::tip(r, format!("{n} · {}", voters(&votes.names)));
        if clicked {
            picks = toggled(picks, poll.multiple, i as u8);
            ui.data_mut(|d| d.insert_temp(key, picks.clone()));
        }
    }
    ui.horizontal(|ui| {
        let mut text = match total {
            0 => tr("Aucun vote").to_string(),
            1 => tr("1 vote").to_string(),
            n => tf!("{} votes", n),
        };
        if card.ends > 0 && !closed {
            let left = (card.ends - now()).min(u64::from(u32::MAX)) as u32;
            text.push_str(" · ");
            text.push_str(&tf!("encore {}", marks::human(left)));
            let step = if left <= 60 { 1 } else { 20 };
            ui.ctx().request_repaint_after(Duration::from_secs(step));
        }
        ui.label(RichText::new(text).color(p.dim).size(13.0));
        if closed {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if open {
                let ready = !picks.is_empty();
                let ink = if ready { theme::INK } else { p.dim };
                let fill = if ready { p.accent } else { p.raised };
                let button = egui::Button::new(bold(tr("Voter"), 13.0).color(ink));
                if tinted(ui, ready, fill, button).clicked() {
                    out = Some(ClientMsg::Vote {
                        id,
                        choices: std::mem::take(&mut picks),
                    });
                    ui.data_mut(|d| d.remove::<Vec<u8>>(key));
                }
            }
            if may_end {
                let tip = tr("Plus personne ne pourra voter");
                if ui.small_button(tr("Terminer")).on_hover_text(tip).clicked() {
                    out = Some(ClientMsg::ClosePoll { id });
                }
            }
        });
    });
    out
}

fn show_event(
    ui: &mut egui::Ui,
    id: u64,
    card: &Card,
    event: &Meeting,
    me: &str,
) -> Option<ClientMsg> {
    let p = pal();
    let mut out = None;
    let now = now();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        // Feuillet de calendrier.
        let (leaf, _) = ui.allocate_exact_size(egui::vec2(46.0, 50.0), egui::Sense::hover());
        ui.painter().rect_filled(leaf, 9.0, p.raised);
        let mut band = leaf;
        band.set_height(17.0);
        let round = egui::CornerRadius {
            nw: 9,
            ne: 9,
            sw: 0,
            se: 0,
        };
        ui.painter()
            .rect_filled(band, round, theme::solid(p.accent));
        if let Some(t) = local(event.start) {
            let month = short(tr(MONTHS[t.month0() as usize]));
            let small = egui::FontId::new(10.5, egui::FontFamily::Name("bold".into()));
            let large = egui::FontId::new(20.0, egui::FontFamily::Name("bold".into()));
            let middle = egui::Align2::CENTER_CENTER;
            let painter = ui.painter();
            painter.text(
                band.center(),
                middle,
                month.to_uppercase(),
                small,
                theme::INK,
            );
            let at = egui::pos2(leaf.center().x, leaf.bottom() - 16.0);
            painter.text(at, middle, t.day(), large, p.strong);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            emoji::paragraph(ui, &event.name, 15.5, p.strong);
            let over = now >= event.end.max(event.start + 3600);
            let state = if over {
                Some((tr("Terminé"), p.dim))
            } else if now >= event.start {
                Some((tr("En cours"), p.green))
            } else {
                None
            };
            let text = when(event.start, event.end);
            ui.label(icons::text_sized(icons::RECENT, &text, 12.5, Some(p.text)));
            if let Some((text, color)) = state {
                ui.label(bold(text, 13.0).color(color));
            }
            if !event.place.is_empty() {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let icon = icons::text_sized(icons::PLACE, "", 12.5, Some(p.dim));
                    ui.label(icon);
                    ui.vertical(|ui| emoji::rich(ui, &event.place, 12.5, p.text));
                });
            }
        });
    });
    if !event.about.is_empty() {
        emoji::rich(ui, &event.about, 13.5, p.text);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let answers = [tr("Je participe"), tr("Peut-être"), tr("Je ne viens pas")];
        for (i, label) in answers.into_iter().enumerate() {
            let Some(votes) = card.votes.get(i) else {
                continue;
            };
            let mine = votes.by.iter().any(|b| b == me);
            let text = format!("{label}  {}", votes.by.len());
            let ink = if mine { theme::INK } else { p.text };
            let fill = if mine { p.accent } else { p.raised };
            let button = egui::Button::new(RichText::new(text).color(ink).size(13.0));
            let r = tinted(ui, true, fill, button);
            let clicked = r.clicked();
            emoji::tip(r, voters(&votes.names));
            if clicked {
                out = Some(ClientMsg::Vote {
                    id,
                    choices: toggled(card.choices_of(me), false, i as u8),
                });
            }
        }
    });
    let mut coming = Vec::new();
    for i in [GOING, MAYBE] {
        if let Some(votes) = card
            .votes
            .get(usize::from(i))
            .filter(|v| !v.names.is_empty())
        {
            coming.push(if i == GOING {
                tf!("Participent : {}", votes.names.join(", "))
            } else {
                tf!("Peut-être : {}", votes.names.join(", "))
            });
        }
    }
    if !coming.is_empty() {
        emoji::paragraph(ui, &coming.join(" · "), 12.0, p.dim);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_adds_replaces_or_removes_a_choice() {
        assert_eq!(toggled(vec![1], false, 1), Vec::<u8>::new());
        assert_eq!(toggled(vec![1], false, 2), [2]);
        assert_eq!(toggled(vec![1], true, 2), [1, 2]);
        assert_eq!(toggled(vec![], true, 0), [0]);
    }

    #[test]
    fn a_moment_is_the_hour_that_was_chosen() {
        let mut m = Moment::from_now(1);
        m.day = NaiveDate::from_ymd_opt(2027, 1, 15).unwrap();
        m.time = NaiveTime::from_hms_opt(20, 45, 0).unwrap();
        let back = local(m.secs()).unwrap();
        assert_eq!(
            back.format("%Y-%m-%d %H:%M").to_string(),
            "2027-01-15 20:45"
        );
        let text = when(m.secs(), m.secs() + 3600);
        assert!(text.ends_with(", 20:45 – 21:45"), "{text}");
    }
}

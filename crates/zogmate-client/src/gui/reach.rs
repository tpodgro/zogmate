//! À qui se montre un partage d'écran : à tout le serveur, ou seulement à son
//! canal (protocole 40).
//!
//! Montré à tout le serveur depuis un canal privé, il se regarde sans voir son
//! auteur dans la liste : les autres n'en connaissent que le pseudo, jamais le
//! canal. Depuis un canal fermé, on part toujours de « Mon canal ».

use super::alerts::Go;
use super::flame::Mood;
use super::i18n::tr;
use super::look::{self, Stir};
use super::theme::{self, pal};
use super::{Action, App, ServerView, emoji, form, motion, tree};
use eframe::egui::{self, Color32, FontId};
use std::collections::HashSet;
use zogmate_proto::{ChannelId, ClientId, ClientInfo, ClientMsg, OpenShare, Reach, rights};

/// Les partages dont l'auteur a choisi la portée.
#[derive(Default)]
pub struct Reaches {
    open: Vec<OpenShare>,
    narrow: HashSet<ClientId>,
}

impl Reaches {
    pub fn new(open: Vec<OpenShare>, narrow: Vec<ClientId>) -> Self {
        let narrow = narrow.into_iter().collect();
        Self { open, narrow }
    }

    /// Ce que cette personne a choisi, si elle a choisi.
    pub fn of(&self, id: ClientId) -> Option<Reach> {
        if self.open.iter().any(|s| s.sharer == id) {
            Some(Reach::Server)
        } else {
            self.narrow.contains(&id).then_some(Reach::Channel)
        }
    }
}

/// Ce que dit chaque choix à celui qui partage.
fn hint(v: &ServerView, reach: Reach) -> &'static str {
    let here = v.my_channel();
    match reach {
        Reach::Channel => tr("Seulement ceux qui sont ici avec toi"),
        Reach::Server if v.in_private(here) => {
            tr("Tous voient ton pseudo et ton partage, jamais le nom du canal")
        }
        Reach::Server if v.is_closed(here) => {
            tr("Même ceux qui ne peuvent pas entrer dans ce canal")
        }
        Reach::Server => tr("Tous ceux qui sont connectés"),
    }
}

/// La ligne où l'on choisit.
pub fn choice(ui: &mut egui::Ui, v: &ServerView, reach: &mut Reach) -> bool {
    let kinds = [
        (Reach::Server, tr("Tout le serveur")),
        (Reach::Channel, tr("Mon canal")),
    ];
    let hint = hint(v, *reach);
    form::pick(ui, tr("Qui peut le voir"), hint, reach, &kinds)
}

/// Ce que veut dire « Partager les voix de mon canal » avec cette portée.
pub fn voices_hint(v: &ServerView, reach: Option<Reach>) -> &'static str {
    if reach == Some(Reach::Server) && v.is_closed(v.my_channel()) {
        tr("Ceux qui ne peuvent pas entrer ici n'entendent que toi")
    } else {
        tr("Ceux qui regardent d'un autre canal vous entendent")
    }
}

impl ServerView {
    /// Ce canal est-il privé, ou dans un canal privé ?
    pub fn in_private(&self, channel: ChannelId) -> bool {
        let up = |id: &ChannelId| self.channels.get(id).and_then(|c| c.parent);
        // Une boucle de parents ne doit pas nous retenir.
        std::iter::successors(Some(channel), up)
            .take(self.channels.len() + 1)
            .any(|id| self.hides(id))
    }

    /// Ce canal est-il privé, verrouillé ou protégé par un mot de passe ?
    pub fn is_closed(&self, channel: ChannelId) -> bool {
        self.lock(channel).is_some()
            || self.channels.get(&channel).is_some_and(|c| c.has_password)
            || self.in_private(channel)
    }

    /// La portée choisie par cette personne pour son partage.
    pub fn reach_of(&self, id: ClientId) -> Option<Reach> {
        self.reaches.as_ref()?.of(id)
    }

    /// Puis-je regarder le partage de cette personne ?
    pub fn may_watch(&self, c: &ClientInfo) -> bool {
        let near = c.channel == self.my_channel();
        match self.reach_of(c.id) {
            Some(Reach::Server) if !near => self.may(rights::WATCH),
            Some(_) => near && self.may_in(c.channel, rights::WATCH),
            None => self.may_visit(c.channel),
        }
    }

    /// Pourquoi le serveur vient de me retirer ce partage.
    pub fn ended_text(&self, sharer: ClientId) -> &'static str {
        let mine = self.my_channel();
        let near = self.clients.get(&sharer).is_some_and(|c| c.channel == mine);
        if !near && self.reach_of(sharer) == Some(Reach::Channel) {
            tr("Ce stream est réservé à son canal.")
        } else {
            tr("Tu n'as plus accès au canal de ce partage.")
        }
    }

    /// Partages montrés à tout le serveur par des personnes que je ne vois pas.
    pub fn unseen_shares(&self) -> impl Iterator<Item = &OpenShare> {
        let open = self.reaches.iter().flat_map(|r| &r.open);
        open.filter(|s| s.sharer != self.me && !self.clients.contains_key(&s.sharer))
    }

    /// Un partage montré à tous depuis un canal que je ne vois pas.
    pub fn unseen_share(&self, id: ClientId) -> Option<&OpenShare> {
        self.unseen_shares().find(|s| s.sharer == id)
    }
}

impl App {
    /// La portée proposée pour un nouveau partage. Depuis un canal fermé, rien ne
    /// sort sans qu'on le demande.
    pub(super) fn first_reach(&self) -> Reach {
        let closed = self
            .view
            .as_ref()
            .is_some_and(|v| v.is_closed(v.my_channel()));
        if closed || self.settings.share_to_channel {
            Reach::Channel
        } else {
            Reach::Server
        }
    }

    /// Retient ce choix pour les prochains partages. Fait dans un canal fermé, il
    /// ne vaut que pour cette fois.
    pub(super) fn keep_reach(&mut self, reach: Reach) {
        let Some(v) = &self.view else { return };
        if !v.is_closed(v.my_channel()) {
            self.settings.share_to_channel = reach == Reach::Channel;
            self.settings.save();
        }
    }

    /// À joindre à un partage : la portée, et le canal où je la choisis. Rien si
    /// le serveur ne connaît pas ce choix.
    pub(super) fn reach_here(&self, reach: Reach) -> Option<(Reach, ChannelId)> {
        let v = self.view.as_ref()?;
        v.reaches.as_ref().map(|_| (reach, v.my_channel()))
    }

    /// Change à qui se montre mon partage, sans le couper.
    pub(super) fn set_share_reach(&mut self, reach: Reach) {
        let Some((reach, channel)) = self.reach_here(reach) else {
            return;
        };
        let Some(sharing) = self.stage.sharing.as_mut() else {
            return;
        };
        if sharing.reach == reach {
            return;
        }
        sharing.reach = reach;
        self.keep_reach(reach);
        self.send(ClientMsg::SetShareReach { reach, channel });
    }

    /// Le serveur vient de dire à qui se montre chaque partage.
    pub(super) fn reaches_changed(&mut self, now: Reaches) {
        let Some(v) = &mut self.view else { return };
        let (me, mine) = (v.me, v.my_channel());
        let before = v.reaches.replace(now).unwrap_or_default();
        // Prévient ceux d'un canal fermé dont quelqu'un ouvre son partage.
        if v.is_closed(mine) {
            let opened: Vec<String> = v
                .clients
                .values()
                .filter(|c| c.sharing && c.channel == mine && c.id != me)
                .filter(|c| v.reach_of(c.id) == Some(Reach::Server))
                .filter(|c| before.of(c.id) != Some(Reach::Server))
                .map(|c| c.nickname.clone())
                .collect();
            for name in opened {
                v.info(opened_text(&name));
            }
        }
        // Montré à tous par quelqu'un que je ne vois pas, un partage n'a que cette
        // liste pour dire qu'il est fini.
        let over: Vec<ClientId> = v
            .watching
            .iter()
            .copied()
            .filter(|id| !v.clients.contains_key(id) && v.unseen_share(*id).is_none())
            .collect();
        let now = v.reach_of(me);
        for id in over {
            self.unwatch(id);
        }
        let Some(sharing) = self.stage.sharing.as_mut() else {
            return;
        };
        if let Some(now) = now.filter(|n| before.of(me) != Some(*n)) {
            let shut = sharing.reach == Reach::Server && now == Reach::Channel;
            sharing.reach = now;
            if shut {
                let text = tr("Ce canal est fermé : ton partage ne se voit plus que d'ici.");
                self.toast_to(text, false, Go::Chat);
            }
        }
    }
}

/// Ce qu'on dit à ceux d'un canal fermé quand l'un d'eux montre son écran à tous.
pub fn opened_text(name: &str) -> String {
    tf!(
        "{} montre son écran à tout le serveur. Ceux qui ne peuvent pas entrer ici n'entendent pas ta voix.",
        name
    )
}

/// Les partages de personnes que je ne vois pas, sous les canaux.
pub fn unseen(ui: &mut egui::Ui, v: &ServerView, actions: &mut Vec<Action>) {
    let mut all: Vec<&OpenShare> = v.unseen_shares().collect();
    if all.is_empty() || !v.may(rights::WATCH) {
        return;
    }
    let p = pal();
    all.sort_by_key(|s| (s.nickname.to_lowercase(), s.sharer));
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(9.0);
        let head = tr("Partages pour tous").to_uppercase();
        let head = format!("{head} · {}", all.len());
        ui.label(egui::RichText::new(head).size(13.0).color(p.dim));
    });
    for s in all {
        let size = egui::vec2(ui.available_width(), tree::ROW);
        let (_, row) = ui.allocate_space(size);
        let id = egui::Id::new(("partage-pour-tous", s.sharer));
        let r = ui.interact(row, id, egui::Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        let hot = motion::hover(ui, &r);
        if hot > 0.0 {
            let fill = theme::mix(p.panel, p.raised, 0.6 * hot);
            ui.painter().rect_filled(row, 12.0, fill);
        }
        let y = row.center().y;
        let center = egui::pos2(row.left() + 18.0, y);
        let stir = Stir::watching(ui, center, hot);
        let (face, mood) = (v.face(&s.identity), Mood::Calm);
        look::paint_stirred(ui, (center, 13.0), &s.nickname, face, mood, stir);
        let watching = v.watching.contains(&s.sharer);
        let label = tr("ÉCRAN").to_string();
        let galley = ui
            .painter()
            .layout_no_wrap(label, tree::bold(11.0), Color32::PLACEHOLDER);
        let w = galley.size().x + 14.0;
        let corner = egui::pos2(row.right() - 9.0 - w, y - 9.0);
        let pill = egui::Rect::from_min_size(corner, egui::vec2(w, 18.0));
        let (fill, ink) = if watching {
            (theme::ORANGE, theme::INK)
        } else {
            (p.hover, p.strong)
        };
        ui.painter().rect_filled(pill, 9.0, fill);
        let at = pill.center() - galley.size() / 2.0;
        ui.painter().galley(at, galley, ink);
        let at = egui::pos2(row.left() + 38.0, y);
        let room = pill.left() - at.x - 6.0;
        let font = FontId::proportional(14.0);
        emoji::paint_line(ui, at, &s.nickname, font, p.text, room);
        let r = r.on_hover_text(tr(
            "Montre son écran à tout le serveur. Clique pour regarder",
        ));
        if r.clicked() {
            actions.push(Action::Watch(s.sharer));
        }
    }
}

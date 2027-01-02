//! Arborescence des canaux : lignes, personnes, menus et glisser-déposer.

use super::i18n::tr;
use super::lobby::Lobby;
use super::look::Stir;
use super::theme::{self, pal};
use super::twitch;
use super::{Action, DragUser, ServerView, can_move, chat, emoji, icons, pick, profile, user_menu};
use super::{blaze, motion, pace};
use eframe::egui::{self, Color32, FontFamily, FontId};
use std::collections::{BTreeSet, HashSet};
use std::sync::atomic::Ordering;
use zogmate_client::audio::Controls;
use zogmate_proto::rights;
use zogmate_proto::{ChannelId, ChannelInfo, ClientId, ClientInfo, Role};

/// Canal en cours de glisser-déposer (pour le changer de place).
#[derive(Clone, Copy)]
pub struct DragChannel(pub ChannelId);

pub const ROW: f32 = 36.0;
const INDENT: f32 = 14.0;

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub struct Tree<'a> {
    pub v: &'a ServerView,
    pub speaking: &'a HashSet<ClientId>,
    pub me_talking: bool,
    pub controls: &'a Controls,
    /// Il sait qui sursaute.
    lobby: &'a Lobby,
    pub friends: &'a HashSet<String>,
    /// Qui me chuchote en ce moment.
    whisperers: HashSet<ClientId>,
    /// Ceux qui se chuchotent, moi compris.
    aside: HashSet<ClientId>,
    /// Ceux qui viennent de partir, le temps que leur flamme s'éteigne.
    gone: Vec<Gone>,
    /// La place du fond du canal lu, dessiné sous toutes les lignes.
    back: egui::layers::ShapeIdx,
    /// Canaux que j'ai repliés.
    folded: HashSet<ChannelId>,
}

/// Ce qu'un canal replié cache, lui compris.
#[derive(Default, Debug, PartialEq)]
struct Tucked {
    people: usize,
    /// J'y suis.
    mine: bool,
    /// Du nouveau dans l'un de ses sous-canaux.
    news: bool,
}

/// Un canal et tous ses sous-canaux, d'après le parent de chacun.
fn family(
    channels: impl Iterator<Item = (ChannelId, Option<ChannelId>)>,
    root: ChannelId,
) -> HashSet<ChannelId> {
    let channels: Vec<_> = channels.collect();
    let mut found = HashSet::from([root]);
    loop {
        let before = found.len();
        for (id, parent) in &channels {
            if parent.is_some_and(|p| found.contains(&p)) {
                found.insert(*id);
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// Menu ouvert par le bouton « ⋯ » d'un canal.
fn more_id(channel: ChannelId) -> egui::Id {
    egui::Id::new(("menu-canal", channel))
}

impl<'a> Tree<'a> {
    pub fn new(
        ui: &egui::Ui,
        v: &'a ServerView,
        speaking: &'a HashSet<ClientId>,
        me_talking: bool,
        controls: &'a Controls,
        lobby: &'a Lobby,
        friends: &'a HashSet<String>,
    ) -> Self {
        Self {
            v,
            speaking,
            me_talking,
            controls,
            lobby,
            friends,
            whisperers: controls.whisperers(),
            aside: controls.aside(v.me),
            gone: fading(ui.ctx()),
            back: ui.painter().add(egui::Shape::Noop),
            folded: HashSet::new(),
        }
    }

    /// Replie les canaux de ces chemins.
    pub fn folding(mut self, paths: Option<&BTreeSet<String>>) -> Self {
        if let Some(paths) = paths {
            let ids = self.v.channels.keys().copied();
            self.folded = ids
                .filter(|&id| paths.contains(&self.v.channel_path(id)))
                .collect();
        }
        self
    }

    fn tucked(&self, ch: ChannelId) -> Tucked {
        let v = self.v;
        let inside = family(v.channels.values().map(|c| (c.id, c.parent)), ch);
        Tucked {
            people: v.humans().filter(|c| inside.contains(&c.channel)).count(),
            mine: inside.contains(&v.my_channel()),
            news: inside.iter().any(|&c| c != ch && self.news(c)),
        }
    }

    /// Du nouveau que je n'ai pas vu.
    fn news(&self, ch: ChannelId) -> bool {
        let v = self.v;
        v.activity.contains(&ch) || v.logs.get(&ch).is_some_and(|l| l.unread > 0)
    }

    /// A-t-il quelque chose à replier : des sous-canaux, des gens, des oreilles ?
    fn foldable(&self, ch: ChannelId) -> bool {
        let v = self.v;
        v.channels.values().any(|c| c.parent == Some(ch))
            || v.humans_in(ch).next().is_some()
            || v.listening.values().any(|l| *l == ch)
    }

    /// Qui irait dans ce canal si on y déposait cette personne : elle, et avec
    /// elle le groupe choisi dont elle fait partie.
    fn accepts(&self, user: ClientId, ch: ChannelId) -> Vec<ClientId> {
        if self.v.text_only(ch) {
            return Vec::new();
        }
        self.v.elsewhere(&self.v.carried(user), ch)
    }

    /// Les canaux et leurs occupants, puis les partages venus de canaux que je ne
    /// vois pas, et les bots.
    pub fn show_all(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        self.show(ui, None, 0, actions);
        super::reach::unseen(ui, self.v, actions);
        self.bots(ui, actions);
    }

    /// Les bots, hors des canaux : le leur ne change rien à ce qu'ils entendent.
    fn bots(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let v = self.v;
        let mut bots: Vec<_> = v.clients.values().filter(|c| v.is_bot(c)).collect();
        if bots.is_empty() {
            return;
        }
        bots.sort_by_key(|c| (c.nickname.to_lowercase(), c.id));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(9.0);
            let head = format!("{} · {}", tr("Bots").to_uppercase(), bots.len());
            ui.label(egui::RichText::new(head).size(13.0).color(pal().dim));
        });
        for c in bots {
            self.member(ui, c, -INDENT, actions);
        }
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        parent: Option<ChannelId>,
        depth: usize,
        actions: &mut Vec<Action>,
    ) {
        if depth > 12 {
            return;
        }
        let mut children: Vec<&ChannelInfo> = self
            .v
            .channels
            .values()
            .filter(|c| c.parent == parent)
            .collect();
        children.sort_by_key(|c| (c.position, c.id));
        for (rank, ch) in children.iter().enumerate() {
            let indent = depth as f32 * INDENT;
            let top = ui.cursor().top();
            // Fond de tout le bloc (canal et occupants), décidé à la fin.
            let block = ui.painter().add(egui::Shape::Noop);
            self.channel(ui, ch, &children[rank + 1..], indent, actions);
            let folded = self.folded.contains(&ch.id);
            let here = self.v.humans_in(ch.id);
            let gone = self.gone.iter();
            let gone = gone.filter(|g| g.who.channel == ch.id && !self.v.is_bot(&g.who));
            let mut members: Vec<(&ClientInfo, Option<f32>)> = here
                .map(|c| (c, None))
                .chain(gone.map(|g| (&g.who, Some(g.left()))))
                .filter(|_| !folded)
                .collect();
            members.sort_by_key(|(c, left)| (c.nickname.to_lowercase(), left.is_some()));
            for (c, left) in members {
                match left {
                    Some(left) => self.leaving(ui, c, indent, left),
                    None => self.member(ui, c, indent, actions),
                }
            }
            if !folded {
                self.listeners(ui, ch, indent, actions);
            }
            let rect = egui::Rect::from_min_max(
                egui::pos2(ui.max_rect().left() + indent, top),
                egui::pos2(ui.max_rect().right(), ui.cursor().top() - 2.0),
            );
            self.drop_zone(ui, ch, rect, block, actions);
            if !folded {
                self.show(ui, Some(ch.id), depth + 1, actions);
            }
        }
    }

    /// Tout le bloc d'un canal reçoit une personne : son titre comme la ligne
    /// de n'importe lequel de ses occupants.
    fn drop_zone(
        &self,
        ui: &egui::Ui,
        ch: &ChannelInfo,
        rect: egui::Rect,
        block: egui::layers::ShapeIdx,
        actions: &mut Vec<Action>,
    ) {
        let ctx = ui.ctx();
        let Some(user) = egui::DragAndDrop::payload::<DragUser>(ctx) else {
            return;
        };
        let over = ctx
            .pointer_interact_pos()
            .is_some_and(|pos| rect.contains(pos) && ui.clip_rect().contains(pos));
        if !over {
            return;
        }
        let going = self.accepts(user.0, ch.id);
        if going.is_empty() {
            if self.v.text_only(ch.id) {
                ctx.set_cursor_icon(egui::CursorIcon::NotAllowed);
            }
            return;
        }
        let p = pal();
        ui.painter().set(
            block,
            egui::Shape::Rect(egui::epaint::RectShape::new(
                rect,
                9.0,
                theme::mix(p.panel, p.accent, 0.24),
                egui::Stroke::new(1.5_f32, p.accent),
                egui::StrokeKind::Inside,
            )),
        );
        if ctx.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(ctx);
            actions.push(Action::Move(going, ch.id));
        }
    }

    fn channel(
        &self,
        ui: &mut egui::Ui,
        ch: &ChannelInfo,
        next: &[&ChannelInfo],
        indent: f32,
        actions: &mut Vec<Action>,
    ) {
        let (p, v) = (pal(), self.v);
        let manage = v.may(rights::CHANNELS);
        let edit = v.manages(ch.id);
        let mine = v.my_channel() == ch.id;
        let text_only = v.text_only(ch.id);
        let read = v.tab == super::ChatTab::Channel(ch.id);
        let opened = v.opened.contains(&ch.id);
        let open = v.open_channels.contains(&ch.id);
        let listened = v.listening.get(&v.me) == Some(&ch.id);
        let folded = self.folded.contains(&ch.id);
        // Replié, il répond pour tout ce qu'il cache.
        let tucked = if folded {
            self.tucked(ch.id)
        } else {
            Tucked::default()
        };
        let news = self.news(ch.id) || tucked.news;

        // Un administrateur peut saisir un canal pour le changer de place.
        let sense = if manage {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        };
        let width = ui.available_width();
        // Une identité propre à la ligne : sans elle, un clic commencé ici se
        // terminerait sur la personne qui prend sa place quand la liste bouge.
        let (_, rect) = ui.allocate_space(egui::vec2(width, ROW));
        let r = ui.interact(rect, egui::Id::new(("ligne-canal", ch.id)), sense);
        let row = rect.with_min_x(rect.left() + indent);
        if manage {
            r.dnd_set_drag_payload(DragChannel(ch.id));
        }
        let dragging = egui::DragAndDrop::has_any_payload(ui.ctx());
        let hot = motion::hover(ui, &r);
        if read && !dragging {
            // Le fond glisse depuis le canal lu juste avant.
            let id = egui::Id::new("canal-lu");
            blaze::chosen(ui, self.back, (id, ch.id), (row, 12.0), p.raised);
        } else if hot > 0.0 && !dragging {
            let fill = theme::mix(p.panel, p.raised, 0.6 * hot);
            ui.painter().rect_filled(row, 12.0, fill);
        }
        self.reorder(ui, ch, next, &r, row, actions);

        let y = row.center().y;
        let strong = mine || news;
        let ink = if strong {
            p.strong
        } else if r.hovered() || read {
            p.text
        } else {
            p.dim
        };
        let icon = if text_only { icons::TAG } else { icons::VOLUME };
        let tint = if mine || tucked.mine {
            theme::ORANGE
        } else {
            ink
        };
        icons::paint(
            ui.painter(),
            icon,
            egui::pos2(row.left() + 29.0, y),
            18.0,
            tint,
        );
        // Le chevron, à gauche de l'icône : replier ou déplier.
        let foldable = self.foldable(ch.id);
        let chevron = foldable.then(|| {
            let area = egui::Rect::from_min_size(row.min, egui::vec2(20.0, ROW));
            let id = egui::Id::new(("canal-chevron", ch.id));
            let b = ui.interact(area, id, egui::Sense::click());
            let tint = if b.hovered() { p.strong } else { p.dim };
            let turn = motion::toward(ui.ctx(), id, !folded, motion::NORMAL);
            let at = egui::pos2(row.left() + 11.0, y);
            icons::chevron(ui.painter(), at, motion::glide(turn), tint);
            b.on_hover_text(if folded {
                tr("Déplier")
            } else {
                tr("Replier")
            })
        });
        if chevron.as_ref().is_some_and(|b| b.clicked()) {
            actions.push(Action::Fold(ch.id, !folded));
        }
        // À droite, du bord vers le nom : places, personnes cachées, cadenas, écoute ouverte.
        let mut right = row.right() - 10.0;
        if let Some(max) = ch.max_clients.filter(|_| !text_only) {
            let n = v.humans_in(ch.id).count();
            let r = ui.painter().text(
                egui::pos2(right, y),
                egui::Align2::RIGHT_CENTER,
                format!("{n}/{max}"),
                FontId::proportional(13.0),
                p.dim,
            );
            right = r.left() - 6.0;
        }
        let own = v.humans_in(ch.id).count();
        // Les places disent déjà combien ils sont, sauf dans les sous-canaux.
        let told = ch.max_clients.is_some() && !text_only && tucked.people == own;
        if tucked.people > 0 && !told {
            let r = ui.painter().text(
                egui::pos2(right, y),
                egui::Align2::RIGHT_CENTER,
                tucked.people.to_string(),
                FontId::proportional(13.0),
                p.dim,
            );
            let at = egui::pos2(r.left() - 11.0, y);
            icons::paint(ui.painter(), icons::PEOPLE, at, 15.0, p.dim);
            right = at.x - 13.0;
        }
        // Au survol : entrer et autres actions, sans double clic ni clic droit.
        let over = !dragging && ui.rect_contains_pointer(row);
        let mut enter = None;
        let mut watch = None;
        let mut more = None;
        if over || egui::Popup::is_id_open(ui.ctx(), more_id(ch.id)) {
            let mut spot = |id: &'static str, icon: &str, tip: &str| {
                let at = egui::pos2(right - 9.0, y);
                let area = egui::Rect::from_center_size(at, egui::Vec2::splat(24.0));
                let b = ui.interact(area, egui::Id::new((id, ch.id)), egui::Sense::click());
                if b.hovered() {
                    ui.painter()
                        .rect_filled(area, 6.0, theme::mix(p.hover, p.accent, 0.35));
                }
                let tint = if b.hovered() { p.strong } else { p.text };
                icons::paint(ui.painter(), icon, at, 17.0, tint);
                right -= 26.0;
                b.on_hover_text(tip)
            };
            more = Some(spot("canal-plus", icons::MORE, tr("Autres actions")));
            if !text_only && !mine {
                enter = Some(spot(
                    "canal-entrer",
                    icons::JOIN,
                    tr("Entrer dans le canal"),
                ));
            }
            if v.may_watch_game(ch.id) {
                let tip = tr("Regarder la partie sans entrer dans le canal");
                watch = Some(spot("canal-partie", icons::EYE, tip));
            }
        }
        if enter.as_ref().is_some_and(|b| b.clicked()) {
            actions.push(Action::Join(ch.id));
        }
        if watch.as_ref().is_some_and(|b| b.clicked()) {
            actions.push(Action::WatchGame(ch.id));
        }
        let on_button = [&enter, &watch, &more, &chevron]
            .into_iter()
            .flatten()
            .any(|b| b.contains_pointer());
        let mut mark = |icon: &str, tint: Color32| {
            icons::paint(ui.painter(), icon, egui::pos2(right - 7.0, y), 15.0, tint);
            right -= 19.0;
        };
        if let Some(game) = v.game_in(ch.id) {
            mark(super::games::icon(game.kind), p.accent);
        }
        if ch.has_password {
            mark(icons::LOCK, p.dim);
        }
        // Le cadenas parle du canal, pas de mon rôle : un rôle qui n'entre nulle
        // part en mettrait sur des canaux ouverts à tous.
        let shut = v.locked_out(ch.id);
        let locked = v.lock(ch.id).is_some() || v.banned_from(ch.id);
        if locked {
            mark(icons::LOCKED, if shut { p.red } else { p.gold });
        }
        if v.quiet(ch.id) {
            mark(icons::QUIET, p.dim);
        }
        let silence = v.silence(ch.id);
        if silence.voice {
            mark(icons::MIC_OFF, p.dim);
        }
        if open {
            mark(icons::HEARING, if listened { p.accent } else { p.dim });
        }
        let font = if strong {
            bold(14.5)
        } else {
            FontId::proportional(14.5)
        };
        let left = row.left() + 45.0;
        let room = right - left - if news { 16.0 } else { 0.0 };
        let name = emoji::paint_line(ui, egui::pos2(left, y), &ch.name, font, ink, room);
        // Du nouveau que je n'ai pas vu : un point à côté du nom.
        if news {
            let id = egui::Id::new(("nouveau", ch.id));
            let born = motion::appears(ui.ctx(), id, motion::AMPLE).map_or(1.0, motion::bounce);
            let at = egui::pos2(name.right() + 10.0, y);
            ui.painter().circle_filled(at, 4.0 * born, p.accent);
        }

        let how = if text_only {
            tr("Canal textuel : clique pour le lire et y écrire")
        } else if mine {
            tr("Tu es ici. Clique pour voir sa discussion")
        } else {
            tr("Clique pour lire sa discussion, double-clique pour y entrer")
        };
        let mut hint = how.to_string();
        if listened {
            hint.push('\n');
            hint.push_str(tr("Tu écoutes ce canal sans y être"));
        } else if open && !mine {
            hint.push('\n');
            hint.push_str(tr(
                "Écoute ouverte : clic droit pour l'écouter sans y entrer",
            ));
        }
        if ch.has_password {
            hint.push('\n');
            hint.push_str(tr("Protégé par un mot de passe"));
        }
        if locked || shut {
            hint.push('\n');
            hint.push_str(if shut {
                v.why_locked_out(ch.id)
            } else if v.hides(ch.id) {
                tr("Canal privé : les autres ne le voient pas, ni ceux qui y sont")
            } else {
                tr("Canal privé, où tu peux entrer")
            });
        }
        if let Some(game) = v.game_in(ch.id) {
            hint.push('\n');
            let name = super::games::name(game.kind);
            hint.push_str(&tf!("Jeu en cours : {} ({} joueurs)", name, game.players));
        }
        if v.quiet(ch.id) {
            hint.push('\n');
            hint.push_str(tr("Ne pas déranger : pas de poke venu d'un autre canal"));
        } else if v.no_whispers.as_ref().is_some_and(|n| n.contains(&ch.id)) {
            hint.push('\n');
            hint.push_str(tr("Pas de chuchotements venus d'un autre canal"));
        }
        if silence.text {
            hint.push('\n');
            hint.push_str(tr("Les messages sont désactivés dans ce canal"));
        }
        if silence.voice {
            hint.push('\n');
            hint.push_str(tr("La voix est désactivée dans ce canal"));
        }
        let r = if dragging {
            r
        } else {
            let topic = if ch.topic.is_empty() {
                hint
            } else {
                format!("{}\n{hint}", ch.topic)
            };
            emoji::tip(r, topic)
        };
        if !on_button && pressed_twice(ui, &r, PRESSED, ch.id) {
            actions.push(Action::Join(ch.id));
        }
        // Un simple clic l'ouvre, même si la souris a glissé de quelques
        // points (un administrateur peut alors avoir commencé à le déplacer).
        let let_go = r.clicked() || (r.drag_stopped() && r.contains_pointer());
        if let_go
            && ui
                .data(|d| d.get_temp::<Press>(egui::Id::new(PRESSED)))
                .is_some_and(|p| p.0 == ch.id)
        {
            actions.push(Action::Read(ch.id));
        }
        let mut menu = |ui: &mut egui::Ui| {
            // Chaque entrée tient sur une ligne.
            ui.set_width(264.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            if !text_only
                && !mine
                && icons::item(ui, icons::JOIN, tr("Entrer dans le canal")).clicked()
            {
                actions.push(Action::Join(ch.id));
                ui.close();
            }
            if icons::item(ui, icons::FORUM, tr("Lire la discussion")).clicked() {
                actions.push(Action::Read(ch.id));
                ui.close();
            }
            if opened && !mine && icons::item(ui, icons::CLOSE, tr("Fermer l'onglet")).clicked() {
                actions.push(Action::Unread(ch.id));
                ui.close();
            }
            if open && !mine {
                let (label, to) = if listened {
                    (tr("Arrêter d'écouter"), None)
                } else {
                    (tr("Écouter ce canal"), Some(ch.id))
                };
                if icons::item(ui, icons::HEARING, label)
                    .on_hover_text(tr("Écoute ce canal (et regarde ses partages d'écran) en restant dans le tien. On ne t'y entend pas."))
                    .clicked()
                {
                    actions.push(Action::Listen(to));
                    ui.close();
                }
            }
            if v.may_watch_game(ch.id)
                && icons::item(ui, icons::EYE, tr("Regarder la partie")).clicked()
            {
                actions.push(Action::WatchGame(ch.id));
                ui.close();
            }
            if mine && v.briefs.is_some() && v.afk.1 != Some(ch.id) {
                let label = match v.game_in(ch.id) {
                    Some(_) => tr("Voir la partie"),
                    None => tr("Jouer à un jeu"),
                };
                if icons::item(ui, icons::GAMEPAD, label).clicked() {
                    actions.push(Action::Games);
                    ui.close();
                }
            }
            ui.separator();
            if foldable {
                let (icon, label) = if folded {
                    (icons::FOLDER_OPEN, tr("Déplier"))
                } else {
                    (icons::FOLDER, tr("Replier"))
                };
                if icons::item(ui, icon, label).clicked() {
                    actions.push(Action::Fold(ch.id, !folded));
                    ui.close();
                }
            }
            for (icon, label, fold) in [
                (icons::FOLDER, tr("Tout replier"), true),
                (icons::FOLDER_OPEN, tr("Tout déplier"), false),
            ] {
                if icons::item(ui, icon, label).clicked() {
                    actions.push(Action::FoldAll(fold));
                    ui.close();
                }
            }
            let create = v.may(rights::CREATE | rights::CHANNELS);
            if edit || create {
                ui.separator();
            }
            if edit && !text_only
                && icons::check(ui, icons::HEARING, tr("Écoute ouverte"), open)
                    .on_hover_text(tr("Tout le monde peut écouter ce canal depuis un autre canal, sans le rejoindre (pratique pendant un stream)."))
                    .clicked()
                {
                    actions.push(Action::SetOpenListen(ch.id, !open));
                    ui.close();
                }
            if edit {
                v.rule_menu(ui, ch.id, actions);
            }
            if edit && icons::item(ui, icons::EDIT, tr("Régler le canal")).clicked() {
                actions.push(Action::EditChannel(ch.id));
                ui.close();
            }
            if v.developer {
                super::copy_id(ui, ch.id);
            }
            if create && icons::item(ui, icons::ADD, tr("Créer un sous-canal")).clicked() {
                actions.push(Action::CreateSub(ch.id));
                ui.close();
            }
            if v.may_delete(ch.id)
                && icons::danger(ui, icons::DELETE, tr("Supprimer le canal")).clicked()
            {
                actions.push(Action::DeleteChannel(ch.id));
                ui.close();
            }
        };
        if let Some(more) = &more {
            egui::Popup::menu(more).id(more_id(ch.id)).show(&mut menu);
        }
        r.context_menu(menu);
    }

    /// Canal glissé au-dessus de celui-ci : le tiers haut le place avant, le
    /// tiers bas après, le milieu en fait un sous-canal.
    fn reorder(
        &self,
        ui: &egui::Ui,
        ch: &ChannelInfo,
        next: &[&ChannelInfo],
        r: &egui::Response,
        row: egui::Rect,
        actions: &mut Vec<Action>,
    ) {
        // `dnd_release_payload` viderait aussi le dépôt d'une personne.
        if !egui::DragAndDrop::has_payload_of_type::<DragChannel>(ui.ctx()) {
            return;
        }
        let Some(pos) = ui.ctx().pointer_interact_pos() else {
            return;
        };
        let t = (pos.y - row.top()) / row.height();
        let zone = if t < 0.3 {
            0
        } else if t > 0.7 {
            2
        } else {
            1
        };
        let stroke = egui::Stroke::new(2.0_f32, pal().accent);
        if r.dnd_hover_payload::<DragChannel>()
            .is_some_and(|d| d.0 != ch.id)
        {
            match zone {
                0 => ui.painter().hline(row.x_range(), row.top(), stroke),
                2 => ui.painter().hline(row.x_range(), row.bottom(), stroke),
                _ => ui
                    .painter()
                    .rect_stroke(row, 8.0, stroke, egui::StrokeKind::Inside),
            };
        }
        if let Some(d) = r.dnd_release_payload::<DragChannel>()
            && d.0 != ch.id
        {
            let (parent, before) = match zone {
                0 => (ch.parent, Some(ch.id)),
                // « Après » ce canal : avant le suivant (autre que celui qu'on déplace).
                2 => (ch.parent, next.iter().map(|c| c.id).find(|&id| id != d.0)),
                _ => (Some(ch.id), None),
            };
            actions.push(Action::MoveChannel {
                channel: d.0,
                parent,
                before,
            });
        }
    }

    fn member(&self, ui: &mut egui::Ui, c: &ClientInfo, indent: f32, actions: &mut Vec<Action>) {
        let (p, v) = (pal(), self.v);
        let is_me = c.id == v.me;
        let talking = if is_me {
            self.me_talking
        } else {
            self.speaking.contains(&c.id)
        };
        let bot = v.is_bot(c);
        let can_watch = v.may_watch(c);
        // On glisse quelqu'un vers un autre canal si on a le droit de le
        // déplacer ; se glisser soi-même revient à y entrer.
        let movable = is_me || !bot && can_move(v, c);
        let sense = if movable {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        };
        let width = ui.available_width();
        // Qui arrive : la ligne s'ouvre, puis sa flamme prend.
        let came = motion::since(ui.ctx(), arrival(c.id), motion::KINDLE);
        let tall = came.map_or(1.0, |k| motion::glide(k * 2.2));
        let (_, rect) = ui.allocate_space(egui::vec2(width, ROW * tall));
        let r = ui.interact(rect, egui::Id::new(("ligne-personne", c.id)), sense);
        if movable {
            r.dnd_set_drag_payload(DragUser(c.id));
        }
        let carried = egui::DragAndDrop::payload::<DragUser>(ui.ctx())
            .is_some_and(|d| d.0 == c.id || v.grouped(d.0) && v.carried(d.0).contains(&c.id));
        let dragging = egui::DragAndDrop::has_any_payload(ui.ctx());
        let shown = came.map_or(1.0, |k| ((k - 0.25) / 0.5).clamp(0.0, 1.0));
        let fade = if carried { 0.35 } else { shown };
        let row = rect.with_min_x(rect.left() + indent + 16.0);
        let hot = motion::hover(ui, &r);
        if hot > 0.0 && !dragging {
            let fill = theme::mix(p.panel, p.raised, 0.6 * hot);
            ui.painter().rect_filled(row, 12.0, fill);
        }
        let y = row.center().y;
        let center = egui::pos2(row.left() + 18.0, y);
        let picked = v.picked.contains(&c.id);
        if picked {
            let fill = theme::mix(p.panel, p.accent, 0.18).gamma_multiply(fade);
            let line = egui::Stroke::new(1.5_f32, p.accent.gamma_multiply(fade));
            let inside = egui::StrokeKind::Inside;
            ui.painter().rect(row, 12.0, fill, line, inside);
        }
        // Un chuchotement en cours : la ligne des deux personnes se teinte.
        let aside = self.aside.contains(&c.id);
        if aside {
            let fill = theme::mix(p.panel, theme::ORANGE, 0.2).gamma_multiply(fade);
            ui.painter().rect_filled(row, 12.0, fill);
        }
        let painter = ui.painter();
        let level = if talking {
            super::lobby::level(self.controls, c.id, is_me)
        } else {
            0.0
        };
        let mood = super::lobby::mood_of(c, v.away(c, talking), talking);
        let face = v.face(&c.identity);
        let id = egui::Id::new(("flamme", c.id));
        let mut stir = Stir::watching(ui, center, hot).settling(ui.ctx(), id, mood);
        if let Some(k) = came {
            stir.life = motion::glide((k - 0.15) / 0.85).max(0.02);
        }
        // Un poke la fait sursauter, qu'elle parle ou non.
        let startle = self.lobby.startled(c.id);
        let place = (center, 13.0);
        if talking {
            let stir = Stir::default().startled(startle);
            super::look::paint_with(ui, place, &c.nickname, face, mood, Some(level), stir);
        } else {
            let stir = stir.startled(startle);
            super::look::paint_stirred(ui, place, &c.nickname, face, mood, stir);
        }
        if carried {
            painter.circle_filled(center, 13.0, p.panel.gamma_multiply(0.65));
        }
        if picked {
            pick::badge(painter, center + egui::vec2(9.0, -8.0), 6.5);
        }
        // États à droite : micro et son d'abord, toujours à la même place.
        let mut right = row.right() - 9.0;
        let mut states: Vec<&str> = Vec::new();
        let mut mark = |icon: &str, tint: Color32| {
            icons::paint(
                painter,
                icon,
                egui::pos2(right - 8.0, y),
                16.0,
                tint.gamma_multiply(fade),
            );
            right -= 20.0;
        };
        // Un bot n'a ni micro ni son : inutile de les dire coupés.
        if c.deafened && !bot {
            mark(icons::HEADSET_OFF, p.red);
            states.push(tr("Son coupé : n'entend personne"));
        }
        if v.muzzled.contains(&c.id) {
            mark(icons::MIC_OFF, p.gold);
            states.push(tr("Rendu muet par un modérateur"));
        } else if c.muted && !bot {
            mark(icons::MIC_OFF, p.red);
            states.push(tr("Micro coupé"));
        }
        if v.asleep.contains(&c.id) && !talking {
            mark(icons::MOON, p.dim);
            states.push(tr("Endormi : inactif depuis plus de 5 minutes"));
        }
        // Qui regarde un stream : en couleur si c'est le mien.
        let eye = v.eye_tip(c.id);
        if let Some(tip) = &eye {
            let mine = v.eye_of(c.id) == Some(true);
            mark(icons::EYE, if mine { p.accent } else { p.dim });
            states.push(tip);
        }
        if self.whisperers.contains(&c.id)
            || (is_me && self.controls.whispering.load(Ordering::Relaxed))
        {
            mark(icons::WHISPER, p.accent);
            states.push(tr("Chuchote en ce moment"));
        }
        let key = v.key_of(c);
        let ink = v.role_color(key).gamma_multiply(fade);
        if v.role_icon(key)
            .paint(ui, egui::pos2(right - 8.0, y), 16.0, ink)
        {
            right -= 20.0;
        }
        let mut mark = |icon: &str, color: Color32| {
            icons::paint(
                painter,
                icon,
                egui::pos2(right - 8.0, y),
                16.0,
                color.gamma_multiply(fade),
            );
            right -= 20.0;
        };
        if c.role != Role::Admin && v.is_boss(c.channel, &c.identity) {
            mark(icons::KEY, p.gold);
            states.push(tr("Administrateur de ce canal"));
        }
        if v.key_of(c) > 0 {
            states.push("");
        }
        if self.friends.contains(&c.identity) {
            mark(icons::HEART, p.red);
            states.push(tr("Dans tes amis"));
        }
        let mut live = None;
        if c.sharing {
            let watching = v.watching.contains(&c.id);
            let audience = v.audience(c.id).unwrap_or_default();
            let mut label = tr("ÉCRAN").to_string();
            if !audience.is_empty() {
                label.push_str(&format!(" · {}", audience.len()));
            }
            let galley = painter.layout_no_wrap(label, bold(11.0), Color32::PLACEHOLDER);
            let w = galley.size().x + 14.0;
            let pill =
                egui::Rect::from_min_size(egui::pos2(right - w, y - 9.0), egui::vec2(w, 18.0));
            let fill = if watching { theme::ORANGE } else { p.hover };
            let ink = if watching { theme::INK } else { p.strong };
            painter.rect_filled(pill, 9.0, fill);
            painter.galley(pill.center() - galley.size() / 2.0, galley, ink);
            right -= w + 6.0;
            live = Some(pill);
        }
        if bot {
            let galley = painter.layout_no_wrap(tr("BOT").into(), bold(11.0), Color32::PLACEHOLDER);
            let w = galley.size().x + 14.0;
            let pill =
                egui::Rect::from_min_size(egui::pos2(right - w, y - 9.0), egui::vec2(w, 18.0));
            painter.rect_filled(pill, 9.0, p.hover);
            painter.galley(pill.center() - galley.size() / 2.0, galley, p.strong);
            right -= w + 6.0;
            states.push(tr("Un programme, ajouté par un administrateur"));
        }
        let mut on_air = None;
        if v.on_twitch(&c.identity) {
            let galley = painter.layout_no_wrap("TWITCH".into(), bold(11.0), Color32::WHITE);
            let w = galley.size().x + 14.0;
            let pill =
                egui::Rect::from_min_size(egui::pos2(right - w, y - 9.0), egui::vec2(w, 18.0));
            painter.rect_filled(pill, 9.0, twitch::PURPLE);
            painter.galley(pill.center() - galley.size() / 2.0, galley, Color32::WHITE);
            right -= w + 6.0;
            on_air = Some(pill);
            states.push(tr(
                "En direct sur Twitch : clique sur TWITCH pour regarder dans le navigateur",
            ));
        }
        if talking {
            let place =
                egui::Rect::from_center_size(egui::pos2(right - 12.0, y), egui::vec2(20.0, 16.0));
            let t = pace::clock(ui.ctx());
            super::flame::embers(painter, place, (5, 4), t, level, p.hover);
            right -= 28.0;
        }
        let ink = match (aside, talking) {
            (true, _) => p.accent,
            (_, true) => p.strong,
            _ => p.text,
        };
        let font = if is_me || aside {
            bold(14.0)
        } else {
            FontId::proportional(14.0)
        };
        let left = row.left() + 38.0;
        emoji::paint_line(
            ui,
            egui::pos2(left, y),
            &c.nickname,
            font,
            ink.gamma_multiply(fade),
            right - left,
        );
        if dragging {
            return;
        }
        let mut tip = format!("{}#{}", c.nickname, zogmate_proto::tag_of(&c.identity));
        for s in states {
            tip.push('\n');
            tip.push_str(if s.is_empty() { "" } else { s });
            if s.is_empty() {
                tip.push_str(&v.role_name(v.key_of(c)));
            }
        }
        if let Some(names) = v.audience(c.id).filter(|a| !a.is_empty()) {
            tip.push('\n');
            tip.push_str(&tf!("Regardé par : {}", names.join(", ")));
        }
        tip.push('\n');
        tip.push_str(if c.sharing && !is_me && can_watch {
            tr("Clique sur ÉCRAN pour regarder son partage")
        } else if c.sharing && !is_me {
            tr("Entre dans son canal pour regarder son écran")
        } else if is_me {
            tr("Clique pour voir ton profil. Glisse-toi sur un canal pour y entrer")
        } else if movable {
            tr("Clic : profil. Double-clic : message privé. Glisse cette personne sur un canal pour la déplacer")
        } else {
            tr("Clic : profil. Double-clic : message privé")
        });
        if !bot {
            tip.push('\n');
            tip.push_str(tr("Maj + clic : en sélectionner plusieurs"));
        }
        // Sur « ÉCRAN », la liste de ceux qui regardent ; ailleurs, la personne.
        let on_live = live.is_some_and(|w| ui.rect_contains_pointer(w));
        let watched = v.public(c.id).is_some_and(|a| !a.is_empty());
        let lists = watched && (is_me || !can_watch);
        let r = if on_live && watched {
            super::audience::hover(r, v, c.id)
        } else {
            emoji::tip(r, tip)
        };
        // Je viens de changer de canal : la liste a bougé sous la souris, un clic
        // de trop visait encore le canal.
        if v.moved_at
            .is_some_and(|at| at.elapsed() < chat::DOUBLE_CLICK)
            && r.clicked()
        {
            return;
        }
        if pick::clicked(&r, v, c, actions) {
            return;
        }
        let card = || {
            Action::Card(profile::Card {
                identity: c.identity.clone(),
                name: c.nickname.clone(),
                anchor: row,
            })
        };
        let on = |pill: Option<egui::Rect>| {
            pill.is_some_and(|w| r.interact_pointer_pos().is_some_and(|pos| w.contains(pos)))
        };
        if let Some(pill) = live.filter(|_| lists) {
            let clicked = r.clicked() && on(live);
            super::audience::popup(ui, pill, clicked, v, c.id, "membres");
            if clicked {
                return;
            }
        }
        if r.clicked() && on(on_air) {
            actions.push(Action::WatchTwitch(c.id));
            return;
        }
        if is_me && !v.grouped(c.id) {
            if r.clicked() {
                actions.push(card());
            }
            r.context_menu(|ui| {
                if icons::item(ui, icons::EDIT, tr("Changer de pseudo")).clicked() {
                    actions.push(Action::Rename);
                    ui.close();
                }
            });
            return;
        }
        if r.clicked() && on(live) && can_watch {
            actions.push(Action::Watch(c.id));
        } else if r.double_clicked() && !is_me {
            actions.push(Action::OpenDm(c.id));
        } else if r.clicked() {
            actions.push(card());
        }
        user_menu(&r, v, c, self.controls, self.friends, actions);
    }

    /// Quelqu'un qui n'est plus là : sa flamme s'éteint et sa place se referme.
    fn leaving(&self, ui: &mut egui::Ui, c: &ClientInfo, indent: f32, left: f32) {
        let width = ui.available_width();
        let tall = 1.0 - motion::glide((0.55 - left) / 0.55);
        let (_, rect) = ui.allocate_space(egui::vec2(width, ROW * tall));
        let row = rect.with_min_x(rect.left() + indent + 16.0);
        let y = row.center().y;
        let center = egui::pos2(row.left() + 18.0, y);
        let stir = Stir {
            life: left.max(0.02),
            ..Default::default()
        };
        let mood = super::lobby::mood_of(c, false, false);
        let face = self.v.face(&c.identity);
        super::look::paint_stirred(ui, (center, 13.0), &c.nickname, face, mood, stir);
        let ink = pal().text.gamma_multiply(left * left);
        let at = egui::pos2(row.left() + 38.0, y);
        let room = row.right() - at.x - 9.0;
        emoji::paint_line(ui, at, &c.nickname, FontId::proportional(14.0), ink, room);
    }

    /// Ceux qui écoutent ce canal depuis le leur.
    fn listeners(
        &self,
        ui: &mut egui::Ui,
        ch: &ChannelInfo,
        indent: f32,
        actions: &mut Vec<Action>,
    ) {
        let (p, v) = (pal(), self.v);
        let mut listeners: Vec<&ClientInfo> = v
            .listening
            .iter()
            .filter(|(_, l)| **l == ch.id)
            .filter_map(|(id, _)| v.clients.get(id))
            .collect();
        listeners.sort_by_key(|c| c.nickname.to_lowercase());
        for c in listeners {
            let width = ui.available_width();
            let (_, rect) = ui.allocate_space(egui::vec2(width, 24.0));
            let id = egui::Id::new(("ligne-ecoute", c.id));
            let r = ui.interact(rect, id, egui::Sense::click());
            let row = rect.with_min_x(rect.left() + indent + 16.0);
            let y = row.center().y;
            icons::paint(
                ui.painter(),
                icons::HEARING,
                egui::pos2(row.left() + 18.0, y),
                14.0,
                p.dim,
            );
            let left = row.left() + 38.0;
            emoji::paint_line(
                ui,
                egui::pos2(left, y),
                &c.nickname,
                FontId::proportional(13.0),
                p.dim,
                row.right() - left - 8.0,
            );
            let r = emoji::tip(
                r,
                tf!(
                    "{} écoute ce canal depuis « {} »",
                    c.nickname,
                    v.channel_name(c.channel)
                ),
            );
            if c.id != v.me {
                user_menu(&r, v, c, self.controls, self.friends, actions);
            }
        }
    }
}

/// Le dernier canal sur lequel on a appuyé, et quand.
type Press = (ChannelId, std::time::Instant);
/// Où il se retient, pour les canaux du serveur où je suis.
const PRESSED: &str = "canal-appuye";

/// Deux appuis sur la même ligne y font entrer, dès le second, sans attendre le
/// relâchement ni exiger que la souris n'ait pas bougé.
pub(super) fn pressed_twice(
    ui: &egui::Ui,
    r: &egui::Response,
    key: &'static str,
    channel: ChannelId,
) -> bool {
    // Un appui très bref commence et finit dans la même image.
    let pressed =
        (r.is_pointer_button_down_on() || r.clicked()) && ui.input(|i| i.pointer.primary_pressed());
    if !pressed {
        return false;
    }
    let (key, now) = (egui::Id::new(key), std::time::Instant::now());
    let last = ui.data(|d| d.get_temp::<Press>(key));
    let twice = last.is_some_and(|(c, at)| c == channel && now - at < chat::DOUBLE_CLICK);
    ui.data_mut(|d| {
        if twice {
            d.remove::<Press>(key);
        } else {
            d.insert_temp(key, (channel, now));
        }
    });
    twice
}

/// L'arrivée de quelqu'un dans un canal.
pub fn arrival(id: ClientId) -> egui::Id {
    egui::Id::new(("arrivee", id))
}

/// Quelqu'un qui vient de partir ou de changer de canal, tel qu'il était.
#[derive(Clone)]
pub struct Gone {
    who: ClientInfo,
    at: std::time::Instant,
}

impl Gone {
    /// Ce qu'il lui reste de lumière, de 1 à 0.
    fn left(&self) -> f32 {
        (1.0 - self.at.elapsed().as_secs_f32() / motion::FADE_OUT).max(0.0)
    }
}

pub fn note_gone(ctx: &egui::Context, who: ClientInfo) {
    if motion::calm() {
        return;
    }
    let at = std::time::Instant::now();
    ctx.data_mut(|d| {
        let list: &mut Vec<Gone> = d.get_temp_mut_or_default(egui::Id::new("partis"));
        list.retain(|g| g.left() > 0.0);
        list.push(Gone { who, at });
    });
    ctx.request_repaint();
}

/// Ceux dont la flamme s'éteint encore.
fn fading(ctx: &egui::Context) -> Vec<Gone> {
    let list: Option<Vec<Gone>> = ctx.data(|d| d.get_temp(egui::Id::new("partis")));
    let mut list = list.unwrap_or_default();
    list.retain(|g| g.left() > 0.0);
    if !list.is_empty() {
        ctx.request_repaint();
    }
    list
}

/// Étiquette qui suit le pointeur : ce qu'on déplace, et ce qui va se passer.
fn ghost(
    ctx: &egui::Context,
    id: &str,
    icon: Option<&str>,
    face: super::look::Face,
    name: &str,
    hint: &str,
) {
    let Some(pos) = ctx.pointer_interact_pos() else {
        return;
    };
    let p = pal();
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(pos + egui::vec2(14.0, 10.0))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(p.raised)
                .stroke(egui::Stroke::new(1.5_f32, p.accent))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_max_width(260.0);
                    ui.horizontal(|ui| {
                        match icon {
                            Some(icon) => {
                                ui.label(icons::text_sized(icon, "", 14.0, Some(p.accent)));
                            }
                            None => {
                                super::avatar(ui, name, face, 22.0, false);
                            }
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            emoji::title(ui, name, 13.5);
                            if !hint.is_empty() {
                                ui.label(egui::RichText::new(hint).color(p.dim).small());
                            }
                        });
                    });
                });
        });
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
}

pub fn user_ghost(ctx: &egui::Context, v: &ServerView) {
    if let Some(d) = egui::DragAndDrop::payload::<DragUser>(ctx)
        && let Some(c) = v.clients.get(&d.0)
    {
        let group = v.carried(c.id);
        let names = v.crowd(&group);
        let hint = if c.id == v.me && group.len() == 1 {
            tr("Dépose-toi sur un canal")
        } else {
            tr("Dépose sur un canal")
        };
        let face = v.face(&c.identity);
        ghost(ctx, "drag_user", None, face, &names, hint);
    }
}

pub fn channel_ghost(ctx: &egui::Context, v: &ServerView) {
    if let Some(d) = egui::DragAndDrop::payload::<DragChannel>(ctx)
        && let Some(c) = v.channels.get(&d.0)
    {
        let icon = if v.text_only(c.id) {
            icons::TAG
        } else {
            icons::VOLUME
        };
        ghost(
            ctx,
            "drag_channel",
            Some(icon),
            Default::default(),
            &c.name,
            "",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folded_channel_answers_for_all_its_descendants() {
        // Le petit-fils arrive avant son parent ; 5 et 6 forment une boucle.
        let tree = [
            (4, Some(2)),
            (1, None),
            (2, Some(1)),
            (3, None),
            (5, Some(6)),
            (6, Some(5)),
        ];
        assert_eq!(family(tree.into_iter(), 1), HashSet::from([1, 2, 4]));
        assert_eq!(family(tree.into_iter(), 3), HashSet::from([3]));
        assert_eq!(family(tree.into_iter(), 5), HashSet::from([5, 6]));
    }
}

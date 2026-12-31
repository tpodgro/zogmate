//! Les jeux d'un canal : proposer une partie, l'attendre à plusieurs, y jouer,
//! et voir qui a gagné. Chaque jeu a sa table : `sketch` et `poker`.

use super::alerts::{Alert, Go};
use super::flame::{Form, Mood};
use super::form::{self, Btn};
use super::i18n::tr;
use super::premove::{Outcome, Premove};
use super::theme::{self, pal};
use super::{
    App, ServerView, blaze, cash, cheers, cues, emoji, hands, icons, lobby, look, motion, nudge,
    pace, player, poker, recess, refuge, sketch, sparks, tosses, village, wolves,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, pos2, vec2};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use zogmate_client::sounds::{Notice, Sound};
use zogmate_client::styles;
use zogmate_proto::games::{
    self, Act, Brief, DrawPhase, DrawSetup, Felt, House, Kind, MAX_STAKE, MAX_WAGER, MAX_WORDS,
    Move, PokerSetup, Rebuy, Said, Seat, Setup, Stage, Status, Table,
};
use zogmate_proto::refuge::{Place, RefugePhase, RefugeSetup, Voices};
use zogmate_proto::wolves::WolfPhase;
use zogmate_proto::{ChannelId, ClientId, ClientInfo, ClientMsg, ServerMsg};
use zogmate_registre::pots::Fate;
use zogmate_registre::signed::Action;

/// Une ligne à côté du dessin.
pub enum Line {
    Said {
        name: String,
        text: String,
        secret: bool,
        color: Color32,
    },
    Found(String),
    Near(String),
    Word(String),
}

/// Lignes gardées.
const LINES: usize = 200;
/// Des nouvelles au registre, tant qu'une mise est en jeu.
const BEAT: Duration = Duration::from_secs(60);
/// Une recave sans réponse se redemande, sans se payer deux fois.
const RETRY: Duration = Duration::from_secs(8);
/// Le gagnant insiste jusqu'à ce que le pot soit réglé.
const CLAIM: Duration = Duration::from_secs(20);
/// La table disparue, on laisse au serveur le temps de dire où je suis, avant de la
/// croire fermée.
const VANISHED: Duration = Duration::from_secs(3);
/// Et s'il a perdu ma connexion : il ne garde plus ma place après ce temps.
const FORSAKEN: Duration = Duration::from_secs(200);

/// Au poker, sans savoir comment la partie a fini, je me tais jusque-là : le registre a
/// alors payé qui réclamait, ou tout rendu.
const SILENCE: Duration = Duration::from_secs(1000);

/// Ma mise dans une partie, tant que le registre ne l'a pas réglée.
struct Wager {
    table: String,
    pot: u32,
    /// Ce que j'ai dit au registre en dernier, et quand.
    said: Option<(Action, Instant)>,
    /// La partie a commencé avec ma mise.
    started: bool,
    /// La partie est finie : ce que je réclame au registre, ou qui a gagné, même si la
    /// table a changé depuis.
    won: Option<Action>,
    /// Hors poker, les gagnants se partagent tout, et chacun dit qui ils sont.
    even: bool,
    /// Le canal de la partie.
    channel: ChannelId,
    /// Depuis quand je ne vois plus la table.
    gone: Option<Instant>,
    /// Ma connexion l'a perdue : je ne sais pas comment la partie a fini.
    lost: bool,
}

impl Wager {
    fn new(t: &Table) -> Self {
        Self {
            table: t.id.clone(),
            pot: 0,
            said: None,
            started: false,
            won: None,
            even: !kind_of_poker(t),
            channel: t.channel,
            gone: None,
            lost: false,
        }
    }

    /// Ce que je dis au registre d'une partie hors poker, et tous les combien. `here` :
    /// le canal où je suis. Rien : on attend.
    fn even_news(
        &mut self,
        table: Option<&Table>,
        bet: &games::Wager,
        here: ChannelId,
    ) -> Option<(Action, Duration)> {
        let id = self.table.clone();
        let quit = Action::Concede { table: id.clone() };
        if let Some(t) = table {
            (self.gone, self.lost) = (None, false);
            if t.me.is_none() {
                return Some((quit, BEAT));
            }
            let running = t.stage != Stage::Waiting && !finished(t);
            self.started |= running;
            if finished(t) {
                self.hear_winners(bet);
                return self.won.clone().map(|won| (won, CLAIM));
            }
            let paid = t.seats.iter().filter(|s| s.paid).count() as u8;
            let players = if running { paid } else { 0 };
            return Some((Action::Playing { table: id, players }, BEAT));
        }
        if !self.started {
            return Some((Action::Unstake { table: id }, BEAT));
        }
        let gone = self.gone.get_or_insert_with(Instant::now).elapsed();
        if self.lost {
            // La partie continue sans moi, ou les autres diront comment elle a fini.
            return (gone >= FORSAKEN).then_some((quit, BEAT));
        }
        if gone < VANISHED {
            return None;
        }
        if here != self.channel {
            return Some((quit, BEAT));
        }
        // Fermée avant la fin : personne n'a gagné.
        let nobody = Action::Ranking {
            table: id,
            order: vec![],
        };
        self.won = Some(nobody.clone());
        Some((nobody, CLAIM))
    }

    /// Un tournoi de poker que je ne vois plus. Concéder parce qu'il a disparu donnerait
    /// le pot au dernier qui le fait : si tous réclament, chacun retrouve sa mise.
    fn poker_vanished(&mut self, here: ChannelId) -> Option<(Action, Duration)> {
        let table = self.table.clone();
        let gone = self.gone.get_or_insert_with(Instant::now).elapsed();
        if !self.lost && here == self.channel {
            if gone < VANISHED {
                return None;
            }
            let claim = Action::Claim { table };
            self.won = Some(claim.clone());
            return Some((claim, CLAIM));
        }
        // Dans un autre canal, ma place m'attend un moment.
        let time = if self.lost { SILENCE } else { FORSAKEN };
        (gone >= time).then_some((Action::Concede { table }, BEAT))
    }

    /// Un tournoi de poker vient de finir : ce que je dirai au registre, retenu même si
    /// la table change aussitôt. `winners` : les places annoncées, `prizes` : celles
    /// qui sont payées.
    fn hear_order(&mut self, t: &Table, winners: u8, prizes: usize) {
        let (Stage::Over(order), Some(me)) = (&t.stage, t.me) else {
            return;
        };
        if self.even || self.won.is_some() || self.table != t.id {
            return;
        }
        let table = self.table.clone();
        self.won = Some(if !order.iter().take(prizes).any(|i| *i == me) {
            Action::Concede { table }
        } else if winners > 1 {
            let first = order.iter().take(winners.into());
            let seats = first.filter_map(|i| t.seats.get(usize::from(*i)));
            let order = seats.map(|s| s.identity.clone()).collect();
            Action::Ranking { table, order }
        } else {
            Action::Claim { table }
        });
    }

    /// Les gagnants que dit le serveur, retenus dès qu'ils sont connus.
    fn hear_winners(&mut self, bet: &games::Wager) {
        if let Some(winners) = bet.winners.as_ref().filter(|_| self.even && self.started) {
            let ranking = || Action::Ranking {
                table: self.table.clone(),
                order: winners.clone(),
            };
            if self.won.is_none() {
                self.won = Some(ranking());
            }
        }
    }
}

#[derive(Default)]
pub struct Play {
    pub(super) table: Option<Box<Table>>,
    /// Quand cette vue de la table est arrivée.
    at: Option<Instant>,
    /// La partie occupe le centre.
    pub shown: bool,
    /// On choisit un jeu à proposer.
    pub choosing: bool,
    pub(super) sheet: sketch::Sheet,
    pub(super) pen: sketch::Pen,
    pub(super) said: Vec<Line>,
    pub(super) guess: String,
    /// Le tour où le champ a déjà été mis en avant.
    pub(super) turn: Option<(u8, u8, bool)>,
    /// Relance préparée, et le tour auquel elle appartient.
    pub(super) raise: ((u32, usize, u32, u32), u32),
    /// Mon coup de poker choisi d'avance. À confirmer : je voulais me coucher, mais
    /// parole est gratuite.
    pub(super) premove: Option<Premove>,
    pub(super) confirm: bool,
    /// Mots ajoutés, pendant qu'ils s'écrivent.
    words: Option<String>,
    /// Durée d'un tour, pendant qu'elle s'écrit.
    length: Option<String>,
    /// Où l'on en est au refuge.
    pub(super) night: refuge::Night,
    /// Qui je m'apprête à désigner au village.
    pub(super) village: wolves::Village,
    wager: Option<Wager>,
    /// Le reste de la table de poker : recaves, cashgame.
    pub(super) felt: Felt,
    /// La salle de ce poker (protocole 49).
    pub(super) room: u8,
    /// Places payées de ce tournoi (protocole 50). Zéro : le serveur n'en dit rien, et
    /// le gagnant emporte tout.
    pub(super) winners: u8,
    /// La mise de ce jeu hors poker, et ses gagnants (protocole 52).
    bet: games::Wager,
    /// Le serveur connaît ces mises.
    knows_bets: bool,
    /// Le serveur sait partager le pot.
    knows_winners: bool,
    /// Le serveur connaît les salles : on peut en choisir une.
    knows_rooms: bool,
    /// Mes Sparks en cashgame, et la dernière table qui me les a rendus.
    pub(super) cash: Option<cash::Session>,
    pub(super) cashed: Option<String>,
    /// Jetons que je m'apprête à prendre.
    pub(super) cave: Option<u32>,
    /// Fenêtres ouvertes par-dessus la table : jetons, règles, historique.
    pub(super) caving: bool,
    pub(super) rules: bool,
    pub(super) history: bool,
    /// Le dernier coup que l'historique a mis sous les yeux, et les images pendant
    /// lesquelles il descend encore tout en bas.
    pub(super) followed: (Option<u32>, u8),
    /// La dernière seconde qu'on a entendue passer.
    ticked: u32,
    pub(super) nudge: nudge::Nudge,
    pub(super) log: hands::Log,
    /// Le serveur connaît les recaves et le cashgame (protocole 34).
    pub(super) recent: bool,
    /// La dernière partie dont ma mise est réglée.
    settled: Option<String>,
    /// La partie et la mise pour lesquelles mon solde a été redemandé.
    checked: Option<(String, u32)>,
    pub(super) cheers: cheers::Cheers,
    pub(super) tosses: tosses::Tosses,
    /// La pause, et le vote qui la demande.
    pub(super) halt: recess::Halt,
    /// Le serveur connaît la pause (protocole 39).
    pub(super) knows_pause: bool,
    /// Le serveur connaît le mode test (protocole 42), et ses choix sont ouverts.
    pub(super) knows_tests: bool,
    pub(super) drill: bool,
    /// Les spectateurs assis, dans l'ordre d'arrivée.
    pub(super) stands: Vec<ClientId>,
    /// La place de chacun sur les gradins : il la garde tant qu'il reste assis.
    pub(super) bench: Vec<Option<ClientId>>,
    /// Le canal que j'administre, si c'est le mien.
    manages: Option<ChannelId>,
    /// Cette table est celle d'un autre canal : je la regarde sans y être.
    pub(super) far: bool,
    /// Le canal dont j'ai demandé à voir la partie.
    asked: Option<ChannelId>,
    /// Entrer dans le canal de la partie, une fois la table peinte.
    enter: bool,
}

impl Play {
    /// Une partie est-elle ouverte dans le canal ?
    pub(super) fn at_table(&self) -> bool {
        self.table.is_some()
    }

    /// Part du temps qui reste, de 0 à 1.
    pub(super) fn left(&self) -> f32 {
        let total = self.table.as_ref().map_or(0, |t| t.total);
        if total == 0 {
            return 0.0;
        }
        self.remaining() as f32 / total as f32
    }

    /// Millisecondes qui restent.
    pub(super) fn remaining(&self) -> u32 {
        let left = self.table.as_ref().map_or(0, |t| t.left);
        left.saturating_sub(self.age())
    }

    /// Millisecondes depuis cette vue de la table. Rien ne passe pendant une pause.
    pub(super) fn age(&self) -> u32 {
        if self.halt.on() {
            return 0;
        }
        self.at.map_or(0, |at| at.elapsed().as_millis() as u32)
    }

    /// Le registre a réglé ma mise.
    fn settle(&mut self) {
        self.settled = self.wager.take().map(|w| w.table);
    }

    /// Ma mise, à suivre sans plus voir la table.
    fn lose_sight(&mut self) -> Option<Wager> {
        let mut wager = self.wager.take()?;
        (wager.lost, wager.gone) = (true, None);
        Some(wager)
    }

    /// La connexion s'arrête : la table disparaît, ma mise reste suivie.
    pub fn leave(&mut self) {
        let (wager, cash) = (self.lose_sight(), self.cash.take());
        *self = Self {
            wager,
            cash,
            ..Self::default()
        };
    }

    /// Met la table de côté le temps d'un appel ; ma mise reste suivie.
    pub fn put_aside(&mut self) -> Self {
        let (wager, cash) = (self.lose_sight(), self.cash.take());
        let rest = Self {
            wager,
            cash,
            ..Self::default()
        };
        std::mem::replace(self, rest)
    }

    /// La reprend, avec ce qu'est devenue ma mise.
    pub fn take_back(&mut self, table: Self) {
        let now = std::mem::replace(self, table);
        (self.wager, self.cash) = (now.wager, now.cash);
        self.settled = now.settled.or(self.settled.take());
        self.cashed = now.cashed.or(self.cashed.take());
    }

    /// Les Sparks misés par chacun, quel que soit le jeu.
    pub(super) fn stake_of(&self, t: &Table) -> u32 {
        if kind_of_poker(t) {
            t.setup.stake()
        } else {
            self.bet.stake
        }
    }

    /// Tout ce qui est misé.
    fn pot(&self, t: &Table) -> u32 {
        self.stake_of(t).saturating_mul(self.entries(t))
    }

    /// Ce que gagne chacun, par place à la table. `order` : le classement de la partie.
    fn gains(&self, t: &Table, order: &[usize]) -> Vec<(usize, u32)> {
        if kind_of_poker(t) {
            return order.iter().copied().zip(self.prizes(t)).collect();
        }
        let winners = self.bet.winners.as_deref().unwrap_or_default();
        let parts = games::even(self.pot(t), winners.len());
        let seat = |id: &String| t.seats.iter().position(|s| s.identity == *id);
        let seats = winners.iter().map(seat).zip(parts);
        seats.filter_map(|(i, n)| Some((i?, n))).collect()
    }

    /// Mises déposées pour ce tournoi, recaves comprises.
    pub fn entries(&self, t: &Table) -> u32 {
        let of = |i: usize| self.felt.entries.get(i).map_or(1, |n| u32::from(*n).max(1));
        let paid = t.seats.iter().enumerate().filter(|(_, s)| s.paid);
        paid.map(|(i, _)| of(i)).sum()
    }

    /// Ce que gagne chaque place payée de ce tournoi, de la première à la dernière.
    /// Vide s'il est gratuit.
    pub(super) fn prizes(&self, t: &Table) -> Vec<u32> {
        let pot = self.pot(t);
        if pot == 0 {
            return vec![];
        }
        let paid = t.seats.iter().filter(|s| s.paid).count();
        games::prizes(pot, self.winners, paid)
    }

    /// Déposer ma mise, pour le partage que la table annonce.
    fn stake(&self, t: &Table) -> Action {
        let (table, amount) = (t.id.clone(), self.stake_of(t));
        match self.winners {
            _ if !kind_of_poker(t) => Action::Wager { table, amount },
            0 | 1 => Action::Stake { table, amount },
            places => Action::StakeShared {
                table,
                amount,
                places,
            },
        }
    }

    fn note(&mut self, line: Line) {
        self.said.push(line);
        if self.said.len() > LINES {
            self.said.remove(0);
        }
    }
}

/// Les joueurs, et de quoi peindre leurs flammes avec leur voix.
pub struct Seats<'a> {
    pub all: &'a [Seat],
    pub me: Option<usize>,
    pub(super) view: &'a ServerView,
    /// Voix en ce moment, par identité.
    voices: HashMap<&'a str, f32>,
    /// Où les flammes viennent d'être peintes : les réactions s'y posent.
    pub(super) spots: std::cell::RefCell<Vec<cheers::Spot>>,
}

impl Seats<'_> {
    pub fn name(&self, i: usize) -> String {
        self.all.get(i).map_or(String::new(), |s| s.name.clone())
    }

    /// Cette place compte-t-elle encore au classement ?
    pub fn playing(&self, i: usize) -> bool {
        self.all.get(i).is_some_and(|s| s.here || s.score > 0)
    }

    pub fn flame(&self, ui: &egui::Ui, i: usize, center: Pos2, r: f32) {
        let away = self.all.get(i).is_some_and(|s| !s.here);
        self.flame_as(ui, i, center, r, away);
    }

    /// Quelqu'un à sa place : sa flamme, son humeur et sa voix.
    pub fn sitter(&self, i: usize, asleep: bool) -> Option<(Form, Color32, Mood, f32)> {
        let seat = self.all.get(i)?;
        let voice = self.voices.get(seat.identity.as_str()).copied();
        let who = (self.view.clients.values()).find(|c| c.identity == seat.identity);
        let mood = match who {
            Some(c) => lobby::mood_of(c, asleep, voice.is_some()),
            None if seat.robot() && !asleep => Mood::Calm,
            None => Mood::Away,
        };
        let form = look::form_of(&seat.name, self.view.face(&seat.identity));
        let color = look::badge_color(&seat.name, self.view.look(&seat.identity));
        Some((form, color, mood, voice.unwrap_or(0.0)))
    }

    /// L'humeur d'un spectateur et sa voix.
    fn mood(&self, c: &ClientInfo) -> (Mood, Option<f32>) {
        let voice = self.voices.get(c.identity.as_str()).copied();
        let away = self.view.away(c, voice.is_some());
        (lobby::mood_of(c, away, voice.is_some()), voice)
    }

    /// Un spectateur assis dans le décor : comme `sitter`.
    pub fn guest(&self, c: &ClientInfo) -> (Form, Color32, Mood, f32) {
        let (mood, voice) = self.mood(c);
        let form = look::form_of(&c.nickname, self.view.face(&c.identity));
        let color = look::badge_color(&c.nickname, self.view.look(&c.identity));
        (form, color, mood, voice.unwrap_or(0.0))
    }

    /// Un spectateur : sa flamme, son humeur et sa voix.
    pub fn onlooker(&self, ui: &egui::Ui, c: &ClientInfo, center: Pos2, r: f32) {
        let (mood, voice) = self.mood(c);
        let face = self.view.face(&c.identity);
        look::paint_flame(ui, center, r, &c.nickname, face, mood, voice.unwrap_or(0.0));
    }

    /// La même, endormie ou non.
    pub fn flame_as(&self, ui: &egui::Ui, i: usize, center: Pos2, r: f32, asleep: bool) {
        let Some(seat) = self.all.get(i) else { return };
        let voice = self.voices.get(seat.identity.as_str()).copied();
        let who = (self.view.clients.values()).find(|c| c.identity == seat.identity);
        let mood = match who {
            Some(c) => lobby::mood_of(c, asleep, voice.is_some()),
            None if seat.robot() && !asleep => Mood::Calm,
            None => Mood::Away,
        };
        let face = self.view.face(&seat.identity);
        look::paint_flame(ui, center, r, &seat.name, face, mood, voice.unwrap_or(0.0));
    }
}

/// Un arc de cercle depuis le haut, dans le sens des aiguilles d'une montre.
pub fn arc(p: &egui::Painter, center: Pos2, r: f32, k: f32, line: Stroke) {
    let k = k.clamp(0.0, 1.0);
    if k <= 0.0 {
        return;
    }
    let steps = (k * 48.0).ceil() as usize;
    let point = |n: usize| {
        let a = -PI / 2.0 + TAU * k * n as f32 / steps as f32;
        center + vec2(a.cos(), a.sin()) * r
    };
    p.add(egui::Shape::line((0..=steps).map(point).collect(), line));
}

/// Un coup, en quelques lettres.
pub fn act_name(act: Move) -> String {
    match act {
        Move::Fold => tr("Se couche").into(),
        Move::Check => tr("Parole").into(),
        Move::Call => tr("Suit").into(),
        Move::Raise(n) => tf!("Relance à {}", poker::amount(n)),
    }
}

fn about_game(sound: Sound) -> bool {
    use Sound::*;
    matches!(sound, GameNew | GameTurn | GameDraw | GameFound | GameOver)
}

pub fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Draw => tr("Gribouille"),
        // Le même mot partout ; « Poker » quelqu'un, lui, se traduit.
        Kind::Poker => "Poker",
        Kind::Refuge => tr("Qui a soufflé ?"),
        Kind::Wolves => tr("Loup-garou"),
    }
}

pub fn icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Draw => icons::BRUSH,
        Kind::Poker => icons::CARDS,
        Kind::Refuge => icons::MOON,
        Kind::Wolves => icons::PAW,
    }
}

fn pitch(kind: Kind) -> &'static str {
    match kind {
        Kind::Draw => {
            tr("Chacun dessine un mot à son tour. Les autres le devinent, le plus vite possible.")
        }
        Kind::Poker => {
            tr("Texas hold'em, en tournoi ou en cashgame. Gratuit, ou en misant des Sparks.")
        }
        Kind::Refuge => {
            tr("Un Souffleur se cache parmi les flammes et les éteint, une à une : démasquez-le.")
        }
        Kind::Wolves => {
            tr("La nuit, les Loups-garous dévorent quelqu'un. Le jour, le village débat et vote.")
        }
    }
}

/// Le dessin de chaque jeu, sur sa carte et en haut de sa salle d'attente.
fn art(p: &egui::Painter, rect: Rect, kind: Kind, place: Place, room: u8) {
    match kind {
        Kind::Poker => poker::art(p, rect, room),
        Kind::Refuge => refuge::art(p, rect, place),
        Kind::Wolves => village::art(p, rect),
        Kind::Draw => {
            let p = &p.with_clip_rect(rect.intersect(p.clip_rect()));
            let dark = pal().dark;
            let back = styles::of(kind).color("strip", dark);
            p.rect_filled(rect, 20.0, look::rgb(back));
            let u = rect.height() / 150.0;
            let paper = Rect::from_center_size(rect.center(), vec2(190.0, 118.0) * u);
            let below = paper.translate(vec2(5.0, 6.0) * u);
            p.rect_filled(
                below,
                12.0 * u,
                look::rgb(if dark { 0x17111a } else { 0xc98f2a }),
            );
            p.rect_filled(paper, 12.0 * u, sketch::lit(Color32::WHITE));
            let at = |x: f32, y: f32| paper.center() + vec2(x, y) * u;
            let line = |points: &[(f32, f32)], width: f32, ink: u32| {
                let ink = look::rgb(ink);
                let points: Vec<Pos2> = points.iter().map(|(x, y)| at(*x, *y)).collect();
                for end in &points {
                    p.circle_filled(*end, width * u / 2.0, ink);
                }
                p.add(egui::Shape::line(points, Stroke::new(width * u, ink)));
            };
            // Une flamme gribouillée d'un trait, et la braise dessous.
            blaze::flame(p, at(0.0, 10.0), 27.0 * u, 1.0, 0.0, look::rgb(0xffb45c));
            let round = |n: i32| {
                let a = n as f32 / 22.0 * TAU;
                let r = 33.0 + 3.0 * (a * 3.0).sin();
                let peak = (-(a + PI / 2.0).cos()).max(0.0).powi(6) * 0.0
                    + (-a.sin()).max(0.0).powi(8) * 24.0;
                (a.cos() * r, a.sin() * r + 8.0 - peak)
            };
            line(&(0..=22).map(round).collect::<Vec<_>>(), 5.0, 0xff502b);
            line(&[(-11.0, 6.0), (-11.0, 13.0)], 5.0, 0x141518);
            line(&[(11.0, 6.0), (11.0, 13.0)], 5.0, 0x141518);
            line(&[(-8.0, 24.0), (0.0, 29.0), (8.0, 24.0)], 4.0, 0x141518);
            line(
                &[(-78.0, 40.0), (-66.0, 34.0), (-56.0, 42.0), (-44.0, 35.0)],
                5.0,
                0x1f6fd6,
            );
            line(
                &[(52.0, -34.0), (62.0, -44.0), (72.0, -34.0), (82.0, -44.0)],
                5.0,
                0x2f8f4e,
            );
        }
    }
}

impl ServerView {
    /// La partie ouverte dans ce canal.
    pub fn game_in(&self, channel: ChannelId) -> Option<&Brief> {
        self.briefs.as_ref()?.iter().find(|b| b.channel == channel)
    }

    /// Puis-je regarder d'ici la partie de cet autre canal ? Comme un partage
    /// d'écran : il faut pouvoir y entrer.
    pub fn may_watch_game(&self, channel: ChannelId) -> bool {
        self.protocol >= 46
            && self.my_channel() != channel
            && self.game_in(channel).is_some()
            && self.may_visit(channel)
    }
}

impl App {
    pub(super) fn act(&self, act: Act) {
        self.send(ClientMsg::Game(act));
    }

    /// Les jeux que ce serveur connaît.
    fn known_games(&self) -> &'static [Kind] {
        match &self.view {
            Some(v) if v.protocol >= 43 => &[Kind::Draw, Kind::Poker, Kind::Refuge, Kind::Wolves],
            Some(v) if v.protocol >= 35 => &[Kind::Draw, Kind::Poker, Kind::Refuge],
            _ => &[Kind::Draw, Kind::Poker],
        }
    }

    /// Suis-je assis à une partie commencée ?
    pub(super) fn in_game(&self) -> bool {
        let Some(v) = &self.view else { return false };
        v.game_in(v.my_channel()).is_some_and(|b| b.running)
            && self.play.table.as_ref().is_some_and(|t| {
                t.channel == v.my_channel()
                    && t.seats.iter().any(|s| s.identity == self.my_identity)
            })
    }

    /// Peut-on proposer un jeu dans mon canal ?
    pub(super) fn may_play(&self) -> bool {
        let Some(v) = &self.view else { return false };
        let mine = v.my_channel();
        v.briefs.is_some() && v.afk.1 != Some(mine) && !self.in_call()
    }

    /// Est-ce moi qui gère cette partie ? Jamais depuis un autre canal.
    pub(super) fn hosts(&self, t: &Table) -> bool {
        !self.play.far && self.my_identity == t.host
    }

    /// Regarde la partie d'un autre canal sans y entrer.
    pub(super) fn watch_game(&mut self, channel: ChannelId) {
        let there = self.play.table.as_ref().map(|t| t.channel);
        if self.play.far && there == Some(channel) {
            self.play.shown = true;
            return;
        }
        if self.play.table.as_ref().is_some_and(|t| t.me.is_some()) {
            self.toast_to(tr("Quitte d'abord ta partie."), true, Go::Game);
            return;
        }
        self.play.asked = Some(channel);
        self.send(ClientMsg::WatchGame(Some(channel)));
    }

    /// Arrête de regarder la partie d'un autre canal.
    pub(super) fn unwatch_game(&mut self) {
        self.play.shown = false;
        self.play.asked = None;
        self.send(ClientMsg::WatchGame(None));
    }

    /// Le bouton des jeux : la partie du canal, ou de quoi en proposer une.
    pub(super) fn open_games(&mut self) {
        if self.play.far {
            // Le bouton parle de mon canal.
            self.unwatch_game();
            let mine = self.view.as_ref().map(ServerView::my_channel);
            let v = self.view.as_ref();
            self.play.asked = mine.filter(|ch| v.is_some_and(|v| v.game_in(*ch).is_some()));
            self.play.choosing = self.play.asked.is_none();
        } else if self.play.table.is_some() {
            self.play.shown = true;
        } else {
            self.play.choosing = true;
        }
    }

    pub(super) fn game_shown(&self) -> bool {
        self.play.shown && self.play.table.is_some()
    }

    /// Je joue avec quelqu'un, la partie est en cours. Contre des robots, rien ne se
    /// gagne.
    pub(super) fn gaming(&self) -> bool {
        self.play.table.as_deref().is_some_and(|t| {
            t.me.is_some()
                && t.seats.len() > 1
                && !t.seats.iter().any(Seat::robot)
                && match &t.stage {
                    Stage::Waiting | Stage::Over(_) => false,
                    Stage::Refuge(r) => r.phase != RefugePhase::Over,
                    Stage::Wolves(w) => w.phase != WolfPhase::Over,
                    _ => true,
                }
        })
    }

    /// La partie est finie, et je suis premier. Pas contre des robots.
    pub(super) fn game_won(&self) -> bool {
        let real = |t: &&Table| !t.seats.iter().any(Seat::robot);
        let table = self.play.table.as_deref().filter(real);
        table.is_some_and(|t| match &t.stage {
            Stage::Over(order) => {
                order.len() > 1 && t.me.is_some() && order.first().copied() == t.me
            }
            Stage::Refuge(r) => cues::won(r, t.me),
            Stage::Wolves(w) => t.me.is_some_and(|m| w.winners.contains(&m)),
            _ => false,
        })
    }

    /// Ce que le serveur dit des jeux.
    pub(super) fn hear_game(&mut self, msg: ServerMsg) {
        match msg {
            ServerMsg::Games(list) => {
                if let Some(v) = &mut self.view {
                    v.briefs = Some(list);
                }
            }
            ServerMsg::Table(table) => {
                self.play.recent = false;
                self.see_table(table, Felt::default());
            }
            ServerMsg::Poker(table, felt) => {
                self.play.recent = true;
                let prizes = self.play.prizes(&table).len();
                if let Some(w) = &mut self.play.wager {
                    w.hear_order(&table, self.play.winners, prizes);
                }
                self.see_table(Some(table), *felt);
            }
            ServerMsg::Recess(now) => self.play.halt.hear(now),
            ServerMsg::Room(room) => self.play.room = room,
            ServerMsg::Winners(n) => self.play.winners = n,
            ServerMsg::Wager(bet) => {
                // Il parle de la table que j'ai sous les yeux, avant de la renvoyer.
                let id = self.play.table.as_ref().map(|t| &t.id);
                if let Some(w) = self.play.wager.as_mut().filter(|w| Some(&w.table) == id) {
                    w.hear_winners(&bet);
                }
                self.play.bet = bet;
            }
            ServerMsg::Stands(all) => {
                super::stands::settle(&mut self.play.bench, &all);
                self.play.stands = all;
            }
            ServerMsg::Steps(steps) => self.play.night.follow(steps),
            ServerMsg::Inked { fresh, strokes } => {
                if fresh {
                    self.play.sheet.clear();
                }
                for ink in strokes {
                    self.play.sheet.add(ink);
                }
            }
            ServerMsg::Said(said) => {
                let who = |seat: u8| {
                    let seats = self.play.table.as_ref().map(|t| &t.seats);
                    seats.and_then(|s| s.get(usize::from(seat))).cloned()
                };
                let line = match said {
                    Said::Guess { seat, text, secret } => {
                        let Some(seat) = who(seat) else { return };
                        let look = self.view.as_ref().and_then(|v| v.look(&seat.identity));
                        Line::Said {
                            color: look::name_color(&seat.name, look),
                            name: seat.name,
                            text,
                            secret,
                        }
                    }
                    Said::Found { seat } => {
                        let me = self.play.table.as_ref().and_then(|t| t.me);
                        let mine = me == Some(seat);
                        self.news(Sound::GameFound, if mine { "trouve_moi" } else { "trouve" });
                        let name = who(seat).map_or(String::new(), |s| s.name);
                        if !self.game_on_screen() && !self.play.far {
                            let text = tf!("{} a trouvé le mot", name);
                            self.alert(Alert::new(Sound::GameFound, 0u64, text).to(Go::Game));
                        }
                        Line::Found(name)
                    }
                    Said::Near { text } => {
                        self.effects(&["presque"]);
                        Line::Near(text)
                    }
                };
                self.play.note(line);
            }
            ServerMsg::Cheered { seat, emoji } => {
                let seats = self.play.table.as_ref().map(|t| &t.seats);
                let seat = seats.and_then(|s| s.get(usize::from(seat)));
                if let Some(seat) = seat {
                    self.play.cheers.hear(&seat.identity, emoji);
                }
            }
            ServerMsg::Thrown { from, to, item } => {
                let who = |i: u8| {
                    let seats = self.play.table.as_ref().map(|t| &t.seats);
                    let seat = seats.and_then(|s| s.get(usize::from(i)));
                    seat.map(|s| s.identity.clone())
                };
                let ignored = |who: &String| self.ignores(who);
                if let (Some(from), Some(to)) = (who(from).filter(|f| !ignored(f)), who(to)) {
                    self.play.tosses.hear(from, to, item);
                    self.effects(&["lance"]);
                }
            }
            _ => {}
        }
    }

    /// Voit-on la partie en ce moment ? On n'entend ses bruitages que devant elle.
    pub(super) fn at_table(&self) -> bool {
        self.game_shown() && self.lobby_open()
    }

    /// Des bruitages du jeu en cours, l'un après l'autre.
    pub(super) fn effects(&self, names: &[&'static str]) {
        if let Some(t) = self.play.table.as_ref().filter(|_| self.at_table()) {
            self.controls.play_effects(t.setup.kind(), names);
        }
    }

    fn news(&self, sound: Sound, effect: &'static str) {
        self.call(sound, true);
        self.effects(&[effect]);
    }

    /// Une notification de la partie. Le bruitage qui dit la même chose (`told`) prend
    /// la place de son bip, mais une voix parle en plus de lui. Qui a coupé le jeu et
    /// l'a sous les yeux n'entend plus rien ; dans une autre fenêtre, elle le prévient
    /// encore.
    fn call(&self, sound: Sound, told: bool) {
        let voice = self.controls.sfx_way(sound) == Notice::Voice;
        let told = told && !voice && self.controls.effects_heard();
        let muted = self.controls.effects_muted() && self.focused;
        if !(self.at_table() && (told || muted)) {
            self.controls.play(sound);
        }
    }

    fn see_table(&mut self, table: Option<Box<Table>>, felt: Felt) {
        let then = std::mem::replace(&mut self.play.felt, felt);
        let mine = self.view.as_ref().map(ServerView::my_channel);
        let play = &mut self.play;
        let mut before = play.table.take();
        let far = table.as_ref().is_some_and(|t| Some(t.channel) != mine);
        let was_far = std::mem::replace(&mut play.far, far);
        let there = table.as_ref().map(|t| t.channel);
        if before.as_ref().is_some_and(|b| Some(b.channel) != there) {
            // La table d'un autre canal : rien ne continue de l'une à l'autre.
            before = None;
            play.shown = false;
            self.controls.forget_effects();
        }
        play.at = Some(Instant::now());
        let Some(table) = table else {
            play.shown = false;
            play.room = 0;
            (play.words, play.length) = (None, None);
            (play.rules, play.caving) = (false, false);
            play.halt = recess::Halt::default();
            play.stands.clear();
            play.bench.clear();
            self.controls.forget_effects();
            self.drop_alerts(|(sound, _)| about_game(sound));
            return;
        };
        let seated = table.me.is_some();
        let kind = table.setup.kind();
        let mut news: Option<(Sound, String)> = None;
        let new = before.as_ref().is_none_or(|b| b.id != table.id);
        if new {
            play.said.clear();
            play.sheet.clear();
            play.turn = None;
            play.log = Default::default();
            (play.premove, play.confirm) = (None, false);
            play.cave = None;
            (play.rules, play.caving) = (false, false);
            play.night = refuge::Night::default();
            play.village = wolves::Village::default();
        }
        if before.is_none() {
            let asked = play.asked.take();
            play.shown = seated || asked == Some(table.channel);
            // Revenu de la partie d'un autre canal, le bandeau suffit.
            if !seated && !far && !was_far {
                self.controls.play(Sound::GameNew);
                let text = match table.stage {
                    Stage::Waiting => {
                        let host = table.seats.iter().find(|s| s.identity == table.host);
                        let host = host.map_or("", |s| s.name.as_str());
                        tf!("{} propose une partie : {}", host, name(kind))
                    }
                    _ => tf!("Partie en cours : {}", name(kind)),
                };
                news = Some((Sound::GameNew, text));
            }
        }
        let was_me = before.as_ref().is_some_and(|b| b.me.is_some());
        let was_waiting = before.as_ref().is_some_and(|b| b.stage == Stage::Waiting);
        if seated && (!was_me || was_waiting && table.stage != Stage::Waiting) {
            play.shown = true;
        }
        // Ce qui m'appelle : une notification, ou le bruitage du jeu à sa place.
        let mut call = None;
        // Le coup choisi d'avance, à jouer maintenant.
        let mut chosen = None;
        match (&table.stage, before.as_ref().map(|b| &b.stage)) {
            (Stage::Draw(now), then) => {
                let phase = match then {
                    Some(Stage::Draw(d)) => Some((d.phase, d.artist, d.round)),
                    _ => None,
                };
                if phase != Some((now.phase, now.artist, now.round)) {
                    match now.phase {
                        DrawPhase::Choosing => {
                            play.sheet.clear();
                            if table.me == Some(now.artist) {
                                call = Some(Sound::GameDraw);
                                let text = tf!("{} : à toi de dessiner", name(kind));
                                news = Some((Sound::GameDraw, text));
                            }
                        }
                        DrawPhase::Reveal => play.note(Line::Word(now.word.clone())),
                        DrawPhase::Drawing => {}
                    }
                }
            }
            (Stage::Poker(now), then) => {
                let was = match then {
                    Some(Stage::Poker(p)) => Some(p),
                    _ => None,
                };
                let who = |i: usize| table.seats.get(i).map_or(String::new(), |s| s.name.clone());
                let me = table.me.map(usize::from);
                play.log.see(was, now, me, who);
                let turn = match then {
                    Some(Stage::Poker(p)) => p.turn,
                    _ => None,
                };
                if now.turn.is_some() && now.turn == table.me && turn != now.turn {
                    call = Some(Sound::GameTurn);
                    let text = tf!("{} : à toi de jouer", name(kind));
                    news = Some((Sound::GameTurn, text));
                }
                let at = me.filter(|m| now.hands.get(*m).is_some());
                if at.is_none() || now.turn != table.me {
                    play.confirm = false;
                    (play.premove).take_if(|w| at.is_none_or(|m| !w.stands(now, m)));
                } else if let Some(m) = at
                    && !play.halt.on()
                    && let Some(wish) = play.premove.take()
                {
                    match wish.settle(now, m) {
                        // Rien à me demander : ça ne sonne pas.
                        Outcome::Play(does) => {
                            chosen = Some(does);
                            (call, news) = (None, None);
                        }
                        Outcome::Confirm => {
                            play.confirm = true;
                            let text = tr("Poker : parole est gratuite, te coucher quand même ?");
                            news = Some((Sound::GameTurn, text.to_string()));
                        }
                        Outcome::Lapsed => {}
                    }
                }
            }
            (Stage::Refuge(now), then) => {
                let then = match then {
                    Some(Stage::Refuge(r)) => Some(&**r),
                    _ => None,
                };
                if let Some(sound) = play.night.turn(now, then, table.me) {
                    call = Some(sound);
                    let told = match now.phase {
                        RefugePhase::Roles | RefugePhase::Meeting => {
                            Some((Sound::GameTurn, refuge::state(now)))
                        }
                        RefugePhase::Over => {
                            let text = tf!("Partie terminée : {}", name(kind));
                            Some((Sound::GameOver, text))
                        }
                        _ => None,
                    };
                    news = told.or(news);
                }
            }
            (Stage::Wolves(now), then) => {
                let then = match then {
                    Some(Stage::Wolves(w)) => Some(&**w),
                    _ => None,
                };
                if let Some(sound) = wolves::turn(now, then) {
                    call = Some(sound);
                    let told = match now.phase {
                        WolfPhase::Roles if seated => Some((Sound::GameTurn, wolves::state(now))),
                        WolfPhase::Over => {
                            let text = tf!("Partie terminée : {}", name(kind));
                            Some((Sound::GameOver, text))
                        }
                        _ if now.may => {
                            let text = tf!("{} : à toi de jouer", name(kind));
                            Some((Sound::GameTurn, text))
                        }
                        _ => None,
                    };
                    news = told.or(news);
                }
            }
            (Stage::Over(_), Some(Stage::Draw(_) | Stage::Poker(_))) => {
                call = Some(Sound::GameOver);
                let text = tf!("Partie terminée : {}", name(kind));
                news = Some((Sound::GameOver, text));
            }
            _ => {}
        }
        // Le gérant a changé la mise : la mienne me revient.
        let paid = |t: &Table| t.me.is_some_and(|i| t.seats[usize::from(i)].paid);
        let restaked = new
            && was_waiting
            && table.stage == Stage::Waiting
            && before.as_deref().is_some_and(paid)
            && !paid(&table)
            && !self.hosts(&table);
        let same = before.as_ref().filter(|b| b.id == table.id);
        let mut cues = same.map_or(vec![], |b| {
            cues::heard((b, &then), (&table, &self.play.felt))
        });
        if let Some(does) = chosen {
            cues.retain(|c| *c != "a_toi");
            self.act(Act::Play(does));
        }
        // Mon tour est passé, ou la partie a commencé : on ne l'annonce plus.
        let (turn, draw) = match &table.stage {
            Stage::Poker(p) => (p.turn.is_some() && p.turn == table.me, false),
            Stage::Draw(d) => (
                false,
                d.phase == DrawPhase::Choosing && table.me == Some(d.artist),
            ),
            Stage::Refuge(r) => (
                seated && matches!(r.phase, RefugePhase::Roles | RefugePhase::Meeting),
                false,
            ),
            Stage::Wolves(w) => (w.may, false),
            _ => (false, false),
        };
        let waiting = table.stage == Stage::Waiting && !seated;
        self.play.table = Some(table);
        if let Some(sound) = call
            && (!far || self.at_table())
        {
            self.call(sound, !cues.is_empty());
        }
        self.effects(&cues);
        if restaked {
            let text = tf!(
                "{} : les réglages ont changé, tes Sparks te sont rendus.",
                name(kind)
            );
            self.toast_to(&text, false, Go::Game);
        }
        self.drop_alerts(|(sound, who)| match sound {
            _ if who == recess::ALERT => false,
            Sound::GameNew => !waiting,
            Sound::GameTurn => !turn,
            Sound::GameDraw => !draw,
            _ => false,
        });
        if let Some((sound, text)) = news
            && !far
            && !self.game_on_screen()
        {
            self.alert(Alert::new(sound, 0u64, text).to(Go::Game));
        }
        if self.play.halt.on() {
            self.play.night.drop_chore();
        }
        self.tell_recess();
    }

    /// La partie du canal, annoncée au-dessus du reste quand on ne la voit pas.
    pub(super) fn ui_game_banner(&mut self, ui: &mut egui::Ui) {
        let Some(t) = self.play.table.as_ref().filter(|_| !self.game_shown()) else {
            // Le choix d'un jeu montre des cartes : on les garde tant qu'il est ouvert.
            if self.play.table.is_none() && !self.play.choosing {
                super::parlor::leave(ui.ctx());
            }
            return;
        };
        let kind = t.setup.kind();
        let host = t.seats.iter().find(|s| s.identity == t.host);
        let host = host.map_or(String::new(), |s| s.name.clone());
        let v = self.view.as_ref().filter(|_| self.play.far);
        let text = match (t.me.is_some(), &t.stage) {
            _ if let Some(v) = v => {
                tf!(
                    "Tu regardes {} dans {}",
                    name(kind),
                    v.channel_name(t.channel)
                )
            }
            (false, Stage::Waiting)
                if self.play.stake_of(t) > 0 && !self.play.felt.house.is_cash() =>
            {
                tf!(
                    "{} propose une partie : {}, mise de {} Sparks",
                    host,
                    name(kind),
                    poker::amount(self.play.stake_of(t))
                )
            }
            (false, Stage::Waiting) => tf!("{} propose une partie : {}", host, name(kind)),
            _ => tf!("Partie en cours : {}", name(kind)),
        };
        let action = match t.me {
            Some(_) => tr("Revenir au jeu"),
            None => tr("Voir la partie"),
        };
        if form::banner(ui, icon(kind), &text, action) {
            self.play.shown = true;
        }
        ui.add_space(4.0);
    }

    /// « À quoi on joue ? »
    pub(super) fn ui_game_choice(&mut self, ctx: &egui::Context) {
        if !self.play.choosing {
            return;
        }
        let mut chosen = None;
        let hint = tr(
            "La partie s'ouvre dans ton canal et tu la gères. Tu règles tout avant de commencer.",
        );
        let title = tr("À quoi on joue ?");
        let games = self.known_games();
        let room = 310.0 * games.len() as f32;
        let open = form::dialog(ctx, "choix-jeu", room, title, hint, |ui| {
            let wide = ui.available_width();
            // Tous côte à côte, ou l'un sous l'autre.
            let n = games.len() as f32;
            let abreast = (wide - 14.0 * (n - 1.0)) / n;
            let across = abreast >= 216.0;
            let width = if across { abreast } else { wide };
            let cards = |ui: &mut egui::Ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
                for kind in games {
                    if choice_card(ui, *kind, width) {
                        chosen = Some(*kind);
                    }
                }
            };
            if across {
                ui.horizontal(cards);
            } else {
                ui.vertical(cards);
            }
        });
        if let Some(kind) = chosen {
            let mut setup = Setup::new(kind);
            // Un serveur plus ancien prendrait « Auto » pour le minimum.
            if let Setup::Refuge(r) = &mut setup
                && self.view.as_ref().is_some_and(|v| v.protocol < 42)
            {
                (r.chores, r.breath) = (9, 60);
            }
            self.act(Act::Open(setup));
        }
        self.play.choosing = open && chosen.is_none() && self.view.is_some();
    }

    /// L'horloge de la partie s'entend. Celle du poker s'entend même quand on regarde
    /// ailleurs : c'est là qu'on oublie de jouer.
    pub(super) fn timer_tick(&mut self, ctx: &egui::Context) {
        let left = self.play.remaining();
        let Some(t) = self.play.table.as_ref().filter(|_| !self.play.halt.on()) else {
            return;
        };
        let secs = left.div_ceil(1000);
        if secs != self.play.ticked {
            let heard = matches!(t.stage, Stage::Poker(_)) || self.at_table();
            if heard && let Some(name) = cues::timer(t, self.play.ticked, secs) {
                self.controls.play_effects(t.setup.kind(), &[name]);
            }
            self.play.ticked = secs;
        }
        // Rien d'autre ne réveille l'interface à chaque seconde, hors de la partie.
        if left > 0 && cues::hurries(t) {
            ctx.request_repaint_after(Duration::from_millis(u64::from((left - 1) % 1000 + 1)));
        }
    }

    /// La partie, au centre.
    pub(super) fn ui_play(&mut self, ui: &mut egui::Ui) {
        // Sortie le temps de peindre : les tables ont besoin du reste de l'application.
        let Some(table) = self.play.table.take() else {
            return;
        };
        // Le jeu apporte ses couleurs et ses titres, jusque dans ses fenêtres.
        let _style = theme::dress(ui.ctx(), table.setup.kind());
        *ui.visuals_mut() = ui.ctx().style().visuals.clone();
        ground(ui, table.setup.kind(), &table.stage);
        let mine = table.channel;
        let far = self.play.far;
        let boss = !far && self.view.as_ref().is_some_and(|v| v.manages(mine));
        self.play.manages = boss.then_some(mine);
        let view = self.view.take();
        if let Some(v) = &view {
            let levels = self.controls.levels.lock().map(|l| l.clone());
            let levels = levels.unwrap_or_default();
            let mut voices: HashMap<&str, f32> = HashMap::new();
            for c in v.clients.values() {
                let mine = c.id == v.me;
                let on = if mine {
                    self.controls.transmitting.load(Ordering::Relaxed) && !c.muted
                } else {
                    levels.contains_key(&c.id)
                };
                if on {
                    voices.insert(&c.identity, lobby::level(&self.controls, c.id, mine));
                }
            }
            let speaking = !voices.is_empty();
            let seats = Seats {
                all: &table.seats,
                me: table.me.map(usize::from),
                view: v,
                voices,
                spots: Default::default(),
            };
            // `left` a besoin de la table : une copie légère de ses temps suffit.
            self.play.table = Some(Box::new(Table {
                seats: vec![],
                stage: Stage::Waiting,
                ..(*table).clone()
            }));
            self.play.knows_pause = v.protocol >= 39;
            self.play.knows_tests = v.protocol >= 42;
            self.play.knows_rooms = v.protocol >= 49;
            self.play.knows_winners = v.protocol >= 50;
            self.play.knows_bets = v.protocol >= 52;
            self.play.night.set_place(refuge::place_of(&table.setup));
            self.ui_strip(ui, &table, v);
            if table.stage != Stage::Waiting {
                self.ui_stands_band(ui, &table, &seats);
            }
            let room = ui.available_rect_before_wrap();
            let paused = self.play.halt.on();
            match &table.stage {
                _ if paused => self.ui_recess(ui, room, &table, &seats),
                Stage::Waiting => self.ui_waiting(ui, &table, &seats),
                Stage::Draw(d) => self.ui_sketch(ui, d, &seats),
                Stage::Poker(p) => {
                    let shaken = room.translate(self.play.nudge.push());
                    let inside = egui::UiBuilder::new().id_salt("poker").max_rect(shaken);
                    self.ui_poker(&mut ui.new_child(inside), p, &seats, &table);
                }
                Stage::Over(order) => self.ui_over(ui, &table, order, &seats),
                Stage::Refuge(r) => {
                    let room = self.ui_drill(ui, room, &table, &seats);
                    let inside = egui::UiBuilder::new().id_salt("refuge").max_rect(room);
                    self.ui_refuge(&mut ui.new_child(inside), &table, r, &seats);
                }
                Stage::Wolves(w) => {
                    let room = self.ui_drill(ui, room, &table, &seats);
                    let inside = egui::UiBuilder::new().id_salt("village").max_rect(room);
                    self.ui_wolves(&mut ui.new_child(inside), &table, w, &seats);
                }
            }
            let kind = table.setup.kind();
            let on_felt = matches!(table.stage, Stage::Poker(_)) && !paused;
            if on_felt {
                let may = tosses::allowed(v, &table, &self.play.felt);
                let blocked = &self.settings.blocked;
                match self
                    .play
                    .tosses
                    .aim(ui, &table, &self.play.felt, &seats, may, blocked)
                {
                    Some(tosses::Aimed::Throw(seat, item)) => self.throw(seat, item),
                    Some(tosses::Aimed::Ignore(seat)) => self.ignore(&table.seats[seat]),
                    None => {}
                }
            }
            let (lines, landed) = self.play.tosses.show(ui, room, &seats);
            for sound in landed {
                self.controls.play_effects(kind, &[sound]);
            }
            self.play.cheers.show(ui, room, &seats, lines);
            if kind_of_poker(&table) {
                self.ui_poker_windows(ui.ctx(), &table);
            }
            if matches!(table.stage, Stage::Poker(_)) {
                self.ui_hands(ui.ctx(), room);
            }
            self.ui_ballot(ui, room, &table);
            if speaking || !paused && self.play.remaining() > 0 {
                pace::animate(ui.ctx(), pace::REST);
            }
        }
        self.view = view;
        self.play.table = Some(table);
        if std::mem::take(&mut self.play.enter) {
            self.apply(super::Action::Join(mine));
        }
    }

    /// Bandeau du jeu : où on en est, le temps, et comment en sortir.
    fn ui_strip(&mut self, ui: &mut egui::Ui, t: &Table, v: &ServerView) {
        let p = pal();
        let kind = t.setup.kind();
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 58.0), egui::Sense::hover());
        let y = rect.center().y;
        let painter = ui.painter().clone();
        let style = styles::of(kind);
        painter.rect_filled(rect, 0.0, look::rgb(style.color("strip", p.dark)));
        let edge = Stroke::new(2.0_f32, p.edge.unwrap_or(p.line));
        painter.hline(rect.x_range(), rect.bottom() - 1.0, edge);
        icons::paint(
            &painter,
            icon(kind),
            pos2(rect.left() + 28.0, y),
            24.0,
            p.accent,
        );
        let host = self.hosts(t);
        let mine = self.view_manages(t.channel);
        let left = egui::Align2::LEFT_CENTER;
        let mut tools = 2.0;
        let bar = rect
            .with_min_x(rect.right() - 424.0)
            .shrink2(vec2(12.0, 8.0));
        let line = egui::Layout::right_to_left(egui::Align::Center);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(line));
        row.spacing_mut().item_spacing.x = 2.0;
        // La croix tout à droite, réduire juste avant, comme sur une fenêtre.
        let closes = host || mine;
        if self.play.far {
            let tip = tr("Arrêter de regarder");
            if icons::button_with(&mut row, icons::CLOSE, tip, 40.0, None, false).clicked() {
                self.unwatch_game();
            }
        } else if closes {
            self.ui_close_button(&mut row, t);
        }
        let tip = tr("Revoir le lobby, la partie continue");
        if icons::button_with(&mut row, icons::MINIMIZE, tip, 40.0, None, false).clicked() {
            self.play.shown = false;
        }
        // À l'étroit, le son rejoint les options du poker : le nom du jeu garde sa place.
        let tight = kind == Kind::Poker && rect.width() < 600.0;
        if tight {
            tools -= 1.0;
        } else {
            let glyph = if self.controls.effects_muted() {
                icons::VOLUME_OFF
            } else {
                icons::VOLUME
            };
            let r = icons::button_with(&mut row, glyph, tr("Son du jeu"), 40.0, None, false);
            egui::Popup::menu(&r)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.ui_loudness(ui));
        }
        if self.play.far {
            tools += 2.0;
            let tip = tr("Entrer dans le canal");
            if icons::button_with(&mut row, icons::JOIN, tip, 40.0, None, false).clicked() {
                self.play.enter = true;
            }
        }
        if closes {
            tools += 1.0;
            if self.play.far {
                self.ui_close_button(&mut row, t);
            }
        }
        if t.me.is_some() {
            tools += 1.0;
            let r = icons::button_with(
                &mut row,
                icons::LEAVE,
                tr("Quitter la partie"),
                40.0,
                None,
                false,
            );
            let over = finished(t);
            if t.stage == Stage::Waiting || over && !matches!(t.stage, Stage::Over(_)) {
                if r.clicked() {
                    self.act(Act::Leave);
                }
            } else {
                // Éliminé à une place payée, on garde sa part en partant.
                let safe = self.play.winners > 1
                    && matches!(&t.stage, Stage::Poker(p) if t.me.is_some_and(|i| {
                        p.hands.get(usize::from(i)).is_some_and(|h| h.status == Status::Out)
                    }));
                let lost = !over && self.play.stake_of(t) > 0 && !safe;
                let ask = if self.play.felt.house.is_cash() {
                    tr("Quitter la table ? Tu repars avec tes jetons, ce coup-ci est abandonné.")
                } else if lost {
                    tr("Quitter la partie ? Ta mise sera perdue.")
                } else {
                    tr("Quitter la partie ?")
                };
                self.confirm(&r, ask, Act::Leave);
            }
        }
        if self.ui_pause_button(&mut row, t) {
            tools += 1.0;
        }
        if self.ui_drill_button(&mut row, t) {
            tools += 1.0;
        }
        if t.me.is_some() && cheers::allowed(v) && cheers::fair(t) {
            tools += 1.0;
            let (mut thrown, mut open) = (None, false);
            let tosses = &mut self.play.tosses;
            let emoji = self.play.cheers.button(&mut row, |ui| {
                open = true;
                if tosses::allowed(v, t, &self.play.felt) {
                    thrown = tosses.menu(ui, t, &self.play.felt);
                }
                thrown.is_some()
            });
            if !open {
                self.play.tosses.drop_held();
            }
            if let Some(emoji) = emoji {
                self.send(ClientMsg::Cheer(emoji.into()));
            }
            if let Some((seat, item)) = thrown {
                self.throw(seat, item);
            }
        }
        if kind == Kind::Poker {
            tools += 3.0;
            let tip = tr("Options du poker");
            let r = icons::button_with(&mut row, icons::TUNE, tip, 40.0, None, false);
            egui::Popup::menu(&r)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    if tight {
                        self.ui_loudness(ui);
                    }
                    self.ui_nudge(ui);
                });
            let tip = tr("Historique des mains");
            let on = self.play.history;
            if icons::button_with(&mut row, icons::RECENT, tip, 40.0, None, on).clicked() {
                self.play.history = !on;
            }
            let tip = tr("Règles de la partie");
            if icons::button_with(&mut row, icons::INFO, tip, 40.0, None, false).clicked() {
                self.play.rules = true;
            }
        }
        let right = rect.right() - 20.0 - tools * 42.0;
        let mut end = right;
        if t.total > 0 && !matches!(t.stage, Stage::Poker(_)) {
            // Le temps qui reste, dans son cercle.
            let k = self.play.left();
            let secs = self.play.remaining().div_ceil(1000);
            let at = pos2(right - 22.0, y);
            painter.circle_stroke(at, 17.0, Stroke::new(4.0_f32, p.raised));
            let hurry = secs <= 10;
            let ink = if hurry { p.red } else { p.accent };
            arc(&painter, at, 17.0, k, Stroke::new(4.0_f32, ink));
            let beat = motion::changed(ui.ctx(), ui.id().with("seconde"), secs, 0.3);
            let grown = if hurry { motion::pop(beat, 0.18) } else { 1.0 };
            let font = theme::bold_font(13.5 * grown);
            let middle = egui::Align2::CENTER_CENTER;
            painter.text(at, middle, secs, font, p.strong);
            end = at.x - 28.0;
        }
        let x = rect.left() + 50.0;
        let sub = match &t.stage {
            Stage::Waiting => tr("On attend les joueurs").to_string(),
            Stage::Over(_) => tr("La partie est finie").to_string(),
            Stage::Draw(d) => {
                let Setup::Draw(s) = &t.setup else { return };
                tf!("Manche {} sur {}", d.round, s.rounds)
            }
            Stage::Poker(v) if self.play.felt.house.is_cash() => {
                tf!("Cashgame, blindes {} / {}", v.blinds.0, v.blinds.1)
            }
            Stage::Poker(v) => poker::blinds(v, v.raise_in.saturating_sub(self.play.age())),
            Stage::Refuge(r) => refuge::state(r),
            Stage::Wolves(w) => wolves::state(w),
        };
        let drawing = match &t.stage {
            Stage::Draw(d) if d.phase == DrawPhase::Drawing => Some(d),
            _ => None,
        };
        // Pendant un dessin, le mot est au milieu : le reste lui laisse la place.
        let room = match drawing {
            Some(_) => ((end - x) * 0.3).clamp(90.0, 170.0),
            None => end - x - 8.0,
        };
        let clip = painter.with_clip_rect(rect.with_max_x(x + room));
        let title = match self.play.far {
            true => format!("{} · {}", name(kind), v.channel_name(t.channel)),
            false => name(kind).to_string(),
        };
        clip.text(
            pos2(x, y - 9.0),
            left,
            title,
            theme::title_font(17.0),
            p.strong,
        );
        clip.text(
            pos2(x, y + 11.0),
            left,
            sub,
            FontId::proportional(13.0),
            p.dim,
        );
        if let Some(d) = drawing {
            let from = x + room;
            let center = pos2((from + end) / 2.0, y - 4.0);
            sketch::word(ui, center, end - from - 10.0, &d.word, p.strong);
        }
    }

    /// La croix qui ferme la partie pour tout le monde, après confirmation.
    fn ui_close_button(&mut self, row: &mut egui::Ui, t: &Table) {
        let tip = tr("Fermer la partie");
        let r = icons::button_with(row, icons::CLOSE, tip, 40.0, None, false);
        let running = t.stage != Stage::Waiting && !finished(t);
        let ask = if running && !kind_of_poker(t) && self.play.bet.stake > 0 {
            tr("Fermer la partie pour tout le monde ? Chacun retrouvera sa mise.")
        } else {
            tr("Fermer la partie pour tout le monde ?")
        };
        self.confirm(&r, ask, Act::Close);
    }

    /// Est-ce que j'ignore les objets que lance cette personne ?
    fn ignores(&self, identity: &str) -> bool {
        let b = self.settings.blocked.get(identity);
        b.is_some_and(|b| b.tosses)
    }

    /// Ignore les objets de ce joueur, ou les revoit.
    fn ignore(&mut self, seat: &Seat) {
        let b = self.settings.blocked.get(&seat.identity);
        let mut what = b.map(|b| b.what()).unwrap_or_default();
        what.tosses = !what.tosses;
        self.block(&seat.identity, &seat.name, what);
    }

    /// Lance un objet sur le joueur de cette place.
    fn throw(&mut self, seat: usize, item: &str) {
        self.play.tosses.sent();
        self.send(ClientMsg::Throw {
            seat: seat as u8,
            item: item.into(),
        });
    }

    fn view_manages(&self, channel: ChannelId) -> bool {
        self.play.manages == Some(channel)
    }

    /// Le son du jeu : l'icône le coupe ou le remet, le curseur règle son volume.
    fn ui_loudness(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let mut volume = self.settings.game_loudness();
        ui.horizontal(|ui| {
            let (glyph, tip, ink) = if volume > 0.0 {
                (icons::VOLUME, tr("Couper le son du jeu"), p.text)
            } else {
                (icons::VOLUME_OFF, tr("Remettre le son du jeu"), p.red)
            };
            let toggled = icons::button_with(ui, glyph, tip, 36.0, Some(ink), false).clicked();
            if toggled {
                self.settings.toggle_game_sounds();
                volume = self.settings.game_loudness();
            }
            ui.spacing_mut().slider_width = 150.0;
            ui.visuals_mut().widgets.inactive.bg_fill = theme::mix(p.hover, p.strong, 0.12);
            let tip = tr("Volume du jeu, pour toi seulement");
            let changed = player::level(ui, &mut volume, 1.0, tip);
            if changed {
                self.settings.set_game_loudness(volume);
            }
            if toggled || changed {
                self.controls.set_effects(volume);
            }
            // Réglé : on enregistre, et on fait entendre ce que ça donne. Tiré, il
            // attend d'être lâché.
            let pulled = ui.id().with("son-du-jeu");
            let down = ui.input(|i| i.pointer.primary_down());
            let waits = changed || ui.data(|d| d.get_temp(pulled)).unwrap_or(false);
            ui.data_mut(|d| d.insert_temp(pulled, waits && down));
            if toggled || waits && !down {
                self.settings.save();
                self.effects(&["rejoint"]);
            }
        });
    }

    /// Un second clic, sur une petite bulle, pour ce qui ne se rattrape pas.
    fn confirm(&self, r: &egui::Response, question: &str, act: Act) {
        egui::Popup::menu(r).show(|ui| {
            ui.set_max_width(260.0);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.set_max_width(236.0);
                    ui.add(egui::Label::new(theme::bold(question, 14.5)).wrap());
                });
            });
            ui.add_space(4.0);
            if icons::danger(ui, icons::CHECK, tr("Oui")).clicked() {
                self.act(act);
                ui.close();
            }
            if icons::item(ui, icons::CLOSE, tr("Non")).clicked() {
                ui.close();
            }
        });
    }

    // -- La salle d'attente -------------------------------------------------

    fn ui_waiting(&mut self, ui: &mut egui::Ui, t: &Table, seats: &Seats) {
        let host = self.hosts(t);
        let kind = t.setup.kind();
        // Le motif du jeu s'arrête aux bords de la colonne : rien ne gêne la lecture.
        let room = ui.available_rect_before_wrap();
        let wide = (room.width() - 24.0).min(668.0);
        let column = Rect::from_center_size(room.center(), vec2(wide, room.height()));
        let p = pal();
        ui.painter().rect_filled(column, 0.0, p.chat);
        let edge = Stroke::new(1.5_f32, p.edge.unwrap_or(p.line));
        for x in [column.left(), column.right()] {
            ui.painter().vline(x, column.y_range(), edge);
        }
        form::sheet(ui, "salle-attente", 620.0, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 150.0), egui::Sense::hover());
            let place = refuge::place_of(&t.setup);
            art(ui.painter(), rect, kind, place, self.play.room);
            form::note(ui, pitch(kind));
            self.ui_chairs(ui, t, seats, host);
            self.ui_ready(ui, t, seats, host);
            self.ui_stands(ui, t, seats);
            if host {
                self.ui_wager(ui, t);
                match &t.setup {
                    Setup::Draw(d) => self.ui_draw_setup(ui, d.clone()),
                    Setup::Poker(s) => self.ui_poker_setup(ui, s.clone(), t),
                    Setup::Refuge(s) => self.ui_refuge_setup(ui, s.clone(), t),
                    Setup::Wolves(s) => self.ui_wolves_setup(ui, s.clone(), t),
                }
            } else {
                ui_summary(ui, t, &self.play);
            }
            if kind == Kind::Refuge {
                refuge::ui_rules(ui, refuge::place_of(&t.setup));
            }
            if kind == Kind::Wolves {
                wolves::ui_rules(ui);
            }
            ui.add_space(16.0);
        });
    }

    /// Les places : une flamme par joueur, puis les places libres.
    fn ui_chairs(&self, ui: &mut egui::Ui, t: &Table, seats: &Seats, host: bool) {
        let cash = self.play.felt.house.is_cash();
        let staked = self.play.stake_of(t) > 0 || cash;
        let title = tf!("Joueurs ({} sur {})", t.seats.len(), t.setup.seats());
        ui.add_space(4.0);
        ui.label(theme::title(title));
        let wide = ui.available_width();
        let per = ((wide + 8.0) / 104.0).floor().max(2.0);
        let width = (wide + 8.0) / per - 8.0;
        let free = usize::from(t.seats.len() < t.setup.seats());
        let shown = t.seats.len() + free;
        let p = pal();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for i in 0..shown {
                let size = vec2(width, if staked { 124.0 } else { 104.0 });
                let (rect, r) = ui.allocate_exact_size(size, egui::Sense::hover());
                let Some(seat) = t.seats.get(i) else {
                    // La prochaine place s'allume pour qui la prendra.
                    let line = Stroke::new(1.5_f32, p.dim);
                    let inside = egui::StrokeKind::Inside;
                    ui.painter().rect_stroke(rect, 16.0, line, inside);
                    icons::paint(ui.painter(), icons::ADD, rect.center(), 24.0, p.dim);
                    let joins = t.me.is_none() && !self.play.far;
                    let sense = if joins {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    };
                    let r = ui.interact(rect, r.id.with("place"), sense);
                    if joins && r.on_hover_text(tr("Rejoindre la partie")).clicked() {
                        self.act(Act::Join);
                    }
                    continue;
                };
                let id = ui.id().with(("place", &seat.identity));
                let born = motion::appears(ui.ctx(), id, motion::AMPLE);
                let k = born.map_or(1.0, motion::bounce);
                form::card(ui.painter(), rect, 16.0, p.panel);
                let at = rect.center_top() + vec2(0.0, 42.0);
                seats.flame(ui, i, at, 26.0 * k.max(0.05));
                seats.spot(ui.painter(), i, at, 26.0, false);
                let font = theme::bold_font(13.5);
                let room = rect.width() - 14.0;
                let laid = emoji::fit(ui, &seat.name, &font, p.strong, room);
                let half = laid.galley.size().x / 2.0;
                let from = pos2(rect.center().x - half, rect.top() + 86.0);
                emoji::paint_line(ui, from, &seat.name, font, p.strong, room);
                if seat.identity == t.host {
                    let at = rect.left_top() + vec2(16.0, 16.0);
                    icons::paint(ui.painter(), icons::STAR, at, 16.0, p.gold);
                }
                if staked {
                    let (text, ink) = match (cash, seat.paid) {
                        (true, true) => {
                            let n = self.play.stack(t, i);
                            (tf!("{} jetons", poker::amount(n)), p.green)
                        }
                        (true, false) => (tr("Sans jetons").to_string(), p.dim),
                        (false, true) => (tr("Mise déposée").to_string(), p.green),
                        (false, false) => (tr("Sans mise").to_string(), p.dim),
                    };
                    let at = pos2(rect.center().x, rect.top() + 106.0);
                    let font = FontId::proportional(12.5);
                    ui.painter()
                        .text(at, egui::Align2::CENTER_CENTER, text, font, ink);
                }
                let mine = seat.identity == self.my_identity;
                if host && !mine && ui.rect_contains_pointer(rect) {
                    let at = rect.right_top() + vec2(-32.0, 4.0);
                    let corner = Rect::from_min_size(at, egui::Vec2::splat(28.0));
                    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(corner));
                    let tip = tr("Enlever de la partie");
                    if icons::button(&mut ui, icons::CLOSE, tip).clicked() {
                        self.act(Act::Remove(seat.identity.clone()));
                    }
                }
                if seat.identity == t.host {
                    r.on_hover_text(tr("Gère la partie"));
                }
            }
        });
    }

    /// Le bouton qui fait avancer : rejoindre, miser ou commencer.
    fn ui_ready(&mut self, ui: &mut egui::Ui, t: &Table, seats: &Seats, host: bool) {
        let stake = self.play.stake_of(t);
        let paid = seats.me.is_some_and(|i| t.seats[i].paid);
        ui.add_space(4.0);
        if self.play.far {
            if Btn::main(tr("Entrer dans le canal")).big().wide().show(ui) {
                self.play.enter = true;
            }
            form::note(
                ui,
                tr("Tu regardes d'un autre canal. Pour jouer, entre dans celui de la partie."),
            );
            return;
        }
        if seats.me.is_none() {
            let full = t.seats.len() >= t.setup.seats();
            let label = if full {
                tr("La table est pleine")
            } else {
                tr("Rejoindre la partie")
            };
            if Btn::main(label).big().wide().enabled(!full).show(ui) {
                self.act(Act::Join);
            }
            if stake > 0 && !full && !kind_of_poker(t) {
                let text = tf!(
                    "Chacun mise {} Sparks. Assieds-toi d'abord : rien n'est misé tant que tu ne l'as pas confirmé.",
                    stake
                );
                form::note(ui, &text);
            }
            return;
        }
        let cash = self.play.felt.house.is_cash();
        if cash && paid {
            // Assis avec des jetons : la suite passe devant.
            if Btn::plain(tr("Ajouter des jetons")).show(ui) {
                self.play.caving = true;
            }
        } else if cash {
            self.ui_cave(ui, t);
        }
        let missing = t.seats.iter().filter(|s| s.here && !s.paid).count();
        if stake > 0 && !paid {
            let coin = self.coin();
            let balance = self.sparks_balance();
            let veiled = self.sparks_veiled();
            let label = tf!("Miser {} Sparks", stake);
            let limited = self.played_enough(stake);
            let enough = balance.is_some_and(|b| b >= stake) && !limited && sparks::live();
            // Un pot à la fois : celui d'avant doit être versé.
            let owed = self.play.wager.as_ref().is_some_and(|w| w.won.is_some());
            let busy = self.sparks_busy() || self.play.wager.is_some();
            if Btn::main(&label)
                .big()
                .wide()
                .enabled(enough && !busy)
                .show(ui)
            {
                self.click_sparks(self.play.stake(t));
            }
            ui.horizontal(|ui| {
                let (at, _) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
                let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                ui.painter().image(coin.id(), at, whole, Color32::WHITE);
                let text = match balance {
                    None => tr("Active les Sparks dans les réglages pour miser.").to_string(),
                    Some(_) if veiled => tr(sparks::VEILED).to_string(),
                    Some(b) if b < stake => tf!("Tu as {} Sparks, il t'en manque {}.", b, stake - b),
                    Some(_) if limited => tr(sparks::PLAYED).to_string(),
                    Some(_) if owed => tr("Le pot de la partie d'avant est en route. Tu pourras miser dès qu'il est versé.").to_string(),
                    Some(b) if !kind_of_poker(t) => format!("{} {}", tf!("Tu as {} Sparks.", b), split_rule(t.setup.kind())),
                    Some(b) if self.play.winners > 1 => tf!("Tu as {} Sparks. Le pot se partage ({}), et chacun retrouve sa mise si la partie n'a pas lieu.", b, split_text(self.play.winners)),
                    Some(b) => tf!("Tu as {} Sparks. Le dernier en jeu emporte tout, et chacun retrouve sa mise si la partie n'a pas lieu.", b),
                };
                form::note(ui, &text);
            });
            self.ui_sparks_message(ui);
            return;
        }
        if !host {
            let name = t.seats.iter().find(|s| s.identity == t.host);
            let name = name.map_or(String::new(), |s| s.name.clone());
            if cash {
                form::note(
                    ui,
                    &tf!(
                        "{} lancera la table dès que deux joueurs auront des jetons. On peut aussi arriver plus tard.",
                        name
                    ),
                );
                return;
            }
            form::note(
                ui,
                &tf!("{} lancera la partie quand tout le monde sera prêt.", name),
            );
            return;
        }
        let here = t.seats.iter().filter(|s| s.here).count();
        let least = t.setup.least();
        let funded = t.seats.iter().filter(|s| s.here && s.paid).count();
        let ready = here >= least && (stake == 0 || missing == 0) && (!cash || funded >= 2);
        if Btn::main(tr("Commencer"))
            .big()
            .wide()
            .enabled(ready)
            .show(ui)
        {
            self.act(Act::Start);
        }
        if here < least && least > 2 {
            let text = tf!(
                "Il faut être au moins {}. Tout le canal voit ta partie et peut la rejoindre.",
                least
            );
            form::note(ui, &text);
        } else if here < least {
            form::note(
                ui,
                tr(
                    "Il faut être au moins deux. Tout le canal voit ta partie et peut la rejoindre.",
                ),
            );
        } else if cash && funded < 2 {
            form::note(ui, tr("On commence dès que deux joueurs ont des jetons."));
        } else if stake > 0 && missing > 0 {
            form::note(ui, tr("On commence quand chacun a déposé sa mise."));
        }
        // Les robots ne misent pas.
        if stake == 0 {
            self.ui_crew(ui, t);
        }
    }

    /// Partie gratuite, ou avec une mise. Le poker a la sienne dans ses réglages.
    fn ui_wager(&mut self, ui: &mut egui::Ui, t: &Table) {
        if kind_of_poker(t) || !self.play.knows_bets || !sparks::live() {
            return;
        }
        let stake = self.play.bet.stake;
        let mut new = stake;
        form::group(ui, tr("Mise"), |ui| {
            let choices = [0u32, 10, 25, 50, 100].map(|n| match n {
                0 => (n, tr("Gratuit").to_string()),
                n => (n, n.to_string()),
            });
            let hint = match stake {
                0 => tr("En Sparks, par joueur."),
                _ => split_rule(t.setup.kind()),
            };
            pills(ui, tr("Mise de chacun"), hint, &mut new, &choices);
            // Posée avant la rangée, cette hauteur centre le texte sur le champ.
            ui.spacing_mut().interact_size = vec2(96.0, 32.0);
            ui.horizontal(|ui| {
                ui.label(tf!("Ou le montant de ton choix, jusqu'à {}", MAX_WAGER));
                let other = egui::DragValue::new(&mut new)
                    .range(0..=MAX_WAGER)
                    .speed(0.0)
                    .update_while_editing(false);
                ui.add(other);
            });
            ui.add_space(12.0);
            if t.seats.iter().any(|s| s.paid) {
                form::note(
                    ui,
                    tr("Changer la mise rend ses Sparks à chacun : il faudra miser à nouveau."),
                );
                ui.add_space(12.0);
            }
        });
        if new != stake {
            self.act(Act::Wager(new));
        }
    }

    fn ui_draw_setup(&mut self, ui: &mut egui::Ui, d: DrawSetup) {
        let mut new = d.clone();
        form::group(ui, tr("Réglages"), |ui| {
            let rounds = [2u8, 3, 5, 8].map(|n| (n, n.to_string()));
            pills(
                ui,
                tr("Manches"),
                tr("Chacun dessine une fois par manche"),
                &mut new.rounds,
                &rounds,
            );
            let times = [60u16, 80, 120, 180].map(|n| (n, games::turn_label(n)));
            let own = !times.iter().any(|(n, _)| *n == d.seconds);
            pills_and(
                ui,
                tr("Temps pour dessiner et deviner"),
                tr("Ou écris ta durée, de 10 s à 15 min"),
                &mut new.seconds,
                &times,
                |ui, seconds| {
                    let shown = || own.then(|| games::turn_label(d.seconds));
                    let mut text = self.play.length.clone().or_else(shown).unwrap_or_default();
                    let edit = egui::TextEdit::singleline(&mut text)
                        .hint_text(tr("Ex. : 2 min 30"))
                        .char_limit(16)
                        .desired_width(110.0)
                        .font(FontId::proportional(14.0))
                        .margin(vec2(12.0, 8.0));
                    let r = ui.add(edit);
                    if r.changed() {
                        self.play.length = Some(text);
                    }
                    if r.lost_focus() {
                        // Ce qui ne se lit pas s'efface : la durée d'avant revient.
                        let text = self.play.length.take();
                        if let Some(n) = text.as_deref().and_then(games::read_turn) {
                            *seconds = n;
                        }
                    }
                },
            );
            let langs = [
                (false, "Français".to_string()),
                (true, "English".to_string()),
            ];
            pills(ui, tr("Langue des mots"), "", &mut new.english, &langs);
        });
        form::fold(ui, "mots", tr("Ajouter mes mots"), |ui| {
            let first = || d.words.join(", ");
            let words = self.play.words.get_or_insert_with(first);
            let edit = egui::TextEdit::multiline(words)
                .hint_text(tr(
                    "Séparés par des virgules : raclette, Bob en vacances, le chat de Zoé",
                ))
                .desired_rows(3);
            let r = form::field(ui, "", "", edit);
            if r.lost_focus() {
                let split = words.split([',', ';', '\n']).map(str::trim);
                let list = split.filter(|w| !w.is_empty()).take(MAX_WORDS);
                new.words = list.map(String::from).collect();
            }
            let enough = d.words.len() >= 10;
            ui.add_enabled_ui(enough, |ui| {
                let hint = tr("À partir de dix mots");
                form::toggle(
                    ui,
                    &mut new.only_mine,
                    tr("Ne jouer qu'avec mes mots"),
                    hint,
                );
            });
        });
        if new != d {
            self.act(Act::Setup(Setup::Draw(new)));
        }
    }

    fn ui_poker_setup(&mut self, ui: &mut egui::Ui, s: PokerSetup, t: &Table) {
        let mut new = s.clone();
        let locked = t.seats.iter().any(|s| s.paid);
        let before = self.play.felt.house;
        let mut house = before;
        let shared = self.play.winners.max(1);
        let mut winners = shared;
        // Un serveur d'avant le cashgame ne connaît ni lui, ni les recaves.
        let recent = self.play.recent;
        if self.play.knows_rooms {
            let picked = form::group(ui, tr("Salle"), |ui| {
                ui.add_space(12.0);
                let picked = poker::ui_rooms(ui, self.play.room);
                ui.add_space(8.0);
                picked
            });
            if let Some(room) = picked {
                self.act(Act::Room(room));
            }
        }
        form::group(ui, tr("Réglages"), |ui| {
            if locked && sparks::live() {
                ui.add_space(12.0);
                form::note(
                    ui,
                    tr(
                        "Changer le mode, la mise, les places payées ou les blindes rend ses Sparks à chacun : il faudra miser à nouveau.",
                    ),
                );
            }
            if recent && sparks::live() {
                let modes = [(false, tr("Tournoi")), (true, tr("Cashgame"))];
                let modes = modes.map(|(on, l)| (on, l.to_string()));
                let mut cash = house.is_cash();
                let hint = if cash {
                    tr("Chacun apporte ses Sparks et repart quand il veut avec ses jetons.")
                } else if self.play.winners > 1 && new.stake > 0 {
                    tr("Mêmes jetons pour tous, les derniers en jeu se partagent le pot.")
                } else {
                    tr("Mêmes jetons pour tous, le dernier en jeu emporte tout.")
                };
                pills(ui, tr("Mode"), hint, &mut cash, &modes);
                if cash != house.is_cash() {
                    house = House {
                        cash: u32::from(cash),
                        ..House::default()
                    };
                }
                if cash {
                    let blinds = [1u32, 2, 5, 10, 25];
                    let blinds = blinds.map(|n| (n, format!("{n} / {}", n * 2)));
                    let (least, most) = house.caves();
                    let hint = tf!(
                        "On s'assoit avec {} à {} Sparks",
                        poker::amount(least),
                        poker::amount(most)
                    );
                    pills(ui, tr("Blindes"), &hint, &mut house.cash, &blinds);
                }
            }
            if sparks::live() && !house.is_cash() {
                let free = |n: u32| {
                    if n == 0 {
                        tr("Gratuit").to_string()
                    } else {
                        n.to_string()
                    }
                };
                let stakes = [0u32, 10, 50, 200, 1000].map(|n| (n, free(n)));
                let hint = if self.play.knows_winners {
                    match new.stake {
                        0 => tr(
                            "En Sparks, par joueur. Avec une mise, tu choisis combien de places sont payées.",
                        ),
                        _ => tr("En Sparks, par joueur."),
                    }
                } else {
                    tr("En Sparks, par joueur. Le gagnant emporte tout.")
                };
                pills(ui, tr("Mise"), hint, &mut new.stake, &stakes);
                ui.horizontal(|ui| {
                    ui.label(tr("Ou le montant de ton choix"));
                    ui.spacing_mut().interact_size = vec2(96.0, 32.0);
                    let other = egui::DragValue::new(&mut new.stake)
                        .range(0..=MAX_STAKE)
                        .speed(0.0)
                        .update_while_editing(false);
                    ui.add(other);
                });
                ui.add_space(12.0);
                if self.play.knows_winners && new.stake > 0 {
                    let all = 1..=games::PRIZES.len() as u8;
                    let all: Vec<_> = all.map(|n| (n, winners_label(n))).collect();
                    let hint = match winners {
                        1 => tr("Le gagnant emporte tout.").to_string(),
                        n => tf!(
                            "Le pot se partage : {}. Il y a toujours moins de gagnants que de joueurs.",
                            split_text(n)
                        ),
                    };
                    pills(ui, tr("Places payées"), &hint, &mut winners, &all);
                }
            }
            let times = [15u8, 30, 60].map(|n| (n, format!("{n} s")));
            pills(ui, tr("Temps pour jouer"), "", &mut new.seconds, &times);
            if house.is_cash() {
                return;
            }
            let paces = [(2u8, tr("Courte")), (4, tr("Normale")), (8, tr("Longue"))];
            let paces = paces.map(|(n, l)| (n, l.to_string()));
            let hint = tf!("Les blindes montent toutes les {} minutes", new.level);
            pills(ui, tr("Partie"), &hint, &mut new.level, &paces);
            if recent {
                let until = |n: u8| (n, tf!("{} niveaux", n));
                let rebuys = [(0u8, tr("Non").to_string()), until(2), until(4), until(6)];
                let hint = match house.rebuy {
                    0 => tr("Éliminé, on ne revient pas.").to_string(),
                    n => tf!(
                        "On peut remettre sa mise, ou rejoindre la partie, pendant les {} premières minutes environ",
                        u32::from(n) * u32::from(new.level)
                    ),
                };
                pills(ui, tr("Recave"), &hint, &mut house.rebuy, &rebuys);
            }
        });
        if house != before {
            self.act(Act::House(house));
            return;
        }
        if winners != shared {
            self.act(Act::Winners(winners));
            return;
        }
        if new != s {
            self.act(Act::Setup(Setup::Poker(new)));
        }
    }

    fn ui_refuge_setup(&mut self, ui: &mut egui::Ui, s: RefugeSetup, t: &Table) {
        let mut new = s.clone();
        form::group(ui, tr("Réglages"), |ui| {
            // Un serveur d'avant les cartes ne connaît que le refuge.
            if self.play.knows_tests {
                let places = Place::ALL.map(|p| (p, refuge::place_name(p).to_string()));
                pills(ui, tr("Carte"), "", &mut new.place, &places);
            }
            let voices = [
                (Voices::Near, tr("De près")),
                (Voices::Meetings, tr("Aux réunions")),
                (Voices::Always, tr("Toujours")),
            ];
            let hint = refuge::voice_hint(s.voices);
            let voices = voices.map(|(v, l)| (v, l.to_string()));
            pills(ui, tr("Voix"), hint, &mut new.voices, &voices);
            let auto = tf!("Auto ({})", s.blowers_for(t.seats.len().max(4)));
            let blowers = [0u8, 1, 2, 3].map(|n| match n {
                0 => (n, auto.clone()),
                n => (n, n.to_string()),
            });
            let hint = tr("Jamais plus d'un pour trois flammes");
            pills(ui, tr("Souffleurs"), hint, &mut new.blowers, &blowers);
            // Ce que donne « Auto » pour cette table.
            let auto = RefugeSetup::default();
            let chores = [0u8, 5, 8].map(|n| match n {
                0 => (n, tf!("Auto ({})", auto.chores_each())),
                n => (n, n.to_string()),
            });
            let hint = tr("Plus il y en a, plus la partie dure");
            pills(ui, tr("Corvées par flamme"), hint, &mut new.chores, &chores);
            let talk = [45u16, 90, 150].map(|n| (n, format!("{n} s")));
            pills(ui, tr("Temps pour voter"), "", &mut new.talk, &talk);
            let breath = [0u8, 25, 40, 90].map(|n| match n {
                0 => (n, tf!("Auto ({} s)", auto.breath_for(t.seats.len().max(4)))),
                n => (n, format!("{n} s")),
            });
            pills(ui, tr("Entre deux souffles"), "", &mut new.breath, &breath);
            let hint = tr("Après un vote, dit si la personne chassée soufflait");
            form::toggle(ui, &mut new.reveal, tr("Révéler les rôles"), hint);
        });
        if new != s {
            self.act(Act::Setup(Setup::Refuge(new)));
        }
    }

    // -- La fin --------------------------------------------------------------

    fn ui_over(&mut self, ui: &mut egui::Ui, t: &Table, order: &[u8], seats: &Seats) {
        let all = ui.available_rect_before_wrap();
        let p = ui.painter().clone();
        let host = self.hosts(t);
        let kind = t.setup.kind();
        let order: Vec<usize> = order.iter().map(|i| usize::from(*i)).collect();
        let Some(first) = order.first() else { return };
        let gains = self.play.gains(t, &order);
        // Un seul gagnant : le pot, sous le titre, dit déjà tout.
        let prize = |i: usize| {
            let (_, won) = gains.iter().find(|g| g.0 == i && gains.len() > 1)?;
            Some(tf!("{} Sparks", poker::amount(*won)))
        };
        self.ui_podium(ui, all, (&t.id, &order), seats, |i| {
            (kind == Kind::Draw)
                .then(|| tf!("{} points", seats.all[i].score))
                .or_else(|| prize(i))
        });
        let middle = egui::Align2::CENTER_CENTER;
        let tied = kind == Kind::Draw && gains.len() > 1;
        let title = if tied && gains.iter().any(|g| Some(g.0) == seats.me) {
            tr("Égalité ! Tu partages le pot.").to_string()
        } else if tied {
            tf!("Égalité ! {} joueurs se partagent le pot.", gains.len())
        } else if seats.me == Some(*first) {
            tr("Tu gagnes la partie !").to_string()
        } else {
            tf!("{} gagne la partie !", seats.name(*first))
        };
        let font = theme::title_font((all.width() / 26.0).clamp(23.0, 40.0));
        let laid = emoji::fit(ui, &title, &font, Color32::WHITE, all.width() - 40.0);
        let size = laid.galley.size();
        let at = pos2(all.center().x - size.x / 2.0, all.top() + 16.0);
        // Le titre se détache du décor.
        let shade = at + vec2(0.0, 2.5);
        let dark = Color32::from_black_alpha(150);
        p.galley_with_override_text_color(shade, laid.galley.clone(), dark);
        p.galley(at, laid.galley.clone(), Color32::WHITE);
        laid.paint(ui, at);
        if let Some(text) = self.pot_text(t, &order) {
            let at = pos2(all.center().x, at.y + size.y + 14.0);
            p.text(at, middle, text, theme::bold_font(16.0), theme::HEART);
        }
        let rest: Vec<usize> = order.iter().copied().skip(3).collect();
        if !rest.is_empty() {
            let line = |(n, i): (usize, &usize)| match kind {
                Kind::Draw => format!("{}. {} ({})", n + 4, seats.name(*i), seats.all[*i].score),
                _ => match prize(*i) {
                    Some(won) => format!("{}. {} ({won})", n + 4, seats.name(*i)),
                    None => format!("{}. {}", n + 4, seats.name(*i)),
                },
            };
            let text: Vec<String> = rest.iter().enumerate().map(line).collect();
            let (font, white) = (FontId::proportional(14.5), Color32::WHITE);
            let laid = emoji::fit(ui, &text.join("   "), &font, white, all.width() - 40.0);
            let at = pos2(
                all.center().x - laid.galley.size().x / 2.0,
                all.bottom() - 91.0,
            );
            p.galley(at, laid.galley.clone(), white);
            laid.paint(ui, at);
        }
        let low =
            Rect::from_center_size(pos2(all.center().x, all.bottom() - 44.0), vec2(360.0, 48.0));
        let row = egui::Layout::left_to_right(egui::Align::Center);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(low).layout(row));
        if host {
            let button = Btn::main(tr("Rejouer")).icon(icons::REFRESH).wide();
            if button.show(&mut ui) {
                self.act(Act::Again);
            }
        } else {
            let font = FontId::proportional(15.0);
            let text = tr("Le gérant de la partie peut en relancer une.");
            ui.painter()
                .text(low.center(), middle, text, font, Color32::WHITE);
        }
    }

    /// Ce que devient le pot, sous le nom du gagnant. `order` : le classement, s'il y en
    /// a un.
    pub(super) fn pot_text(&self, t: &Table, order: &[usize]) -> Option<String> {
        let pot = self.play.pot(t);
        if pot == 0 {
            return None;
        }
        let nobody = |w: &Vec<String>| w.is_empty();
        if !kind_of_poker(t) && self.play.bet.winners.as_ref().is_some_and(nobody) {
            return Some(tr("Chacun retrouve sa mise.").to_string());
        }
        let me = t.me.map(usize::from);
        let gains = self.play.gains(t, order);
        let won = gains.iter().find(|g| Some(g.0) == me).map(|g| g.1);
        let waiting = self.play.wager.as_ref().is_some_and(|w| w.table == t.id);
        Some(match won.filter(|_| waiting) {
            Some(won) if won < pot => tf!("Ta part de {} Sparks arrive…", won),
            Some(_) => tf!("Le pot de {} Sparks arrive…", pot),
            None => tf!("Pot : {} Sparks", pot),
        })
    }

    /// Cette mise est-elle celle d'une partie que je rejoins en cours de route ?
    pub(super) fn enters_with(&self, table: &str) -> bool {
        self.play.wager.as_ref().is_some_and(|w| w.table == table)
    }

    // -- Les mises -----------------------------------------------------------

    /// Tient le registre au courant de la partie où j'ai misé.
    pub(super) fn wager_tick(&mut self) {
        if let Some(t) = self.play.table.as_deref() {
            // On va me proposer de miser : mon solde a pu changer ailleurs.
            let new = (t.id.clone(), self.play.stake_of(t));
            if new.1 > 0 && self.play.checked.as_ref() != Some(&new) {
                self.play.checked = Some(new);
                self.ask_sparks(Action::Open);
            }
        }
        let table = self.play.table.as_deref();
        // Assis à un tournoi en cours, qui attend ma mise.
        let entering = self.play.felt.rebuy == Rebuy::Asked
            && table.is_some_and(|t| t.me.is_some_and(|i| !t.seats[usize::from(i)].paid));
        if self.play.wager.is_none()
            && let Some(t) = table
            && self.play.stake_of(t) > 0
            && (entering
                || t.me.is_some_and(|i| t.seats[usize::from(i)].paid)
                    && self.play.settled.as_ref() != Some(&t.id))
            && !finished(t)
        {
            // Ou Zogmate a redémarré en pleine partie : ma mise y est toujours.
            let wager = Wager::new(t);
            self.play.settled = None;
            self.play.wager = Some(wager);
        }
        self.cash_tick();
        let away = self.view.is_none();
        let table = self.play.table.as_deref();
        let felt = &self.play.felt;
        let winners = self.play.winners;
        let prizes = table.map_or(0, |t| self.play.prizes(t).len());
        let stake = table.map(|t| self.play.stake(t));
        let here = self.view.as_ref().map_or(0, ServerView::my_channel);
        let Some(w) = &mut self.play.wager else {
            return;
        };
        let id = w.table.clone();
        let current = table.filter(|t| t.id == id);
        if let Some(t) = current.filter(|_| !w.even) {
            w.hear_order(t, winners, prizes);
            (w.gone, w.lost, w.channel) = (None, false, t.channel);
        }
        let (action, every) = match current {
            _ if let Some(claim) = &w.won => (claim.clone(), CLAIM),
            // Connexion perdue : je peux revenir. Le registre patiente un moment.
            None if away => return,
            _ if w.even => match w.even_news(current, &self.play.bet, here) {
                Some(news) => news,
                None => return,
            },
            Some(t) if t.me.is_some() => {
                let me = usize::from(t.me.unwrap_or_default());
                let players = t.seats.iter().filter(|s| s.paid).count() as u8;
                match &t.stage {
                    Stage::Waiting => (
                        Action::Playing {
                            table: id,
                            players: 0,
                        },
                        BEAT,
                    ),
                    Stage::Poker(p) => {
                        w.started = true;
                        let coming = felt.coming.get(me).is_some_and(|n| *n > 0);
                        match p.hands.get(me).map(|h| h.status) {
                            // J'arrive en cours de partie : ma place m'attend.
                            _ if entering && let Some(stake) = stake => (stake, RETRY),
                            // Trop tard : si ma mise est partie, elle me revient.
                            _ if !t.seats[me].paid => (Action::Concede { table: id }, BEAT),
                            // Je me recave : la table m'attend.
                            Some(Status::Out) if felt.rebuy == Rebuy::Asked => {
                                let entry = felt.entries.get(me).map_or(1, |n| *n) + 1;
                                (Action::Rebuy { table: id, entry }, RETRY)
                            }
                            // Tant que je peux revenir, je n'ai pas perdu.
                            Some(Status::Out) if felt.rebuy == Rebuy::Open || coming => {
                                (Action::Playing { table: id, players }, BEAT)
                            }
                            // Encore trop de joueurs devant moi : ma place n'est pas payée.
                            // Sinon, le classement dira ce que j'ai gagné.
                            Some(Status::Out) if left_in(p, felt) >= prizes => {
                                (Action::Concede { table: id }, BEAT)
                            }
                            _ => (Action::Playing { table: id, players }, BEAT),
                        }
                    }
                    _ => (Action::Concede { table: id }, BEAT),
                }
            }
            None if w.started => match w.poker_vanished(here) {
                Some(news) => news,
                None => return,
            },
            // J'ai quitté la table.
            _ if w.started => (Action::Concede { table: id }, BEAT),
            _ => (Action::Unstake { table: id }, BEAT),
        };
        let due = (w.said.as_ref()).is_none_or(|(a, at)| *a != action || at.elapsed() >= every);
        if due {
            w.said = Some((action.clone(), Instant::now()));
            self.ask_sparks(action);
        }
    }

    /// Mon compte vient de changer : le pot que j'attends est peut-être arrivé.
    pub(super) fn wager_news(&mut self) {
        if let Some(w) = self.play.wager.as_mut().filter(|w| w.won.is_some()) {
            w.said = None;
        }
        if let Some(s) = &mut self.play.cash {
            s.news();
        }
    }

    /// Réponse du registre à propos d'une mise.
    pub(super) fn wager_answer(
        &mut self,
        action: &Action,
        stake: Option<&zogmate_registre::pots::Stake>,
        ticket: Option<&zogmate_registre::signed::Receipt>,
    ) {
        self.cash_answer(action, stake);
        if let (
            Action::Stake { table, .. }
            | Action::StakeShared { table, .. }
            | Action::Wager { table, .. }
            | Action::Rebuy { table, .. }
            | Action::Bring { table, .. },
            Some(ticket),
        ) = (action, ticket)
        {
            // En cours de partie, elle est déjà suivie.
            let followed = self.play.wager.as_ref().is_some_and(|w| w.table == *table);
            let first = matches!(
                action,
                Action::Stake { .. } | Action::StakeShared { .. } | Action::Wager { .. }
            );
            if first && !followed {
                self.play.wager = Some(match &self.play.table {
                    Some(t) if t.id == *table => Wager::new(t),
                    // La table a changé entre-temps : la mise se reprend.
                    _ => Wager {
                        table: table.clone(),
                        pot: 0,
                        said: None,
                        started: false,
                        won: None,
                        even: matches!(action, Action::Wager { .. }),
                        channel: 0,
                        gone: None,
                        lost: false,
                    },
                });
            }
            if self.play.table.as_ref().is_some_and(|t| t.id == *table) {
                self.act(Act::Ticket {
                    body: ticket.body.clone(),
                    signature: ticket.signature.clone(),
                });
            }
        }
        let about = match action {
            Action::Stake { table, .. }
            | Action::StakeShared { table, .. }
            | Action::Wager { table, .. }
            | Action::Ranking { table, .. }
            | Action::Unstake { table }
            | Action::Playing { table, .. }
            | Action::Rebuy { table, .. }
            | Action::Concede { table }
            | Action::Claim { table } => table,
            _ => return,
        };
        let Some(w) = self.play.wager.as_mut().filter(|w| w.table == *about) else {
            return;
        };
        let Some(stake) = stake else {
            // Reprise, ou rendue avant le début.
            self.play.settle();
            return;
        };
        w.pot = stake.pot;
        match stake.fate {
            Fate::Open | Fate::Playing | Fate::Cashed => {}
            Fate::Won => {
                // Un registre d'avant le partage ne dit pas ce que j'ai gagné : tout.
                let (pot, won) = (stake.pot, stake.won);
                let shared = (1..pot).contains(&won);
                self.play.settle();
                self.toast_won(if shared { won } else { pot }, shared);
            }
            Fate::Lost => self.play.settle(),
            Fate::Refunded => {
                self.play.settle();
                self.toast_to(
                    tr("Les mises ont été rendues : chacun retrouve ses Sparks."),
                    false,
                    Go::Sparks,
                );
            }
        }
        // J'ai concédé : il ne me reste rien à dire.
        if matches!(action, Action::Concede { .. }) {
            self.play.settle();
        }
    }
}

/// Le fond du jeu et son motif, sous une salle d'attente ou une feuille. La table de
/// poker et le podium ont leur décor.
fn ground(ui: &egui::Ui, kind: Kind, stage: &Stage) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, 0.0, pal().chat);
    if !matches!(stage, Stage::Waiting | Stage::Draw(_)) {
        return;
    }
    let style = styles::of(kind);
    let motif = &style.pattern;
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let line = Stroke::new(motif.width, look::rgb(style.pattern_color(pal().dark)));
    let [w, h] = motif.step;
    for row in 0..(rect.height() / h).ceil() as usize {
        for col in 0..(rect.width() / w).ceil() as usize {
            let corner = rect.min + vec2(col as f32 * w, row as f32 * h);
            for shape in &motif.shapes {
                let points = shape.iter().map(|[x, y]| corner + vec2(*x, *y));
                p.add(egui::Shape::line(points.collect(), line));
            }
        }
    }
}

fn kind_of_poker(t: &Table) -> bool {
    t.setup.kind() == Kind::Poker
}

/// La partie est finie, et ses gagnants sont connus.
fn finished(t: &Table) -> bool {
    match &t.stage {
        Stage::Over(_) => true,
        Stage::Refuge(r) => r.phase == RefugePhase::Over,
        Stage::Wolves(w) => w.phase == WolfPhase::Over,
        _ => false,
    }
}

/// Qui gagne les mises d'un jeu hors poker.
fn split_rule(kind: Kind) -> &'static str {
    match kind {
        Kind::Draw => tr(
            "Le gagnant emporte tout, et une égalité se partage. Partir en cours de partie fait perdre sa mise. Elle est rendue si la partie est annulée.",
        ),
        _ => tr(
            "Le camp gagnant se partage tout, éliminés compris. Partir en cours de partie fait perdre sa mise. Elle est rendue si la partie est annulée.",
        ),
    }
}

/// Un jeu à choisir : son dessin, son nom, ce qu'on y fait.
fn choice_card(ui: &mut egui::Ui, kind: Kind, width: f32) -> bool {
    let _style = theme::dress(ui.ctx(), kind);
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(vec2(width, 262.0), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name(kind)));
    let painted = motion::painted(ui);
    let fill = if r.has_focus() { p.raised } else { p.panel };
    blaze::body(ui, &r, (rect, 22.0), (fill, p.raised));
    let top = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(width - 16.0, 140.0));
    art(ui.painter(), top, kind, Place::default(), 0);
    let at = pos2(rect.left() + 18.0, top.bottom() + 24.0);
    let left = egui::Align2::LEFT_CENTER;
    ui.painter()
        .text(at, left, name(kind), theme::title_font(20.0), p.strong);
    let font = FontId::proportional(14.0);
    let text = (ui.painter()).layout(pitch(kind).to_string(), font, p.text, width - 36.0);
    ui.painter().galley(at + vec2(0.0, 16.0), text, p.text);
    motion::press(ui, &r, painted, 0.03);
    r.clicked()
}

/// Un réglage à choisir en pastilles, sous son nom.
pub(super) fn pills<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut T,
    choices: &[(T, String)],
) {
    pills_and(ui, label, hint, value, choices, |_, _| {});
}

/// Les mêmes, avec autre chose au bout de la rangée.
fn pills_and<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut T,
    choices: &[(T, String)],
    more: impl FnOnce(&mut egui::Ui, &mut T),
) {
    ui.add_space(12.0);
    ui.label(theme::bold(label, 14.5));
    if !hint.is_empty() {
        ui.add_space(2.0);
        form::note(ui, hint);
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (v, label) in choices {
            if form::pill(ui, label, value == v) {
                *value = v.clone();
            }
        }
        more(ui, value);
    });
    ui.add_space(12.0);
}

/// Combien de places sont payées, en quelques mots.
fn winners_label(n: u8) -> String {
    match n {
        1 => tr("Le 1er").to_string(),
        n => tf!("Les {} premiers", n),
    }
}

/// Le partage du pot : « 50 / 30 / 20 % ».
pub(super) fn split_text(places: u8) -> String {
    let parts = games::PRIZES[usize::from(places).clamp(1, games::PRIZES.len()) - 1];
    let parts: Vec<String> = parts.iter().map(u32::to_string).collect();
    format!("{} %", parts.join(" / "))
}

/// Ceux qui ont encore des jetons, ou qui en reçoivent au prochain coup.
fn left_in(p: &games::PokerView, felt: &Felt) -> usize {
    let coming = |i: usize| felt.coming.get(i).is_some_and(|n| *n > 0);
    let inside = p.hands.iter().enumerate();
    let inside = inside.filter(|(i, h)| h.status != Status::Out || coming(*i));
    inside.count()
}

/// Les réglages, pour qui ne les choisit pas.
fn ui_summary(ui: &mut egui::Ui, t: &Table, play: &Play) {
    let (house, room) = (play.felt.house, play.room);
    let mut tags = vec![];
    if !kind_of_poker(t) && play.bet.stake > 0 {
        tags.push(tf!("Mise : {} Sparks", play.bet.stake));
    }
    if t.setup.kind() == Kind::Poker && room > 0 {
        tags.push(super::parlor::room_name(room).to_string());
    }
    match &t.setup {
        Setup::Draw(d) => {
            tags.push(tf!("{} manches", d.rounds));
            tags.push(tf!("{} par dessin", games::turn_label(d.seconds)));
            tags.push(
                if d.english {
                    tr("Mots en anglais")
                } else {
                    tr("Mots en français")
                }
                .to_string(),
            );
            if t.custom > 0 {
                tags.push(tf!("{} mots ajoutés", t.custom));
            }
        }
        Setup::Poker(s) if house.is_cash() => {
            let (small, big) = house.blinds();
            tags.push(tr("Cashgame").to_string());
            tags.push(tf!("Blindes {} / {}", small, big));
            tags.push(tf!("{} s pour jouer", s.seconds));
        }
        Setup::Poker(s) => {
            if house.rebuy > 0 {
                tags.push(tf!("Recave jusqu'au niveau {}", house.rebuy));
            }
            tags.push(match s.stake {
                0 => tr("Gratuit").to_string(),
                n => tf!("Mise : {} Sparks", n),
            });
            if s.stake > 0 && play.winners > 1 {
                tags.push(winners_label(play.winners));
            }
            tags.push(tf!("{} s pour jouer", s.seconds));
            tags.push(tf!("Blindes toutes les {} min", s.level));
        }
        Setup::Refuge(s) => {
            let voices = match s.voices {
                Voices::Near => tr("Voix de près"),
                Voices::Meetings => tr("Voix aux réunions"),
                Voices::Always => tr("Voix toujours ouvertes"),
            };
            tags.push(refuge::place_name(s.place).to_string());
            tags.push(voices.to_string());
            let blowers = s.blowers_for(t.seats.len().max(4));
            tags.push(tf!("Souffleurs : {}", blowers));
            tags.push(tf!("{} corvées chacun", s.chores_each()));
            tags.push(tf!("{} s pour voter", s.talk));
        }
        Setup::Wolves(s) => {
            form::note(ui, &wolves::cast_text(s, t.seats.len()));
            if s.mayor {
                tags.push(tr("Avec un maire").to_string());
            }
            if !s.reveal {
                tags.push(tr("Rôles secrets").to_string());
            }
            tags.push(tf!("{} de débat", games::turn_label(s.talk)));
        }
    }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for text in &tags {
            form::tag(ui, text, pal().text);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::games::{PokerSetup, Seat};

    /// Un tournoi fini dans cet ordre, vu par `me`.
    fn over(me: u8, order: &[u8]) -> Table {
        let seat = |name: &str| Seat {
            identity: name.into(),
            name: name.into(),
            here: true,
            paid: true,
            score: 0,
        };
        Table {
            id: "t".into(),
            channel: 7,
            setup: Setup::Poker(PokerSetup {
                stake: 50,
                ..Default::default()
            }),
            custom: 0,
            host: "Ana".into(),
            seats: ["Ana", "Bob", "Zoe"].map(seat).to_vec(),
            me: Some(me),
            stage: Stage::Over(order.to_vec()),
            left: 0,
            total: 0,
        }
    }

    #[test]
    fn a_closed_table_is_never_conceded() {
        let long_ago = |s| Instant::now().checked_sub(Duration::from_secs(s));
        let mut w = Wager::new(&over(0, &[]));
        w.started = true;
        assert!(w.poker_vanished(7).is_none(), "le temps de la voir revenir");
        w.gone = long_ago(5);
        let (said, _) = w.poker_vanished(7).unwrap();
        assert_eq!(said, Action::Claim { table: "t".into() });

        // Parti ailleurs : ma place m'attend, puis j'ai perdu.
        let mut w = Wager::new(&over(0, &[]));
        w.gone = long_ago(100);
        assert!(w.poker_vanished(8).is_none());
        w.gone = long_ago(250);
        let quit = Action::Concede { table: "t".into() };
        assert_eq!(w.poker_vanished(8).unwrap().0, quit);
        // Connexion perdue : je me tais plus longtemps.
        w.lost = true;
        assert!(w.poker_vanished(7).is_none());
    }

    #[test]
    fn the_end_of_a_tournament_is_remembered() {
        let said = |me, winners, prizes| {
            let t = over(me, &[2, 0, 1]);
            let mut w = Wager::new(&t);
            w.hear_order(&t, winners, prizes);
            w.won.unwrap()
        };
        let table = || "t".to_string();
        assert_eq!(said(2, 1, 1), Action::Claim { table: table() });
        assert_eq!(said(0, 1, 1), Action::Concede { table: table() });
        let order = vec!["Zoe".to_string(), "Ana".to_string()];
        let shared = Action::Ranking {
            table: table(),
            order,
        };
        assert_eq!(said(0, 2, 2), shared);
        assert_eq!(said(1, 2, 2), Action::Concede { table: table() });
    }
}

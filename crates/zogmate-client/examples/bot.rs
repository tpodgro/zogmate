//! Client automatique pour les démonstrations et les tests manuels :
//! `cargo run --example bot -- 127.0.0.1 Alice [--share] [--share-sound] [--camera [--camera-apart]] [--file chemin] [--say "texte"] [--channel Nom] [--mute] [--deaf] [--card poll|event] [--vote N] [--skin 0,0,1,3] [--play] [--bold] [--stake] [--cheer] [--host draw|poker|refuge|wolves [--seats N] [--room N] [--wager N]]`

use std::sync::Arc;
use std::time::{Duration, Instant};
use zogmate_client::audio::{AudioOptions, Controls, TransmitMode};
use zogmate_client::camera;
use zogmate_client::screen::{CameraOptions, CameraPlace, CameraSize, ShareOptions};
use zogmate_client::session::{Command, ConnectParams, Event, Session};
use zogmate_proto::card::{CardBody, Meeting, Poll};
use zogmate_proto::games::{
    Act, CHEER_EVERY, CHEERS, DrawPhase, Felt, Ink, Kind, Move, Setup, Stage, THROW_EVERY, THROWS,
    Table, Wager,
};
use zogmate_proto::refuge::{
    BREATH, NOTICE, Place, RefugeAct, RefugePhase, RefugeView, SPEED, Steps,
};
use zogmate_proto::wolves::{WolvesView, robot};
use zogmate_proto::{ChatTarget, ClientMsg, ServerMsg};
use zogmate_registre::http::Answer;
use zogmate_registre::signed::{Action, Request};
use zogmate_server::games::chart::{Point, chart, far, pack, unpack};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let server = args.first().cloned().unwrap_or_else(|| "127.0.0.1".into());
    let nick = args.get(1).cloned().unwrap_or_else(|| "Bot".into());
    let flag = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1).cloned())
    };

    if flag("--stake") {
        ask(&nick, Action::Open);
    }
    let s = Session::connect(ConnectParams {
        server,
        nickname: nick.clone(),
        password: value("--password"),
        home: home(&nick),
        audio: AudioOptions {
            input_device: None,
            output_device: None,
            test_tone: true,
            null_output: true,
            bitrate: 32_000,
        },
        controls: Controls::new(
            if flag("--talk") {
                TransmitMode::Continuous
            } else {
                TransmitMode::PushToTalk
            },
            -45,
            1.0,
        ),
        notify: Arc::new(|| {}),
        follow: Arc::new(|_| {}),
    });
    let mut channel = 0;
    let mut me = String::new();
    let mut night: Option<Night> = None;
    let mut winners = 1;
    let mut bet = Wager::default();
    loop {
        match s.events.recv_timeout(Duration::from_secs(3600)) {
            Ok(Event::Server(ServerMsg::Welcome {
                your_id,
                clients,
                channels,
                ..
            })) => {
                channel = clients
                    .iter()
                    .find(|c| c.id == your_id)
                    .map(|c| c.channel)
                    .unwrap_or(1);
                let mine = clients.iter().find(|c| c.id == your_id);
                me = mine.map(|c| c.identity.clone()).unwrap_or_default();
                // `--channel Nom` : rejoint ce canal avant de parler.
                if let Some(wanted) = value("--channel")
                    && let Some(c) = channels.iter().find(|c| c.name == wanted)
                {
                    channel = c.id;
                    s.msg(ClientMsg::JoinChannel {
                        channel: c.id,
                        password: None,
                    });
                    std::thread::sleep(Duration::from_millis(300));
                }
                println!("{nick} connecté");
                // `--skin 0,0,1,3` : la tenue de sa flamme, un numéro par famille.
                if let Some(skin) = value("--skin") {
                    let skin = skin.split(',').filter_map(|n| n.parse().ok());
                    s.msg(ClientMsg::SetSkin(skin.collect()));
                }
                if flag("--mute") || flag("--deaf") {
                    s.msg(ClientMsg::SetState {
                        muted: true,
                        deafened: flag("--deaf"),
                    });
                }
                // `--secret` : contenu sensible. `--life 60` : effacé après 60 s.
                let marks = zogmate_proto::Marks {
                    lifetime: value("--life").and_then(|v| v.parse().ok()).unwrap_or(0),
                    sensitive: flag("--secret"),
                };
                if let Some(text) = value("--say") {
                    s.msg(if marks == Default::default() {
                        ClientMsg::Chat {
                            target: ChatTarget::Channel(channel),
                            text,
                            file: None,
                        }
                    } else {
                        ClientMsg::ChatMarked {
                            target: ChatTarget::Channel(channel),
                            text,
                            file: None,
                            marks,
                        }
                    });
                }
                if let Some(kind) = value("--card") {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs());
                    let body = if kind == "poll" {
                        CardBody::Poll(Poll {
                            question: "On joue à quoi ce soir ? 🎮".into(),
                            answers: ["Rocket League 🚗", "Valheim", "Among Us 🔪"]
                                .map(String::from)
                                .into(),
                            multiple: false,
                            duration: 24 * 3600,
                        })
                    } else {
                        CardBody::Event(Meeting {
                            name: "Soirée raclette 🧀".into(),
                            about: "Chacun apporte un truc, je m'occupe du fromage.".into(),
                            start: now + 26 * 3600,
                            end: now + 30 * 3600,
                            place: "Chez Lucie".into(),
                        })
                    };
                    s.msg(ClientMsg::ChatCard {
                        target: ChatTarget::Channel(channel),
                        body,
                        marks,
                    });
                }
                if let Some(path) = value("--file") {
                    s.send(Command::SendFile {
                        target: ChatTarget::Channel(channel),
                        path: path.into(),
                        text: String::new(),
                        marks,
                    });
                }
                if let Some(channel) = value("--twitch") {
                    s.msg(ClientMsg::SetTwitch(channel));
                }
                if flag("--share-voices") {
                    s.msg(ClientMsg::ShareVoices(true));
                }
                if flag("--share") || flag("--share-screen") {
                    s.send(Command::StartShare(ShareOptions {
                        source: if flag("--share-screen") {
                            zogmate_client::screen::Source::Primary
                        } else {
                            zogmate_client::screen::Source::Pattern
                        },
                        camera: flag("--camera").then(|| CameraOptions {
                            id: camera::list().first().map_or(0, |c| c.id),
                            place: if flag("--camera-apart") {
                                CameraPlace::Apart
                            } else {
                                CameraPlace::BottomRight
                            },
                            size: CameraSize::Medium,
                        }),
                        audio: flag("--share-sound"),
                        ..Default::default()
                    }));
                }
                if flag("--poke") {
                    std::thread::sleep(Duration::from_secs(4));
                    for c in clients.iter().filter(|c| c.id != your_id) {
                        s.msg(ClientMsg::Poke {
                            client: c.id,
                            message: "Tu viens jouer ?".into(),
                            voice: 1,
                        });
                    }
                }
                // `--cheer` : réagit sans arrêt dans la partie, aussi vite que permis.
                if flag("--cheer") {
                    let to = s.sender();
                    std::thread::spawn(move || {
                        for e in CHEERS.iter().cycle().skip(your_id as usize * 5) {
                            let _ = to.send(Command::Send(ClientMsg::Cheer((*e).into())));
                            std::thread::sleep(Duration::from_millis(CHEER_EVERY));
                        }
                    });
                }
                // `--throw` : lance sans arrêt des objets sur les autres joueurs.
                if flag("--throw") {
                    let to = s.sender();
                    std::thread::spawn(move || {
                        for (n, item) in THROWS.iter().cycle().enumerate() {
                            let seat = (n % 3) as u8;
                            let item = (*item).into();
                            let _ = to.send(Command::Send(ClientMsg::Throw { seat, item }));
                            std::thread::sleep(Duration::from_millis(THROW_EVERY));
                        }
                    });
                }
                if let Some(key) = value("--key") {
                    s.msg(ClientMsg::UsePrivilegeKey { key });
                }
            }
            // `--watch` : regarde tous les partages d'écran, et dit toutes les
            // deux secondes ce qui en arrive.
            Ok(Event::Server(ServerMsg::ClientUpdated(c)))
                if c.sharing && c.nickname != nick && flag("--watch") =>
            {
                s.send(Command::Watch(c.id));
                let screens = s.screens.clone();
                std::thread::spawn(move || {
                    let mut before = 0;
                    loop {
                        std::thread::sleep(Duration::from_secs(2));
                        let views = screens.lock().unwrap();
                        let Some(v) = views.get(&c.id) else { break };
                        let at = |x: usize, y: usize| {
                            let i = (y * v.height / 100 * v.width + x * v.width / 100) * 4;
                            v.rgba.get(i..i + 3).map(<[u8]>::to_vec).unwrap_or_default()
                        };
                        println!(
                            "{} : {}x{}, {}, {} images, couleurs {:?} {:?} {:?}",
                            c.nickname,
                            v.width,
                            v.height,
                            if v.video { "H.264" } else { "JPEG" },
                            v.version - before,
                            at(25, 25),
                            at(75, 25),
                            at(50, 75),
                        );
                        before = v.version;
                    }
                });
            }
            // `--vote N` : répond N à chaque sondage ou évènement.
            Ok(Event::Server(ServerMsg::Cards(list))) => {
                let Some(n) = value("--vote").and_then(|v| v.parse().ok()) else {
                    continue;
                };
                for (id, card) in list {
                    if card.choices_of(&me).is_empty() {
                        s.msg(ClientMsg::Vote {
                            id,
                            choices: vec![n],
                        });
                    }
                }
            }
            // `--play` : rejoint la partie du canal et y joue. `--host poker` :
            // en propose une, et la commence à `--seats` joueurs.
            Ok(Event::Server(ServerMsg::Games(list))) if value("--host").is_some() => {
                let open = list.iter().any(|b| b.channel == channel);
                let kind = match value("--host").as_deref() {
                    Some("poker") => Kind::Poker,
                    Some("refuge") => Kind::Refuge,
                    Some("wolves") => Kind::Wolves,
                    _ => Kind::Draw,
                };
                if !open {
                    s.msg(ClientMsg::Game(Act::Open(Setup::new(kind))));
                    if let Some(room) = value("--room").and_then(|v| v.parse().ok()) {
                        s.msg(ClientMsg::Game(Act::Room(room)));
                    }
                    if let Some(stake) = value("--wager").and_then(|v| v.parse().ok()) {
                        s.msg(ClientMsg::Game(Act::Wager(stake)));
                    }
                }
            }
            Ok(Event::Server(ServerMsg::Winners(n))) => winners = n,
            Ok(Event::Server(ServerMsg::Wager(w))) => bet = w,
            // Il s'assoit avec les spectateurs.
            Ok(Event::Server(ServerMsg::Table(Some(_)) | ServerMsg::Poker(..)))
                if flag("--sit") =>
            {
                s.msg(ClientMsg::Game(Act::Watch(true)));
            }
            Ok(Event::Server(ServerMsg::Poker(t, felt)))
                if flag("--play") && felt.house.is_cash() =>
            {
                cash(&s, &nick, &t, &felt);
                play(&s, &t, usize::MAX, flag("--bold"));
            }
            Ok(Event::Server(ServerMsg::Table(Some(t)) | ServerMsg::Poker(t, _)))
                if flag("--play") =>
            {
                let seats = value("--seats").and_then(|v| v.parse().ok()).unwrap_or(2);
                if flag("--stake") {
                    stake(&s, &nick, &t, winners, &bet);
                }
                let unpaid = bet.stake > 0 && t.seats.iter().any(|s| !s.paid);
                let seats = if unpaid { usize::MAX } else { seats };
                play(&s, &t, seats, flag("--bold"));
                if let Stage::Refuge(v) = &t.stage {
                    println!("{:?} : {} sur {}, {:?}", v.phase, v.done, v.total, v.ending);
                }
                if let (Stage::Wolves(v), Some(seat)) = (&t.stage, t.me) {
                    prowl(&s, v, seat, t.seats.len());
                }
                night = match (night.take(), &t.stage) {
                    (before, Stage::Refuge(v)) => {
                        let mut n = before.unwrap_or_default();
                        if let Setup::Refuge(r) = &t.setup {
                            n.place = r.place;
                        }
                        n.look(&s, v, t.me);
                        Some(n)
                    }
                    _ => None,
                };
            }
            // Il accepte toutes les pauses, et en propose une avec `--pause`.
            Ok(Event::Server(ServerMsg::Recess(r))) if flag("--play") => {
                if r.ballot.is_some_and(|b| b.mine.is_none()) {
                    s.msg(ClientMsg::Game(Act::Ballot(true)));
                } else if r.paused.is_none() && flag("--pause") {
                    s.msg(ClientMsg::Game(Act::Pause(true)));
                }
            }
            Ok(Event::Server(ServerMsg::Steps(steps))) if flag("--play") => {
                if let Some(n) = &mut night {
                    n.step(&s, steps);
                }
            }
            Ok(Event::Disconnected { reason, .. }) => {
                println!("{nick} déconnecté : {reason}");
                break;
            }
            Ok(Event::Server(ServerMsg::Chat(m))) => println!("[{}] {}", m.from_name, m.text),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = channel;
}

/// Une braise dessinée, trait par trait.
fn doodle() -> Vec<Ink> {
    let line = |ink, width, points: Vec<(u16, u16)>| Ink::Line {
        start: true,
        ink,
        width,
        points,
    };
    let round = |x: f32, y: f32, r: f32| {
        let at = move |i: i32| {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            ((x + r * a.cos()) as u16, (y + r * a.sin()) as u16)
        };
        (0..=24).map(at).collect::<Vec<_>>()
    };
    vec![
        line(1, 12, round(600.0, 480.0, 230.0)),
        Ink::Fill {
            ink: 10,
            at: (600, 480),
        },
        line(1, 12, round(520.0, 420.0, 24.0)),
        line(1, 12, round(680.0, 420.0, 24.0)),
        line(
            8,
            24,
            vec![(480, 560), (540, 610), (600, 625), (660, 610), (720, 560)],
        ),
        line(
            14,
            24,
            vec![
                (120, 780),
                (300, 740),
                (480, 790),
                (700, 745),
                (900, 790),
                (1080, 750),
            ],
        ),
        line(9, 12, vec![(960, 120), (960, 40)]),
        line(9, 12, vec![(1020, 170), (1100, 130)]),
    ]
}

fn home(nick: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("zogmate-bot-{nick}"))
}

/// Une demande au registre d'essai, `ZOGMATE_SPARKS_URL`.
fn ask(nick: &str, action: Action) -> Option<Answer> {
    let url = std::env::var("ZOGMATE_SPARKS_URL").ok()?;
    let (cert, key) = zogmate_client::net::load_or_create_identity(&home(nick)).ok()?;
    let now = zogmate_registre::now();
    let request = Request::sign(cert.as_ref(), key.secret_der(), now, action).ok()?;
    let body = serde_json::to_string(&request).ok()?;
    let mut reply = ureq::post(url).send(body).ok()?;
    serde_json::from_str(&reply.body_mut().read_to_string().ok()?).ok()
}

/// Dépose sa mise, puis dit au registre comment la partie se passe.
fn stake(s: &Session, nick: &str, t: &Table, winners: u8, bet: &Wager) {
    let Some(seat) = t.me.map(usize::from) else {
        return;
    };
    let table = t.id.clone();
    let amount = t.setup.stake().max(bet.stake);
    let action = match &t.stage {
        Stage::Waiting if bet.stake > 0 && !t.seats[seat].paid => Action::Wager { table, amount },
        _ if let Some(order) = bet.winners.clone() => Action::Ranking { table, order },
        Stage::Waiting if amount > 0 && !t.seats[seat].paid => match winners {
            1 => Action::Stake { table, amount },
            places => Action::StakeShared {
                table,
                amount,
                places,
            },
        },
        Stage::Over(order) if winners > 1 => {
            let first = order.iter().take(winners.into());
            let name = |i: &u8| t.seats[usize::from(*i)].identity.clone();
            Action::Ranking {
                table,
                order: first.map(name).collect(),
            }
        }
        Stage::Over(order) if order.first() == Some(&(seat as u8)) => Action::Claim { table },
        Stage::Over(_) => Action::Concede { table },
        _ => return,
    };
    let Some(answer) = ask(nick, action.clone()) else {
        println!("mise : pas de réponse à {action:?}");
        return;
    };
    println!(
        "mise : {:?}, solde {}",
        answer.state.stake, answer.state.balance
    );
    if let Some(ticket) = answer.ticket {
        s.msg(ClientMsg::Game(Act::Ticket {
            body: ticket.body,
            signature: ticket.signature,
        }));
    }
}

/// Prend cinquante grosses blindes, et tient le registre au courant des comptes.
fn cash(s: &Session, nick: &str, t: &Table, felt: &Felt) {
    if t.me.is_none() {
        s.msg(ClientMsg::Game(Act::Join));
        return;
    }
    let table = t.id.clone();
    if felt.brought > 0 {
        let over = matches!(&t.stage, Stage::Poker(p) if p.over);
        if over && felt.hand > 0 {
            let nets = felt.nets.clone();
            let hand = felt.hand;
            ask(nick, Action::Books { table, hand, nets });
        }
        return;
    }
    let bring = Action::Bring {
        table,
        amount: felt.house.blinds().1 * 50,
        before: 0,
    };
    let Some(ticket) = ask(nick, bring).and_then(|a| a.ticket) else {
        println!("cave refusée");
        return;
    };
    s.msg(ClientMsg::Game(Act::Ticket {
        body: ticket.body,
        signature: ticket.signature,
    }));
}

/// Joue sans réfléchir, avec le temps d'une personne.
fn play(s: &Session, t: &Table, seats: usize, bold: bool) {
    let act = |a| s.msg(ClientMsg::Game(a));
    let Some(me) = t.me else {
        if t.stage == Stage::Waiting {
            act(Act::Join);
        }
        return;
    };
    let mine = t.seats[usize::from(me)].identity == t.host;
    match &t.stage {
        Stage::Waiting
            if mine
                && t.seats.len() >= seats
                && (t.setup.stake() == 0 || t.seats.iter().all(|s| s.paid)) =>
        {
            act(Act::Start)
        }
        Stage::Draw(d) if d.artist == me && d.phase == DrawPhase::Choosing => {
            std::thread::sleep(Duration::from_secs(2));
            act(Act::Pick(0));
            for ink in doodle() {
                std::thread::sleep(Duration::from_millis(350));
                act(Act::Ink(vec![ink]));
            }
        }
        Stage::Draw(d) if d.phase == DrawPhase::Drawing && d.artist == me => {
            println!("mot : {}", d.word);
        }
        Stage::Draw(d) if d.phase == DrawPhase::Drawing && t.left + 500 > t.total => {
            std::thread::sleep(Duration::from_millis(900 + u64::from(me) * 700));
            act(Act::Guess(
                ["Un ballon ?", "Le soleil", "Une orange"][usize::from(me) % 3].into(),
            ));
        }
        Stage::Poker(p) if p.turn == Some(me) => {
            std::thread::sleep(Duration::from_millis(1500));
            let roll = (p.number as usize + p.board.len() + usize::from(me)) % 5;
            act(Act::Play(match roll {
                _ if bold && p.raise.1 > 0 => Move::Raise(p.raise.1),
                0 if p.raise.0 > 0 => Move::Raise(p.raise.0),
                4 if p.call > p.blinds.1 * 3 => Move::Fold,
                _ if p.call > 0 => Move::Call,
                _ => Move::Check,
            }));
        }
        _ => {}
    }
}

/// Au village : il fait ce que ferait un joueur, après y avoir pensé un moment.
fn prowl(s: &Session, v: &WolvesView, me: u8, seats: usize) {
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as usize / 1000 + usize::from(me));
    let dice = |n: usize| {
        seed = seed.wrapping_mul(7919).wrapping_add(4517);
        (seed >> 7) % n
    };
    let Some(act) = robot(v, me, seats, dice) else {
        return;
    };
    let to = s.sender();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500 + u64::from(me) * 350));
        let _ = to.send(Command::Send(ClientMsg::Game(Act::Wolves(act))));
    });
}

/// Une nuit au refuge : il va de corvée en corvée, ou souffle qui passe.
#[derive(Default)]
struct Night {
    me: u8,
    view: Option<RefugeView>,
    place: Place,
    /// Quand je pourrai souffler.
    ready: Option<Instant>,
    voted: bool,
    at: Point,
    leap: Option<u8>,
    path: Vec<Point>,
    /// Reste sur place jusque-là, puis finit cette corvée.
    busy: Option<(Instant, u8)>,
    last: Option<Instant>,
}

impl Night {
    fn look(&mut self, s: &Session, v: &RefugeView, me: Option<u8>) {
        let Some(me) = me else { return };
        self.me = me;
        let alive = !v.gone.contains(&me);
        if v.phase != RefugePhase::Meeting {
            self.voted = false;
        } else if alive && !self.voted {
            self.voted = true;
            std::thread::sleep(Duration::from_millis(2500 + 600 * u64::from(me)));
            // Tous contre le premier qui n'est pas encore éteint.
            let who = (0..12).find(|i| *i != me && !v.gone.contains(i));
            act(s, RefugeAct::Vote(who));
        }
        if v.phase != RefugePhase::Night {
            self.path.clear();
            self.busy = None;
        }
        self.ready = Some(Instant::now() + Duration::from_millis(v.breath.into()));
        self.view = Some(v.clone());
    }

    fn step(&mut self, s: &Session, steps: Steps) {
        if self.leap != Some(steps.leap) {
            self.leap = Some(steps.leap);
            self.at = unpack(steps.me);
            self.path.clear();
        }
        let dt = self
            .last
            .map_or(0.0, |l| l.elapsed().as_secs_f32().min(0.2));
        self.last = Some(Instant::now());
        let Some(v) = &self.view else { return };
        if v.phase != RefugePhase::Night {
            return;
        }
        let blower = v.blowers.contains(&self.me);
        let alive = !v.gone.contains(&self.me);
        let ready = self.ready.is_some_and(|r| Instant::now() >= r);
        let c = chart(self.place);
        if alive
            && !blower
            && let Some((i, _)) =
                (steps.ashes.iter()).find(|(_, at)| c.sees(self.at, unpack(*at), NOTICE))
        {
            act(s, RefugeAct::Report(*i));
        }
        let prey = steps.seen.iter().find(|(i, _)| !v.blowers.contains(i));
        if let Some((i, at)) = prey.filter(|_| blower && alive && ready) {
            let at = unpack(*at);
            if c.sees(self.at, at, BREATH) {
                act(s, RefugeAct::Blow(*i));
            }
            self.path = c.way(self.at, at);
        }
        if let Some((until, chore)) = self.busy {
            if Instant::now() < until {
                return;
            }
            self.busy = None;
            act(s, RefugeAct::Chore(chore));
            return;
        }
        if self.path.is_empty() {
            let left: Vec<u8> = v.chores.iter().filter(|c| !c.1).map(|c| c.0).collect();
            let nth = usize::from(self.me) + self.at.0 as usize;
            let next = left.get(nth % left.len().max(1)).copied();
            let next = next.unwrap_or((nth % c.chores.len()) as u8);
            let to = &c.chores[usize::from(next)];
            if far(self.at, (to.x, to.y)) < 1.0 {
                self.busy = Some((Instant::now() + Duration::from_secs(3), next));
                return;
            }
            self.path = c.way(self.at, (to.x, to.y));
        }
        let mut left = SPEED * 0.9 * dt;
        while left > 0.0
            && let Some(to) = self.path.first().copied()
        {
            let long = far(self.at, to);
            if long <= left {
                self.at = to;
                self.path.remove(0);
                left -= long;
            } else {
                let k = left / long;
                let along = |a: f32, b: f32| a + (b - a) * k;
                self.at = (along(self.at.0, to.0), along(self.at.1, to.1));
                left = 0.0;
            }
        }
        let leap = steps.leap;
        let at = pack(self.at);
        act(s, RefugeAct::Walk { at, leap });
    }
}

fn act(s: &Session, a: RefugeAct) {
    s.msg(ClientMsg::Game(Act::Refuge(a)));
}

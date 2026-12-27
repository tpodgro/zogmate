//! Client automatique pour les démonstrations et les tests manuels :
//! `cargo run --example bot -- 127.0.0.1 Alice [--share] [--share-sound] [--camera [--camera-apart]] [--file chemin] [--say "texte"] [--channel Nom] [--mute] [--deaf] [--card poll|event] [--vote N] [--skin 0,0,1,3] [--play] [--bold] [--stake] [--cheer] [--host draw|poker [--seats N]]`

use std::sync::Arc;
use std::time::Duration;
use zogmate_client::audio::{AudioOptions, Controls, TransmitMode};
use zogmate_client::camera;
use zogmate_client::screen::{CameraOptions, CameraPlace, CameraSize, ShareOptions};
use zogmate_client::session::{Command, ConnectParams, Event, Session};
use zogmate_proto::card::{CardBody, Meeting, Poll};
use zogmate_proto::games::{
    Act, CHEER_EVERY, CHEERS, DrawPhase, Felt, Ink, Kind, Move, Setup, Stage, Table,
};
use zogmate_proto::{ChatTarget, ClientMsg, ServerMsg};
use zogmate_registre::http::Answer;
use zogmate_registre::signed::{Action, Request};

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
                    _ => Kind::Draw,
                };
                if !open {
                    s.msg(ClientMsg::Game(Act::Open(Setup::new(kind))));
                }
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
                    stake(&s, &nick, &t);
                }
                play(&s, &t, seats, flag("--bold"));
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
fn stake(s: &Session, nick: &str, t: &Table) {
    let Some(seat) = t.me.map(usize::from) else {
        return;
    };
    let table = t.id.clone();
    let amount = t.setup.stake();
    let action = match &t.stage {
        Stage::Waiting if amount > 0 && !t.seats[seat].paid => Action::Stake { table, amount },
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

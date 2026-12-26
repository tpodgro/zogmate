//! Client automatique pour les démonstrations et les tests manuels :
//! `cargo run --example bot -- 127.0.0.1 Alice [--share] [--share-sound] [--camera [--camera-apart]] [--file chemin] [--say "texte"] [--channel Nom] [--mute] [--deaf] [--card poll|event] [--vote N] [--skin 0,0,1,3]`

use std::sync::Arc;
use std::time::Duration;
use zogmate_client::audio::{AudioOptions, Controls, TransmitMode};
use zogmate_client::camera;
use zogmate_client::screen::{CameraOptions, CameraPlace, CameraSize, ShareOptions};
use zogmate_client::session::{Command, ConnectParams, Event, Session};
use zogmate_proto::card::{CardBody, Meeting, Poll};
use zogmate_proto::{ChatTarget, ClientMsg, ServerMsg};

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

    let s = Session::connect(ConnectParams {
        server,
        nickname: nick.clone(),
        password: value("--password"),
        home: std::env::temp_dir().join(format!("zogmate-bot-{nick}")),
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

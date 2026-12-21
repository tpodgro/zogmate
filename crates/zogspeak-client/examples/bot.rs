//! Client automatique pour les démonstrations et les tests manuels :
//! `cargo run --example bot -- 127.0.0.1 Alice [--share] [--file chemin] [--say "texte"]`

use std::sync::Arc;
use std::time::Duration;
use zogspeak_client::audio::{AudioOptions, Controls, TransmitMode};
use zogspeak_client::screen::ShareOptions;
use zogspeak_client::session::{Command, ConnectParams, Event, Session};
use zogspeak_proto::{ChatTarget, ClientMsg, ServerMsg};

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
        home: std::env::temp_dir().join(format!("zogspeak-bot-{nick}")),
        audio: AudioOptions {
            input_device: None,
            output_device: None,
            test_tone: true,
            null_output: true,
            denoise: false,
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
    });
    let mut channel = 0;
    loop {
        match s.events.recv_timeout(Duration::from_secs(3600)) {
            Ok(Event::Server(ServerMsg::Welcome {
                your_id, clients, ..
            })) => {
                channel = clients
                    .iter()
                    .find(|c| c.id == your_id)
                    .map(|c| c.channel)
                    .unwrap_or(1);
                println!("{nick} connecté");
                if let Some(text) = value("--say") {
                    s.msg(ClientMsg::Chat {
                        target: ChatTarget::Channel(channel),
                        text,
                        file: None,
                    });
                }
                if let Some(path) = value("--file") {
                    s.send(Command::SendFile {
                        target: ChatTarget::Channel(channel),
                        path: path.into(),
                        text: String::new(),
                    });
                }
                if flag("--share") {
                    s.send(Command::StartShare(ShareOptions {
                        test_pattern: true,
                        ..Default::default()
                    }));
                }
                if let Some(key) = value("--key") {
                    s.msg(ClientMsg::UsePrivilegeKey { key });
                }
            }
            Ok(Event::Disconnected { reason }) => {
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

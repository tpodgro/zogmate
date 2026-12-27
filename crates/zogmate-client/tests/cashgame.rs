//! Un cashgame entier : un vrai serveur, de vrais clients et un vrai registre des
//! Sparks. À part des autres tests, parce que la clé du registre vaut pour tout
//! le processus.

use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zogmate_client::audio::{AudioOptions, Controls, TransmitMode};
use zogmate_client::net;
use zogmate_client::session::{ConnectParams, Event, Session};
use zogmate_proto::games::{Act, Felt, House, Kind, Move, Setup, Stage, Table};
use zogmate_proto::{ClientMsg, ServerMsg};
use zogmate_registre::http::{Answer, Service};
use zogmate_registre::ledger::Ledger;
use zogmate_registre::rules::Catalogue;
use zogmate_registre::signed::{Action, Request, Seal};

const HOME: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

struct Player<'a> {
    s: Session,
    home: std::path::PathBuf,
    bank: &'a Service,
}

impl Player<'_> {
    fn act(&self, act: Act) {
        self.s.msg(ClientMsg::Game(act));
    }

    fn ask(&self, action: Action) -> Answer {
        let (cert, key) = net::load_or_create_identity(&self.home).unwrap();
        let now = zogmate_registre::now();
        let request = Request::sign(cert.as_ref(), key.secret_der(), now, action).unwrap();
        let body = serde_json::to_vec(&request).unwrap();
        let (status, answer) = self.bank.ask(&body, HOME, now);
        assert_eq!(status, 200, "{answer}");
        serde_json::from_value(answer).unwrap()
    }

    /// Attend que la table soit comme il faut.
    fn table<T>(&self, what: &str, f: impl Fn(&Table, &Felt) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.s.events.recv_timeout(left) {
                Ok(Event::Server(ServerMsg::Poker(t, felt))) => {
                    if let Some(v) = f(&t, &felt) {
                        return v;
                    }
                }
                Ok(_) => {}
                Err(_) => panic!("délai dépassé : {what}"),
            }
        }
    }

    /// Prend `amount` jetons. Rend la preuve donnée au serveur.
    fn bring(&self, table: &str, amount: u32, before: u32) -> Act {
        let answer = self.ask(Action::Bring {
            table: table.into(),
            amount,
            before,
        });
        let ticket = answer.ticket.expect("une preuve");
        let ticket = Act::Ticket {
            body: ticket.body,
            signature: ticket.signature,
        };
        self.act(ticket.clone());
        ticket
    }
}

fn connect(server: &str, nick: &str, home: &Path) -> Session {
    let s = Session::connect(ConnectParams {
        server: server.into(),
        nickname: nick.into(),
        password: None,
        home: home.into(),
        audio: AudioOptions {
            input_device: None,
            output_device: None,
            test_tone: true,
            null_output: true,
            bitrate: 32_000,
        },
        controls: Controls::new(TransmitMode::PushToTalk, -45, 1.0),
        notify: Arc::new(|| {}),
        follow: Arc::new(|_| {}),
    });
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match s.events.recv_timeout(left).expect("bienvenue") {
            Event::Server(ServerMsg::Welcome { .. }) => return s,
            Event::Disconnected { reason, .. } => panic!("connexion échouée : {reason}"),
            _ => {}
        }
    }
}

#[test]
fn sparks_follow_the_chips() {
    let dir = std::env::temp_dir().join(format!("zogmate-cashgame-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let seal = Seal::load_or_generate(&dir).unwrap();
    // SAFETY : le seul test de ce fichier, et rien d'autre ne tourne encore.
    unsafe { std::env::set_var("ZOGMATE_SPARKS_KEY", zogmate_registre::hex(&seal.public())) };

    let cfg = zogmate_server::config::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        upnp: false,
        ..Default::default()
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let running = rt
        .block_on(async { zogmate_server::start(&cfg, &dir.join("data")) })
        .unwrap();
    let server = running.addr.to_string();
    let homes = ["Ana", "Bob"].map(|n| dir.join(n));
    let [ana, bob] = [("Ana", 0), ("Bob", 1)].map(|(n, i)| connect(&server, n, &homes[i]));

    // La table s'ouvre, et dit qui est qui.
    ana.msg(ClientMsg::Game(Act::Open(Setup::new(Kind::Poker))));
    let mut ledger = Ledger::open(&dir.join("journal.jsonl"), Catalogue::builtin()).unwrap();
    for home in &homes {
        let (cert, _) = net::load_or_create_identity(home).unwrap();
        let id = zogmate_proto::identity_of(&cert);
        let now = zogmate_registre::now();
        ledger.act(&id, Action::Open, now).unwrap();
        ledger.adjust(&id, 500, "essai", now).unwrap();
    }
    let bank = Service::new(ledger, seal, "x".into());
    let [ana, bob] = [(ana, 0), (bob, 1)].map(|(s, i)| Player {
        s,
        home: homes[i].clone(),
        bank: &bank,
    });
    let house = House { rebuy: 0, cash: 1 };
    ana.act(Act::House(house));
    bob.act(Act::Join);
    let id = ana.table("deux joueurs", |t, f| {
        (t.seats.len() == 2 && f.house == house).then(|| t.id.clone())
    });

    let ticket = ana.bring(&id, 100, 0);
    ana.table("mes jetons", |_, f| (f.brought == 100).then_some(()));
    // La même preuve ne sert pas deux fois, et celle d'un autre jamais.
    ana.act(ticket.clone());
    bob.act(ticket);
    bob.bring(&id, 60, 0);
    bob.table("les jetons de Bob", |_, f| (f.brought == 60).then_some(()));
    ana.act(Act::Start);

    // Tout sur la table, jusqu'à ce que quelqu'un gagne le coup.
    let players = [&ana, &bob];
    let end = Instant::now() + Duration::from_secs(60);
    let mut books = [None, None];
    while books.iter().any(Option::is_none) {
        assert!(Instant::now() < end, "aucun coup gagné");
        for (i, p) in players.iter().enumerate() {
            while let Ok(ev) = p.s.events.try_recv() {
                let Event::Server(ServerMsg::Poker(t, f)) = ev else {
                    continue;
                };
                if let Stage::Poker(v) = &t.stage {
                    let chips: u32 = v.hands.iter().map(|h| h.chips).sum();
                    let pot = if v.over { 0 } else { v.pot };
                    assert_eq!(chips + pot + f.coming.iter().sum::<u32>(), 160);
                    if v.turn == Some(i as u8) && books[i].is_none() {
                        let all = Move::Raise(v.raise.1);
                        p.act(Act::Play(if v.raise.1 > 0 { all } else { Move::Call }));
                    }
                }
                if books[i].is_none() && f.nets.iter().any(|(_, n)| *n != 0) {
                    books[i] = Some((f.hand, f.nets.clone()));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(books[0], books[1]);
    let (hand, nets) = books[0].clone().unwrap();
    assert_eq!(nets.iter().map(|(_, n)| n).sum::<i64>(), 0);

    // Chacun quitte la table et retrouve ses jetons en Sparks.
    let leave = |p: &Player| {
        p.act(Act::Leave);
        p.ask(Action::CashOut {
            table: id.clone(),
            hand,
            nets: nets.clone(),
        });
    };
    leave(&ana);
    leave(&bob);
    let balances = players.map(|p| p.ask(Action::Open).state.balance);
    assert_eq!(balances.iter().sum::<u32>(), 1000);
    assert!(balances.contains(&560) && balances.contains(&440));
    drop(running);
    let _ = std::fs::remove_dir_all(&dir);
}

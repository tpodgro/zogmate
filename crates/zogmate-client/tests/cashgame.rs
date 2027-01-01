//! Un cashgame entier, puis un tournoi rejoint en cours de route : un vrai serveur, de vrais clients et un vrai registre des
//! Sparks. À part des autres tests, parce que la clé du registre vaut pour tout
//! le processus.

use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zogmate_client::audio::{AudioOptions, Controls, TransmitMode};
use zogmate_client::net;
use zogmate_client::session::{ConnectParams, Event, Session};
use zogmate_proto::games::{
    Act, CHIPS, DrawPhase, Felt, House, Kind, MAX_WAGER, Move, PokerSetup, Rebuy, Setup, Stage,
    Table, Wager,
};
use zogmate_proto::{ClientId, ClientMsg, ServerMsg};
use zogmate_registre::http::{Answer, Service};
use zogmate_registre::ledger::Ledger;
use zogmate_registre::rules::Catalogue;
use zogmate_registre::signed::{Action, Request, Seal};

const HOME: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

struct Player<'a> {
    s: Session,
    me: ClientId,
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

    /// Quitte cette table, et attend que le serveur l'ait vu : sinon, un autre pourrait
    /// vouloir en ouvrir une nouvelle trop tôt.
    fn quit(&self, table: &str) {
        self.act(Act::Leave);
        self.table("parti", |t, _| {
            (t.id == table && t.me.is_none()).then_some(())
        });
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

    /// Pareil, pour un jeu hors poker, dont la mise arrive juste avant la table.
    fn bet<T>(&self, what: &str, f: impl Fn(&Table, &Wager) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(20);
        let mut wager = None;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.s.events.recv_timeout(left) {
                Ok(Event::Server(ServerMsg::Wager(w))) => wager = Some(w),
                Ok(Event::Server(ServerMsg::Table(Some(t)))) => {
                    if let Some(v) = f(&t, &wager.take().expect("la mise avant la table")) {
                        return v;
                    }
                }
                Ok(_) => {}
                Err(_) => panic!("délai dépassé : {what}"),
            }
        }
    }

    /// Dépose sa mise dans un jeu hors poker.
    fn wager(&self, table: &str, amount: u32) {
        let answer = self.ask(Action::Wager {
            table: table.into(),
            amount,
        });
        let ticket = answer.ticket.expect("une preuve");
        self.act(Act::Ticket {
            body: ticket.body,
            signature: ticket.signature,
        });
    }

    /// Dépose la mise d'un tournoi. Rend la preuve donnée au serveur.
    fn stake(&self, table: &str, amount: u32) -> Act {
        let answer = self.ask(Action::Stake {
            table: table.into(),
            amount,
        });
        let ticket = answer.ticket.expect("une preuve");
        let ticket = Act::Ticket {
            body: ticket.body,
            signature: ticket.signature,
        };
        self.act(ticket.clone());
        ticket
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

fn connect(server: &str, nick: &str, home: &Path) -> (Session, ClientId) {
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
            Event::Server(ServerMsg::Welcome { your_id, .. }) => return (s, your_id),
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
    let homes = ["Ana", "Bob", "Zoe"].map(|n| dir.join(n));
    let [ana, bob, zoe] =
        [("Ana", 0), ("Bob", 1), ("Zoe", 2)].map(|(n, i)| connect(&server, n, &homes[i]));

    // La table s'ouvre, et dit qui est qui.
    ana.0
        .msg(ClientMsg::Game(Act::Open(Setup::new(Kind::Poker))));
    let mut ledger = Ledger::open(&dir.join("journal.jsonl"), Catalogue::builtin()).unwrap();
    for home in &homes {
        let (cert, _) = net::load_or_create_identity(home).unwrap();
        let id = zogmate_proto::identity_of(&cert);
        let now = zogmate_registre::now();
        ledger.act(&id, Action::Open, now).unwrap();
        ledger.adjust(&id, 500, "essai", now).unwrap();
    }
    let bank = Service::new(ledger, seal, "x".into());
    let [ana, bob, zoe] = [(ana, 0), (bob, 1), (zoe, 2)].map(|((s, me), i)| Player {
        s,
        me,
        home: homes[i].clone(),
        bank: &bank,
    });
    let house = House { rebuy: 0, cash: 1 };
    ana.act(Act::House(house));
    // Les connexions n'ont pas d'ordre entre elles : la table doit être ouverte.
    bob.table("la table", |_, _| Some(()));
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
        p.quit(&id);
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
    changes_the_stakes(&ana, &bob);
    joins_a_paid_tournament(&ana, &bob, &zoe);
    shares_the_pot([&ana, &bob, &zoe]);
    draws_for_sparks([&ana, &bob, &zoe]);
    drop(running);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Un Gribouille avec une mise : elle change, chacun mise, deux joueurs s'en vont, et le
/// dernier emporte tout. Puis une partie fermée trop tôt, où chacun retrouve sa mise.
fn draws_for_sparks(players: [&Player; 3]) {
    let [ana, bob, zoe] = players;
    let balances = || players.map(|p| p.ask(Action::Open).state.balance);
    let before = balances();
    // Chacun attend de voir la table ouverte pour s'y asseoir.
    let join = |before: &str| {
        for p in [bob, zoe] {
            p.bet("une table ouverte", |t, _| {
                (t.stage == Stage::Waiting && t.id != before).then_some(())
            });
            p.act(Act::Join);
            // Assis avant que le suivant n'arrive : les places se donnent dans l'ordre.
            p.bet("une place", |t, _| {
                (t.id != before && t.me.is_some()).then_some(())
            });
        }
    };
    ana.act(Act::Open(Setup::new(Kind::Draw)));
    join("");
    ana.bet("trois joueurs", |t, w| {
        (t.seats.len() == 3).then(|| assert_eq!(w, &Wager::default()))
    });
    // La mise est plafonnée, et seul le gérant la choisit.
    bob.act(Act::Wager(10));
    ana.act(Act::Wager(5000));
    let old = ana.bet("la mise", |t, w| {
        (w.stake > 0).then(|| {
            assert_eq!(w.stake, MAX_WAGER);
            t.id.clone()
        })
    });
    bob.wager(&old, MAX_WAGER);
    ana.bet("la mise de Bob", |t, _| t.seats[1].paid.then_some(()));
    ana.act(Act::Wager(30));
    let id = ana.bet("une autre mise", |t, w| {
        (w.stake == 30).then(|| {
            assert!(t.id != old && t.seats.iter().all(|s| !s.paid));
            t.id.clone()
        })
    });
    bob.ask(Action::Unstake { table: old });
    let begin = |id: &str| {
        for p in players {
            p.wager(id, 30);
        }
        ana.bet("trois mises", |t, _| {
            t.seats.iter().all(|s| s.paid).then_some(())
        });
        ana.act(Act::Start);
        for p in players {
            p.bet("la partie", |t, _| {
                matches!(&t.stage, Stage::Draw(d) if d.phase == DrawPhase::Choosing).then_some(())
            });
            p.ask(Action::Playing {
                table: id.into(),
                players: 3,
            });
        }
    };
    begin(&id);
    assert_eq!(balances(), before.map(|b| b - 30));

    // On n'enlève personne ; on peut partir, et on y perd sa mise.
    ana.act(Act::Pick(0));
    let names = ana.bet("le dessin", |t, _| {
        let drawing = matches!(&t.stage, Stage::Draw(d) if d.phase == DrawPhase::Drawing);
        drawing.then(|| {
            t.seats
                .iter()
                .map(|s| s.identity.clone())
                .collect::<Vec<_>>()
        })
    });
    ana.act(Act::Remove(names[1].clone()));
    refused(ana, "on n'enlève personne d'une partie avec mise");
    for p in [zoe, bob] {
        p.act(Act::Leave);
        p.ask(Action::Concede { table: id.clone() });
    }
    let winners = ana.bet("la fin", |t, w| {
        let over = matches!(t.stage, Stage::Over(_));
        assert_eq!(over, w.winners.is_some());
        w.winners.clone()
    });
    assert_eq!(winners, names[..1]);
    ana.ask(Action::Ranking {
        table: id.clone(),
        order: winners,
    });
    let won = balances();
    assert_eq!(won, [before[0] + 60, before[1] - 30, before[2] - 30]);

    // Une autre, que le gérant ferme en plein milieu.
    ana.act(Act::Again);
    join(&id);
    let next = ana.bet("trois joueurs", |t, w| {
        (t.seats.len() == 3 && t.id != id).then(|| {
            assert_eq!((w.stake, &w.winners), (30, &None));
            t.id.clone()
        })
    });
    begin(&next);
    ana.act(Act::Close);
    for p in players {
        p.ask(Action::Ranking {
            table: next.clone(),
            order: vec![],
        });
    }
    assert_eq!(balances(), won);
}

/// Attend que le serveur refuse ce que ce joueur vient de demander.
fn refused(p: &Player, why: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match p.s.events.recv_timeout(left).expect("un refus") {
            Event::Server(ServerMsg::Error { message }) if message == why => return,
            _ => {}
        }
    }
}

/// Le pot partagé entre les deux premiers : le serveur dit qui ils sont, et le registre
/// donne sa part à chacun.
fn shares_the_pot(players: [&Player; 3]) {
    let [ana, bob, zoe] = players;
    let before = players.map(|p| p.ask(Action::Open).state.balance);
    let stake = 100;
    let setup = Setup::Poker(PokerSetup {
        stake,
        ..Default::default()
    });
    ana.act(Act::Open(setup));
    let old = ana.table("tournoi", |t, _| {
        let new = t.setup.stake() == stake && t.stage == Stage::Waiting;
        new.then(|| t.id.clone())
    });
    bob.act(Act::Join);
    ana.table("deux joueurs", |t, _| (t.seats.len() == 2).then_some(()));
    // Un seul gagnant au départ. En changer après une mise la rend.
    bob.stake(&old, stake);
    ana.table("la mise de Bob", |t, _| t.seats[1].paid.then_some(()));
    bob.act(Act::Winners(3));
    ana.act(Act::Winners(2));
    let id = ana.table("deux places payées", |t, _| {
        (t.id != old).then(|| {
            assert!(t.seats.iter().all(|s| !s.paid));
            t.id.clone()
        })
    });
    bob.ask(Action::Unstake { table: old });
    zoe.act(Act::Join);
    ana.table("trois joueurs", |t, _| (t.seats.len() == 3).then_some(()));
    for p in players {
        let answer = p.ask(Action::StakeShared {
            table: id.clone(),
            amount: stake,
            places: 2,
        });
        let ticket = answer.ticket.expect("une preuve");
        p.act(Act::Ticket {
            body: ticket.body,
            signature: ticket.signature,
        });
    }
    let names: Vec<String> = ana.table("trois mises", |t, _| {
        let names = || t.seats.iter().map(|s| s.identity.clone()).collect();
        t.seats.iter().all(|s| s.paid).then(names)
    });
    ana.act(Act::Start);
    ana.ask(Action::Playing {
        table: id.clone(),
        players: 3,
    });

    // Le gérant ne peut ni enlever un adversaire, ni annuler la partie.
    ana.act(Act::Remove(names[1].clone()));
    refused(ana, "on n'enlève personne d'une partie avec mise");
    ana.act(Act::Close);
    refused(ana, "un tournoi avec mise se joue jusqu'au bout");
    ana.s.msg(ClientMsg::Move {
        client: bob.me,
        channel: 1,
    });
    refused(
        ana,
        "tu joues des Sparks contre cette personne : attends la fin de la partie",
    );

    // Zoé s'en va la première ; les deux autres jouent leur tapis jusqu'au bout.
    zoe.act(Act::Leave);
    zoe.ask(Action::Concede { table: id.clone() });
    let end = Instant::now() + Duration::from_secs(60);
    let mut orders = [None, None];
    while orders.iter().any(Option::is_none) {
        assert!(Instant::now() < end, "partie sans fin");
        for (i, p) in [ana, bob].iter().enumerate() {
            while let Ok(ev) = p.s.events.try_recv() {
                let Event::Server(ServerMsg::Poker(t, _)) = ev else {
                    continue;
                };
                match &t.stage {
                    Stage::Poker(v) if v.turn == Some(i as u8) => {
                        let all = Move::Raise(v.raise.1);
                        p.act(Act::Play(if v.raise.1 > 0 { all } else { Move::Call }));
                    }
                    Stage::Over(order) if t.id == id => {
                        let of = |i: &u8| t.seats[usize::from(*i)].identity.clone();
                        orders[i] = Some((order.clone(), order.iter().map(of).collect()));
                    }
                    _ => {}
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let (order, names): (Vec<u8>, Vec<String>) = orders[0].clone().unwrap();
    assert_eq!(orders[0], orders[1]);
    assert_eq!((order.len(), order[2]), (3, 2));
    for p in [ana, bob] {
        p.ask(Action::Ranking {
            table: id.clone(),
            order: names[..2].to_vec(),
        });
    }
    let after = players.map(|p| p.ask(Action::Open).state.balance);
    let won = |seat: u8| after[usize::from(seat)] + stake - before[usize::from(seat)];
    assert_eq!([won(order[0]), won(order[1]), won(2)], [195, 105, 0]);
    ana.act(Act::Close);
}

/// Tant qu'on peut se recaver, quelqu'un entre dans la partie en déposant sa mise.
fn joins_a_paid_tournament(ana: &Player, bob: &Player, zoe: &Player) {
    let stake = 50;
    ana.act(Act::Open(Setup::Poker(PokerSetup {
        stake,
        ..Default::default()
    })));
    let id = ana.table("tournoi", |t, _| {
        (t.setup.stake() == stake).then(|| t.id.clone())
    });
    ana.act(Act::House(House { rebuy: 2, cash: 0 }));
    bob.act(Act::Join);
    ana.table("deux joueurs", |t, _| (t.seats.len() == 2).then_some(()));
    ana.stake(&id, stake);
    bob.stake(&id, stake);
    ana.table("deux mises", |t, _| {
        t.seats.iter().all(|s| s.paid).then_some(())
    });
    ana.act(Act::Start);
    let playing = |players| Action::Playing {
        table: id.clone(),
        players,
    };
    ana.ask(playing(2));

    zoe.table("partie ouverte", |t, f| {
        let started = matches!(t.stage, Stage::Poker(_));
        (t.id == id && started && f.rebuy == Rebuy::Open).then_some(())
    });
    zoe.act(Act::Join);
    // Sa place l'attend, sans jetons tant que sa mise n'est pas là.
    zoe.table("une place", |t, f| {
        (t.me == Some(2) && f.rebuy == Rebuy::Asked).then(|| {
            assert!(!t.seats[2].paid);
            assert_eq!((f.coming[2], f.entries[2]), (0, 0));
        })
    });
    let ticket = zoe.stake(&id, stake);
    zoe.table("des jetons", |t, f| {
        t.seats[2].paid.then(|| {
            assert_eq!((f.coming[2], f.entries[2]), (CHIPS, 1));
        })
    });
    // La même preuve ne donne pas deux fois des jetons.
    zoe.act(ticket);
    let told = ana.table("trois mises", |t, _| {
        let paid = t.seats.iter().filter(|s| s.paid).count();
        (paid == 3).then_some(paid as u8)
    });
    let pot = ana.ask(playing(told)).state.stake.unwrap().pot;
    assert_eq!(pot, 3 * stake);
    // Partie, elle a perdu sa mise et ne revient pas.
    zoe.act(Act::Leave);
    zoe.table("partie", |t, f| {
        (t.me.is_none() && f.rebuy == Rebuy::No).then_some(())
    });
    for p in [bob, ana] {
        p.quit(&id);
    }
}

/// Le gérant change la mise alors que tout le monde a misé : chacun reste assis,
/// retrouve ses Sparks et mise à nouveau.
fn changes_the_stakes(ana: &Player, bob: &Player) {
    let setup = |stake| {
        Setup::Poker(PokerSetup {
            stake,
            ..Default::default()
        })
    };
    let balances = || [ana, bob].map(|p| p.ask(Action::Open).state.balance);
    let before = balances();
    ana.act(Act::Open(setup(50)));
    let old = ana.table("tournoi", |t, _| {
        (t.setup.stake() == 50).then(|| t.id.clone())
    });
    bob.act(Act::Join);
    ana.table("deux joueurs", |t, _| (t.seats.len() == 2).then_some(()));
    let ticket = ana.stake(&old, 50);
    bob.stake(&old, 50);
    let all_paid = |t: &Table| t.seats.iter().all(|s| s.paid);
    ana.table("deux mises", |t, _| all_paid(t).then_some(()));

    // La recave change sans toucher aux mises.
    let house = House { rebuy: 4, cash: 0 };
    ana.act(Act::House(house));
    ana.table("recave", |t, f| {
        (f.house == house).then(|| assert!(t.id == old && all_paid(t)))
    });

    // La mise, elle, repart de zéro sur une nouvelle table.
    ana.act(Act::Setup(setup(80)));
    let changed = |t: &Table, f: &Felt| {
        (t.setup.stake() == 80).then(|| {
            assert_ne!(t.id, old);
            assert_eq!((t.seats.len(), f.house), (2, house));
            assert!(t.seats.iter().all(|s| !s.paid));
            t.id.clone()
        })
    };
    let id = ana.table("nouvelle mise", changed);
    assert_eq!(bob.table("nouvelle mise", changed), id);
    for p in [ana, bob] {
        p.ask(Action::Unstake { table: old.clone() });
    }
    assert_eq!(balances(), before);
    // L'ancienne preuve ne vaut plus rien.
    ana.act(ticket);
    bob.stake(&id, 80);
    ana.table("la mise de Bob", |t, _| {
        t.seats[1].paid.then(|| assert!(!t.seats[0].paid))
    });
    ana.stake(&id, 80);
    ana.table("deux mises", |t, _| all_paid(t).then_some(()));

    // Passer en cashgame rend aussi les mises, et changer les blindes les jetons.
    ana.act(Act::House(House { rebuy: 0, cash: 1 }));
    let cash = ana.table("cashgame", |t, f| {
        f.house.is_cash().then(|| {
            assert!(t.id != id && t.setup.stake() == 0);
            t.id.clone()
        })
    });
    for p in [ana, bob] {
        p.ask(Action::Unstake { table: id.clone() });
    }
    bob.bring(&cash, 100, 0);
    bob.table("jetons", |_, f| (f.brought == 100).then_some(()));
    ana.act(Act::House(House { rebuy: 0, cash: 2 }));
    bob.table("nouvelles blindes", |t, f| {
        (f.house.cash == 2).then(|| {
            assert_ne!(t.id, cash);
            assert_eq!((f.brought, f.coming[1], t.seats[1].paid), (0, 0, false));
        })
    });
    bob.ask(Action::CashOut {
        table: cash,
        hand: 0,
        nets: vec![],
    });
    assert_eq!(balances(), before);
    ana.act(Act::Close);
}

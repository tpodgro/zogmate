//! Les robots et le mode test : un vrai serveur et de vrais clients. À part des autres
//! tests, parce que la clé du registre vaut pour tout le processus.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zogmate_client::audio::{AudioOptions, Controls, TransmitMode};
use zogmate_client::net;
use zogmate_client::session::{ConnectParams, Event, Session};
use zogmate_proto::games::{Act, Kind, Setup, Stage, Table, Test};
use zogmate_proto::refuge::{Ending, RefugePhase, RefugeTest, RefugeView, Trick};
use zogmate_proto::wolves::{Role, WolfEnding, WolfPhase, WolfTest, WolvesView};
use zogmate_proto::{ClientMsg, ServerMsg};
use zogmate_registre::signed::{Seal, Unlocked};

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
    wait(&s, "bienvenue", |m| {
        matches!(m, ServerMsg::Welcome { .. }).then_some(())
    });
    s
}

fn wait<T>(s: &Session, what: &str, f: impl Fn(&ServerMsg) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match s.events.recv_timeout(left) {
            Ok(Event::Server(m)) => {
                if let Some(v) = f(&m) {
                    return v;
                }
            }
            Ok(Event::Disconnected { reason, .. }) => panic!("{what} : {reason}"),
            Ok(_) => {}
            Err(_) => panic!("délai dépassé : {what}"),
        }
    }
}

fn table(s: &Session, what: &str, want: impl Fn(&Table) -> bool) {
    wait(s, what, |m| match m {
        ServerMsg::Table(Some(t)) => want(t).then_some(()),
        _ => None,
    });
}

fn night(s: &Session, what: &str, want: impl Fn(&RefugeView) -> bool) {
    table(s, what, |t| matches!(&t.stage, Stage::Refuge(r) if want(r)));
}

fn village(s: &Session, what: &str, want: impl Fn(&WolvesView) -> bool) {
    table(s, what, |t| matches!(&t.stage, Stage::Wolves(w) if want(w)));
}

fn play(s: &Session, act: Act) {
    s.msg(ClientMsg::Game(act));
}

fn refusal(s: &Session) -> String {
    wait(s, "un refus", |m| match m {
        ServerMsg::Error { message } => Some(message.clone()),
        _ => None,
    })
}

fn robots(t: &Table) -> usize {
    t.seats.iter().filter(|s| s.robot()).count()
}

/// Donne au serveur la preuve de ce que cette personne a débloqué.
fn prove(s: &Session, seal: &Seal, identity: &str, all: bool) {
    let receipt = seal.receipt(&Unlocked {
        identity: identity.into(),
        all,
        items: vec![],
        since: None,
        alpha: false,
        badges: vec![],
        shown: vec![],
        wishes: vec![],
    });
    s.msg(ClientMsg::SetReceipt {
        body: receipt.body.clone(),
        signature: receipt.signature,
    });
    wait(s, "ma preuve", |m| match m {
        ServerMsg::Receipts(l) => l.iter().any(|p| p.body == receipt.body).then_some(()),
        _ => None,
    });
}

/// Tout gérant joue avec des robots ; seul le compte administrateur de Zogmate déclenche
/// ce qu'il veut voir.
#[test]
fn everyone_trains_and_only_the_admin_drills() {
    let dir = std::env::temp_dir().join(format!("zogmate-drill-{}", std::process::id()));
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
    let ids = homes.map(|home| {
        let (cert, _) = net::load_or_create_identity(&home).unwrap();
        zogmate_proto::identity_of(&cert)
    });

    // Une personne qui arrive prend la place d'un robot.
    play(&ana, Act::Open(Setup::new(Kind::Refuge)));
    table(&bob, "table", |t| t.seats.len() == 1);
    play(&bob, Act::Test(Test::Robots(3)));
    assert!(refusal(&bob).contains("gère"));
    play(&ana, Act::Test(Test::Robots(11)));
    table(&ana, "des robots", |t| robots(t) == 11);
    play(&bob, Act::Join);
    table(&ana, "Bob arrive", |t| {
        robots(t) == 10 && t.seats.len() == 12
    });
    play(&bob, Act::Leave);
    table(&ana, "Bob part", |t| t.seats.len() == 11);
    play(&ana, Act::Start);
    night(&ana, "les rôles", |r| r.phase == RefugePhase::Roles);

    // Sans preuve, avec celle d'un compte ordinaire, ou avec celle d'un autre : rien.
    let test = |what| play(&ana, Act::Test(Test::Refuge(what)));
    test(RefugeTest::Skip);
    assert!(refusal(&ana).contains("réservés"));
    play(&ana, Act::Test(Test::Freeze(true)));
    assert!(refusal(&ana).contains("réservés"));
    prove(&ana, &seal, &ids[0], false);
    test(RefugeTest::End(Ending::Chores));
    assert!(refusal(&ana).contains("réservés"));
    prove(&ana, &seal, &ids[1], true);
    test(RefugeTest::End(Ending::Chores));
    assert!(refusal(&ana).contains("réservés"));

    prove(&ana, &seal, &ids[0], true);
    test(RefugeTest::Skip);
    night(&ana, "la nuit", |r| r.phase == RefugePhase::Night);
    test(RefugeTest::Blower(true));
    night(&ana, "Souffleur", |r| r.blowers.contains(&0));
    test(RefugeTest::Trick(Trick::Storm));
    night(&ana, "la tempête", |r| r.trouble == Some(Trick::Storm));
    test(RefugeTest::Meet);
    night(&ana, "la réunion", |r| r.phase == RefugePhase::Meeting);
    test(RefugeTest::End(Ending::Chores));
    night(&ana, "la fin", |r| r.ending == Some(Ending::Chores));
    play(&ana, Act::Close);

    // Au village : on change de carte, et on choisit la fin.
    let test = |what| play(&ana, Act::Test(Test::Wolves(what)));
    play(&ana, Act::Open(Setup::new(Kind::Wolves)));
    play(&ana, Act::Test(Test::Robots(6)));
    table(&ana, "des robots au village", |t| t.seats.len() == 7);
    play(&ana, Act::Start);
    village(&ana, "les cartes", |w| w.phase == WolfPhase::Roles);
    test(WolfTest::Role(Role::Wolf));
    village(&ana, "Loup-garou", |w| w.role == Some(Role::Wolf));
    test(WolfTest::Skip);
    village(&ana, "Cupidon", |w| w.phase == WolfPhase::Cupid);
    village(&ana, "un robot a joué", |w| w.phase == WolfPhase::Lovers);
    test(WolfTest::End(WolfEnding::Wolves));
    village(&ana, "la fin", |w| w.ending == Some(WolfEnding::Wolves));

    drop((ana, bob));
    let _ = std::fs::remove_dir_all(&dir);
}

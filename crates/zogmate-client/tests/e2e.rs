//! Tests de bout en bout : un vrai serveur et de vrais clients (voix simulée,
//! pas de carte son) dans le même processus.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use zogmate_client::audio::{self, AudioOptions, Controls, TransmitMode};
use zogmate_client::screen::{ShareOptions, Source};
use zogmate_client::session::{self, Command, ConnectParams, Deposit, Event, Session};
use zogmate_client::traffic::Use;
use zogmate_proto::games::{
    self, Act, DrawPhase, Felt, House, Ink, Move, Rebuy, Said, Setup, Stage, Table,
};
use zogmate_proto::{
    ChannelRule, ChannelSilence, ChatTarget, ClientId, ClientMsg, CustomRole, Marks, Reach, Role,
    ServerMsg,
};
use zogmate_server::config::Config;

struct TestServer {
    addr: String,
    fingerprint: String,
    key: Option<String>,
    web_port: Option<u16>,
    server: Arc<zogmate_server::state::Server>,
    dir: PathBuf,
    _rt: tokio::runtime::Runtime,
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("zogmate-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn server(name: &str, tweak: impl FnOnce(&mut Config)) -> TestServer {
    try_server(name, tweak).unwrap()
}

fn try_server(name: &str, tweak: impl FnOnce(&mut Config)) -> anyhow::Result<TestServer> {
    let dir = tmp(name);
    let mut cfg = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        upnp: false,
        ..Default::default()
    };
    tweak(&mut cfg);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let running = rt.block_on(async { zogmate_server::start(&cfg, &dir.join("data")) })?;
    Ok(TestServer {
        addr: running.addr.to_string(),
        fingerprint: running.fingerprint.clone(),
        key: running.server.privilege_key(),
        web_port: running.web_port,
        server: running.server.clone(),
        dir,
        _rt: rt,
    })
}

struct Client {
    s: Session,
    me: ClientId,
    channel: u32,
    identity: String,
}

fn connect_as(srv: &TestServer, nick: &str, password: Option<&str>, mode: TransmitMode) -> Session {
    Session::connect(ConnectParams {
        server: srv.addr.clone(),
        nickname: nick.into(),
        password: password.map(Into::into),
        home: srv.dir.join(format!("home-{nick}")),
        audio: AudioOptions {
            input_device: None,
            output_device: None,
            test_tone: true,
            null_output: true,
            bitrate: 32_000,
        },
        controls: Controls::new(mode, -45, 1.0),
        notify: Arc::new(|| {}),
        follow: Arc::new(|_| {}),
    })
}

fn wait<T>(s: &Session, what: &str, mut f: impl FnMut(Event) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline
            .checked_duration_since(Instant::now())
            .unwrap_or_else(|| panic!("délai dépassé : {what}"));
        match s.events.recv_timeout(left) {
            Ok(ev) => {
                if let Some(v) = f(ev) {
                    return v;
                }
            }
            Err(_) => panic!("délai dépassé : {what}"),
        }
    }
}

fn join(srv: &TestServer, nick: &str) -> Client {
    let s = connect_as(srv, nick, None, TransmitMode::Continuous);
    let me = wait(&s, "bienvenue", |ev| match ev {
        Event::Server(ServerMsg::Welcome {
            your_id, clients, ..
        }) => clients.into_iter().find(|c| c.id == your_id),
        Event::Disconnected { reason, .. } => panic!("connexion échouée : {reason}"),
        _ => None,
    });
    Client {
        s,
        me: me.id,
        channel: me.channel,
        identity: me.identity,
    }
}

/// Pendant un appel, la connexion au serveur reste ouverte sans micro ni son,
/// et l'appel se sert des mêmes réglages.
#[test]
fn a_call_leaves_the_server_connected_in_silence() {
    let (srv, call) = (server("aside", |_| {}), server("aside-call", |_| {}));
    let (alice, bob) = (join(&srv, "Alice"), join(&srv, "Bob"));
    let friend = join(&call, "Ami");
    let heard = |s: &Session| s.controls.rx_packets.load(Ordering::Relaxed);
    let hears = |s: &Session| {
        let (before, deadline) = (heard(s), Instant::now() + Duration::from_secs(10));
        while heard(s) < before + 25 {
            assert!(Instant::now() < deadline, "aucune voix reçue");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    hears(&bob.s);
    hears(&alice.s);

    alice.s.msg(ClientMsg::SetState {
        muted: true,
        deafened: true,
    });
    alice.s.step_aside();
    std::thread::sleep(Duration::from_millis(300));
    let before = (heard(&alice.s), heard(&bob.s));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(before, (heard(&alice.s), heard(&bob.s)));

    // L'appel prend la place, avec les mêmes réglages.
    let controls = alice.s.controls.clone();
    let mine = Session::connect(ConnectParams {
        server: call.addr.clone(),
        nickname: "Alice".into(),
        password: None,
        home: srv.dir.join("home-Alice"),
        audio: AudioOptions {
            input_device: None,
            output_device: None,
            test_tone: true,
            null_output: true,
            bitrate: 32_000,
        },
        controls,
        notify: Arc::new(|| {}),
        follow: Arc::new(|_| {}),
    });
    hears(&friend.s);
    hears(&mine);
    // Sur le serveur, elle est toujours là, et ses messages arrivent.
    let there = srv.server.snapshot();
    let (me, _) = there.iter().find(|(c, _)| c.id == alice.me).unwrap();
    assert!(me.muted && me.deafened && me.channel == alice.channel);
    bob.s.msg(ClientMsg::Chat {
        target: ChatTarget::Client(alice.me),
        text: "tu reviens ?".into(),
        file: None,
    });
    wait(&alice.s, "message pendant l'appel", |ev| {
        matches!(ev, Event::Server(ServerMsg::Chat(m)) if m.text == "tu reviens ?").then_some(())
    });

    drop(mine);
    alice.s.step_back();
    alice.s.msg(ClientMsg::SetState {
        muted: false,
        deafened: false,
    });
    hears(&bob.s);
    hears(&alice.s);
}

/// L'invitation se vérifie sans entrer : personne ne voit de visite, et le
/// serveur n'est pas encore retenu comme connu.
#[test]
fn probing_leaves_no_trace() {
    use zogmate_client::net;
    let srv = server("probe", |c| c.password = Some("secret".into()));
    let home = srv.dir.join("home-probe");
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(net::probe(&srv.addr, &home)).unwrap();
    assert!(srv.server.snapshot().is_empty());
    let known = std::fs::read_to_string(home.join("known_servers.toml")).unwrap_or_default();
    assert_eq!(known.trim(), "");
    // Ensuite, on entre normalement, comme pour une première visite.
    let c = rt.block_on(net::connect(&srv.addr, &home)).unwrap();
    assert!(c.first_time);
    // Un nom qui n'existe pas échoue.
    assert!(rt.block_on(net::probe("serveur.invalid", &home)).is_err());
}

/// Un coup d'œil montre les canaux et qui s'y trouve, sans y paraître ni y
/// entrer, et ne dit rien d'un canal privé à qui n'y est pas invité.
#[test]
fn a_glance_shows_the_channels_without_entering() {
    use zogmate_client::glance;
    let srv = server("glance", |c| c.password = Some("secret".into()));
    let owner = connect_as(&srv, "Alice", Some("secret"), TransmitMode::Vad);
    wait(&owner, "accueil", |ev| {
        matches!(ev, Event::Server(ServerMsg::Described { .. })).then_some(())
    });
    owner.msg(ClientMsg::UsePrivilegeKey {
        key: srv.key.clone().unwrap(),
    });
    for (name, private) in [("Salon", false), ("Cachette", true)] {
        let (name, parent, password) = (name.to_string(), None, None);
        owner.msg(if private {
            ClientMsg::CreatePrivateChannel {
                name,
                parent,
                password,
                permanent: true,
                text_only: false,
                guests: Vec::new(),
            }
        } else {
            ClientMsg::CreateChannel {
                name,
                parent,
                password,
                permanent: true,
            }
        });
    }
    let hidden = wait(&owner, "le canal privé", |ev| match ev {
        Event::Server(ServerMsg::ChannelCreated(c)) if c.name == "Cachette" => Some(c.id),
        _ => None,
    });

    let rt = tokio::runtime::Runtime::new().unwrap();
    let home = srv.dir.join("home-Bob");
    let look = |password: &str| {
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (mut stop, mut seen) = (Some(stop), None);
        let out = rt.block_on(glance::watch(
            &srv.addr,
            &home,
            Some(password.into()),
            stopped,
            |g| {
                seen = Some(g);
                stop.take();
            },
        ));
        out.map(|()| seen.unwrap())
    };
    let refused = look("devine").unwrap_err().to_string();
    assert!(refused.contains("mot de passe incorrect"), "{refused}");

    let g = look("secret").unwrap();
    let names: Vec<&str> = g.channels.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"Salon"), "{names:?}");
    assert!(!names.contains(&"Cachette"), "{names:?}");
    let there: Vec<&str> = g.clients.iter().map(|c| c.nickname.as_str()).collect();
    assert_eq!(there, ["Alice"]);
    assert_eq!(srv.server.snapshot().len(), 1, "Bob n'est pas entré");
    let known = std::fs::read_to_string(home.join("known_servers.toml")).unwrap_or_default();
    assert_eq!(known.trim(), "");

    // Qui est dans un canal privé disparaît avec lui.
    owner.msg(ClientMsg::JoinChannel {
        channel: hidden,
        password: None,
    });
    wait(&owner, "l'entrée", |ev| match ev {
        Event::Server(ServerMsg::ClientMoved { channel, .. }) if channel == hidden => Some(()),
        // Personne d'autre n'a été annoncé entre-temps.
        Event::Server(ServerMsg::ClientJoined(c)) => panic!("{} est arrivé", c.nickname),
        _ => None,
    });
    assert!(look("secret").unwrap().clients.is_empty());
}

/// Un administrateur règle son serveur sans y être : personne ne le voit, et il
/// ne fait rien d'autre que régler.
#[test]
fn a_desk_changes_the_server_without_entering() {
    let srv = server("bureau", |_| {});
    let manage = |nick: &str| {
        Session::manage(session::ManageParams {
            server: srv.addr.clone(),
            nickname: nick.into(),
            password: None,
            home: srv.dir.join(format!("home-{nick}")),
            controls: Controls::new(TransmitMode::Vad, -45, 1.0),
            notify: Arc::new(|| {}),
        })
    };
    let bye = |s: &Session| {
        wait(s, "la fermeture", |ev| match ev {
            Event::Disconnected { reason, .. } => Some(reason),
            _ => None,
        })
    };
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    let bob = join(&srv, "Bob");
    // Sans rôle, rien à régler.
    let reason = bye(&manage("Bob"));
    assert!(reason.contains("plus administrateur"), "{reason}");

    let alice_identity = alice.identity.clone();
    drop(alice);
    wait(&bob.s, "le départ d'Alice", |ev| {
        matches!(ev, Event::Server(ServerMsg::ClientLeft { .. })).then_some(())
    });
    let desk = manage("Alice");
    wait(&desk, "l'accueil du bureau", |ev| match ev {
        Event::Server(ServerMsg::Described { .. }) => Some(()),
        Event::Disconnected { reason, .. } => panic!("refusé : {reason}"),
        _ => None,
    });
    assert_eq!(srv.server.snapshot().len(), 1, "Alice n'est pas entrée");
    assert_eq!(srv.server.visible_count(), 1);

    // Une image déposée, puis enregistrée avec le nouveau nom.
    let source = srv.dir.join("logo.png");
    let red = image::Rgba([255, 80, 43, 255]);
    image::RgbaImage::from_pixel(32, 32, red)
        .save(&source)
        .unwrap();
    desk.send(Command::Upload {
        kind: Deposit::Icon,
        path: source,
    });
    let file = wait(&desk, "image déposée", |ev| match ev {
        Event::Deposited { file, .. } => Some(file),
        Event::TransferFailed { error, .. } => panic!("échec : {error}"),
        _ => None,
    });
    desk.msg(ClientMsg::GetSettings);
    let mut settings = wait(&desk, "les réglages", |ev| match ev {
        Event::Server(ServerMsg::Settings(s)) => Some(s),
        _ => None,
    });
    settings.name = "Renommé".into();
    settings.icon = Some(file.id.clone());
    desk.msg(ClientMsg::UpdateSettings(settings));
    // Bob l'apprend, sans avoir vu arriver personne.
    let icon = wait(&bob.s, "le nouveau nom", |ev| match ev {
        Event::Server(ServerMsg::ServerInfo { name, icon, .. }) if name == "Renommé" => Some(icon),
        Event::Server(ServerMsg::ClientJoined(c)) => panic!("{} est arrivé", c.nickname),
        _ => None,
    });
    assert_eq!(icon.map(|f| f.id), Some(file.id));
    // Celui qui règle apprend aussi ce qui change, comme s'il y était.
    wait(&desk, "l'annonce", |ev| {
        matches!(ev, Event::Server(ServerMsg::ServerInfo { .. })).then_some(())
    });

    // Un canal se règle aussi d'ici.
    desk.msg(ClientMsg::SetChannelAbout {
        channel: bob.channel,
        about: "Bienvenue".into(),
    });
    wait(&bob.s, "la description", |ev| match ev {
        Event::Server(ServerMsg::ChannelAbout { about, .. }) => {
            (about == "Bienvenue").then_some(())
        }
        _ => None,
    });

    // Parler, entrer ou expulser demande d'y être.
    for order in [
        ClientMsg::Chat {
            target: ChatTarget::Server,
            text: "coucou".into(),
            file: None,
        },
        ClientMsg::JoinChannel {
            channel: bob.channel,
            password: None,
        },
        ClientMsg::Kick {
            client: bob.me,
            reason: String::new(),
        },
    ] {
        desk.msg(order);
        let message = wait(&desk, "le refus", |ev| match ev {
            Event::Server(ServerMsg::Error { message }) => Some(message),
            _ => None,
        });
        assert!(message.contains("entre sur le serveur"), "{message}");
    }
    assert_eq!(srv.server.snapshot().len(), 1);

    // Son rôle retiré, le bureau se ferme de lui-même.
    srv.server.set_owner(&bob.identity, "Bob");
    bob.s.msg(ClientMsg::AssignIdentity {
        identity: alice_identity,
        role: 0,
    });
    let reason = bye(&desk);
    assert!(reason.contains("plus administrateur"), "{reason}");
}

#[test]
fn voice_chat_and_history() {
    let srv = server("voice", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");

    // Voix : Bob reçoit les paquets d'Alice (et inversement).
    let start = Instant::now();
    while bob.s.controls.rx_packets.load(Ordering::Relaxed) < 40 {
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "Bob ne reçoit pas la voix"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(alice.s.controls.tx_packets.load(Ordering::Relaxed) >= 40);

    // Muet : le serveur ne relaie plus rien.
    alice.s.controls.muted.store(true, Ordering::Relaxed);
    alice.s.msg(ClientMsg::SetState {
        muted: true,
        deafened: false,
    });
    bob.s.controls.muted.store(true, Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(400));
    let before = bob.s.controls.rx_packets.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(before, bob.s.controls.rx_packets.load(Ordering::Relaxed));

    // Chat de canal.
    alice.s.msg(ClientMsg::Chat {
        target: ChatTarget::Channel(alice.channel),
        text: "salut !".into(),
        file: None,
    });
    let text = wait(&bob.s, "message de chat", |ev| match ev {
        Event::Server(ServerMsg::Chat(m)) => Some((m.from_name, m.text)),
        _ => None,
    });
    assert_eq!(text, ("Alice".to_string(), "salut !".to_string()));

    // Un nouvel arrivant reçoit l'historique.
    let carol = connect_as(&srv, "Carol", None, TransmitMode::Vad);
    let hist = wait(&carol, "historique", |ev| match ev {
        Event::Server(ServerMsg::History { messages, .. }) => Some(messages),
        _ => None,
    });
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].text, "salut !");

    // Pseudo déjà pris : suffixe automatique.
    let alice2 = join(&srv, "alice");
    let _ = alice2;
    let dup = wait(&bob.s, "second Alice", |ev| match ev {
        Event::Server(ServerMsg::ClientJoined(c))
            if c.nickname.to_lowercase().starts_with("alice") =>
        {
            Some(c.nickname)
        }
        _ => None,
    });
    assert_eq!(dup, "alice (2)");
}

#[test]
fn file_transfer() {
    let srv = server("files", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");

    let src = srv.dir.join("photo de vacances.png");
    let data: Vec<u8> = (0..700_000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    std::fs::write(&src, &data).unwrap();

    alice.s.send(Command::SendFile {
        target: ChatTarget::Channel(alice.channel),
        path: src,
        text: "regarde".into(),
        marks: Default::default(),
    });
    let file = wait(&bob.s, "message avec fichier", |ev| match ev {
        Event::Server(ServerMsg::Chat(m)) => m.file,
        _ => None,
    });
    assert_eq!(file.name, "photo de vacances.png");
    assert_eq!(file.size, data.len() as u64);
    assert_eq!(file.mime, "image/png");

    let dest = srv.dir.join("reçu.png");
    bob.s.send(Command::Download {
        file: file.clone(),
        dest: dest.clone(),
    });
    wait(&bob.s, "téléchargement", |ev| match ev {
        Event::DownloadDone { .. } => Some(()),
        Event::TransferFailed { error, .. } => panic!("échec : {error}"),
        _ => None,
    });
    assert_eq!(std::fs::read(&dest).unwrap(), data);

    // Identifiant inconnu ou malveillant : refus propre.
    let mut bad = file.clone();
    bad.id = "../../../../etc/passwd".into();
    bob.s.send(Command::Download {
        file: bad,
        dest: srv.dir.join("x"),
    });
    let err = wait(&bob.s, "refus", |ev| match ev {
        Event::TransferFailed { error, .. } => Some(error),
        _ => None,
    });
    assert!(err.contains("introuvable"), "{err}");
}

#[test]
fn file_size_limit() {
    let srv = server("limit", |c| c.max_file_mb = 1);
    let alice = join(&srv, "Alice");
    let src = srv.dir.join("gros.bin");
    std::fs::write(&src, vec![0u8; 1_500_000]).unwrap();
    alice.s.send(Command::SendFile {
        target: ChatTarget::Channel(alice.channel),
        path: src,
        text: String::new(),
        marks: Default::default(),
    });
    let err = wait(&alice.s, "refus", |ev| match ev {
        Event::TransferFailed { error, .. } => Some(error),
        _ => None,
    });
    assert!(err.contains("trop volumineux"), "{err}");
}

/// Les plafonds de l'hébergeur tiennent, même contre un administrateur.
#[test]
fn host_limits_hold_against_an_administrator() {
    let srv = server("plafonds", |c| {
        c.limits.max_clients = 2;
        c.limits.max_file_mb = 1;
        c.limits.max_storage_mb = 2;
    });
    let now = srv.server.settings();
    assert_eq!((now.max_clients, now.max_file_mb), (2, 1));
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    let _bob = join(&srv, "Bob");
    alice
        .s
        .msg(ClientMsg::UpdateSettings(zogmate_proto::ServerSettings {
            name: "Illimité".into(),
            max_clients: 0,
            max_file_mb: 500,
            ..now
        }));
    hear(&alice, "réglages ramenés sous les plafonds", |m| match m {
        ServerMsg::Notice { message } => message.contains("hébergeur").then_some(()),
        _ => None,
    });
    let now = srv.server.settings();
    assert_eq!(now.name, "Illimité");
    assert_eq!((now.max_clients, now.max_file_mb), (2, 1));

    // Un envoi en cours réserve sa place, puis la rend.
    let mb = 1024 * 1024;
    srv.server.begin_upload(alice.me, mb).unwrap();
    srv.server.begin_upload(alice.me, mb).unwrap();
    let refused = srv.server.begin_upload(alice.me, 1).unwrap_err();
    assert!(refused.contains("plus de place"), "{refused}");
    srv.server.end_upload(alice.me, mb);
    srv.server.end_upload(alice.me, mb);
    // Les fichiers gardés comptent.
    std::fs::write(
        srv.server.files_dir.join("a".repeat(32)),
        vec![0; 1_500_000],
    )
    .unwrap();
    assert!(srv.server.begin_upload(alice.me, mb).is_err());
    srv.server.begin_upload(alice.me, mb / 4).unwrap();
}

/// Une machine qui frappe sans cesse est vite refusée, sans gêner ceux qui sont là,
/// puis la porte se rouvre.
#[test]
fn a_rush_of_arrivals_is_held_back() {
    let srv = server("ruee", |_| {});
    let alice = join(&srv, "Alice");
    let dir = tmp("ruee-assaut");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let probe = |addr: String, dir: PathBuf| async move {
        zogmate_client::net::probe(&addr, &dir).await.is_ok()
    };
    assert!(rt.block_on(probe(srv.addr.clone(), dir.clone())));
    let rush: Vec<_> = (0..150)
        .map(|_| rt.spawn(probe(srv.addr.clone(), dir.clone())))
        .collect();
    let entered = rt.block_on(async {
        let mut n = 0;
        for one in rush {
            n += usize::from(one.await.unwrap());
        }
        n
    });
    // Trente sans preuve, trente avec, et ce qui se regagne entre-temps.
    assert!((16..=90).contains(&entered), "{entered} entrées sur 150");
    assert!(srv.server.nickname(alice.me).contains("Alice"));
    std::thread::sleep(Duration::from_secs(3));
    join(&srv, "Bob");
}

/// Au débit maximum de l'hébergeur, le dernier arrivé cesse de regarder, et
/// personne d'autre ne s'ajoute.
#[test]
fn a_stream_stays_under_the_host_bandwidth() {
    let srv = server("debit", |c| c.limits.max_out_mbps = 2);
    let alice = join(&srv, "Alice");
    let (bob, carol) = (join(&srv, "Bob"), join(&srv, "Carol"));
    let (ctrl, _asked) = tokio::sync::mpsc::channel(64);
    let generation = srv.server.start_share(alice.me, None, ctrl).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _inside = rt.enter();
    srv.server.screen_watch(bob.me, alice.me, true).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    srv.server.screen_watch(carol.me, alice.me, true).unwrap();
    // 1,6 Mbit/s par personne : il y a la place pour une seule.
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 80)
        .encode(&[200; 32 * 16 * 3], 32, 16, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    // La suite du fichier n'est pas lue, mais elle pèse.
    jpeg.resize(10_000, 0);
    let picture = zogmate_proto::ScreenFrame {
        width: 32,
        height: 16,
        rects: vec![zogmate_proto::ScreenRect {
            x: 0,
            y: 0,
            w: 32,
            h: 16,
            jpeg,
        }],
    };
    let frame = zogmate_proto::encode_screen_frame(&picture, true, false, None).unwrap();
    let (stop, go) = std::sync::mpsc::channel::<()>();
    let (sharer, server) = (alice.me, srv.server.clone());
    let feed = std::thread::spawn(move || {
        while go.recv_timeout(Duration::from_millis(50)).is_err() {
            server.screen_frame(sharer, generation, frame.clone(), true);
        }
    });
    let refused = hear(
        &carol,
        "fin du partage pour la dernière arrivée",
        |m| match m {
            ServerMsg::Error { message } => Some(message),
            _ => None,
        },
    );
    assert!(refused.contains("débit maximum"), "{refused}");
    let again = srv.server.screen_watch(carol.me, alice.me, true);
    assert!(again.unwrap_err().contains("débit maximum"));
    // Bob, arrivé avant, regarde toujours et peut redemander le partage.
    srv.server.screen_watch(bob.me, alice.me, true).unwrap();
    stop.send(()).unwrap();
    feed.join().unwrap();
}

/// Un foyer IPv6 a des milliards d'adresses : elles comptent pour une.
#[test]
fn a_household_shares_its_limits() {
    let srv = server("foyer", |cfg| cfg.max_file_mb = 1);
    let ip = |text: &str| text.parse::<std::net::IpAddr>().unwrap();
    for n in 1..=3 {
        srv.server
            .note_password(ip(&format!("2001:db8:0:1::{n}")), false);
    }
    assert!(srv.server.password_gate(ip("2001:db8:0:1::99")).is_err());
    assert!(srv.server.password_gate(ip("2001:db8:0:2::1")).is_ok());

    let alice = join(&srv, "Alice");
    let mb = 1024 * 1024;
    for _ in 0..50 {
        srv.server.begin_upload(alice.me, mb).unwrap();
        srv.server.end_upload(alice.me, mb);
    }
    let refused = srv.server.begin_upload(alice.me, mb).unwrap_err();
    assert!(refused.contains("reviens demain"), "{refused}");
}

#[test]
fn roles_kick_ban() {
    let srv = server("roles", |_| {});
    let key = srv
        .key
        .clone()
        .expect("clé de privilège au premier lancement");
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");

    // Un simple membre ne peut pas expulser.
    bob.s.msg(ClientMsg::Kick {
        client: alice.me,
        reason: String::new(),
    });
    let err = wait(&bob.s, "refus", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    assert!(err.contains("permission"), "{err}");

    // Mauvaise clé, puis bonne clé : Alice devient administratrice.
    alice.s.msg(ClientMsg::UsePrivilegeKey {
        key: "nimportequoi".into(),
    });
    alice.s.msg(ClientMsg::UsePrivilegeKey { key: key.clone() });
    let role = wait(&bob.s, "rôle d'Alice", |ev| match ev {
        Event::Server(ServerMsg::ClientUpdated(c)) if c.id == alice.me => Some(c.role),
        _ => None,
    });
    assert_eq!(role, Role::Admin);
    // La clé est à usage unique.
    bob.s.msg(ClientMsg::UsePrivilegeKey { key });
    let err = wait(&bob.s, "clé déjà utilisée", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    assert!(err.contains("clé"), "{err}");

    // Expulsion.
    alice.s.msg(ClientMsg::Kick {
        client: bob.me,
        reason: "du calme".into(),
    });
    let reason = wait(&bob.s, "expulsion", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(
        reason.contains("expulsé par Alice") && reason.contains("du calme"),
        "{reason}"
    );

    // Il peut revenir aussitôt : seul un bannissement dure.
    drop(bob);
    let _bob = join(&srv, "Bob");

    // Le rôle survit à une reconnexion.
    drop(alice);
    let alice = join(&srv, "Alice");
    let again = connect_as(&srv, "Alice", None, TransmitMode::Vad);
    let role = wait(&again, "bienvenue", |ev| match ev {
        Event::Server(ServerMsg::Welcome {
            your_id, clients, ..
        }) => Some(clients.iter().find(|c| c.id == your_id).unwrap().role),
        _ => None,
    });
    assert_eq!(role, Role::Admin);

    // Bannissement : Carol ne peut plus revenir (même identité).
    alice.s.msg(ClientMsg::Ban {
        client: carol.me,
        reason: "spam".into(),
        minutes: None,
    });
    wait(&carol.s, "bannissement", |ev| {
        matches!(ev, Event::Disconnected { .. }).then_some(())
    });
    let back = connect_as(&srv, "Carol", None, TransmitMode::Vad);
    let reason = wait(&back, "refus de connexion", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("banni"), "{reason}");
}

#[test]
fn password_and_pinning() {
    let srv = server("password", |c| c.password = Some("s3cret".into()));
    let bad = connect_as(&srv, "Eve", Some("devine"), TransmitMode::Vad);
    let reason = wait(&bad, "refus", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("mot de passe"), "{reason}");

    let good = connect_as(&srv, "Eve", Some("s3cret"), TransmitMode::Vad);
    let first = wait(&good, "connexion", |ev| match ev {
        Event::Connected { first_time, .. } => Some(first_time),
        Event::Disconnected { reason, .. } => panic!("{reason}"),
        _ => None,
    });
    assert!(!first, "l'empreinte du serveur doit déjà être épinglée");
    assert!(Path::new(&srv.dir.join("home-Eve/known_servers.toml")).exists());
}

#[test]
fn screen_share() {
    let srv = server("screen", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");

    alice.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        max_height: 0,
        fps: 20,
        ..Default::default()
    }));
    wait(&bob.s, "annonce du partage", |ev| match ev {
        Event::Server(ServerMsg::ClientUpdated(c)) if c.id == alice.me && c.sharing => Some(()),
        _ => None,
    });
    bob.s.send(Command::Watch(alice.me));

    let start = Instant::now();
    loop {
        let (w, h, v) = bob
            .s
            .screens
            .lock()
            .unwrap()
            .get(&alice.me)
            .map(|s| (s.width, s.height, s.version))
            .unwrap_or_default();
        if v >= 5 {
            assert_eq!((w, h), (640, 360));
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "pas d'image reçue (version {v})"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    // Une source introuvable ne coupe rien.
    alice.s.send(Command::ChangeShare(ShareOptions {
        source: Source::Window(0),
        ..Default::default()
    }));
    wait(&alice.s, "changement refusé", |ev| match ev {
        Event::ShareChangeFailed(_) => Some(()),
        Event::ShareStopped { error, .. } => panic!("partage coupé : {error:?}"),
        _ => None,
    });

    // Changer de source en cours de route : Bob suit, sans fin de partage.
    alice.s.send(Command::ChangeShare(ShareOptions {
        source: Source::Pattern,
        max_height: 180,
        fps: 20,
        ..Default::default()
    }));
    wait(&alice.s, "changement fait", |ev| match ev {
        Event::ShareChanged(Source::Pattern) => Some(()),
        Event::ShareStopped { error, .. } => panic!("partage coupé : {error:?}"),
        _ => None,
    });
    let start = Instant::now();
    while bob
        .s
        .screens
        .lock()
        .unwrap()
        .get(&alice.me)
        .map(|s| (s.width, s.height))
        .expect("Bob ne regarde plus rien")
        != (320, 180)
    {
        assert!(start.elapsed() < Duration::from_secs(8), "image inchangée");
        std::thread::sleep(Duration::from_millis(20));
    }

    // Une image illisible ne ferme pas le partage chez celui qui regarde :
    // elle est redemandée.
    let bad = zogmate_proto::encode_screen_frame(
        &zogmate_proto::ScreenFrame {
            width: 320,
            height: 180,
            rects: vec![zogmate_proto::ScreenRect {
                x: 0,
                y: 0,
                w: 320,
                h: 180,
                jpeg: b"pas une image".to_vec(),
            }],
        },
        true,
        false,
        None,
    )
    .unwrap();
    // Le premier partage du serveur porte le numéro 1.
    srv.server.screen_frame(alice.me, 1, bad, true);
    std::thread::sleep(Duration::from_millis(1500));
    while let Ok(ev) = bob.s.events.try_recv() {
        assert!(!matches!(ev, Event::ScreenEnded { .. }), "partage fermé");
    }
    let version = || bob.s.screens.lock().unwrap()[&alice.me].version;
    let before = version();
    std::thread::sleep(Duration::from_millis(500));
    assert!(version() > before, "Bob ne reçoit plus d'image");

    // Le rapport sait d'où vient le débit, et ce que coûte chaque image.
    let rates = zogmate_client::traffic::rates(60);
    let (shared, watched) = (rates.of(Use::Shared)[1], rates.of(Use::Watched)[0]);
    assert!(shared > 0.0 && watched > 0.0, "{shared} {watched}");
    assert!(rates.total()[1] > shared, "{:?}", rates.total());
    let cost = zogmate_client::screen::cost();
    assert!(cost.size.0 > 0 && cost.encode > 0.0);

    alice.s.send(Command::StopShare);
    wait(&bob.s, "fin du partage", |ev| {
        matches!(ev, Event::ScreenEnded { .. }).then_some(())
    });
    wait(&alice.s, "arrêt confirmé", |ev| match ev {
        Event::ShareStopped { error, .. } => {
            let _: () = assert!(error.is_none(), "{error:?}");
            Some(())
        }
        _ => None,
    });
}

/// Le son d'un partage n'arrive qu'aux personnes qui le regardent, même si
/// le micro de celui qui partage est coupé, et on peut suivre deux partages
/// à la fois.
#[test]
fn share_sound_and_several_streams() {
    let srv = server("sharesound", |_| {});
    // Mode « appuyer pour parler » sans appui : personne n'émet de voix.
    let join_quiet = |nick: &str| {
        let s = connect_as(&srv, nick, None, TransmitMode::PushToTalk);
        let me = wait(&s, "bienvenue", |ev| match ev {
            Event::Server(ServerMsg::Welcome { your_id, .. }) => Some(your_id),
            Event::Disconnected { reason, .. } => panic!("{reason}"),
            _ => None,
        });
        (s, me)
    };
    let (alice, alice_id) = join_quiet("Alice");
    let (bob, bob_id) = join_quiet("Bob");
    let (carol, _) = join_quiet("Carol");
    let (dave, _) = join_quiet("Dave");

    let share = |s: &Session, audio: bool| {
        s.send(Command::StartShare(ShareOptions {
            source: Source::Pattern,
            audio,
            max_height: 0,
            fps: 20,
            ..Default::default()
        }));
        wait(s, "partage démarré", |ev| {
            matches!(ev, Event::ShareStarted).then_some(())
        });
    };
    share(&alice, true);
    share(&bob, false);

    // Carol regarde les deux partages, Dave aucun.
    carol.send(Command::Watch(alice_id));
    carol.send(Command::Watch(bob_id));
    let start = Instant::now();
    loop {
        let versions: Vec<u64> = {
            let screens = carol.screens.lock().unwrap();
            [alice_id, bob_id]
                .iter()
                .map(|id| screens.get(id).map(|s| s.version).unwrap_or(0))
                .collect()
        };
        let sound = carol.controls.share_sound.lock().unwrap().clone();
        if versions.iter().all(|v| *v >= 3) && sound.contains(&alice_id) {
            assert!(!sound.contains(&bob_id), "Bob partage sans le son");
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "images {versions:?}, son {sound:?}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // Le son du partage n'est pas une prise de parole.
    assert!(carol.controls.speaking.lock().unwrap().is_empty());
    // Dave ne regarde rien : il ne reçoit aucun paquet audio.
    assert_eq!(dave.controls.rx_packets.load(Ordering::Relaxed), 0);
    assert!(dave.controls.share_sound.lock().unwrap().is_empty());

    // Son coupé, elle entend toujours le partage qu'elle regarde.
    carol.controls.set_cut(false, true);
    carol.msg(ClientMsg::SetState {
        muted: true,
        deafened: true,
    });
    wait(&carol, "son coupé", |ev| {
        matches!(
            ev,
            Event::Server(ServerMsg::ClientState { deafened: true, .. })
        )
        .then_some(())
    });
    std::thread::sleep(Duration::from_millis(400));
    let before = carol.controls.rx_packets.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(600));
    assert!(carol.controls.rx_packets.load(Ordering::Relaxed) > before + 10);
    // Recalculé à chaque trame : un trou d'un instant ne compte pas.
    let start = Instant::now();
    while !(carol.controls.share_sound.lock().unwrap()).contains(&alice_id) {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "le son du partage s'est tu"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    // Carol ferme le partage d'Alice : le son s'arrête, l'image de Bob reste.
    carol.send(Command::Unwatch(alice_id));
    std::thread::sleep(Duration::from_millis(400));
    let before = carol.controls.rx_packets.load(Ordering::Relaxed);
    let bob_version = carol.screens.lock().unwrap()[&bob_id].version;
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(carol.controls.rx_packets.load(Ordering::Relaxed), before);
    assert!(carol.screens.lock().unwrap()[&bob_id].version > bob_version);

    // Bob ajoute le son en cours de route : Carol l'entend, sans fin de partage.
    bob.send(Command::ChangeShare(ShareOptions {
        source: Source::Pattern,
        audio: true,
        max_height: 0,
        fps: 20,
        ..Default::default()
    }));
    wait(&bob, "son ajouté", |ev| match ev {
        Event::ShareChanged(Source::Pattern) => Some(()),
        Event::ShareStopped { error, .. } => panic!("partage coupé : {error:?}"),
        _ => None,
    });
    let start = Instant::now();
    while !(carol.controls.share_sound.lock().unwrap()).contains(&bob_id) {
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "toujours sans son"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn share_disabled_for_members() {
    let srv = server("noshare", |c| c.permissions.share_screen = false);
    let alice = join(&srv, "Alice");
    alice.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        ..Default::default()
    }));
    let err = wait(&alice.s, "refus", |ev| match ev {
        Event::ShareStopped { error, .. } => error,
        _ => None,
    });
    assert!(err.contains("ne permet pas de partager"), "{err}");
}

#[test]
fn detects_server_impersonation() {
    // Premier serveur : le client épingle son identité.
    let srv = server("pin-a", |_| {});
    let addr = srv.addr.clone();
    let home = srv.dir.clone();
    drop(join(&srv, "Alice"));
    drop(srv);
    std::thread::sleep(Duration::from_millis(300));

    // Un autre serveur (autre certificat) prend la même adresse.
    let port: u16 = addr.rsplit(':').next().unwrap().parse().unwrap();
    // Le port vient d'être libéré : un autre test lancé en parallèle peut
    // l'occuper un instant, on réessaie.
    let mut tries = 0;
    let mut fake = loop {
        match try_server("pin-b", |c| {
            c.bind = format!("127.0.0.1:{port}").parse().unwrap()
        }) {
            Ok(s) => break s,
            Err(e) if tries < 50 => {
                tries += 1;
                eprintln!("port {port} encore pris ({e:#}), nouvel essai");
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => panic!("{e:#}"),
        }
    };
    fake.dir = home; // même dossier client : même liste de serveurs connus
    let s = connect_as(&fake, "Alice", None, TransmitMode::Vad);
    let reason = wait(&s, "refus", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        Event::Server(_) => panic!("le client a accepté un serveur usurpé"),
        _ => None,
    });
    assert!(
        reason.contains(zogmate_client::net::IDENTITY_CHANGED),
        "{reason}"
    );

    // Après confirmation explicite par l'utilisateur, la connexion passe.
    zogmate_client::net::forget_server(&fake.dir.join("home-Alice"), &addr);
    let s = connect_as(&fake, "Alice", None, TransmitMode::Vad);
    wait(&s, "connexion", |ev| {
        matches!(ev, Event::Server(ServerMsg::Welcome { .. })).then_some(())
    });
}

/// Petit DNS d'essai : `_zogmate._udp.club.test` mène à 127.0.0.1, sur `port`,
/// qui peut changer. Celui de `potes.test` mène à `vocal.potes.test`.
/// Tout autre nom n'existe pas.
fn fake_dns(port: Arc<std::sync::atomic::AtomicU16>) -> std::net::SocketAddr {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let at = socket.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut buf = [0u8; 1500];
        while let Ok((n, from)) = socket.recv_from(&mut buf) {
            // La question suit l'en-tête de 12 octets : un nom, puis 4 octets.
            let name = buf[12..n].iter().position(|b| *b == 0).unwrap() + 1;
            let question = &buf[12..12 + name + 4];
            let wanted = b"\x08_zogmate\x04_udp\x04club\x04test\0\0\x21\0\x01";
            let potes = b"\x08_zogmate\x04_udp\x05potes\x04test\0\0\x21\0\x01";
            let target: &[u8] = if question.eq_ignore_ascii_case(wanted) {
                b"\x03127\x010\x010\x011\0"
            } else if question.eq_ignore_ascii_case(potes) {
                b"\x05vocal\x05potes\x04test\0"
            } else {
                b""
            };
            let known = !target.is_empty();
            let mut out = buf[..2].to_vec();
            out.extend([0x81, if known { 0x80 } else { 0x83 }]);
            out.extend([0, 1, 0, u8::from(known), 0, 0, 0, 0]);
            out.extend(question);
            if known {
                // Même nom, SRV, une minute, taille : priorité, poids, port, cible.
                let size = 6 + target.len() as u8;
                out.extend([0xc0, 12, 0, 33, 0, 1, 0, 0, 0, 60, 0, size, 0, 0, 0, 0]);
                out.extend(port.load(Ordering::Relaxed).to_be_bytes());
                out.extend(target);
            }
            let _ = socket.send_to(&out, from);
        }
    });
    at
}

/// Le nom de domaine seul mène au serveur, sur un port qui n'est pas l'habituel.
#[test]
fn connects_with_a_domain_alias() {
    let mut srv = server("alias", |_| {});
    let real: std::net::SocketAddr = srv.addr.parse().unwrap();
    let port = Arc::new(std::sync::atomic::AtomicU16::new(real.port()));
    unsafe { std::env::set_var("ZOGMATE_DNS", fake_dns(port.clone()).to_string()) };

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        use zogmate_client::net::resolve;
        use zogmate_server::alias;
        let (key, addr) = resolve(" Club.test ").await.unwrap();
        // L'identité est retenue sous le nom tapé.
        assert_eq!((key.as_str(), addr), ("Club.test:9987", real));
        // Un port tapé l'emporte, et un domaine sans alias reste ce qu'il est.
        assert!(resolve("club.test:9987").await.is_err());
        // Le port de l'alias, tapé en trop, ne gêne pas.
        let (_, same) = resolve(&format!("club.test:{}", real.port()))
            .await
            .unwrap();
        assert_eq!(same, real);
        assert_eq!(alias::find("autre.test").await, None);
        // L'adresse complète a un nom plus court, s'il mène au même port.
        let port = real.port();
        let short = alias::shorter(&format!("Vocal.potes.test:{port}")).await;
        assert_eq!(short.as_deref(), Some("potes.test"));
        for none in ["vocal.potes.test:1", "potes.test", "127.0.0.1:9988"] {
            assert_eq!(alias::shorter(none).await, None, "{none}");
        }
        assert_eq!(
            alias::shorter(&format!("vocal.autre.test:{port}")).await,
            None
        );
    });

    srv.addr = "club.test".into();
    let alice = join(&srv, "Alice");
    assert!(!alice.identity.is_empty());

    // La version web passe par le même alias.
    let listener = rt
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let at = listener.local_addr().unwrap();
    rt.spawn(zogmate_server::gateway::serve(
        listener,
        zogmate_server::gateway::Options {
            allow_private: true,
            ..Default::default()
        },
    ));
    use std::io::{Read, Write};
    let mut tcp = std::net::TcpStream::connect(at).unwrap();
    tcp.write_all(b"GET /app/gw/club.test/check HTTP/1.1\r\nHost: essai\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    tcp.read_to_string(&mut answer).unwrap();
    assert!(answer.contains("\"ok\":true"), "{answer}");

    // L'alias mène maintenant à un autre serveur : qui connaissait le premier
    // est prévenu, et n'entre pas.
    let other = server("alias-autre", |_| {});
    let moved: std::net::SocketAddr = other.addr.parse().unwrap();
    port.store(moved.port(), Ordering::Relaxed);
    let s = connect_as(&srv, "Alice", None, TransmitMode::Vad);
    let reason = wait(&s, "refus", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        Event::Server(_) => panic!("entré sur un autre serveur sans être prévenu"),
        _ => None,
    });
    assert!(
        reason.contains(zogmate_client::net::IDENTITY_CHANGED),
        "{reason}"
    );
}

#[test]
fn friend_requests_are_relayed() {
    let srv = server("friends", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");

    alice.s.msg(ClientMsg::FriendRequest {
        client: bob.me,
        rendezvous: "ab".repeat(20),
    });
    let from = wait(&bob.s, "demande d'ami", |ev| match ev {
        Event::Server(ServerMsg::FriendRequest { from, rendezvous }) => Some((from, rendezvous)),
        _ => None,
    });
    assert_eq!(from, (alice.me, "ab".repeat(20)));

    bob.s.msg(ClientMsg::FriendAnswer {
        client: alice.me,
        accept: true,
        rendezvous: "cd".repeat(20),
    });
    let (from, accept) = wait(&alice.s, "réponse", |ev| match ev {
        Event::Server(ServerMsg::FriendAnswer { from, accept, .. }) => Some((from, accept)),
        _ => None,
    });
    assert_eq!((from, accept), (bob.me, true));

    // Un refus est relayé de la même façon.
    bob.s.msg(ClientMsg::FriendRequest {
        client: alice.me,
        rendezvous: String::new(),
    });
    wait(&alice.s, "demande inverse", |ev| match ev {
        Event::Server(ServerMsg::FriendRequest { from, .. }) if from == bob.me => Some(()),
        _ => None,
    });
    alice.s.msg(ClientMsg::FriendAnswer {
        client: bob.me,
        accept: false,
        rendezvous: String::new(),
    });
    let accept = wait(&bob.s, "refus", |ev| match ev {
        Event::Server(ServerMsg::FriendAnswer { accept, .. }) => Some(accept),
        _ => None,
    });
    assert!(!accept);
}

#[test]
fn connects_with_a_server_name() {
    use zogmate_server::names;
    // Annuaire d'essai local à la place du réseau public.
    let testnet = mainline::Testnet::new(8).unwrap();
    // Adresses de la boucle locale : Windows et macOS n'envoient pas vers 0.0.0.0.
    let nodes: Vec<String> = testnet
        .bootstrap
        .iter()
        .map(|n| n.replace("0.0.0.0", "127.0.0.1"))
        .collect();
    unsafe { std::env::set_var("ZOGMATE_DHT_BOOTSTRAP", nodes.join(",")) };

    let srv = server("names", |_| {});
    let code = names::code_of(&srv.fingerprint);
    let name = names::share_name("Les copains", &srv.fingerprint);
    assert_eq!(name, format!("Les-copains#{code}"));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let addr: std::net::SocketAddr = srv.addr.parse().unwrap();
    rt.block_on(async {
        names::directory()
            .unwrap()
            .publish(&names::server_secret(&code), &[addr])
            .await
            .unwrap();
    });

    // Passerelle web : elle retrouve le serveur par son nom, vérifie son
    // identité, et refuse de servir de porte vers un réseau privé.
    rt.block_on(async {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use zogmate_server::gateway::{self, Options};
        async fn start(allow_private: bool) -> u16 {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let options = Options {
                allow_private,
                ..Default::default()
            };
            tokio::spawn(gateway::serve(listener, options));
            port
        }
        async fn get(port: u16, path: &str) -> String {
            let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            tcp.write_all(format!("GET {path} HTTP/1.1\r\nHost: essai\r\n\r\n").as_bytes())
                .await
                .unwrap();
            let mut answer = String::new();
            tcp.read_to_string(&mut answer).await.unwrap();
            answer
        }
        let open = start(true).await;
        let page = get(open, "/app/").await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("zogmate-gateway"));
        let by_name = get(open, &format!("/app/gw/Les-copains%23{code}/check")).await;
        assert!(by_name.contains("\"ok\":true"), "{by_name}");
        let by_address = get(
            open,
            &format!("/app/gw/{}/check", srv.addr.replace(':', "%3A")),
        )
        .await;
        assert!(by_address.contains("\"ok\":true"), "{by_address}");
        // Un autre serveur publié sous ce nom serait refusé : le code est
        // l'empreinte du vrai serveur.
        let other = names::code_of("AB:CD:EF:01:23:45:67:89");
        names::directory()
            .unwrap()
            .publish(&names::server_secret(&other), &[addr])
            .await
            .unwrap();
        let forged = get(open, &format!("/app/gw/Faux%23{other}/check")).await;
        assert!(forged.contains("n'est pas celui"), "{forged}");
        // Seules les routes du client web sont relayées.
        let route = get(open, &format!("/app/gw/Les-copains%23{code}/admin")).await;
        assert!(route.starts_with("HTTP/1.1 404"), "{route}");
        // Une passerelle publique ne donne pas accès à la machine ni au
        // réseau local.
        let closed = start(false).await;
        let private = get(
            closed,
            &format!("/app/gw/{}/check", srv.addr.replace(':', "%3A")),
        )
        .await;
        assert!(
            private.contains("pas joignable depuis Internet"),
            "{private}"
        );
    });

    // Même annuaire d'essai : un alias court, du registre jusqu'au serveur.
    {
        use zogmate_registre::signed::{Request, Seal};
        use zogmate_registre::{http::Service, ledger::Ledger, rules::Catalogue};
        let dir = tmp("alias-registre");
        let ledger = Ledger::open(&dir.join("journal.jsonl"), Catalogue::builtin()).unwrap();
        let seal = Seal::load_or_generate(&dir).unwrap();
        let service = Arc::new(Service::new(ledger, seal, "cle".into()));
        let other = server("names-autre", |_| {});
        let now = zogmate_registre::now();
        let home = "192.0.2.1".parse().unwrap();
        let note = |srv: &TestServer, name: Option<&str>, at: u64| {
            let (cert, key) = zogmate_server::tls::load_or_generate(&srv.dir.join("data")).unwrap();
            let name = name.map(String::from);
            let request = Request::sign_alias(&cert, key.secret_der(), at, name, Some(0)).unwrap();
            let data = serde_json::to_vec(&request).unwrap();
            let (status, answer) = service.alias(&data, home, at);
            assert_eq!(status, 200, "{answer}");
            // La même demande, renvoyée par quelqu'un d'autre, ne passe pas.
            assert_eq!(service.alias(&data, home, at).0, 409);
            answer
        };
        for hour in (0..168).rev() {
            note(&srv, Some("zogma"), now - hour * 3600);
            note(&other, Some("autre"), now - hour * 3600);
        }
        let serving = tokio::runtime::Runtime::new().unwrap();
        let listener = serving
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let at = listener.local_addr().unwrap();
        serving.spawn(zogmate_registre::http::serve(listener, service.clone()));
        let url = format!("http://{at}/sparks/alias");
        unsafe { std::env::set_var("ZOGMATE_ALIAS_URL", url) };

        let by_alias = |addr: &str| {
            let typed = TestServer {
                addr: addr.into(),
                fingerprint: String::new(),
                key: None,
                web_port: None,
                server: srv.server.clone(),
                dir: srv.dir.clone(),
                _rt: tokio::runtime::Runtime::new().unwrap(),
            };
            let s = connect_as(&typed, "Alias", None, TransmitMode::Vad);
            wait(&s, "réponse", |ev| match ev {
                Event::Disconnected { reason, .. } => Some(Err(reason)),
                Event::Server(ServerMsg::Welcome { .. }) => Some(Ok(())),
                _ => None,
            })
        };
        assert_eq!(by_alias("Zogma"), Ok(()));
        // La version web suit le même alias.
        rt.block_on(async {
            let found = zogmate_server::badge::find("zogma").await.unwrap();
            assert_eq!(found.map(|f| names::code_of(&f)), Some(code.clone()));
            assert_eq!(zogmate_server::badge::find("inconnu").await.unwrap(), None);
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            use zogmate_server::gateway::{self, Options};
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let at = listener.local_addr().unwrap();
            let options = Options {
                allow_private: true,
                ..Default::default()
            };
            tokio::spawn(gateway::serve(listener, options));
            let mut tcp = tokio::net::TcpStream::connect(at).await.unwrap();
            let ask = b"GET /app/gw/Zogma/check HTTP/1.1\r\nHost: essai\r\n\r\n";
            tcp.write_all(ask).await.unwrap();
            let mut answer = String::new();
            tcp.read_to_string(&mut answer).await.unwrap();
            assert!(answer.contains("\"ok\":true"), "{answer}");
        });

        // L'alias passe à un autre serveur : qui connaissait le premier le sait.
        rt.block_on(async {
            let secret = names::server_secret(&names::code_of(&other.fingerprint));
            let addr = other.addr.parse().unwrap();
            let directory = names::directory().unwrap();
            directory.publish(&secret, &[addr]).await.unwrap();
        });
        note(&srv, None, now);
        assert_eq!(note(&other, Some("zogma"), now), "active");
        let refused = by_alias("zogma").unwrap_err();
        assert!(
            refused.contains(zogmate_client::net::IDENTITY_CHANGED),
            "{refused}"
        );
    }

    // Même annuaire d'essai : appairage d'un deuxième appareil par code.
    {
        use zogmate_client::account::{self, Bundle};
        let bundle = Bundle {
            cert: "00ff".into(),
            key: "a1b2".into(),
            // Assez long pour être découpé en plusieurs morceaux.
            settings: (0..120)
                .map(|i| format!("serveur{i} = \"Les-copains#{i:010}\"\n"))
                .collect(),
            updated: 7,
        };
        assert!(bundle.settings.len() > 3000);
        let code = account::new_code();
        rt.block_on(async {
            account::offer(&code, &bundle).await.unwrap();
            // Le code se saisit sans tirets ni majuscules.
            let typed = code.to_lowercase().replace('-', "");
            assert!(!account::claimed(&code).await.unwrap());
            assert_eq!(account::claim(&typed).await.unwrap(), bundle);
            // Il ne sert qu'une fois, et l'appareil d'origine le voit.
            assert!(account::claimed(&code).await.unwrap());
            assert!(account::claim(&code).await.is_err());
            // Le code s'affiche avant la fin du dépôt : saisi trop tôt, il
            // attend le compte au lieu d'échouer.
            let early = account::new_code();
            let (found, ()) = tokio::join!(account::claim(&early), async {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                account::offer(&early, &bundle).await.unwrap();
            });
            assert_eq!(found.unwrap(), bundle);
            // Mauvais code : rien, avec un message clair.
            let err = account::claim(&account::new_code()).await.unwrap_err();
            assert!(format!("{err:#}").contains("aucun compte"), "{err:#}");
            // Une fois l'appairage fermé, le code ne donne plus rien.
            let code = account::new_code();
            account::offer(&code, &bundle).await.unwrap();
            account::withdraw(&code).await.unwrap();
            assert!(account::claim(&code).await.is_err());

            // Synchronisation : le dépôt le plus récent l'emporte.
            let secret = "zogmate-compte:essai";
            assert_eq!(account::pull_settings(secret).await.unwrap(), None);
            account::push_settings(secret, "theme = \"nuit\"", 100)
                .await
                .unwrap();
            account::push_settings(secret, "theme = \"jour\"", 200)
                .await
                .unwrap();
            assert_eq!(
                account::pull_settings(secret).await.unwrap(),
                Some(("theme = \"jour\"".to_string(), 200))
            );
        });
    }

    // Le nom suffit pour entrer.
    let mut by_name = TestServer {
        addr: name.clone(),
        fingerprint: srv.fingerprint.clone(),
        key: None,
        web_port: None,
        server: srv.server.clone(),
        dir: srv.dir.clone(),
        _rt: tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap(),
    };
    let alice = join(&by_name, "Alice");
    assert!(alice.me > 0);

    // Un nom inconnu : message clair.
    by_name.addr = "Inconnu#0000000000".into();
    let s = connect_as(&by_name, "Bob", None, TransmitMode::Vad);
    let reason = wait(&s, "refus", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("aucun serveur en ligne"), "{reason}");

    // Une fausse adresse déposée sous le nom d'un autre serveur est rejetée :
    // le code ne correspond pas au certificat présenté.
    let fake_code = "ZZZZZZZZZZ";
    rt.block_on(async {
        names::directory()
            .unwrap()
            .publish(&names::server_secret(fake_code), &[addr])
            .await
            .unwrap();
    });
    by_name.addr = format!("Faux#{fake_code}");
    let s = connect_as(&by_name, "Carol", None, TransmitMode::Vad);
    let reason = wait(&s, "usurpation", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("n'est pas celui"), "{reason}");
}

#[test]
fn direct_call_between_friends() {
    use zogmate_client::net;
    let dir = tmp("call");
    let identity = |nick: &str| {
        let (cert, _) = net::load_or_create_identity(&dir.join(format!("home-{nick}"))).unwrap();
        zogmate_proto::identity_of(&cert)
    };
    let (alice, bob) = (identity("Alice"), identity("Bob"));

    // Le salon d'Alice présente son certificat d'identité et n'admet que Bob.
    let data = dir.join("salon");
    std::fs::create_dir_all(&data).unwrap();
    for (from, to) in [
        ("identity-cert.der", "server-cert.der"),
        ("identity-key.der", "server-key.der"),
    ] {
        std::fs::copy(dir.join("home-Alice").join(from), data.join(to)).unwrap();
    }
    let cfg = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        upnp: false,
        web: false,
        announce: false,
        ..Default::default()
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let running = rt.block_on(async { zogmate_server::start(&cfg, &data).unwrap() });
    running
        .server
        .set_lounge([bob.clone()].into_iter().collect());
    let addr = running.addr;
    let ticket = format!("appel:{alice}@{addr}");
    let lounge = |address: String| TestServer {
        addr: address,
        fingerprint: String::new(),
        key: None,
        web_port: None,
        server: running.server.clone(),
        dir: dir.clone(),
        _rt: tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap(),
    };

    // Bob fait sonner Alice : elle reçoit son invitation, sans qu'il entre.
    zogmate_client::session::ring_blocking(&ticket, &dir.join("home-Bob"), "Bob", "appel:chez-bob")
        .unwrap();
    let rings = running.server.take_rings();
    assert_eq!(rings.len(), 1);
    assert_eq!(
        (rings[0].identity.as_str(), rings[0].ticket.as_str()),
        (bob.as_str(), "appel:chez-bob")
    );
    assert!(running.server.snapshot().is_empty());

    // Une inconnue ne peut ni sonner ni entrer.
    let err =
        zogmate_client::session::ring_blocking(&ticket, &dir.join("home-Carol"), "Carol", "x")
            .unwrap_err();
    assert!(format!("{err:#}").contains("amis"), "{err:#}");
    let s = connect_as(&lounge(ticket.clone()), "Carol", None, TransmitMode::Vad);
    let reason = wait(&s, "refus", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("amis"), "{reason}");
    assert!(running.server.take_rings().is_empty());

    // Mais elle peut déposer une demande d'ami (elle a reçu le code ami) :
    // la demande arrive avec son identité, sans qu'elle entre.
    let key = "c".repeat(40);
    zogmate_client::session::ring_blocking(
        &ticket,
        &dir.join("home-Carol"),
        "Carol",
        &format!("{}{key}", zogmate_proto::FRIEND_TICKET),
    )
    .unwrap();
    let rings = running.server.take_rings();
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].nickname, "Carol");
    assert_eq!(rings[0].ticket, format!("ami:{key}"));
    assert_ne!(rings[0].identity, bob);
    assert!(running.server.snapshot().is_empty());

    // Bob entre dans l'appel avec l'invitation, puis invite Carol.
    let bob_in = join(&lounge(ticket.clone()), "Bob");
    bob_in.s.msg(ClientMsg::Allow {
        identity: identity("Carol"),
    });
    std::thread::sleep(Duration::from_millis(400));
    let carol_in = join(&lounge(ticket.clone()), "Carol");
    assert_ne!(carol_in.me, bob_in.me);

    // Une invitation qui annonce une autre identité que celle de la machine
    // jointe est refusée : on ne parle qu'à la bonne personne.
    let forged = format!("appel:{bob}@{addr}");
    let s = connect_as(&lounge(forged), "Dave", None, TransmitMode::Vad);
    let reason = wait(&s, "usurpation", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("n'est pas celle de ton ami"), "{reason}");
    drop(rt);
}

fn become_admin(srv: &TestServer, c: &Client) {
    c.s.msg(ClientMsg::UsePrivilegeKey {
        key: srv.key.clone().expect("clé de privilège"),
    });
    wait(&c.s, "rôle administrateur", |ev| match ev {
        Event::Server(ServerMsg::ClientUpdated(i)) if i.id == c.me && i.role == Role::Admin => {
            Some(())
        }
        _ => None,
    });
}

fn say(c: &Client, text: &str) -> u64 {
    c.s.msg(ClientMsg::Chat {
        target: ChatTarget::Channel(c.channel),
        text: text.into(),
        file: None,
    });
    wait(&c.s, "écho du message", |ev| match ev {
        Event::Server(ServerMsg::Chat(m)) if m.text == text => Some(m.id),
        _ => None,
    })
}

#[test]
fn pokes_respect_preferences_and_roles() {
    let srv = server("poke", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");

    let next_poke = |who: &Client| {
        wait(&who.s, "poke", |ev| match ev {
            Event::Server(ServerMsg::Poke {
                from,
                message,
                voice,
            }) => Some((from, message, voice)),
            _ => None,
        })
    };
    // Le petit mot arrive avec la voix choisie pour le lire.
    alice.s.msg(ClientMsg::Poke {
        client: bob.me,
        message: "Tu viens ?".into(),
        voice: 3,
    });
    assert_eq!(next_poke(&bob), (alice.me, "Tu viens ?".to_string(), 3));
    // Une voix inconnue, ou une voix sans message, n'est pas transmise.
    alice.s.msg(ClientMsg::Poke {
        client: bob.me,
        message: "Encore".into(),
        voice: 9,
    });
    assert_eq!(next_poke(&bob).2, 0);
    std::thread::sleep(Duration::from_millis(3200));
    // L'animation choisie se joue chez lui comme chez qui le poke.
    alice.s.msg(ClientMsg::PokeWith {
        client: bob.me,
        message: "  ".into(),
        voice: 2,
        style: 4,
    });
    assert_eq!(next_poke(&bob), (alice.me, String::new(), 0));
    for c in [&alice, &bob] {
        let poked = hear(c, "animation", |m| match m {
            ServerMsg::Poked {
                client,
                from,
                style: 4,
            } => Some((client, from)),
            _ => None,
        });
        assert_eq!(poked, (bob.me, alice.me));
    }

    // Bob ne veut plus être poké.
    bob.s.msg(ClientMsg::SetPrefs {
        accept_pokes: false,
    });
    std::thread::sleep(Duration::from_millis(300));
    alice.s.msg(ClientMsg::Poke {
        client: bob.me,
        message: String::new(),
        voice: 0,
    });
    let err = wait(&alice.s, "poke refusé", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    assert!(err.contains("poke"), "{err}");

    // L'administrateur retire le droit de poker aux membres.
    become_admin(&srv, &alice);
    alice.s.msg(ClientMsg::GetSettings);
    let mut settings = wait(&alice.s, "réglages", |ev| match ev {
        Event::Server(ServerMsg::Settings(s)) => Some(s),
        _ => None,
    });
    settings.member.poke = false;
    settings.name = "Chez Alice".into();
    settings.roles[0].name = "Copain".into();
    alice.s.msg(ClientMsg::UpdateSettings(settings));
    let (name, roles) = wait(&bob.s, "nouveau nom", |ev| match ev {
        Event::Server(ServerMsg::ServerInfo { name, roles, .. }) => Some((name, roles)),
        _ => None,
    });
    assert_eq!(name, "Chez Alice");
    assert_eq!(roles[0].name, "Copain");
    let perms = wait(&bob.s, "droits", |ev| match ev {
        Event::Server(ServerMsg::Permissions(p)) => Some(p),
        _ => None,
    });
    assert!(!perms.poke);
    bob.s.msg(ClientMsg::Poke {
        client: alice.me,
        message: String::new(),
        voice: 0,
    });
    let err = wait(&bob.s, "poke interdit", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    assert!(err.contains("permission") || err.contains("poke"), "{err}");

    // Un membre ne peut pas modifier les réglages.
    bob.s.msg(ClientMsg::GetSettings);
    let err = wait(&bob.s, "réglages refusés", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    assert!(err.contains("réglages du serveur"), "{err}");
}

#[test]
fn pokes_are_limited_by_the_server_then_by_each_person() {
    let srv = server("poke_limite", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    let limit = |c: &Client| {
        hear(c, "limite", |m| match m {
            ServerMsg::PokeLimit(n) => Some(n),
            _ => None,
        })
    };
    assert_eq!(limit(&bob), zogmate_proto::POKES_PER_MINUTE);
    become_admin(&srv, &alice);
    bob.s.msg(ClientMsg::SetPokeLimit(0));
    refusal(&bob);
    alice.s.msg(ClientMsg::SetPokeLimit(1));
    assert_eq!(limit(&bob), 1);

    let poke = |from: &Client, to: &Client| {
        // Le temps que le seau à jetons des messages se remplisse.
        std::thread::sleep(Duration::from_millis(3200));
        from.s.msg(ClientMsg::Poke {
            client: to.me,
            message: String::new(),
            voice: 0,
        });
    };
    let poked = |by: &Client, who: &Client| {
        hear(who, "poke", |m| match m {
            ServerMsg::Poke { from, .. } => Some(from == by.me),
            _ => None,
        })
    };
    poke(&alice, &bob);
    assert!(poked(&alice, &bob));
    poke(&alice, &bob);
    assert!(refusal(&alice).contains("assez de pokes"));
    // Les autres peuvent encore le poker, et elle peut poker les autres.
    poke(&carol, &bob);
    assert!(poked(&carol, &bob));
    poke(&alice, &carol);
    assert!(poked(&alice, &carol));

    // Le choix de Bob passe avant celui du serveur, plus haut ou plus bas.
    bob.s.msg(ClientMsg::LimitPokes(Some(2)));
    poke(&alice, &bob);
    assert!(poked(&alice, &bob));
    poke(&alice, &bob);
    assert!(refusal(&alice).contains("assez de pokes"));
    alice.s.msg(ClientMsg::SetPokeLimit(0));
    assert_eq!(limit(&bob), 0);
    poke(&alice, &bob);
    assert!(refusal(&alice).contains("assez de pokes"));
    // Sans choix, celui du serveur revient.
    bob.s.msg(ClientMsg::LimitPokes(None));
    poke(&alice, &bob);
    assert!(poked(&alice, &bob));
}

#[test]
fn deleting_messages() {
    let srv = server("delete", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let deleted = |c: &Client, what: &str| {
        wait(&c.s, what, |ev| match ev {
            Event::Server(ServerMsg::MessageDeleted { id }) => Some(id),
            _ => None,
        })
    };

    // Chacun supprime ses propres messages.
    let mine = say(&alice, "oups");
    alice.s.msg(ClientMsg::DeleteMessage { id: mine });
    assert_eq!(deleted(&bob, "suppression vue par Bob"), mine);

    // Mais pas ceux des autres.
    let hers = say(&alice, "à garder");
    bob.s.msg(ClientMsg::DeleteMessage { id: hers });
    let err = wait(&bob.s, "refus", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    assert!(
        err.contains("permission") || err.contains("message"),
        "{err}"
    );

    // Sauf un administrateur.
    let his = say(&bob, "spam");
    become_admin(&srv, &alice);
    alice.s.msg(ClientMsg::DeleteMessage { id: his });
    assert_eq!(deleted(&bob, "modération"), his);

    // Qui ne voit pas un message privé n'y touche pas, même administrateur.
    let dan = join(&srv, "Dan");
    let private = say_in(&bob, ChatTarget::Client(dan.me), "entre nous");
    alice.s.msg(ClientMsg::DeleteMessage { id: private });
    assert!(refusal(&alice).contains("tes propres messages"));
    drop(dan);

    // Un message supprimé disparaît aussi de l'historique.
    drop(bob);
    let carol = connect_as(&srv, "Carol", None, TransmitMode::Continuous);
    let history = wait(&carol, "historique", |ev| match ev {
        Event::Server(ServerMsg::History { messages, .. }) => Some(messages),
        _ => None,
    });
    let texts: Vec<&str> = history.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["à garder"]);
}

/// Vérificateur TLS qui accepte le certificat auto-signé du serveur de test.
#[derive(Debug)]
struct NoVerify(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for NoVerify {
    fn verify_server_cert(
        &self,
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &rustls::pki_types::CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &rustls::pki_types::CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

#[test]
fn web_client_joins_talks_and_chats() {
    use futures_util::{SinkExt, StreamExt};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_tungstenite::tungstenite::Message;

    let srv = server("web", |_| {});
    let port = srv.web_port.expect("client web actif par défaut");
    let bob = join(&srv, "Bob");

    let provider = zogmate_client::net::crypto_provider();
    let tls = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(NoVerify(provider)))
        .with_no_client_auth();
    let connector = tokio_rustls::TlsConnector::from(Arc::new(tls));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
        // La page du client est servie en HTTPS, avec ses en-têtes de sécurité.
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut http = connector.connect(name.clone(), tcp).await.unwrap();
        http.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut page = Vec::new();
        let _ = http.read_to_end(&mut page).await;
        let page = String::from_utf8_lossy(&page);
        assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
        assert!(page.contains("Content-Security-Policy"));
        assert!(page.contains("Zogmate"));

        // Un voisin de réseau n'est pas envoyé vers la passerelle.
        assert!(!page.contains("zogmate-detour"));

        // Une adresse tapée sans « https:// » mène quand même à la page.
        let mut plain = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let req = format!("GET / HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n");
        plain.write_all(req.as_bytes()).await.unwrap();
        let mut answer = String::new();
        plain.read_to_string(&mut answer).await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 302"), "{answer}");
        let way = format!("Location: https://localhost:{port}/\r\n");
        assert!(answer.contains(&way), "{answer}");

        // Un fichier ne se télécharge pas sans session valide.
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut http = connector.connect(name.clone(), tcp).await.unwrap();
        let req = format!(
            "GET /file/{}?t=faux HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            "0".repeat(32)
        );
        http.write_all(req.as_bytes()).await.unwrap();
        let mut resp = Vec::new();
        let _ = http.read_to_end(&mut resp).await;
        assert!(String::from_utf8_lossy(&resp).starts_with("HTTP/1.1 403"));

        // Connexion WebSocket comme le ferait un navigateur.
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let stream = connector.connect(name, tcp).await.unwrap();
        let url = format!("wss://localhost:{port}/ws");
        let (mut ws, _) = tokio_tungstenite::client_async(url, stream).await.unwrap();
        let hello = serde_json::json!({
            "nickname": "Navigateur",
            "password": null,
            "secret": "a".repeat(64),
        });
        ws.send(Message::text(hello.to_string())).await.unwrap();

        let mut me = 0u64;
        let mut voice_from_bob = 0;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        // Bienvenue (JSON) puis voix de Bob (binaire, préfixe 1).
        while me == 0 || voice_from_bob < 20 {
            let msg = tokio::time::timeout_at(deadline, ws.next())
                .await
                .expect("délai dépassé")
                .expect("flux fermé")
                .unwrap();
            match msg {
                Message::Text(t) => {
                    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
                    if let Some(w) = v.get("Welcome") {
                        me = w["your_id"].as_u64().unwrap();
                        assert_eq!(w["web_port"].as_u64(), Some(port as u64));
                    }
                }
                Message::Binary(b) if b.first() == Some(&1) => {
                    let sender = u32::from_le_bytes([b[1], b[2], b[3], b[4]]);
                    assert_eq!(sender, bob.me);
                    voice_from_bob += 1;
                }
                _ => {}
            }
        }

        // Le navigateur parle : Bob (client natif) reçoit les paquets.
        let before = bob.s.controls.rx_packets.load(Ordering::Relaxed);
        for seq in 0u16..30 {
            let mut pkt = vec![1u8];
            pkt.extend_from_slice(&seq.to_le_bytes());
            pkt.push(0);
            pkt.extend_from_slice(&[0xf8, 0xff, 0xfe]); // trame Opus de silence
            ws.send(Message::binary(pkt)).await.unwrap();
        }
        let chat = serde_json::json!({ "Chat": { "target": { "Channel": bob.channel }, "text": "bonjour du web", "file": null } });
        ws.send(Message::text(chat.to_string())).await.unwrap();
        let text = wait(&bob.s, "message du navigateur", |ev| match ev {
            Event::Server(ServerMsg::Chat(m)) => Some((m.from as u64, m.text)),
            _ => None,
        });
        assert_eq!(text, (me, "bonjour du web".to_string()));
        let deadline = Instant::now() + Duration::from_secs(5);
        while bob.s.controls.rx_packets.load(Ordering::Relaxed) < before + 25 {
            assert!(Instant::now() < deadline, "voix du navigateur non reçue");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        // Le navigateur partage son écran, en morceaux ; Bob le regarde.
        let mut ask = vec![3u8, 6, 1];
        ask.extend(bob.channel.to_le_bytes());
        ws.send(Message::binary(ask)).await.unwrap();
        reached(&bob, me as u32);
        wait(&bob.s, "partage du navigateur", |ev| match ev {
            Event::Server(ServerMsg::ClientUpdated(c)) if c.id as u64 == me && c.sharing => Some(()),
            _ => None,
        });
        bob.s.send(Command::Send(ClientMsg::ScreenWatch {
            client: me as u32,
            watch: true,
        }));
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 80)
            .encode(&[200; 32 * 16 * 3], 32, 16, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        let frame = zogmate_proto::ScreenFrame {
            width: 32,
            height: 16,
            rects: vec![zogmate_proto::ScreenRect {
                x: 0,
                y: 0,
                w: 32,
                h: 16,
                jpeg,
            }],
        };
        let raw = zogmate_proto::encode_screen_frame(&frame, true, false, None).unwrap();
        // Le serveur demande une image complète pour le nouveau spectateur.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let msg = tokio::time::timeout_at(deadline, ws.next()).await;
            if let Message::Binary(b) = msg.expect("image non demandée").unwrap().unwrap()
                && b[..] == [3, 3]
            {
                break;
            }
        }
        let (a, b) = raw.split_at(100);
        for (last, part) in [(0u8, a), (1, b)] {
            let msg = [&[2, last], part].concat();
            ws.send(Message::binary(msg)).await.unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while bob.s.screens.lock().unwrap().get(&(me as u32)).is_none_or(|s| s.width != 32) {
            assert!(Instant::now() < deadline, "image du navigateur non reçue");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        ws.send(Message::binary(vec![3u8, 0])).await.unwrap();
        wait(&bob.s, "fin du partage", |ev| match ev {
            Event::Server(ServerMsg::ClientUpdated(c)) if c.id as u64 == me && !c.sharing => {
                Some(())
            }
            _ => None,
        });

        // Un message invalide ferme la session sans faire tomber le serveur.
        ws.send(Message::text("{\"Inconnu\":1}")).await.unwrap();
        let closed = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(Ok(m)) = ws.next().await {
                if m.is_close() {
                    break;
                }
            }
        })
        .await;
        assert!(closed.is_ok(), "la session aurait dû être fermée");
    });
    assert!(srv.key.is_some());
}

/// Canaux reçus à la connexion, dans l'ordre d'affichage : (nom, nom du parent).
fn channel_tree(channels: &[zogmate_proto::ChannelInfo]) -> Vec<(String, Option<String>)> {
    let name = |id: u32| channels.iter().find(|c| c.id == id).unwrap().name.clone();
    let mut out = Vec::new();
    let mut todo = vec![None];
    while let Some(parent) = todo.pop() {
        let mut kids: Vec<_> = channels.iter().filter(|c| c.parent == parent).collect();
        kids.sort_by_key(|c| (c.position, c.id));
        for c in kids {
            out.push((c.name.clone(), c.parent.map(name)));
            todo.insert(0, Some(c.id));
        }
    }
    out
}

fn welcome_channels(s: &Session) -> Vec<zogmate_proto::ChannelInfo> {
    wait(s, "bienvenue", |ev| match ev {
        Event::Server(ServerMsg::Welcome { channels, .. }) => Some(channels),
        Event::Disconnected { reason, .. } => panic!("connexion échouée : {reason}"),
        _ => None,
    })
}

#[test]
fn editing_and_moving_channels() {
    let srv = server("channels", |_| {});
    let s = connect_as(&srv, "Alice", None, TransmitMode::Continuous);
    let channels = welcome_channels(&s);
    let id = |n: &str| {
        channels
            .iter()
            .find(|c| c.name == n)
            .unwrap_or_else(|| panic!("canal {n}"))
            .id
    };
    let (accueil, discussion, jeux, afk) = (id("Accueil"), id("Discussion"), id("Jeux"), id("AFK"));
    let me = Client {
        s,
        me: 0,
        channel: accueil,
        identity: String::new(),
    };
    let refused = |what: &str| {
        wait(&me.s, what, |ev| match ev {
            Event::Server(ServerMsg::Error { message }) => Some(message),
            _ => None,
        })
    };

    // Un simple membre ne peut ni modifier ni déplacer.
    me.s.msg(ClientMsg::MoveChannel {
        channel: afk,
        parent: None,
        before: Some(accueil),
    });
    assert!(refused("déplacement refusé").contains("ton rôle"));

    // Administrateur : je retrouve mon identifiant pour `become_admin`.
    let my_id = {
        me.s.msg(ClientMsg::Chat {
            target: ChatTarget::Channel(accueil),
            text: "qui suis-je".into(),
            file: None,
        });
        wait(&me.s, "écho", |ev| match ev {
            Event::Server(ServerMsg::Chat(m)) if m.text == "qui suis-je" => Some(m.from),
            _ => None,
        })
    };
    let me = Client { me: my_id, ..me };
    become_admin(&srv, &me);
    let updated = |what: &str, want: u32| {
        wait(&me.s, what, |ev| match ev {
            Event::Server(ServerMsg::ChannelUpdated(c)) if c.id == want => Some(c),
            Event::Server(ServerMsg::Error { message }) => panic!("{what} : {message}"),
            _ => None,
        })
    };
    let refused = |what: &str| {
        wait(&me.s, what, |ev| match ev {
            Event::Server(ServerMsg::Error { message }) => Some(message),
            _ => None,
        })
    };

    // Modification : nom, sujet, mot de passe, places.
    me.s.msg(ClientMsg::EditChannel {
        channel: discussion,
        name: "Salon".into(),
        topic: "On papote".into(),
        password: Some("secret".into()),
        keep_password: false,
        max_clients: Some(5),
    });
    let c = updated("canal modifié", discussion);
    assert_eq!((c.name.as_str(), c.topic.as_str()), ("Salon", "On papote"));
    assert!(c.has_password && c.max_clients == Some(5));
    // Garder le mot de passe en changeant autre chose.
    me.s.msg(ClientMsg::EditChannel {
        channel: discussion,
        name: "Salon".into(),
        topic: String::new(),
        password: None,
        keep_password: true,
        max_clients: None,
    });
    let c = updated("mot de passe gardé", discussion);
    assert!(c.has_password && c.max_clients.is_none() && c.topic.is_empty());
    // Deux canaux voisins ne portent pas le même nom.
    me.s.msg(ClientMsg::EditChannel {
        channel: afk,
        name: "salon".into(),
        topic: String::new(),
        password: None,
        keep_password: true,
        max_clients: None,
    });
    assert!(refused("doublon").contains("déjà"));

    // Déplacements : AFK tout en haut, Salon dans Jeux.
    me.s.msg(ClientMsg::MoveChannel {
        channel: afk,
        parent: None,
        before: Some(accueil),
    });
    assert_eq!(updated("AFK en tête", afk).position, 0);
    me.s.msg(ClientMsg::MoveChannel {
        channel: discussion,
        parent: Some(jeux),
        before: None,
    });
    assert_eq!(updated("Salon dans Jeux", discussion).parent, Some(jeux));
    // Pas dans lui-même ni dans un de ses sous-canaux.
    me.s.msg(ClientMsg::MoveChannel {
        channel: jeux,
        parent: Some(discussion),
        before: None,
    });
    assert!(refused("boucle").contains("lui-même"));
    // Le canal d'accueil ne se supprime pas.
    me.s.msg(ClientMsg::DeleteChannel { channel: accueil });
    assert!(refused("accueil").contains("accueil"));

    let expected: Vec<(String, Option<String>)> = [
        ("AFK", None),
        ("Accueil", None),
        ("Jeux", None),
        ("Escouade 1", Some("Jeux")),
        ("Escouade 2", Some("Jeux")),
        ("Salon", Some("Jeux")),
    ]
    .iter()
    .map(|(n, p)| (n.to_string(), p.map(str::to_string)))
    .collect();

    // Un nouvel arrivant voit la nouvelle disposition.
    let bob = connect_as(&srv, "Bob", None, TransmitMode::Continuous);
    assert_eq!(channel_tree(&welcome_channels(&bob)), expected);
    drop(bob);
    drop(me);

    // Et elle survit à un redémarrage du serveur.
    let again = restart(srv);
    let carol = connect_as(&again, "Carol", None, TransmitMode::Continuous);
    let channels = welcome_channels(&carol);
    assert_eq!(channel_tree(&channels), expected);
    let salon = channels.iter().find(|c| c.name == "Salon").unwrap();
    assert!(salon.has_password, "mot de passe conservé");
}

/// Arrête ce serveur, puis le relance sur les mêmes données.
fn restart(srv: TestServer) -> TestServer {
    restart_after(srv, || ())
}

/// Redémarre le serveur, et appelle `between` pendant qu'il est arrêté.
fn restart_after(srv: TestServer, between: impl FnOnce()) -> TestServer {
    let TestServer { dir, _rt, .. } = srv;
    drop(_rt);
    between();
    let cfg = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        upnp: false,
        ..Default::default()
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let running = rt.block_on(async { zogmate_server::start(&cfg, &dir.join("data")).unwrap() });
    TestServer {
        addr: running.addr.to_string(),
        fingerprint: running.fingerprint.clone(),
        key: None,
        web_port: running.web_port,
        server: running.server.clone(),
        dir,
        _rt: rt,
    }
}

/// Erreur renvoyée par le serveur à la dernière demande.
fn refusal(c: &Client) -> String {
    wait(&c.s, "refus", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    })
}

fn set_role(admin: &Client, target: &Client, role: Role) {
    admin.s.msg(ClientMsg::SetRole {
        client: target.me,
        role,
    });
    wait(&target.s, "nouveau rôle", |ev| match ev {
        Event::Server(ServerMsg::ClientUpdated(i)) if i.id == target.me && i.role == role => {
            Some(())
        }
        _ => None,
    });
}

fn settings_of(admin: &Client) -> zogmate_proto::ServerSettings {
    admin.s.msg(ClientMsg::GetSettings);
    wait(&admin.s, "réglages", |ev| match ev {
        Event::Server(ServerMsg::Settings(s)) => Some(s),
        _ => None,
    })
}

#[test]
fn an_administrator_chooses_the_alias() {
    use zogmate_proto::alias::{Chosen, Standing};
    let srv = server("alias-choisi", |_| {});
    let admin = join(&srv, "Alice");
    become_admin(&srv, &admin);
    let member = join(&srv, "Bob");
    let set = |who: &Client, name: &str| who.s.msg(ClientMsg::SetAlias(Some(name.into())));
    let refused = |who: &Client| {
        wait(&who.s, "refus", |ev| match ev {
            Event::Server(ServerMsg::Error { message }) => Some(message),
            _ => None,
        })
    };
    let shown = |who: &Client| {
        wait(&who.s, "alias", |ev| match ev {
            Event::Server(ServerMsg::Alias(a)) => Some(a),
            _ => None,
        })
    };
    // Un serveur qui ne se publie pas ne peut pas en avoir.
    set(&admin, "zogma");
    assert!(refused(&admin).contains("pas publié"));
    srv.server.show_alias(Chosen {
        able: true,
        ..Chosen::default()
    });
    assert!(shown(&admin).able);
    set(&member, "zogma");
    assert!(refused(&member).contains("ton rôle"));
    set(&admin, "zogma.club");
    assert!(refused(&admin).contains("3 à 24"));
    set(&admin, " Zogma ");
    let now = shown(&admin);
    assert_eq!((now.name.as_deref(), now.standing), (Some("zogma"), None));
    srv.server.show_alias(Chosen {
        standing: Some(Standing::Taken),
        ..now
    });
    assert_eq!(shown(&admin).standing, Some(Standing::Taken));
    // Ouvert, il sert à inviter : tout le monde l'apprend, même en arrivant.
    let open = |who: &Client, wanted: Option<&str>| {
        wait(&who.s, "alias ouvert", |ev| match ev {
            Event::Server(ServerMsg::OpenAlias(a)) => (a.as_deref() == wanted).then_some(()),
            _ => None,
        })
    };
    let chosen = |standing| Chosen {
        name: Some("zogma".into()),
        standing: Some(standing),
        able: true,
    };
    srv.server.show_alias(chosen(Standing::Active));
    open(&member, Some("zogma"));
    let late = connect_as(&srv, "Carol", None, TransmitMode::Vad);
    let at_once = wait(&late, "alias à l'arrivée", |ev| match ev {
        Event::Server(ServerMsg::OpenAlias(a)) => Some(a),
        _ => None,
    });
    assert_eq!(at_once.as_deref(), Some("zogma"));
    srv.server
        .show_alias(chosen(Standing::Suspended { days: 9 }));
    open(&member, None);
    srv.server.show_alias(chosen(Standing::Taken));
    while shown(&admin).standing != Some(Standing::Taken) {}
    // Il arrive avec les réglages du serveur.
    admin.s.msg(ClientMsg::GetSettings);
    assert_eq!(shown(&admin).standing, Some(Standing::Taken));
    admin.s.msg(ClientMsg::SetAlias(None));
    assert_eq!(shown(&admin).name, None);
}

#[test]
fn power_and_protection_between_roles() {
    let srv = server("forces", |_| {});
    let admin = join(&srv, "Alice");
    become_admin(&srv, &admin);
    let mod1 = join(&srv, "Bob");
    let mod2 = join(&srv, "Carol");
    let member = join(&srv, "Dan");
    set_role(&admin, &mod1, Role::Moderator);
    set_role(&admin, &mod2, Role::Moderator);

    // Par défaut : un modérateur n'agit pas sur un autre modérateur.
    mod1.s.msg(ClientMsg::Kick {
        client: mod2.me,
        reason: String::new(),
    });
    let err = refusal(&mod1);
    assert!(
        err.contains("force (50)") && err.contains("protection de ce rôle (50)"),
        "{err}"
    );
    // Un administrateur est intouchable, quelle que soit la force.
    mod1.s.msg(ClientMsg::Ban {
        client: admin.me,
        reason: String::new(),
        minutes: Some(5),
    });
    assert!(refusal(&mod1).contains("intouchable"));

    // L'administrateur règle les rôles : bannissements d'un jour au plus
    // pour les modérateurs, et la force d'expulsion qui leur permet d'agir
    // entre eux.
    let mut settings = settings_of(&admin);
    assert_eq!(settings.moderator.protection, 50);
    assert_eq!(settings.roles[1].protection, 50);
    settings.moderator.kick_power = 60;
    settings.moderator.max_ban_hours = 24;
    admin.s.msg(ClientMsg::UpdateSettings(settings));
    let perms = wait(&mod1.s, "nouvelles permissions", |ev| match ev {
        Event::Server(ServerMsg::Permissions(p)) => Some(p),
        _ => None,
    });
    assert_eq!(
        (perms.kick_power, perms.ban_power, perms.max_ban_hours),
        (60, 50, 24)
    );

    // Bannir un membre : pas définitivement, ni plus d'un jour.
    mod1.s.msg(ClientMsg::Ban {
        client: member.me,
        reason: String::new(),
        minutes: None,
    });
    assert!(refusal(&mod1).contains("24 h"));
    // Bannir un autre modérateur reste impossible (force 50)...
    mod1.s.msg(ClientMsg::Ban {
        client: mod2.me,
        reason: String::new(),
        minutes: Some(10),
    });
    assert!(refusal(&mod1).contains("protection"));
    // ... mais l'expulser est maintenant permis (force 60).
    mod1.s.msg(ClientMsg::Kick {
        client: mod2.me,
        reason: "entre collègues".into(),
    });
    let reason = wait(&mod2.s, "expulsion", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("expulsé par Bob"), "{reason}");

    // Tchat global réservé : un membre ne peut plus y écrire.
    let mut settings = settings_of(&admin);
    settings.member.global_chat = false;
    admin.s.msg(ClientMsg::UpdateSettings(settings));
    wait(&member.s, "permissions du membre", |ev| match ev {
        Event::Server(ServerMsg::Permissions(p)) if !p.global_chat => Some(()),
        _ => None,
    });
    member.s.msg(ClientMsg::Chat {
        target: ChatTarget::Server,
        text: "bonjour à tous".into(),
        file: None,
    });
    assert!(refusal(&member).contains("tchat global"));
}

#[test]
fn server_icon_reaches_everyone() {
    let srv = server("icone", |_| {});
    let admin = join(&srv, "Alice");
    become_admin(&srv, &admin);
    let bob = join(&srv, "Bob");

    // Petite image PNG valide.
    let source = srv.dir.join("logo.png");
    image::RgbaImage::from_pixel(32, 32, image::Rgba([255, 80, 43, 255]))
        .save(&source)
        .unwrap();
    admin.s.send(Command::Upload {
        kind: Deposit::Icon,
        path: source.clone(),
    });
    let file = wait(&admin.s, "image déposée", |ev| match ev {
        Event::Deposited { file, .. } => Some(file),
        Event::TransferFailed { error, .. } => panic!("échec : {error}"),
        _ => None,
    });
    let mut settings = settings_of(&admin);
    settings.icon = Some(file.id.clone());
    admin.s.msg(ClientMsg::UpdateSettings(settings));
    let icon = wait(&bob.s, "image annoncée", |ev| match ev {
        Event::Server(ServerMsg::ServerInfo { icon, .. }) => Some(icon),
        _ => None,
    })
    .expect("image du serveur");
    assert_eq!(icon.id, file.id);
    let dest = srv.dir.join("icone-recue");
    bob.s.send(Command::Download {
        file: icon,
        dest: dest.clone(),
    });
    wait(&bob.s, "téléchargement", |ev| match ev {
        Event::DownloadDone { .. } => Some(()),
        Event::TransferFailed { error, .. } => panic!("échec : {error}"),
        _ => None,
    });
    assert_eq!(
        std::fs::read(&dest).unwrap(),
        std::fs::read(&source).unwrap()
    );

    // Un nouvel arrivant la reçoit dès l'accueil.
    let carol = connect_as(&srv, "Carol", None, TransmitMode::Vad);
    let welcome = wait(&carol, "bienvenue", |ev| match ev {
        Event::Server(ServerMsg::Welcome { icon, .. }) => Some(icon),
        _ => None,
    });
    assert_eq!(welcome.map(|f| f.id), Some(file.id));

    // Un fichier qui n'est pas une image est écarté.
    let text = srv.dir.join("notes.txt");
    std::fs::write(&text, "pas une image").unwrap();
    admin.s.send(Command::Upload {
        kind: Deposit::Icon,
        path: text,
    });
    let not_image = wait(&admin.s, "fichier déposé", |ev| match ev {
        Event::Deposited { file, .. } => Some(file),
        _ => None,
    });
    let mut settings = settings_of(&admin);
    settings.icon = Some(not_image.id);
    admin.s.msg(ClientMsg::UpdateSettings(settings));
    let icon = wait(&bob.s, "image retirée", |ev| match ev {
        Event::Server(ServerMsg::ServerInfo { icon, .. }) => Some(icon),
        _ => None,
    });
    assert_eq!(icon, None);
}

#[test]
fn reacting_to_messages() {
    let srv = server("react", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let reactions = |c: &Client, what: &str, id: u64| {
        wait(&c.s, what, |ev| match ev {
            Event::Server(ServerMsg::Reactions { id: i, reactions }) if i == id => Some(reactions),
            _ => None,
        })
    };

    let id = say(&alice, "on joue ce soir ?");
    bob.s.msg(ClientMsg::React {
        id,
        emoji: "👍".into(),
    });
    let list = reactions(&alice, "réaction de Bob", id);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].emoji, "👍");
    assert_eq!(list[0].names, ["Bob"]);

    // Un second clic retire la réaction.
    bob.s.msg(ClientMsg::React {
        id,
        emoji: "👍".into(),
    });
    assert!(reactions(&alice, "réaction retirée", id).is_empty());

    // Du texte n'est pas une réaction.
    bob.s.msg(ClientMsg::React {
        id,
        emoji: "spam spam".into(),
    });
    let err = wait(&bob.s, "réaction refusée", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    assert!(err.contains("réaction"), "{err}");

    // Les réactions suivent l'historique.
    alice.s.msg(ClientMsg::React {
        id,
        emoji: "❤️".into(),
    });
    let list = reactions(&bob, "cœur d'Alice", id);
    assert_eq!(list[0].emoji, "❤️");
    drop(bob);
    let carol = connect_as(&srv, "Carol", None, TransmitMode::Continuous);
    let list = wait(&carol, "réactions de l'historique", |ev| match ev {
        Event::Server(ServerMsg::Reactions { id: i, reactions }) if i == id => Some(reactions),
        _ => None,
    });
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].names, ["Alice"]);
}

/// Paquets voix reçus par `c` pendant `ms` millisecondes.
fn received_during(c: &Client, ms: u64) -> u64 {
    let before = c.s.controls.rx_packets.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(ms));
    c.s.controls.rx_packets.load(Ordering::Relaxed) - before
}

fn move_to(c: &mut Client, channel: u32) {
    c.s.msg(ClientMsg::JoinChannel {
        channel,
        password: None,
    });
    let me = c.me;
    wait(&c.s, "changement de canal", |ev| match ev {
        Event::Server(ServerMsg::ClientMoved { id, channel: ch }) if id == me => Some(ch),
        _ => None,
    });
    c.channel = channel;
}

#[test]
fn whispering_and_open_listening() {
    let srv = server("whisper", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let mut carol = join(&srv, "Carol");
    // Seule Alice parle.
    bob.s.controls.muted.store(true, Ordering::Relaxed);
    carol.s.controls.muted.store(true, Ordering::Relaxed);
    let other = alice.channel + 1;
    move_to(&mut carol, other);
    std::thread::sleep(Duration::from_millis(300));
    assert!(received_during(&bob, 400) > 5, "Bob entend Alice");
    assert_eq!(received_during(&carol, 400), 0, "Carol est ailleurs");

    // Alice chuchote à Carol : seule Carol l'entend, dans un autre canal.
    let aim = |id| session::whisper(&alice.s.controls, &alice.s.sender(), Some(id));
    aim(carol.me);
    std::thread::sleep(Duration::from_millis(200));
    alice.s.controls.whisper.want(carol.me);
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        received_during(&carol, 500) > 5,
        "Carol entend le chuchotement"
    );
    assert!(
        carol
            .s
            .controls
            .whispers_in
            .lock()
            .unwrap()
            .contains_key(&alice.me),
        "Carol sait qu'on lui chuchote"
    );
    assert_eq!(
        received_during(&bob, 400),
        0,
        "Bob n'entend pas le chuchotement"
    );
    // Touche de Bob, puis de nouveau celle de Carol : rien ne part à la
    // mauvaise personne pendant que le serveur change de destinataire.
    alice.s.controls.whisper.want(0);
    std::thread::sleep(Duration::from_millis(200));
    aim(bob.me);
    alice.s.controls.whisper.want(bob.me);
    let to_carol = received_during(&carol, 400);
    assert!(to_carol <= 1, "Carol n'entend rien de plus : {to_carol}");
    assert!(received_during(&bob, 300) > 5, "Bob entend le sien");
    assert_eq!(bob.s.controls.whisper.last_in(), alice.me);
    // Touche relâchée au milieu d'un mot : le canal n'entend rien avant une
    // pause, ou deux secondes si Alice ne s'arrête pas.
    alice.s.controls.whisper.want(0);
    std::thread::sleep(Duration::from_millis(300));
    let tail = received_during(&bob, 800);
    assert_eq!(tail, 0, "la fin du chuchotement n'est pas pour le canal");
    std::thread::sleep(Duration::from_millis(1200));
    assert!(
        received_during(&bob, 400) > 5,
        "Bob entend de nouveau Alice"
    );

    // Écoute ouverte : refusée tant que le canal n'est pas ouvert.
    carol.s.msg(ClientMsg::Listen {
        channel: Some(alice.channel),
    });
    let err = wait(&carol.s, "écoute refusée", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    assert!(err.contains("écoute ouverte"), "{err}");
    become_admin(&srv, &alice);
    alice.s.msg(ClientMsg::SetOpenListen {
        channel: alice.channel,
        open: true,
    });
    let open = wait(&carol.s, "canaux ouverts", |ev| match ev {
        Event::Server(ServerMsg::OpenChannels { ids }) if !ids.is_empty() => Some(ids),
        _ => None,
    });
    assert_eq!(open, [alice.channel]);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(received_during(&carol, 400), 0, "pas encore à l'écoute");
    carol.s.msg(ClientMsg::Listen {
        channel: Some(alice.channel),
    });
    let carol_id = carol.me;
    wait(&bob.s, "Carol écoute", |ev| match ev {
        Event::Server(ServerMsg::Listening { client, channel }) if client == carol_id => {
            Some(channel)
        }
        _ => None,
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        received_during(&carol, 500) > 5,
        "Carol entend le canal d'Alice"
    );

    // Fermer le canal arrête l'écoute.
    alice.s.msg(ClientMsg::SetOpenListen {
        channel: alice.channel,
        open: false,
    });
    wait(&carol.s, "fin de l'écoute", |ev| match ev {
        Event::Server(ServerMsg::Listening {
            client,
            channel: None,
        }) if client == carol_id => Some(()),
        _ => None,
    });
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(received_during(&carol, 400), 0, "Carol n'entend plus");
}

/// Des visiteurs d'une même passerelle web gardent chacun leur adresse : ni la
/// limite par adresse, ni un bannissement ne les touche tous à la fois.
#[test]
fn web_visitors_keep_their_own_address_through_the_gateway() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use zogmate_server::gateway::{self, Options};
    type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

    let srv = server("passerelle-adresses", |cfg| {
        cfg.max_connections_per_ip = 1;
    });
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);

    /// Entre par la passerelle, comme derrière un nginx qui a vu `address`.
    async fn enter(
        port: u16,
        srv: &TestServer,
        address: &str,
        nick: &str,
    ) -> Result<(Ws, u32), String> {
        let server = srv.addr.replace(':', "%3A");
        let mut req = format!("ws://127.0.0.1:{port}/app/gw/{server}/ws")
            .into_client_request()
            .unwrap();
        // Le visiteur tente aussi de se faire passer pour quelqu'un d'autre.
        let headers = req.headers_mut();
        let forwarded = format!("198.51.100.1, {address}");
        headers.insert("X-Forwarded-For", forwarded.parse().unwrap());
        headers.insert("X-Zogmate-Visitor", "198.51.100.1".parse().unwrap());
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let (mut ws, _) = tokio_tungstenite::client_async(req, tcp).await.unwrap();
        // Chaque pseudo a sa propre identité de navigateur.
        let secret: String = nick.chars().cycle().take(64).collect();
        let hello = serde_json::json!({ "nickname": nick, "password": null, "secret": secret });
        ws.send(Message::text(hello.to_string())).await.unwrap();
        loop {
            let msg = tokio::time::timeout(Duration::from_secs(10), ws.next())
                .await
                .expect("délai dépassé")
                .expect("flux fermé")
                .unwrap();
            let Message::Text(text) = msg else { continue };
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            if let Some(w) = v.get("Welcome") {
                return Ok((ws, w["your_id"].as_u64().unwrap() as u32));
            }
            if let Some(r) = v.get("Rejected") {
                return Err(r["reason"].as_str().unwrap().to_string());
            }
        }
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let options = Options {
            allow_private: true,
            ..Default::default()
        };
        tokio::spawn(gateway::serve(listener, options));

        // Une connexion par adresse : la deuxième depuis la même est refusée,
        // un visiteur venu d'ailleurs entre.
        let (_bob, bob_id) = enter(port, &srv, "192.0.2.7", "Bob").await.unwrap();
        let refused = enter(port, &srv, "192.0.2.7", "Bis").await.err().unwrap();
        assert!(refused.contains("trop de connexions"), "{refused}");
        let (mut carol, _) = enter(port, &srv, "192.0.2.8", "Carol").await.unwrap();

        // Bannir Bob bannit son adresse, même avec une nouvelle identité...
        alice.s.msg(ClientMsg::Ban {
            client: bob_id,
            reason: "essai".into(),
            minutes: None,
        });
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        let banned = loop {
            let reason = enter(port, &srv, "192.0.2.7", "Bobby").await.err();
            match reason {
                Some(r) if r.contains("banni") => break r,
                _ => assert!(tokio::time::Instant::now() < deadline, "{reason:?}"),
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert!(banned.contains("essai"), "{banned}");

        // ... et personne d'autre : ni ceux qui sont là, ni ceux qui arrivent.
        let (_dave, dave_id) = enter(port, &srv, "192.0.2.9", "Dave").await.unwrap();
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let msg = carol.next().await.expect("Carol déconnectée").unwrap();
                assert!(!msg.is_close(), "Carol déconnectée");
                if let Message::Text(text) = msg {
                    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                    let joined = v.get("ClientJoined").map(|c| c.to_string());
                    if joined.is_some_and(|c| c.contains(&format!("\"id\":{dave_id}"))) {
                        break;
                    }
                }
            }
        })
        .await
        .expect("Carol ne voit pas arriver Dave");
    });
}

fn say_in(c: &Client, target: ChatTarget, text: &str) -> u64 {
    c.s.msg(ClientMsg::Chat {
        target,
        text: text.into(),
        file: None,
    });
    wait(&c.s, "écho du message", |ev| match ev {
        Event::Server(ServerMsg::Chat(m)) if m.text == text => Some(m.id),
        Event::Server(ServerMsg::Error { message }) => panic!("refusé : {message}"),
        _ => None,
    })
}

fn edited(c: &Client, id: u64) -> String {
    wait(&c.s, "message modifié", |ev| match ev {
        Event::Server(ServerMsg::MessageEdited { id: i, text }) if i == id => Some(text),
        _ => None,
    })
}

fn pins(c: &Client, place: Option<u32>) -> Vec<(u64, String)> {
    wait(&c.s, "messages épinglés", |ev| match ev {
        Event::Server(ServerMsg::Pins { channel, messages }) if channel == place => {
            Some(messages.into_iter().map(|m| (m.id, m.text)).collect())
        }
        _ => None,
    })
}

fn extras(
    c: &Client,
) -> (
    Option<zogmate_proto::Banner>,
    Vec<zogmate_proto::ChannelExtra>,
) {
    wait(&c.s, "personnalisation", |ev| match ev {
        Event::Server(ServerMsg::Extras {
            banner, channels, ..
        }) => Some((banner, channels)),
        _ => None,
    })
}

#[test]
fn editing_messages_and_nickname() {
    let srv = server("edit", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");

    let id = say(&alice, "rdv a 20h");
    bob.s.msg(ClientMsg::EditMessage {
        id,
        text: "piraté".into(),
    });
    assert!(refusal(&bob).contains("tes propres messages"));
    alice.s.msg(ClientMsg::EditMessage {
        id,
        text: "rdv à 21h".into(),
    });
    assert_eq!(edited(&bob, id), "rdv à 21h");
    alice.s.msg(ClientMsg::EditMessage {
        id,
        text: "  ".into(),
    });
    assert!(refusal(&alice).contains("vide"));

    // Message privé : seul le destinataire est prévenu.
    let dm = say_in(&alice, ChatTarget::Client(bob.me), "secret");
    alice.s.msg(ClientMsg::EditMessage {
        id: dm,
        text: "corrigé".into(),
    });
    assert_eq!(edited(&bob, dm), "corrigé");

    // Pseudo changé sans se reconnecter ; un pseudo pris est refusé.
    alice.s.msg(ClientMsg::SetNickname {
        nickname: "bob".into(),
    });
    assert!(refusal(&alice).contains("déjà pris"));
    alice.s.msg(ClientMsg::SetNickname {
        nickname: "Alicia 🦊".into(),
    });
    let name = wait(&bob.s, "nouveau pseudo", |ev| match ev {
        Event::Server(ServerMsg::ClientUpdated(c)) if c.id == alice.me => Some(c.nickname),
        _ => None,
    });
    assert_eq!(name, "Alicia 🦊");

    // Un nouvel arrivant voit le texte corrigé, signalé comme modifié.
    let carol = connect_as(&srv, "Carol", None, TransmitMode::Vad);
    let history = wait(&carol, "historique", |ev| match ev {
        Event::Server(ServerMsg::History { messages, .. }) => Some(messages),
        _ => None,
    });
    assert_eq!(history[0].text, "rdv à 21h");
    let ids = wait(&carol, "messages modifiés", |ev| match ev {
        Event::Server(ServerMsg::Edited { ids }) => Some(ids),
        _ => None,
    });
    assert_eq!(ids, [id]);
}

#[test]
fn reading_a_channel_without_joining() {
    let srv = server("read", |_| {});
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    let mut bob = join(&srv, "Bob");
    let other = alice.channel + 1;

    // On n'écrit pas dans un canal qu'on n'a pas ouvert.
    alice.s.msg(ClientMsg::Chat {
        target: ChatTarget::Channel(other),
        text: "?".into(),
        file: None,
    });
    assert!(refusal(&alice).contains("dans ce canal"));

    move_to(&mut bob, other);
    say(&bob, "ici Bob");
    // Alice, qui ne lit pas, sait seulement qu'il s'y passe quelque chose.
    let active = wait(&alice.s, "activité", |ev| match ev {
        Event::Server(ServerMsg::Activity { channel }) => Some(channel),
        _ => None,
    });
    assert_eq!(active, other);
    alice.s.msg(ClientMsg::ReadChannel {
        channel: other,
        open: true,
        password: None,
    });
    let history = wait(&alice.s, "historique", |ev| match ev {
        Event::Server(ServerMsg::History { channel, messages }) if channel == other => {
            Some(messages)
        }
        _ => None,
    });
    assert_eq!(history.len(), 1);
    // Elle y répond sans avoir changé de canal, et Bob le lit.
    say_in(&alice, ChatTarget::Channel(other), "réponse d'Alice");
    wait(&bob.s, "réponse", |ev| match ev {
        Event::Server(ServerMsg::ClientMoved { .. }) => panic!("personne n'a bougé"),
        Event::Server(ServerMsg::Chat(m)) if m.text == "réponse d'Alice" => Some(()),
        _ => None,
    });
    assert!(bob.s.controls.rx_packets.load(Ordering::Relaxed) < 1_000);

    // Fermé : plus rien n'arrive.
    alice.s.msg(ClientMsg::ReadChannel {
        channel: other,
        open: false,
        password: None,
    });
    std::thread::sleep(Duration::from_millis(200));
    say(&bob, "tu es là ?");
    wait(&alice.s, "simple activité", |ev| match ev {
        Event::Server(ServerMsg::Chat(m)) if m.text == "tu es là ?" => {
            panic!("le canal est fermé")
        }
        Event::Server(ServerMsg::Activity { .. }) => Some(()),
        _ => None,
    });

    // Un canal protégé demande son mot de passe.
    let carol = join(&srv, "Carol");
    alice.s.msg(ClientMsg::EditChannel {
        channel: other,
        name: "Secret".into(),
        topic: String::new(),
        password: Some("sésame".into()),
        keep_password: false,
        max_clients: None,
    });
    wait(&carol.s, "canal protégé", |ev| match ev {
        Event::Server(ServerMsg::ChannelUpdated(c)) if c.has_password => Some(()),
        _ => None,
    });
    let read = |password: Option<&str>| {
        carol.s.msg(ClientMsg::ReadChannel {
            channel: other,
            open: true,
            password: password.map(Into::into),
        })
    };
    read(None);
    assert!(refusal(&carol).contains("mot de passe"));
    read(Some("sésame"));
    let history = wait(&carol.s, "historique protégé", |ev| match ev {
        Event::Server(ServerMsg::History { messages, .. }) if !messages.is_empty() => {
            Some(messages)
        }
        _ => None,
    });
    // Le canal a été renommé : son historique l'a suivi.
    assert_eq!(history.len(), 3);
    // Changer le mot de passe ferme la lecture aux personnes de l'extérieur.
    alice.s.msg(ClientMsg::EditChannel {
        channel: other,
        name: "Secret".into(),
        topic: String::new(),
        password: Some("autre".into()),
        keep_password: false,
        max_clients: None,
    });
    wait(&carol.s, "lecture terminée", |ev| match ev {
        Event::Server(ServerMsg::ReadEnded { channel }) => Some(channel),
        _ => None,
    });
}

#[test]
fn pins_links_and_text_channels() {
    let srv = server("pins", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    become_admin(&srv, &alice);
    let discussion = alice.channel + 1;

    // Épingler demande un droit.
    let id = say(&alice, "règles du salon");
    bob.s.msg(ClientMsg::PinMessage { id, pinned: true });
    assert!(refusal(&bob).contains("épingler"));
    alice.s.msg(ClientMsg::PinMessage { id, pinned: true });
    let here = Some(alice.channel);
    while pins(&bob, here).is_empty() {}
    // Modifier le message met à jour sa copie épinglée.
    alice.s.msg(ClientMsg::EditMessage {
        id,
        text: "règles du salon, v2".into(),
    });
    assert_eq!(pins(&bob, here), [(id, "règles du salon, v2".to_string())]);

    // Un message du tchat global s'épingle aussi.
    let global = say_in(&alice, ChatTarget::Server, "bienvenue à tous");
    alice.s.msg(ClientMsg::PinMessage {
        id: global,
        pinned: true,
    });
    let list = loop {
        let list = pins(&bob, None);
        if !list.is_empty() {
            break list;
        }
    };
    assert_eq!(list[0].0, global);

    // Lien vers un message : on sait où il est et ce qu'il dit.
    let find = |c: &Client, id: u64| {
        c.s.msg(ClientMsg::FindMessage { id });
        wait(&c.s, "message retrouvé", |ev| match ev {
            Event::Server(ServerMsg::Found { id: i, message }) if i == id => Some(message),
            _ => None,
        })
    };
    let found = find(&bob, id).expect("visible");
    assert_eq!(found.target, ChatTarget::Channel(alice.channel));
    assert_eq!(found.text, "règles du salon, v2");
    assert!(find(&bob, 999_999).is_none());
    // Un message privé ne se retrouve pas par son numéro.
    let dm = say_in(&alice, ChatTarget::Client(alice.me), "note à moi-même");
    assert!(find(&bob, dm).is_none());

    // Canal textuel : ses occupants reviennent à l'accueil, personne n'y entre.
    let mut bob = bob;
    move_to(&mut bob, discussion);
    alice.s.msg(ClientMsg::SetChannelExtra {
        channel: alice.channel,
        text_only: true,
        banner: None,
    });
    assert!(refusal(&alice).contains("accueil"));
    alice.s.msg(ClientMsg::SetChannelExtra {
        channel: discussion,
        text_only: true,
        banner: None,
    });
    let back = wait(&bob.s, "retour à l'accueil", |ev| match ev {
        Event::Server(ServerMsg::ClientMoved { id, channel }) if id == bob.me => Some(channel),
        _ => None,
    });
    assert_eq!(back, alice.channel);
    bob.s.msg(ClientMsg::JoinChannel {
        channel: discussion,
        password: None,
    });
    assert!(refusal(&bob).contains("textuel"));
    bob.s.msg(ClientMsg::ReadChannel {
        channel: discussion,
        open: true,
        password: None,
    });
    let written = say_in(&bob, ChatTarget::Channel(discussion), "on peut y écrire");

    // Créer directement un canal textuel, avec un émoji dans le nom.
    alice.s.msg(ClientMsg::CreateTextChannel {
        name: "📣 annonces".into(),
        parent: None,
        password: None,
    });
    let (_, list) = loop {
        let e = extras(&bob);
        if e.1.len() == 2 {
            break e;
        }
    };
    assert!(list.iter().all(|c| c.text_only));

    // Bannières : une image et un lien sûr, sinon refus.
    let source = srv.dir.join("banniere.png");
    image::RgbaImage::from_pixel(64, 16, image::Rgba([255, 80, 43, 255]))
        .save(&source)
        .unwrap();
    alice.s.send(Command::Upload {
        kind: Deposit::Banner,
        path: source,
    });
    let file = wait(&alice.s, "bannière déposée", |ev| match ev {
        Event::Deposited { file, .. } => Some(file),
        _ => None,
    });
    let banner = |link: &str| {
        Some(zogmate_proto::BannerRef {
            file: file.id.clone(),
            link: link.into(),
        })
    };
    alice.s.msg(ClientMsg::SetServerBanner {
        banner: banner("javascript:alert(1)"),
    });
    assert!(refusal(&alice).contains("https"));
    bob.s.msg(ClientMsg::SetServerBanner {
        banner: banner("https://zogma.club"),
    });
    assert!(refusal(&bob).contains("modifier le serveur"));
    alice.s.msg(ClientMsg::SetServerBanner {
        banner: banner("https://zogma.club"),
    });
    let (server_banner, _) = extras(&bob);
    assert_eq!(server_banner.unwrap().link, "https://zogma.club");
    alice.s.msg(ClientMsg::SetChannelExtra {
        channel: discussion,
        text_only: true,
        banner: banner(""),
    });
    assert!(extras(&bob).1.iter().any(|c| c.banner.is_some()));

    // Déplacer le canal garde son historique ; tout survit à un redémarrage.
    alice.s.msg(ClientMsg::MoveChannel {
        channel: discussion,
        parent: Some(alice.channel + 2),
        before: None,
    });
    wait(&bob.s, "canal déplacé", |ev| match ev {
        Event::Server(ServerMsg::ChannelUpdated(c)) if c.id == discussion && c.parent.is_some() => {
            Some(())
        }
        _ => None,
    });
    drop(alice);
    drop(bob);
    let srv = restart(srv);
    let carol = connect_as(&srv, "Carol", None, TransmitMode::Vad);
    let channels = welcome_channels(&carol);
    let carol = Client {
        s: carol,
        me: 0,
        channel: 0,
        identity: String::new(),
    };
    let (server_banner, list) = extras(&carol);
    assert!(server_banner.is_some());
    assert_eq!(list.len(), 2);
    assert_eq!(pins(&carol, None).len(), 1);
    let accueil = channels.iter().find(|c| c.name == "Accueil").unwrap().id;
    assert_eq!(pins(&carol, Some(accueil)).len(), 1);
    let found = find(&carol, written).expect("archivé");
    let moved = channels.iter().find(|c| c.name == "Discussion").unwrap();
    assert_eq!(found.target, ChatTarget::Channel(moved.id));
}

/// Attend un message du serveur qui convient.
fn hear<T>(c: &Client, what: &str, mut f: impl FnMut(ServerMsg) -> Option<T>) -> T {
    wait(&c.s, what, |ev| match ev {
        Event::Server(m) => f(m),
        _ => None,
    })
}

fn deposit(c: &Client, kind: Deposit, path: PathBuf) -> String {
    c.s.send(Command::Upload { kind, path });
    wait(&c.s, "fichier déposé", |ev| match ev {
        Event::Deposited { file, .. } => Some(file.id),
        Event::TransferFailed { error, .. } => panic!("{error}"),
        _ => None,
    })
}

fn poke(from: &Client, to: &Client) {
    from.s.msg(ClientMsg::Poke {
        client: to.me,
        message: String::new(),
        voice: 0,
    });
}

#[test]
fn profiles_and_channel_descriptions() {
    let srv = server("profils", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    become_admin(&srv, &alice);

    // Image et texte de profil, vus par les autres et gardés.
    let image = srv.dir.join("moi.png");
    image::RgbImage::from_pixel(64, 64, image::Rgb([200, 40, 40]))
        .save(&image)
        .unwrap();
    let avatar = deposit(&alice, Deposit::Avatar, image);
    alice.s.msg(ClientMsg::SetProfile {
        avatar: Some(avatar.clone()),
        about: "  Bonjour\u{7} !  ".into(),
    });
    let mine = |m: ServerMsg| match m {
        ServerMsg::Profiles(p) => p.into_iter().find(|p| !p.about.is_empty()),
        _ => None,
    };
    let seen = hear(&bob, "profil", mine);
    assert_eq!(seen.about, "Bonjour !");
    assert_eq!(seen.avatar.as_ref().map(|f| &f.id), Some(&avatar));
    bob.s.msg(ClientMsg::GetPresence { client: alice.me });
    let (connected, idle) = hear(&bob, "présence", |m| match m {
        ServerMsg::Presence {
            client,
            connected,
            idle,
        } if client == alice.me => Some((connected, idle)),
        _ => None,
    });
    assert!(connected < 20 && idle <= connected);

    // Description d'un canal : l'administrateur seulement.
    let about = |c: &Client| {
        c.s.msg(ClientMsg::SetChannelAbout {
            channel: alice.channel,
            about: "Le salon".into(),
        })
    };
    about(&bob);
    assert!(refusal(&bob).contains("régler ce canal"));
    about(&alice);
    let is_about = |m: ServerMsg| match m {
        ServerMsg::ChannelAbout { channel, about } if channel == alice.channel => Some(about),
        _ => None,
    };
    assert_eq!(hear(&bob, "description", is_about), "Le salon");

    // La plus longue permise passe en entier, même en émojis ; le reste est coupé.
    let long = "🔥".repeat(zogmate_proto::MAX_CHANNEL_ABOUT);
    alice.s.msg(ClientMsg::SetChannelAbout {
        channel: alice.channel,
        about: format!("{long}Z"),
    });
    assert!(hear(&bob, "longue description", is_about) == long);

    // Tout est là pour qui arrive après un redémarrage.
    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    assert_eq!(hear(&carol, "profil gardé", mine), seen);
    let text = hear(&carol, "description gardée", |m| match m {
        ServerMsg::ChannelAbout { about, .. } => Some(about),
        _ => None,
    });
    assert!(text == long);
}

#[test]
fn locked_and_quiet_channels() {
    let srv = server("regles", |_| {});
    let alice = join(&srv, "Alice");
    let mut bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    become_admin(&srv, &alice);
    let other = alice.channel + 1;
    let rule = |c: &Client, channel, quiet, lock: Option<Vec<u8>>| {
        c.s.msg(ClientMsg::SetChannelRule(ChannelRule {
            channel,
            quiet,
            lock,
        }))
    };
    let rules = |c: &Client| {
        hear(c, "règles", |m| match m {
            ServerMsg::ChannelRules(r) => Some(r),
            _ => None,
        })
    };
    let enter = |c: &Client| {
        c.s.msg(ClientMsg::JoinChannel {
            channel: other,
            password: None,
        })
    };

    // On ne poke pas quelqu'un qui partage son écran.
    bob.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        ..Default::default()
    }));
    hear(&carol, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == bob.me && c.sharing => Some(()),
        _ => None,
    });
    poke(&carol, &bob);
    assert!(refusal(&carol).contains("partage son écran"));
    bob.s.send(Command::StopShare);
    hear(&carol, "fin du partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == bob.me && !c.sharing => Some(()),
        _ => None,
    });

    // Un membre ne change pas les règles ; l'accueil ne se verrouille pas.
    rule(&bob, other, true, None);
    refusal(&bob);
    rule(&alice, alice.channel, false, Some(vec![1]));
    assert!(refusal(&alice).contains("accueil"));

    // « Ne pas déranger » : pas de poke venu d'ailleurs, même d'un administrateur.
    move_to(&mut bob, other);
    rule(&alice, other, true, None);
    assert!(rules(&carol).last().unwrap().quiet);
    std::thread::sleep(Duration::from_millis(3200));
    poke(&carol, &bob);
    assert!(refusal(&carol).contains("Ne pas déranger"));
    poke(&alice, &bob);
    assert!(refusal(&alice).contains("Ne pas déranger"));

    // Verrouillé : ni entrer ni lire, sauf rôle suffisant. Bob y reste.
    rule(&alice, other, true, Some(vec![1]));
    assert_eq!(rules(&carol).last().unwrap().lock, Some(vec![1]));
    enter(&carol);
    assert!(refusal(&carol).contains("canal est verrouillé"));
    carol.s.msg(ClientMsg::ReadChannel {
        channel: other,
        open: true,
        password: None,
    });
    assert!(refusal(&carol).contains("canal est verrouillé"));
    set_role(&alice, &carol, Role::Moderator);
    enter(&carol);
    let moved = |who: ClientId| {
        move |m: ServerMsg| match m {
            ServerMsg::ClientMoved { id, channel } if id == who => Some(channel),
            _ => None,
        }
    };
    assert_eq!(hear(&bob, "Carol entre", moved(carol.me)), other);
    // Dans le même canal, le poke passe.
    std::thread::sleep(Duration::from_millis(3200));
    poke(&carol, &bob);
    hear(&bob, "poke", |m| match m {
        ServerMsg::Poke { from, .. } if from == carol.me => Some(()),
        _ => None,
    });

    // Les règles restent après un redémarrage.
    drop((alice.s, bob.s, carol.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let dave = join(&srv, "Dave");
    let kept = rules(&dave);
    assert!(kept.len() == 1 && kept[0].quiet && kept[0].lock == Some(vec![1]));
}

#[test]
fn duplicated_roles() {
    let srv = server("roles", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    become_admin(&srv, &alice);
    let settings = settings_of(&alice);
    let copy = |id| {
        let mut r = CustomRole {
            id,
            base: Role::Moderator,
            style: settings.roles[1].clone(),
            perms: settings.moderator,
        };
        r.style.name = "Animateur".into();
        r.perms.ban = false;
        r.perms.manage_channels = true;
        r
    };
    let set = |c: &Client, roles| c.s.msg(ClientMsg::SetCustomRoles { roles });
    set(&bob, vec![copy(10)]);
    refusal(&bob);
    // Un numéro réservé ou en double est écarté.
    set(&alice, vec![copy(10), copy(2), copy(10)]);
    let roles = hear(&bob, "rôles", |m| match m {
        ServerMsg::CustomRoles(r) if !r.is_empty() => Some(r),
        _ => None,
    });
    assert_eq!(roles, vec![copy(10)]);

    alice.s.msg(ClientMsg::AssignRole {
        client: bob.me,
        role: 10,
    });
    let perms = |c: &Client| {
        hear(c, "droits", |m| match m {
            ServerMsg::Permissions(p) => Some(p),
            _ => None,
        })
    };
    let p = perms(&bob);
    assert!(p.kick && !p.ban && p.manage_channels);
    let key_of_bob = |c: &Client| {
        hear(c, "rôle de Bob", |m| match m {
            ServerMsg::RoleKeys(k) => k.first().map(|k| k.1),
            _ => None,
        })
    };
    assert_eq!(key_of_bob(&alice), 10);

    // Il est gardé d'une connexion à l'autre et après un redémarrage.
    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let alice = join(&srv, "Alice");
    let s = connect_as(&srv, "Bob", None, TransmitMode::Continuous);
    let (me, p) = wait(&s, "bienvenue", |ev| match ev {
        Event::Server(ServerMsg::Welcome {
            your_id,
            permissions,
            clients,
            ..
        }) => {
            // Une version plus ancienne verrait son rôle de base.
            let me = clients.iter().find(|c| c.id == your_id).unwrap();
            assert_eq!(me.role, Role::Moderator);
            Some((your_id, permissions))
        }
        _ => None,
    });
    let bob = Client {
        s,
        me,
        channel: 0,
        identity: String::new(),
    };
    assert!(p.manage_channels && !p.ban);
    assert_eq!(key_of_bob(&alice), 10);

    // Supprimé, il rend le rôle de base.
    alice.s.msg(ClientMsg::SetCustomRoles { roles: vec![] });
    let p = perms(&bob);
    assert!(p.ban && !p.manage_channels);
}

#[test]
fn idle_people_move_to_the_afk_channel() {
    let srv = server("afk", |_| {});
    let quiet = |nick: &str| {
        let s = connect_as(&srv, nick, None, TransmitMode::PushToTalk);
        let me = wait(&s, "bienvenue", |ev| match ev {
            Event::Server(ServerMsg::Welcome { your_id, .. }) => Some(your_id),
            _ => None,
        });
        Client {
            s,
            me,
            channel: 0,
            identity: String::new(),
        }
    };
    let alice = quiet("Alice");
    let bob = quiet("Bob");
    let carol = quiet("Carol");
    become_admin(&srv, &alice);
    let afk = |c: &Client, minutes| {
        c.s.msg(ClientMsg::SetAfk {
            minutes,
            channel: None,
        })
    };
    afk(&bob, 30);
    refusal(&bob);
    // Sans canal désigné, un canal « AFK » est créé.
    afk(&alice, 30);
    let channel = hear(&bob, "réglage AFK", |m| match m {
        ServerMsg::Afk {
            minutes: 30,
            channel,
        } => channel,
        _ => None,
    });
    // Carol partage son écran, Alice vient de bouger sa souris.
    carol.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        ..Default::default()
    }));
    hear(&bob, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == carol.me && c.sharing => Some(()),
        _ => None,
    });
    std::thread::sleep(Duration::from_millis(1200));
    alice.s.msg(ClientMsg::Active);
    std::thread::sleep(Duration::from_millis(200));
    srv.server.move_idle(Duration::from_secs(1));
    let moved = hear(&bob, "déplacement", |m| match m {
        ServerMsg::ClientMoved { id, channel } => Some((id, channel)),
        _ => None,
    });
    assert_eq!(moved, (bob.me, channel));
    let note = hear(&bob, "explication", |m| match m {
        ServerMsg::Notice { message } => Some(message),
        _ => None,
    });
    assert!(note.contains("AFK") && note.contains("30 min"), "{note}");
    let there: Vec<_> = srv
        .server
        .snapshot()
        .into_iter()
        .filter(|(_, ch)| ch == "AFK")
        .map(|(c, _)| c.id)
        .collect();
    assert_eq!(there, [bob.me], "Alice et Carol n'ont pas bougé");
}

/// La flamme d'une personne inactive s'endort chez tout le monde, et se réveille
/// dès qu'elle bouge. Partager son écran garde éveillé.
#[test]
fn idle_people_fall_asleep() {
    let srv = server("endormis", |_| {});
    let quiet = |nick: &str| {
        let s = connect_as(&srv, nick, None, TransmitMode::PushToTalk);
        let me = wait(&s, "bienvenue", |ev| match ev {
            Event::Server(ServerMsg::Welcome { your_id, .. }) => Some(your_id),
            _ => None,
        });
        Client {
            s,
            me,
            channel: 0,
            identity: String::new(),
        }
    };
    let asleep = |c: &Client| {
        hear(c, "endormis", |m| match m {
            ServerMsg::Asleep(list) => Some(list),
            _ => None,
        })
    };
    let alice = quiet("Alice");
    let bob = quiet("Bob");
    let carol = quiet("Carol");
    assert!(asleep(&alice).is_empty(), "personne ne dort au départ");
    carol.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        ..Default::default()
    }));
    hear(&alice, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == carol.me && c.sharing => Some(()),
        _ => None,
    });
    std::thread::sleep(Duration::from_millis(1200));
    alice.s.msg(ClientMsg::Active);
    std::thread::sleep(Duration::from_millis(200));
    // Cinq minutes ne sont pas passées.
    srv.server.sweep_idle();
    srv.server.sleep_idle(Duration::from_secs(1));
    assert_eq!(asleep(&alice), [bob.me]);
    // Qui arrive ensuite le sait aussi.
    let dave = quiet("Dave");
    assert_eq!(asleep(&dave), [bob.me]);
    bob.s.msg(ClientMsg::Active);
    assert!(asleep(&alice).is_empty(), "un geste réveille");
}

/// Les personnes inactives sont déconnectées pour de bon, sauf celles qui
/// partagent leur écran, en regardent un ou se servent de leur appareil.
#[test]
fn idle_people_are_disconnected() {
    let srv = server("inactifs", |_| {});
    let quiet = |nick: &str| {
        let s = connect_as(&srv, nick, None, TransmitMode::PushToTalk);
        let me = wait(&s, "bienvenue", |ev| match ev {
            Event::Server(ServerMsg::Welcome { your_id, .. }) => Some(your_id),
            _ => None,
        });
        Client {
            s,
            me,
            channel: 0,
            identity: String::new(),
        }
    };
    let alice = quiet("Alice");
    let bob = quiet("Bob");
    let carol = quiet("Carol");
    let dave = quiet("Dave");
    let setting = |c: &Client| {
        hear(c, "réglage", |m| match m {
            ServerMsg::IdleKick(minutes) => Some(minutes),
            _ => None,
        })
    };
    assert_eq!(setting(&bob), 0, "désactivé au départ");
    become_admin(&srv, &alice);
    bob.s.msg(ClientMsg::SetIdleKick(60));
    refusal(&bob);
    alice.s.msg(ClientMsg::SetIdleKick(60));
    assert_eq!(setting(&bob), 60);

    // Carol partage son écran, Dave le regarde, Alice bouge sa souris.
    carol.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        ..Default::default()
    }));
    hear(&dave, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == carol.me && c.sharing => Some(()),
        _ => None,
    });
    dave.s.msg(ClientMsg::ScreenWatch {
        client: carol.me,
        watch: true,
    });
    hear(&alice, "spectateur", |m| match m {
        ServerMsg::Viewers { viewers, .. } if viewers == [dave.me] => Some(()),
        _ => None,
    });
    // Personne n'est inactif depuis une heure.
    srv.server.sweep_idle();
    assert_eq!(srv.server.client_count(), 4);

    std::thread::sleep(Duration::from_millis(1200));
    alice.s.msg(ClientMsg::Active);
    std::thread::sleep(Duration::from_millis(200));
    srv.server.kick_idle(Duration::from_secs(1));
    let (reason, lost) = wait(&bob.s, "déconnexion", |ev| match ev {
        Event::Disconnected { reason, lost } => Some((reason, lost)),
        _ => None,
    });
    assert_eq!(reason, "inactivité de 60 min");
    assert!(!lost, "l'application ne revient pas d'elle-même");
    let left = hear(&alice, "départ", |m| match m {
        ServerMsg::ClientLeft { id, reason } => Some((id, reason)),
        _ => None,
    });
    assert_eq!(left, (bob.me, reason));
    let mut there: Vec<_> = srv.server.snapshot().iter().map(|(c, _)| c.id).collect();
    there.sort();
    assert_eq!(there, [alice.me, carol.me, dave.me]);
}

/// Canal sans messages ou sans voix : les membres sont refusés, ceux qui
/// gèrent les canaux écrivent encore, et un chuchotement passe toujours.
#[test]
fn channels_without_messages_or_voice() {
    let srv = server("silences", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    become_admin(&srv, &alice);
    alice.s.controls.muted.store(true, Ordering::Relaxed);
    carol.s.controls.muted.store(true, Ordering::Relaxed);
    let home = alice.channel;
    let silence = |c: &Client, text, voice| {
        c.s.msg(ClientMsg::SetChannelSilence(ChannelSilence {
            channel: home,
            text,
            voice,
        }))
    };
    let silences = |c: &Client| {
        hear(c, "interdictions", |m| match m {
            ServerMsg::ChannelSilences(s) if !s.is_empty() => Some(s),
            _ => None,
        })
    };
    let write = |c: &Client, text: &str| {
        c.s.msg(ClientMsg::Chat {
            target: ChatTarget::Channel(home),
            text: text.into(),
            file: None,
        })
    };

    // Un membre ne décide pas de ces règles.
    silence(&bob, true, true);
    refusal(&bob);
    let before = say(&bob, "avant");
    std::thread::sleep(Duration::from_millis(300));
    assert!(received_during(&carol, 400) > 5, "Carol entend Bob");

    silence(&alice, true, true);
    let now = silences(&carol);
    assert!(now.len() == 1 && now[0].text && now[0].voice);
    write(&bob, "après");
    assert!(refusal(&bob).contains("messages"));
    bob.s.msg(ClientMsg::EditMessage {
        id: before,
        text: "changé".into(),
    });
    assert!(refusal(&bob).contains("messages"));
    write(&alice, "annonce");
    hear(&carol, "annonce", |m| match m {
        ServerMsg::Chat(m) if m.text == "annonce" => Some(()),
        ServerMsg::Chat(m) => panic!("message inattendu : {}", m.text),
        _ => None,
    });

    // Personne n'entend Bob, sauf celle à qui il chuchote.
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(received_during(&carol, 400), 0, "la voix est coupée");
    session::whisper(&bob.s.controls, &bob.s.sender(), Some(carol.me));
    std::thread::sleep(Duration::from_millis(200));
    bob.s.controls.whisper.want(carol.me);
    std::thread::sleep(Duration::from_millis(300));
    assert!(received_during(&carol, 400) > 5, "le chuchotement passe");
    assert_eq!(received_during(&alice, 400), 0, "Carol seule l'entend");

    // Gardé après un redémarrage.
    drop((alice.s, bob.s, carol.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let dave = join(&srv, "Dave");
    let kept = silences(&dave);
    assert!(kept.len() == 1 && kept[0].text && kept[0].voice);
}

/// Les voix du canal ne partent avec un partage que si celui qui partage le
/// veut, et seulement vers ceux qui le regardent d'ailleurs.
#[test]
fn a_share_carries_the_voices_of_its_channel_on_request() {
    let srv = server("sharevoices", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let mut carol = join(&srv, "Carol");
    let mut dave = join(&srv, "Dave");
    let away = carol.channel + 1;
    move_to(&mut carol, away);
    move_to(&mut dave, away);
    // Personne ne parle : seuls Alice et Bob rouvriront leur micro.
    for c in [&carol, &dave] {
        c.s.controls.muted.store(true, Ordering::Relaxed);
    }
    bob.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        fps: 10,
        ..Default::default()
    }));
    hear(&carol, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == bob.me && c.sharing => Some(()),
        _ => None,
    });
    carol.s.send(Command::Watch(bob.me));
    let speaking = |c: &Client| c.s.controls.speaking.lock().unwrap().clone();
    let until = |wanted: &[ClientId], what: &str| {
        let wanted: std::collections::HashSet<_> = wanted.iter().copied().collect();
        let start = Instant::now();
        while speaking(&carol) != wanted {
            assert!(start.elapsed() < Duration::from_secs(8), "{what}");
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    until(&[], "avant : rien");
    std::thread::sleep(Duration::from_millis(600));
    until(&[], "les voix ne partent pas d'office");

    bob.s.msg(ClientMsg::ShareVoices(true));
    // Ceux dont la voix part le savent.
    hear(&alice, "prévenue", |m| match m {
        ServerMsg::VoicedShares(l) => (l == [bob.me]).then_some(()),
        _ => None,
    });
    until(&[alice.me, bob.me], "les voix du canal");
    assert!(speaking(&dave).is_empty(), "Dave ne regarde pas");

    bob.s.msg(ClientMsg::ShareVoices(false));
    until(&[], "coupées en cours de partage");
    bob.s.msg(ClientMsg::ShareVoices(true));
    until(&[alice.me, bob.me], "remises");
    carol.s.send(Command::Unwatch(bob.me));
    until(&[], "plus de partage, plus de voix");
}

/// Son coupé, on n'entend plus que les voix du stream qu'on regarde : celles de son
/// canal, qu'on y soit, ou d'ailleurs si celui qui partage les emporte.
#[test]
fn a_cut_sound_leaves_the_voices_of_the_watched_share() {
    let srv = server("sonvoix", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let mut carol = join(&srv, "Carol");
    let mut dave = join(&srv, "Dave");
    let (home, away) = (carol.channel, carol.channel + 1);
    move_to(&mut dave, away);
    carol.s.controls.set_cut(false, true);
    carol.s.msg(ClientMsg::SetState {
        muted: true,
        deafened: true,
    });
    bob.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        fps: 10,
        ..Default::default()
    }));
    hear(&carol, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == bob.me && c.sharing => Some(()),
        _ => None,
    });
    let until = |c: &Client, wanted: &[ClientId], what: &str| {
        let wanted: std::collections::HashSet<_> = wanted.iter().copied().collect();
        let start = Instant::now();
        while *c.s.controls.speaking.lock().unwrap() != wanted {
            assert!(start.elapsed() < Duration::from_secs(8), "{what}");
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    until(&carol, &[], "son coupé, sans regarder");
    std::thread::sleep(Duration::from_millis(600));
    until(&carol, &[], "toujours rien");

    // Dans le canal du stream.
    carol.s.send(Command::Watch(bob.me));
    until(&carol, &[alice.me, bob.me], "les voix du stream");
    carol.s.send(Command::Unwatch(bob.me));
    until(&carol, &[], "plus de stream, plus de voix");

    // D'un autre canal : les voix du stream si Bob les emporte, jamais celles d'ici.
    move_to(&mut carol, away);
    carol.s.send(Command::Watch(bob.me));
    std::thread::sleep(Duration::from_millis(600));
    until(&carol, &[], "Bob n'emporte pas les voix");
    bob.s.msg(ClientMsg::ShareVoices(true));
    until(&carol, &[alice.me, bob.me], "les voix emportées, sans Dave");

    // Micro coupé, le streameur parle encore à ses spectateurs.
    move_to(&mut carol, home);
    carol.s.send(Command::Watch(bob.me));
    bob.s.controls.on_air.store(true, Ordering::Relaxed);
    bob.s.controls.muted.store(true, Ordering::Relaxed);
    bob.s.msg(ClientMsg::SetState {
        muted: true,
        deafened: false,
    });
    alice.s.controls.muted.store(true, Ordering::Relaxed);
    until(&carol, &[bob.me], "le streameur, micro coupé");
}

/// Ce que `c` sait des partages dont la portée a été choisie : ceux montrés à
/// tout le serveur, et ceux réservés à leur canal.
fn reaches(c: &Client, what: &str, open: &[&Client], narrow: &[&Client]) {
    let ids = |l: &[&Client]| l.iter().map(|c| c.me).collect::<Vec<_>>();
    let wanted = (ids(open), ids(narrow));
    hear(c, what, |m| match m {
        ServerMsg::ShareReaches { open, narrow } => {
            let open: Vec<ClientId> = open.iter().map(|s| s.sharer).collect();
            ((open, narrow) == wanted).then_some(())
        }
        _ => None,
    });
}

/// Ce partage, et lui seul, est montré à tout le serveur.
fn reached(c: &Client, sharer: ClientId) {
    hear(c, "portée du partage", |m| match m {
        ServerMsg::ShareReaches { open, .. } => {
            (open.len() == 1 && open[0].sharer == sharer).then_some(())
        }
        _ => None,
    });
}

fn share_to(c: &Client, reach: Reach, channel: u32) {
    c.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        fps: 20,
        reach: Some((reach, channel)),
        ..Default::default()
    }));
}

/// `c` reçoit-il les images de `sharer` ?
fn sees_images(c: &Client, sharer: ClientId) -> bool {
    let version = || {
        let screens = c.s.screens.lock().unwrap();
        screens.get(&sharer).map_or(0, |s| s.version)
    };
    let (from, start) = (version(), Instant::now());
    while start.elapsed() < Duration::from_secs(8) {
        if version() >= from + 3 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    false
}

/// Montré à tout le serveur depuis un canal privé, un partage dit qui partage et
/// rien d'autre : ni le canal, ni qui s'y trouve, ni leurs voix.
#[test]
fn a_share_for_everyone_from_a_hidden_channel() {
    let srv = server("pour-tous", |_| {});
    let mut alice = join(&srv, "Alice");
    let mut bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    become_admin(&srv, &alice);
    carol.s.controls.muted.store(true, Ordering::Relaxed);
    alice.s.msg(ClientMsg::CreatePrivateChannel {
        name: "Cachette".into(),
        parent: None,
        password: None,
        permanent: true,
        text_only: false,
        guests: vec![person(&bob, "Bob")],
    });
    let den = hear(&bob, "canal privé", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Cachette" => Some(c.id),
        _ => None,
    });
    move_to(&mut alice, den);
    move_to(&mut bob, den);
    overheard(&carol, 400);

    // Réservé au canal : dehors, rien ne l'apprend, et le demander ne donne rien.
    share_to(&alice, Reach::Channel, den);
    reaches(&bob, "réservé au canal", &[], &[&alice]);
    let traces = |all: Vec<ServerMsg>| -> Vec<String> {
        let all = all.into_iter().map(|m| format!("{m:?}"));
        all.filter(|m| m.contains("Alice") || m.contains("Cachette") || m.contains("Bob"))
            .collect()
    };
    assert_eq!(traces(overheard(&carol, 300)), [""; 0]);
    carol.s.send(Command::Watch(alice.me));
    refusal(&carol);

    // Ouvert à tous en cours de route : Carol lit le pseudo, sans le canal.
    alice.s.msg(ClientMsg::ShareVoices(true));
    alice.s.msg(ClientMsg::SetShareReach {
        reach: Reach::Server,
        channel: den,
    });
    let told = traces(overheard(&carol, 400));
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].starts_with("ShareReaches") && !told[0].contains("Bob"));
    carol.s.send(Command::Watch(alice.me));
    assert!(sees_images(&carol, alice.me), "vu sans voir son auteur");

    // De ce canal, elle n'entend qu'Alice, jamais Bob.
    let start = Instant::now();
    let speaking = || carol.s.controls.speaking.lock().unwrap().clone();
    while !speaking().contains(&alice.me) {
        assert!(start.elapsed() < Duration::from_secs(8), "la voix d'Alice");
        std::thread::sleep(Duration::from_millis(30));
    }
    for _ in 0..20 {
        assert!(!speaking().contains(&bob.me), "la voix de Bob est sortie");
        std::thread::sleep(Duration::from_millis(30));
    }
    assert_eq!(traces(overheard(&carol, 100)), [""; 0]);

    // Qui arrive ensuite le sait aussi.
    let dave = join(&srv, "Dave");
    reaches(&dave, "à l'arrivée", &[&alice], &[]);

    // Refermé, il s'arrête chez elle.
    alice.s.msg(ClientMsg::SetShareReach {
        reach: Reach::Channel,
        channel: den,
    });
    wait(&carol.s, "refermé", |ev| match ev {
        Event::Server(ServerMsg::ScreenEnded { sharer }) => (sharer == alice.me).then_some(()),
        _ => None,
    });
    carol.s.send(Command::Watch(alice.me));
    refusal(&carol);
}

/// Parti ailleurs, au canal AFK par exemple, on perd un partage réservé à son
/// canal. On sait alors déjà qu'on a bougé : c'est ce qui permet de dire pourquoi.
#[test]
fn leaving_the_channel_ends_a_share_kept_to_it() {
    let srv = server("reserve", |_| {});
    let (alice, bob) = (join(&srv, "Alice"), join(&srv, "Bob"));
    let (home, other) = (alice.channel, alice.channel + 1);
    share_to(&alice, Reach::Channel, home);
    reaches(&bob, "réservé au canal", &[], &[&alice]);
    bob.s.send(Command::Watch(alice.me));
    assert!(sees_images(&bob, alice.me));
    bob.s.msg(ClientMsg::JoinChannel {
        channel: other,
        password: None,
    });
    let mut moved = false;
    wait(&bob.s, "partage retiré", |ev| match ev {
        Event::Server(ServerMsg::ClientMoved { id, channel }) => {
            moved |= id == bob.me && channel == other;
            None
        }
        Event::Server(ServerMsg::ScreenEnded { sharer }) => (sharer == alice.me).then_some(()),
        _ => None,
    });
    assert!(moved, "le déplacement s'apprend avant la fin du partage");
}

/// Réservé à son canal, un partage ne se regarde plus d'ailleurs. Ouvert à tous,
/// il se referme quand son auteur arrive dans un canal fermé, ou que le sien se
/// ferme : ce n'est pas depuis là qu'il a choisi de se montrer.
#[test]
fn a_share_for_everyone_shuts_in_a_closed_channel() {
    let srv = server("portee", |_| {});
    let alice = join(&srv, "Alice");
    let mut bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    become_admin(&srv, &alice);
    let (home, other) = (alice.channel, alice.channel + 1);
    move_to(&mut bob, other);
    let watch = |what: &str| {
        carol.s.send(Command::Watch(bob.me));
        assert!(sees_images(&carol, bob.me), "{what}");
    };
    let ended = |what: &str| {
        hear(&carol, what, |m| match m {
            ServerMsg::ScreenEnded { sharer } => (sharer == bob.me).then_some(()),
            _ => None,
        })
    };
    let set = |reach, channel| bob.s.msg(ClientMsg::SetShareReach { reach, channel });

    share_to(&bob, Reach::Channel, other);
    reaches(&carol, "réservé au canal", &[], &[&bob]);
    carol.s.send(Command::Watch(bob.me));
    refusal(&carol);
    set(Reach::Server, other);
    reaches(&carol, "ouvert à tous", &[&bob], &[]);
    watch("d'un autre canal");

    // Son canal reçoit un mot de passe.
    let guard = |password: Option<&str>| {
        alice.s.msg(ClientMsg::EditChannel {
            channel: other,
            name: "Porte".into(),
            topic: String::new(),
            password: password.map(Into::into),
            keep_password: false,
            max_clients: None,
        })
    };
    guard(Some("sésame"));
    reaches(&carol, "refermé avec le canal", &[], &[&bob]);
    ended("coupé");

    // Il l'ouvre de nouveau, en le sachant fermé.
    set(Reach::Server, other);
    reaches(&carol, "rouvert exprès", &[&bob], &[]);
    watch("malgré le mot de passe");

    // Un choix fait dans l'autre canal, arrivé trop tard, ne compte pas ici.
    set(Reach::Server, home);
    reaches(&carol, "choix d'un autre canal", &[], &[&bob]);
    ended("coupé aussi");

    // Ouvert à tous depuis l'accueil, puis il entre dans le canal fermé.
    move_to(&mut bob, home);
    bob.s.msg(ClientMsg::SetShareReach {
        reach: Reach::Server,
        channel: home,
    });
    reaches(&carol, "ouvert depuis l'accueil", &[&bob], &[]);
    bob.s.msg(ClientMsg::JoinChannel {
        channel: other,
        password: Some("sésame".into()),
    });
    reaches(&carol, "refermé en entrant", &[], &[&bob]);
    bob.s.send(Command::StopShare);
    reaches(&carol, "fini", &[], &[]);
}

/// Micro coupé, une personne qui partage reste entendue de ses spectateurs, et
/// d'eux seuls.
#[test]
fn a_muted_streamer_is_heard_by_viewers_only() {
    let srv = server("streamvoice", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    for c in [&alice, &carol] {
        c.s.controls.muted.store(true, Ordering::Relaxed);
    }
    bob.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        fps: 10,
        ..Default::default()
    }));
    hear(&carol, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == bob.me && c.sharing => Some(()),
        _ => None,
    });
    let until = |who: &Client, heard: bool, what: &str| {
        let start = Instant::now();
        while who.s.controls.speaking.lock().unwrap().contains(&bob.me) != heard {
            assert!(start.elapsed() < Duration::from_secs(8), "{what}");
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    until(&alice, true, "micro ouvert : tout le canal");
    carol.s.send(Command::Watch(bob.me));
    bob.s.controls.muted.store(true, Ordering::Relaxed);
    bob.s.msg(ClientMsg::SetState {
        muted: true,
        deafened: false,
    });
    until(&alice, false, "micro coupé");
    until(&carol, false, "micro coupé, sans l'accord du streameur");
    bob.s.controls.on_air.store(true, Ordering::Relaxed);
    until(&carol, true, "la spectatrice");
    std::thread::sleep(Duration::from_millis(400));
    until(&alice, false, "Alice ne regarde pas");
    assert!(bob.s.controls.to_viewers.load(Ordering::Relaxed));
    // Le partage fini, plus rien ne part.
    bob.s.send(Command::StopShare);
    until(&carol, false, "partage terminé");
}

/// La durée des messages privés : le serveur transmet le choix de chacun, et
/// n'efface que les messages de celui qui le demande.
#[test]
fn private_messages_are_kept_by_agreement() {
    let srv = server("garde", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let tell = |from: &Client, to: ClientId, days: u16, forget: Vec<u64>| {
        from.s.msg(ClientMsg::KeepPrivate {
            client: to,
            days,
            forget,
        })
    };
    let told = |c: &Client| {
        hear(c, "durée annoncée", |m| match m {
            ServerMsg::KeepPrivate { from, days, forget } => Some((from, days, forget)),
            _ => None,
        })
    };
    tell(&alice, bob.me, 7, Vec::new());
    assert_eq!(told(&bob), (alice.me, 7, Vec::new()));
    tell(&bob, alice.me, 400, Vec::new());
    assert!(refusal(&bob).contains("invalide"));

    // Bob ne peut pas effacer le message d'Alice ; Alice, si.
    let id = say_in(&alice, ChatTarget::Client(bob.me), "secret");
    tell(&bob, alice.me, 7, vec![id]);
    assert_eq!(told(&alice), (bob.me, 7, vec![id]));
    // Même sans destinataire présent, le serveur efface ce qu'il en a.
    tell(&alice, 0, 0, vec![id]);
    let gone = hear(&bob, "effacement", |m| match m {
        ServerMsg::MessageDeleted { id } => Some(id),
        _ => None,
    });
    assert_eq!(gone, id);
    alice.s.msg(ClientMsg::DeleteMessage { id });
    assert!(refusal(&alice).contains("introuvable"));

    // Rien n'en reste dans les fichiers du serveur.
    let state = std::fs::read_dir(srv.dir.join("data")).unwrap().flatten();
    for f in state.filter(|f| f.path().is_file()) {
        let text = std::fs::read(f.path()).unwrap();
        assert!(!String::from_utf8_lossy(&text).contains("secret"));
    }
}

/// Le même compte sur deux PC : messages privés, suppressions, durées et
/// chuchotements arrivent aux deux.
#[test]
fn one_account_on_two_devices() {
    let srv = server("deux-pc", |_| {});
    let alice = join(&srv, "Alice");
    let (one, two) = (join(&srv, "Bob"), join(&srv, "Bob"));
    let carol = join(&srv, "Carol");
    assert_eq!(one.identity, two.identity);
    assert_ne!(one.me, two.me);
    let read = |c: &Client, text: &str| {
        hear(c, text, |m| match m {
            ServerMsg::Chat(m) if m.text == text => Some((m.id, m.from, m.target)),
            _ => None,
        })
    };

    // Reçu sur les deux, adressé à chacun.
    let id = say_in(&alice, ChatTarget::Client(one.me), "coucou");
    for c in [&one, &two] {
        let want = (id, alice.me, ChatTarget::Client(c.me));
        assert_eq!(read(c, "coucou"), want);
    }
    // Écrit sur l'un, affiché comme de moi sur l'autre, une fois chez Alice.
    let to = ChatTarget::Client(alice.me);
    let id = say_in(&one, to.clone(), "salut");
    assert_eq!(read(&two, "salut"), (id, two.me, to.clone()));
    assert_eq!(read(&alice, "salut"), (id, one.me, to.clone()));
    let next = say_in(&one, to, "fin");
    let after = hear(&alice, "la suite", |m| match m {
        ServerMsg::Chat(m) => Some(m.id),
        _ => None,
    });
    assert_eq!(after, next, "reçu deux fois");

    // La suppression et la durée aussi.
    let id = say_in(&alice, ChatTarget::Client(one.me), "oups");
    alice.s.msg(ClientMsg::DeleteMessage { id });
    alice.s.msg(ClientMsg::KeepPrivate {
        client: one.me,
        days: 7,
        forget: Vec::new(),
    });
    for c in [&one, &two] {
        hear(c, "suppression", |m| {
            matches!(m, ServerMsg::MessageDeleted { id: gone } if gone == id).then_some(())
        });
        hear(c, "durée", |m| {
            matches!(m, ServerMsg::KeepPrivate { days: 7, .. }).then_some(())
        });
    }

    // Chuchoté au PC 1, entendu sur les deux, et par personne d'autre.
    for c in [&one, &two, &carol] {
        c.s.msg(ClientMsg::SetState {
            muted: true,
            deafened: false,
        });
        c.s.controls.muted.store(true, Ordering::Relaxed);
    }
    alice.s.controls.whisper.want(one.me);
    alice.s.msg(ClientMsg::SetWhisper {
        target: Some(one.me),
    });
    let heard = |c: &Client| c.s.controls.rx_packets.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_secs(1));
    let before = [&one, &two, &carol].map(heard);
    std::thread::sleep(Duration::from_secs(1));
    let after = [&one, &two, &carol].map(heard);
    assert!(after[0] > before[0] + 10, "PC 1");
    assert!(after[1] > before[1] + 10, "PC 2");
    assert_eq!(after[2], before[2], "Carol");
}

/// Un bot n'a personne pour répondre : le serveur accepte la durée à sa place.
#[test]
fn a_bot_agrees_to_keep_private_messages() {
    let srv = server("garde-bot", |_| {});
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    let (_, token) = create_bot(&alice, "Robot");
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut bot = TestBot::open(&srv, &token).await;
        let ready = bot.next().await;
        let id = ready["bot"]["id"].as_u64().unwrap() as ClientId;
        for days in [7, 30, 0] {
            alice.s.msg(ClientMsg::KeepPrivate {
                client: id,
                days,
                forget: vec![1],
            });
            let told = hear(&alice, "accord du bot", |m| match m {
                ServerMsg::KeepPrivate { from, days, forget } => Some((from, days, forget)),
                _ => None,
            });
            assert_eq!(told, (id, days, Vec::new()));
        }
    });
}

/// Un partage se regarde depuis un autre canal, et survit aux déplacements de
/// celui qui regarde, tant que le canal du partage lui reste ouvert.
#[test]
fn watching_a_share_from_another_channel() {
    let srv = server("loin", |_| {});
    let alice = join(&srv, "Alice");
    let mut bob = join(&srv, "Bob");
    let mut carol = join(&srv, "Carol");
    become_admin(&srv, &alice);
    let (home, other) = (alice.channel, alice.channel + 1);
    move_to(&mut bob, other);
    bob.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        fps: 20,
        ..Default::default()
    }));
    hear(&carol, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == bob.me && c.sharing => Some(()),
        _ => None,
    });
    let version = |c: &Client| {
        let screens = c.s.screens.lock().unwrap();
        screens.get(&bob.me).map_or(0, |s| s.version)
    };
    let more = |c: &Client, what: &str| {
        let (from, start) = (version(c), Instant::now());
        while version(c) < from + 3 {
            assert!(start.elapsed() < Duration::from_secs(8), "{what}");
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    // Tout le monde sait qui regarde, même depuis un autre canal.
    let audience = |wanted: &[ClientId]| {
        hear(&alice, "spectateurs", |m| match m {
            ServerMsg::Viewers { sharer, viewers } if sharer == bob.me => {
                (viewers == wanted).then_some(())
            }
            _ => None,
        })
    };
    audience(&[]);
    carol.s.send(Command::Watch(bob.me));
    audience(&[carol.me]);
    let dave = join(&srv, "Dave");
    hear(&dave, "spectateurs à l'arrivée", |m| match m {
        ServerMsg::Viewers { viewers, .. } => (viewers == [carol.me]).then_some(()),
        _ => None,
    });
    dave.s.send(Command::Watch(bob.me));
    audience(&[carol.me, dave.me]);
    drop(dave);
    audience(&[carol.me]);
    more(&carol, "vu depuis un autre canal");
    move_to(&mut carol, other);
    more(&carol, "vu après être entrée");
    move_to(&mut carol, home);
    more(&carol, "vu après être sortie");
    // Celui qui partage change de canal : son partage le suit.
    for channel in [home, other] {
        bob.s.msg(ClientMsg::JoinChannel {
            channel,
            password: None,
        });
        hear(&carol, "déplacement", |m| match m {
            ServerMsg::ClientMoved { id, channel: c } if id == bob.me => Some(c == channel),
            _ => None,
        });
        more(&carol, "vu après le départ de celui qui partage");
    }

    // Le canal se verrouille : la diffusion s'arrête pour Carol, et elle ne
    // peut pas la reprendre.
    alice.s.msg(ClientMsg::SetChannelRule(ChannelRule {
        channel: other,
        quiet: false,
        lock: Some(vec![1]),
    }));
    wait(&carol.s, "fin de la diffusion", |ev| {
        matches!(ev, Event::ScreenEnded { .. }).then_some(())
    });
    audience(&[]);
    carol.s.send(Command::Watch(bob.me));
    assert!(refusal(&carol).contains("accès à ce partage"));
}

/// Un message éphémère s'efface partout, fichier compris, même si le serveur
/// a redémarré entre-temps ; un contenu sensible est annoncé avant d'arriver.
#[test]
fn ephemeral_and_sensitive_messages() {
    let srv = server("marques", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let home = ChatTarget::Channel(alice.channel);
    let marks = |lifetime, sensitive| Marks {
        lifetime,
        sensitive,
    };
    let send = |target: ChatTarget, text: &str, marks| {
        alice.s.msg(ClientMsg::ChatMarked {
            target,
            text: text.into(),
            file: None,
            marks,
        })
    };
    // Rend la marque annoncée juste avant le message, et le message.
    let receive = |c: &Client| {
        let list = hear(c, "marque", |m| match m {
            ServerMsg::Marked(list) => Some(list),
            ServerMsg::Chat(m) => panic!("message arrivé avant sa marque : {}", m.text),
            _ => None,
        });
        let msg = hear(c, "message", |m| match m {
            ServerMsg::Chat(m) => Some(m),
            _ => None,
        });
        assert_eq!((list.len(), list[0].0), (1, msg.id));
        (list[0].1, msg)
    };
    let gone = |c: &Client, id: u64| {
        hear(c, "effacement", |m| match m {
            ServerMsg::MessageDeleted { id: i } if i == id => Some(()),
            _ => None,
        })
    };

    // Un message privé, puis un fichier dans le canal.
    send(ChatTarget::Client(bob.me), "secret", marks(1, true));
    let (m, private) = receive(&bob);
    assert!(m.sensitive && m.lifetime == 1);
    gone(&bob, private.id);
    let path = srv.dir.join("photo.txt");
    std::fs::write(&path, b"contenu").unwrap();
    alice.s.send(Command::SendFile {
        target: home.clone(),
        path,
        text: String::new(),
        marks: marks(2, false),
    });
    let (_, posted) = receive(&bob);
    let stored = srv.dir.join("data/files").join(&posted.file.unwrap().id);
    assert!(stored.exists());
    gone(&bob, posted.id);
    std::thread::sleep(Duration::from_millis(200));
    assert!(!stored.exists(), "le fichier reste sur le serveur");

    // Après un redémarrage : le sensible reste sensible, l'éphémère s'efface.
    send(home.clone(), "caché", marks(0, true));
    let (_, hidden) = receive(&bob);
    send(home, "bref", marks(4, false));
    let (_, brief) = receive(&bob);
    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    let list = hear(&carol, "marques", |m| match m {
        ServerMsg::Marked(list) => Some(list),
        _ => None,
    });
    assert!(list.contains(&(hidden.id, marks(0, true))));
    assert!(list.iter().any(|(id, m)| *id == brief.id && m.lifetime > 0));
    gone(&carol, brief.id);
    let dave = join(&srv, "Dave");
    let kept = hear(&dave, "historique", |m| match m {
        ServerMsg::History { messages, .. } => Some(messages),
        _ => None,
    });
    assert!(kept.iter().all(|m| m.id != brief.id));
    assert!(kept.iter().any(|m| m.text == "caché"));
}

/// Un sondage et un évènement : annoncés avant leur message, les réponses
/// arrivent à tous, survivent à un redémarrage, et le vote se ferme.
#[test]
fn polls_and_events() {
    use zogmate_proto::card::{Card, CardBody, Meeting, Poll};
    let srv = server("sondages", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let home = ChatTarget::Channel(alice.channel);
    let ask = |c: &Client, target: &ChatTarget, body: CardBody| {
        c.s.msg(ClientMsg::ChatCard {
            target: target.clone(),
            body,
            marks: Marks::default(),
        })
    };
    let poll = |answers: &[&str]| {
        CardBody::Poll(Poll {
            question: "On joue ?".into(),
            answers: answers.iter().map(|a| a.to_string()).collect(),
            multiple: false,
            duration: 3600,
        })
    };
    let news = |c: &Client, id: u64| -> Card {
        hear(c, "réponses", |m| match m {
            ServerMsg::Cards(list) => list.into_iter().find(|(i, _)| *i == id).map(|(_, c)| c),
            _ => None,
        })
    };
    let receive = |c: &Client| {
        let list = hear(c, "carte", |m| match m {
            ServerMsg::Cards(list) if !list.is_empty() => Some(list),
            ServerMsg::Chat(m) => panic!("message arrivé avant sa carte : {}", m.text),
            _ => None,
        });
        let msg = hear(c, "message", |m| match m {
            ServerMsg::Chat(m) => Some(m),
            _ => None,
        });
        assert_eq!((list.len(), list[0].0), (1, msg.id));
        (list[0].1.clone(), msg)
    };

    // Rien en privé, et rien d'incomplet.
    ask(&alice, &ChatTarget::Client(bob.me), poll(&["Oui", "Non"]));
    assert!(refusal(&alice).contains("canal"));
    ask(&alice, &home, poll(&["Oui", " "]));
    assert!(refusal(&alice).contains("manque"));

    ask(&alice, &home, poll(&["Oui", "Non"]));
    let (card, msg) = receive(&bob);
    assert!(card.ends > 0 && card.voters() == 0);
    assert!(msg.text.contains("On joue ?") && msg.text.contains("Non"));
    receive(&alice);
    let vote = |c: &Client, id: u64, choices: &[u8]| {
        c.s.msg(ClientMsg::Vote {
            id,
            choices: choices.to_vec(),
        })
    };
    vote(&bob, msg.id, &[1]);
    assert_eq!(news(&alice, msg.id).votes[1].names, ["Bob"]);
    // Le vote est définitif : ni changé, ni complété, ni retiré.
    for again in [&[0u8][..], &[0, 1], &[]] {
        vote(&bob, msg.id, again);
        assert!(refusal(&bob).contains("déjà voté"));
    }

    // Seul son auteur le termine, et il ne se modifie pas.
    bob.s.msg(ClientMsg::ClosePoll { id: msg.id });
    assert!(refusal(&bob).contains("auteur"));
    alice.s.msg(ClientMsg::EditMessage {
        id: msg.id,
        text: "autre chose".into(),
    });
    assert!(refusal(&alice).contains("ne se modifie pas"));
    alice.s.msg(ClientMsg::ClosePoll { id: msg.id });
    let card = news(&alice, msg.id);
    assert_eq!((card.votes[0].by.len(), card.votes[1].by.len()), (0, 1));
    vote(&alice, msg.id, &[1]);
    assert!(refusal(&alice).contains("terminé"));

    // Un évènement qui commence dans un instant : les participants le savent.
    let start = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3;
    let event = CardBody::Event(Meeting {
        name: "Tournoi".into(),
        start,
        ..Default::default()
    });
    ask(&alice, &home, event);
    let (party, card) = hear(&bob, "évènement", |m| match m {
        ServerMsg::Cards(l) => l
            .into_iter()
            .find(|(_, c)| matches!(c.body, CardBody::Event(_))),
        _ => None,
    });
    assert_eq!(card.votes[0].names, ["Alice"], "celui qui organise vient");
    // La réponse à un évènement, elle, peut changer.
    vote(&bob, party, &[2]);
    vote(&bob, party, &[1]);
    for c in [&alice, &bob] {
        hear(c, "rappel", |m| match m {
            ServerMsg::Notice { message } => message.contains("Tournoi").then_some(()),
            _ => None,
        });
    }

    // Tout est encore là après un redémarrage.
    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    let list = hear(&carol, "cartes", |m| match m {
        ServerMsg::Cards(list) if !list.is_empty() => Some(list),
        ServerMsg::History { .. } => panic!("historique arrivé avant ses cartes"),
        _ => None,
    });
    let old = &list.iter().find(|(i, _)| *i == msg.id).unwrap().1;
    assert_eq!(old.votes[1].names, ["Bob"]);
    assert!(list.iter().any(|(i, c)| *i == party && c.voters() == 2));
}

/// Une personne taguée dans un canal qu'elle ne lit pas est prévenue, sauf si
/// ce canal lui est fermé.
#[test]
fn tagging_someone_in_another_channel() {
    let srv = server("tags", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    become_admin(&srv, &alice);
    let make = |name: &str, password: Option<&str>| {
        alice.s.msg(ClientMsg::CreateChannel {
            name: name.into(),
            parent: None,
            password: password.map(Into::into),
            permanent: true,
        });
        hear(&alice, "canal créé", |m| match m {
            ServerMsg::ChannelCreated(c) if c.name == name => Some(c.id),
            _ => None,
        })
    };
    let say_in = |channel, text: &str| {
        alice.s.msg(ClientMsg::Chat {
            target: ChatTarget::Channel(channel),
            text: text.into(),
            file: None,
        })
    };
    let (secret, open) = (make("Secret", Some("chut")), make("Salon ouvert", None));
    for channel in [secret, open] {
        alice.s.msg(ClientMsg::JoinChannel {
            channel,
            password: Some("chut".into()),
        });
        std::thread::sleep(Duration::from_millis(200));
        say_in(channel, "salut @Bobby");
        say_in(channel, "tu viens **@bob** ? @BOB !");
    }
    say_in(open, "fin @bob");
    // Rien du canal à mot de passe, et un seul avis par message.
    for _ in 0..2 {
        let (channel, from) = hear(&bob, "tag", |m| match m {
            ServerMsg::Mentioned {
                channel, from_name, ..
            } => Some((channel, from_name)),
            ServerMsg::Chat(m) => panic!("message inattendu : {}", m.text),
            _ => None,
        });
        assert_eq!((channel, from.as_str()), (open, "Alice"));
    }
}

/// Un long message passe entier, et un canal qui n'a que ça s'ouvre quand même :
/// seuls les derniers messages, dans la limite d'une trame, sont envoyés.
#[test]
fn long_messages_and_their_history() {
    let srv = server("longs", |_| {});
    let long = "🎮".repeat(zogmate_proto::MAX_CHAT);
    let alice = join(&srv, "Alice");
    let id = say(&alice, &long);
    // Au-delà, le serveur coupe.
    alice.s.msg(ClientMsg::Chat {
        target: ChatTarget::Channel(alice.channel),
        text: "é".repeat(zogmate_proto::MAX_CHAT + 50),
        file: None,
    });
    let cut = wait(&alice.s, "message coupé", |ev| match ev {
        Event::Server(ServerMsg::Chat(m)) => Some(m.text.chars().count()),
        _ => None,
    });
    assert_eq!(cut, zogmate_proto::MAX_CHAT);
    drop(alice);

    // Soixante messages aussi longs : près de deux mégaoctets.
    let path = srv.dir.join("data").join("history.jsonl");
    let lines = std::fs::read_to_string(&path).unwrap();
    let first = lines.lines().next().unwrap();
    let mark = format!("\"id\":{id},");
    assert!(first.contains(&mark));
    let many: Vec<String> = (0..60)
        .map(|i| first.replace(&mark, &format!("\"id\":{},", 1000 + i)))
        .collect();
    std::fs::write(&path, many.join("\n") + "\n").unwrap();
    let srv = restart(srv);
    let bob = connect_as(&srv, "Bob", None, TransmitMode::Vad);
    let history = wait(&bob, "historique", |ev| match ev {
        Event::Server(ServerMsg::History { messages, .. }) => Some(messages),
        _ => None,
    });
    assert!((10..60).contains(&history.len()), "{}", history.len());
    assert_eq!(history.last().unwrap().id, 1059);
    assert_eq!(history[0].text, long);
}

fn person(c: &Client, name: &str) -> zogmate_proto::rights::Person {
    zogmate_proto::rights::Person {
        identity: c.identity.clone(),
        name: name.into(),
    }
}

/// Un canal privé ferme la porte aux modérateurs aussi. Son administrateur, sans
/// aucun rôle sur le serveur, choisit qui entre.
#[test]
fn private_channels_and_their_own_admins() {
    use zogmate_proto::rights::{self, Access, ChannelAccess};
    let srv = server("canal-prive", |_| {});
    let alice = join(&srv, "Alice");
    let mut bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    become_admin(&srv, &alice);
    set_role(&alice, &carol, Role::Moderator);
    let (home, other) = (alice.channel, alice.channel + 1);
    let lock = |c: &Client, channel, lock| {
        c.s.msg(ClientMsg::SetChannelRule(ChannelRule {
            channel,
            quiet: false,
            lock,
        }))
    };
    let set = |c: &Client, channel, access: Access| {
        c.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
            channel,
            access,
        }))
    };
    let applied = |c: &Client| {
        hear(c, "accès", |m| match m {
            ServerMsg::ChannelAccesses(a) => Some(a),
            _ => None,
        })
    };
    let enter = |c: &Client, channel, password: Option<&str>| {
        c.s.msg(ClientMsg::JoinChannel {
            channel,
            password: password.map(Into::into),
        })
    };
    let arrives = |who: &Client| {
        let id = who.me;
        hear(who, "arrivée", |m| match m {
            ServerMsg::ClientMoved { id: i, channel } if i == id => Some(channel),
            _ => None,
        })
    };

    // Personne n'entre, sauf Bob, qui l'administre.
    let boss = Access {
        admins: vec![person(&bob, "Bob")],
        ..Access::default()
    };
    set(&alice, other, boss.clone());
    applied(&bob);
    lock(&alice, other, Some(Vec::new()));
    hear(&carol, "verrou", |m| match m {
        ServerMsg::ChannelRules(r) if r.iter().any(|r| r.lock.is_some()) => Some(()),
        _ => None,
    });
    enter(&carol, other, None);
    assert!(refusal(&carol).contains("canal est verrouillé"));
    // Un modérateur ne se fait pas entrer lui-même.
    lock(&carol, other, None);
    refusal(&carol);
    set(&carol, other, Access::default());
    refusal(&carol);
    move_to(&mut bob, other);

    // Bob règle son canal, et seulement le sien.
    bob.s.msg(ClientMsg::EditChannel {
        channel: other,
        name: "Chez Bob".into(),
        topic: String::new(),
        password: Some("secret".into()),
        keep_password: false,
        max_clients: Some(1),
    });
    hear(&carol, "nouveau nom", |m| match m {
        ServerMsg::ChannelUpdated(c) if c.name == "Chez Bob" => Some(()),
        _ => None,
    });
    lock(&bob, home + 2, Some(vec![1]));
    refusal(&bob);
    set(&bob, home, Access::default());
    refusal(&bob);
    bob.s.msg(ClientMsg::SetServerBanner { banner: None });
    refusal(&bob);

    // Son invitée passe malgré le verrou, le mot de passe et la place unique.
    let mut access = boss.clone();
    access.guests.push(person(&carol, "Carol"));
    set(&bob, other, access);
    applied(&carol);
    enter(&carol, other, None);
    assert_eq!(arrives(&carol), other);

    // Exclue, elle sort une fois, reste invitée et peut revenir.
    bob.s.msg(ClientMsg::Move {
        client: carol.me,
        channel: home,
    });
    assert_eq!(arrives(&carol), home);
    enter(&carol, other, None);
    assert_eq!(arrives(&carol), other);
    // Pareil depuis une application d'avant, qui l'ôte aussi des invités.
    let mut access = boss.clone();
    access.banned.push(person(&carol, "Carol"));
    set(&bob, other, access);
    assert_eq!(arrives(&carol), home);
    enter(&carol, other, None);
    assert_eq!(arrives(&carol), other);
    set(&bob, other, boss);

    // Tout est gardé après un redémarrage.
    drop((alice.s, bob.s, carol.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let dave = join(&srv, "Dave");
    let kept = applied(&dave);
    assert_eq!((kept.len(), kept[0].channel), (1, other));
    assert_eq!(kept[0].access.admins[0].name, "Bob");
    assert!(kept[0].access.rights(0, "", rights::SPEAK) == rights::SPEAK);
}

/// Un canal fermé arrête aussi les modérateurs. Leur rôle ne passe outre que
/// s'il en a le droit et si sa force d'entrée dépasse la protection du canal.
#[test]
fn closed_channels_stop_moderators() {
    use zogmate_proto::rights;
    let srv = server("canal-ferme", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let mia = join(&srv, "Mia");
    become_admin(&srv, &alice);
    set_role(&alice, &mia, Role::Moderator);
    let (home, other) = (alice.channel, alice.channel + 1);
    let edit = |c: &Client, password: Option<&str>, max_clients| {
        c.s.msg(ClientMsg::EditChannel {
            channel: other,
            name: "Coffre".into(),
            topic: String::new(),
            password: password.map(Into::into),
            keep_password: false,
            max_clients,
        });
    };
    let edited = || {
        hear(&mia, "canal réglé", |m| match m {
            ServerMsg::ChannelUpdated(c) if c.id == other => Some(()),
            _ => None,
        })
    };
    let enter = |c: &Client, channel, password: Option<&str>| {
        c.s.msg(ClientMsg::JoinChannel {
            channel,
            password: password.map(Into::into),
        })
    };
    let arrives = |who: &Client| {
        let id = who.me;
        hear(who, "arrivée", |m| match m {
            ServerMsg::ClientMoved { id: i, channel } if i == id => Some(channel),
            _ => None,
        })
    };
    let come_and_go = |c: &Client| {
        enter(c, other, None);
        assert_eq!(arrives(c), other);
        enter(c, home, None);
        assert_eq!(arrives(c), home);
    };
    // Règle les droits, la force d'entrée du modérateur et la protection.
    let allow = |bits: u32, power: u8, guard: u8| {
        let mine = rights::of_role(Role::Moderator, zogmate_proto::RolePerms::MODERATOR, None);
        let mine = mine & !rights::BYPASS | bits;
        alice.s.msg(ClientMsg::SetChannelGuard {
            channel: other,
            guard,
        });
        alice.s.msg(ClientMsg::SetEntryPowers(vec![(1, power)]));
        alice.s.msg(ClientMsg::SetRoleRights(vec![(1, mine)]));
        // `SetEntryPowers` annonce aussi les droits : on attend les bons.
        hear(&mia, "droits", |m| match m {
            ServerMsg::RoleRights(r) => r.contains(&(1, mine)).then_some(()),
            _ => None,
        });
        std::thread::sleep(Duration::from_millis(100));
    };

    // Mot de passe : d'office, la modératrice le donne comme tout le monde. Sans
    // lui, elle ne règle pas le canal et n'y envoie personne.
    edit(&alice, Some("secret"), None);
    edited();
    enter(&mia, other, None);
    assert!(refusal(&mia).contains("mot de passe"));
    mia.s.msg(ClientMsg::Move {
        client: bob.me,
        channel: other,
    });
    assert!(refusal(&mia).contains("mot de passe"));
    // Force égale à la protection : ça ne suffit pas. Au-dessus, si.
    allow(rights::NO_PASSWORD, 50, 50);
    enter(&mia, other, None);
    assert!(refusal(&mia).contains("mot de passe"));
    allow(rights::NO_PASSWORD, 51, 50);
    come_and_go(&mia);

    // Verrou : le droit sur les mots de passe n'y fait rien. Elle a déjà donné
    // la preuve qu'elle entre, le mot de passe ne compte plus.
    edit(&alice, None, None);
    alice.s.msg(ClientMsg::SetChannelRule(ChannelRule {
        channel: other,
        quiet: false,
        lock: Some(Vec::new()),
    }));
    allow(rights::NO_PASSWORD, 100, 0);
    enter(&mia, other, None);
    assert!(refusal(&mia).contains("verrouillé"));
    allow(rights::NO_LOCK, 50, 50);
    enter(&mia, other, None);
    assert!(refusal(&mia).contains("verrouillé"));
    allow(rights::NO_LOCK, 51, 50);
    come_and_go(&mia);
    alice.s.msg(ClientMsg::SetChannelRule(ChannelRule {
        channel: other,
        quiet: false,
        lock: None,
    }));

    // Limite de places.
    edit(&alice, None, Some(1));
    std::thread::sleep(Duration::from_millis(200));
    enter(&bob, other, None);
    assert_eq!(arrives(&bob), other);
    allow(0, 100, 0);
    enter(&mia, other, None);
    assert!(refusal(&mia).contains("plein"));
    allow(rights::NO_LIMIT, 10, 10);
    enter(&mia, other, None);
    assert!(refusal(&mia).contains("plein"));
    allow(rights::NO_LIMIT, 11, 10);
    come_and_go(&mia);

    // Une modératrice ne règle ni l'un ni l'autre, et tout est gardé.
    mia.s.msg(ClientMsg::SetEntryPowers(vec![(1, 100)]));
    refusal(&mia);
    mia.s.msg(ClientMsg::SetChannelGuard {
        channel: other,
        guard: 0,
    });
    refusal(&mia);
    drop((alice.s, bob.s, mia.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let dave = join(&srv, "Dave");
    let powers = |m| match m {
        ServerMsg::EntryPowers(p) => Some(p),
        _ => None,
    };
    assert_eq!(hear(&dave, "forces", powers), [(0, 50), (1, 11)]);
    let guards = |m| match m {
        ServerMsg::ChannelGuards(g) => Some(g),
        _ => None,
    };
    assert_eq!(hear(&dave, "protections", guards), [(other, 10)]);
}

/// Un modérateur règle les canaux temporaires des autres, sauf ceux dont il n'a
/// pas le mot de passe : il lui suffirait de l'enlever.
#[test]
fn a_password_protects_the_settings_too() {
    let srv = server("canal-temporaire", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let mia = join(&srv, "Mia");
    become_admin(&srv, &alice);
    set_role(&alice, &mia, Role::Moderator);
    bob.s.msg(ClientMsg::CreateChannel {
        name: "Chez Bob".into(),
        parent: None,
        password: Some("secret".into()),
        permanent: false,
    });
    let channel = hear(&mia, "canal", |m| match m {
        ServerMsg::ChannelCreated(c) => Some(c.id),
        _ => None,
    });
    let open = || {
        mia.s.msg(ClientMsg::EditChannel {
            channel,
            name: "Ouvert".into(),
            topic: String::new(),
            password: None,
            keep_password: false,
            max_clients: None,
        })
    };
    open();
    assert!(refusal(&mia).contains("régler ce canal"));
    mia.s.msg(ClientMsg::JoinChannel {
        channel,
        password: Some("secret".into()),
    });
    hear(&mia, "arrivée", |m| match m {
        ServerMsg::ClientMoved { id, .. } if id == mia.me => Some(()),
        _ => None,
    });
    open();
    hear(&bob, "canal ouvert", |m| match m {
        ServerMsg::ChannelUpdated(c) if c.name == "Ouvert" && !c.has_password => Some(()),
        _ => None,
    });
}

/// Tout ce qui arrive à `c` pendant `ms`, pour vérifier qu'une chose n'y est pas.
fn overheard(c: &Client, ms: u64) -> Vec<ServerMsg> {
    std::thread::sleep(Duration::from_millis(ms));
    let events = c.s.events.try_iter();
    events
        .filter_map(|e| match e {
            Event::Server(m) => Some(m),
            _ => None,
        })
        .collect()
}

/// Chacun sait qui l'a déplacé, et ceux des deux canaux aussi. Rien n'en
/// transparaît pour qui ne voit pas le canal, ou pas l'auteur.
#[test]
fn a_move_tells_who_did_it() {
    let srv = server("qui-deplace", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    become_admin(&srv, &alice);
    let home = alice.channel;
    let open = |name: &str, ask: ClientMsg| {
        alice.s.msg(ask);
        hear(&alice, name, |m| match m {
            ServerMsg::ChannelCreated(c) if c.name == name => Some(c.id),
            _ => None,
        })
    };
    let games = open(
        "Arcade",
        ClientMsg::CreateChannel {
            name: "Arcade".into(),
            parent: None,
            password: None,
            permanent: true,
        },
    );
    let den = open(
        "Cachette",
        ClientMsg::CreatePrivateChannel {
            name: "Cachette".into(),
            parent: None,
            password: None,
            permanent: true,
            text_only: false,
            guests: vec![person(&bob, "Bob")],
        },
    );
    let send = |channel| {
        alice.s.msg(ClientMsg::Move {
            client: bob.me,
            channel,
        })
    };
    // Dans l'ordre : l'annonce, le déplacement et l'historique.
    let order = |c: &Client| -> Vec<String> {
        let all = overheard(c, 300).into_iter();
        all.filter_map(|m| match m {
            ServerMsg::MovedBy { client, from, by } if client == bob.me => {
                Some(format!("{from} par {by}"))
            }
            ServerMsg::ClientMoved { id, channel } if id == bob.me => Some(format!("va {channel}")),
            ServerMsg::History { .. } => Some("historique".into()),
            ServerMsg::ClientLeft { id, .. } if id == bob.me => Some("parti".into()),
            ServerMsg::ClientJoined(i) if i.id == bob.me => Some("arrive".into()),
            _ => None,
        })
        .collect()
    };
    for c in [&bob, &carol] {
        overheard(c, 300);
    }

    send(games);
    let (by, went) = (format!("{home} par Alice"), format!("va {games}"));
    assert_eq!(order(&bob), [went.as_str(), "historique", by.as_str()]);
    assert_eq!(order(&carol), [by, went]);

    // Y aller soi-même n'a pas d'auteur.
    bob.s.msg(ClientMsg::JoinChannel {
        channel: home,
        password: None,
    });
    assert_eq!(order(&carol), [format!("va {home}")]);
    order(&bob);

    // Vers un canal que Carol ne voit pas : il est seulement parti.
    send(den);
    assert_eq!(order(&carol), ["parti"]);
    send(home);
    assert_eq!(order(&carol), ["arrive"]);
    order(&bob);

    // Alice est cachée : Carol apprend le déplacement, pas son nom. Bob, si.
    alice.s.msg(ClientMsg::JoinChannel {
        channel: den,
        password: None,
    });
    order(&carol);
    send(games);
    assert_eq!(
        order(&carol),
        [format!("{home} par "), format!("va {games}")]
    );
    assert!(order(&bob).contains(&format!("{home} par Alice")));
    send(home);
    order(&carol);

    // Rendu muet : ceux du canal savent par qui, s'ils le voient.
    let muted = |c: &Client| {
        hear(c, "rendu muet", |m| match m {
            ServerMsg::MuzzledBy { client, by, on } if client == bob.me => Some((by, on)),
            _ => None,
        })
    };
    let muzzle = |on| alice.s.msg(ClientMsg::Muzzle { client: bob.me, on });
    muzzle(true);
    assert_eq!(muted(&carol), (String::new(), true));
    alice.s.msg(ClientMsg::JoinChannel {
        channel: home,
        password: None,
    });
    muzzle(false);
    assert_eq!(muted(&carol), ("Alice".into(), false));

    // Expulsé : la raison dit par qui.
    alice.s.msg(ClientMsg::Kick {
        client: bob.me,
        reason: "du calme".into(),
    });
    let reason = hear(&carol, "expulsion", |m| match m {
        ServerMsg::ClientLeft { id, reason } if id == bob.me => Some(reason),
        _ => None,
    });
    assert_eq!(reason, "expulsé par Alice : du calme");
}

/// Un canal privé et ceux qui y sont n'existent pas pour les autres : ni à leur
/// arrivée, ni pendant, ni en devinant leurs numéros.
#[test]
fn hidden_channels_and_the_people_inside() {
    use zogmate_proto::rights::{Access, ChannelAccess};
    let srv = server("canal-cache", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    let mia = join(&srv, "Mia");
    become_admin(&srv, &alice);
    set_role(&alice, &mia, Role::Moderator);
    let home = alice.channel;
    overheard(&carol, 200);

    // Créé privé : Bob, invité, l'apprend. Carol et la modératrice, non.
    alice.s.msg(ClientMsg::CreatePrivateChannel {
        name: "Cachette".into(),
        parent: None,
        password: None,
        permanent: true,
        text_only: false,
        guests: vec![person(&bob, "Bob")],
    });
    let den = hear(&bob, "canal privé", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Cachette" => Some(c.id),
        _ => None,
    });
    hear(&bob, "marqué privé", |m| match m {
        ServerMsg::HiddenChannels(l) => (l == [den]).then_some(()),
        _ => None,
    });
    let traces = |c: &Client| -> Vec<String> {
        let all = overheard(c, 300).into_iter().map(|m| format!("{m:?}"));
        all.filter(|m| {
            m.contains("Cachette")
                || m.contains(&format!("channel: {den}"))
                || m.contains(&format!("[{den}]"))
                || m.contains(&format!("ChannelDeleted {{ id: {den}"))
        })
        .collect()
    };
    assert_eq!(traces(&carol), [""; 0]);
    assert_eq!(traces(&mia), [""; 0]);

    // Bob y entre : pour Carol il s'en va, pour Alice il change de canal.
    let enter = |c: &Client, channel| {
        c.s.msg(ClientMsg::JoinChannel {
            channel,
            password: None,
        })
    };
    enter(&bob, den);
    hear(&alice, "déplacement", |m| match m {
        ServerMsg::ClientMoved { id, channel } if id == bob.me => {
            assert_eq!(channel, den);
            Some(())
        }
        _ => None,
    });
    let gone = |c: &Client, who: ClientId| {
        hear(c, "départ", |m| match m {
            ServerMsg::ClientLeft { id, .. } if id == who => Some(()),
            ServerMsg::ClientMoved { id, channel } if id == who => {
                panic!("vu dans le canal {channel}")
            }
            _ => None,
        })
    };
    gone(&carol, bob.me);
    gone(&mia, bob.me);
    assert_eq!(srv.server.visible_count(), 3);

    // Ce qu'il fait ne se voit pas non plus.
    bob.s.msg(ClientMsg::SetState {
        muted: true,
        deafened: false,
    });
    let inside = say_in(&bob, ChatTarget::Channel(den), "ici Cachette");
    mia.s.msg(ClientMsg::DeleteMessage { id: inside });
    assert!(refusal(&mia).contains("tes propres messages"));
    hear(&alice, "du nouveau", |m| match m {
        ServerMsg::Activity { channel } => {
            assert_eq!(channel, den);
            Some(())
        }
        _ => None,
    });
    let seen = overheard(&carol, 300);
    assert!(seen.is_empty(), "{seen:?}");

    // En devinant les numéros, on obtient la réponse d'un canal ou d'une
    // personne qui n'existe pas.
    let same = |c: &Client, ask: &dyn Fn(u32) -> ClientMsg, hidden: u32| {
        c.s.msg(ask(hidden));
        let answer = refusal(c);
        c.s.msg(ask(9999));
        assert_eq!(answer, refusal(c));
    };
    for c in [&carol, &mia] {
        same(
            c,
            &|channel| ClientMsg::JoinChannel {
                channel,
                password: None,
            },
            den,
        );
        same(
            c,
            &|channel| ClientMsg::ReadChannel {
                channel,
                open: true,
                password: None,
            },
            den,
        );
        same(
            c,
            &|channel| ClientMsg::HideChannel {
                channel,
                hidden: false,
            },
            den,
        );
        same(
            c,
            &|client| ClientMsg::Kick {
                client,
                reason: String::new(),
            },
            bob.me,
        );
        same(
            c,
            &|client| ClientMsg::Chat {
                target: ChatTarget::Client(client),
                text: "?".into(),
                file: None,
            },
            bob.me,
        );
    }
    carol.s.msg(ClientMsg::GetPresence { client: bob.me });
    carol.s.msg(ClientMsg::Search {
        text: "Cachette".into(),
        channel: None,
        before: None,
    });
    let answers = overheard(&carol, 300);
    assert!(
        !answers
            .iter()
            .any(|m| matches!(m, ServerMsg::Presence { .. })),
        "{answers:?}"
    );
    assert!(
        answers
            .iter()
            .any(|m| matches!(m, ServerMsg::SearchResults { messages, .. } if messages.is_empty()))
    );
    // Carol ne peut pas deviner que Bob est là. S'il lui écrit, elle peut lui
    // répondre, sans rien apprendre du canal ; un autre que lui, toujours pas.
    let write = |from: &Client, to: &Client, text: &str| {
        from.s.msg(ClientMsg::Chat {
            target: ChatTarget::Client(to.me),
            text: text.into(),
            file: None,
        });
    };
    let reads = |c: &Client, said: &str| {
        hear(c, "message privé", |m| match m {
            ServerMsg::Chat(m) => (m.text == said).then_some(m.from_name),
            _ => None,
        })
    };
    write(&carol, &bob, "tu es là ?");
    assert!(refusal(&carol).contains("déconnecté"));
    write(&bob, &carol, "coucou");
    assert_eq!(reads(&carol, "coucou"), "Bob");
    write(&carol, &bob, "salut");
    assert_eq!(reads(&bob, "salut"), "Carol");
    write(&mia, &bob, "et moi ?");
    assert!(refusal(&mia).contains("déconnecté"));
    assert_eq!(traces(&carol), [""; 0]);
    // Un poke, lui, attend une réponse que Carol ne pourrait pas donner.
    bob.s.msg(ClientMsg::Poke {
        client: carol.me,
        message: String::new(),
        voice: 0,
    });
    assert!(refusal(&bob).contains("ne te voit pas"));
    // Alice voit qui la poke. Carol, à côté d'elle, seulement qu'on la poke.
    bob.s.msg(ClientMsg::PokeWith {
        client: alice.me,
        message: String::new(),
        voice: 0,
        style: 4,
    });
    for (c, seen) in [(&alice, (bob.me, 4)), (&carol, (0, 0))] {
        let poked = hear(c, "animation", |m| match m {
            ServerMsg::Poked { from, style, .. } => Some((from, style)),
            _ => None,
        });
        assert_eq!(poked, seen);
    }

    // Qui arrive n'en sait rien.
    let dave = connect_as(&srv, "Dave", None, TransmitMode::Vad);
    let mut first = Vec::new();
    wait(&dave, "accueil", |ev| match ev {
        Event::Server(ServerMsg::Described { .. }) => Some(()),
        Event::Server(m) => {
            first.push(format!("{m:?}"));
            None
        }
        _ => None,
    });
    assert!(!first.iter().any(|m| m.contains("Cachette")));
    assert!(!first[0].contains("Bob") && first[0].contains("Carol"));
    drop(dave);

    // Un sous-canal est caché avec lui.
    alice.s.msg(ClientMsg::CreateChannel {
        name: "Recoin".into(),
        parent: Some(den),
        password: None,
        permanent: true,
    });
    let nook = hear(&bob, "sous-canal", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Recoin" => Some(c.id),
        _ => None,
    });
    enter(&carol, nook);
    assert!(refusal(&carol).contains("inconnu"));

    // Invitée, Carol découvre le canal et Bob. Retirée, elle en sort et tout
    // disparaît.
    let access = |guests| {
        alice.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
            channel: den,
            access: Access {
                guests,
                ..Access::default()
            },
        }))
    };
    access(vec![person(&bob, "Bob"), person(&carol, "Carol")]);
    hear(&carol, "canal découvert", |m| match m {
        ServerMsg::ChannelCreated(c) => {
            assert_eq!(c.id, den);
            Some(())
        }
        _ => None,
    });
    hear(&carol, "Bob retrouvé", |m| match m {
        ServerMsg::ClientJoined(c) if c.id == bob.me => {
            assert!(c.muted && c.channel == den);
            Some(())
        }
        _ => None,
    });
    enter(&carol, den);
    gone(&mia, carol.me);
    access(vec![person(&bob, "Bob")]);
    let mut back = false;
    hear(&carol, "sortie", |m| match m {
        ServerMsg::ClientMoved { id, channel } if id == carol.me => {
            back = channel == home;
            None
        }
        // Déjà ailleurs quand le canal disparaît.
        ServerMsg::ChannelDeleted { id } if id == den => {
            assert!(back);
            Some(())
        }
        _ => None,
    });

    // Montré de nouveau, il reste fermé.
    alice.s.msg(ClientMsg::HideChannel {
        channel: den,
        hidden: false,
    });
    hear(&carol, "canal montré", |m| match m {
        ServerMsg::ClientJoined(c) if c.id == bob.me => Some(()),
        _ => None,
    });
    enter(&carol, den);
    assert!(refusal(&carol).contains("verrouillé"));

    // Rendu privé en plein usage : ceux qui n'y ont pas droit en sortent, et le
    // canal d'accueil ne peut pas l'être.
    alice.s.msg(ClientMsg::Move {
        client: carol.me,
        channel: den,
    });
    alice.s.msg(ClientMsg::HideChannel {
        channel: den,
        hidden: true,
    });
    hear(&carol, "canal caché", |m| match m {
        ServerMsg::ChannelDeleted { id } if id == den => Some(()),
        _ => None,
    });
    alice.s.msg(ClientMsg::HideChannel {
        channel: home,
        hidden: true,
    });
    assert!(refusal(&alice).contains("accueil"));

    // Gardé après un redémarrage.
    drop((alice.s, bob.s, carol.s, mia.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let names = |nick: &str| {
        let s = connect_as(&srv, nick, None, TransmitMode::Vad);
        let list = welcome_channels(&s);
        list.into_iter().any(|c| c.name == "Cachette")
    };
    assert!(names("Bob") && names("Alice"));
    assert!(!names("Carol") && !names("Mia"));
}

/// On chuchote à quelqu'un dans un canal privé sans apprendre s'il est là. Le
/// canal peut le refuser, et « Ne pas déranger » le refuse toujours.
#[test]
fn whispers_reach_a_hidden_channel_unless_it_refuses() {
    let srv = server("chuchote-cache", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    become_admin(&srv, &alice);
    alice.s.controls.muted.store(true, Ordering::Relaxed);
    let home = alice.channel;
    alice.s.msg(ClientMsg::CreatePrivateChannel {
        name: "Cachette".into(),
        parent: None,
        password: None,
        permanent: true,
        text_only: false,
        guests: vec![person(&bob, "Bob")],
    });
    let den = hear(&bob, "canal privé", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Cachette" => Some(c.id),
        _ => None,
    });
    let enter = |c: &Client, channel| {
        c.s.msg(ClientMsg::JoinChannel {
            channel,
            password: None,
        })
    };
    enter(&bob, den);
    hear(&carol, "Bob parti", |m| match m {
        ServerMsg::ClientLeft { id, .. } if id == bob.me => Some(()),
        _ => None,
    });
    let press = |c: &Client, id| {
        session::whisper(&c.s.controls, &c.s.sender(), Some(id));
        c.s.controls.whisper.want(id);
        std::thread::sleep(Duration::from_millis(300));
    };
    let heard = |c: &Client| received_during(c, 400) > 5;
    let rule = |quiet| {
        alice.s.msg(ClientMsg::SetChannelRule(ChannelRule {
            channel: den,
            quiet,
            lock: Some(Vec::new()),
        }));
        std::thread::sleep(Duration::from_millis(200));
    };
    let whispers = |allowed| {
        alice.s.msg(ClientMsg::SetChannelWhispers {
            channel: den,
            allowed,
        });
        std::thread::sleep(Duration::from_millis(200));
    };

    // Bob ne peut pas se trahir : personne ne l'a appelé.
    press(&bob, carol.me);
    assert_eq!(received_during(&carol, 400), 0, "Carol ne l'a pas appelé");
    bob.s.controls.whisper.want(audio::NOBODY);

    // Carol le vise par son identité ; il l'entend, elle n'en sait rien.
    overheard(&carol, 200);
    let to_bob = carol.s.controls.whisper.away(&person(&bob, "Bob").identity);
    press(&carol, to_bob);
    assert!(heard(&bob), "Bob entend Carol");
    assert_eq!(bob.s.controls.whisper.last_in(), carol.me);
    assert_eq!(received_during(&alice, 300), 0, "lui seul");
    let seen = overheard(&carol, 200);
    assert!(seen.is_empty(), "{seen:?}");
    // Un absent donne la même chose : sa voix part, sans rien apprendre.
    let nobody = carol.s.controls.whisper.away("personne");
    press(&carol, nobody);
    assert!(carol.s.controls.whispering.load(Ordering::Relaxed));
    assert_eq!(received_during(&bob, 300), 0);
    let seen = overheard(&carol, 200);
    assert!(seen.is_empty(), "{seen:?}");

    // Appelé, Bob peut répondre.
    press(&carol, to_bob);
    press(&bob, carol.me);
    assert!(heard(&carol), "Carol entend la réponse");
    bob.s.controls.whisper.want(audio::NOBODY);

    // Le canal refuse les chuchotements, puis « Ne pas déranger » seul.
    carol.s.msg(ClientMsg::SetChannelWhispers {
        channel: den,
        allowed: false,
    });
    assert!(heard(&bob), "Carol ne règle pas ce canal");
    whispers(false);
    assert_eq!(received_during(&bob, 400), 0, "chuchotements coupés");
    assert!(carol.s.controls.whispering.load(Ordering::Relaxed));
    whispers(true);
    assert!(heard(&bob), "de nouveau permis");
    rule(true);
    assert_eq!(received_during(&bob, 400), 0, "ne pas déranger");
    rule(false);
    assert!(heard(&bob));
    carol.s.controls.whisper.want(audio::NOBODY);

    // Dans un canal que tout le monde voit, « Ne pas déranger » bloque aussi, et
    // la voix ne part même pas ; entre voisins, on se chuchote toujours.
    alice.s.msg(ClientMsg::SetChannelRule(ChannelRule {
        channel: home,
        quiet: true,
        lock: None,
    }));
    std::thread::sleep(Duration::from_millis(200));
    alice.s.controls.muted.store(false, Ordering::Relaxed);
    press(&bob, alice.me);
    assert!(!bob.s.controls.whispering.load(Ordering::Relaxed));
    assert_eq!(received_during(&alice, 300), 0, "Alice est tranquille");
    press(&carol, alice.me);
    assert!(heard(&alice), "sa voisine peut");

    // Gardé après un redémarrage.
    whispers(false);
    drop((alice.s, bob.s, carol.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let list = |nick: &str| {
        let c = join(&srv, nick);
        hear(&c, "canaux sans chuchotements", |m| match m {
            ServerMsg::NoWhispers(l) => Some(l.len()),
            _ => None,
        })
    };
    assert_eq!(list("Bob"), 1);
    assert_eq!(list("Carol"), 0, "elle ne sait rien du canal");
}

/// Pendant son partage, chacun choisit si on peut lui chuchoter : oui au départ.
#[test]
fn a_sharer_may_refuse_whispers() {
    let srv = server("chuchote-stream", |_| {});
    let alice = join(&srv, "Alice");
    let mut bob = join(&srv, "Bob");
    alice.s.controls.muted.store(true, Ordering::Relaxed);
    let home = alice.channel;
    move_to(&mut bob, home + 1);
    let refusing = |what: &str, wanted: &[ClientId]| {
        hear(&bob, what, |m| match m {
            ServerMsg::ShareNoWhispers(l) => (l == wanted).then_some(()),
            _ => None,
        });
    };
    let press = |id| {
        session::whisper(&bob.s.controls, &bob.s.sender(), Some(id));
        bob.s.controls.whisper.want(id);
        std::thread::sleep(Duration::from_millis(300));
    };
    let heard = || received_during(&alice, 400) > 5;
    let share = || {
        alice.s.send(Command::StartShare(ShareOptions {
            source: Source::Pattern,
            fps: 10,
            ..Default::default()
        }))
    };

    share();
    hear(&bob, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == alice.me && c.sharing => Some(()),
        _ => None,
    });
    press(alice.me);
    assert!(heard(), "accepté au départ");

    // Refusé au milieu d'un chuchotement, puis de nouveau accepté.
    alice.s.msg(ClientMsg::ShareWhispers(false));
    refusing("refus", &[alice.me]);
    assert_eq!(received_during(&alice, 400), 0, "elle refuse");
    press(audio::NOBODY);
    press(alice.me);
    assert!(!bob.s.controls.whispering.load(Ordering::Relaxed));
    alice.s.msg(ClientMsg::ShareWhispers(true));
    refusing("accord", &[]);
    press(audio::NOBODY);
    press(alice.me);
    assert!(heard(), "elle accepte");

    // Le refus ne vaut que le temps du partage, et tient pour le suivant.
    alice.s.msg(ClientMsg::ShareWhispers(false));
    refusing("nouveau refus", &[alice.me]);
    alice.s.send(Command::StopShare);
    refusing("fin du partage", &[]);
    press(audio::NOBODY);
    press(alice.me);
    assert!(heard(), "plus de partage");
    share();
    refusing("partage suivant", &[alice.me]);
    assert_eq!(received_during(&alice, 400), 0, "toujours refusé");
}

/// Chaque droit retiré à un rôle est refusé par le serveur, pas seulement
/// caché, et un canal peut le rendre.
#[test]
fn precise_rights_are_enforced() {
    use zogmate_proto::rights::{self, Access, ChannelAccess, RoleRule};
    let srv = server("droits", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    let mut table = hear(&alice, "droits", |m| match m {
        ServerMsg::RoleRights(r) => Some(r),
        _ => None,
    });
    become_admin(&srv, &alice);
    let gone = rights::LINKS | rights::NICKNAME | rights::PRIVATE | rights::SPEAK;
    for (key, r) in &mut table {
        match key {
            0 => *r &= !gone,
            1 => *r |= rights::ROLES,
            _ => {}
        }
    }
    // Seul un administrateur les règle.
    bob.s.msg(ClientMsg::SetRoleRights(table.clone()));
    refusal(&bob);
    alice.s.msg(ClientMsg::SetRoleRights(table));
    hear(&bob, "nouveaux droits", |m| match m {
        ServerMsg::RoleRights(r) => r
            .iter()
            .any(|(k, r)| *k == 0 && r & gone == 0)
            .then_some(()),
        _ => None,
    });
    let write = |target, text: &str| {
        bob.s.msg(ClientMsg::Chat {
            target,
            text: text.into(),
            file: None,
        })
    };
    write(ChatTarget::Channel(bob.channel), "voir https://exemple.fr");
    assert!(refusal(&bob).contains("lien"));
    write(ChatTarget::Client(alice.me), "psst");
    refusal(&bob);
    bob.s.msg(ClientMsg::SetNickname {
        nickname: "Robert".into(),
    });
    assert!(refusal(&bob).contains("pseudo"));

    // Sans le droit de parler, sa voix n'arrive à personne.
    for c in [&alice, &carol] {
        c.s.controls.muted.store(true, Ordering::Relaxed);
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(received_during(&carol, 500), 0, "Bob n'est pas entendu");
    // Le canal lui rend la parole et les liens, pas les messages privés.
    alice.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
        channel: bob.channel,
        access: Access {
            rules: vec![RoleRule {
                role: 0,
                allow: rights::SPEAK | rights::LINKS,
                deny: 0,
            }],
            ..Access::default()
        },
    }));
    std::thread::sleep(Duration::from_millis(400));
    assert!(received_during(&carol, 500) > 5, "Bob parle ici");
    say(&bob, "voir https://exemple.fr");

    // Administrateur du canal, on n'y accorde pas plus que ses propres droits.
    let chief = |allow| {
        ClientMsg::SetChannelAccess(ChannelAccess {
            channel: bob.channel + 1,
            access: Access {
                admins: vec![person(&bob, "Bob")],
                rules: vec![RoleRule {
                    role: 0,
                    allow,
                    deny: 0,
                }],
                ..Access::default()
            },
        })
    };
    alice.s.msg(chief(0));
    std::thread::sleep(Duration::from_millis(300));
    bob.s.msg(chief(rights::LINKS));
    assert!(refusal(&bob).contains("tu n'as pas"));

    // Rendu muet, puis de nouveau entendu.
    let muzzle = |by: &Client, on| by.s.msg(ClientMsg::Muzzle { client: bob.me, on });
    muzzle(&carol, true);
    refusal(&carol);
    muzzle(&alice, true);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(received_during(&carol, 500), 0, "Bob est muet");
    muzzle(&alice, false);
    std::thread::sleep(Duration::from_millis(400));
    assert!(received_during(&carol, 500) > 5);

    // « Donner des rôles » ne permet pas de dépasser le sien.
    set_role(&alice, &carol, Role::Moderator);
    for (who, role) in [(&bob, 2), (&carol, 2), (&alice, 0)] {
        carol.s.msg(ClientMsg::AssignIdentity {
            identity: who.identity.clone(),
            role,
        });
        refusal(&carol);
    }
}

/// La chaîne Twitch d'une personne : vue de tous, gardée après un redémarrage.
#[test]
fn twitch_channels_are_shared() {
    let srv = server("twitch", |c| c.twitch_lookup = false);
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let me = person(&bob, "Bob").identity;
    let channel = |c: &Client, wanted: &str| {
        let wanted = (me.clone(), wanted.to_string());
        hear(c, "chaîne Twitch", move |m| match m {
            ServerMsg::Twitch(l) => l
                .into_iter()
                .any(|l| (l.identity, l.channel) == wanted)
                .then_some(()),
            _ => None,
        });
    };
    bob.s.msg(ClientMsg::SetTwitch("pas une chaîne".into()));
    refusal(&bob);
    let url = "https://www.twitch.tv/Zogma";
    bob.s.msg(ClientMsg::SetTwitch(url.into()));
    channel(&alice, "zogma");
    srv.server.set_twitch_live(vec!["zogma".into()]);
    hear(&alice, "en direct", |m| match m {
        ServerMsg::TwitchLive(l) => (l == ["zogma"]).then_some(()),
        _ => None,
    });

    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    channel(&carol, "zogma");
}

/// Icônes des rôles, couleur du pseudo et pastille : vues de tous, réglées par
/// qui de droit, gardées après un redémarrage.
#[test]
fn role_icons_and_looks() {
    use zogmate_proto::{Look, NO_ROLE_ICON};
    let srv = server("apparences", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let me = person(&bob, "Bob").identity;
    become_admin(&srv, &alice);
    let icons = vec![(1, "🦊".to_string()), (2, NO_ROLE_ICON.to_string())];
    let seen = |c: &Client, wanted: &[(u8, String)]| {
        let wanted = wanted.to_vec();
        hear(c, "icônes", move |m| match m {
            ServerMsg::RoleIcons(l) => (l == wanted).then_some(()),
            _ => None,
        });
    };
    bob.s.msg(ClientMsg::SetRoleIcons(icons.clone()));
    refusal(&bob);
    // Un rôle qui n'existe pas n'a pas d'icône.
    let mut asked = icons.clone();
    asked.push((42, "star".into()));
    alice.s.msg(ClientMsg::SetRoleIcons(asked));
    seen(&bob, &icons);

    let look = |c: &Client, identity: &str| {
        let identity = identity.to_string();
        hear(c, "apparence", move |m| match m {
            ServerMsg::Looks(l) => l.into_iter().find(|l| l.identity == identity),
            _ => None,
        })
    };
    let dress = |mark: &str, name| ClientMsg::SetLook {
        name,
        badge: Some(0xff_112233),
        mark: mark.into(),
    };
    bob.s.msg(dress("ZOGMATE", Some(0xff8800)));
    let wanted = Look {
        identity: me.clone(),
        name: Some(0xff8800),
        badge: Some(0x112233),
        mark: "ZO".into(),
    };
    assert_eq!(look(&alice, &me), wanted);
    bob.s.msg(dress("👨‍👩‍👧", None));
    assert_eq!(look(&alice, &me).mark, "👨‍👩‍👧");
    // Un profil enregistré ensuite n'efface pas l'apparence.
    bob.s.msg(ClientMsg::SetProfile {
        avatar: None,
        about: "Bonjour".into(),
    });
    hear(&alice, "profil", |m| match m {
        ServerMsg::Profiles(p) => p.iter().any(|p| p.about == "Bonjour").then_some(()),
        _ => None,
    });

    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    seen(&carol, &icons);
    assert_eq!(look(&carol, &me).badge, Some(0x112233));
}

/// Silhouettes et lieux : vus de tous, gardés après un redémarrage, et refusés
/// quand ils n'existent pas ou à qui n'en a pas le droit.
#[test]
fn shapes_and_places() {
    use zogmate_proto::{FACES, PLACES, SHAPES, join_shape};
    let srv = server("silhouettes", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let me = person(&bob, "Bob").identity;
    become_admin(&srv, &alice);
    let shape = |c: &Client, wanted: u8| {
        let wanted = (me.clone(), wanted);
        hear(c, "silhouette", move |m| match m {
            ServerMsg::Shapes(l) => l.contains(&wanted).then_some(()),
            _ => None,
        });
    };
    bob.s.msg(ClientMsg::SetShape(SHAPES + 1));
    refusal(&bob);
    bob.s.msg(ClientMsg::SetShape(join_shape(4, FACES + 1)));
    refusal(&bob);
    bob.s.msg(ClientMsg::SetShape(4));
    shape(&alice, 4);
    // Le visage voyage avec la silhouette.
    let mine = join_shape(4, FACES);
    bob.s.msg(ClientMsg::SetShape(mine));
    shape(&alice, mine);

    let hall = bob.channel;
    let place = |place| ClientMsg::SetPlace {
        channel: hall,
        place,
    };
    let seen = |c: &Client, wanted: &[(u32, u8)]| {
        let wanted = wanted.to_vec();
        hear(c, "lieux", move |m| match m {
            ServerMsg::Places(l) => (l == wanted).then_some(()),
            _ => None,
        });
    };
    bob.s.msg(place(3));
    refusal(&bob);
    alice.s.msg(place(PLACES + 1));
    refusal(&alice);
    alice.s.msg(place(3));
    seen(&bob, &[(hall, 3)]);

    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    seen(&carol, &[(hall, 3)]);
    shape(&carol, mine);
}

/// La scène d'un canal : son lieu verrouillé et la taille de son écran ne se
/// règlent que par ses admins, arrivent chez tout le monde, et sont gardés.
#[test]
fn a_channel_admin_rules_the_scene() {
    use zogmate_proto::rights::{Access, ChannelAccess, Person};
    let srv = server("scene", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let me = person(&bob, "Bob").identity;
    become_admin(&srv, &alice);
    let channel = bob.channel;
    let lock = |locked| ClientMsg::LockPlace { channel, locked };
    let size = |size, moving| ClientMsg::SetScreenSize {
        channel,
        size,
        moving,
    };
    let locked = |c: &Client, wanted: &[u32]| {
        let wanted = wanted.to_vec();
        hear(c, "verrou", move |m| match m {
            ServerMsg::LockedPlaces(l) => (l == wanted).then_some(()),
            _ => None,
        });
    };
    let sized = |c: &Client, wanted: u8| {
        hear(c, "taille", move |m| match m {
            ServerMsg::ScreenSizes(l) => l.contains(&(channel, wanted)).then_some(()),
            _ => None,
        });
    };
    bob.s.msg(lock(true));
    refusal(&bob);
    bob.s.msg(size(50, false));
    refusal(&bob);
    for wrong in [0, 34, 101] {
        alice.s.msg(size(wrong, false));
        refusal(&alice);
    }
    alice.s.msg(lock(true));
    locked(&bob, &[channel]);
    // Au fil du geste, puis la taille où le coin est lâché.
    alice.s.msg(size(60, true));
    sized(&bob, 60);
    alice.s.msg(size(61, true));
    alice.s.msg(size(90, false));
    sized(&bob, 90);

    // Admin de ce seul canal, Bob peut maintenant le régler.
    let access = Access {
        admins: vec![Person {
            identity: me,
            name: "Bob".into(),
        }],
        ..Default::default()
    };
    alice.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
        channel,
        access,
    }));
    hear(&bob, "droits", |m| match m {
        ServerMsg::ChannelAccesses(l) => l.iter().any(|a| a.channel == channel).then_some(()),
        _ => None,
    });
    bob.s.msg(size(40, false));
    sized(&alice, 40);
    bob.s.msg(lock(false));
    locked(&alice, &[]);
    bob.s.msg(lock(true));
    locked(&alice, &[channel]);

    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    locked(&carol, &[channel]);
    sized(&carol, 40);
}

/// Une tenue : vue de tous, gardée après un redémarrage, retirée quand elle est
/// vide. Un objet inconnu du serveur passe, une tenue trop longue non.
#[test]
fn skins_are_shared() {
    use zogmate_proto::skin::MAX_SLOTS;
    let srv = server("tenues", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let me = person(&bob, "Bob").identity;
    let worn = |c: &Client, wanted: &[u8]| {
        let wanted = (me.clone(), wanted.to_vec());
        hear(c, "tenue", move |m| match m {
            ServerMsg::Skins(l) => l.contains(&wanted).then_some(()),
            _ => None,
        });
    };
    bob.s.msg(ClientMsg::SetSkin(vec![1; MAX_SLOTS + 1]));
    refusal(&bob);
    bob.s.msg(ClientMsg::SetSkin(vec![2, 0, 1, 0, 0]));
    worn(&alice, &[2, 0, 1]);
    bob.s.msg(ClientMsg::SetSkin(vec![0; 5]));
    worn(&alice, &[]);
    bob.s.msg(ClientMsg::SetSkin(vec![0, 0, 0, 250]));
    worn(&alice, &[0, 0, 0, 250]);
    // Un second outil et un tatouage dans le dos, à leurs places.
    let mut two = vec![0; zogmate_proto::skin::PLACES];
    (two[5], two[16], two[17]) = (9, 26, 3);
    bob.s.msg(ClientMsg::SetSkin(two.clone()));
    worn(&alice, &two);
    bob.s.msg(ClientMsg::SetSkin(vec![0, 0, 0, 250]));
    worn(&alice, &[0, 0, 0, 250]);

    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    worn(&carol, &[0, 0, 0, 250]);
}

/// La preuve de ce que quelqu'un a débloqué arrive chez les autres telle quelle,
/// y compris chez ceux qui viennent plus tard.
#[test]
fn receipts_are_relayed() {
    use zogmate_registre::signed::{Receipt, Seal, Unlocked};
    let srv = server("recus", |_| {});
    let seal = Seal::load_or_generate(&srv.dir).unwrap();
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let me = person(&bob, "Bob").identity;
    let mine = Unlocked {
        identity: me.clone(),
        all: false,
        items: vec![(2, 3)],
        since: Some(20_811),
        alpha: true,
        badges: vec![],
        shown: vec![],
        wishes: vec![],
    };
    let checked = |c: &Client| {
        let (me, key) = (me.clone(), seal.public());
        hear(c, "preuve", move |m| match m {
            ServerMsg::Receipts(l) => l.into_iter().find(|p| p.identity == me).map(|p| {
                let (body, signature) = (p.body, p.signature);
                Receipt { body, signature }.check(&key, &me)
            }),
            _ => None,
        })
    };
    let tell = |body: String, signature: String| {
        bob.s.msg(ClientMsg::SetReceipt { body, signature });
    };
    tell("{}".into(), "00".into());
    refusal(&bob);
    let receipt = seal.receipt(&mine);
    tell(receipt.body, receipt.signature);
    assert_eq!(checked(&alice), Some(mine.clone()));

    drop((alice.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    assert_eq!(checked(&carol), Some(mine));
}

fn older(c: &Client, place: Option<u32>) -> (Vec<String>, bool) {
    hear(c, "messages plus anciens", |m| match m {
        ServerMsg::Older {
            channel,
            messages,
            more,
        } if channel == place => Some((messages.into_iter().map(|m| m.text).collect(), more)),
        _ => None,
    })
}

fn search(c: &Client, text: &str, channel: Option<u32>) -> Vec<String> {
    // Le serveur limite la cadence des demandes.
    std::thread::sleep(Duration::from_millis(1100));
    c.s.msg(ClientMsg::Search {
        text: text.into(),
        channel,
        before: None,
    });
    hear(c, "résultats", |m| match m {
        ServerMsg::SearchResults {
            text: t, messages, ..
        } if t == text => Some(messages.into_iter().map(|m| m.text).collect()),
        _ => None,
    })
}

/// Fichiers rangés par le serveur, sans leurs fiches.
fn stored(srv: &TestServer) -> usize {
    let dir = std::fs::read_dir(srv.dir.join("data").join("files"));
    let names = dir.into_iter().flatten().flatten().map(|e| e.file_name());
    names.filter(|n| !n.to_string_lossy().contains('.')).count()
}

/// Plus aucun fichier rangé. Le serveur annonce la suppression juste avant
/// d'effacer le fichier : on lui laisse le temps de le faire.
fn none_left(srv: &TestServer, what: &str) {
    let end = Instant::now() + Duration::from_secs(5);
    while stored(srv) != 0 {
        assert!(Instant::now() < end, "fichier encore là : {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Un message supprimé emporte son fichier, où qu'il ait été écrit.
#[test]
fn deleted_messages_take_their_file_away() {
    let srv = server("fichiers-effaces", |c| c.history_size = 3);
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let src = srv.dir.join("secret.txt");
    std::fs::write(&src, "rien à voir").unwrap();
    let mut sent = 0;
    let mut give = |target: ChatTarget| {
        sent += 1;
        let text = format!("fichier {sent}");
        alice.s.send(Command::SendFile {
            target,
            path: src.clone(),
            text: text.clone(),
            marks: Default::default(),
        });
        hear(&alice, "écho du fichier", |m| match m {
            ServerMsg::Chat(m) if m.text == text => Some(m),
            _ => None,
        })
    };
    let places = [
        ChatTarget::Channel(alice.channel),
        ChatTarget::Server,
        ChatTarget::Client(bob.me),
    ];
    for target in places {
        let m = give(target);
        assert_eq!(stored(&srv), 1);
        alice.s.msg(ClientMsg::DeleteMessage { id: m.id });
        hear(&bob, "suppression", |d| match d {
            ServerMsg::MessageDeleted { id } if id == m.id => Some(()),
            _ => None,
        });
        none_left(&srv, &format!("{:?}", m.target));
        // Le lien gardé de côté ne sert plus à rien.
        bob.s.send(Command::Download {
            file: m.file.unwrap(),
            dest: srv.dir.join("reste"),
        });
        wait(&bob.s, "fichier disparu", |ev| match ev {
            Event::TransferFailed { .. } => Some(()),
            Event::DownloadDone { .. } => panic!("fichier encore servi"),
            _ => None,
        });
    }

    // Un message poussé hors de l'historique emporte aussi le sien.
    give(ChatTarget::Channel(alice.channel));
    assert_eq!(stored(&srv), 1);
    for i in 0..3 {
        // Le serveur limite la cadence des messages.
        std::thread::sleep(Duration::from_millis(1100));
        say(&alice, &format!("suite {i}"));
    }
    none_left(&srv, "historique");

    // Le ménage ne touche pas aux fichiers cités, ni à ceux d'hier.
    give(ChatTarget::Server);
    let lost = srv.dir.join("data/files").join("a".repeat(32));
    std::fs::write(&lost, "orphelin").unwrap();
    srv.server.sweep_files();
    assert_eq!(stored(&srv), 2);
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(40 * 86_400);
    for e in std::fs::read_dir(srv.dir.join("data/files")).unwrap() {
        let f = std::fs::File::options()
            .write(true)
            .open(e.unwrap().path())
            .unwrap();
        f.set_modified(long_ago).unwrap();
    }
    srv.server.sweep_files();
    assert_eq!(stored(&srv), 1);
    assert!(!lost.exists());
}

/// Un nouveau venu lit ce qui a été écrit dans Global avant lui, et remonte la
/// conversation page par page.
#[test]
fn global_history_and_older_pages() {
    let srv = server("anciens", |_| {});
    let alice = join(&srv, "Alice");
    assert_eq!(older(&alice, None), (vec![], false));
    for i in 0..3 {
        say_in(&alice, ChatTarget::Server, &format!("global {i}"));
    }
    let first = say(&alice, "le tout premier");
    let bob = join(&srv, "Bob");
    let (texts, more) = older(&bob, None);
    assert_eq!(texts, ["global 0", "global 1", "global 2"]);
    assert!(!more);
    drop((alice, bob));

    // Deux cent cinquante messages dans le canal.
    let path = srv.dir.join("data").join("history.jsonl");
    let all = std::fs::read_to_string(&path).unwrap();
    let mark = format!("\"id\":{first},");
    let line = all.lines().find(|l| l.contains(&mark)).unwrap();
    let many: Vec<String> = (0..250)
        .map(|i| {
            line.replace(&mark, &format!("\"id\":{},", 1000 + i))
                .replace("le tout premier", &format!("numéro {i}"))
        })
        .collect();
    std::fs::write(&path, all.clone() + &many.join("\n") + "\n").unwrap();
    let srv = restart(srv);
    let carol = join(&srv, "Carol");
    let (_, mut before) = hear(&carol, "historique", |m| match m {
        ServerMsg::History { messages, .. } => Some((messages.len(), messages[0].id)),
        _ => None,
    });
    let place = Some(carol.channel);
    let mut pages = Vec::new();
    loop {
        carol.s.msg(ClientMsg::LoadOlder {
            channel: place,
            before,
        });
        let (list, more) = hear(&carol, "page", |m| match m {
            ServerMsg::Older {
                channel,
                messages,
                more,
            } if channel == place => Some((messages, more)),
            _ => None,
        });
        assert!(list.iter().all(|m| m.id < before));
        assert!(list.is_sorted_by_key(|m| m.id));
        before = list[0].id;
        pages.push(list.len());
        if !more {
            assert_eq!(list[0].text, "le tout premier");
            break;
        }
        assert!(pages.len() < 10);
    }
    assert!(pages.len() >= 2, "{pages:?}");

    // Un canal qu'on ne lit pas ne se remonte pas.
    carol.s.msg(ClientMsg::LoadOlder {
        channel: Some(carol.channel + 1),
        before: u64::MAX,
    });
    assert!(refusal(&carol).contains("canal"));
    // Celui qu'on vient de demander à quitter non plus : l'application attend
    // d'être arrivée (`Knock::leaves`).
    carol.s.msg(ClientMsg::JoinChannel {
        channel: carol.channel + 1,
        password: None,
    });
    carol.s.msg(ClientMsg::LoadOlder {
        channel: place,
        before: u64::MAX,
    });
    assert_eq!(refusal(&carol), "tu n'es pas dans ce canal");
}

/// La recherche ne montre que ce que la personne peut lire.
#[test]
fn searching_messages() {
    let srv = server("recherche", |_| {});
    let alice = join(&srv, "Alice");
    let mut bob = join(&srv, "Bob");
    become_admin(&srv, &alice);
    say(&alice, "Rendez-vous à l'École samedi");
    say(&alice, "on se retrouve dimanche");
    let gone = say(&alice, "école annulée");
    say_in(&alice, ChatTarget::Server, "l'ECOLE est fermée");
    let home = bob.channel;
    let other = home + 1;
    move_to(&mut bob, other);
    say(&bob, "école du canal voisin");

    assert_eq!(
        search(&alice, "ecole", None),
        [
            "école du canal voisin",
            "l'ECOLE est fermée",
            "école annulée",
            "Rendez-vous à l'École samedi"
        ]
    );
    // Tous les mots, dans n'importe quel ordre.
    assert_eq!(
        search(&alice, "SAMEDI école", Some(home)),
        ["Rendez-vous à l'École samedi"]
    );
    assert!(search(&alice, "lundi", None).is_empty());
    // Supprimé : introuvable.
    alice.s.msg(ClientMsg::DeleteMessage { id: gone });
    hear(&alice, "suppression", |m| match m {
        ServerMsg::MessageDeleted { id } if id == gone => Some(()),
        _ => None,
    });
    assert_eq!(search(&alice, "ecole", Some(home)).len(), 1);

    // Canal fermé par un mot de passe : son contenu ne fuit pas par la recherche.
    alice.s.msg(ClientMsg::EditChannel {
        channel: other,
        name: "Voisin".into(),
        topic: String::new(),
        password: Some("chut".into()),
        keep_password: false,
        max_clients: None,
    });
    let carol = join(&srv, "Carol");
    assert!(
        !search(&carol, "ecole", None)
            .iter()
            .any(|t| t.contains("voisin"))
    );
    assert!(search(&carol, "ecole", Some(other)).is_empty());
}

/// Une sauvegarde par jour, sans les messages supprimés depuis, et qui se remet
/// en place.
#[test]
fn backups_come_back() {
    let srv = server("sauvegardes", |c| c.backups = 0);
    let data = srv.dir.join("data");
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    say(&alice, "gardé");
    let secret = say(&alice, "à oublier");
    srv.server.back_up(&data, 7);
    let days = zogmate_server::backup::list(&data);
    assert_eq!(days.len(), 1);
    let history = data.join("backups").join(&days[0]).join("history.jsonl");
    assert!(
        std::fs::read_to_string(&history)
            .unwrap()
            .contains("à oublier")
    );
    alice.s.msg(ClientMsg::DeleteMessage { id: secret });
    hear(&alice, "suppression", |m| match m {
        ServerMsg::MessageDeleted { .. } => Some(()),
        _ => None,
    });
    let kept = std::fs::read_to_string(&history).unwrap();
    assert!(kept.contains("gardé") && !kept.contains("à oublier"));
    let last = say(&alice, "écrit après la sauvegarde");

    // Serveur arrêté, sauvegarde remise.
    let TestServer { dir, _rt, .. } = srv;
    drop(alice);
    drop(_rt);
    std::thread::sleep(Duration::from_millis(300));
    zogmate_server::backup::restore(&data, &days[0]).unwrap();
    assert!(zogmate_server::backup::restore(&data, "1999-01-01").is_err());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cfg = Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        upnp: false,
        ..Default::default()
    };
    let running = rt.block_on(async { zogmate_server::start(&cfg, &data).unwrap() });
    let srv = TestServer {
        addr: running.addr.to_string(),
        fingerprint: running.fingerprint.clone(),
        key: None,
        web_port: None,
        server: running.server.clone(),
        dir,
        _rt: rt,
    };
    // Même identité de serveur, mêmes rôles, mêmes messages.
    let s = connect_as(&srv, "Alice", None, TransmitMode::Vad);
    let role = wait(&s, "bienvenue", |ev| match ev {
        Event::Server(ServerMsg::Welcome {
            your_id, clients, ..
        }) => clients.iter().find(|c| c.id == your_id).map(|c| c.role),
        Event::Disconnected { reason, .. } => panic!("{reason}"),
        _ => None,
    });
    assert_eq!(role, Role::Admin);
    let texts = wait(&s, "historique", |ev| match ev {
        Event::Server(ServerMsg::History { messages, .. }) => {
            Some(messages.into_iter().map(|m| m.text).collect::<Vec<_>>())
        }
        _ => None,
    });
    assert_eq!(texts, ["gardé"]);
    let bob = join(&srv, "Bob");
    assert!(say(&bob, "la suite") > last);
}

/// Le partage est en H.264 tant que tout le monde sait le lire, et revient au
/// JPEG sinon.
#[test]
fn shares_use_video_when_everyone_can_read_it() {
    let srv = server("video", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    carol.s.msg(ClientMsg::CanH264(false));
    alice.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        fps: 20,
        ..Default::default()
    }));
    hear(&bob, "partage", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == alice.me && c.sharing => Some(()),
        _ => None,
    });
    let until = |c: &Client, video: bool| {
        let start = Instant::now();
        let mut seen = 0;
        while seen < 5 {
            let view = c.s.screens.lock().unwrap();
            let now = view.get(&alice.me).map(|s| (s.video, s.version, s.width));
            drop(view);
            if now.is_some_and(|(v, n, w)| v == video && n > 0 && w > 0) {
                seen += 1;
            } else {
                seen = 0;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "H.264 {video} attendu : {now:?}"
            );
            std::thread::sleep(Duration::from_millis(80));
        }
    };
    bob.s.send(Command::Watch(alice.me));
    until(&bob, true);
    carol.s.send(Command::Watch(alice.me));
    until(&carol, false);
    until(&bob, false);
    carol.s.send(Command::Unwatch(alice.me));
    until(&bob, true);
    // Un lecteur qui lâche en cours de route reçoit aussitôt du JPEG.
    bob.s.msg(ClientMsg::CanH264(false));
    until(&bob, false);
}

/// Un clip garde les derniers instants d'un partage : l'image, son son et la voix
/// de celui qui partage, mais pas ce qu'il me chuchote.
#[test]
fn clips_keep_the_last_moments_of_a_share() {
    let srv = server("clips", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    bob.s.controls.muted.store(true, Ordering::Relaxed);
    assert!(bob.s.controls.clips.cut(alice.me).is_err());
    alice.s.send(Command::StartShare(ShareOptions {
        source: Source::Pattern,
        fps: 20,
        ..Default::default()
    }));
    wait(&alice.s, "partage démarré", |ev| {
        matches!(ev, Event::ShareStarted).then_some(())
    });
    bob.s.send(Command::Watch(alice.me));

    // Les `last` dernières secondes : (durée, images complètes, trames de son).
    let clip = |name: &str, last: f64| {
        let path = srv.dir.join("clips").join(name);
        let all = bob.s.controls.clips.cut(alice.me).unwrap();
        let long = all.seconds();
        all.trim(long - last, long).save(&path).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let size = file.metadata().unwrap().len();
        let mut file = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), size).unwrap();
        let count = file.sample_count(1).unwrap();
        let keys = (1..=count).filter(|i| file.read_sample(1, *i).unwrap().unwrap().is_sync);
        let keys = keys.count();
        let sound = file.tracks().get(&2).map_or(0, |t| t.sample_count());
        (file.duration().as_secs_f64(), keys, sound)
    };

    // Le serveur redemande une image complète de temps en temps, sans quoi les
    // clips d'un long partage n'auraient pas de début.
    let start = Instant::now();
    std::thread::sleep(Duration::from_secs(10));
    let (long, sound) = loop {
        let (long, keys, sound) = clip("voix.mp4", 90.0);
        if keys >= 2 {
            break (long, sound);
        }
        let waited = start.elapsed();
        assert!(waited < Duration::from_secs(25), "{keys} image complète");
        std::thread::sleep(Duration::from_millis(500));
    };
    let waited = start.elapsed().as_secs_f64();
    assert!((8.0..waited + 1.0).contains(&long), "{long} s");
    assert!(sound as f64 > long * 40.0, "{sound} trames de son");

    // Alice ne parle plus qu'à Bob : le clip suivant est muet.
    alice.s.controls.whisper.want(bob.me);
    session::whisper(&alice.s.controls, &alice.s.sender(), Some(bob.me));
    std::thread::sleep(Duration::from_secs(8));
    let heard = bob.s.controls.whispers_in.lock().unwrap().clone();
    assert!(heard.contains_key(&alice.me), "Bob entend le chuchotement");
    let (long, _, sound) = clip("chuchote.mp4", 5.0);
    assert!((4.8..5.2).contains(&long), "{long} s");
    assert_eq!(sound, 0, "le chuchotement est dans le clip");

    bob.s.send(Command::Unwatch(alice.me));
    let start = Instant::now();
    while bob.s.controls.clips.cut(alice.me).is_ok() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "clip gardé en mémoire"
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    // Regardé à nouveau, puis on quitte le serveur : rien ne reste non plus.
    bob.s.send(Command::Watch(alice.me));
    let controls = bob.s.controls.clone();
    let start = Instant::now();
    while controls.clips.cut(alice.me).is_err() {
        assert!(start.elapsed() < Duration::from_secs(10), "pas d'image");
        std::thread::sleep(Duration::from_millis(50));
    }
    // La fin de l'ancien flux ne referme pas le nouveau.
    std::thread::sleep(Duration::from_secs(1));
    assert!(controls.clips.cut(alice.me).is_ok(), "partage refermé");
    drop(bob);
    assert!(controls.clips.cut(alice.me).is_err(), "clip gardé");
}

/// « / » est réservé dans les noms de canaux.
#[test]
fn channel_name_rejects_slash() {
    let srv = server("slash", |_| {});
    let eve = join(&srv, "Eve");
    eve.s.msg(ClientMsg::CreateChannel {
        name: "Jeux/Escouade 1".into(),
        parent: None,
        password: None,
        permanent: false,
    });
    let err = wait(&eve.s, "refus du /", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        Event::Server(ServerMsg::ChannelCreated(c)) => {
            panic!("canal « {} » créé à tort", c.name)
        }
        _ => None,
    });
    assert!(err.contains('/'), "message : {err}");
    // Un nom normal passe toujours.
    eve.s.msg(ClientMsg::CreateChannel {
        name: "Escouade".into(),
        parent: None,
        password: None,
        permanent: false,
    });
    let made = wait(&eve.s, "canal créé", |ev| match ev {
        Event::Server(ServerMsg::ChannelCreated(c)) => Some(c.name),
        Event::Server(ServerMsg::Error { message }) => panic!("refus inattendu : {message}"),
        _ => None,
    });
    assert_eq!(made, "Escouade");
}

/// Après deux erreurs, le mot de passe d'un canal se fait attendre, sans gêner
/// l'entrée d'un autre canal.
#[test]
fn channel_password_slows_down() {
    let srv = server("essais", |_| {});
    let guest = join(&srv, "Invité");
    // Un canal temporaire disparaît quand il se vide : chacun garde le sien.
    let hosts = [join(&srv, "Anna"), join(&srv, "Bruno")];
    let mut made = Vec::new();
    for (host, name) in hosts.iter().zip(["Un", "Deux"]) {
        host.s.msg(ClientMsg::CreateChannel {
            name: name.into(),
            parent: None,
            password: Some("sésame".into()),
            permanent: false,
        });
        made.push(wait(&guest.s, "canal créé", |ev| match ev {
            Event::Server(ServerMsg::ChannelCreated(c)) if c.name == name => Some(c.id),
            _ => None,
        }));
    }
    let enter = |channel, password: &str| {
        guest.s.msg(ClientMsg::JoinChannel {
            channel,
            password: Some(password.into()),
        })
    };
    let refused = || {
        wait(&guest.s, "refus", |ev| match ev {
            Event::Server(ServerMsg::Error { message }) => Some(message),
            _ => None,
        })
    };
    for _ in 0..3 {
        enter(made[0], "faux");
        let message = refused();
        assert!(message.contains("incorrect"), "message : {message}");
    }
    enter(made[0], "sésame");
    let message = refused();
    assert!(message.contains("réessaie dans"), "message : {message}");
    enter(made[1], "sésame");
    wait(&guest.s, "entrée dans l'autre canal", |ev| match ev {
        Event::Server(ServerMsg::ClientMoved { id, channel, .. })
            if id == guest.me && channel == made[1] =>
        {
            Some(())
        }
        _ => None,
    });
}

fn play(c: &Client, act: Act) {
    c.s.msg(ClientMsg::Game(act));
}

/// Attend que la table de cette personne soit comme il faut.
fn table<T>(c: &Client, what: &str, mut f: impl FnMut(&Table) -> Option<T>) -> T {
    wait(&c.s, what, |ev| match ev {
        Event::Server(ServerMsg::Table(Some(t)) | ServerMsg::Poker(t, _)) => f(&t),
        _ => None,
    })
}

fn drawing(t: &Table) -> Option<&games::DrawView> {
    match &t.stage {
        Stage::Draw(d) => Some(d),
        _ => None,
    }
}

/// Un village de cinq : chacun ne connaît que sa carte, le Loup-garou choisit une
/// victime, puis tous votent contre lui.
#[test]
fn a_werewolf_is_voted_out() {
    use zogmate_proto::wolves::{
        Fate, Role, WolfAct, WolfEnding, WolfPhase, WolvesSetup, WolvesView,
    };
    fn village(t: &Table) -> Option<&WolvesView> {
        match &t.stage {
            Stage::Wolves(w) => Some(w),
            _ => None,
        }
    }
    let at = |c: &Client, phase: WolfPhase| {
        table(c, "un moment du village", |t| {
            village(t).filter(|v| v.phase == phase).cloned()
        })
    };
    let srv = server("village", |_| {});
    let all = ["Ana", "Bob", "Zoe", "Max", "Lou"].map(|n| join(&srv, n));
    let ana = &all[0];
    play(
        ana,
        Act::Open(Setup::Wolves(WolvesSetup {
            seer: false,
            witch: false,
            hunter: false,
            cupid: false,
            girl: false,
            mayor: false,
            ..Default::default()
        })),
    );
    table(ana, "table", |t| (t.seats.len() == 1).then_some(()));
    for (n, c) in all.iter().enumerate().skip(1) {
        play(c, Act::Join);
        table(ana, "une personne de plus", |t| {
            (t.seats.len() == n + 1).then_some(())
        });
    }
    play(ana, Act::Start);
    let views: Vec<WolvesView> = all.iter().map(|c| at(c, WolfPhase::Roles)).collect();
    for (i, v) in views.iter().enumerate() {
        assert_eq!(v.known, [(i as u8, v.role.unwrap())]);
    }
    let is_wolf = |v: &WolvesView| v.role == Some(Role::Wolf);
    let wolf = views.iter().position(is_wolf).unwrap();
    let prey = (wolf + 1) % 5;
    for c in &all {
        play(c, Act::Wolves(WolfAct::Ready));
    }
    let left = table(&all[prey], "la nuit", |t| {
        let v = village(t).filter(|v| v.phase == WolfPhase::Wolves)?;
        Some((v.may, v.marks.len(), t.total))
    });
    assert_eq!(left, (false, 0, 0), "le temps ne se montre qu'à la meute");
    // La nuit, une réaction trahirait qui est réveillé.
    all[prey].s.msg(ClientMsg::Cheer("😂".into()));
    assert!(refusal(&all[prey]).contains("nuit"));
    at(&all[wolf], WolfPhase::Wolves);
    play(&all[wolf], Act::Wolves(WolfAct::Mark(prey as u8)));
    let news = at(&all[wolf], WolfPhase::News);
    assert_eq!(news.news, [(prey as u8, Fate::Night)]);
    for c in &all {
        at(c, WolfPhase::Debate);
        play(c, Act::Wolves(WolfAct::Ready));
    }
    for c in &all {
        at(c, WolfPhase::Vote);
        play(c, Act::Wolves(WolfAct::Vote(Some(wolf as u8))));
    }
    let verdict = at(&all[prey], WolfPhase::Verdict);
    assert_eq!(verdict.chased, Some(wolf as u8));
    let end = at(&all[prey], WolfPhase::Over);
    assert_eq!(end.ending, Some(WolfEnding::Village));
    assert!(end.winners.contains(&(prey as u8)) && !end.winners.contains(&(wolf as u8)));
}

/// Une nuit au refuge : personne ne sait qui souffle, sauf lui. Quelqu'un sonne la
/// cloche, et tous le chassent.
#[test]
fn a_blower_is_chased() {
    use zogmate_proto::refuge::{Ending, Place, RefugeAct, RefugePhase, RefugeView, SPEED, Spot};
    use zogmate_server::games::chart::{chart, far, pack, unpack};
    fn night(t: &Table) -> Option<&RefugeView> {
        match &t.stage {
            Stage::Refuge(r) => Some(r),
            _ => None,
        }
    }
    let srv = server("refuge", |_| {});
    let all = ["Ana", "Bob", "Zoe", "Max"].map(|n| join(&srv, n));
    let ana = &all[0];
    play(ana, Act::Open(Setup::new(games::Kind::Refuge)));
    // Une demande arrivée avant la table serait refusée.
    table(ana, "table", |t| (t.seats.len() == 1).then_some(()));
    for (n, c) in all.iter().enumerate().skip(1) {
        play(c, Act::Join);
        table(ana, "une personne de plus", |t| {
            (t.seats.len() == n + 1).then_some(())
        });
    }
    play(ana, Act::Start);
    let blowers: Vec<Vec<u8>> = (all.iter())
        .map(|c| table(c, "rôle", |t| night(t).map(|r| r.blowers.clone())))
        .collect();
    let known: Vec<usize> = (0..4).filter(|i| !blowers[*i].is_empty()).collect();
    let [blower] = known[..] else {
        panic!("un seul le sait : {blowers:?}");
    };
    assert_eq!(blowers[blower], [blower as u8]);
    table(ana, "la nuit", |t| {
        night(t).filter(|r| r.phase == RefugePhase::Night).map(drop)
    });
    // Ana va jusqu'à la cloche, à son pas, et la sonne.
    let (me, leap): (Spot, u8) = wait(&ana.s, "où je suis", |ev| match ev {
        Event::Server(ServerMsg::Steps(s)) => Some((s.me, s.leap)),
        _ => None,
    });
    let (mut at, bell) = (unpack(me), chart(Place::Refuge).bell);
    for _ in 0..200 {
        if far(at, bell) < 1.0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        let k = SPEED * 0.05 / far(at, bell);
        let by = ((bell.0 - at.0) * k, (bell.1 - at.1) * k);
        at = chart(Place::Refuge).slide(at, by);
        play(ana, Act::Refuge(RefugeAct::Walk { at: pack(at), leap }));
    }
    // La nuit, une réaction trahirait qui est là.
    ana.s.msg(ClientMsg::Cheer("😂".into()));
    assert!(refusal(ana).contains("nuit"));
    play(ana, Act::Refuge(RefugeAct::Bell));
    for c in &all {
        let caller = table(c, "réunion", |t| {
            night(t)
                .filter(|r| r.phase == RefugePhase::Meeting)
                .map(|r| (r.caller, r.found))
        });
        assert_eq!(caller, (Some(0), None));
        play(c, Act::Refuge(RefugeAct::Vote(Some(blower as u8))));
    }
    // Les derniers mots et le verdict durent presque dix secondes : on les attend l'un
    // après l'autre, sans quoi une machine chargée dépasse le délai.
    let witness = &all[(blower + 1) % 4];
    table(witness, "verdict", |t| {
        night(t)
            .filter(|r| r.phase == RefugePhase::Verdict)
            .map(drop)
    });
    let end = table(witness, "fin", |t| {
        night(t).filter(|r| r.phase == RefugePhase::Over).cloned()
    });
    assert_eq!(end.ending, Some(Ending::Chased));
    assert_eq!(end.blowers, [blower as u8]);
}

/// Un dessin à deviner, du salon au mot trouvé. Le mot ne va qu'à qui le sait.
#[test]
fn a_drawing_is_guessed() {
    let srv = server("gribouille", |_| {});
    let (ana, bob, zoe) = (join(&srv, "Ana"), join(&srv, "Bob"), join(&srv, "Zoe"));
    let mine: Vec<String> = (0..12)
        .map(|i| format!("Zogmot{}", "abcdefghijkl".chars().nth(i).unwrap()))
        .collect();
    let setup = games::DrawSetup {
        words: mine.clone(),
        only_mine: true,
        rounds: 1,
        ..Default::default()
    };
    play(&ana, Act::Open(Setup::Draw(setup)));
    // Les mots ajoutés ne vont qu'à celui qui gère.
    let words = |t: &Table| match &t.setup {
        Setup::Draw(d) => Some((d.words.len(), t.custom)),
        _ => None,
    };
    assert_eq!(table(&ana, "table", words), (12, 12));
    assert_eq!(table(&bob, "table", words), (0, 12));
    play(&bob, Act::Start);
    wait(&bob.s, "refus", |ev| match ev {
        Event::Server(ServerMsg::Error { message }) => Some(message),
        _ => None,
    });
    play(&bob, Act::Join);
    // Chacun son tour : l'ordre d'arrivée donne le numéro de place.
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&zoe, Act::Join);
    table(&ana, "trois joueurs", |t| {
        (t.seats.len() == 3).then_some(())
    });
    play(&ana, Act::Start);
    let choices = table(&ana, "mots au choix", |t| {
        drawing(t).map(|d| d.choices.clone())
    });
    assert_eq!(choices.len(), 3);
    assert!(table(&bob, "le choix se cache", |t| drawing(t)
        .map(|d| d.choices.is_empty())));
    play(&ana, Act::Pick(1));
    let word = table(&ana, "mot", |t| {
        drawing(t)
            .filter(|d| d.phase == DrawPhase::Drawing)
            .map(|d| d.word.clone())
    });
    assert!(mine.contains(&word));
    let seen = table(&bob, "mot caché", |t| {
        drawing(t)
            .filter(|d| d.phase == DrawPhase::Drawing)
            .map(|d| d.word.clone())
    });
    assert_eq!(seen, "_______");
    let line = Ink::Line {
        start: true,
        ink: 1,
        width: 12,
        points: vec![(10, 10), (400, 300)],
    };
    play(&ana, Act::Ink(vec![line.clone()]));
    let inked = |ev| match ev {
        Event::Server(ServerMsg::Inked { strokes, .. }) if !strokes.is_empty() => Some(strokes),
        _ => None,
    };
    assert_eq!(wait(&bob.s, "trait", inked), std::slice::from_ref(&line));
    // Qui arrive en route voit la feuille entière.
    let max = join(&srv, "Max");
    assert_eq!(wait(&max.s, "feuille", inked), [line]);
    play(&bob, Act::Guess(format!("  {} ", word.to_uppercase())));
    let found = |ev| match ev {
        Event::Server(ServerMsg::Said(s)) => Some(s),
        _ => None,
    };
    assert_eq!(wait(&zoe.s, "trouvé", found), Said::Found { seat: 1 });
    // Ce que dit qui a trouvé ne va pas à qui cherche encore.
    play(&bob, Act::Guess(word.clone()));
    assert!(matches!(wait(&ana.s, "trouvé", found), Said::Found { .. }));
    assert!(matches!(
        wait(&ana.s, "aparté", found),
        Said::Guess { secret: true, .. }
    ));
    let short = word[..word.len() - 1].to_lowercase();
    play(&zoe, Act::Guess(short.clone()));
    match wait(&zoe.s, "à une lettre près", found) {
        Said::Guess { text, secret, .. } => assert_eq!((text, secret), (short, false)),
        s => panic!("{s:?}"),
    }
    assert!(matches!(wait(&zoe.s, "presque", found), Said::Near { .. }));
    play(&zoe, Act::Guess(word.clone()));
    let scores = table(&zoe, "mot montré", |t| {
        drawing(t)
            .filter(|d| d.phase == DrawPhase::Reveal)
            .map(|d| {
                (
                    d.word.clone(),
                    t.seats.iter().map(|s| s.score).collect::<Vec<_>>(),
                )
            })
    });
    assert_eq!(scores.0, word);
    assert!(scores.1[1] > scores.1[2] && scores.1[0] > 0, "{scores:?}");
    // Le gérant s'en va : un autre prend la suite.
    play(&ana, Act::Leave);
    table(&bob, "nouveau gérant", |t| {
        (t.host == bob.identity).then_some(())
    });
    play(&bob, Act::Close);
    wait(&zoe.s, "fermée", |ev| match ev {
        Event::Server(ServerMsg::Table(None)) => Some(()),
        _ => None,
    });
}

/// Une partie de poker jouée jusqu'au bout ; personne ne reçoit les cartes des
/// autres avant qu'elles se montrent.
#[test]
fn a_poker_game_ends() {
    let srv = server("poker", |_| {});
    let (ana, bob) = (join(&srv, "Ana"), join(&srv, "Bob"));
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&ana, Act::Start);
    let end = Instant::now() + Duration::from_secs(90);
    let mut done = [None, None];
    while done.iter().any(Option::is_none) {
        assert!(Instant::now() < end, "la partie ne finit pas");
        for (i, c) in [&ana, &bob].into_iter().enumerate() {
            while let Ok(ev) = c.s.events.try_recv() {
                let Event::Server(ServerMsg::Poker(t, _)) = ev else {
                    continue;
                };
                match &t.stage {
                    Stage::Over(order) => done[i] = Some(order.clone()),
                    Stage::Poker(p) => {
                        let chips: u32 = p.hands.iter().map(|h| h.chips).sum();
                        let pot = if p.over { 0 } else { p.pot };
                        assert_eq!(chips + pot, 2 * games::CHIPS);
                        if !p.over && p.turn.is_some() {
                            assert_eq!(p.hands[1 - i].cards, [games::HIDDEN; 2]);
                            assert!(p.hands[i].cards.iter().all(|c| *c < 52));
                        }
                        if p.turn == Some(i as u8) {
                            // Tout sur la table : la partie finit vite.
                            let all = Move::Raise(p.raise.1);
                            play(c, Act::Play(if p.raise.1 > 0 { all } else { Move::Call }));
                        }
                    }
                    _ => {}
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(done[0], done[1]);
    play(&ana, Act::Again);
    table(&bob, "une autre", |t| {
        (t.stage == Stage::Waiting).then_some(())
    });
}

fn recess<T>(c: &Client, what: &str, mut f: impl FnMut(&games::Recess) -> Option<T>) -> T {
    wait(&c.s, what, |ev| match ev {
        Event::Server(ServerMsg::Recess(r)) => f(&r),
        _ => None,
    })
}

/// Le gérant met la partie en pause : l'heure s'arrête, personne ne joue, puis tout
/// reprend. Les autres joueurs votent, et il faut plus de la moitié des voix.
#[test]
fn a_game_takes_a_break() {
    let srv = server("pause", |_| {});
    let (ana, bob, zoe) = (join(&srv, "Ana"), join(&srv, "Bob"), join(&srv, "Zoé"));
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&zoe, Act::Join);
    table(&ana, "trois joueurs", |t| {
        (t.seats.len() == 3).then_some(())
    });
    // Rien à mettre en pause avant le début.
    play(&ana, Act::Pause(true));
    assert!(refusal(&ana).contains("rien à mettre en pause"));
    play(&ana, Act::Start);
    let turn = |t: &Table| match &t.stage {
        Stage::Poker(p) => p.turn,
        _ => None,
    };
    let first = table(&ana, "départ", turn);
    let players = [&ana, &bob, &zoe];

    play(&ana, Act::Pause(true));
    let by = recess(&bob, "en pause", |r| r.paused.clone());
    assert_eq!((by.by.as_str(), by.voted), ("Ana", false));
    let left = table(&bob, "heure arrêtée", |t| Some(t.left));
    let actor = players[usize::from(first)];
    play(actor, Act::Play(Move::Fold));
    assert!(refusal(actor).contains("en pause"));
    std::thread::sleep(Duration::from_millis(1500));
    // Une nouvelle vue de la table montre la même heure.
    play(&ana, Act::Remove(zoe.identity.clone()));
    let now = table(&bob, "toujours arrêtée", |t| Some(t.left));
    assert!(now.abs_diff(left) < 100 || now == 30_000, "{left} {now}");
    play(&ana, Act::Pause(false));
    recess(&bob, "reprise", |r| r.paused.is_none().then_some(()));
    let (turned, left) = table(&bob, "à quelqu'un", |t| Some((turn(t)?, t.left)));
    assert!(left > 25_000, "{left}");
    play(players[usize::from(turned)], Act::Play(Move::Fold));
    table(&bob, "le coup se joue", |t| {
        matches!(&t.stage, Stage::Poker(p) if p.over).then_some(())
    });

    // À deux, il faut les deux voix. Qui regarde ne vote pas.
    play(&bob, Act::Pause(true));
    let vote = recess(&ana, "vote", |r| r.ballot.clone());
    assert!(vote.pause && vote.mine.is_none());
    assert_eq!((vote.yes, vote.no, vote.voters), (1, 0, 2));
    play(&zoe, Act::Ballot(true));
    assert!(refusal(&zoe).contains("joues pas"));
    play(&ana, Act::Ballot(false));
    recess(&bob, "refusée", |r| {
        (r.ballot.is_none() && r.paused.is_none()).then_some(())
    });
    play(&bob, Act::Pause(true));
    assert!(refusal(&bob).contains("refusée"));
}

/// Deux voix sur trois mettent un dessin en pause, puis le reprennent.
#[test]
fn a_majority_pauses_a_game() {
    let srv = server("majorite", |_| {});
    let (ana, bob, zoe) = (join(&srv, "Ana"), join(&srv, "Bob"), join(&srv, "Zoé"));
    play(&ana, Act::Open(Setup::new(games::Kind::Draw)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    play(&zoe, Act::Join);
    table(&ana, "trois joueurs", |t| {
        (t.seats.len() == 3).then_some(())
    });
    play(&ana, Act::Start);
    table(&bob, "départ", |t| drawing(t).map(|_| ()));
    play(&bob, Act::Pause(true));
    recess(&zoe, "vote", |r| r.ballot.clone());
    play(&zoe, Act::Ballot(true));
    let by = recess(&ana, "votée", |r| r.paused.clone());
    assert_eq!((by.by.as_str(), by.voted), ("Bob", true));
    play(&ana, Act::Pick(0));
    assert!(refusal(&ana).contains("en pause"));
    // On vote aussi la reprise, sans attendre le gérant.
    play(&zoe, Act::Pause(false));
    let vote = recess(&bob, "vote de reprise", |r| {
        r.ballot.clone().filter(|b| !b.pause)
    });
    assert_eq!((vote.by.as_str(), vote.voters), ("Zoé", 3));
    play(&bob, Act::Ballot(true));
    recess(&ana, "reprise", |r| r.paused.is_none().then_some(()));
    play(&ana, Act::Pick(0));
    table(&bob, "le dessin reprend", |t| {
        (drawing(t)?.phase == DrawPhase::Drawing).then_some(())
    });
}

/// Qui regarde s'assoit avec les spectateurs. Il en sort s'il se lève, s'il joue ou
/// s'il s'en va, et la tribune se vide avec la partie.
#[test]
fn onlookers_have_their_own_seats() {
    let srv = server("tribune", |_| {});
    let (ana, bob, zoe) = (join(&srv, "Ana"), join(&srv, "Bob"), join(&srv, "Zoé"));
    let stands = |c: &Client, what: &str, want: &[u32]| {
        wait(&c.s, what, |ev| match ev {
            Event::Server(ServerMsg::Stands(all)) => (all == want).then_some(()),
            _ => None,
        })
    };
    play(&bob, Act::Watch(true));
    assert!(refusal(&bob).contains("pas de partie"));
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    // Qui joue n'est pas spectateur.
    play(&ana, Act::Watch(true));
    assert!(refusal(&ana).contains("joues déjà"));
    play(&bob, Act::Watch(true));
    stands(&ana, "Bob assis", &[bob.me]);
    play(&zoe, Act::Watch(true));
    stands(&ana, "Zoé à côté", &[bob.me, zoe.me]);
    // Qui arrive voit la tribune, avant la table.
    let tom = join(&srv, "Tom");
    stands(&tom, "tribune à l'arrivée", &[bob.me, zoe.me]);
    table(&tom, "table à l'arrivée", |_| Some(()));
    // Il se lève, se rassoit derrière, puis prend une place de joueur.
    play(&bob, Act::Watch(false));
    stands(&ana, "Bob levé", &[zoe.me]);
    play(&bob, Act::Watch(true));
    stands(&ana, "Bob revenu", &[zoe.me, bob.me]);
    play(&bob, Act::Join);
    stands(&ana, "Bob joue", &[zoe.me]);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    // On s'assoit aussi pendant la partie.
    play(&ana, Act::Start);
    table(&tom, "départ", |t| {
        matches!(t.stage, Stage::Poker(_)).then_some(())
    });
    play(&tom, Act::Watch(true));
    stands(&ana, "Tom pendant la partie", &[zoe.me, tom.me]);
    zoe.s.send(Command::Disconnect);
    stands(&ana, "Zoé partie", &[tom.me]);
    // Une nouvelle partie part d'une tribune vide.
    play(&ana, Act::Close);
    wait(&tom.s, "partie fermée", |ev| match ev {
        Event::Server(ServerMsg::Table(None)) => Some(()),
        _ => None,
    });
    play(&ana, Act::Open(Setup::new(games::Kind::Draw)));
    stands(&tom, "tribune vide", &[]);
}

/// Regarder une partie sans entrer dans son canal : on la voit comme un spectateur,
/// sans pouvoir y toucher, et seulement si on pourrait y entrer.
#[test]
fn a_game_is_watched_from_another_channel() {
    let srv = server("de-loin", |_| {});
    let (mut ana, mut bob) = (join(&srv, "Ana"), join(&srv, "Bob"));
    let zoe = join(&srv, "Zoé");
    become_admin(&srv, &ana);
    ana.s.msg(ClientMsg::CreateChannel {
        name: "Arcade".into(),
        parent: None,
        password: None,
        permanent: false,
    });
    let arcade = hear(&zoe, "canal", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Arcade" => Some(c.id),
        _ => None,
    });
    let watch = |c: &Client, to: Option<u32>| c.s.msg(ClientMsg::WatchGame(to));
    let nothing = |c: &Client, what: &str| {
        hear(c, what, |m| {
            matches!(m, ServerMsg::Table(None)).then_some(())
        })
    };
    // Rien à y voir encore.
    watch(&zoe, Some(arcade));
    assert!(refusal(&zoe).contains("accès"));

    move_to(&mut ana, arcade);
    move_to(&mut bob, arcade);
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&ana, Act::Start);
    let poker = |t: &Table| match &t.stage {
        Stage::Poker(p) => Some(p.clone()),
        _ => None,
    };
    table(&ana, "départ", |t| poker(t).map(|_| ()));

    // Zoé reste dans son canal et voit la table, sans les cartes.
    watch(&zoe, Some(arcade));
    let turn = table(&zoe, "vue de loin", |t| {
        let p = poker(t)?;
        assert_eq!((t.channel, t.me), (arcade, None));
        assert!(p.hands.iter().all(|h| h.cards == [games::HIDDEN; 2]));
        p.turn
    });
    play(&zoe, Act::Leave);
    assert!(refusal(&zoe).contains("autre canal"));
    // La suite lui arrive aussi.
    play([&ana, &bob][usize::from(turn)], Act::Play(Move::Fold));
    table(&zoe, "coup fini", |t| poker(t)?.over.then_some(()));

    // Elle arrête, puis revient ; la partie fermée la rend à son canal.
    watch(&zoe, None);
    nothing(&zoe, "plus rien à voir");
    watch(&zoe, Some(arcade));
    table(&zoe, "revue", |t| (t.channel == arcade).then_some(()));
    play(&ana, Act::Close);
    nothing(&zoe, "partie fermée");

    // Un dessin en cours arrive avec ses traits, et le mot reste caché.
    play(&ana, Act::Open(Setup::new(games::Kind::Draw)));
    let sketch = |t: &Table, n| t.setup.kind() == games::Kind::Draw && t.seats.len() == n;
    table(&bob, "table", |t| sketch(t, 1).then_some(()));
    play(&bob, Act::Join);
    table(&ana, "deux", |t| sketch(t, 2).then_some(()));
    play(&ana, Act::Start);
    let artist = table(&ana, "choix", |t| drawing(t).map(|d| d.artist));
    let artist = [&ana, &bob][usize::from(artist)];
    play(artist, Act::Pick(0));
    table(artist, "dessin", |t| {
        (drawing(t)?.phase == DrawPhase::Drawing).then_some(())
    });
    let stroke = Ink::Fill { ink: 3, at: (5, 5) };
    play(artist, Act::Ink(vec![stroke.clone()]));
    let other = if artist.me == ana.me { &bob } else { &ana };
    let inked = |c: &Client| {
        hear(c, "trait", |m| match m {
            ServerMsg::Inked { strokes, .. } if !strokes.is_empty() => Some(strokes),
            _ => None,
        })
    };
    inked(other);
    watch(&zoe, Some(arcade));
    table(&zoe, "dessin de loin", |t| {
        assert!(drawing(t)?.word.contains('_'));
        Some(())
    });
    assert_eq!(inked(&zoe), [stroke]);

    // Rendu privé, le canal se referme aussi sur sa partie.
    ana.s.msg(ClientMsg::HideChannel {
        channel: arcade,
        hidden: true,
    });
    nothing(&zoe, "partie devenue privée");
    watch(&zoe, Some(arcade));
    assert!(refusal(&zoe).contains("accès"));

    // Un joueur ne quitte pas sa table des yeux.
    play(&zoe, Act::Open(Setup::new(games::Kind::Draw)));
    table(&zoe, "table chez elle", |t| {
        (t.channel == zoe.channel).then_some(())
    });
    watch(&ana, Some(zoe.channel));
    assert!(refusal(&ana).contains("quitte d'abord"));
}

/// Qui regarde d'un autre canal s'assoit aussi. Il se lève en arrêtant de regarder, et
/// qui ne voit pas son canal ne l'y voit pas.
#[test]
fn onlookers_sit_from_another_channel() {
    let srv = server("tribune-de-loin", |_| {});
    let (mut ana, mut bob) = (join(&srv, "Ana"), join(&srv, "Bob"));
    let mut zoe = join(&srv, "Zoé");
    become_admin(&srv, &ana);
    let channel = |name: &str| {
        ana.s.msg(ClientMsg::CreateChannel {
            name: name.into(),
            parent: None,
            password: None,
            permanent: true,
        });
        hear(&ana, "canal", |m| match m {
            ServerMsg::ChannelCreated(c) if c.name == name => Some(c.id),
            _ => None,
        })
    };
    let (arcade, den) = (channel("Arcade"), channel("Repaire"));
    let stands = |c: &Client, what: &str, want: &[u32]| {
        hear(c, what, |m| match m {
            ServerMsg::Stands(all) => (all == want).then_some(()),
            _ => None,
        })
    };
    let watch = |c: &Client, to: Option<u32>| c.s.msg(ClientMsg::WatchGame(to));
    let home = ana.channel;
    move_to(&mut bob, arcade);
    move_to(&mut zoe, arcade);
    play(&bob, Act::Open(Setup::new(games::Kind::Poker)));
    table(&zoe, "table", |_| Some(()));

    // Assise de loin, elle est vue des joueurs, et ne joue toujours pas.
    watch(&ana, Some(arcade));
    table(&ana, "vue de loin", |t| (t.channel == arcade).then_some(()));
    play(&ana, Act::Watch(true));
    stands(&bob, "Ana assise", &[ana.me]);
    stands(&ana, "assise", &[ana.me]);
    play(&ana, Act::Join);
    assert!(refusal(&ana).contains("autre canal"));
    play(&zoe, Act::Watch(true));
    stands(&ana, "Zoé à côté", &[ana.me, zoe.me]);

    // Elle garde sa place en changeant de canal, mais pas aux yeux de qui ne voit
    // pas le sien.
    move_to(&mut ana, den);
    ana.s.msg(ClientMsg::HideChannel {
        channel: den,
        hidden: true,
    });
    stands(&zoe, "Ana cachée", &[zoe.me]);
    stands(&ana, "elle se voit", &[ana.me, zoe.me]);
    ana.s.msg(ClientMsg::HideChannel {
        channel: den,
        hidden: false,
    });
    stands(&zoe, "Ana revue", &[ana.me, zoe.me]);
    ana.s.msg(ClientMsg::HideChannel {
        channel: den,
        hidden: true,
    });
    stands(&zoe, "Ana cachée encore", &[zoe.me]);
    move_to(&mut ana, home);
    stands(&zoe, "Ana sortie du canal privé", &[ana.me, zoe.me]);

    // Elle arrête de regarder : elle se lève.
    watch(&ana, None);
    stands(&zoe, "Ana levée", &[zoe.me]);
    // Assis chez elle, Tom se lève aussi pour regarder ailleurs.
    play(&ana, Act::Open(Setup::new(games::Kind::Draw)));
    let tom = join(&srv, "Tom");
    table(&tom, "table de Ana", |t| (t.channel == home).then_some(()));
    play(&tom, Act::Watch(true));
    stands(&ana, "Tom assis", &[tom.me]);
    watch(&tom, Some(arcade));
    stands(&ana, "Tom ailleurs", &[]);
    // Il s'en va : sa place se libère.
    play(&tom, Act::Watch(true));
    stands(&zoe, "Tom assis de loin", &[zoe.me, tom.me]);
    tom.s.send(Command::Disconnect);
    stands(&zoe, "Tom parti", &[zoe.me]);
}

/// Un joueur réagit devant tout son canal, sans pouvoir le noyer.
#[test]
fn players_cheer_without_flooding() {
    let srv = server("reactions", |_| {});
    let (ana, bob, zoe) = (join(&srv, "Ana"), join(&srv, "Bob"), join(&srv, "Zoé"));
    let cheer = |c: &Client, e: &str| c.s.msg(ClientMsg::Cheer(e.into()));
    let cheered = |c: &Client| {
        wait(&c.s, "réaction", |ev| match ev {
            Event::Server(ServerMsg::Cheered { seat, emoji }) => Some((seat, emoji)),
            _ => None,
        })
    };
    cheer(&ana, "😂");
    assert!(refusal(&ana).contains("pas de partie"));
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&zoe, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    // Qui regarde voit les réactions, mais n'a pas de flamme où les poser.
    cheer(&zoe, "😂");
    assert!(refusal(&zoe).contains("joues pas"));
    // La liste est fermée : pas de mot soufflé par un dessin.
    cheer(&bob, "🍎");
    assert!(refusal(&bob).contains("invalide"));
    cheer(&bob, "😂");
    for c in [&ana, &bob, &zoe] {
        assert_eq!(cheered(c), (1, "😂".to_string()));
    }
    // Le délai est à chacun : Bob attend, Ana non.
    cheer(&bob, "👏");
    assert!(refusal(&bob).contains("trop vite"));
    cheer(&ana, "👍");
    assert_eq!(cheered(&zoe), (0, "👍".to_string()));
    std::thread::sleep(Duration::from_millis(games::CHEER_EVERY));
    cheer(&bob, "🎉");
    assert_eq!(cheered(&zoe), (1, "🎉".to_string()));
}

/// Un joueur lance un objet sur un autre, et tout le canal le voit voler.
#[test]
fn players_throw_things_at_each_other() {
    let srv = server("objets", |_| {});
    let (ana, bob, zoe) = (join(&srv, "Ana"), join(&srv, "Bob"), join(&srv, "Zoé"));
    let throw = |c: &Client, seat: u8, item: &str| {
        let item = item.into();
        c.s.msg(ClientMsg::Throw { seat, item });
    };
    let thrown = |c: &Client| {
        wait(&c.s, "objet", |ev| match ev {
            Event::Server(ServerMsg::Thrown { from, to, item }) => Some((from, to, item)),
            _ => None,
        })
    };
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&zoe, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    // Qui regarde ne lance rien, et ne reçoit rien.
    throw(&zoe, 0, "🍌");
    assert!(refusal(&zoe).contains("joues pas"));
    throw(&bob, 2, "🍌");
    assert!(refusal(&bob).contains("plus là"));
    throw(&bob, 1, "🍌");
    assert!(refusal(&bob).contains("te viser"));
    throw(&bob, 0, "🔪");
    assert!(refusal(&bob).contains("invalide"));
    // Un refus ne fait pas attendre.
    throw(&bob, 0, "🍌");
    for c in [&ana, &bob, &zoe] {
        assert_eq!(thrown(c), (1, 0, "🍌".to_string()));
    }
    // Le délai est à chacun, et ne retient pas les réactions.
    throw(&bob, 0, "🍅");
    assert!(refusal(&bob).contains("trop vite"));
    throw(&ana, 1, "🌹");
    assert_eq!(thrown(&zoe), (0, 1, "🌹".to_string()));
    bob.s.msg(ClientMsg::Cheer("😂".into()));
    wait(&zoe.s, "réaction", |ev| {
        matches!(ev, Event::Server(ServerMsg::Cheered { seat: 1, .. })).then_some(())
    });
    std::thread::sleep(Duration::from_millis(games::THROW_EVERY));
    throw(&bob, 0, "🍅");
    assert_eq!(thrown(&zoe), (1, 0, "🍅".to_string()));
}

/// Au poker, qui a perdu ne lance plus rien, et on ne lui lance plus rien.
#[test]
fn a_beaten_player_is_left_alone() {
    let srv = server("battu", |_| {});
    let (ana, bob) = (join(&srv, "Ana"), join(&srv, "Bob"));
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&ana, Act::Start);
    let players = [&ana, &bob];
    let end = Instant::now() + Duration::from_secs(90);
    let mut loser = None;
    while loser.is_none() {
        assert!(Instant::now() < end, "personne n'a perdu");
        for (i, c) in players.into_iter().enumerate() {
            while let Ok(ev) = c.s.events.try_recv() {
                let Event::Server(ServerMsg::Poker(t, f)) = ev else {
                    continue;
                };
                loser = loser.or((0..2).find(|seat| t.lost(&f, *seat)));
                let Stage::Poker(p) = &t.stage else { continue };
                if p.turn == Some(i as u8) {
                    let all = Move::Raise(p.raise.1);
                    play(c, Act::Play(if p.raise.1 > 0 { all } else { Move::Call }));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let loser = loser.unwrap();
    let throw = |from: usize| {
        let (seat, item) = (1 - from as u8, "🍅".to_string());
        players[from].s.msg(ClientMsg::Throw { seat, item });
    };
    throw(loser);
    assert!(refusal(players[loser]).contains("tu as perdu"));
    throw(1 - loser);
    assert!(refusal(players[1 - loser]).contains("ce joueur a perdu"));
}

/// La table de poker, avec ce qu'elle a en plus des autres jeux.
fn felt<T>(c: &Client, what: &str, mut f: impl FnMut(&Table, &Felt) -> Option<T>) -> T {
    wait(&c.s, what, |ev| match ev {
        Event::Server(ServerMsg::Poker(t, felt)) => f(&t, &felt),
        _ => None,
    })
}

/// Le vainqueur d'un coup sans abattage garde ses cartes cachées, et peut les
/// montrer.
#[test]
fn a_winner_shows_the_hand() {
    let srv = server("montre", |_| {});
    let (ana, bob) = (join(&srv, "Ana"), join(&srv, "Bob"));
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&ana, Act::Start);
    let poker = |t: &Table| match &t.stage {
        Stage::Poker(p) => Some(p.clone()),
        _ => None,
    };
    let turn = table(&ana, "départ", |t| poker(t)?.turn);
    let players = [&ana, &bob];
    let (loser, winner) = (players[usize::from(turn)], players[1 - usize::from(turn)]);
    play(loser, Act::Play(Move::Fold));
    felt(winner, "le choix de montrer", |_, f| {
        f.may_show.then_some(())
    });
    let seen = felt(loser, "coup fini", |t, f| {
        let p = poker(t)?;
        assert!(!f.may_show);
        p.over.then(|| p.hands[1 - usize::from(turn)].cards.clone())
    });
    assert_eq!(seen, [games::HIDDEN; 2]);
    // Seul le vainqueur décide.
    play(loser, Act::Show);
    play(winner, Act::Show);
    felt(loser, "main montrée", |t, _| {
        let cards = &poker(t)?.hands[1 - usize::from(turn)].cards;
        cards.iter().all(|c| *c < 52).then_some(())
    });
}

/// Le gérant choisit la salle du poker : tous la voient, et qui arrive ensuite aussi.
#[test]
fn the_host_picks_the_poker_room() {
    let srv = server("salle-poker", |_| {});
    let (ana, bob) = (join(&srv, "Ana"), join(&srv, "Bob"));
    let room = |c: &Client, what: &str, wanted: u8| {
        wait(&c.s, what, |ev| match ev {
            Event::Server(ServerMsg::Room(n)) => (n == wanted).then_some(()),
            _ => None,
        });
    };
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    room(&bob, "le salon, au départ", 0);
    play(&bob, Act::Room(2));
    assert!(refusal(&bob).contains("gère"));
    play(&ana, Act::Room(games::ROOMS));
    refusal(&ana);
    play(&ana, Act::Room(2));
    room(&bob, "le toit", 2);
    let zoe = join(&srv, "Zoé");
    room(&zoe, "le toit, en arrivant", 2);
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&ana, Act::Start);
    table(&ana, "partie lancée", |t| {
        matches!(t.stage, Stage::Poker(_)).then_some(())
    });
    // Une fois assis, on n'en change plus.
    play(&ana, Act::Room(1));
    refusal(&ana);
}

/// Un joueur éliminé se recave : la partie l'attend, puis reprend.
#[test]
fn a_player_rebuys() {
    let srv = server("recave", |_| {});
    let (ana, bob) = (join(&srv, "Ana"), join(&srv, "Bob"));
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&bob, Act::House(House { rebuy: 9, cash: 0 }));
    play(&ana, Act::House(House { rebuy: 3, cash: 0 }));
    felt(&bob, "recave permise", |_, f| {
        assert_ne!(f.house.rebuy, 9);
        (f.house.rebuy == 3).then_some(())
    });
    play(&ana, Act::Start);
    let end = Instant::now() + Duration::from_secs(90);
    let mut back = false;
    while !back {
        assert!(Instant::now() < end, "personne ne s'est recavé");
        for (i, c) in [&ana, &bob].into_iter().enumerate() {
            while let Ok(ev) = c.s.events.try_recv() {
                let Event::Server(ServerMsg::Poker(t, f)) = ev else {
                    continue;
                };
                let Stage::Poker(p) = &t.stage else { continue };
                if f.rebuy == Rebuy::Open {
                    play(c, Act::Rebuy);
                }
                if f.entries.iter().sum::<u8>() == 3 && !p.over {
                    let chips: u32 = p.hands.iter().map(|h| h.chips).sum();
                    assert_eq!(chips + p.pot, 3 * games::CHIPS);
                    back = true;
                }
                if p.turn == Some(i as u8) && !back {
                    let all = Move::Raise(p.raise.1);
                    play(c, Act::Play(if p.raise.1 > 0 { all } else { Move::Call }));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Tant qu'on peut se recaver, qui ne joue pas entre dans la partie en cours.
#[test]
fn someone_joins_a_running_tournament() {
    let srv = server("arrivee", |_| {});
    let (ana, bob, zoe) = (join(&srv, "Ana"), join(&srv, "Bob"), join(&srv, "Zoé"));
    let begin = |rebuy: u8| {
        play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
        table(&bob, "table", |t| (t.stage == Stage::Waiting).then_some(()));
        play(&bob, Act::Join);
        table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
        play(&ana, Act::House(House { rebuy, cash: 0 }));
        play(&ana, Act::Start);
    };
    let started = |t: &Table| matches!(t.stage, Stage::Poker(_));
    // Sans recave, la table est fermée.
    begin(0);
    felt(&zoe, "partie fermée", |t, f| {
        assert_eq!(f.rebuy, Rebuy::No);
        started(t).then_some(())
    });
    play(&zoe, Act::Join);
    assert!(refusal(&zoe).contains("déjà commencé"));
    play(&ana, Act::Close);
    table(&bob, "fin", |_| Some(()));
    std::thread::sleep(Duration::from_millis(300));
    // Rien de la première partie ne doit passer pour la seconde.
    for c in [&ana, &bob] {
        while c.s.events.try_recv().is_ok() {}
    }
    begin(2);
    felt(&zoe, "partie ouverte", |t, f| {
        (started(t) && f.rebuy == Rebuy::Open).then_some(())
    });
    play(&zoe, Act::Join);
    // Il attend le prochain coup, avec les jetons de départ.
    let turn = felt(&zoe, "assis", |t, f| {
        let Stage::Poker(p) = &t.stage else {
            return None;
        };
        assert!(t.me.is_none_or(|i| i == 2));
        t.me?;
        assert_eq!((f.coming[2], f.entries[2]), (games::CHIPS, 1));
        p.turn
    });
    let players = [&ana, &bob];
    play(players[usize::from(turn)], Act::Play(Move::Fold));
    let chips = |t: &Table| match &t.stage {
        Stage::Poker(p) if p.number == 2 => {
            assert_eq!(p.hands[2].cards.len(), 2);
            Some(p.hands.iter().map(|h| h.chips).sum::<u32>() + p.pot)
        }
        _ => None,
    };
    assert_eq!(table(&zoe, "coup suivant", chips), 3 * games::CHIPS);
    // Parti, il peut encore revenir, à la même place.
    play(&zoe, Act::Leave);
    let turn = table(&zoe, "parti", |t| match &t.stage {
        Stage::Poker(p) if t.me.is_none() => p.turn,
        _ => None,
    });
    // Ses jetons quittent la table à la fin du coup.
    play(players[usize::from(turn)], Act::Play(Move::Fold));
    felt(&zoe, "place libre", |_, f| {
        (f.rebuy == Rebuy::Open).then_some(())
    });
    play(&zoe, Act::Join);
    table(&zoe, "revenu", |t| (t.me == Some(2)).then_some(()));
}

/// Une connexion perdue garde sa place, avec ses cartes, pour qui revient.
#[test]
fn a_seat_waits_for_its_player() {
    let srv = server("place", |_| {});
    let (ana, bob) = (join(&srv, "Ana"), join(&srv, "Bob"));
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&ana, Act::Start);
    table(&ana, "départ", |t| {
        matches!(t.stage, Stage::Poker(_)).then_some(())
    });
    drop(bob);
    table(&ana, "parti", |t| (!t.seats[1].here).then_some(()));
    let bob = connect_as(&srv, "Bob", None, TransmitMode::Continuous);
    let me = wait(&bob, "table retrouvée", |ev| match ev {
        Event::Server(ServerMsg::Poker(t, _)) => Some(t.me),
        _ => None,
    });
    assert_eq!(me, Some(1));
    table(&ana, "revenu", |t| t.seats[1].here.then_some(()));
}

/// Une partie dans un canal privé ne se devine pas de l'extérieur, et se montre
/// à qui découvre le canal.
#[test]
fn a_game_in_a_hidden_channel_stays_there() {
    use zogmate_proto::rights::{Access, ChannelAccess};
    let srv = server("jeu-cache", |_| {});
    let (ana, bob, zoe) = (join(&srv, "Ana"), join(&srv, "Bob"), join(&srv, "Zoe"));
    become_admin(&srv, &ana);
    ana.s.msg(ClientMsg::CreatePrivateChannel {
        name: "Tripot".into(),
        parent: None,
        password: None,
        permanent: true,
        text_only: false,
        guests: vec![person(&bob, "Bob")],
    });
    let den = hear(&bob, "canal privé", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Tripot" => Some(c.id),
        _ => None,
    });
    for c in [&ana, &bob] {
        c.s.msg(ClientMsg::JoinChannel {
            channel: den,
            password: None,
        });
    }
    hear(&bob, "Bob entré", |m| match m {
        ServerMsg::ClientMoved { id, channel } if id == bob.me => (channel == den).then_some(()),
        _ => None,
    });
    overheard(&zoe, 300);
    play(&ana, Act::Open(Setup::new(games::Kind::Poker)));
    table(&bob, "table", |_| Some(()));
    play(&bob, Act::Join);
    table(&ana, "deux joueurs", |t| (t.seats.len() == 2).then_some(()));
    play(&ana, Act::Start);
    table(&bob, "départ", |t| {
        matches!(t.stage, Stage::Poker(_)).then_some(())
    });
    // La liste des parties peut repartir, mais vide.
    let listed = |all: &[ServerMsg]| {
        all.iter().any(|m| match m {
            ServerMsg::Games(l) => !l.is_empty(),
            ServerMsg::Table(Some(_))
            | ServerMsg::Poker(..)
            | ServerMsg::Inked { .. }
            | ServerMsg::Said(_) => true,
            _ => false,
        })
    };
    let seen = overheard(&zoe, 500);
    assert!(!listed(&seen), "{seen:?}");
    // Ni en arrivant sur le serveur.
    let max = connect_as(&srv, "Max", None, TransmitMode::Vad);
    let mut first = Vec::new();
    wait(&max, "accueil", |ev| match ev {
        Event::Server(ServerMsg::Described { .. }) => Some(()),
        Event::Server(m) => {
            first.push(m);
            None
        }
        _ => None,
    });
    assert!(!listed(&first), "{first:?}");
    // Invitée, Zoé découvre le canal et sa partie.
    ana.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
        channel: den,
        access: Access {
            guests: vec![person(&bob, "Bob"), person(&zoe, "Zoe")],
            ..Access::default()
        },
    }));
    hear(&zoe, "partie découverte", |m| match m {
        ServerMsg::Games(l) => l.iter().any(|g| g.channel == den).then_some(()),
        _ => None,
    });
}

/// L'API publique montre l'arbre des canaux et les connectés, directement et
/// par la passerelle, sans rien dire des canaux privés. Éteinte par défaut.
#[test]
fn public_api_shows_activity_but_nothing_private() {
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
    use zogmate_server::gateway::{self, Options};

    async fn ask(mut http: impl AsyncRead + AsyncWrite + Unpin, request: &str) -> (String, String) {
        let request = format!("{request} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        http.write_all(request.as_bytes()).await.unwrap();
        // Sans `Connection: close` : c'est au serveur de fermer.
        let mut reply = Vec::new();
        let read = http.read_to_end(&mut reply);
        let _ = tokio::time::timeout(Duration::from_secs(10), read)
            .await
            .expect("connexion gardée ouverte");
        let reply = String::from_utf8(reply).unwrap();
        let (head, body) = reply.split_once("\r\n\r\n").unwrap();
        (head.to_string(), body.to_string())
    }
    async fn direct(srv: &TestServer, request: &str) -> (String, String) {
        let provider = zogmate_client::net::crypto_provider();
        let tls = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerify(provider)))
            .with_no_client_auth();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(tls));
        let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
        let port = srv.web_port.unwrap();
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
        ask(
            connector.connect(name, tcp.unwrap()).await.unwrap(),
            request,
        )
        .await
    }

    let shut = server("api-eteinte", |_| {});
    let srv = server("api", |cfg| {
        cfg.api.public = true;
        cfg.name = "Le <b>club</b>".into();
    });
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    become_admin(&srv, &alice);
    alice.s.msg(ClientMsg::CreatePrivateChannel {
        name: "Cachette".into(),
        parent: None,
        password: None,
        permanent: true,
        text_only: false,
        guests: vec![person(&bob, "Bob")],
    });
    let den = hear(&bob, "canal privé", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Cachette" => Some(c.id),
        _ => None,
    });
    // Un sous-canal ordinaire d'un canal privé est caché avec lui.
    alice.s.msg(ClientMsg::CreateChannel {
        name: "Recoin".into(),
        parent: Some(den),
        password: None,
        permanent: true,
    });
    let nook = hear(&bob, "sous-canal", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Recoin" => Some(c.id),
        _ => None,
    });

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let options = Options {
            allow_private: true,
            ..Default::default()
        };
        tokio::spawn(gateway::serve(listener, options));
        let relayed = async |srv: &TestServer| {
            let server = srv.addr.replace(':', "%3A");
            let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
            let request = format!("GET /app/gw/{server}/api/v1/server");
            ask(tcp.unwrap(), &request).await
        };

        let (head, body) = direct(&srv, "GET /api/v1/server").await;
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("Access-Control-Allow-Origin: *"), "{head}");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["name"], "Le <b>club</b>");
        assert_eq!(v["online"], 2);
        assert_eq!(v["password"], false);
        let home = &v["channels"][0];
        assert_eq!(home["name"], "Accueil");
        assert_eq!(home["members"][0]["name"], "Alice");
        assert_eq!(home["members"][0]["role"]["name"], "Administrateur");
        assert_eq!(home["members"][1]["name"], "Bob");
        assert_eq!(home["members"][1]["channel"], home["id"]);
        let games = &v["channels"][2];
        assert_eq!(games["channels"][1]["name"], "Escouade 2");
        assert_eq!(games["channels"][1]["parent"], games["id"]);
        for secret in [
            "Cachette",
            "Recoin",
            &alice.identity,
            &bob.identity,
            "127.0.0.1",
        ] {
            assert!(!body.contains(secret), "{secret} : {body}");
        }

        // Entré dans le sous-canal caché, Bob n'est plus là pour personne.
        bob.s.msg(ClientMsg::JoinChannel {
            channel: nook,
            password: None,
        });
        hear(&alice, "déplacement", |m| match m {
            ServerMsg::ClientMoved { id, channel } if id == bob.me => {
                assert_eq!(channel, nook);
                Some(())
            }
            _ => None,
        });
        let (_, body) = direct(&srv, "GET /api/v1/server").await;
        assert!(!body.contains("Bob"), "{body}");
        assert!(body.contains("\"online\":1,"), "{body}");

        // Par la passerelle : la même chose, lisible par un autre site.
        let (head, body) = relayed(&srv).await;
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("Access-Control-Allow-Origin: *"), "{head}");
        assert!(body.contains("Alice") && !body.contains("Bob"), "{body}");

        // Rien ne s'écrit par là, et rien ne se lit tant que c'est éteint.
        let (head, _) = direct(&srv, "POST /api/v1/server").await;
        assert!(head.starts_with("HTTP/1.1 405"), "{head}");
        for (head, body) in [
            direct(&shut, "GET /api/v1/server").await,
            relayed(&shut).await,
        ] {
            assert!(head.starts_with("HTTP/1.1 404"), "{head}");
            assert!(body.contains("api_disabled"), "{body}");
        }
    });
}

/// Un bot connecté au serveur de test.
struct TestBot {
    ws: tokio_tungstenite::WebSocketStream<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>,
}

impl TestBot {
    async fn open(srv: &TestServer, token: &str) -> Self {
        use futures_util::SinkExt;
        let port = srv.web_port.expect("client web actif par défaut");
        let provider = zogmate_client::net::crypto_provider();
        let tls = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerify(provider)))
            .with_no_client_auth();
        let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port));
        let tls = tokio_rustls::TlsConnector::from(Arc::new(tls))
            .connect(name, tcp.await.unwrap())
            .await
            .unwrap();
        let url = format!("wss://localhost:{port}/api/v1/bot");
        let (mut ws, _) = tokio_tungstenite::client_async(url, tls).await.unwrap();
        let hello = serde_json::json!({ "token": token }).to_string();
        ws.send(hello.into()).await.unwrap();
        Self { ws }
    }

    async fn ask(&mut self, ask: serde_json::Value) {
        use futures_util::SinkExt;
        self.ws.send(ask.to_string().into()).await.unwrap();
    }

    async fn next(&mut self) -> serde_json::Value {
        use futures_util::StreamExt;
        loop {
            let msg = tokio::time::timeout(Duration::from_secs(10), self.ws.next());
            let msg = msg.await.expect("délai dépassé : bot").unwrap().unwrap();
            if msg.is_text() {
                return serde_json::from_str(msg.to_text().unwrap()).unwrap();
            }
        }
    }

    /// Le prochain évènement de ce type, et tous ceux d'avant.
    async fn until(&mut self, kind: &str) -> (serde_json::Value, Vec<serde_json::Value>) {
        let mut before = Vec::new();
        loop {
            let event = self.next().await;
            if event["type"] == kind {
                return (event, before);
            }
            before.push(event);
        }
    }
}

fn create_bot(c: &Client, name: &str) -> (String, String) {
    c.s.msg(ClientMsg::SaveBot {
        identity: None,
        name: name.into(),
        reads_all: false,
    });
    hear(c, "jeton du bot", |m| match m {
        ServerMsg::BotToken { identity, token } => Some((identity, token)),
        _ => None,
    })
}

/// Un bot entre avec son jeton, répond, et ne reçoit que ce qui le regarde.
#[test]
fn a_bot_answers_and_hears_only_its_share() {
    use serde_json::json;
    let srv = server("bot", |c| {
        // Un bot ne prend la place de personne.
        c.max_clients = 2;
        c.max_connections_per_ip = 2;
    });
    let alice = join(&srv, "Alice");
    let mut bob = join(&srv, "Bob");
    bob.s.msg(ClientMsg::ListBots);
    let refused = |c: &Client| {
        hear(c, "refus", |m| match m {
            ServerMsg::Error { message } => Some(message),
            _ => None,
        })
    };
    assert!(refused(&bob).contains("administrateur"));
    become_admin(&srv, &alice);
    let (identity, token) = create_bot(&alice, "Robot");
    let home = alice.channel;
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        // Un mauvais jeton n'entre pas, et ne doit pas insister.
        let mut wrong = TestBot::open(&srv, "zogbot_faux").await;
        let event = wrong.next().await;
        assert_eq!(
            (&event["type"], &event["retry"]),
            (&json!("closed"), &json!(false))
        );

        let mut bot = TestBot::open(&srv, &token).await;
        let ready = bot.next().await;
        assert_eq!(ready["type"], "ready");
        assert_eq!(ready["bot"]["name"], "Robot");
        assert_eq!(ready["members"].as_array().unwrap().len(), 3);
        let id = ready["bot"]["id"].as_u64().unwrap() as ClientId;
        assert!(srv.server.is_bot(id));
        assert_eq!(srv.server.visible_count(), 2);
        // L'API publique le montre sans le compter.
        let seen = srv.server.overview();
        let bots = seen.channels.iter().flat_map(|c| &c.members);
        let bots: Vec<_> = bots.filter(|m| m.bot).map(|m| m.name.as_str()).collect();
        assert_eq!((seen.online, bots), (2, vec!["Robot"]));
        // Tout le monde sait que c'en est un.
        hear(&bob, "badge", |m| match m {
            ServerMsg::BotIdentities(l) => (l == [identity.clone()]).then_some(()),
            _ => None,
        });

        // Sans « Lire tous les messages », il ignore les conversations.
        say(&alice, "entre nous");
        say(&alice, "!ping");
        let (event, before) = bot.until("message").await;
        assert_eq!(event["text"], "!ping");
        assert_eq!(event["place"], json!({ "channel": home }));
        assert_eq!(event["author"]["name"], "Alice");
        assert_eq!(event["author"]["bot"], false);
        assert!(!format!("{before:?}").contains("entre nous"));
        say(&alice, "dis, @Robot, tu es là ?");
        assert_eq!(
            bot.until("message").await.0["text"],
            "dis, @Robot, tu es là ?"
        );

        // Il répond ; on lui confirme, et son message lui revient à part.
        let place = event["place"].clone();
        bot.ask(json!({ "type": "send", "place": place, "text": "pong", "ref": "a" }))
            .await;
        let (sent, _) = bot.until("sent").await;
        assert_eq!(sent["text"], "pong");
        assert_eq!(sent["author"]["bot"], true);
        hear(&bob, "réponse du bot", |m| match m {
            ServerMsg::Chat(m) => (m.text == "pong" && m.from == id).then_some(()),
            _ => None,
        });

        // Un message privé se répond par la même place.
        bob.s.msg(ClientMsg::Chat {
            target: ChatTarget::Client(id),
            text: "secret".into(),
            file: None,
        });
        let (event, _) = bot.until("message").await;
        assert_eq!(event["place"], json!({ "member": bob.me }));

        // Sa fiche dit ce qu'il sait faire, à qui clique sur lui.
        let about = "!aide\n".repeat(100);
        bot.ask(json!({ "type": "profile", "about": about, "ref": "p" }))
            .await;
        assert_eq!(bot.until("ok").await.0["ref"], "p");
        hear(&bob, "fiche du bot", |m| match m {
            ServerMsg::Profiles(p) => p
                .iter()
                .any(|p| p.identity == identity && p.about == about.trim())
                .then_some(()),
            _ => None,
        });

        // Il ne prend pas de place dans un canal, et un canal plein ne l'arrête pas.
        alice.s.msg(ClientMsg::EditChannel {
            channel: home + 1,
            name: "Duo".into(),
            topic: String::new(),
            password: None,
            keep_password: false,
            max_clients: Some(1),
        });
        for channel in [home + 1, home, home + 1, home] {
            bot.ask(json!({ "type": "join", "channel": channel, "ref": "j" }))
                .await;
            assert_eq!(bot.until("ok").await.0["ref"], "j");
            if bob.channel == home {
                move_to(&mut bob, home + 1);
            }
        }

        // Ses droits sont ceux d'un membre, et une demande illisible ne le
        // déconnecte pas.
        bot.ask(json!({ "type": "kick", "member": bob.me, "ref": 1 }))
            .await;
        assert_eq!(bot.until("error").await.0["ref"], 1);
        bot.ask(json!({ "type": "inconnu", "ref": 2 })).await;
        assert_eq!(bot.until("error").await.0["ref"], 2);

        // On ne le bannit pas : ce serait bannir l'adresse où il tourne.
        alice.s.msg(ClientMsg::Ban {
            client: id,
            reason: String::new(),
            minutes: None,
        });
        assert!(refused(&alice).contains("bot"));

        // La même place, prise par une seconde connexion, sans « (2) ».
        let mut again = TestBot::open(&srv, &token).await;
        assert_eq!(again.next().await["bot"]["name"], "Robot");
        assert_eq!(bot.until("closed").await.0["retry"], false);

        // « Lire tous les messages » le fait revenir avec tout le tchat.
        alice.s.msg(ClientMsg::SaveBot {
            identity: Some(identity.clone()),
            name: "Robot".into(),
            reads_all: true,
        });
        assert_eq!(again.until("closed").await.0["retry"], true);
        let mut bot = TestBot::open(&srv, &token).await;
        assert_eq!(bot.next().await["bot"]["reads_all"], true);
        say(&alice, "à tous");
        assert_eq!(bot.until("message").await.0["text"], "à tous");

        // Un nouveau jeton rend l'ancien inutile ; supprimé, il n'entre plus.
        alice.s.msg(ClientMsg::RenewBot {
            identity: identity.clone(),
        });
        let fresh = hear(&alice, "nouveau jeton", |m| match m {
            ServerMsg::BotToken { token, .. } => Some(token),
            _ => None,
        });
        bot.until("closed").await;
        let mut old = TestBot::open(&srv, &token).await;
        assert_eq!(old.next().await["retry"], false);
        let mut bot = TestBot::open(&srv, &fresh).await;
        let id = bot.next().await["bot"]["id"].as_u64().unwrap() as ClientId;
        // Personne ne l'expulse, ne le déplace ni ne l'exclut d'un canal.
        alice.s.msg(ClientMsg::Kick {
            client: id,
            reason: String::new(),
        });
        assert!(refused(&alice).contains("un bot ne s'expulse pas"));
        alice.s.msg(ClientMsg::Move {
            client: id,
            channel: home + 1,
        });
        assert!(refused(&alice).contains("un bot ne se déplace pas"));
        alice.s.msg(ClientMsg::SetChannelAccess(
            zogmate_proto::rights::ChannelAccess {
                channel: home + 1,
                access: zogmate_proto::rights::Access {
                    banned: vec![zogmate_proto::rights::Person {
                        identity: identity.clone(),
                        name: "Robot".into(),
                    }],
                    ..Default::default()
                },
            },
        ));
        assert!(refused(&alice).contains("un bot ne s'exclut pas"));
        alice.s.msg(ClientMsg::BanFromChannel {
            channel: home + 1,
            person: zogmate_proto::rights::Person {
                identity: identity.clone(),
                name: "Robot".into(),
            },
            reason: String::new(),
            seconds: None,
        });
        assert!(refused(&alice).contains("un bot ne s'exclut pas"));
        alice.s.msg(ClientMsg::RemoveBot { identity });
        bot.until("closed").await;
        let mut gone = TestBot::open(&srv, &fresh).await;
        assert_eq!(gone.next().await["retry"], false);
    });
    // Le jeton n'est écrit nulle part en clair.
    let saved = std::fs::read_to_string(srv.dir.join("data/server-state.json")).unwrap();
    assert!(!saved.contains("zogbot_"));
}

/// Une commande que le bot a déclarée, et sa réponse, ne se montrent qu'à la
/// personne qui l'écrit, et ne restent pas dans l'historique.
#[test]
fn bot_commands_are_between_the_bot_and_who_asks() {
    use serde_json::json;
    let srv = server("bot-commandes", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    become_admin(&srv, &alice);
    let (_, token) = create_bot(&alice, "Robot");
    let (_, spy) = create_bot(&alice, "Autre");
    let send = |c: &Client, target: ChatTarget, text: &str| {
        c.s.msg(ClientMsg::Chat {
            target,
            text: text.into(),
            file: None,
        });
    };
    let texts = |c: &Client, last: &str| {
        let mut seen = Vec::new();
        hear(c, last, |m| {
            match m {
                ServerMsg::Chat(m) => seen.push(m.text),
                ServerMsg::MessageEdited { text, .. } => seen.push(text),
                _ => {}
            }
            seen.last().is_some_and(|t| t == last).then_some(())
        });
        seen
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut bot = TestBot::open(&srv, &token).await;
        let mut other = TestBot::open(&srv, &spy).await;
        let id = bot.next().await["bot"]["id"].as_u64().unwrap() as ClientId;
        bot.ask(json!({ "type": "commands", "names": ["Club", "!stats"], "ref": 1 }))
            .await;
        assert_eq!(bot.until("ok").await.0["ref"], 1);

        let home = ChatTarget::Channel(alice.channel);
        for (target, end) in [(home, "fini"), (ChatTarget::Server, "fini partout")] {
            send(&alice, target.clone(), "!CLUB  tous");
            let (event, _) = bot.until("message").await;
            assert_eq!(event["text"], "!CLUB  tous");
            bot.ask(
                json!({ "type": "answer", "message": event["id"], "text": "réponse", "ref": 2 }),
            )
            .await;
            assert_eq!(bot.until("ok").await.0["ref"], 2);
            let (sent, _) = bot.until("sent").await;
            assert_eq!(sent["place"], event["place"]);
            bot.ask(json!({ "type": "edit", "message": sent["id"], "text": "corrigée" }))
                .await;
            bot.until("message_edited").await;
            // Une commande que personne n'a déclarée reste un message ordinaire.
            send(&alice, target.clone(), "!bravo");
            assert_eq!(bot.until("message").await.0["text"], "!bravo");
            send(&alice, target, end);
            assert_eq!(
                texts(&alice, end),
                ["!CLUB  tous", "réponse", "corrigée", "!bravo", end]
            );
            assert_eq!(texts(&bob, end), ["!bravo", end]);
            assert_eq!(other.until("message").await.0["text"], "!bravo");
        }

        // En privé, « answer » répond en privé ; à un message inconnu, à personne.
        // Par Bob : Alice a écrit autant de messages d'affilée qu'il est permis.
        send(&bob, ChatTarget::Client(id), "!club");
        let (event, _) = bot.until("message").await;
        assert_eq!(event["place"], json!({ "member": bob.me }));
        bot.ask(json!({ "type": "answer", "message": event["id"], "text": "en privé" }))
            .await;
        texts(&bob, "en privé");
        bot.ask(json!({ "type": "answer", "message": 999_999, "text": "non", "ref": 3 }))
            .await;
        assert_eq!(bot.until("error").await.0["ref"], 3);
    });
    // L'historique donné à un nouveau venu ne les contient pas.
    let zoe = join(&srv, "Zoé");
    let old = hear(&zoe, "historique", |m| match m {
        ServerMsg::History { messages, .. } if !messages.is_empty() => Some(messages),
        _ => None,
    });
    let old: Vec<_> = old.iter().map(|m| m.text.as_str()).collect();
    assert!(old.contains(&"!bravo"), "{old:?}");
    assert!(
        !old.iter()
            .any(|t| ["!CLUB  tous", "réponse", "corrigée"].contains(t))
    );
}

/// Un canal privé n'existe pas pour un bot, même s'il lit tout, tant qu'on ne
/// l'y invite pas. Il n'en reçoit que ce qu'on lui dit, et peut y répondre.
#[test]
fn a_bot_learns_nothing_of_a_private_channel() {
    use serde_json::json;
    use zogmate_proto::rights::{Access, ChannelAccess, Person};
    let srv = server("bot-prive", |_| {});
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    let (identity, token) = create_bot(&alice, "Robot");
    alice.s.msg(ClientMsg::SaveBot {
        identity: Some(identity.clone()),
        name: "Robot".into(),
        reads_all: true,
    });
    alice.s.msg(ClientMsg::CreatePrivateChannel {
        name: "Cachette".into(),
        parent: None,
        password: None,
        permanent: true,
        text_only: true,
        guests: Vec::new(),
    });
    let den = hear(&alice, "canal privé", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Cachette" => Some(c.id),
        _ => None,
    });
    alice.s.msg(ClientMsg::ReadChannel {
        channel: den,
        open: true,
        password: None,
    });
    let whisper = |text: &str| {
        alice.s.msg(ClientMsg::Chat {
            target: ChatTarget::Channel(den),
            text: text.into(),
            file: None,
        });
        hear(&alice, "écho", |m| match m {
            ServerMsg::Chat(m) => (m.text == text).then_some(()),
            _ => None,
        });
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut bot = TestBot::open(&srv, &token).await;
        let ready = bot.next().await;
        assert!(!ready.to_string().contains("Cachette"));
        whisper("mot de passe");
        bot.ask(json!({ "type": "send", "place": { "channel": den }, "text": "toc", "ref": 1 }))
            .await;
        assert_eq!(bot.until("error").await.0["ref"], 1);
        say(&alice, "au grand jour");
        let (event, before) = bot.until("message").await;
        assert_eq!(event["text"], "au grand jour");
        let before = format!("{before:?}");
        assert!(
            !before.contains("Cachette") && !before.contains("mot de passe"),
            "{before}"
        );

        // On lui parle : il reçoit ce message-là, et peut répondre, corriger et
        // réagir.
        whisper("!ping");
        let (event, _) = bot.until("message").await;
        assert_eq!(event["text"], "!ping");
        assert_eq!(event["place"], json!({ "channel": den }));
        assert!(!event.to_string().contains("Cachette"));
        bot.ask(json!({ "type": "send", "place": event["place"], "text": "pong" }))
            .await;
        let (sent, _) = bot.until("sent").await;
        assert_eq!(sent["text"], "pong");
        hear(&alice, "réponse du bot", |m| match m {
            ServerMsg::Chat(m) => (m.text == "pong").then_some(()),
            _ => None,
        });
        bot.ask(json!({ "type": "edit", "message": sent["id"], "text": "pong !" }))
            .await;
        assert_eq!(bot.until("message_edited").await.0["text"], "pong !");
        bot.ask(json!({ "type": "react", "message": event["id"], "emoji": "👍", "ref": 3 }))
            .await;
        assert_eq!(bot.until("ok").await.0["ref"], 3);
        whisper("dis @Robot");
        assert_eq!(bot.until("message").await.0["text"], "dis @Robot");
        // La suite de la conversation ne le regarde pas.
        whisper("entre nous");
        say(&alice, "dehors");
        let (event, before) = bot.until("message").await;
        assert_eq!(event["text"], "dehors", "{before:?}");

        // Invité, il le découvre et peut y lire et y écrire.
        alice.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
            channel: den,
            access: Access {
                guests: vec![Person {
                    identity,
                    name: "Robot".into(),
                }],
                ..Access::default()
            },
        }));
        let (event, _) = bot.until("channel_created").await;
        assert_eq!(event["channel"]["name"], "Cachette");
        assert_eq!(event["channel"]["locked"], false);
        // Alice a presque épuisé ses messages d'affilée.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        whisper("bienvenue");
        assert_eq!(bot.until("message").await.0["text"], "bienvenue");
        bot.ask(json!({ "type": "send", "place": { "channel": den }, "text": "merci" }))
            .await;
        assert_eq!(bot.until("sent").await.0["text"], "merci");

        // Il n'est jamais « inactif » : les personnes sont déconnectées, pas lui.
        srv.server.kick_idle(Duration::ZERO);
        assert_eq!(bot.until("member_left").await.0["name"], "Alice");
        bot.ask(json!({ "type": "send", "place": "global", "text": "seul", "ref": 2 }))
            .await;
        assert_eq!(bot.until("ok").await.0["ref"], 2);
    });
}

/// Un mot de passe posé sur un canal ne ferme que lui : un modérateur n'apprend
/// rien de neuf sur les autres.
#[test]
fn a_password_closes_only_its_channel() {
    let srv = server("cadenas", |_| {});
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    for name in ["01", "Private"] {
        alice.s.msg(ClientMsg::CreateChannel {
            parent: None,
            name: name.into(),
            password: None,
            permanent: true,
        });
    }
    let named = |name: &'static str| {
        hear(&alice, name, move |m| match m {
            ServerMsg::ChannelCreated(c) if c.name == name => Some(c.id),
            _ => None,
        })
    };
    let (open, private) = (named("01"), named("Private"));
    let mia = join(&srv, "Mia");
    set_role(&alice, &mia, Role::Moderator);
    alice.s.msg(ClientMsg::EditChannel {
        channel: private,
        name: "Private".into(),
        topic: String::new(),
        password: Some("secret".into()),
        keep_password: false,
        max_clients: None,
    });
    say(&alice, "fini");
    // Tout ce que la modératrice reçoit jusqu'au message qui suit.
    let mut changed = Vec::new();
    hear(&mia, "la suite", |m| match m {
        ServerMsg::ChannelUpdated(c) => {
            changed.push((c.id, c.has_password));
            None
        }
        ServerMsg::ChannelRules(r) => {
            assert!(r.iter().all(|r| r.channel != open || r.lock.is_none()));
            None
        }
        ServerMsg::ChannelAccesses(a) => {
            assert!(a.iter().all(|a| a.channel != open));
            None
        }
        ServerMsg::Chat(m) if m.text == "fini" => Some(()),
        _ => None,
    });
    assert_eq!(changed, [(private, true)]);
    // Elle entre dans « 01 » sans rien donner.
    mia.s.msg(ClientMsg::JoinChannel {
        channel: open,
        password: None,
    });
    hear(&mia, "arrivée", |m| match m {
        ServerMsg::ClientMoved { id, channel } if id == mia.me && channel == open => Some(()),
        _ => None,
    });
    // Et le canal protégé, lui, l'arrête.
    mia.s.msg(ClientMsg::JoinChannel {
        channel: private,
        password: None,
    });
    refusal(&mia);
}

/// Tout le monde peut écrire à un bot, même avec un rôle sans messages privés et
/// depuis un canal privé que le bot ne voit pas. Il peut répondre.
#[test]
fn anyone_can_write_to_a_bot() {
    use serde_json::json;
    let srv = server("bot-pour-tous", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");
    become_admin(&srv, &alice);
    let (_, token) = create_bot(&alice, "Robot");
    let rights = zogmate_proto::rights::ENTER | zogmate_proto::rights::WRITE;
    let member = Role::Member as zogmate_proto::RoleKey;
    alice
        .s
        .msg(ClientMsg::SetRoleRights(vec![(member, rights)]));
    alice.s.msg(ClientMsg::CreatePrivateChannel {
        name: "Cachette".into(),
        parent: None,
        password: None,
        permanent: true,
        text_only: false,
        guests: vec![person(&bob, "Bob")],
    });
    let den = hear(&bob, "canal privé", |m| match m {
        ServerMsg::ChannelCreated(c) if c.name == "Cachette" => Some(c.id),
        _ => None,
    });
    bob.s.msg(ClientMsg::JoinChannel {
        channel: den,
        password: None,
    });
    hear(&bob, "entrée", |m| match m {
        ServerMsg::ClientMoved { id, channel } if id == bob.me => (channel == den).then_some(()),
        _ => None,
    });
    let write = |to: ClientId| {
        bob.s.msg(ClientMsg::Chat {
            target: ChatTarget::Client(to),
            text: "!aide".into(),
            file: None,
        });
    };
    write(alice.me);
    assert!(refusal(&bob).contains("message privé"));
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut bot = TestBot::open(&srv, &token).await;
        let ready = bot.next().await;
        assert!(!ready["members"].to_string().contains("Bob"));
        write(ready["bot"]["id"].as_u64().unwrap() as ClientId);
        let (event, _) = bot.until("message").await;
        assert_eq!(event["author"]["name"], "Bob");
        bot.ask(json!({ "type": "send", "place": event["place"], "text": "voilà" }))
            .await;
        hear(&bob, "réponse du bot", |m| match m {
            ServerMsg::Chat(m) => (m.text == "voilà").then_some(()),
            _ => None,
        });
    });
}

/// Mise à jour de l'application ou du serveur : on revient dans un canal à mot
/// de passe sans le redonner, qu'on l'ait tapé ou qu'on y ait été quand il a été
/// posé. Un nouveau mot de passe efface tout cela.
#[test]
fn a_password_is_asked_once_even_after_a_cut() {
    let srv = server("retour", |_| {});
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    let room = alice.channel + 1;
    let protect = |by: &Client, password: Option<&str>| {
        by.s.msg(ClientMsg::EditChannel {
            channel: room,
            name: "Private".into(),
            topic: String::new(),
            password: password.map(Into::into),
            keep_password: false,
            max_clients: None,
        });
        hear(by, "canal réglé", |m| match m {
            ServerMsg::ChannelUpdated(c) if c.id == room => Some(()),
            _ => None,
        });
    };
    let enter = |c: &Client, password: Option<&str>| {
        c.s.msg(ClientMsg::JoinChannel {
            channel: room,
            password: password.map(Into::into),
        });
    };
    let arrives = |c: &Client| {
        hear(c, "arrivée", |m| match m {
            ServerMsg::ClientMoved { id, channel } if id == c.me => Some(channel),
            _ => None,
        })
    };
    let wrong = |c: &Client| assert_eq!(refusal(c), zogmate_proto::WRONG_CHANNEL_PASSWORD);

    // Killou est dedans quand le mot de passe arrive ; Mia le tape ; Bob non.
    let killou = join(&srv, "Killou");
    enter(&killou, None);
    assert_eq!(arrives(&killou), room);
    protect(&alice, Some("secret"));
    let (mia, bob) = (join(&srv, "Mia"), join(&srv, "Bob"));
    enter(&mia, Some("secret"));
    assert_eq!(arrives(&mia), room);
    enter(&bob, None);
    wrong(&bob);

    // L'application repart, puis le serveur.
    drop(killou.s);
    std::thread::sleep(Duration::from_millis(300));
    let killou = join(&srv, "Killou");
    enter(&killou, None);
    assert_eq!(arrives(&killou), room);
    drop((alice.s, killou.s, mia.s, bob.s));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    for (nick, back) in [("Killou", true), ("Mia", true), ("Bob", false)] {
        let c = join(&srv, nick);
        enter(&c, None);
        if back {
            assert_eq!(arrives(&c), room);
        } else {
            wrong(&c);
        }
    }

    // Changé, il se redemande à ceux qui n'étaient pas là.
    let alice = join(&srv, "Alice");
    protect(&alice, Some("autre"));
    let mia = join(&srv, "Mia");
    enter(&mia, None);
    wrong(&mia);
}

/// Exclure quelqu'un d'un canal le fait sortir une fois : il y revient aussitôt,
/// rien n'en est retenu, et les exclusions d'avant ne ferment plus rien.
#[test]
fn excluding_from_a_channel_lasts_once() {
    use zogmate_proto::rights::{Access, ChannelAccess, Person};
    let srv = server("exclu", |_| {});
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    let killou = join(&srv, "Killou");
    set_role(&alice, &killou, Role::Moderator);
    let (home, room) = (alice.channel, alice.channel + 1);
    let identity = hear(&alice, "Killou modérateur", |m| match m {
        ServerMsg::ClientUpdated(c) if c.id == killou.me => Some(c.identity),
        _ => None,
    });
    let enter = || {
        killou.s.msg(ClientMsg::JoinChannel {
            channel: room,
            password: None,
        });
    };
    let arrives = || {
        hear(&killou, "arrivée", |m| match m {
            ServerMsg::ClientMoved { id, channel } if id == killou.me => Some(channel),
            _ => None,
        })
    };
    let exclude = |banned: Vec<Person>| {
        alice.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
            channel: room,
            access: Access {
                banned,
                ..Access::default()
            },
        }));
    };
    enter();
    assert_eq!(arrives(), room);
    for _ in 0..2 {
        exclude(vec![Person {
            identity: identity.clone(),
            name: "Killou".into(),
        }]);
        assert_eq!(arrives(), home);
        enter();
        assert_eq!(arrives(), room);
    }

    // Une exclusion gardée par un serveur d'avant.
    alice.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
        channel: room,
        access: Access {
            admins: vec![Person {
                identity: "a".repeat(64),
                name: "Zoé".into(),
            }],
            ..Access::default()
        },
    }));
    hear(&alice, "accès", |m| match m {
        ServerMsg::ChannelAccesses(a) if !a.is_empty() => Some(()),
        _ => None,
    });
    drop((alice, killou));
    std::thread::sleep(Duration::from_millis(300));
    let path = srv.dir.join("data/server-state.json");
    let old = std::fs::read_to_string(&path).unwrap();
    let mut state: serde_json::Value = serde_json::from_str(&old).unwrap();
    let mut left = 0;
    for ch in state["layout"].as_array_mut().unwrap() {
        if ch["access"]["admins"][0]["name"] == "Zoé" {
            ch["access"]["banned"] =
                serde_json::json!([{ "identity": identity, "name": "Killou" }]);
            left += 1;
        }
    }
    assert_eq!(left, 1);
    let srv = restart_after(srv, || std::fs::write(&path, state.to_string()).unwrap());
    let killou = join(&srv, "Killou");
    assert_eq!(killou.identity, identity);
    killou.s.msg(ClientMsg::JoinChannel {
        channel: room,
        password: None,
    });
    let channel = hear(&killou, "retour", |m| match m {
        ServerMsg::ClientMoved { id, channel } if id == killou.me => Some(channel),
        _ => None,
    });
    assert_eq!(channel, room);
}

/// Bannir d'un canal dure ce qu'on a choisi, même pour une personne invitée, et
/// se lève. Du serveur, la durée se compte aussi en secondes.
#[test]
fn channel_bans_last_as_long_as_chosen() {
    use zogmate_proto::rights::{Access, ChannelAccess, Person};
    let srv = server("ban-canal", |_| {});
    let alice = join(&srv, "Alice");
    become_admin(&srv, &alice);
    let bob = join(&srv, "Bob");
    let carol = join(&srv, "Carol");
    let (home, room) = (alice.channel, alice.channel + 1);
    let who = |c: &Client, name: &str| Person {
        identity: c.identity.clone(),
        name: name.into(),
    };
    let enter = |c: &Client| {
        c.s.msg(ClientMsg::JoinChannel {
            channel: room,
            password: None,
        });
    };
    let arrives = |c: &Client| {
        hear(c, "arrivée", |m| match m {
            ServerMsg::ClientMoved { id, channel } if id == c.me => Some(channel),
            _ => None,
        })
    };
    let ban = |by: &Client, person: Person, seconds| {
        by.s.msg(ClientMsg::BanFromChannel {
            channel: room,
            person,
            reason: "du calme".into(),
            seconds,
        });
    };
    let listed = |c: &Client| {
        hear(c, "bannis", |m| match m {
            ServerMsg::ChannelBans { channel, bans } if channel == room => Some(bans),
            _ => None,
        })
    };
    // Bob administre le canal, Carol y est invitée.
    alice.s.msg(ClientMsg::SetChannelAccess(ChannelAccess {
        channel: room,
        access: Access {
            admins: vec![who(&bob, "Bob")],
            guests: vec![who(&carol, "Carol")],
            ..Access::default()
        },
    }));
    // Sans attendre, Bob pourrait agir avant d'en avoir le droit.
    hear(&bob, "accès", |m| match m {
        ServerMsg::ChannelAccesses(l) => l.iter().any(|a| a.channel == room).then_some(()),
        _ => None,
    });
    enter(&carol);
    assert_eq!(arrives(&carol), room);

    // Ni un simple membre, ni contre un administrateur, ni contre soi-même.
    ban(&carol, who(&bob, "Bob"), None);
    refusal(&carol);
    carol.s.msg(ClientMsg::ListChannelBans { channel: room });
    refusal(&carol);
    ban(&bob, who(&alice, "Alice"), None);
    let told = refusal(&bob);
    assert!(told.contains("intouchable"), "{told}");
    ban(&bob, who(&bob, "Bob"), None);
    assert!(refusal(&bob).contains("toi-même"));

    ban(&bob, who(&carol, "Carol"), Some(3));
    let start = Instant::now();
    assert_eq!(arrives(&carol), home);
    let told = refusal(&carol);
    assert!(
        told.contains("banni de ce canal") && told.contains("du calme"),
        "{told}"
    );
    let bans = listed(&bob);
    assert_eq!((bans.len(), bans[0].by.as_str()), (1, "Bob"));
    enter(&carol);
    assert!(refusal(&carol).contains("banni de ce canal"));
    alice.s.msg(ClientMsg::Move {
        client: carol.me,
        channel: room,
    });
    assert!(refusal(&alice).contains("bannie de ce canal"));
    // Terminé, le canal se rouvre de lui-même.
    assert!(listed(&bob).is_empty());
    assert!(start.elapsed() >= Duration::from_secs(2));
    enter(&carol);
    assert_eq!(arrives(&carol), room);

    // Pour toujours, même après un redémarrage, jusqu'à ce qu'on le lève.
    ban(&bob, who(&carol, "Carol"), None);
    assert_eq!(arrives(&carol), home);
    assert_eq!(listed(&bob)[0].until, None);
    let carol_id = carol.identity.clone();
    drop((alice, bob, carol));
    std::thread::sleep(Duration::from_millis(300));
    let srv = restart(srv);
    let (alice, carol) = (join(&srv, "Alice"), join(&srv, "Carol"));
    enter(&carol);
    assert!(refusal(&carol).contains("banni de ce canal"));
    alice.s.msg(ClientMsg::UnbanFromChannel {
        channel: room,
        identity: carol_id,
    });
    assert!(listed(&alice).is_empty());
    enter(&carol);
    assert_eq!(arrives(&carol), room);

    // Du serveur, pour huit secondes : sur une machine chargée, revenir en prend
    // déjà plus de deux.
    let start = Instant::now();
    alice.s.msg(ClientMsg::BanFor {
        client: carol.me,
        reason: String::new(),
        seconds: Some(8),
    });
    wait(&carol.s, "bannissement", |ev| {
        matches!(ev, Event::Disconnected { .. }).then_some(())
    });
    drop(carol);
    let refused = connect_as(&srv, "Carol", None, TransmitMode::Continuous);
    let why = wait(&refused, "refus", |ev| match ev {
        Event::Disconnected { reason, .. } => Some(reason),
        _ => None,
    });
    assert!(why.contains("banni de ce serveur"), "{why}");
    drop(refused);
    // La fin s'arrondit à la seconde.
    std::thread::sleep(Duration::from_secs(10).saturating_sub(start.elapsed()));
    let carol = join(&srv, "Carol");
    // Celui-ci se lève tel qu'il a été donné.
    alice.s.msg(ClientMsg::BanFor {
        client: carol.me,
        reason: String::new(),
        seconds: None,
    });
    wait(&carol.s, "bannissement", |ev| {
        matches!(ev, Event::Disconnected { .. }).then_some(())
    });
    alice.s.msg(ClientMsg::ListBans);
    let bans = |c: &Client| {
        hear(c, "bannissements", |m| match m {
            ServerMsg::Bans(b) => Some(b),
            _ => None,
        })
    };
    let all = bans(&alice);
    assert_eq!(all.len(), 1);
    alice.s.msg(ClientMsg::LiftBan(all[0].clone()));
    assert!(bans(&alice).is_empty());
    join(&srv, "Carol");
}

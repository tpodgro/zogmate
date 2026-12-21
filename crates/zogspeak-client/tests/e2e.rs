//! Tests de bout en bout : un vrai serveur et de vrais clients (voix simulée,
//! pas de carte son) dans le même processus.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use zogspeak_client::audio::{AudioOptions, Controls, TransmitMode};
use zogspeak_client::screen::ShareOptions;
use zogspeak_client::session::{Command, ConnectParams, Event, Session};
use zogspeak_proto::{ChatTarget, ClientId, ClientMsg, Role, ServerMsg};
use zogspeak_server::config::Config;

struct TestServer {
    addr: String,
    key: Option<String>,
    web_port: Option<u16>,
    dir: PathBuf,
    _rt: tokio::runtime::Runtime,
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("zogspeak-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn server(name: &str, tweak: impl FnOnce(&mut Config)) -> TestServer {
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
    let running = rt.block_on(async { zogspeak_server::start(&cfg, &dir.join("data")).unwrap() });
    TestServer {
        addr: running.addr.to_string(),
        key: running.server.privilege_key(),
        web_port: running.web_port,
        dir,
        _rt: rt,
    }
}

struct Client {
    s: Session,
    me: ClientId,
    channel: u32,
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
            denoise: false,
            bitrate: 32_000,
        },
        controls: Controls::new(mode, -45, 1.0),
        notify: Arc::new(|| {}),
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
    let (me, channel) = wait(&s, "bienvenue", |ev| match ev {
        Event::Server(ServerMsg::Welcome {
            your_id, clients, ..
        }) => Some((
            your_id,
            clients.iter().find(|c| c.id == your_id).unwrap().channel,
        )),
        Event::Disconnected { reason } => panic!("connexion échouée : {reason}"),
        _ => None,
    });
    Client { s, me, channel }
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
    });
    let err = wait(&alice.s, "refus", |ev| match ev {
        Event::TransferFailed { error, .. } => Some(error),
        _ => None,
    });
    assert!(err.contains("trop volumineux"), "{err}");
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
        Event::Disconnected { reason } => Some(reason),
        _ => None,
    });
    assert!(
        reason.contains("expulsé par Alice") && reason.contains("du calme"),
        "{reason}"
    );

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
        Event::Disconnected { reason } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("banni"), "{reason}");
}

#[test]
fn password_and_pinning() {
    let srv = server("password", |c| c.password = Some("s3cret".into()));
    let bad = connect_as(&srv, "Eve", Some("devine"), TransmitMode::Vad);
    let reason = wait(&bad, "refus", |ev| match ev {
        Event::Disconnected { reason } => Some(reason),
        _ => None,
    });
    assert!(reason.contains("mot de passe"), "{reason}");

    let good = connect_as(&srv, "Eve", Some("s3cret"), TransmitMode::Vad);
    let first = wait(&good, "connexion", |ev| match ev {
        Event::Connected { first_time, .. } => Some(first_time),
        Event::Disconnected { reason } => panic!("{reason}"),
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
        max_height: 0,
        fps: 20,
        quality: 70,
        test_pattern: true,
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

    alice.s.send(Command::StopShare);
    wait(&bob.s, "fin du partage", |ev| {
        matches!(ev, Event::ScreenEnded { .. }).then_some(())
    });
    wait(&alice.s, "arrêt confirmé", |ev| match ev {
        Event::ShareStopped { error } => {
            let _: () = assert!(error.is_none(), "{error:?}");
            Some(())
        }
        _ => None,
    });
}

#[test]
fn share_disabled_for_members() {
    let srv = server("noshare", |c| c.permissions.share_screen = false);
    let alice = join(&srv, "Alice");
    alice.s.send(Command::StartShare(ShareOptions {
        test_pattern: true,
        ..Default::default()
    }));
    let err = wait(&alice.s, "refus", |ev| match ev {
        Event::ShareStopped { error } => error,
        _ => None,
    });
    assert!(err.contains("désactivé"), "{err}");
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
    let mut fake = server("pin-b", |c| {
        c.bind = format!("127.0.0.1:{port}").parse().unwrap()
    });
    fake.dir = home; // même dossier client : même liste de serveurs connus
    let s = connect_as(&fake, "Alice", None, TransmitMode::Vad);
    let reason = wait(&s, "refus", |ev| match ev {
        Event::Disconnected { reason } => Some(reason),
        Event::Server(_) => panic!("le client a accepté un serveur usurpé"),
        _ => None,
    });
    assert!(
        reason.contains(zogspeak_client::net::IDENTITY_CHANGED),
        "{reason}"
    );

    // Après confirmation explicite par l'utilisateur, la connexion passe.
    zogspeak_client::net::forget_server(&fake.dir.join("home-Alice"), &addr);
    let s = connect_as(&fake, "Alice", None, TransmitMode::Vad);
    wait(&s, "connexion", |ev| {
        matches!(ev, Event::Server(ServerMsg::Welcome { .. })).then_some(())
    });
}

#[test]
fn friend_requests_are_relayed() {
    let srv = server("friends", |_| {});
    let alice = join(&srv, "Alice");
    let bob = join(&srv, "Bob");

    alice.s.msg(ClientMsg::FriendRequest { client: bob.me });
    let from = wait(&bob.s, "demande d'ami", |ev| match ev {
        Event::Server(ServerMsg::FriendRequest { from }) => Some(from),
        _ => None,
    });
    assert_eq!(from, alice.me);

    bob.s.msg(ClientMsg::FriendAnswer {
        client: alice.me,
        accept: true,
    });
    let (from, accept) = wait(&alice.s, "réponse", |ev| match ev {
        Event::Server(ServerMsg::FriendAnswer { from, accept }) => Some((from, accept)),
        _ => None,
    });
    assert_eq!((from, accept), (bob.me, true));

    // Un refus est relayé de la même façon.
    bob.s.msg(ClientMsg::FriendRequest { client: alice.me });
    wait(&alice.s, "demande inverse", |ev| match ev {
        Event::Server(ServerMsg::FriendRequest { from }) if from == bob.me => Some(()),
        _ => None,
    });
    alice.s.msg(ClientMsg::FriendAnswer {
        client: bob.me,
        accept: false,
    });
    let accept = wait(&bob.s, "refus", |ev| match ev {
        Event::Server(ServerMsg::FriendAnswer { accept, .. }) => Some(accept),
        _ => None,
    });
    assert!(!accept);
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

    let provider = zogspeak_client::net::crypto_provider();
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
        assert!(page.contains("ZOGSPEAK"));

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

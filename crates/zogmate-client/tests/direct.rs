//! Appels directs entre deux machines dont la box ne laisse rien entrer.
//! À part de `e2e.rs` : l'annuaire d'essai est commun à tout le programme.

use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, UdpPoller};
use std::collections::HashSet;
use std::io::{self, IoSliceMut};
use std::net::SocketAddr;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};
use std::time::Duration;
use zogmate_client::{net, session};
use zogmate_server::config::Config;
use zogmate_server::direct::{self, Direct};
use zogmate_server::names::Published;

/// Une prise derrière une box : n'entre que ce qui vient d'une adresse à qui
/// on a déjà écrit.
#[derive(Debug)]
struct Boxed {
    inner: Arc<dyn AsyncUdpSocket>,
    written: Mutex<HashSet<SocketAddr>>,
}

fn plain(a: SocketAddr) -> SocketAddr {
    SocketAddr::new(a.ip().to_canonical(), a.port())
}

impl AsyncUdpSocket for Boxed {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        self.inner.clone().create_io_poller()
    }

    fn try_send(&self, transmit: &Transmit) -> io::Result<()> {
        let to = plain(transmit.destination);
        self.written.lock().unwrap().insert(to);
        self.inner.try_send(transmit)
    }

    fn poll_recv(
        &self,
        cx: &mut Context,
        bufs: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        let n = ready!(self.inner.poll_recv(cx, bufs, meta))?;
        let written = self.written.lock().unwrap();
        for m in &mut meta[..n] {
            if !written.contains(&plain(m.addr)) {
                m.len = 0;
            }
        }
        Poll::Ready(Ok(n))
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.inner.local_addr()
    }
}

struct Person {
    home: std::path::PathBuf,
    identity: String,
    key: String,
}

fn person(dir: &Path, nick: &str) -> Person {
    let home = dir.join(nick);
    let (cert, _) = net::load_or_create_identity(&home).unwrap();
    std::fs::copy(home.join("identity-cert.der"), home.join("server-cert.der")).unwrap();
    std::fs::copy(home.join("identity-key.der"), home.join("server-key.der")).unwrap();
    Person {
        home,
        identity: zogmate_proto::identity_of(&cert),
        key: net::random_hex(20),
    }
}

/// Ouvre le salon de `me`, qui n'admet que `friend`.
async fn lounge(me: &Person, friend: &Person) -> (zogmate_server::Running, Arc<Direct>) {
    let cfg = Config {
        web: false,
        announce: false,
        ..Default::default()
    };
    let socket = Arc::new(Boxed {
        inner: direct::bind(0).unwrap(),
        written: Mutex::default(),
    });
    let (running, salon) = direct::start(&cfg, &me.home, socket, &me.key).unwrap();
    let friends = [friend.identity.clone()];
    running.server.set_lounge(friends.into_iter().collect());
    let serving = salon.clone();
    // Ni serveur STUN ni vraie box : tout reste sur cette machine. Avec son
    // adresse publique, l'appel pourrait sortir et revenir par le routeur du
    // réseau, qui en changerait le port.
    tokio::spawn(async move { serving.serve(&[], false).await });
    for _ in 0..200 {
        if salon.published() == Published::Ok {
            return (running, salon);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("salon jamais annoncé : {:?}", salon.published());
}

#[test]
fn a_call_goes_through_two_closed_routers() {
    let testnet = mainline::Testnet::new(8).unwrap();
    let nodes: Vec<String> = testnet
        .bootstrap
        .iter()
        .map(|n| n.replace("0.0.0.0", "127.0.0.1"))
        .collect();
    unsafe { std::env::set_var("ZOGMATE_DHT_BOOTSTRAP", nodes.join(",")) };
    let dir = std::env::temp_dir().join(format!("zogmate-direct-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (alice, bob) = (person(&dir, "alice"), person(&dir, "bob"));
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let ((_a, from_alice), (b, from_bob)) =
            tokio::join!(lounge(&alice, &bob), lounge(&bob, &alice));
        let to_bob = format!("ami:{}:{}", bob.key, bob.identity);

        // Comme avant : la box de Bob ne laisse pas entrer Alice.
        assert!(net::connect_from(None, &to_bob, &alice.home).await.is_err());

        // Depuis son salon, Alice prévient Bob, et les deux box s'ouvrent.
        let list: Vec<String> = from_alice
            .addresses()
            .iter()
            .map(|a| a.to_string())
            .collect();
        let ticket = format!("appel:{}@{}", alice.identity, list.join(","));
        let c = net::connect_from(Some(from_alice.clone()), &to_bob, &alice.home)
            .await
            .unwrap();
        session::ring(c, "Alice", &ticket).await.unwrap();
        let rings = b.server.take_rings();
        assert_eq!(rings.len(), 1);
        // Bob sait par où Alice est arrivée.
        let first = rings[0].ticket.split(['@', ',']).nth(1).unwrap();
        let first: SocketAddr = first.parse().unwrap();
        assert_eq!(first.port(), from_alice.port());

        // Il répond par le même chemin, sans attendre.
        let answer = net::connect_from(Some(from_bob.clone()), &rings[0].ticket, &bob.home);
        tokio::time::timeout(Duration::from_secs(3), answer)
            .await
            .expect("la box d'Alice s'est refermée")
            .unwrap();

        // Amis tous les deux : le passage s'ouvre d'avance, et l'appel suivant
        // aboutit aussitôt.
        assert!(from_alice.near(&bob.identity).is_empty());
        let one = |p: &Person| [(p.identity.clone(), p.key.clone())].into_iter().collect();
        from_alice.set_friends(one(&bob));
        from_bob.set_friends(one(&alice));
        for _ in 0..450 {
            if !from_alice.near(&bob.identity).is_empty()
                && !from_bob.near(&alice.identity).is_empty()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        for (from, to, home) in [
            (&from_alice, &bob, &alice.home),
            (&from_bob, &alice, &bob.home),
        ] {
            let target = format!("ami:{}:{}", to.key, to.identity);
            let call = net::connect_from(Some(from.clone()), &target, home);
            tokio::time::timeout(Duration::from_secs(1), call)
                .await
                .expect("passage entretenu trop lent")
                .unwrap();
        }
    });
    rt.shutdown_background();
    let _ = std::fs::remove_dir_all(&dir);
}

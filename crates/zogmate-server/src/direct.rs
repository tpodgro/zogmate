//! Appels directs : ouvrir un passage entre deux machines, box comprises.
//!
//! Une box laisse sortir mais pas entrer, et le pare-feu de Windows fait de
//! même. Trois moyens se complètent, sans rien demander à personne :
//!
//! 1. le port est ouvert sur la box quand elle l'accepte (voir [`crate::upnp`]) ;
//! 2. l'adresse IPv6, quand il y en a une, évite le partage d'adresse des
//!    opérateurs ;
//! 3. sinon on **perce** : si les deux machines s'envoient des paquets en même
//!    temps, chaque box croit que l'autre lui répond, et laisse passer.
//!
//! Percer demande que tout parte d'une même prise UDP, celle du salon : c'est
//! elle que la box associe à l'adresse publique. [`Wire`] s'y glisse pour
//! échanger ses propres paquets (au format STUN) à côté de ceux de QUIC.
//!
//! Pour que l'ami perce au même moment, on lui laisse un mot chiffré dans
//! l'annuaire (voir [`names::Knock`]), qu'il relève régulièrement.
//!
//! Relever un mot prend du temps : entre amis présents tous les deux, le
//! passage est donc ouvert d'avance et entretenu, et l'appel sonne aussitôt.

use crate::names::{self, Knock, Published};
use crate::{Running, config::Config, host, upnp};
use anyhow::{Context as _, Result};
use quinn::udp::{RecvMeta, Transmit};
use quinn::{AsyncUdpSocket, Runtime, UdpPoller};
use std::collections::{HashMap, HashSet};
use std::io::{self, IoSliceMut};
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::task::{Context, Poll, ready};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, mpsc, oneshot};

/// Deuxième serveur STUN : secours du premier, et comparaison des deux
/// réponses pour reconnaître une box qui change de port à chaque destinataire.
pub const OTHER_STUN: &str = "stun.cloudflare.com:3478";
/// Relevé de l'adresse publique. Assez souvent pour que la box n'oublie pas
/// le port associé au salon (certaines l'oublient en 30 secondes).
const LOOK_AROUND: Duration = Duration::from_secs(25);
/// Les entrées de l'annuaire expirent au bout de deux heures environ.
const REPUBLISH: Duration = Duration::from_secs(20 * 60);
/// Relevé des mots laissés par ceux qui n'arrivent pas à nous joindre.
const READ_KNOCKS: Duration = Duration::from_secs(12);
/// Le même quand il faut ménager la connexion : l'ami attend un peu plus, mais on
/// est encore à temps (voir [`OPENING`]).
const READ_KNOCKS_SPARING: Duration = Duration::from_secs(30);
/// Temps laissé à l'ami pour relever le mot, et aux deux box pour s'ouvrir.
pub const OPENING: Duration = Duration::from_secs(45);
/// Entre deux paquets pendant qu'on perce.
const PUNCH: Duration = Duration::from_millis(500);
/// Un passage trouvé reste ouvert le temps que l'appelé réponde.
const HOLD: Duration = Duration::from_secs(120);
const HOLD_PUNCH: Duration = Duration::from_secs(10);
/// Entretien du passage vers un ami : moins de 30 secondes, voir plus haut.
const NEAR_PUNCH: Duration = Duration::from_secs(15);
/// Sans nouvelles depuis ce temps, le passage est tenu pour fermé.
const NEAR_ALIVE: Duration = Duration::from_secs(40);
/// Adresses d'un ami cherchées à nouveau dans l'annuaire. Celui qui arrive ou
/// change de réseau prévient les autres : pas besoin de le guetter.
const NEAR_REFRESH: Duration = Duration::from_secs(10 * 60);
/// Temps laissé à un ami pour se manifester avant de lui laisser un mot.
const NEAR_WAIT: Duration = Duration::from_secs(8);
/// Adresses visées au plus pour un même passage.
const MAX_PEERS: usize = 12;

type Token = [u8; 12];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn token() -> Token {
    let mut t = [0u8; 12];
    getrandom::fill(&mut t).expect("générateur aléatoire du système indisponible");
    t
}

fn canonical(a: SocketAddr) -> SocketAddr {
    SocketAddr::new(a.ip().to_canonical(), a.port())
}

/// Peut-on viser cette adresse ? Elle vient d'un ami, mais autant ne pas
/// arroser un réseau entier.
fn aimable(a: &SocketAddr) -> bool {
    let broadcast = matches!(a.ip(), IpAddr::V4(v4) if v4.is_broadcast());
    a.port() != 0 && !a.ip().is_unspecified() && !a.ip().is_multicast() && !broadcast
}

/// Un passage en cours d'ouverture, ou gardé ouvert.
#[derive(Debug)]
struct Passage {
    peers: Vec<SocketAddr>,
    /// Adresses d'où l'autre nous a atteints, et quand pour la dernière fois :
    /// le passage est ouvert.
    seen: Vec<(SocketAddr, Instant)>,
    tell: Option<mpsc::UnboundedSender<SocketAddr>>,
    every: Duration,
    next: Instant,
    until: Instant,
}

/// La prise UDP du salon : QUIC s'en sert comme d'une prise ordinaire, et les
/// paquets STUN qui y arrivent sont traités ici.
#[derive(Debug)]
struct Wire {
    inner: Arc<dyn AsyncUdpSocket>,
    v6: bool,
    asks: Mutex<HashMap<Token, oneshot::Sender<SocketAddr>>>,
    passages: Mutex<HashMap<Token, Passage>>,
    /// Un passage vient d'être ajouté.
    added: Notify,
}

impl Wire {
    fn new(inner: Arc<dyn AsyncUdpSocket>) -> io::Result<Self> {
        Ok(Self {
            v6: inner.local_addr()?.is_ipv6(),
            inner,
            asks: Mutex::default(),
            passages: Mutex::default(),
            added: Notify::new(),
        })
    }

    /// Envoie un paquet. S'il se perd, le suivant fera l'affaire.
    fn send(&self, to: SocketAddr, contents: &[u8]) {
        let destination = match to {
            SocketAddr::V4(a) if self.v6 => {
                SocketAddr::new(a.ip().to_ipv6_mapped().into(), a.port())
            }
            SocketAddr::V6(_) if !self.v6 => return,
            a => a,
        };
        let _ = self.inner.try_send(&Transmit {
            destination,
            ecn: None,
            contents,
            segment_size: None,
            src_ip: None,
        });
    }

    fn punch(&self, token: &Token, to: SocketAddr) {
        self.send(to, &upnp::stun_packet(upnp::STUN_INDICATION, token));
    }

    /// Un paquet STUN est arrivé.
    fn receive(&self, from: SocketAddr, msg: &[u8]) {
        let Some((kind, token)) = upnp::stun_head(msg) else {
            return;
        };
        if kind == upnp::STUN_ANSWER {
            let ask = lock(&self.asks).remove(&token);
            if let (Some(ask), Some(seen)) = (ask, upnp::parse_stun(msg, &token)) {
                let _ = ask.send(seen);
            }
        } else if kind == upnp::STUN_INDICATION {
            // Un numéro inconnu n'obtient aucune réponse.
            let mut passages = lock(&self.passages);
            let Some(p) = passages.get_mut(&token) else {
                return;
            };
            let now = Instant::now();
            p.seen
                .retain(|(a, at)| *a == from || at.elapsed() < NEAR_ALIVE);
            if let Some((_, at)) = p.seen.iter_mut().find(|(a, _)| *a == from) {
                let quiet = at.elapsed() > NEAR_ALIVE;
                *at = now;
                if !quiet {
                    return;
                }
            } else if p.seen.len() < MAX_PEERS {
                p.seen.push((from, now));
            } else {
                return;
            }
            // Une box peut avoir changé de port en route : on vise celui-ci.
            if !p.peers.contains(&from) && p.peers.len() < MAX_PEERS {
                p.peers.push(from);
            }
            if let Some(tell) = &p.tell {
                let _ = tell.send(from);
            }
            drop(passages);
            self.punch(&token, from);
        }
    }

    fn open(
        &self,
        token: Token,
        peers: &[SocketAddr],
        (every, lasting): (Duration, Duration),
        tell: Option<mpsc::UnboundedSender<SocketAddr>>,
    ) {
        let now = Instant::now();
        let peers = peers.iter().map(|a| canonical(*a)).filter(aimable);
        let passage = Passage {
            peers: peers.take(MAX_PEERS).collect(),
            seen: Vec::new(),
            tell,
            every,
            next: now,
            until: now + lasting,
        };
        lock(&self.passages).insert(token, passage);
        self.added.notify_one();
    }

    /// Entretient un passage durable vers `peers`, sans oublier par où l'autre
    /// est déjà arrivé.
    fn keep(&self, token: Token, peers: &[SocketAddr]) {
        let mut all = peers.to_vec();
        let mut seen = Vec::new();
        if let Some(old) = lock(&self.passages).remove(&token) {
            seen = old.seen;
            seen.retain(|(_, at)| at.elapsed() < NEAR_ALIVE);
        }
        for (a, _) in &seen {
            if !all.contains(a) {
                all.insert(0, *a);
            }
        }
        self.open(token, &all, (NEAR_PUNCH, NEAR_REFRESH * 2), None);
        if let Some(p) = lock(&self.passages).get_mut(&token) {
            p.seen.extend(seen);
        }
    }

    /// Par où l'autre nous a atteints récemment, le plus récent d'abord.
    fn alive(&self, token: &Token) -> Vec<SocketAddr> {
        let passages = lock(&self.passages);
        let mut seen = passages.get(token).map_or(Vec::new(), |p| p.seen.clone());
        seen.retain(|(_, at)| at.elapsed() < NEAR_ALIVE);
        seen.sort_by_key(|(_, at)| at.elapsed());
        seen.into_iter().map(|(a, _)| a).collect()
    }

    /// Envoie ce qui est dû, et dit quand revenir.
    fn tick(&self) -> Option<Instant> {
        let now = Instant::now();
        let mut due = Vec::new();
        let mut passages = lock(&self.passages);
        passages.retain(|_, p| p.until > now);
        for (token, p) in passages.iter_mut().filter(|(_, p)| p.next <= now) {
            p.next = now + p.every;
            due.extend(p.peers.iter().map(|a| (*token, *a)));
        }
        let next = passages.values().map(|p| p.next).min();
        drop(passages);
        for (token, to) in due {
            self.punch(&token, to);
        }
        next
    }

    async fn keep_punching(&self) {
        loop {
            match self.tick() {
                Some(next) => {
                    tokio::select! {
                        _ = tokio::time::sleep_until(next.into()) => {}
                        _ = self.added.notified() => {}
                    }
                }
                None => self.added.notified().await,
            }
        }
    }

    /// Adresse publique du salon, vue par `server`.
    async fn ask(&self, server: &str) -> Option<SocketAddr> {
        let to = tokio::net::lookup_host(server)
            .await
            .ok()?
            .find(|a| a.is_ipv4())?;
        let token = token();
        let (tx, mut rx) = oneshot::channel();
        lock(&self.asks).insert(token, tx);
        let mut seen = None;
        for _ in 0..3 {
            self.send(to, &upnp::stun_packet(upnp::STUN_REQUEST, &token));
            if let Ok(answer) = tokio::time::timeout(Duration::from_millis(800), &mut rx).await {
                seen = answer.ok();
                break;
            }
        }
        lock(&self.asks).remove(&token);
        seen
    }
}

impl AsyncUdpSocket for Wire {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        self.inner.clone().create_io_poller()
    }

    fn try_send(&self, transmit: &Transmit) -> io::Result<()> {
        self.inner.try_send(transmit)
    }

    fn poll_recv(
        &self,
        cx: &mut Context,
        bufs: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        let n = ready!(self.inner.poll_recv(cx, bufs, meta))?;
        for (buf, meta) in bufs.iter().zip(meta.iter_mut()).take(n) {
            let data = &buf[..meta.len];
            if upnp::stun_head(data).is_some() {
                // Le système regroupe parfois des paquets de même taille.
                for part in data.chunks(meta.stride.max(1)) {
                    self.receive(canonical(meta.addr), part);
                }
                // QUIC n'a rien à y lire.
                meta.len = 0;
            }
        }
        Poll::Ready(Ok(n))
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.inner.local_addr()
    }

    fn max_transmit_segments(&self) -> usize {
        self.inner.max_transmit_segments()
    }

    fn max_receive_segments(&self) -> usize {
        self.inner.max_receive_segments()
    }

    fn may_fragment(&self) -> bool {
        self.inner.may_fragment()
    }
}

/// Le salon d'une personne et ses passages vers ses amis.
pub struct Direct {
    endpoint: quinn::Endpoint,
    wire: Arc<Wire>,
    port: u16,
    rendezvous: String,
    addrs: Mutex<Vec<SocketAddr>>,
    mapping: Mutex<Option<upnp::Mapping>>,
    published: Mutex<Published>,
    /// La box change de port à chaque destinataire : percer peut échouer.
    strict: AtomicBool,
    /// Clés de rendez-vous de mes amis, par identité.
    friends: Mutex<HashMap<String, String>>,
}

/// Prise UDP du salon : IPv6 et IPv4 ensemble si le système le permet.
pub fn bind(port: u16) -> Result<Arc<dyn AsyncUdpSocket>> {
    let both = || -> io::Result<std::net::UdpSocket> {
        use socket2::{Domain, Protocol, Socket, Type};
        let s = Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::UDP))?;
        s.set_only_v6(false)?;
        s.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)).into())?;
        Ok(s.into())
    };
    let socket = both()
        .or_else(|_| std::net::UdpSocket::bind(("0.0.0.0", port)))
        .with_context(|| format!("impossible d'écouter sur le port {port}"))?;
    socket.set_nonblocking(true)?;
    Ok(quinn::TokioRuntime.wrap_udp_socket(socket)?)
}

/// Démarre un salon sur la prise `socket`. [`Direct::serve`] fait le reste.
pub fn start(
    cfg: &Config,
    data_dir: &Path,
    socket: Arc<dyn AsyncUdpSocket>,
    rendezvous: &str,
) -> Result<(Running, Arc<Direct>)> {
    let wire = Arc::new(Wire::new(socket)?);
    let running = crate::start_on(cfg, data_dir, Some(wire.clone()))?;
    let direct = Arc::new(Direct {
        endpoint: running.endpoint.clone(),
        wire,
        port: running.addr.port(),
        rendezvous: rendezvous.to_string(),
        addrs: Mutex::default(),
        mapping: Mutex::default(),
        published: Mutex::default(),
        strict: AtomicBool::new(false),
        friends: Mutex::default(),
    });
    Ok((running, direct))
}

impl Direct {
    /// La prise d'où partent aussi les appels.
    pub fn endpoint(&self) -> &quinn::Endpoint {
        &self.endpoint
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Adresses où ce salon est joignable.
    pub fn addresses(&self) -> Vec<SocketAddr> {
        let known = lock(&self.addrs).clone();
        if known.is_empty() {
            return self.gather(None);
        }
        known
    }

    pub fn published(&self) -> Published {
        lock(&self.published).clone()
    }

    /// Ma box change de port à chaque destinataire (4G, certaines
    /// entreprises) et n'a pas ouvert le mien.
    pub fn strict(&self) -> bool {
        self.strict.load(Ordering::Relaxed) && lock(&self.mapping).is_none()
    }

    pub fn set_friends(&self, friends: HashMap<String, String>) {
        *lock(&self.friends) = friends;
    }

    /// Numéro du passage entre deux amis : le même des deux côtés, et connu
    /// d'eux seuls.
    fn pair(&self, theirs: &str) -> Token {
        let mut keys = [self.rendezvous.as_str(), theirs];
        keys.sort_unstable();
        let hash = names::derive("zogmate-passage", &keys.join("/"));
        let mut token = [0; 12];
        token.copy_from_slice(&hash[..12]);
        token
    }

    /// Adresses d'un ami vers qui le passage est déjà ouvert.
    pub fn near(&self, identity: &str) -> Vec<SocketAddr> {
        match self.rendezvous_of(identity) {
            Some(key) => self.wire.alive(&self.pair(&key)),
            None => Vec::new(),
        }
    }

    /// Clé de rendez-vous d'un ami.
    pub fn rendezvous_of(&self, identity: &str) -> Option<String> {
        lock(&self.friends)
            .get(&identity.to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .cloned()
    }

    /// Tient le salon joignable, tant qu'on ne l'arrête pas. `stun` : serveurs
    /// qui disent l'adresse publique, dans l'ordre de préférence.
    pub async fn serve(&self, stun: &[&str], open_port: bool) {
        tokio::join!(
            self.wire.keep_punching(),
            self.announce(stun),
            self.answer_knocks(),
            self.stay_near(),
            async {
                if open_port {
                    self.keep_port_open().await;
                }
            },
        );
    }

    /// Referme le port de la box et coupe les appels.
    pub async fn close(&self, running: &Running) {
        let reach = host::Reach {
            mapping: lock(&self.mapping).take(),
            ..Default::default()
        };
        host::close(running, &reach).await;
    }

    async fn keep_port_open(&self) {
        let port = self.port;
        loop {
            let before = lock(&self.mapping).as_ref().map(|m| m.port);
            let task = move || upnp::map_lounge(port, before.unwrap_or(port));
            let mapping = match tokio::task::spawn_blocking(task).await {
                Ok(Ok(m)) => Some(m),
                Ok(Err(e)) => {
                    tracing::debug!("ouverture du port des appels : {e}");
                    None
                }
                Err(_) => return,
            };
            let wait = if mapping.is_some() { 20 * 60 } else { 5 * 60 };
            *lock(&self.mapping) = mapping;
            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
    }

    /// Toutes mes adresses. `seen` : la publique, vue de l'extérieur.
    fn gather(&self, seen: Option<SocketAddr>) -> Vec<SocketAddr> {
        let mut out: Vec<SocketAddr> = Vec::new();
        let mut add = |ip: IpAddr, port: u16| {
            let addr = SocketAddr::new(ip, port);
            if !out.contains(&addr) {
                out.push(addr);
            }
        };
        if let Some(m) = lock(&self.mapping).as_ref() {
            let public = m
                .external_ip
                .filter(|ip| !host::is_private(*ip) && !host::is_cgnat(*ip));
            if let Some(ip) = public {
                add(ip, m.port);
            }
        }
        if let Some(seen) = seen {
            add(seen.ip(), seen.port());
            // Port redirigé à la main sur la box.
            add(seen.ip(), self.port);
        }
        if let Some(ip) = upnp::local_ip_towards(([1, 1, 1, 1], 53).into()) {
            add(ip, self.port);
        }
        let far = SocketAddr::from(([0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111], 53));
        if self.wire.v6
            && let Some(IpAddr::V6(ip)) = upnp::local_ip_towards(far)
            && ip.segments()[0] & 0xe000 == 0x2000
        {
            add(ip.into(), self.port);
        }
        out
    }

    /// Adresse publique du salon, vue par le premier des serveurs `stun` qui
    /// répond. `compare` : les interroger tous pour reconnaître une box qui
    /// change de port, une fois par réseau.
    async fn look(&self, stun: &[&str], compare: bool) -> Option<SocketAddr> {
        if !compare
            && let Some(first) = stun.first()
            && let Some(seen) = self.wire.ask(first).await
        {
            return Some(seen);
        }
        let asks = stun.iter().map(|server| self.wire.ask(server));
        let seen: Vec<SocketAddr> = futures_util::future::join_all(asks)
            .await
            .into_iter()
            .flatten()
            .collect();
        if let [a, b, ..] = seen[..] {
            self.strict.store(a.port() != b.port(), Ordering::Relaxed);
        }
        seen.first().copied()
    }

    async fn announce(&self, stun: &[&str]) {
        let secret = names::friend_secret(&self.rendezvous);
        let mut last: Option<(Vec<SocketAddr>, Instant)> = None;
        let mut network = None;
        let mut seen = None;
        loop {
            let local = upnp::local_ip_towards(([1, 1, 1, 1], 53).into());
            let moved = network != Some(local);
            let found = self.look(stun, moved).await;
            // Une réponse perdue ne change pas l'adresse, un autre réseau si.
            if found.is_some() || moved {
                seen = found;
            }
            // Sans réponse, la comparaison reste à faire.
            if found.is_some() {
                network = Some(local);
            }
            let addrs = self.gather(seen);
            *lock(&self.addrs) = addrs.clone();
            let fresh = last
                .as_ref()
                .is_some_and(|(sent, at)| *sent == addrs && at.elapsed() < REPUBLISH);
            if !fresh {
                let result = if addrs.is_empty() {
                    Err(anyhow::anyhow!("adresse de cette machine inconnue"))
                } else {
                    match names::directory() {
                        Ok(d) => d.publish(&secret, &addrs).await,
                        Err(e) => Err(e),
                    }
                };
                *lock(&self.published) = match result {
                    Ok(()) => {
                        last = Some((addrs, Instant::now()));
                        Published::Ok
                    }
                    Err(e) => {
                        tracing::debug!("annonce du salon : {e:#}");
                        Published::Failed(format!("{e:#}"))
                    }
                };
            }
            tokio::time::sleep(LOOK_AROUND).await;
        }
    }

    /// Ouvre d'avance un passage vers chaque ami.
    async fn stay_near(&self) {
        use futures_util::StreamExt;
        // Mes adresses la dernière fois, et la date de chaque recherche.
        let mut mine = Vec::new();
        let mut looked: HashMap<String, Instant> = HashMap::new();
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if self.published() != Published::Ok {
                continue;
            }
            let now = self.addresses();
            if now != mine {
                mine = now;
                looked.clear();
            }
            let keys: HashSet<String> = lock(&self.friends)
                .values()
                .filter(|k| !k.is_empty())
                .cloned()
                .collect();
            looked.retain(|k, at| {
                let kept = keys.contains(k);
                if !kept {
                    // Il n'est plus dans mes amis.
                    lock(&self.wire.passages).remove(&self.pair(k));
                }
                kept && at.elapsed() < NEAR_REFRESH
            });
            let due: Vec<String> = keys
                .into_iter()
                .filter(|k| !looked.contains_key(k))
                .collect();
            for k in &due {
                looked.insert(k.clone(), Instant::now());
            }
            let mine = &mine;
            futures_util::stream::iter(due)
                .for_each_concurrent(4, |key| self.approach(key, mine))
                .await;
        }
    }

    async fn approach(&self, key: String, mine: &[SocketAddr]) {
        let token = self.pair(&key);
        let Ok(directory) = names::directory() else {
            return;
        };
        let secret = names::friend_secret(&key);
        let mut peers = directory.resolve(&secret).await.unwrap_or_default();
        let known = !peers.is_empty();
        peers.retain(|a| !mine.contains(a));
        self.wire.keep(token, &peers);
        if !known {
            return;
        }
        tokio::time::sleep(NEAR_WAIT).await;
        // Il ne sait peut-être pas encore où je suis.
        if self.wire.alive(&token).is_empty() {
            let knock = Knock::new(token, mine.to_vec());
            if let Err(e) = directory.knock(&key, &knock).await {
                tracing::debug!("mot à un ami : {e:#}");
            }
        }
    }

    /// Perce vers ceux qui n'arrivent pas à nous joindre.
    async fn answer_knocks(&self) {
        let mut answered: HashSet<(Token, u64)> = HashSet::new();
        loop {
            let knocks = match names::directory() {
                Ok(d) => d.knocks(&self.rendezvous).await,
                Err(e) => Err(e),
            };
            if let Ok(knocks) = knocks {
                let present: HashSet<_> = knocks.iter().map(|k| (k.token, k.at)).collect();
                for k in knocks.into_iter().filter(Knock::recent) {
                    if !answered.insert((k.token, k.at)) {
                        continue;
                    }
                    let friend = lock(&self.friends)
                        .values()
                        .any(|key| self.pair(key) == k.token);
                    if friend {
                        self.wire.keep(k.token, &k.addrs);
                    } else {
                        self.wire.open(k.token, &k.addrs, (PUNCH, OPENING), None);
                    }
                }
                answered.retain(|t| present.contains(t));
            }
            tokio::time::sleep(match names::sparing() {
                true => READ_KNOCKS_SPARING,
                false => READ_KNOCKS,
            })
            .await;
        }
    }

    /// Demande à un ami de percer vers nous, et perce vers lui.
    pub fn knock(self: &Arc<Self>, rendezvous: &str, peers: &[SocketAddr]) -> Door {
        let (tx, found) = mpsc::unbounded_channel();
        let token = token();
        self.wire.open(token, peers, (PUNCH, OPENING), Some(tx));
        let knock = Knock::new(token, self.addresses());
        let rendezvous = rendezvous.to_string();
        let letter = tokio::spawn(async move {
            let Ok(directory) = names::directory() else {
                return;
            };
            // Un autre appelant peut écraser le mot au même instant.
            for _ in 0..2 {
                if let Err(e) = directory.knock(&rendezvous, &knock).await {
                    tracing::debug!("mot à un ami : {e:#}");
                }
                tokio::time::sleep(Duration::from_secs(12)).await;
            }
        });
        Door {
            direct: self.clone(),
            token,
            found,
            letter,
        }
    }

    /// Garde ouvert un passage qui vient de servir : l'ami reviendra par là
    /// en répondant.
    pub fn hold(&self, peer: SocketAddr) {
        self.wire.open(token(), &[peer], (HOLD_PUNCH, HOLD), None);
    }
}

/// Un passage qu'on essaie d'ouvrir ; abandonné quand on le lâche.
pub struct Door {
    direct: Arc<Direct>,
    token: Token,
    found: mpsc::UnboundedReceiver<SocketAddr>,
    letter: tokio::task::JoinHandle<()>,
}

impl Door {
    /// Prochaine adresse d'où l'ami nous a atteints.
    pub async fn found(&mut self) -> SocketAddr {
        match self.found.recv().await {
            Some(a) => a,
            None => std::future::pending().await,
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.letter.abort();
        lock(&self.direct.wire.passages).remove(&self.token);
    }
}

static CURRENT: RwLock<Option<Arc<Direct>>> = RwLock::new(None);

/// Le salon de cette application, s'il est ouvert.
pub fn current() -> Option<Arc<Direct>> {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_current(direct: Option<Arc<Direct>>) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = direct;
}

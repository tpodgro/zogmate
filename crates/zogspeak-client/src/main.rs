//! Client vocal ZOGSPEAK (interface en ligne de commande).

mod audio;
mod jitter;
mod net;
mod opus;

use anyhow::{Context, Result, bail};
use audio::{AudioOptions, Controls, TransmitMode};
use clap::Parser;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::io::AsyncBufReadExt;
use tokio::sync::mpsc;
use zogspeak_proto::{
    ChannelId, ChannelInfo, ChatTarget, ClientId, ClientInfo, ClientMsg, PROTOCOL_VERSION,
    ServerMsg, read_msg, write_msg,
};

#[derive(Parser, Debug)]
#[command(name = "zogspeak", version, about = "Client vocal ZOGSPEAK")]
struct Args {
    /// Adresse du serveur : hôte, hôte:port, IP ou IP:port (port par défaut 9987).
    server: Option<String>,
    /// Pseudo.
    #[arg(short, long, default_value = "Zoggeur")]
    nick: String,
    /// Mot de passe du serveur.
    #[arg(short, long)]
    password: Option<String>,
    /// Canal à rejoindre après la connexion (nom ou numéro).
    #[arg(short, long)]
    channel: Option<String>,
    /// Mode d'émission.
    #[arg(short, long, value_enum, default_value_t = TransmitMode::Vad)]
    mode: TransmitMode,
    /// Seuil de détection de voix en dBFS (plus bas = plus sensible).
    #[arg(long, default_value_t = -45, allow_hyphen_values = true)]
    vad_db: i32,
    /// Débit Opus en bit/s (TeamSpeak « Opus Voice » ≈ 40-50 kbit/s).
    #[arg(long, default_value_t = 48_000)]
    bitrate: i32,
    /// Volume de sortie (1.0 = normal).
    #[arg(long, default_value_t = 1.0)]
    volume: f32,
    /// Désactive la suppression de bruit RNNoise.
    #[arg(long)]
    no_denoise: bool,
    /// Micro à utiliser (partie du nom, voir --list-devices).
    #[arg(long)]
    input_device: Option<String>,
    /// Sortie audio à utiliser.
    #[arg(long)]
    output_device: Option<String>,
    /// Liste les périphériques audio puis quitte.
    #[arg(long)]
    list_devices: bool,
    /// Envoie un bip de test au lieu du micro (pas besoin de carte son).
    #[arg(long)]
    test_tone: bool,
    /// N'ouvre pas de sortie audio (les voix reçues sont décodées puis jetées).
    #[arg(long)]
    no_playback: bool,
    /// Quitte après N secondes en affichant les statistiques (tests).
    #[arg(long)]
    duration: Option<u64>,
}

struct View {
    me: ClientId,
    channels: BTreeMap<ChannelId, ChannelInfo>,
    clients: HashMap<ClientId, ClientInfo>,
}

impl View {
    fn nick(&self, id: ClientId) -> String {
        self.clients
            .get(&id)
            .map(|c| c.nickname.clone())
            .unwrap_or_else(|| format!("#{id}"))
    }
    fn channel_name(&self, id: ChannelId) -> String {
        self.channels
            .get(&id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("#{id}"))
    }
    fn my_channel(&self) -> ChannelId {
        self.clients.get(&self.me).map(|c| c.channel).unwrap_or(0)
    }
    fn find_channel(&self, q: &str) -> Option<ChannelId> {
        if let Ok(id) = q.parse::<ChannelId>()
            && self.channels.contains_key(&id)
        {
            return Some(id);
        }
        let q = q.to_lowercase();
        self.channels
            .values()
            .find(|c| c.name.to_lowercase() == q)
            .or_else(|| {
                self.channels
                    .values()
                    .find(|c| c.name.to_lowercase().contains(&q))
            })
            .map(|c| c.id)
    }
    fn find_client(&self, q: &str) -> Option<ClientId> {
        let q = q.to_lowercase();
        self.clients
            .values()
            .find(|c| c.nickname.to_lowercase() == q)
            .map(|c| c.id)
    }

    fn print_tree(&self, controls: &Controls) {
        let speaking = controls
            .speaking
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let me_talking = controls.transmitting.load(Ordering::Relaxed);
        fn walk(
            v: &View,
            parent: Option<ChannelId>,
            depth: usize,
            speaking: &std::collections::HashSet<ClientId>,
            me_talking: bool,
        ) {
            for ch in v.channels.values().filter(|c| c.parent == parent) {
                let mut flags = String::new();
                if ch.has_password {
                    flags.push_str(" [mdp]");
                }
                if let Some(m) = ch.max_clients {
                    flags.push_str(&format!(" [max {m}]"));
                }
                println!("{}# {} ({}){}", "  ".repeat(depth), ch.name, ch.id, flags);
                let mut members: Vec<_> =
                    v.clients.values().filter(|c| c.channel == ch.id).collect();
                members.sort_by_key(|a| a.nickname.to_lowercase());
                for c in members {
                    let talking = if c.id == v.me {
                        me_talking
                    } else {
                        speaking.contains(&c.id)
                    };
                    let mut st = String::new();
                    if talking {
                        st.push_str(" <parle>");
                    }
                    if c.deafened {
                        st.push_str(" (sourd)");
                    } else if c.muted {
                        st.push_str(" (muet)");
                    }
                    if c.id == v.me {
                        st.push_str(" (vous)");
                    }
                    println!("{}  - {}{}", "  ".repeat(depth), c.nickname, st);
                }
                walk(v, Some(ch.id), depth + 1, speaking, me_talking);
            }
        }
        walk(self, None, 0, &speaking, me_talking);
    }
}

const HELP: &str = "\
Commandes :
  /list                 arborescence des canaux et utilisateurs
  /join <canal> [mdp]   rejoindre un canal (nom ou numéro)
  /create <nom> [mdp]   créer un canal temporaire et y entrer
  /mute  /deaf          couper le micro / couper le son
  /talk                 (mode toggle) activer/désactiver l'émission
  /mode vad|continuous|toggle
  /vad <dB>             seuil de détection de voix (ex. -45)
  /volume <x>           volume de sortie (1.0 = normal)
  /msg <pseudo> <texte> message privé
  /all <texte>          message à tout le serveur
  /stats                ping et statistiques
  /quit                 quitter
  <texte>               message au canal courant";

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_target(false)
        .init();
    let args = Args::parse();
    if args.list_devices {
        return audio::list_devices();
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run(args))
}

async fn run(args: Args) -> Result<()> {
    let Some(server) = args.server.clone() else {
        bail!("indiquez l'adresse du serveur, ex. : zogspeak 127.0.0.1 --nick Thomas");
    };
    println!("Connexion à {server}…");
    let net::Connected {
        conn,
        endpoint,
        fingerprint,
        first_time,
    } = net::connect(&server).await?;
    if first_time {
        println!("Nouveau serveur, empreinte enregistrée : {fingerprint}");
    }

    let (mut send, mut recv) = conn.open_bi().await?;
    write_msg(
        &mut send,
        &ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            nickname: args.nick.clone(),
            server_password: args.password.clone(),
            client_name: format!("zogspeak-cli {}", env!("CARGO_PKG_VERSION")),
        },
    )
    .await?;
    let welcome = tokio::time::timeout(Duration::from_secs(10), read_msg::<ServerMsg>(&mut recv))
        .await
        .context("le serveur ne répond pas")??
        .context("connexion fermée par le serveur")?;
    let mut view = match welcome {
        ServerMsg::Welcome {
            protocol,
            your_id,
            server_name,
            motd,
            channels,
            clients,
        } => {
            if protocol != PROTOCOL_VERSION {
                bail!("version de protocole incompatible");
            }
            println!("Connecté à « {server_name} » — {motd}");
            View {
                me: your_id,
                channels: channels.into_iter().map(|c| (c.id, c)).collect(),
                clients: clients.into_iter().map(|c| (c.id, c)).collect(),
            }
        }
        ServerMsg::Rejected { reason } => bail!("connexion refusée : {reason}"),
        other => bail!("réponse inattendue : {other:?}"),
    };

    let controls = Controls::new(args.mode, args.vad_db, args.volume);
    let audio = audio::start(
        AudioOptions {
            input_device: args.input_device.clone(),
            output_device: args.output_device.clone(),
            test_tone: args.test_tone,
            null_output: args.no_playback,
            denoise: !args.no_denoise,
            bitrate: args.bitrate.clamp(6_000, 510_000),
        },
        controls.clone(),
        conn.clone(),
    )?;

    // Réception de la voix.
    let rx = audio.receiver();
    let voice_conn = conn.clone();
    tokio::spawn(async move {
        while let Ok(d) = voice_conn.read_datagram().await {
            rx.on_datagram(&d);
        }
    });

    // Lecture du flux de contrôle dans une tâche dédiée (read_msg n'est pas
    // annulable proprement dans un select!).
    let (srv_tx, mut srv_rx) = mpsc::channel::<Result<Option<ServerMsg>>>(64);
    tokio::spawn(async move {
        loop {
            let r = read_msg::<ServerMsg>(&mut recv).await;
            let stop = !matches!(r, Ok(Some(_)));
            if srv_tx.send(r).await.is_err() || stop {
                break;
            }
        }
    });

    // Lecture du clavier.
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<String>(16);
    tokio::spawn(async move {
        let mut lines = tokio::io::BufReader::new(tokio::io::stdin()).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            if cmd_tx.send(l).await.is_err() {
                break;
            }
        }
    });

    if let Some(ch) = &args.channel {
        match view.find_channel(ch) {
            Some(id) => {
                write_msg(
                    &mut send,
                    &ClientMsg::JoinChannel {
                        channel: id,
                        password: None,
                    },
                )
                .await?
            }
            None => println!("Canal « {ch} » introuvable."),
        }
    }
    println!(
        "Vous êtes dans « {} ». Tapez /help pour l'aide.",
        view.channel_name(view.my_channel())
    );

    let deadline = args
        .duration
        .map(|s| tokio::time::Instant::now() + Duration::from_secs(s));
    let sleep_until = async {
        match deadline {
            Some(d) => tokio::time::sleep_until(d).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(sleep_until);

    loop {
        tokio::select! {
            msg = srv_rx.recv() => match msg {
                Some(Ok(Some(m))) => handle_server_msg(&mut view, m),
                Some(Ok(None)) | None => { println!("Le serveur a fermé la connexion."); break; }
                Some(Err(e)) => { println!("Connexion perdue : {e:#}"); break; }
            },
            Some(line) = cmd_rx.recv() => {
                match handle_command(&line, &view, &controls, &conn) {
                    Action::None => {}
                    Action::Send(m) => write_msg(&mut send, &m).await?,
                    Action::Quit => break,
                }
            }
            _ = &mut sleep_until => {
                print_stats(&conn, &controls);
                break;
            }
        }
    }

    drop(audio);
    let _ = send.finish();
    conn.close(0u32.into(), b"bye");
    endpoint.wait_idle().await;
    Ok(())
}

fn print_stats(conn: &quinn::Connection, c: &Controls) {
    println!(
        "Ping {} ms | envoyés {} | reçus {} | trames perdues {} | chemin perdu {} paquets",
        conn.rtt().as_millis(),
        c.tx_packets.load(Ordering::Relaxed),
        c.rx_packets.load(Ordering::Relaxed),
        c.lost_frames.load(Ordering::Relaxed),
        conn.stats().path.lost_packets,
    );
}

fn handle_server_msg(v: &mut View, msg: ServerMsg) {
    match msg {
        ServerMsg::ChannelCreated(c) => {
            println!("+ canal « {} » créé", c.name);
            v.channels.insert(c.id, c);
        }
        ServerMsg::ChannelDeleted { id } => {
            if let Some(c) = v.channels.remove(&id) {
                println!("- canal « {} » supprimé", c.name);
            }
        }
        ServerMsg::ClientJoined(c) => {
            println!("→ {} s'est connecté", c.nickname);
            v.clients.insert(c.id, c);
        }
        ServerMsg::ClientLeft { id, reason } => {
            if let Some(c) = v.clients.remove(&id) {
                println!("← {} est parti ({reason})", c.nickname);
            }
        }
        ServerMsg::ClientMoved { id, channel } => {
            let mine = v.my_channel();
            let name = v.channel_name(channel);
            if let Some(c) = v.clients.get_mut(&id) {
                let old = c.channel;
                c.channel = channel;
                if id == v.me {
                    println!("Vous êtes maintenant dans « {name} »");
                } else if channel == mine {
                    println!("→ {} a rejoint votre canal", c.nickname);
                } else if old == mine {
                    println!("← {} a quitté votre canal pour « {name} »", c.nickname);
                }
            }
        }
        ServerMsg::ClientState {
            id,
            muted,
            deafened,
        } => {
            if let Some(c) = v.clients.get_mut(&id) {
                c.muted = muted;
                c.deafened = deafened;
            }
        }
        ServerMsg::Chat { from, target, text } => {
            let who = v.nick(from);
            match target {
                ChatTarget::Server => println!("[serveur] {who} : {text}"),
                ChatTarget::Channel => println!("[canal] {who} : {text}"),
                ChatTarget::Client(to) => {
                    if from == v.me {
                        println!("[privé → {}] {text}", v.nick(to));
                    } else {
                        println!("[privé] {who} : {text}");
                    }
                }
            }
        }
        ServerMsg::Error { message } => println!("! {message}"),
        ServerMsg::Pong { .. } | ServerMsg::Welcome { .. } => {}
        ServerMsg::Rejected { reason } => println!("! refusé : {reason}"),
    }
}

enum Action {
    None,
    Send(ClientMsg),
    Quit,
}

fn handle_command(line: &str, v: &View, c: &Controls, conn: &quinn::Connection) -> Action {
    let line = line.trim();
    if line.is_empty() {
        return Action::None;
    }
    if !line.starts_with('/') {
        return Action::Send(ClientMsg::Chat {
            target: ChatTarget::Channel,
            text: line.into(),
        });
    }
    let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    let state = |c: &Controls| ClientMsg::SetState {
        muted: c.muted.load(Ordering::Relaxed),
        deafened: c.deafened.load(Ordering::Relaxed),
    };
    match cmd {
        "/help" | "/h" | "/?" => println!("{HELP}"),
        "/list" | "/l" => v.print_tree(c),
        "/join" | "/j" => {
            let (name, pw) = split_last_password(rest, v);
            match v.find_channel(&name) {
                Some(id) => {
                    return Action::Send(ClientMsg::JoinChannel {
                        channel: id,
                        password: pw,
                    });
                }
                None => println!("Canal « {name} » introuvable."),
            }
        }
        "/create" => {
            let mut parts = rest.splitn(2, ' ');
            let name = parts.next().unwrap_or("").to_string();
            let pw = parts
                .next()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if name.is_empty() {
                println!("Usage : /create <nom> [mot de passe]");
            } else {
                return Action::Send(ClientMsg::CreateChannel {
                    name,
                    parent: None,
                    password: pw,
                });
            }
        }
        "/mute" | "/m" => {
            let now = !c.muted.load(Ordering::Relaxed);
            c.muted.store(now, Ordering::Relaxed);
            if !now {
                c.deafened.store(false, Ordering::Relaxed);
            }
            println!("Micro {}", if now { "coupé" } else { "activé" });
            return Action::Send(state(c));
        }
        "/deaf" | "/d" => {
            let now = !c.deafened.load(Ordering::Relaxed);
            c.deafened.store(now, Ordering::Relaxed);
            c.muted.store(now, Ordering::Relaxed);
            println!(
                "Son {}",
                if now {
                    "coupé (et micro coupé)"
                } else {
                    "activé"
                }
            );
            return Action::Send(state(c));
        }
        "/talk" | "/t" => {
            let now = !c.talk_toggle.load(Ordering::Relaxed);
            c.talk_toggle.store(now, Ordering::Relaxed);
            if c.mode() != TransmitMode::Toggle {
                c.set_mode(TransmitMode::Toggle);
                println!("Mode toggle activé.");
            }
            println!("Émission {}", if now { "ACTIVÉE" } else { "désactivée" });
        }
        "/mode" => match rest {
            "vad" => c.set_mode(TransmitMode::Vad),
            "continuous" | "continu" => c.set_mode(TransmitMode::Continuous),
            "toggle" => c.set_mode(TransmitMode::Toggle),
            _ => println!(
                "Usage : /mode vad|continuous|toggle (actuel : {:?})",
                c.mode()
            ),
        },
        "/vad" => match rest.parse::<i32>() {
            Ok(db) => {
                c.vad_db.store(db.clamp(-90, 0), Ordering::Relaxed);
                println!("Seuil VAD : {} dBFS", db.clamp(-90, 0));
            }
            Err(_) => println!("Seuil actuel : {} dBFS", c.vad_db.load(Ordering::Relaxed)),
        },
        "/volume" | "/vol" => match rest.parse::<f32>() {
            Ok(x) => {
                c.set_volume(x);
                println!("Volume : {:.2}", c.volume());
            }
            Err(_) => println!("Volume actuel : {:.2}", c.volume()),
        },
        "/msg" | "/w" => {
            let Some((who, text)) = rest.split_once(' ') else {
                println!("Usage : /msg <pseudo> <texte>");
                return Action::None;
            };
            match v.find_client(who) {
                Some(id) => {
                    return Action::Send(ClientMsg::Chat {
                        target: ChatTarget::Client(id),
                        text: text.into(),
                    });
                }
                None => println!("Utilisateur « {who} » introuvable."),
            }
        }
        "/all" => {
            if !rest.is_empty() {
                return Action::Send(ClientMsg::Chat {
                    target: ChatTarget::Server,
                    text: rest.into(),
                });
            }
        }
        "/stats" => print_stats(conn, c),
        "/quit" | "/q" | "/exit" => return Action::Quit,
        _ => println!("Commande inconnue. Tapez /help."),
    }
    Action::None
}

/// `/join Mon Canal motdepasse` : si le texte entier n'est pas un canal connu,
/// le dernier mot est pris comme mot de passe.
fn split_last_password(rest: &str, v: &View) -> (String, Option<String>) {
    if v.find_channel(rest).is_some() {
        return (rest.to_string(), None);
    }
    match rest.rsplit_once(' ') {
        Some((name, pw)) => (name.to_string(), Some(pw.to_string())),
        None => (rest.to_string(), None),
    }
}

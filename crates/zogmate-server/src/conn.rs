//! Gestion d'une connexion client : poignée de main, flux de contrôle,
//! flux secondaires (fichiers, partage d'écran), datagrammes voix.

use crate::door::Pending;
use crate::link::Link;
use crate::state::{CLIENT_QUEUE, Server};
use crate::{store, tls};
use anyhow::{Context, Result};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use zogmate_proto::{
    ClientId, ClientMsg, FileInfo, MAX_CLIENT_FRAME, MAX_HELLO_FRAME, MIN_PROTOCOL_VERSION, Marks,
    PROTOCOL_VERSION, Reach, ServerMsg, StreamRequest, StreamResponse, read_msg_limit,
    read_screen_frame_raw, sanitize_filename, write_msg,
};

/// `pending` : sa place à la porte, rendue une fois la personne entrée ou refusée.
pub async fn handle_connection(
    server: Arc<Server>,
    incoming: quinn::Incoming,
    pending: Pending,
) -> Result<()> {
    let conn = tokio::time::timeout(Duration::from_secs(10), incoming)
        .await
        .context("délai de connexion dépassé")??;
    let remote = conn.remote_address();
    let identity = tls::peer_identity(&conn).context("client sans identité")?;

    // Le client doit ouvrir le flux de contrôle et dire bonjour rapidement.
    let (mut send, mut recv) = tokio::time::timeout(Duration::from_secs(10), conn.accept_bi())
        .await
        .context("délai de poignée de main dépassé")??;
    let hello: ClientMsg = tokio::time::timeout(
        Duration::from_secs(10),
        read_msg_limit(&mut recv, MAX_HELLO_FRAME),
    )
    .await
    .context("délai de Hello dépassé")??
    .context("flux fermé avant Hello")?;

    // Appel direct : un ami fait sonner ce salon privé, sans y entrer.
    if let ClientMsg::Ring { nickname, ticket } = &hello {
        // Une demande d'ami peut venir de quelqu'un qui n'est pas encore admis :
        // elle ne fait pas sonner, elle attend une réponse dans la liste d'amis.
        let result = if server.admits(&identity) || ticket.starts_with(zogmate_proto::FRIEND_TICKET)
        {
            server.ring(identity, nickname, ticket, Some(remote))
        } else {
            Err("cette personne n'accepte que les appels de ses amis".to_string())
        };
        let answer = match result {
            Ok(()) => ServerMsg::Notice {
                message: "appel signalé".into(),
            },
            Err(reason) => ServerMsg::Rejected { reason },
        };
        write_msg(&mut send, &answer).await?;
        let _ = send.finish();
        let _ = tokio::time::timeout(Duration::from_secs(2), conn.closed()).await;
        return Ok(());
    }

    if let ClientMsg::Glance { password } = hello {
        return look(&server, &conn, &identity, pending, password, send, recv).await;
    }

    if let ClientMsg::Manage {
        protocol,
        nickname,
        password,
    } = hello
    {
        let opened = match check_password(&server, remote.ip(), password.as_deref()).await {
            Ok(()) => {
                let (tx, rx) = mpsc::channel::<ServerMsg>(CLIENT_QUEUE);
                let link = Link::Quic(conn.clone());
                let desk = server.open_desk(&nickname, identity, link, tx, protocol);
                desk.map(|(id, greetings)| (id, greetings, rx))
            }
            Err(reason) => Err(reason),
        };
        drop(pending);
        return match opened {
            Ok((id, greetings, rx)) => desk(server, conn, id, greetings, rx, send, recv).await,
            Err(reason) => refuse(&conn, send, reason).await,
        };
    }

    let ClientMsg::Hello {
        protocol,
        nickname,
        server_password,
        client_name,
    } = hello
    else {
        anyhow::bail!("premier message inattendu");
    };

    let rejection = if !server.admits(&identity) {
        Some("cette personne n'accepte que les appels de ses amis".to_string())
    } else if !(MIN_PROTOCOL_VERSION..=PROTOCOL_VERSION).contains(&protocol) {
        Some(if protocol < MIN_PROTOCOL_VERSION {
            "ton client Zogmate est trop ancien : mets-le à jour".to_string()
        } else {
            "ce serveur est trop ancien pour ton client".to_string()
        })
    } else {
        let given = server_password.as_deref();
        check_password(&server, remote.ip(), given).await.err()
    };

    let (tx, mut rx) = mpsc::channel::<ServerMsg>(CLIENT_QUEUE);
    let registered = match rejection {
        Some(r) => Err(r),
        None => server.register(&nickname, identity, Link::Quic(conn.clone()), tx, protocol),
    };
    drop(pending);
    let (id, greetings) = match registered {
        Ok(v) => v,
        Err(reason) => return refuse(&conn, send, reason).await,
    };
    let client_name: String = client_name
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    tracing::info!(%remote, id, nick = %server.nickname(id), client = %client_name, "connexion");
    for g in &greetings {
        write_msg(&mut send, g).await?;
    }

    // Tâche d'écriture : vide la file de messages vers le client.
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write_msg(&mut send, &msg).await.is_err() {
                break;
            }
        }
    });

    // Tâche voix : relaie les datagrammes reçus.
    let voice = {
        let server = server.clone();
        let conn = conn.clone();
        tokio::spawn(async move {
            while let Ok(dgram) = conn.read_datagram().await {
                server.relay_voice(id, &dgram);
            }
        })
    };

    // Flux secondaires : fichiers et partage d'écran.
    let streams = {
        let server = server.clone();
        let conn = conn.clone();
        tokio::spawn(async move {
            while let Ok((send, recv)) = conn.accept_bi().await {
                let server = server.clone();
                tokio::spawn(async move {
                    if let Err(e) = handle_stream(server, id, send, recv).await {
                        tracing::debug!(id, "flux secondaire : {e:#}");
                    }
                });
            }
        })
    };

    let result = control_loop(&server, id, &mut recv).await;
    // Fermeture volontaire par le client = déconnexion normale.
    let closed_by_client = matches!(
        conn.close_reason(),
        Some(quinn::ConnectionError::ApplicationClosed(_))
    );
    let reason = match result {
        Ok(()) => "déconnexion",
        Err(_) if closed_by_client => "déconnexion",
        Err(e) => {
            tracing::debug!(id, "fin du contrôle : {e:#}");
            "connexion perdue"
        }
    };

    tracing::info!(%remote, id, "{reason}");
    server.unregister(id, reason);
    voice.abort();
    writer.abort();
    streams.abort();
    conn.close(0u32.into(), b"bye");
    Ok(())
}

async fn refuse(
    conn: &quinn::Connection,
    mut send: quinn::SendStream,
    reason: String,
) -> Result<()> {
    write_msg(&mut send, &ServerMsg::Rejected { reason }).await?;
    let _ = send.finish();
    // Laisse le temps au message d'arriver avant de fermer.
    let _ = tokio::time::timeout(Duration::from_secs(2), conn.closed()).await;
    Ok(())
}

/// Un rôle retiré ou un bannissement ferme le bureau au plus après ce temps.
const DESK_CHECK: Duration = Duration::from_secs(3);

/// Quelqu'un règle le serveur sans y être (voir `state/desk.rs`).
async fn desk(
    server: Arc<Server>,
    conn: quinn::Connection,
    id: ClientId,
    greetings: Vec<ServerMsg>,
    mut rx: mpsc::Receiver<ServerMsg>,
    mut send: quinn::SendStream,
    mut recv: quinn::RecvStream,
) -> Result<()> {
    /// Rend sa place quoi qu'il arrive.
    struct Open(Arc<Server>, ClientId);
    impl Drop for Open {
        fn drop(&mut self) {
            self.0.close_desk(self.1);
        }
    }
    let open = Open(server.clone(), id);
    for g in &greetings {
        write_msg(&mut send, g).await?;
    }
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write_msg(&mut send, &msg).await.is_err() {
                break;
            }
        }
    });
    // Une image ou une bannière à déposer, ou à montrer.
    let streams = {
        let (server, conn) = (server.clone(), conn.clone());
        tokio::spawn(async move {
            while let Ok((send, recv)) = conn.accept_bi().await {
                let server = server.clone();
                tokio::spawn(async move {
                    if let Err(e) = handle_stream(server, id, send, recv).await {
                        tracing::debug!(id, "flux secondaire : {e:#}");
                    }
                });
            }
        })
    };
    let orders = async {
        while let Some(msg) = read_msg_limit::<ClientMsg>(&mut recv, MAX_CLIENT_FRAME).await? {
            server.check_desk(id).map_err(anyhow::Error::msg)?;
            let done = if crate::state::desk::allowed(&msg) {
                dispatch(&server, id, msg)
            } else {
                Err("entre sur le serveur pour faire ça".to_string())
            };
            if let Err(message) = done {
                server.reply(id, ServerMsg::Error { message });
            }
        }
        anyhow::Ok(())
    };
    let dismissed = async {
        loop {
            tokio::time::sleep(DESK_CHECK).await;
            if let Err(reason) = server.check_desk(id) {
                return reason;
            }
        }
    };
    let bye = tokio::select! {
        done = orders => done.err().map(|e| e.to_string()),
        reason = dismissed => Some(reason),
    };
    drop(open);
    // Le code d'une expulsion : revenir aussitôt ne changerait rien. Avant
    // d'arrêter l'écriture, qui finirait le flux sans dire pourquoi.
    conn.close(2u32.into(), bye.unwrap_or_default().as_bytes());
    writer.abort();
    streams.abort();
    Ok(())
}

/// Le mot de passe du serveur, sans laisser le deviner.
async fn check_password(
    server: &Server,
    ip: std::net::IpAddr,
    given: Option<&str>,
) -> Result<(), String> {
    // Trop d'essais ratés récents depuis cette adresse.
    server.password_gate(ip)?;
    let ok = server.password_ok(given);
    server.note_password(ip, ok);
    if !ok {
        // Ralentit les essais de mots de passe.
        tokio::time::sleep(Duration::from_millis(800)).await;
        return Err("mot de passe incorrect".into());
    }
    Ok(())
}

/// Sans nouvelle demande pendant ce temps, celui qui regardait est parti.
const LOOK_IDLE: Duration = Duration::from_secs(30);
/// Au plus une réponse par seconde à la même personne.
const LOOK_PACE: Duration = Duration::from_secs(1);

/// Quelqu'un regarde les canaux sans entrer : personne ne le voit.
async fn look(
    server: &Server,
    conn: &quinn::Connection,
    identity: &str,
    pending: Pending,
    mut password: Option<String>,
    mut send: quinn::SendStream,
    mut recv: quinn::RecvStream,
) -> Result<()> {
    let ip = conn.remote_address().ip();
    let seat = server.glance_seat(ip);
    let link = Link::Quic(conn.clone());
    let mut pending = Some(pending);
    loop {
        let answer = match &seat {
            None => Err("trop de connexions depuis cette adresse".to_string()),
            Some(_) => check_password(server, ip, password.as_deref())
                .await
                .and_then(|()| server.glance(identity, &link)),
        };
        pending.take();
        match answer {
            Ok(seen) => write_msg(&mut send, &ServerMsg::Glance(Box::new(seen))).await?,
            Err(reason) => return refuse(conn, send, reason).await,
        }
        tokio::time::sleep(LOOK_PACE).await;
        let next = read_msg_limit(&mut recv, MAX_HELLO_FRAME);
        match tokio::time::timeout(LOOK_IDLE, next).await {
            Ok(Ok(Some(ClientMsg::Glance { password: given }))) => password = given,
            _ => return Ok(()),
        }
    }
}

async fn control_loop(server: &Server, id: ClientId, recv: &mut quinn::RecvStream) -> Result<()> {
    while let Some(msg) = read_msg_limit::<ClientMsg>(recv, MAX_CLIENT_FRAME).await? {
        let result = dispatch(server, id, msg);
        if let Err(message) = result {
            server.reply(id, ServerMsg::Error { message });
        }
    }
    Ok(())
}

/// Exécute une commande de contrôle (commune aux clients natifs et web).
pub fn dispatch(server: &Server, id: ClientId, mut msg: ClientMsg) -> Result<(), String> {
    // Anti-flood général, invisible en usage normal.
    server.allow_action(id)?;
    // Ce que l'application envoie d'elle-même n'est pas une activité.
    if !matches!(
        msg,
        ClientMsg::Ping { .. }
            | ClientMsg::GetPresence { .. }
            | ClientMsg::SetPrefs { .. }
            | ClientMsg::LimitPokes(_)
            | ClientMsg::FindMessage { .. }
            | ClientMsg::SetProfile { .. }
            | ClientMsg::CanH264(_)
            | ClientMsg::KeepPrivate { .. }
            | ClientMsg::ListBots
    ) {
        server.touch(id);
    }
    // Un canal privé et ceux qui y sont n'existent pas pour les autres.
    server.veil_request(id, &mut msg)?;
    match msg {
        ClientMsg::Hello { .. } | ClientMsg::Glance { .. } | ClientMsg::Manage { .. } => {
            Err("déjà connecté".to_string())
        }
        ClientMsg::JoinChannel { channel, password } => {
            server.join_channel(id, channel, password.as_deref())
        }
        ClientMsg::CreateChannel {
            name,
            parent,
            password,
            permanent,
        } => server.create_channel(id, &name, parent, password, permanent),
        ClientMsg::DeleteChannel { channel } => server.delete_channel(id, channel),
        ClientMsg::EditChannel {
            channel,
            name,
            topic,
            password,
            keep_password,
            max_clients,
        } => server.edit_channel(
            id,
            channel,
            &name,
            &topic,
            password,
            keep_password,
            max_clients,
        ),
        ClientMsg::MoveChannel {
            channel,
            parent,
            before,
        } => server.move_channel(id, channel, parent, before),
        ClientMsg::SetState { muted, deafened } => {
            server.set_state(id, muted, deafened);
            Ok(())
        }
        ClientMsg::Chat { target, text, file } => {
            server.chat(id, target, &text, file, Marks::default())
        }
        ClientMsg::ChatMarked {
            target,
            text,
            file,
            marks,
        } => server.chat(id, target, &text, file, marks),
        ClientMsg::ChatCard {
            target,
            body,
            marks,
        } => server.chat_card(id, target, body, marks),
        ClientMsg::Vote {
            id: message,
            choices,
        } => server.vote(id, message, &choices),
        ClientMsg::ClosePoll { id: message } => server.close_poll(id, message),
        ClientMsg::Ping { nonce } => {
            server.reply(id, ServerMsg::Pong { nonce });
            Ok(())
        }
        ClientMsg::UsePrivilegeKey { key } => server.use_privilege_key(id, &key),
        ClientMsg::Kick { client, reason } => server.kick(id, client, &reason),
        ClientMsg::Ban {
            client,
            reason,
            minutes,
        } => server.ban(id, client, &reason, minutes.map(|m| u64::from(m) * 60)),
        ClientMsg::BanFor {
            client,
            reason,
            seconds,
        } => server.ban(id, client, &reason, seconds.map(u64::from)),
        ClientMsg::LiftBan(ban) => server.lift_ban(id, &ban),
        ClientMsg::BanFromChannel {
            channel,
            person,
            reason,
            seconds,
        } => server.ban_from_channel(id, channel, person, &reason, seconds),
        ClientMsg::UnbanFromChannel { channel, identity } => {
            server.unban_from_channel(id, channel, &identity)
        }
        ClientMsg::ListChannelBans { channel } => server.list_channel_bans(id, channel),
        ClientMsg::Unban { index } => server.unban(id, index),
        ClientMsg::ListBans => server.list_bans(id),
        ClientMsg::Move { client, channel } => server.move_client(id, client, channel),
        ClientMsg::SetRole { client, role } => server.set_role(id, client, role),
        ClientMsg::ScreenWatch { client, watch } => server.screen_watch(id, client, watch),
        ClientMsg::FriendRequest { client, rendezvous } => {
            server.friend_request(id, client, clip(rendezvous))
        }
        ClientMsg::FriendAnswer {
            client,
            accept,
            rendezvous,
        } => server.friend_answer(id, client, accept, clip(rendezvous)),
        ClientMsg::Poke {
            client,
            message,
            voice,
        } => server.poke(id, client, &message, voice, 0),
        ClientMsg::PokeWith {
            client,
            message,
            voice,
            style,
        } => server.poke(id, client, &message, voice, style),
        ClientMsg::SetPrefs { accept_pokes } => {
            server.set_prefs(id, accept_pokes);
            Ok(())
        }
        ClientMsg::LimitPokes(limit) => {
            server.limit_pokes(id, limit);
            Ok(())
        }
        ClientMsg::SetPokeLimit(limit) => server.set_poke_limit(id, limit),
        ClientMsg::DeleteMessage { id: message } => server.delete_message(id, message),
        ClientMsg::React { id: message, emoji } => server.react(id, message, &emoji),
        ClientMsg::SetWhisper { target } => server.set_whisper(id, target),
        ClientMsg::SetWhisperAway { identity } => server.set_whisper_away(id, identity),
        ClientMsg::SetChannelWhispers { channel, allowed } => {
            server.set_channel_whispers(id, channel, allowed)
        }
        ClientMsg::SetOpenListen { channel, open } => server.set_open_listen(id, channel, open),
        ClientMsg::Listen { channel } => server.listen(id, channel),
        ClientMsg::EditMessage { id: message, text } => server.edit_message(id, message, &text),
        ClientMsg::SetNickname { nickname } => server.set_nickname(id, &nickname),
        ClientMsg::PinMessage {
            id: message,
            pinned,
        } => server.pin_message(id, message, pinned),
        ClientMsg::ReadChannel {
            channel,
            open,
            password,
        } => server.read_channel(id, channel, open, password.as_deref()),
        ClientMsg::CreateTextChannel {
            name,
            parent,
            password,
        } => server.create_text_channel(id, &name, parent, password),
        ClientMsg::CreatePrivateChannel {
            name,
            parent,
            password,
            permanent,
            text_only,
            guests,
        } => {
            server.create_private_channel(id, &name, parent, password, permanent, text_only, guests)
        }
        ClientMsg::HideChannel { channel, hidden } => server.hide_channel(id, channel, hidden),
        ClientMsg::SetChannelExtra {
            channel,
            text_only,
            banner,
        } => server.set_channel_extra(id, channel, text_only, banner),
        ClientMsg::SetServerBanner { banner } => server.set_server_banner(id, banner),
        ClientMsg::FindMessage { id: message } => {
            server.locate_message(id, message);
            Ok(())
        }
        ClientMsg::SetProfile { avatar, about } => server.set_profile(id, avatar, &about),
        ClientMsg::GetPresence { client } => {
            server.presence(id, client);
            Ok(())
        }
        ClientMsg::SetChannelAbout { channel, about } => {
            server.set_channel_about(id, channel, &about)
        }
        ClientMsg::Retired1 | ClientMsg::Retired2 | ClientMsg::Retired3 | ClientMsg::Retired4 => {
            Err("cette fonction n'existe plus".into())
        }
        ClientMsg::SetCustomRoles { roles } => server.set_custom_roles(id, roles),
        ClientMsg::AssignRole { client, role } => server.assign_role(id, client, role),
        ClientMsg::SetChannelRule(rule) => server.set_channel_rule(id, rule),
        ClientMsg::SetChannelSilence(s) => server.set_channel_silence(id, s),
        ClientMsg::SetChannelGuard { channel, guard } => {
            server.set_channel_guard(id, channel, guard)
        }
        ClientMsg::SetEntryPowers(list) => server.set_entry_powers(id, list),
        ClientMsg::SetRoleRights(list) => server.set_role_rights(id, list),
        ClientMsg::SetChannelAccess(a) => server.set_channel_access(id, a),
        ClientMsg::Muzzle { client, on } => server.muzzle(id, client, on),
        ClientMsg::GetStaff => server.send_staff(id),
        ClientMsg::AssignIdentity { identity, role } => server.assign_identity(id, &identity, role),
        ClientMsg::SetRoleIcons(list) => server.set_role_icons(id, list),
        ClientMsg::SetLook { name, badge, mark } => server.set_look(
            id,
            zogmate_proto::Look {
                identity: String::new(),
                name,
                badge,
                mark,
            },
        ),
        ClientMsg::SetTwitch(channel) => server.set_twitch(id, &channel),
        ClientMsg::SetShape(shape) => server.set_shape(id, shape),
        ClientMsg::SetSkin(skin) => server.set_skin(id, skin),
        ClientMsg::SetReceipt { body, signature } => server.set_receipt(id, body, signature),
        ClientMsg::SetPlace { channel, place } => server.set_place(id, channel, place),
        ClientMsg::LockPlace { channel, locked } => server.lock_place(id, channel, locked),
        ClientMsg::SetScreenSize {
            channel,
            size,
            moving,
        } => server.set_screen_size(id, channel, size, moving),
        ClientMsg::KeepPrivate {
            client,
            days,
            forget,
        } => server.keep_private(id, client, days, forget),
        ClientMsg::ShareVoices(on) => server.set_share_voices(id, on),
        ClientMsg::ShareWhispers(on) => {
            server.set_share_whispers(id, on);
            Ok(())
        }
        ClientMsg::SetShareReach { reach, channel } => server.set_share_reach(id, reach, channel),
        ClientMsg::SetAfk { minutes, channel } => server.set_afk(id, minutes, channel),
        ClientMsg::SetIdleKick(minutes) => server.set_idle_kick(id, minutes),
        // `touch` a déjà noté l'activité.
        ClientMsg::Active => Ok(()),
        ClientMsg::GetSettings => server.get_settings(id),
        ClientMsg::SetAlias(name) => server.set_alias(id, name),
        ClientMsg::UpdateSettings(s) => server.update_settings(id, s),
        ClientMsg::Ring { .. } => Err("appel inattendu".to_string()),
        ClientMsg::Allow { identity } => server.allow(id, &identity),
        ClientMsg::Search {
            text,
            channel,
            before,
        } => server.search(id, &text, channel, before),
        ClientMsg::LoadOlder { channel, before } => server.load_older(id, channel, before),
        ClientMsg::Game(act) => server.game(id, act),
        ClientMsg::WatchGame(channel) => server.watch_game(id, channel),
        ClientMsg::Cheer(emoji) => server.cheer(id, emoji),
        ClientMsg::Throw { seat, item } => server.throw(id, seat, item),
        ClientMsg::ListBots => server.list_bots(id),
        ClientMsg::SaveBot {
            identity,
            name,
            reads_all,
        } => server.save_bot(id, identity.as_deref(), &name, reads_all),
        ClientMsg::RenewBot { identity } => server.renew_bot(id, &identity),
        ClientMsg::RemoveBot { identity } => server.remove_bot(id, &identity),
        ClientMsg::CanH264(can) => {
            server.set_h264(id, can);
            Ok(())
        }
    }
}

/// Les clés de rendez-vous sont de courtes chaînes hexadécimales.
fn clip(s: String) -> String {
    s.chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(64)
        .collect()
}

async fn handle_stream(
    server: Arc<Server>,
    id: ClientId,
    mut send: quinn::SendStream,
    mut recv: quinn::RecvStream,
) -> Result<()> {
    let req: StreamRequest = tokio::time::timeout(
        Duration::from_secs(10),
        read_msg_limit(&mut recv, MAX_HELLO_FRAME),
    )
    .await
    .context("délai dépassé")??
    .context("flux vide")?;
    let result = match req {
        StreamRequest::Upload { name, size, mime } => {
            upload(&server, id, &mut send, &mut recv, name, size, mime).await
        }
        StreamRequest::Download { file_id } => download(&server, &mut send, &file_id).await,
        StreamRequest::ScreenShare => return screen_share(server, id, None, send, recv).await,
        StreamRequest::ScreenShareTo { reach, channel } => {
            return screen_share(server, id, Some((reach, channel)), send, recv).await;
        }
    };
    if let Err(message) = result {
        let _ = write_msg(&mut send, &StreamResponse::Error { message }).await;
    }
    let _ = send.finish();
    Ok(())
}

async fn upload(
    server: &Server,
    id: ClientId,
    send: &mut quinn::SendStream,
    recv: &mut quinn::RecvStream,
    name: String,
    size: u64,
    mime: String,
) -> Result<(), String> {
    server.check_upload(id, size)?;
    // Réserve un créneau d'envoi, libéré quoi qu'il arrive à la fin.
    server.begin_upload(id, size)?;
    let result = upload_inner(server, id, send, recv, name, size, mime).await;
    server.end_upload(id, size);
    result
}

async fn upload_inner(
    server: &Server,
    id: ClientId,
    send: &mut quinn::SendStream,
    recv: &mut quinn::RecvStream,
    name: String,
    size: u64,
    mime: String,
) -> Result<(), String> {
    write_msg(send, &StreamResponse::UploadReady)
        .await
        .map_err(|e| e.to_string())?;
    let info = store_upload(server, id, recv, name, size, mime).await?;
    write_msg(send, &StreamResponse::UploadDone(info))
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Temps laissé à un envoi entier : cinq minutes, plus ce qu'il faut à une liaison
/// très lente (8 Ko/s). Un envoi au compte-gouttes ne garde pas sa place.
fn upload_time(size: u64) -> Duration {
    Duration::from_secs(300 + size / 8192)
}

/// Enregistre `size` octets lus sur `recv` comme nouveau fichier du serveur.
/// L'appelant a déjà vérifié les droits (`check_upload`).
pub async fn store_upload<R: tokio::io::AsyncRead + Unpin>(
    server: &Server,
    id: ClientId,
    recv: &mut R,
    name: String,
    size: u64,
    mime: String,
) -> Result<FileInfo, String> {
    let file_id = store::random_hex(16);
    let (path, meta) =
        store::file_paths(&server.files_dir, &file_id).ok_or("identifiant invalide")?;
    let part = path.with_extension("part");
    let io = |e: std::io::Error| format!("erreur d'écriture sur le serveur : {e}");

    let mut file = tokio::fs::File::create(&part).await.map_err(io)?;
    let mut received = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    let reading = async {
        while received < size {
            let want = buf.len().min((size - received) as usize);
            // Un envoi qui n'avance plus pendant une minute est abandonné.
            let read = tokio::time::timeout(Duration::from_secs(60), recv.read(&mut buf[..want]));
            match read.await {
                Err(_) | Ok(Ok(0)) => return Err("envoi interrompu".to_string()),
                Ok(Ok(n)) => {
                    file.write_all(&buf[..n]).await.map_err(io)?;
                    received += n as u64;
                }
                Ok(Err(e)) => return Err(format!("envoi interrompu : {e}")),
            }
        }
        file.flush().await.map_err(io)
    };
    let outcome = tokio::time::timeout(upload_time(size), reading)
        .await
        .unwrap_or_else(|_| Err("envoi trop lent, abandonné".into()));
    drop(file);
    if let Err(e) = outcome {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e);
    }
    let name = sanitize_filename(&name);
    let mime: String = mime
        .chars()
        .filter(|c| c.is_ascii_graphic())
        .take(80)
        .collect();
    // Le type vient de l'extension. Celui annoncé ne sert que sans extension :
    // un programme ne doit pas pouvoir se faire passer pour une image.
    let guessed = zogmate_proto::guess_mime(&name);
    let info = FileInfo {
        id: file_id,
        mime: if !name.contains('.') && !mime.is_empty() {
            mime
        } else {
            guessed.into()
        },
        name,
        size,
    };
    tokio::fs::rename(&part, &path).await.map_err(io)?;
    let json = serde_json::to_vec(&info).map_err(|e| e.to_string())?;
    tokio::fs::write(&meta, json).await.map_err(io)?;
    tracing::info!(id, file = %info.name, size, "fichier reçu");
    Ok(info)
}

async fn download(
    server: &Server,
    send: &mut quinn::SendStream,
    file_id: &str,
) -> Result<(), String> {
    let info = store::read_file_info(&server.files_dir, file_id).ok_or("fichier introuvable")?;
    let (path, _) = store::file_paths(&server.files_dir, file_id).ok_or("fichier introuvable")?;
    let mut file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| "fichier introuvable")?;
    write_msg(send, &StreamResponse::DownloadReady(info))
        .await
        .map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).await.map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        server.pace_file(n).await;
        // Client parti : inutile de signaler une erreur.
        if send.write_all(&buf[..n]).await.is_err() {
            break;
        }
    }
    Ok(())
}

async fn screen_share(
    server: Arc<Server>,
    id: ClientId,
    reach: Option<(Reach, zogmate_proto::ChannelId)>,
    mut send: quinn::SendStream,
    mut recv: quinn::RecvStream,
) -> Result<()> {
    let (ctrl_tx, mut ctrl_rx) = mpsc::channel::<StreamResponse>(16);
    let generation = match server.start_share(id, reach, ctrl_tx) {
        Ok(g) => g,
        Err(message) => {
            write_msg(&mut send, &StreamResponse::Error { message }).await?;
            let _ = send.finish();
            return Ok(());
        }
    };
    write_msg(&mut send, &StreamResponse::ScreenReady).await?;

    // Lecture des images : tâche séparée, annulée quand le partage s'arrête.
    let reader = {
        let server = server.clone();
        tokio::spawn(async move {
            while let Ok(Some((frame, key))) = read_screen_frame_raw(&mut recv).await {
                server.screen_frame(id, generation, frame, key);
            }
            server.stop_share(id, generation);
        })
    };
    server.set_share_reader(id, generation, reader.abort_handle());

    // Demandes d'image clé vers le partageur ; se termine quand le partage
    // est retiré de l'état (le canal de contrôle est alors fermé).
    while let Some(msg) = ctrl_rx.recv().await {
        if write_msg(&mut send, &msg).await.is_err() {
            break;
        }
    }
    server.stop_share(id, generation);
    let _ = send.finish();
    Ok(())
}

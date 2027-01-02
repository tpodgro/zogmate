//! Coup d'œil aux canaux d'un serveur, sans y entrer et sans quitter le sien.

use crate::net;
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::time::Duration;
use tokio::sync::oneshot;
use zogmate_proto::{ClientMsg, Glance, ServerMsg, read_msg, write_msg};

/// Le serveur ne connaît pas encore les coups d'œil.
pub const TOO_OLD: &str = "ce serveur est trop ancien pour montrer ses canaux sans y entrer";

const EVERY: Duration = Duration::from_secs(3);
const PATIENCE: Duration = Duration::from_secs(10);

/// Dit à `tell` ce qu'on voit de `server`, tenu à jour jusqu'à ce que `stop`
/// soit lâché. Le serveur n'est pas retenu comme connu.
pub async fn watch(
    server: &str,
    home: &Path,
    password: Option<String>,
    mut stop: oneshot::Receiver<()>,
    tell: impl FnMut(Glance),
) -> Result<()> {
    let c = tokio::select! {
        _ = &mut stop => return Ok(()),
        c = net::connect(server, home) => c?,
    };
    if c.first_time {
        net::forget_server(home, server);
    }
    let out = tokio::select! {
        _ = &mut stop => Ok(()),
        out = follow(&c.conn, password, tell) => out,
    };
    // Laisse partir l'adieu : sinon le serveur nous garde une place pour rien.
    c.conn.close(0u32.into(), b"");
    let _ = tokio::time::timeout(Duration::from_secs(1), c.endpoint.wait_idle()).await;
    out
}

async fn follow(
    conn: &quinn::Connection,
    password: Option<String>,
    mut tell: impl FnMut(Glance),
) -> Result<()> {
    let (mut send, mut recv) = conn.open_bi().await?;
    let ask = ClientMsg::Glance { password };
    let mut seen = false;
    loop {
        write_msg(&mut send, &ask).await?;
        let answer = tokio::time::timeout(PATIENCE, read_msg::<ServerMsg>(&mut recv))
            .await
            .context("le serveur ne répond pas")?;
        match answer {
            Ok(Some(ServerMsg::Glance(g))) => tell(*g),
            Ok(Some(ServerMsg::Rejected { reason })) => bail!("connexion refusée : {reason}"),
            // Un serveur d'avant ferme à ce message, qu'il ne comprend pas.
            _ if !seen => bail!(TOO_OLD),
            _ => bail!("le serveur ne répond pas"),
        }
        seen = true;
        tokio::time::sleep(EVERY).await;
    }
}

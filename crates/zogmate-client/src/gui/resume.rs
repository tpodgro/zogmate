//! Revenir tout seul là où on était : après une coupure, un serveur qui
//! redémarre, ou l'application qui vient de se mettre à jour.

use super::alerts::Go;
use super::form::Btn;
use super::i18n::{te, tr};
use super::stage::Sharing;
use super::theme::{self, bold};
use super::{App, ChatTab, Dm, Page, ServerView};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zogmate_client::screen::ShareOptions;
use zogmate_client::session::Command;
use zogmate_client::sounds::Sound;
use zogmate_proto::{ChannelId, ClientId};

/// Attente avant chaque essai, en secondes. Le dernier délai se répète.
const DELAYS: [u64; 6] = [1, 2, 4, 8, 15, 30];
/// Une mise à jour de serveur dure rarement plus. Ensuite, on rend la main.
const GIVE_UP: Duration = Duration::from_secs(15 * 60);
/// Une application relancée plus tard que cela démarre normalement.
const FRESH: u64 = 10 * 60;

/// Où l'on était.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Place {
    server: String,
    password: String,
    channel: ChannelId,
    channel_name: String,
    channel_password: Option<String>,
    /// Le micro coupé pour lui-même (voir `Controls::mic_cut`).
    muted: bool,
    deafened: bool,
    /// Quand l'application s'est fermée (secondes Unix).
    at: u64,
}

/// Au-delà, un partage coupé ne repart plus tout seul : on ne s'attend plus à
/// montrer son écran.
const SHARE_AGAIN: Duration = Duration::from_secs(2 * 60);

/// Un partage coupé avec la connexion.
pub struct Interrupted {
    sharing: Sharing,
    at: Instant,
    /// Là où il reprendra : le canal où il était, une fois de retour.
    channel: Option<ChannelId>,
}

pub(super) struct Resume {
    place: Place,
    since: Instant,
    next: Instant,
    tries: usize,
    reason: String,
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

fn file() -> PathBuf {
    zogmate_client::net::config_dir().join("reprise.toml")
}

/// Identifiants de conversations dont l'interlocuteur n'est pas revenu : loin
/// de ceux que le serveur distribue.
const ABSENT: ClientId = 0xF000_0000;

/// Les messages privés suivent les personnes, dont le numéro a changé.
fn follow_people(old: BTreeMap<ClientId, Dm>, v: &ServerView) -> BTreeMap<ClientId, Dm> {
    let mut out = BTreeMap::new();
    for (n, dm) in old.into_values().enumerate() {
        let there = v
            .clients
            .values()
            .find(|c| c.identity == dm.identity && c.id != v.me);
        let id = there.map_or(ABSENT + n as ClientId, |c| c.id);
        out.insert(id, dm);
    }
    out
}

impl App {
    fn place(&self) -> Option<Place> {
        let v = self.view.as_ref()?;
        let channel = v.my_channel();
        Some(Place {
            server: v.address.clone(),
            password: self.form_password.clone(),
            channel,
            channel_name: v.channel_name(channel),
            channel_password: self.channel_passwords.get(&channel).cloned(),
            muted: self.controls.mic_cut(),
            deafened: self.controls.deafened.load(Ordering::Relaxed),
            at: now(),
        })
    }

    /// Connexion coupée sans l'avoir voulu : on garde l'écran tel quel et on
    /// réessaie. Faux s'il n'y a pas lieu de revenir.
    pub(super) fn connection_lost(&mut self, reason: &str) -> bool {
        if let Some(r) = &mut self.resume {
            let delay = DELAYS[r.tries.min(DELAYS.len() - 1)];
            r.tries += 1;
            r.next = Instant::now() + Duration::from_secs(delay);
            if r.since.elapsed() > GIVE_UP {
                return false;
            }
        } else {
            // Un appel direct, ou mon propre serveur que je viens d'arrêter.
            let Some(place) = self.place() else {
                return false;
            };
            if self.in_call() || self.hosted_at(&place.server).is_some() {
                return false;
            }
            self.controls.play_apart(Sound::Lost);
            self.resume = Some(Resume {
                place,
                since: Instant::now(),
                // Tout le monde ne revient pas à la même milliseconde.
                next: Instant::now() + Duration::from_millis(900 + u64::from(jitter())),
                tries: 1,
                reason: reason.to_string(),
            });
        }
        self.hang_up();
        true
    }

    /// Ferme la connexion sans toucher à ce qui est affiché.
    fn hang_up(&mut self) {
        self.keys.attach(None);
        self.session = None;
        self.connecting = false;
        self.overlay.forget();
        self.controls.live.store(false, Ordering::Relaxed);
        if let Ok(mut s) = self.controls.speaking.lock() {
            s.clear();
        }
        self.note_interrupted();
        self.stage.unshare();
        self.textures.clear();
        self.transfers.clear();
        self.downloads.clear();
        if let Some(v) = &mut self.view {
            let watched = v.watching.drain().filter_map(|id| v.clients.get(&id));
            let missed = watched.map(|c| (c.identity.clone(), Instant::now()));
            self.stage.missed.extend(missed);
            v.sharing = false;
        }
    }

    /// Mon partage vient de couper avec la connexion : on le retient.
    pub(super) fn note_interrupted(&mut self) {
        if let Some(sharing) = self.stage.sharing.take() {
            self.stage.interrupted = Some(Interrupted {
                sharing,
                at: Instant::now(),
                channel: None,
            });
        }
    }

    /// À chaque image, une fois reconnecté : relance mon partage, et ceux que
    /// je regardais dès qu'ils reviennent.
    pub(super) fn share_again_tick(&mut self) {
        let interrupted = &mut self.stage.interrupted;
        if interrupted
            .as_ref()
            .is_some_and(|i| i.at.elapsed() > SHARE_AGAIN)
        {
            *interrupted = None;
        }
        self.stage
            .missed
            .retain(|(_, at)| at.elapsed() < SHARE_AGAIN);
        if self.resume.is_some() || self.session.is_none() {
            return;
        }
        let Some(v) = &mut self.view else { return };
        let back: Vec<ClientId> = v
            .clients
            .values()
            .filter(|c| c.sharing && c.id != v.me && v.may_watch(c))
            .filter(|c| self.stage.missed.iter().any(|(who, _)| *who == c.identity))
            .map(|c| c.id)
            .collect();
        let mut watch = Vec::new();
        for id in back {
            let who = &v.clients[&id].identity;
            self.stage.missed.retain(|(w, _)| w != who);
            if v.watching.insert(id) {
                watch.push(id);
            }
        }
        let here = Some(v.my_channel());
        let already = v.sharing;
        for id in watch {
            self.cmd(Command::Watch(id));
        }
        if already {
            self.stage.interrupted = None;
        }
        if let Some(i) = self.stage.interrupted.take_if(|i| i.channel == here) {
            let reach = self.reach_here(i.sharing.reach);
            self.cmd(Command::StartShare(self.settings.saving().share(
                ShareOptions {
                    source: i.sharing.source,
                    audio: i.sharing.sound,
                    all_sound: i.sharing.all_sound,
                    max_height: self.settings.share_height,
                    stretch: self.settings.share_stretched,
                    fps: self.settings.share_fps,
                    quality: 70,
                    camera: i.sharing.camera,
                    reach,
                },
            )));
            self.stage.sharing = Some(i.sharing);
            self.toast(tr("Ton partage d'écran a repris."), false);
        }
    }

    /// À chaque image : relance la connexion quand c'est l'heure.
    pub(super) fn resume_tick(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.resume else { return };
        if self.session.is_some() {
            return;
        }
        let wait = r.next.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait.min(Duration::from_secs(1)));
            return;
        }
        self.form_server = r.place.server.clone();
        self.form_password = r.place.password.clone();
        self.open_session(ctx);
        // Serveur hébergé ici et arrêté : rien à attendre.
        if self.session.is_none() {
            self.leave_server();
        }
    }

    pub(super) fn ui_resume_banner(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.resume else { return };
        let (mut again, mut leave) = (false, false);
        let trying = self.session.is_some();
        let place = &r.place.channel_name;
        let hint = if r.reason.is_empty() {
            tf!("Tu reviendras dans « {} ».", place)
        } else {
            tf!("Tu reviendras dans « {} » ({}).", place, te(&r.reason))
        };
        egui::TopBottomPanel::top("resume_banner")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::page())
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::danger_soft())
                    .corner_radius(16)
                    .inner_margin(egui::Margin::symmetric(16, 6))
                    .show(ui, |ui| {
                        let size = egui::vec2(ui.available_width(), 40.0);
                        let line = egui::Layout::left_to_right(egui::Align::Center);
                        ui.allocate_ui_with_layout(size, line, |ui| {
                            ui.spinner();
                            ui.label(bold(tr("Connexion perdue. On te reconnecte…"), 15.0))
                                .on_hover_text(&hint);
                            let side = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(side, |ui| {
                                let b = Btn::plain(tr("Réessayer")).small().enabled(!trying);
                                again = b.show(ui);
                                leave = Btn::quiet(tr("Quitter le serveur")).small().show(ui);
                            });
                        });
                    });
            });
        if leave {
            self.disconnect();
        } else if again && let Some(r) = &mut self.resume {
            r.next = Instant::now();
        }
    }

    /// De retour sur le serveur : même canal, mêmes onglets, mêmes messages
    /// privés. `old` est ce qui était affiché avant la coupure.
    pub(super) fn resumed(&mut self, r: Resume, old: Option<ServerView>) {
        let Some(v) = &mut self.view else { return };
        let place = r.place;
        let mut tabs = Vec::new();
        if let Some(old) = old {
            if !matches!(old.tab, ChatTab::Dm(_)) {
                v.tab = match old.tab {
                    ChatTab::Channel(_) => ChatTab::Channel(v.my_channel()),
                    other => other,
                };
            }
            tabs = old
                .opened
                .iter()
                .filter(|c| v.channels.get(c).is_some_and(|c| !c.has_password))
                .copied()
                .collect();
            v.dms = follow_people(old.dms, v);
        }
        // Le numéro d'un canal permanent ne change pas ; un canal temporaire
        // recréé peut avoir le même nom.
        let same = |c: &&zogmate_proto::ChannelInfo| c.name == place.channel_name;
        let back = v
            .channels
            .get(&place.channel)
            .filter(same)
            .or_else(|| v.channels.values().find(same))
            .map(|c| c.id);
        let here = v.my_channel();
        let tab = v.tab;
        // Les canaux d'un serveur relancé peuvent avoir changé de numéro.
        self.channel_passwords.clear();
        self.page = Page::Server;
        for c in tabs {
            self.open_channel(c, None);
        }
        if let Some(v) = &mut self.view {
            v.tab = tab;
        }
        // Le partage attend d'être revenu dans son canal, jamais dans un autre.
        match (back, &mut self.stage.interrupted) {
            (Some(channel), Some(i)) => i.channel = Some(channel),
            _ => self.stage.interrupted = None,
        }
        match back {
            Some(channel) if channel != here => {
                // Refusé, il faudra le mot de passe : la réponse le demandera.
                self.enter_channel(channel, place.channel_password);
                self.toast_to(tr("Tu es de retour."), false, Go::Chat);
            }
            Some(_) => self.toast_to(tr("Tu es de retour."), false, Go::Chat),
            None => {
                let text = tf!("De retour, mais « {} » n'existe plus.", place.channel_name);
                self.toast_to(text, false, Go::Chat);
            }
        }
    }

    /// Avant de fermer pour une mise à jour : retient où l'on est.
    pub(super) fn remember_place(&self) {
        if self.in_call() {
            return;
        }
        let place = match (&self.resume, self.place()) {
            (Some(r), _) => Some(r.place.clone()),
            (None, here) => here.filter(|p| self.hosted_at(&p.server).is_none()),
        };
        if let Some(mut place) = place {
            place.at = now();
            if let Ok(text) = toml::to_string(&place) {
                let _ = std::fs::write(file(), text);
            }
        }
    }

    /// Au lancement : reprend là où la mise à jour nous a interrompus.
    pub(super) fn take_place(&mut self) {
        let text = std::fs::read_to_string(file());
        let _ = std::fs::remove_file(file());
        let Some(place) = text.ok().and_then(|t| toml::from_str::<Place>(&t).ok()) else {
            return;
        };
        if self.auto_connect || place.server.is_empty() || now().saturating_sub(place.at) > FRESH {
            return;
        }
        self.controls.set_cut(place.muted, place.deafened);
        self.resume = Some(Resume {
            place,
            since: Instant::now(),
            next: Instant::now(),
            tries: 0,
            reason: String::new(),
        });
    }
}

/// Un nombre quelconque de 0 à 999.
fn jitter() -> u16 {
    let bytes = zogmate_client::net::random_hex(2);
    u16::from_str_radix(&bytes, 16).unwrap_or(0) % 1000
}

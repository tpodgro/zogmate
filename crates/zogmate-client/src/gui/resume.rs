//! Revenir tout seul là où on était : après une coupure, un serveur qui
//! redémarre, ou l'application qui vient de se mettre à jour.

use super::i18n::{te, tr};
use super::theme::{bold, mix, pal};
use super::{App, ChatTab, Dm, Page, ServerView};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zogmate_client::sounds::Sound;
use zogmate_proto::{ChannelId, ClientId, ClientMsg};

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
    muted: bool,
    deafened: bool,
    /// Quand l'application s'est fermée (secondes Unix).
    at: u64,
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
        let password = self.channel_password.as_ref();
        Some(Place {
            server: v.address.clone(),
            password: self.form_password.clone(),
            channel,
            channel_name: v.channel_name(channel),
            channel_password: password.filter(|(c, _)| *c == channel).map(|p| p.1.clone()),
            muted: self.controls.muted.load(Ordering::Relaxed),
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
            self.controls
                .play_apart(self.settings.output_device.clone(), Sound::Disconnected);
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
        self.stage.sharing = None;
        self.stage.next_sharing = None;
        self.textures.clear();
        self.transfers.clear();
        self.downloads.clear();
        if let Some(v) = &mut self.view {
            v.watching.clear();
            v.sharing = false;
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
        let p = pal();
        let (mut again, mut leave) = (false, false);
        let trying = self.session.is_some();
        egui::TopBottomPanel::top("resume_banner")
            .exact_height(38.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(mix(p.panel, p.red, 0.22))
                    .inner_margin(egui::Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spinner();
                    ui.label(bold(tr("Reconnexion en cours…"), 14.0));
                    let hint = if r.reason.is_empty() {
                        tf!("Vous reviendrez dans « {} ».", r.place.channel_name)
                    } else {
                        let reason = te(&r.reason);
                        tf!(
                            "Vous reviendrez dans « {} » ({}).",
                            r.place.channel_name,
                            reason
                        )
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        leave = ui.button(tr("Quitter le serveur")).clicked();
                        again = ui
                            .add_enabled(!trying, egui::Button::new(tr("Réessayer")))
                            .clicked();
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let width = ui.available_width();
                            let font = egui::FontId::proportional(14.0);
                            let at = ui.max_rect().left_center();
                            super::emoji::paint_line(ui, at, &hint, font, p.text, width);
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
        self.page = Page::Server;
        for c in tabs {
            self.open_channel(c, None);
        }
        if let Some(v) = &mut self.view {
            v.tab = tab;
        }
        match back {
            Some(channel) if channel != here => {
                self.channel_password = place.channel_password.clone().map(|p| (channel, p));
                self.send(ClientMsg::JoinChannel {
                    channel,
                    password: place.channel_password,
                });
                self.toast(tr("Vous êtes de retour."), false);
            }
            Some(_) => self.toast(tr("Vous êtes de retour."), false),
            None => {
                let text = tf!("De retour, mais « {} » n'existe plus.", place.channel_name);
                self.toast(text, false);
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
        self.controls.muted.store(place.muted, Ordering::Relaxed);
        self.controls
            .deafened
            .store(place.deafened, Ordering::Relaxed);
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

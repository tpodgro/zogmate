//! L'icône près de l'horloge : la croix de la fenêtre y range Zogmate au lieu
//! de le fermer, sauf si on a choisi « Fermeture directe ». Un clic le rouvre, un
//! clic droit montre le menu. Fenêtre réduite, l'icône s'allume quand je parle.
//!
//! Rangée, la fenêtre n'est pas vraiment cachée : Windows ne ferait plus rien
//! dessiner à une fenêtre cachée, et c'est en dessinant que l'application
//! reçoit messages et appels. Elle est donc réduite, et retirée de la barre des
//! tâches.

use super::{App, plain};
use eframe::egui::{self, UserAttentionType, ViewportCommand};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use zogmate_client::audio::{self, Controls};

/// Ce qu'on demande depuis l'icône.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) enum Ask {
    Open,
    /// Zogmate a été relancé alors qu'il était rangé, peut-être par un lien
    /// d'invitation.
    Launched(String),
    Update,
    Thanks,
    Quit,
    /// Windows ferme Zogmate pour le mettre à jour : rien à demander.
    Leave,
}

/// Partagé avec le fil de l'icône.
pub(super) struct Shared {
    ctx: egui::Context,
    asked: Mutex<Vec<Ask>>,
    /// L'icône est affichée : on peut y ranger la fenêtre sans la perdre.
    shown: AtomicBool,
    /// La fenêtre y est rangée.
    away: AtomicBool,
    /// Ma voix, qui allume l'icône.
    #[cfg_attr(not(windows), allow(dead_code))]
    controls: Arc<Controls>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Shared {
    fn ask(&self, ask: Ask) {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(ask);
        }
        self.ctx.request_repaint();
    }
}

/// Dessins de l'icône allumée, du murmure au cri (`tools/gen-icone-voix.mjs`).
#[cfg_attr(not(windows), allow(dead_code))]
const FLAMES: usize = 4;

/// Le dessin qui montre ma voix. Rien quand je me tais, ou que la fenêtre est là
/// pour le montrer. `before` est celui d'avant : la flamme monte d'un coup et
/// redescend pas à pas, sinon elle tremblerait entre deux syllabes.
#[cfg_attr(not(windows), allow(dead_code))]
fn flame(controls: &Controls, hidden: bool, calm: bool, before: Option<usize>) -> Option<usize> {
    // Le voyant garde sa dernière valeur quand on quitte un serveur.
    if !hidden || !talking(controls) {
        return None;
    }
    if calm {
        return Some(1);
    }
    let db = controls.input_level_db.load(Ordering::Relaxed);
    let now = match audio::level_of(db as f32) {
        l if l < 0.2 => 0,
        l if l < 0.42 => 1,
        l if l < 0.64 => 2,
        _ => FLAMES - 1,
    };
    Some(now.max(before.map_or(0, |b| b.saturating_sub(1))))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn talking(controls: &Controls) -> bool {
    controls.transmitting.load(Ordering::Relaxed) && !controls.stop.load(Ordering::Relaxed)
}

pub(super) struct Tray {
    shared: Arc<Shared>,
    window: imp::Window,
    /// Un appel ou un poke a déjà fait revenir le bouton de la barre des tâches.
    called: bool,
}

impl Tray {
    pub fn new(cc: &eframe::CreationContext<'_>, controls: Arc<Controls>) -> Self {
        let shared = Arc::new(Shared {
            ctx: cc.egui_ctx.clone(),
            asked: Mutex::default(),
            shown: AtomicBool::new(false),
            away: AtomicBool::new(false),
            controls,
        });
        imp::start(shared.clone());
        Self {
            shared,
            window: imp::Window::of(cc),
            called: false,
        }
    }

    pub fn shown(&self) -> bool {
        self.shared.shown.load(Ordering::Relaxed) && self.window.known()
    }

    /// La fenêtre de Zogmate, pour les dialogues que Windows ouvre devant elle.
    pub fn handle(&self) -> isize {
        self.window.handle()
    }

    fn away(&self) -> bool {
        self.shared.away.load(Ordering::Relaxed)
    }

    /// Remet le bouton dans la barre des tâches, fenêtre réduite.
    fn back_to_taskbar(&self) {
        if self.shared.away.swap(false, Ordering::Relaxed) {
            self.window.back();
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // Le programme peut durer encore un peu, le temps d'une mise à jour :
        // plus personne ici pour répondre à un autre Zogmate.
        self.shared.away.store(false, Ordering::Relaxed);
        imp::remove();
    }
}

impl App {
    /// À chaque image, même pendant l'écran de lancement.
    pub(super) fn tray_tick(&mut self, ctx: &egui::Context) {
        let asked = self.tray.shared.asked.lock();
        let asked = asked.map_or(Vec::new(), |mut a| std::mem::take(&mut *a));
        for ask in asked {
            match ask {
                Ask::Open => self.come_forward(ctx),
                Ask::Launched(invite) => {
                    self.come_forward(ctx);
                    self.follow_invite(invite);
                }
                Ask::Update => {
                    self.come_forward(ctx);
                    self.update_asked(ctx);
                }
                Ask::Thanks => {
                    self.come_forward(ctx);
                    self.thanks = true;
                }
                Ask::Quit => self.quit(ctx),
                Ask::Leave => {
                    // Windows installe déjà, et rouvrira Zogmate.
                    self.updates.nothing_at_exit();
                    self.remember_place();
                    self.close_now(ctx);
                }
            }
        }
        // Un appel ou un poke : le bouton revient clignoter dans la barre des
        // tâches, comme pour une fenêtre réduite.
        let calling = self.wants_me();
        if calling && !self.tray.called && self.tray.away() {
            self.tray.back_to_taskbar();
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                UserAttentionType::Critical,
            ));
        }
        self.tray.called = calling;
    }

    /// La fenêtre passe devant, d'où qu'elle vienne.
    pub(super) fn come_forward(&self, ctx: &egui::Context) {
        self.tray.back_to_taskbar();
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    /// Range la fenêtre près de l'horloge, ou la réduit s'il n'y a pas d'icône.
    pub(super) fn put_away(&mut self, ctx: &egui::Context) {
        if self.tray.shown() && !self.tray.shared.away.swap(true, Ordering::Relaxed) {
            self.tray.window.away();
            if !self.settings.tray_told {
                self.settings.tray_told = true;
                self.settings.save();
                imp::tell();
            }
        }
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }

    /// Un lien d'invitation ouvert alors que Zogmate tournait déjà.
    fn follow_invite(&mut self, invite: String) {
        if invite.is_empty() {
            return;
        }
        let address = plain::find_address(&invite);
        let message = !zogmate_proto::find_message_links(&invite).is_empty();
        if !message && self.view.as_ref().is_some_and(|v| v.address == address) {
            self.page = super::Page::Server;
            return;
        }
        self.disconnect();
        self.page = super::Page::Home;
        let known = self.settings.servers.iter().find(|b| b.address == address);
        self.form_password = known.and_then(|b| b.password.clone()).unwrap_or_default();
        self.form_server = invite;
        self.auto_connect = true;
    }
}

pub(super) use imp::{listen, wake_other};

#[cfg(windows)]
#[path = "tray/windows.rs"]
mod imp;

/// Ailleurs que sous Windows, la croix ferme l'application.
#[cfg(not(windows))]
mod imp {
    pub struct Window;

    impl Window {
        pub fn of(_: &eframe::CreationContext<'_>) -> Self {
            Self
        }
        pub fn known(&self) -> bool {
            false
        }
        pub fn handle(&self) -> isize {
            0
        }
        pub fn away(&self) {}
        pub fn back(&self) {}
    }

    pub fn start(_: std::sync::Arc<super::Shared>) {}
    pub fn tell() {}
    pub fn remove() {}
    pub fn listen() {}
    pub fn wake_other(_: Option<&str>) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_client::audio::TransmitMode;

    #[test]
    fn the_icon_follows_my_voice_only_when_the_window_is_hidden() {
        let c = Controls::new(TransmitMode::Vad, -40, 1.0);
        let say = |db| c.input_level_db.store(db, Ordering::Relaxed);
        say(-12);
        assert_eq!(flame(&c, true, false, None), None, "micro fermé");
        c.transmitting.store(true, Ordering::Relaxed);
        assert_eq!(flame(&c, false, false, None), None, "fenêtre visible");
        assert_eq!(flame(&c, true, false, None), Some(FLAMES - 1));
        // Du murmure au cri, chaque dessin sert.
        let seen = [-60, -35, -28, -12].map(|db| {
            say(db);
            flame(&c, true, false, None)
        });
        assert_eq!(seen, [Some(0), Some(1), Some(2), Some(3)]);
        // Un silence entre deux mots : elle redescend sans tomber.
        say(-60);
        assert_eq!(flame(&c, true, false, Some(3)), Some(2));
        assert_eq!(flame(&c, true, false, Some(0)), Some(0));
        // Animations réduites : allumée, sans bouger.
        assert_eq!(flame(&c, true, true, Some(3)), Some(1));
        c.stop.store(true, Ordering::Relaxed);
        assert_eq!(flame(&c, true, false, Some(3)), None, "serveur quitté");
    }
}

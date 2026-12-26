//! Clips : garder les derniers instants d'un partage regardé, les revoir, les
//! envoyer dans le tchat (voir `zogmate_client::clip`).

use super::form::{self, Btn};
use super::i18n::tr;
use super::icons;
use super::player::VideoUi;
use super::theme::{self, bold, pal};
use super::{App, fmt_size};
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zogmate_client::clip;
use zogmate_proto::{ClientId, FileInfo, sanitize_filename};

/// Un clip enregistré, proposé dans un coin.
struct Ready {
    path: PathBuf,
    name: String,
    size: u64,
    at: Instant,
}

struct Making {
    sharer: ClientId,
    name: String,
    path: PathBuf,
    done: mpsc::Receiver<Result<(), String>>,
}

#[derive(Default)]
pub struct Clips {
    making: Vec<Making>,
    ready: Option<Ready>,
    /// Le clip ouvert, et son lecteur.
    shown: Option<(Ready, Option<VideoUi>)>,
    /// Dernier clip gardé, à dire sur l'image de ce partage.
    kept: Option<(ClientId, Instant)>,
    /// Partage dont le menu des clips est ouvert : ses commandes restent là.
    pub menu: Option<ClientId>,
}

/// Ce qu'on fait d'un clip.
enum Act {
    Watch,
    Send,
    Folder,
    Delete,
    Close,
}

impl App {
    /// Garde les derniers instants de ce partage dans une vidéo.
    pub(super) fn make_clip(&mut self, sharer: ClientId) {
        // Un double clic n'en fait pas deux.
        if self.clips.making.iter().any(|m| m.sharer == sharer) {
            return;
        }
        let cut = match self.controls.clips.cut(sharer) {
            Ok(cut) => cut,
            Err(e) => {
                self.toast(tf!("Pas de clip : {}", super::te(format!("{e:#}"))), true);
                return;
            }
        };
        let nick = self.view.as_ref().map(|v| v.nick(sharer));
        let name = nick.unwrap_or_default();
        let when = chrono::Local::now().format("%Y-%m-%d %Hh%Mm%S");
        let file = sanitize_filename(&format!("{name} {when}.mp4"));
        let path = clip::folder().join(file);
        let (tx, done) = mpsc::channel();
        let (to, ctx) = (path.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let saved = cut.save(&to).map_err(|e| format!("{e:#}"));
            if let Err(e) = &saved {
                tracing::warn!("clip : {e}");
            }
            let _ = tx.send(saved);
            ctx.request_repaint();
        });
        self.clips.making.push(Making {
            sharer,
            name,
            path,
            done,
        });
    }

    /// Ce qu'il y a à dire sur l'image d'un partage : un clip se prépare, ou vient
    /// d'être gardé.
    pub(super) fn clip_note(&self, sharer: ClientId) -> Option<&'static str> {
        if self.clips.making.iter().any(|m| m.sharer == sharer) {
            return Some(tr("Clip en préparation…"));
        }
        let fresh =
            |(id, at): &(ClientId, Instant)| *id == sharer && at.elapsed() < Duration::from_secs(4);
        self.clips
            .kept
            .as_ref()
            .filter(|kept| fresh(kept))
            .map(|_| tr("Clip enregistré"))
    }

    /// Menu du bouton : la durée des clips, et leur dossier.
    pub(super) fn clip_menu(&mut self, ui: &mut egui::Ui) {
        // La coche se pose à droite du texte, sans le toucher.
        ui.set_min_width(230.0);
        for seconds in clip::LENGTHS {
            let label = tf!("Les {} dernières secondes", seconds);
            let on = self.settings.clip_seconds == seconds;
            if icons::check(ui, icons::RECENT, &label, on).clicked() {
                self.settings.clip_seconds = seconds;
                self.settings.save();
                self.controls.clips.set_length(seconds);
                ui.close();
            }
        }
        ui.separator();
        if icons::item(ui, icons::FOLDER, tr("Ouvrir le dossier des clips")).clicked() {
            self.open_clips();
            ui.close();
        }
    }

    fn open_clips(&mut self) {
        let folder = clip::folder();
        let opened = std::fs::create_dir_all(&folder).and_then(|()| open::that(&folder));
        if let Err(e) = opened {
            self.toast(tf!("Impossible d'ouvrir le dossier : {}", e), true);
        }
    }

    pub(super) fn ui_clips(&mut self, ctx: &egui::Context) {
        let mut failed = None;
        let clips = &mut self.clips;
        clips.making.retain(|m| match m.done.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Ok(Ok(())) => {
                clips.kept = Some((m.sharer, Instant::now()));
                clips.ready = Some(Ready {
                    path: m.path.clone(),
                    name: m.name.clone(),
                    size: std::fs::metadata(&m.path).map_or(0, |m| m.len()),
                    at: Instant::now(),
                });
                false
            }
            Ok(Err(e)) => {
                failed = Some(e);
                false
            }
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        if let Some(e) = failed {
            self.toast(tf!("Pas de clip : {}", super::te(&e)), true);
        }
        self.ui_clip_card(ctx);
        self.ui_clip_shown(ctx);
    }

    /// Le clip qui vient d'être gardé, dans un coin : rien ne s'ouvre par-dessus ce
    /// qu'on regarde.
    fn ui_clip_card(&mut self, ctx: &egui::Context) {
        let Some(ready) = &mut self.clips.ready else {
            return;
        };
        let p = pal();
        let mut act = None;
        let area = egui::Area::new(egui::Id::new("clip-pret"))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-18.0, 70.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::floating())
                    .corner_radius(18)
                    .shadow(theme::shadow())
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(330.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let mark = icons::text_sized(icons::MOVIE, "", 18.0, Some(p.accent));
                            ui.label(mark);
                            let title = bold(tf!("Clip de {}", ready.name), 15.0);
                            let room = egui::vec2(ui.available_width() - 38.0, 28.0);
                            let left = egui::Layout::left_to_right(egui::Align::Center);
                            ui.allocate_ui_with_layout(room, left, |ui| {
                                ui.set_min_width(room.x);
                                ui.add(egui::Label::new(title).truncate());
                            });
                            if icons::button(ui, icons::CLOSE, tr("Fermer")).clicked() {
                                act = Some(Act::Close);
                            }
                        });
                        let hint = tf!("Enregistré dans tes vidéos ({})", fmt_size(ready.size));
                        ui.label(RichText::new(hint).size(13.0).color(p.dim));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let watch = Btn::main(tr("Revoir")).icon(icons::PLAY).small();
                            if watch.show(ui) {
                                act = Some(Act::Watch);
                            }
                            let send = Btn::plain(tr("Envoyer dans le tchat"));
                            let send = send.icon(icons::SEND).small().ui(ui);
                            let tip = tr("Dans la discussion affichée");
                            if send.on_hover_text(tip).clicked() {
                                act = Some(Act::Send);
                            }
                        });
                    });
            });
        // Tant que la souris est dessus, il reste.
        let pointed = ctx.pointer_latest_pos();
        if pointed.is_some_and(|at| area.response.rect.contains(at)) {
            ready.at = Instant::now();
        }
        let old = ready.at.elapsed() > Duration::from_secs(15);
        ctx.request_repaint_after(Duration::from_millis(500));
        if old {
            act = act.or(Some(Act::Close));
        }
        if let Some(act) = act
            && let Some(ready) = self.clips.ready.take()
        {
            self.clip_act(ready, act);
        }
    }

    fn clip_act(&mut self, clip: Ready, act: Act) {
        match act {
            Act::Watch => {
                let file = FileInfo {
                    id: "clip".into(),
                    name: clip.name.clone(),
                    size: clip.size,
                    mime: "video/mp4".into(),
                };
                let device = self.settings.output_device.clone();
                let volume = self.settings.media_volume;
                match VideoUi::open(&file, &clip.path, device, volume, &self.ctx) {
                    Ok(player) => self.clips.shown = Some((clip, Some(player))),
                    Err(e) => {
                        tracing::warn!("lecture du clip : {e:#}");
                        self.toast(tf!("Impossible de lire ce clip : {}", e), true);
                    }
                }
            }
            Act::Send => self.send_files(vec![clip.path]),
            Act::Folder => self.open_clips(),
            Act::Delete => match std::fs::remove_file(&clip.path) {
                Ok(()) => self.toast(tr("Clip supprimé."), false),
                Err(e) => self.toast(tf!("Impossible de supprimer ce clip : {}", e), true),
            },
            Act::Close => {}
        }
    }

    fn ui_clip_shown(&mut self, ctx: &egui::Context) {
        let Some((clip, player)) = &mut self.clips.shown else {
            return;
        };
        let title = tf!("Clip de {}", clip.name);
        let file = clip.path.file_name().unwrap_or_default().to_string_lossy();
        let mut act = None;
        let mut volume = None;
        let open = form::dialog(ctx, "clip", 520.0, &title, &file, |ui| {
            if let Some(player) = player {
                let asked = player.ui(ui);
                volume = asked.volume;
                if asked.save {
                    act = Some(Act::Folder);
                }
                if asked.close {
                    act = Some(Act::Close);
                }
            }
            form::ending(ui, |ui| {
                let send = Btn::main(tr("Envoyer dans le tchat")).icon(icons::SEND);
                if send.show(ui) {
                    act = Some(Act::Send);
                }
                if Btn::plain(tr("Ouvrir le dossier")).show(ui) {
                    act = Some(Act::Folder);
                }
                if Btn::remove(tr("Supprimer")).show(ui) {
                    act = Some(Act::Delete);
                }
            });
        });
        if let Some(v) = volume {
            self.settings.media_volume = v;
            self.unsaved = Some(Instant::now());
        }
        if !open {
            act = Some(Act::Close);
        }
        match act {
            // Le dossier s'ouvre à côté : le clip reste à l'écran.
            Some(Act::Folder) => self.open_clips(),
            Some(act) => {
                if let Some((clip, player)) = self.clips.shown.take() {
                    // Windows ne supprime pas un fichier encore ouvert.
                    drop(player);
                    self.clip_act(clip, act);
                }
            }
            None => {}
        }
    }
}

//! Clips : choisir un moment d'un partage regardé, le garder dans une vidéo, le
//! revoir, l'envoyer dans le tchat (voir `zogmate_client::clip`).

use super::alerts::Go;
use super::form::{self, Btn};
use super::i18n::tr;
use super::icons;
use super::player::{Place, VideoUi, clock, gain, upload, volume};
use super::sparks::Deed;
use super::theme::{self, bold, pal};
use super::{App, fmt_size};
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use zogmate_client::clip::{self, Cut};
use zogmate_client::video::Player;
use zogmate_proto::{ClientId, FileInfo, sanitize_filename};
use zogmate_registre::rules::{First, Quest};

/// Un clip dure au moins cela, en secondes.
const SHORTEST: f64 = 1.0;

/// Le choix d'un clip, dans les derniers instants d'un partage.
struct Editor {
    sharer: ClientId,
    /// Celui qui partage.
    name: String,
    title: String,
    cut: Arc<Cut>,
    player: Player,
    texture: Option<(u64, egui::TextureHandle)>,
    /// Début et fin choisis, en secondes.
    range: (f64, f64),
    grip: Option<Grip>,
    /// Jouait avant qu'on attrape la frise.
    playing: bool,
}

/// Ce qu'on tient de la frise.
#[derive(Clone, Copy, PartialEq)]
enum Grip {
    From,
    To,
    /// Tout le choix, attrapé à tant de secondes de son début.
    All(f64),
}

/// Ce qu'on demande au choix d'un clip.
enum Wish {
    Save,
    Cancel,
}

/// Un clip enregistré, proposé dans un coin.
struct Ready {
    path: PathBuf,
    title: String,
    size: u64,
    at: Instant,
}

struct Making {
    sharer: ClientId,
    title: String,
    path: PathBuf,
    done: mpsc::Receiver<Result<(), String>>,
}

#[derive(Default)]
pub struct Clips {
    editor: Option<Editor>,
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
    /// Ouvre le choix d'un clip dans les derniers instants de ce partage.
    pub(super) fn make_clip(&mut self, sharer: ClientId) {
        if self.clips.editor.is_some() {
            return;
        }
        let device = self.settings.output_device.clone();
        let volume = gain(self.settings.media_volume);
        let ctx = self.ctx.clone();
        let opened = self.controls.clips.cut(sharer).and_then(|cut| {
            let cut = Arc::new(cut);
            let wake = move || ctx.request_repaint();
            Ok((cut.clone(), Player::open_cut(cut, device, volume, wake)?))
        });
        let (cut, player) = match opened {
            Ok(opened) => opened,
            Err(e) => {
                self.toast(tf!("Pas de clip : {}", super::te(format!("{e:#}"))), true);
                return;
            }
        };
        let long = cut.seconds();
        let wanted = (self.settings.clip_seconds as f64).max(SHORTEST);
        let range = ((long - wanted).max(0.0), long);
        player.set_range(range.0, range.1);
        player.seek(range.0);
        player.set_playing(true);
        // Le direct se tait : on entend ce qu'on choisit.
        self.controls.clips.hush(Some(sharer));
        let nick = self.view.as_ref().map(|v| v.nick(sharer));
        self.clips.editor = Some(Editor {
            sharer,
            name: nick.unwrap_or_default(),
            title: String::new(),
            cut,
            player,
            texture: None,
            range,
            grip: None,
            playing: true,
        });
    }

    /// Enregistre le moment choisi.
    fn keep_clip(&mut self, editor: Editor) {
        let (from, to) = editor.range;
        self.settings.clip_seconds = ((to - from).round() as u32).max(1);
        self.settings.save();
        let cut = editor.cut.trim(from, to);
        let title = editor.title.trim();
        let when = chrono::Local::now().format("%Y-%m-%d %Hh%Mm%S");
        let (file, title) = if title.is_empty() {
            let title = tf!("Clip de {}", editor.name);
            (format!("{} {when}.mp4", editor.name), title)
        } else {
            (format!("{title} {when}.mp4"), title.to_string())
        };
        let path = clip::folder().join(sanitize_filename(&file));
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
            sharer: editor.sharer,
            title,
            path,
            done,
        });
    }

    fn ui_clip_editor(&mut self, ctx: &egui::Context) {
        let Some(editor) = &mut self.clips.editor else {
            return;
        };
        let mut wish = None;
        let mut heard = None;
        let title = tr("Créer un clip");
        let hint = tf!("Stream de {}", editor.name);
        let open = form::dialog(ctx, "choix-clip", 860.0, title, &hint, |ui| {
            // La frise et les boutons restent visibles, même dans une petite fenêtre.
            let room = (ctx.screen_rect().height() - 480.0).clamp(130.0, 484.0);
            editor.picture(ui, room);
            heard = editor.commands(ui, self.settings.media_volume);
            editor.strip(ui);
            form::field(
                ui,
                tr("Titre du clip"),
                "",
                egui::TextEdit::singleline(&mut editor.title)
                    .hint_text(tr("Facultatif"))
                    .char_limit(80),
            );
            form::ending(ui, |ui| {
                let save = Btn::main(tr("Enregistrer le clip")).icon(icons::MOVIE);
                if save.show(ui) {
                    wish = Some(Wish::Save);
                }
                if Btn::plain(tr("Annuler")).show(ui) {
                    wish = Some(Wish::Cancel);
                }
            });
        });
        // La barre d'espace joue et arrête, sauf en écrivant le titre.
        let typing = ctx.memory(|m| m.focused().is_some());
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            editor.toggle();
        }
        if let Some(v) = heard {
            editor.player.set_volume(gain(v));
            self.settings.media_volume = v;
            self.unsaved = Some(Instant::now());
        }
        if !open {
            wish = wish.or(Some(Wish::Cancel));
        }
        if let Some(wish) = wish
            && let Some(editor) = self.clips.editor.take()
        {
            self.controls.clips.hush(None);
            if let Wish::Save = wish {
                self.keep_clip(editor);
            }
        }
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

    /// Menu du bouton : le dossier des clips.
    pub(super) fn clip_menu(&mut self, ui: &mut egui::Ui) {
        if icons::item(ui, icons::FOLDER, tr("Ouvrir le dossier des clips")).clicked() {
            self.open_clips();
            ui.close();
        }
    }

    pub(super) fn open_clips(&mut self) {
        let folder = clip::folder();
        let opened = std::fs::create_dir_all(&folder).and_then(|()| open::that(&folder));
        if let Err(e) = opened {
            self.toast(tf!("Impossible d'ouvrir le dossier : {}", e), true);
        }
    }

    pub(super) fn ui_clips(&mut self, ctx: &egui::Context) {
        let mut failed = None;
        let clips = &mut self.clips;
        let mut saved = false;
        clips.making.retain(|m| match m.done.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Ok(Ok(())) => {
                saved = true;
                clips.kept = Some((m.sharer, Instant::now()));
                clips.ready = Some(Ready {
                    path: m.path.clone(),
                    title: m.title.clone(),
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
        if saved {
            self.sparks_did(Deed::First(First::Clip));
            self.sparks_did(Deed::Quest(Quest::Clip));
        }
        if let Some(e) = failed {
            self.toast(tf!("Pas de clip : {}", super::te(&e)), true);
        }
        self.ui_clip_editor(ctx);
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
                            let title = bold(ready.title.as_str(), 15.0);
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
                    name: clip.title.clone(),
                    size: clip.size,
                    mime: "video/mp4".into(),
                };
                let device = self.settings.output_device.clone();
                let volume = self.settings.media_volume;
                match VideoUi::open(&file, &clip.path, device, volume, &self.ctx) {
                    Ok(player) => self.clips.shown = Some((clip, Some(player))),
                    Err(e) => {
                        tracing::warn!("lecture du clip : {e:#}");
                        self.toast_to(tf!("Impossible de lire ce clip : {}", e), true, Go::Clips);
                    }
                }
            }
            Act::Send => self.send_files(vec![clip.path]),
            Act::Folder => self.open_clips(),
            Act::Delete => match std::fs::remove_file(&clip.path) {
                Ok(()) => self.toast_to(tr("Clip supprimé."), false, Go::Clips),
                Err(e) => self.toast_to(
                    tf!("Impossible de supprimer ce clip : {}", e),
                    true,
                    Go::Clips,
                ),
            },
            Act::Close => {}
        }
    }

    fn ui_clip_shown(&mut self, ctx: &egui::Context) {
        let Some((clip, player)) = &mut self.clips.shown else {
            return;
        };
        let file = clip.path.file_name().unwrap_or_default().to_string_lossy();
        let mut act = None;
        let mut volume = None;
        let open = form::dialog(ctx, "clip", 520.0, &clip.title, &file, |ui| {
            if let Some(player) = player {
                let asked = player.ui(ui, Place::Dialog);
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

impl Editor {
    fn toggle(&mut self) {
        self.playing = !self.player.status().playing;
        self.player.set_playing(self.playing);
    }

    fn picture(&mut self, ui: &mut egui::Ui, height: f32) {
        upload(ui.ctx(), &self.player, &mut self.texture);
        let size = egui::vec2(ui.available_width(), height);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        ui.painter().rect_filled(rect, 12.0, Color32::BLACK);
        let center = rect.center();
        match &self.texture {
            Some((_, tex)) => {
                let s = tex.size_vec2();
                let shown = s * (rect.width() / s.x).min(rect.height() / s.y);
                egui::Image::new(tex).paint_at(ui, egui::Rect::from_center_size(center, shown));
            }
            None => {
                let at = egui::Rect::from_center_size(center, egui::vec2(24.0, 24.0));
                super::look::waiting_at(ui, at.expand(6.0));
            }
        }
        if self.grip.is_none() && !self.player.status().playing {
            ui.painter()
                .circle_filled(center, 26.0, Color32::from_black_alpha(150));
            icons::paint(ui.painter(), icons::PLAY, center, 32.0, Color32::WHITE);
        }
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.toggle();
        }
    }

    /// Lecture, durée du clip et volume. Renvoie le volume choisi.
    fn commands(&mut self, ui: &mut egui::Ui, level: f32) -> Option<f32> {
        let p = pal();
        let status = self.player.status();
        let (from, to) = self.range;
        let row = egui::vec2(ui.available_width(), 32.0);
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let row = ui.allocate_ui_with_layout(row, layout, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (icon, tip) = if status.playing {
                (icons::PAUSE, tr("Mettre en pause"))
            } else {
                (icons::PLAY, tr("Lire"))
            };
            if icons::button(ui, icon, tip).clicked() {
                self.toggle();
            }
            // La fin s'écoute deux secondes avant : on entend comment il se termine.
            for (label, tip, at) in [
                (tr("Au début"), tr("Aller au début du clip"), from),
                (
                    tr("À la fin"),
                    tr("Écouter la fin du clip"),
                    (to - 2.0).max(from),
                ),
            ] {
                let button = Btn::plain(label).small().ui(ui);
                if button.on_hover_text(tip).clicked() {
                    self.player.seek(at);
                }
            }
            ui.add_space(6.0);
            let long = tf!("Durée : {}", tenths(to - from));
            ui.label(bold(long, 15.0).color(p.strong));
            let at = tf!("lecture à {}", clock((status.position - from).max(0.0)));
            ui.label(RichText::new(at).size(13.5).color(p.dim));
            let right = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(right, |ui| {
                let new = volume(ui, 90.0, level, 1.0);
                ui.label(icons::text_sized(icons::VOLUME, "", 13.0, Some(p.dim)));
                new
            })
            .inner
        });
        row.inner
    }

    /// La frise : tout ce qui est gardé, le choix entre ses deux poignées, et la
    /// tête de lecture.
    fn strip(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let long = self.cut.seconds().max(0.1);
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), egui::Sense::hover());
        // Les poignées dépassent un peu : la marge les garde dans la fenêtre.
        let rail = rect.shrink2(egui::vec2(HANDLE, 0.0));
        let r = ui.interact(rect, ui.id().with("frise"), egui::Sense::click_and_drag());
        let x = |s: f64| rail.left() + rail.width() * (s / long) as f32;
        let seconds = |x: f32| ((x - rail.left()) / rail.width()) as f64 * long;
        let grip_at = |x_at: f32, (from, to): (f64, f64)| {
            let (near_from, near_to) = ((x_at - x(from)).abs(), (x_at - x(to)).abs());
            // Côte à côte, chaque poignée se prend de son côté.
            if near_from.min(near_to) <= HANDLE + 4.0 || x_at < x(from) || x_at > x(to) {
                if near_from < near_to {
                    Grip::From
                } else {
                    Grip::To
                }
            } else {
                Grip::All(seconds(x_at) - from)
            }
        };

        let press = ui.input(|i| i.pointer.press_origin());
        if r.drag_started()
            && let Some(at) = press
        {
            self.grip = Some(grip_at(at.x, self.range));
            self.playing = self.player.status().playing;
            self.player.set_playing(false);
        }
        if let (Some(grip), Some(at)) = (self.grip, r.interact_pointer_pos()) {
            let at = seconds(at.x);
            let before = self.range;
            self.range = moved(before, grip, at, long);
            if self.range != before {
                self.player.set_range(self.range.0, self.range.1);
                let (from, to) = self.range;
                // Juste avant la fin : l'image d'après n'est plus dans le clip.
                let look = if grip == Grip::To { to - 0.02 } else { from };
                self.player.seek(look);
            }
        }
        if r.drag_stopped()
            && let Some(grip) = self.grip.take()
        {
            let (from, to) = self.range;
            if self.playing {
                let start = if grip == Grip::To { to - 2.0 } else { from };
                self.player.seek(start.max(from));
            }
            self.player.set_playing(self.playing);
        }
        if r.clicked()
            && let Some(at) = r.interact_pointer_pos()
        {
            let (from, to) = self.range;
            self.player
                .seek(seconds(at.x).clamp(from, (to - 0.05).max(from)));
        }

        let (from, to) = self.range;
        let painter = ui.painter();
        painter.rect_filled(rail, 8.0, p.raised);
        // Un trait par seconde, plus haut toutes les dix.
        for s in 1..long.ceil() as u32 {
            let tall = s % 10 == 0;
            let half = if tall { 14.0 } else { 7.0 };
            let c = rail.center().y;
            let line = egui::Stroke::new(1.0_f32, p.dim.gamma_multiply(0.45));
            painter.vline(x(s as f64), c - half..=c + half, line);
        }
        let chosen = egui::Rect::from_x_y_ranges(x(from)..=x(to), rail.top()..=rail.bottom());
        painter.rect_filled(chosen, 0.0, p.accent.gamma_multiply(0.32));
        let line = egui::Stroke::new(3.0_f32, p.accent);
        painter.hline(chosen.x_range(), chosen.top() + 1.5, line);
        painter.hline(chosen.x_range(), chosen.bottom() - 1.5, line);
        for left in [true, false] {
            let edge = if left { chosen.left() } else { chosen.right() };
            let side = if left { edge - HANDLE } else { edge };
            let at = egui::Rect::from_min_size(
                egui::pos2(side, chosen.top()),
                egui::vec2(HANDLE, chosen.height()),
            );
            let (l, r) = if left { (7, 0) } else { (0, 7) };
            let round = egui::CornerRadius {
                nw: l,
                sw: l,
                ne: r,
                se: r,
            };
            painter.rect_filled(at, round, p.accent);
            let notch = egui::Rect::from_center_size(at.center(), egui::vec2(3.0, 18.0));
            painter.rect_filled(notch, 1.5, Color32::WHITE);
        }
        let head = x(self.player.status().position.clamp(from, to));
        painter.vline(
            head,
            rect.top() - 3.0..=rect.bottom() + 3.0,
            egui::Stroke::new(2.5_f32, p.strong),
        );

        if let Some(at) = r.hover_pos() {
            let grip = self.grip.unwrap_or_else(|| grip_at(at.x, self.range));
            ui.ctx().set_cursor_icon(match grip {
                Grip::All(_) if self.grip.is_some() => egui::CursorIcon::Grabbing,
                Grip::All(_) => egui::CursorIcon::Grab,
                _ => egui::CursorIcon::ResizeHorizontal,
            });
        }
        let help =
            tr("Tire les poignées pour choisir le début et la fin, ou glisse tout le choix.");
        ui.label(RichText::new(help).size(13.0).color(p.dim));
    }
}

/// Largeur d'une poignée de la frise.
const HANDLE: f32 = 12.0;

/// Le choix une fois ce morceau de la frise amené à `at`, en secondes.
fn moved((from, to): (f64, f64), grip: Grip, at: f64, long: f64) -> (f64, f64) {
    let shortest = SHORTEST.min(long);
    match grip {
        Grip::From => (at.clamp(0.0, (to - shortest).max(0.0)), to),
        Grip::To => (from, at.clamp((from + shortest).min(long), long)),
        Grip::All(held) => {
            let clip = to - from;
            let from = (at - held).clamp(0.0, (long - clip).max(0.0));
            (from, from + clip)
        }
    }
}

/// Une durée au dixième de seconde : « 0:12,4 ».
fn tenths(seconds: f64) -> String {
    let t = (seconds.max(0.0) * 10.0).round() as u64;
    format!("{}:{:02},{}", t / 600, t / 10 % 60, t % 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_keeps_a_clip_inside() {
        let near = |a: (f64, f64), b: (f64, f64)| {
            assert!(
                (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
                "{a:?}"
            );
        };
        near(moved((60.0, 90.0), Grip::From, 72.5, 90.0), (72.5, 90.0));
        near(moved((60.0, 90.0), Grip::From, 95.0, 90.0), (89.0, 90.0));
        near(moved((60.0, 90.0), Grip::To, 10.0, 90.0), (60.0, 61.0));
        near(moved((60.0, 80.0), Grip::To, 99.0, 90.0), (60.0, 90.0));
        near(
            moved((60.0, 80.0), Grip::All(5.0), 20.0, 90.0),
            (15.0, 35.0),
        );
        near(moved((60.0, 80.0), Grip::All(5.0), 0.0, 90.0), (0.0, 20.0));
        near(
            moved((60.0, 80.0), Grip::All(5.0), 99.0, 90.0),
            (70.0, 90.0),
        );
        // Un partage qui vient de commencer.
        near(moved((0.0, 0.4), Grip::From, 0.3, 0.4), (0.0, 0.4));
        near(moved((0.0, 0.4), Grip::To, 0.1, 0.4), (0.0, 0.4));
    }

    #[test]
    fn durations_have_tenths() {
        assert_eq!(tenths(12.44), "0:12,4");
        assert_eq!(tenths(59.97), "1:00,0");
    }
}

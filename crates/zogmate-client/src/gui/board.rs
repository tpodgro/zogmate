//! Soundboard : des sons courts, joués pour tout le canal.

use super::i18n::{td, tr};
use super::profile::percent;
use super::theme::{self, bold, pal};
use super::{App, Dialog, ServerView, emoji, icons, net};
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use zogmate_client::session::{Command, Deposit};
use zogmate_proto::{ClientId, ClientMsg, CustomSound, FileInfo, Role, SoundRef, board};

/// Largeur d'une case et nombre par ligne.
const TILE: egui::Vec2 = egui::vec2(104.0, 58.0);
const COLUMNS: usize = 3;
/// Temps d'affichage de l'émoji à côté de la personne qui joue un son.
pub const SHOWN: Duration = Duration::from_millis(2500);

/// Soundboard du serveur.
#[derive(Default)]
pub struct Board {
    pub enabled: bool,
    pub sounds: Vec<CustomSound>,
}

/// Son choisi sur le disque, en attente de son nom.
pub struct NewSound {
    pub name: String,
    pub emoji: String,
    pub samples: Arc<Vec<i16>>,
}

/// Ce qui est demandé dans le panneau des sons.
pub enum BoardAct {
    Send(ClientMsg),
    Add,
    Volume(f32),
}

/// Le son converti, dès qu'il est prêt.
type Converted = Receiver<Result<Vec<i16>, String>>;

#[derive(Default)]
pub struct BoardUi {
    /// Son en cours de conversion : son nom, puis le résultat.
    converting: Option<(String, Converted)>,
    /// Nom et émoji du son qui part vers le serveur.
    sending: Option<(String, String)>,
    pub picker: emoji::Picker,
}

/// Lit un fichier audio (MP3, WAV, OGG, M4A, FLAC) en mono.
fn read_audio(path: &Path) -> Result<Vec<i16>, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::probe::Hint;
    let unreadable =
        || tr("ce fichier n'est pas un son lisible (MP3, WAV, OGG, FLAC, M4A)").to_string();
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            MediaSourceStream::new(Box::new(file), Default::default()),
            &Default::default(),
            &Default::default(),
        )
        .map_err(|_| unreadable())?;
    let mut format = probed.format;
    let track = format.default_track().ok_or_else(unreadable)?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| unreadable())?;
    let mut mono: Vec<f32> = Vec::new();
    let mut rate = 0;
    // Le silence du début ne compte pas dans la durée.
    let mut started = false;
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else {
            continue;
        };
        let spec = *decoded.spec();
        rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buf.copy_interleaved_ref(decoded);
        for frame in buf.samples().chunks(channels) {
            let v = frame.iter().sum::<f32>() / channels as f32;
            started |= v.abs() > 0.003;
            if started {
                mono.push(v);
            }
        }
        if mono.len() as u64 >= rate as u64 * board::MAX_SOUND_SECS as u64 {
            break;
        }
    }
    let samples = board::normalize(&mono, rate);
    if samples.len() < board::BOARD_RATE as usize / 20 {
        return Err(unreadable());
    }
    Ok(samples)
}

fn may_edit(v: &ServerView) -> bool {
    v.my_role() >= Role::Moderator || v.perms.manage_channels
}

/// Une case du soundboard. Renvoie vrai si cliquée.
fn tile(ui: &mut egui::Ui, face: &str, name: &str) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(TILE, egui::Sense::click());
    let fill = if r.is_pointer_button_down_on() {
        theme::mix(p.hover, p.accent, 0.35)
    } else if r.hovered() {
        p.hover
    } else {
        p.raised
    };
    ui.painter().rect_filled(rect, 10.0, fill);
    let at = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 21.0),
        egui::Vec2::splat(22.0),
    );
    emoji::paint_named(ui, face, at, egui::Color32::WHITE);
    let font = egui::FontId::proportional(11.5);
    let room = rect.width() - 10.0;
    let width = emoji::layout(ui, name, font.clone(), p.text, f32::INFINITY)
        .galley
        .size()
        .x
        .min(room);
    let y = rect.bottom() - 13.0;
    emoji::paint_line(
        ui,
        egui::pos2(rect.center().x - width / 2.0, y),
        name,
        font,
        p.text,
        room,
    );
    r
}

impl App {
    /// Quelqu'un joue un son dans un canal que j'entends.
    pub(super) fn hear_sound(&mut self, from: ClientId, sound: SoundRef) {
        let Some(v) = &mut self.view else { return };
        let face = match sound {
            SoundRef::Builtin(i) => board::BUILTIN.get(i as usize).map(|(_, e)| e.to_string()),
            SoundRef::Custom(id) => {
                let known = v
                    .board
                    .as_ref()
                    .and_then(|b| b.sounds.iter().find(|s| s.id == id));
                known.map(|s| s.emoji.clone())
            }
        };
        let Some(face) = face else { return };
        v.played.insert(from, (face, Instant::now()));
        // Quelqu'un que j'ai baissé l'est aussi au soundboard.
        let gain = self.controls.user_volume(from);
        if gain <= 0.0 || self.settings.board_volume <= 0.0 {
            return;
        }
        match sound {
            SoundRef::Builtin(i) => {
                let controls = self.controls.clone();
                std::thread::spawn(move || {
                    if let Some(samples) = board::render(i) {
                        controls.play_board(&samples, gain);
                    }
                });
            }
            SoundRef::Custom(id) => {
                let Some(file) = self.custom_sound(id) else {
                    return;
                };
                let path = Self::cache_path(&file);
                if path.exists() {
                    self.play_sound_file(&path, gain);
                } else {
                    self.downloads
                        .insert(path.clone(), super::Purpose::Board(gain));
                    self.cmd(Command::Download { file, dest: path });
                }
            }
        }
    }

    fn custom_sound(&self, id: u32) -> Option<FileInfo> {
        let board = self.view.as_ref()?.board.as_ref()?;
        let sound = board.sounds.iter().find(|s| s.id == id)?;
        let file = &sound.file;
        (zogmate_proto::valid_file_id(&file.id) && file.size <= board::MAX_SOUND_BYTES)
            .then(|| file.clone())
    }

    pub(super) fn play_sound_file(&self, path: &Path, gain: f32) {
        let samples = std::fs::read(path).ok().and_then(|b| board::from_wav(&b));
        if let Some(samples) = samples {
            self.controls.play_board(&samples, gain);
        }
    }

    /// Bouton de la barre personnelle et panneau des sons.
    pub(super) fn board_button(&self, ui: &mut egui::Ui, size: f32) -> Option<BoardAct> {
        let v = self.view.as_ref()?;
        let b = v.board.as_ref()?;
        let admin = v.my_role() == Role::Admin;
        if !b.enabled && !admin {
            return None;
        }
        let p = pal();
        let r = super::round_button(ui, icons::MUSIC, tr("Soundboard"), None, size);
        let mut act = None;
        egui::Popup::menu(&r)
            .id(egui::Id::new("soundboard"))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::splat(6.0);
                let width = TILE.x * COLUMNS as f32 + 6.0 * (COLUMNS - 1) as f32;
                ui.set_width(width + 10.0);
                ui.horizontal(|ui| {
                    ui.label(bold(tr("Soundboard"), 15.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if may_edit(v)
                            && v.perms.upload
                            && ui
                                .button(icons::text_sized(icons::ADD, tr("Ajouter un son"), 13.0, None))
                                .on_hover_text(tr("MP3, WAV, OGG, FLAC ou M4A : les 10 premières secondes sont gardées"))
                                .clicked()
                        {
                            act = Some(BoardAct::Add);
                            ui.close();
                        }
                    });
                });
                ui.label(
                    RichText::new(tr("Entendu par toutes les personnes de votre canal."))
                        .color(p.dim)
                        .small(),
                );
                ui.add_enabled_ui(b.enabled, |ui| {
                    egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                        ui.set_width(width);
                        let custom = b.sounds.iter().map(|s| {
                            (SoundRef::Custom(s.id), s.emoji.as_str(), s.name.clone())
                        });
                        let builtin = board::BUILTIN.iter().enumerate().map(|(i, (name, face))| {
                            (SoundRef::Builtin(i as u8), *face, td(name))
                        });
                        let all: Vec<_> = custom.chain(builtin).collect();
                        for row in all.chunks(COLUMNS) {
                            ui.horizontal(|ui| {
                                for (sound, face, name) in row {
                                    let r = emoji::tip(tile(ui, face, name), name.clone());
                                    if r.clicked() {
                                        act = Some(BoardAct::Send(ClientMsg::PlaySound { sound: *sound }));
                                    }
                                    if let SoundRef::Custom(id) = *sound
                                        && may_edit(v)
                                    {
                                        r.context_menu(|ui| {
                                            if icons::danger(ui, icons::DELETE, tr("Retirer ce son"))
                                                .clicked()
                                            {
                                                act = Some(BoardAct::Send(ClientMsg::RemoveSound { id }));
                                                ui.close();
                                            }
                                        });
                                    }
                                }
                            });
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(icons::text_sized(icons::VOLUME, "", 14.5, Some(p.text)));
                    let mut vol = self.settings.board_volume;
                    ui.spacing_mut().slider_width = 150.0;
                    let r = ui
                        .add(percent(&mut vol, 1.5))
                        .on_hover_text(tr("Volume du soundboard, pour vous seulement"));
                    if r.changed() {
                        act = Some(BoardAct::Volume(vol));
                    }
                });
                if admin {
                    let mut on = b.enabled;
                    if ui
                        .checkbox(&mut on, tr("Soundboard activé sur ce serveur"))
                        .changed()
                    {
                        act = Some(BoardAct::Send(ClientMsg::SetSoundboard { enabled: on }));
                    }
                }
            });
        act
    }

    pub(super) fn board_act(&mut self, act: BoardAct) {
        match act {
            BoardAct::Send(msg) => self.send(msg),
            BoardAct::Add => self.pick_sound(),
            BoardAct::Volume(vol) => {
                self.settings.board_volume = vol;
                self.controls.set_board_volume(vol);
                self.unsaved = Some(Instant::now());
            }
        }
    }

    fn pick_sound(&mut self) {
        let preset = cfg!(debug_assertions)
            .then(|| std::env::var_os("ZOGMATE_TEST_SOUND").map(PathBuf::from))
            .flatten();
        let picked = preset.or_else(|| {
            rfd::FileDialog::new()
                .add_filter(
                    tr("Sons"),
                    &["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac"],
                )
                .pick_file()
        });
        let Some(path) = picked else { return };
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().chars().take(24).collect())
            .unwrap_or_default();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read_audio(&path));
            ctx.request_repaint();
        });
        self.board.converting = Some((name, rx));
    }

    pub(super) fn board_tick(&mut self) {
        let Some((name, rx)) = &self.board.converting else {
            return;
        };
        let Ok(result) = rx.try_recv() else { return };
        let name = name.clone();
        self.board.converting = None;
        match result {
            Ok(samples) => {
                self.dialog = Dialog::AddSound(NewSound {
                    name,
                    emoji: "🔊".into(),
                    samples: Arc::new(samples),
                });
            }
            Err(e) => self.toast(super::capitalize(&e), true),
        }
    }

    /// Envoie le son nommé dans la boîte de dialogue.
    pub(super) fn deposit_sound(&mut self, sound: &NewSound) {
        let dir = net::config_dir().join("cache");
        let path = dir.join("son.wav");
        let written = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&path, board::to_wav(&sound.samples)));
        if let Err(e) = written {
            self.toast(e.to_string(), true);
            return;
        }
        self.board.sending = Some((sound.name.trim().to_string(), sound.emoji.clone()));
        self.cmd(Command::Upload {
            kind: Deposit::Sound,
            path,
        });
    }

    pub(super) fn sound_deposited(&mut self, file: FileInfo) {
        if let Some((name, emoji)) = self.board.sending.take() {
            self.send(ClientMsg::AddSound {
                name,
                emoji,
                file: file.id,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_wav_becomes_a_sound() {
        // Un WAV stéréo ordinaire : une demi-seconde de silence, puis un son.
        let rate = 44_100u32;
        let samples: Vec<i16> = (0..rate * 2)
            .flat_map(|i| {
                let on = if i < rate / 2 { 0.0 } else { 9000.0 };
                let v = ((i as f32 * 0.05).sin() * on) as i16;
                [v, v]
            })
            .collect();
        let data = samples.len() as u32 * 2;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        for v in [16u32, 1 | 2 << 16, rate, rate * 4, 4 | 16 << 16] {
            wav.extend(v.to_le_bytes());
        }
        wav.extend(b"data");
        wav.extend(data.to_le_bytes());
        wav.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        let path = std::env::temp_dir().join(format!("zogmate-son-{}.wav", std::process::id()));
        std::fs::write(&path, wav).unwrap();
        let out = read_audio(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let secs = out.len() as f32 / board::BOARD_RATE as f32;
        assert!((secs - 1.5).abs() < 0.05, "{secs} s");
        assert_eq!(board::from_wav(&board::to_wav(&out)), Some(out));
        assert!(read_audio(Path::new("Cargo.toml")).is_err());
    }
}

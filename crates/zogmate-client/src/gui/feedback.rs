//! « Feedback » : une idée ou un problème, envoyé au registre des Sparks. Il
//! rapporte des Sparks quand il est retenu, et encore quand il est traité.

use super::form::{self, Btn};
use super::i18n::tr;
use super::pictures::{self, Source};
use super::theme::pal;
use super::{App, icons};
use eframe::egui::{self, RichText};
use image::DynamicImage;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use zogmate_registre::feedback::{Mine, pack};
use zogmate_registre::rules::{self, Status, Topic};
use zogmate_registre::signed::Action;

/// Le feedback que j'écris.
pub struct Draft {
    topic: Topic,
    text: String,
    picture: Option<Picture>,
    /// La capture choisie, en préparation dans un autre fil d'exécution.
    preparing: Option<Receiver<Option<Prepared>>>,
    /// Ce qu'est devenu le dernier envoi, et si c'est un refus.
    pub said: Option<(String, bool)>,
}

/// Une capture jointe : le JPEG qui part, et son aperçu.
struct Picture {
    jpeg: Vec<u8>,
    view: egui::TextureHandle,
}

struct Prepared {
    jpeg: Vec<u8>,
    view: egui::ColorImage,
}

/// Côté le plus long de l'aperçu, en pixels, et sa hauteur à l'écran.
const VIEW_SIDE: u32 = 900;
const VIEW_HEIGHT: f32 = 180.0;
/// Côté le plus long et qualité à essayer, jusqu'à tenir dans le poids permis.
const SIZES: [(u32, u8); 5] = [(2560, 82), (1920, 80), (1600, 70), (1280, 60), (960, 45)];

/// Réduit une capture au poids permis. Rien de ce que le fichier disait d'autre
/// (lieu, appareil) ne reste.
fn prepare(mut img: DynamicImage) -> Option<Prepared> {
    let shrink = |img: DynamicImage, side| {
        if img.width().max(img.height()) > side {
            img.resize(side, side, image::imageops::FilterType::Triangle)
        } else {
            img
        }
    };
    img = DynamicImage::ImageRgb8(img.into_rgb8());
    let mut jpeg = Vec::new();
    for (side, quality) in SIZES {
        img = shrink(img, side);
        jpeg.clear();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality);
        img.write_with_encoder(encoder).ok()?;
        if jpeg.len() <= rules::PICTURE_MAX {
            break;
        }
    }
    let view = shrink(img, VIEW_SIDE).into_rgb8();
    let size = [view.width() as usize, view.height() as usize];
    (jpeg.len() <= rules::PICTURE_MAX).then(|| Prepared {
        jpeg,
        view: egui::ColorImage::from_rgb(size, &view),
    })
}

/// L'image du presse-papiers, ou celle d'un fichier copié.
fn copied() -> Option<Box<dyn FnOnce() -> Option<DynamicImage> + Send>> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    let files = clipboard.get().file_list().unwrap_or_default();
    if let Some(path) = files.into_iter().find(|f| f.is_file()) {
        return Some(Box::new(|| open(path)));
    }
    let img = clipboard.get_image().ok()?;
    let (w, h) = (img.width as u32, img.height as u32);
    let rgba = image::RgbaImage::from_raw(w, h, img.bytes.into_owned())?;
    Some(Box::new(|| Some(rgba.into())))
}

fn open(path: PathBuf) -> Option<DynamicImage> {
    pictures::reduced(&Source::File(path), SIZES[0].0)
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            topic: Topic::Idea,
            text: String::new(),
            picture: None,
            preparing: None,
            said: None,
        }
    }
}

impl Draft {
    pub fn sent(&mut self) {
        self.text.clear();
        self.picture = None;
        let thanks = tr("Merci ! Ton feedback est envoyé, tu peux le suivre plus bas.");
        self.said = Some((thanks.into(), false));
    }
}

impl Draft {
    /// Joint l'image que rend `read`, à la place de celle d'avant.
    fn attach(
        &mut self,
        ctx: &egui::Context,
        read: impl FnOnce() -> Option<DynamicImage> + Send + 'static,
    ) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read().and_then(prepare));
            ctx.request_repaint();
        });
        self.preparing = Some(rx);
        self.said = None;
    }

    fn receive(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.preparing else { return };
        let prepared = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            // Un fichier abîmé peut arrêter net le fil qui le lit.
            Err(TryRecvError::Disconnected) => None,
            Ok(prepared) => prepared,
        };
        self.preparing = None;
        match prepared {
            Some(Prepared { jpeg, view }) => {
                let view = ctx.load_texture("feedback", view, egui::TextureOptions::LINEAR);
                self.picture = Some(Picture { jpeg, view });
            }
            None => self.said = Some((tr("Cette image ne s'ouvre pas.").into(), true)),
        }
    }
}

/// Le texte tel que le registre l'accepte : sans tabulation ni autre caractère
/// invisible venu d'un collage.
fn clean(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\t', " ");
    let kept = text.chars().filter(|c| *c == '\n' || !c.is_control());
    kept.collect::<String>().trim().to_string()
}

/// Les gains de mes feedbacks reçus après `seen`, avec leur raison. Ceux de plus
/// d'une semaine sont passés sous silence : l'appareil est peut-être nouveau.
fn rewards(mine: &[Mine], seen: u64, now: u64) -> Vec<(u32, &'static str)> {
    let recent = now.saturating_sub(7 * rules::DAY);
    let gains = mine.iter().flat_map(|f| &f.gains);
    let new = gains.filter(|(at, _)| *at > seen && *at >= recent);
    new.map(|(_, amount)| {
        let why = if *amount == Status::Accepted.worth() {
            tr("ton feedback est retenu")
        } else {
            tr("ton feedback est traité")
        };
        (*amount, why)
    })
    .collect()
}

impl App {
    /// Ce que mes feedbacks viennent de rapporter, à annoncer.
    pub(super) fn new_rewards(&mut self, mine: &[Mine]) -> Vec<(u32, String)> {
        let seen = self.settings.sparks_feedback_seen;
        let dates = mine.iter().flat_map(|f| &f.gains).map(|(at, _)| *at);
        let last = dates.max().unwrap_or(0);
        if last <= seen {
            return vec![];
        }
        self.settings.sparks_feedback_seen = last;
        self.settings.save();
        let new = rewards(mine, seen, zogmate_registre::now()).into_iter();
        new.map(|(n, why)| (n, why.to_string())).collect()
    }

    /// La page Feedback est devant moi, et le registre accepte les captures.
    pub(super) fn takes_picture(&self) -> bool {
        self.settings_open
            && self.settings_tab == super::prefs::FEEDBACK
            && !self.settings.sparks_off
            && self.sparks.state.as_ref().is_some_and(|s| s.pictures)
    }

    pub(super) fn drop_picture(&mut self, path: PathBuf) {
        let ctx = self.ctx.clone();
        self.sparks.feedback.attach(&ctx, || open(path));
    }

    /// `asked` : j'ai cliqué sur « Coller ». Au clavier, c'est peut-être du texte,
    /// que la zone de saisie colle elle-même.
    pub(super) fn paste_picture(&mut self, asked: bool) {
        let ctx = self.ctx.clone();
        let draft = &mut self.sparks.feedback;
        match copied() {
            Some(read) => draft.attach(&ctx, read),
            None if asked => {
                let none = tr("Il n'y a pas d'image dans le presse-papiers.");
                draft.said = Some((none.into(), true));
            }
            None => {}
        }
    }

    pub(super) fn ui_feedback(&mut self, ui: &mut egui::Ui) {
        if self.settings.sparks_off {
            let hint = tr(
                "Tes feedbacks sont liés à ton compte Sparks, pour que tu puisses les suivre et être récompensé.",
            );
            let on = form::group(ui, "", |ui| {
                form::row(ui, tr("Les Sparks sont désactivés"), hint, 130.0, |ui| {
                    Btn::main(tr("Activer")).small().show(ui)
                })
            });
            if on {
                self.refuse_sparks(false);
            }
            return;
        }
        let state = self.sparks.state.as_ref();
        let Some(mine) = state.map(|s| s.feedbacks.clone()) else {
            form::note(ui, tr("Je contacte le registre des Sparks…"));
            return;
        };
        let Some(mine) = mine else {
            form::note(ui, tr("Les feedbacks arrivent bientôt."));
            return;
        };
        self.refresh_sparks();
        self.ui_write_feedback(ui);
        form::group(ui, tr("Ce que tu gagnes"), |ui| {
            for (label, hint, amount) in [
                (
                    tr("Ton feedback est retenu"),
                    tr("L'idée est bonne, ou le problème est confirmé"),
                    rules::FEEDBACK_ACCEPTED,
                ),
                (
                    tr("Ton feedback est traité"),
                    tr("C'est développé ou corrigé : ces Sparks s'ajoutent aux premiers"),
                    rules::FEEDBACK_DONE,
                ),
            ] {
                form::row(ui, label, hint, 130.0, |ui| {
                    ui.label(super::theme::bold(format!("+{amount}"), 14.5));
                });
            }
        });
        if !mine.is_empty() {
            form::group(ui, tr("Tes derniers feedbacks"), |ui| {
                for feedback in &mine {
                    ui.push_id(feedback.n, |ui| ui_mine(ui, feedback));
                }
            });
        }
    }

    fn ui_write_feedback(&mut self, ui: &mut egui::Ui) {
        let busy = self.sparks_busy();
        let pictures = self.takes_picture();
        let mut paste = false;
        let draft = &mut self.sparks.feedback;
        ui.horizontal_wrapped(|ui| {
            for (topic, label) in [
                (Topic::Idea, tr("Une idée")),
                (Topic::Bug, tr("Un problème")),
                (Topic::Other, tr("Autre chose")),
            ] {
                if form::pill(ui, label, draft.topic == topic) {
                    draft.topic = topic;
                }
            }
        });
        let hint = match draft.topic {
            Topic::Idea => tr("Qu'est-ce qui rendrait Zogmate meilleur ?"),
            Topic::Bug => tr("Que faisais-tu, et que s'est-il passé ?"),
            Topic::Other => tr("Dis ce que tu penses de Zogmate."),
        };
        let edit = egui::TextEdit::multiline(&mut draft.text)
            .id_salt("feedback")
            .desired_rows(5)
            .char_limit(rules::FEEDBACK_MAX)
            .hint_text(hint);
        if form::field(ui, "", "", edit).changed() {
            draft.said = None;
        }
        draft.receive(ui.ctx());
        if pictures {
            ui.add_space(8.0);
            paste = ui_picture(ui, draft, !busy);
        }
        let ready = !busy && draft.preparing.is_none();
        let text = clean(&draft.text);
        let long = text.chars().count();
        let mut send = false;
        form::ending(ui, |ui| {
            let button = Btn::main(tr("Envoyer")).enabled(ready && long >= rules::FEEDBACK_MIN);
            send = button.show(ui);
            form::note(ui, &format!("{long} / {}", rules::FEEDBACK_MAX));
        });
        if let Some((said, bad)) = &draft.said {
            let ink = if *bad { pal().red } else { pal().green };
            ui.add(egui::Label::new(RichText::new(said).color(ink).size(14.0)).wrap());
        }
        form::note(
            ui,
            tr(
                "Le créateur de Zogmate reçoit ton texte, ta capture si tu en joins une, la version de l'application, ton pseudo et le tag de ton compte. N'y mets rien de secret.",
            ),
        );
        if paste {
            self.paste_picture(true);
        } else if send {
            let topic = draft.topic;
            let picture = draft.picture.as_ref().filter(|_| pictures);
            let picture = picture.map(|p| pack(&p.jpeg));
            let version = env!("CARGO_PKG_VERSION").to_string();
            self.click_sparks(Action::Feedback {
                topic,
                text,
                version,
                name: self.settings.nickname.trim().to_string(),
                picture,
            });
        }
    }
}

/// La capture jointe, ou de quoi en joindre une. Rend vrai pour coller celle du
/// presse-papiers.
fn ui_picture(ui: &mut egui::Ui, draft: &mut Draft, ready: bool) -> bool {
    if draft.preparing.is_some() {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(18.0));
            form::note(ui, tr("Je prépare l'image…"));
        });
        return false;
    }
    if let Some(picture) = &draft.picture {
        let room = egui::vec2(ui.available_width(), VIEW_HEIGHT);
        let image = egui::Image::new(&picture.view)
            .fit_to_exact_size(room)
            .corner_radius(12)
            .alt_text(tr("Capture jointe"));
        ui.add(image);
        ui.add_space(4.0);
        let remove = Btn::remove(tr("Retirer")).small().enabled(ready).show(ui);
        form::note(
            ui,
            tr("Vérifie que la capture ne montre rien de privé, à toi ou à tes amis."),
        );
        if remove {
            draft.picture = None;
        }
        return false;
    }
    let mut paste = false;
    ui.horizontal_wrapped(|ui| {
        let join = Btn::plain(tr("Joindre une capture")).icon(icons::IMAGE);
        if join.small().enabled(ready).show(ui)
            && let Some(path) = rfd::FileDialog::new()
                .set_title(tr("Choisir une image"))
                .add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
                .pick_file()
        {
            draft.attach(ui.ctx(), || open(path));
        }
        paste = Btn::quiet(tr("Coller")).small().enabled(ready).show(ui);
    });
    form::note(
        ui,
        tr("Utile pour montrer un problème. Tu peux aussi déposer l'image ici."),
    );
    paste
}

fn ui_mine(ui: &mut egui::Ui, feedback: &Mine) {
    let p = pal();
    let (status, ink) = match feedback.status {
        Status::New => (tr("Reçu"), p.text),
        Status::Ignored => (tr("Pas retenu"), p.dim),
        Status::Accepted => (tr("Retenu"), p.green),
        Status::Done => (tr("Traité"), p.green),
    };
    let paid: u32 = feedback.gains.iter().map(|(_, n)| n).sum();
    let hint = if paid > 0 {
        tf!("+{} Sparks", paid)
    } else {
        String::new()
    };
    let excerpt = feedback.excerpt.replace('\n', " ");
    form::row(ui, &excerpt, &hint, 130.0, |ui| {
        ui.label(super::theme::bold(status, 14.5).color(ink));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_text_is_accepted_by_the_registry() {
        assert_eq!(clean("  a\tb\r\nc\u{7}  "), "a b\nc");
    }

    #[test]
    fn any_picture_ends_up_light_enough() {
        // Du bruit : ce qui se compresse le plus mal.
        let mut n = 1_u32;
        let noise = image::RgbImage::from_fn(3000, 1700, |_, _| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [_, r, g, b] = n.to_be_bytes();
            image::Rgb([r, g, b])
        });
        let ready = prepare(noise.into()).unwrap();
        assert!(ready.jpeg.len() <= rules::PICTURE_MAX);
        assert!(zogmate_registre::feedback::unpack(&pack(&ready.jpeg)).is_some());
        assert!(ready.view.size[0] <= VIEW_SIDE as usize);
        // Une petite capture garde sa taille.
        let small = image::RgbaImage::new(640, 360);
        let ready = prepare(small.into()).unwrap();
        let sent = image::load_from_memory(&ready.jpeg).unwrap();
        assert_eq!((sent.width(), sent.height()), (640, 360));
    }

    #[test]
    fn each_reward_is_announced_once() {
        let now = 100 * rules::DAY;
        let mine = [Mine {
            n: 1,
            at: 0,
            excerpt: String::new(),
            status: Status::Done,
            gains: vec![(now - 8 * rules::DAY, 50), (now - 60, 50), (now, 100)],
        }];
        let amounts = |seen| -> Vec<u32> {
            let new = rewards(&mine, seen, now).into_iter();
            new.map(|(n, _)| n).collect()
        };
        assert_eq!(amounts(0), [50, 100]);
        assert_eq!(amounts(now - 60), [100]);
        assert!(amounts(now).is_empty());
    }
}

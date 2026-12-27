//! « Feedback » : une idée ou un problème, envoyé au registre des Sparks. Il
//! rapporte des Sparks quand il est retenu, et encore quand il est traité.

use super::App;
use super::form::{self, Btn};
use super::i18n::tr;
use super::theme::pal;
use eframe::egui::{self, RichText};
use zogmate_registre::feedback::Mine;
use zogmate_registre::rules::{self, Status, Topic};
use zogmate_registre::signed::Action;

/// Le feedback que j'écris.
pub struct Draft {
    topic: Topic,
    text: String,
    /// Ce qu'est devenu le dernier envoi, et si c'est un refus.
    pub said: Option<(String, bool)>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            topic: Topic::Idea,
            text: String::new(),
            said: None,
        }
    }
}

impl Draft {
    pub fn sent(&mut self) {
        self.text.clear();
        let thanks = tr("Merci ! Ton feedback est envoyé, tu peux le suivre plus bas.");
        self.said = Some((thanks.into(), false));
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
        let ready = !self.sparks_busy();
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
                "Le créateur de Zogmate reçoit ton texte, la version de l'application et le tag de ton compte. N'y mets rien de secret.",
            ),
        );
        if send {
            let topic = draft.topic;
            let version = env!("CARGO_PKG_VERSION").to_string();
            self.click_sparks(Action::Feedback {
                topic,
                text,
                version,
            });
        }
    }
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

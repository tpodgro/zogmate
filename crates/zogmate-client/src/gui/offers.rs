//! Un serveur hébergé par Zogmate : la demande, l'attente, puis l'entrée.
//!
//! La demande part au registre, signée par mon identité. La clé d'administrateur
//! revient par le même chemin, sert toute seule à l'arrivée, puis s'efface du
//! registre.

use super::form::{self, Btn};
use super::i18n::tr;
use super::icons;
use super::{App, Page, plain, sparks, theme};
use eframe::egui;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zogmate_proto::{ClientMsg, Role};
use zogmate_registre::offers::{ABOUT_MAX, ABOUT_MIN, NAME_MAX, PEOPLE_MAX};
use zogmate_registre::offers::{Seen, Standing, Wish};
use zogmate_registre::signed::Action;

/// Une réponse se lit dans les dix minutes.
const WAIT: Duration = Duration::from_secs(600);
/// Plus souvent quand on regarde la page.
const LOOK: Duration = Duration::from_secs(30);

type Line = (mpsc::Sender<Action>, mpsc::Receiver<Result<Seen, String>>);

#[derive(Default)]
pub(super) struct Offers {
    line: Option<Line>,
    seen: Option<Seen>,
    asked_at: Option<Instant>,
    /// Une demande faite d'un clic est en route.
    busy: bool,
    error: String,
    name: Option<String>,
    people: String,
    about: String,
    /// « Plus tard », jusqu'au prochain lancement.
    later: bool,
    /// La clé est partie vers le serveur.
    tried: bool,
    /// Le registre peut l'oublier.
    took: bool,
}

/// Ce que la personne a choisi dans la page.
enum Out {
    Ask(Wish),
    Cancel,
    Enter(String),
}

fn worker(ctx: egui::Context) -> Line {
    let (tx, todo) = mpsc::channel::<Action>();
    let (done, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let agent = sparks::agent();
        let mut ahead = 0;
        for action in todo {
            if done.send(sparks::ask(&agent, &mut ahead, &action)).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    (tx, rx)
}

fn refusal(code: &str) -> &'static str {
    match code {
        "offer_full" => tr("Il ne reste plus de place."),
        "offer_already" => tr("Tu as déjà une demande en cours."),
        "too_many" => tr("Trop de demandes aujourd'hui. Réessaie demain."),
        "bad_request" => tr("Le registre n'a pas accepté ce texte. Écris-le plus simplement."),
        _ => tr("Le registre ne répond pas. Réessaie dans un moment."),
    }
}

/// Le texte tient sur une ligne, sans guillemets droits ni barre inverse.
fn clean(text: &str) -> String {
    let soft = text.replace('"', "'").replace('\\', "/");
    soft.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Ce qui reste d'un nombre de personnes tapé : des chiffres, et le plafond
/// au-delà.
fn people(text: &str) -> String {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    match digits.parse::<u16>() {
        Ok(n) => n.min(PEOPLE_MAX).to_string(),
        Err(_) => String::new(),
    }
}

/// La demande, si tout est rempli.
fn wish(name: &str, people: &str, about: &str, nickname: &str) -> Option<Wish> {
    let people = people.trim().parse().ok()?;
    let (name, about) = (clean(name), clean(about));
    let ok = !name.is_empty()
        && name.chars().count() <= NAME_MAX
        && (1..=PEOPLE_MAX).contains(&people)
        && (ABOUT_MIN..=ABOUT_MAX).contains(&about.chars().count());
    ok.then(|| Wish {
        name,
        people,
        about,
        nickname: clean(nickname),
    })
}

impl Offers {
    fn mine(&self) -> Option<&(String, Standing)> {
        self.seen.as_ref()?.mine.as_ref()
    }

    /// Mon serveur m'attend : son nom, son adresse et sa clé.
    fn ready(&self) -> Option<(&str, &str, &str)> {
        match self.mine()? {
            (name, Standing::Ready { address, key }) => Some((name, address, key.as_deref()?)),
            _ => None,
        }
    }
}

impl App {
    fn ask_offer(&mut self, action: Action) {
        let ctx = &self.ctx;
        let line = (self.offers.line).get_or_insert_with(|| worker(ctx.clone()));
        let _ = line.0.send(action);
        self.offers.asked_at = Some(Instant::now());
    }

    fn refresh_offer(&mut self, every: Duration) {
        let last = self.offers.asked_at;
        if last.is_none_or(|t| t.elapsed() >= every) {
            self.ask_offer(Action::Offer);
        }
    }

    pub(super) fn offers_tick(&mut self, ctx: &egui::Context) {
        while let Some(reply) = (self.offers.line.as_ref()).and_then(|(_, rx)| rx.try_recv().ok()) {
            self.offer_answer(reply);
        }
        if self.settings.offer_asked {
            self.refresh_offer(WAIT);
            ctx.request_repaint_after(WAIT);
        }
        self.take_offer();
        self.ui_offer_ready(ctx);
    }

    fn offer_answer(&mut self, reply: Result<Seen, String>) {
        let clicked = std::mem::take(&mut self.offers.busy);
        let seen = match reply {
            Ok(seen) => seen,
            // Une vérification perdue se refera toute seule.
            Err(code) => {
                if clicked {
                    self.offers.error = refusal(&code).into();
                }
                return;
            }
        };
        self.offers.error.clear();
        let asked = match &seen.mine {
            Some((_, Standing::Waiting)) => true,
            Some((_, Standing::Ready { key, .. })) => key.is_some(),
            _ => false,
        };
        if let Some((name, Standing::Refused)) = &seen.mine
            && self.settings.offer_asked
        {
            let text = tf!("Ta demande pour « {} » n'a pas été retenue.", name);
            self.toast(text, false);
        }
        if self.settings.offer_asked != asked {
            self.settings.offer_asked = asked;
            self.settings.save();
        }
        self.offers.seen = Some(seen);
    }

    /// Sur le serveur reçu, la clé sert toute seule. Une fois administrateur, le
    /// registre l'oublie.
    fn take_offer(&mut self) {
        let Some((_, address, key)) = self.offers.ready() else {
            return;
        };
        let Some(v) = &self.view else {
            self.offers.tried = false;
            return;
        };
        if self.offers.took || v.address != address {
            return;
        }
        if v.my_role() == Role::Admin {
            self.offers.took = true;
            self.ask_offer(Action::TookServer);
        } else if !self.offers.tried {
            let key = key.to_string();
            self.offers.tried = true;
            self.send(ClientMsg::UsePrivilegeKey { key });
        }
    }

    fn enter_offer(&mut self, ctx: &egui::Context, address: String) {
        self.welcome = None;
        self.disconnect();
        self.page = Page::Home;
        self.form_server = address;
        self.form_password.clear();
        self.connect(ctx);
    }

    /// « Ton serveur est prêt », une fois par lancement.
    fn ui_offer_ready(&mut self, ctx: &egui::Context) {
        let Some((name, address, _)) = self.offers.ready() else {
            return;
        };
        let (title, address) = (tf!("« {} » est prêt", name), address.to_string());
        if self.offers.later || self.welcome.is_some() || self.calibrate.is_some() {
            return;
        }
        let hint = tr("Zogmate l'héberge pour toi. En entrant, tu en deviens l'administrateur.");
        let (mut enter, mut later) = (false, false);
        let open = form::dialog(ctx, "serveur-offert", 460.0, &title, hint, |ui| {
            form::ending(ui, |ui| {
                enter = Btn::main(tr("Entrer")).show(ui);
                later = Btn::quiet(tr("Plus tard")).show(ui);
            });
        });
        self.offers.later = enter || later || !open;
        if enter {
            self.enter_offer(ctx, address);
        }
    }

    /// Où en est l'offre, en une ligne. Rien sans place ni demande : elle
    /// n'existe pas.
    pub(super) fn offer_line(&mut self, ctx: &egui::Context) -> Option<String> {
        if !sparks::live() || (self.settings.sparks_off && !self.settings.offer_asked) {
            return None;
        }
        self.refresh_offer(LOOK);
        ctx.request_repaint_after(LOOK);
        let seen = self.offers.seen.as_ref()?;
        let known = matches!(&seen.mine, Some((_, s)) if *s != Standing::Refused);
        if seen.left == 0 && !known {
            return None;
        }
        Some(match (&seen.mine, seen.left) {
            (Some((_, Standing::Waiting)), _) => tr("Ta demande attend une réponse.").to_string(),
            (Some((_, Standing::Ready { .. })), _) => tr("Le tien est prêt.").to_string(),
            (_, 1) => {
                tr("Gratuit pendant l'alpha, allumé jour et nuit. Il reste une place.").into()
            }
            (_, n) => tf!(
                "Gratuit pendant l'alpha, allumé jour et nuit. Il reste {} places.",
                n
            ),
        })
    }

    /// Sur la page « Ton serveur » : la même offre, pour qui a déjà le sien.
    /// Renvoie vrai quand on clique dessus.
    pub(super) fn ui_offer_card(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(places) = self.offer_line(ui.ctx()) else {
            return false;
        };
        ui.add_space(20.0);
        form::choice(ui, icons::SERVER, tr("Hébergé par Zogmate"), &places, None)
    }

    /// Le choix entre son PC et Zogmate. Renvoie vrai quand la suite de la page
    /// est celle de l'offre.
    pub(super) fn ui_offer_choice(&mut self, ui: &mut egui::Ui, hosted: &mut bool) -> bool {
        let Some(places) = self.offer_line(ui.ctx()) else {
            return false;
        };
        ui.label(theme::title(tr("Il tourne")));
        let here = tr("Tant que Zogmate est ouvert.");
        if form::choice(ui, icons::FIRE, tr("Sur ton PC"), here, Some(!*hosted)) {
            *hosted = false;
        }
        let title = tr("Hébergé par Zogmate");
        if form::choice(ui, icons::SERVER, title, &places, Some(*hosted)) {
            *hosted = true;
        }
        *hosted
    }

    /// La demande, ou où elle en est. Renvoie vrai pour revenir en arrière.
    pub(super) fn ui_offer(&mut self, ui: &mut egui::Ui, draft: &str) -> bool {
        let mut back = false;
        let mut out = None;
        let busy = self.offers.busy;
        match self.offers.mine().cloned() {
            Some((name, Standing::Waiting)) => {
                form::heading(
                    ui,
                    tr("Demande envoyée"),
                    &tf!(
                        "« {} » attend une réponse. Zogmate te préviendra ici, tu peux fermer cette page.",
                        name
                    ),
                );
                form::ending(ui, |ui| {
                    back = Btn::main(tr("D'accord")).show(ui);
                    if (Btn::quiet(tr("Retirer ma demande")).enabled(!busy)).show(ui) {
                        out = Some(Out::Cancel);
                    }
                });
            }
            Some((name, Standing::Ready { address, .. })) => {
                let title = tf!("« {} » est prêt", name);
                form::heading(ui, &title, &address);
                form::ending(ui, |ui| {
                    if Btn::main(tr("Entrer")).show(ui) {
                        out = Some(Out::Enter(address));
                    }
                    back = Btn::quiet(tr("Retour")).show(ui);
                });
            }
            refused => {
                if refused.is_some() {
                    let text = tr(
                        "Ta dernière demande n'a pas été retenue. Tu peux en envoyer une autre.",
                    );
                    form::note(ui, text);
                }
                let o = &mut self.offers;
                let name = o.name.get_or_insert_with(|| draft.to_string());
                let edit = egui::TextEdit::singleline(name).char_limit(NAME_MAX);
                form::field(ui, tr("Nom"), "", edit);
                let edit = egui::TextEdit::singleline(&mut o.people).char_limit(3);
                let label = tf!("Combien serez-vous ? {} au plus", PEOPLE_MAX);
                form::field(ui, &label, "", edit.hint_text("10"));
                o.people = people(&o.people);
                let edit = egui::TextEdit::multiline(&mut o.about)
                    .desired_rows(2)
                    .char_limit(ABOUT_MAX)
                    .hint_text(tr(
                        "On joue ensemble le soir, et on cherche un coin à nous.",
                    ));
                form::field(ui, tr("Ton groupe, en une phrase"), &o.error, edit);
                form::note(
                    ui,
                    tr(
                        "Zogmate reçoit ce que tu écris ici, ton pseudo et ton identité, et répond à la main. En envoyant ta demande, tu acceptes qu'un serveur qui sert à harceler ou à partager des contenus illégaux soit coupé, et que l'offre puisse s'arrêter après l'alpha.",
                    ),
                );
                let ready = wish(
                    o.name.as_deref().unwrap_or_default(),
                    &o.people,
                    &o.about,
                    &self.settings.nickname,
                );
                form::ending(ui, |ui| {
                    let on = ready.is_some() && !busy;
                    if Btn::main(tr("Envoyer ma demande")).enabled(on).show(ui) {
                        out = ready.map(Out::Ask);
                    }
                    back = Btn::quiet(tr("Retour")).show(ui);
                });
            }
        }
        match out {
            Some(Out::Enter(address)) => {
                let ctx = ui.ctx().clone();
                self.enter_offer(&ctx, plain::find_address(&address));
            }
            Some(Out::Ask(wish)) => {
                self.offers.busy = true;
                self.ask_offer(Action::AskServer(wish));
            }
            Some(Out::Cancel) => {
                self.offers.busy = true;
                self.ask_offer(Action::CancelServer);
            }
            None => {}
        }
        back
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_stay_under_the_cap() {
        for (typed, kept) in [("999", "50"), ("50", "50"), ("8a", "8"), ("-", "")] {
            assert_eq!(people(typed), kept);
        }
    }

    #[test]
    fn a_wish_is_complete_and_plain() {
        let about = "On joue\nle \"soir\" ensemble.";
        let w = wish(" Les  potes ", "8", about, "Zoé").unwrap();
        assert_eq!(w.name, "Les potes");
        assert_eq!(w.about, "On joue le 'soir' ensemble.");
        for (name, people, about) in [
            ("", "8", about),
            ("A", "0", about),
            ("A", "huit", about),
            ("A", "8", "court"),
        ] {
            assert!(wish(name, people, about, "Zoé").is_none());
        }
    }
}

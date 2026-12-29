//! Un droit refusé à Windows, souvent par réflexe, se rattrape ici : on dit ce
//! que ça empêche, on ouvre le bon réglage, et tout repart dès qu'il est rendu.

use super::alerts::Go;
use super::form::{self, Btn};
use super::i18n::tr;
use super::theme::{bold, pal};
use super::{App, Dialog, icons, prefs};
use eframe::egui;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zogmate_client::access::{self, Access, What};
use zogmate_client::update;

/// Pendant qu'on règle ça dans Windows, puis le reste du temps.
const SOON: Duration = Duration::from_secs(1);
const LATER: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(super) struct Consent {
    pub mic: Access,
    pub camera: Access,
    pub guests: Access,
    /// Ce qu'on explique en ce moment.
    pub card: Option<What>,
    /// On a prévenu que Windows allait demander le micro.
    pub told: bool,
    /// Le refus du micro a déjà été expliqué sur ce serveur.
    seen: bool,
    /// « Écouter seulement » a coupé mon micro : il revient avec le droit.
    muted: bool,
    asked: Option<mpsc::Receiver<(What, Access)>>,
    looked: Option<Instant>,
}

impl Consent {
    pub fn of(&self, what: What) -> Access {
        match what {
            What::Mic => self.mic,
            What::Camera => self.camera,
            What::Guests => self.guests,
        }
    }

    /// Le refus est connu : inutile de l'expliquer encore en arrivant.
    pub fn explained(&mut self) {
        self.seen = true;
    }
}

pub(super) enum Out {
    Open,
    Retry,
    Without,
}

fn words(what: What) -> (&'static str, &'static str) {
    match what {
        What::Mic => (
            tr("Windows bloque ton micro"),
            tr(
                "Tu peux écouter et écrire, mais personne ne t'entend. L'accès a été refusé à Zogmate, souvent d'un clic trop rapide. Ça se corrige en quelques secondes, sans rien réinstaller.",
            ),
        ),
        What::Camera => (
            tr("Windows bloque ta webcam"),
            tr(
                "Personne ne peut te voir : l'accès à la caméra a été refusé à Zogmate. Ça se corrige en quelques secondes, sans rien réinstaller.",
            ),
        ),
        What::Guests => (
            tr("Windows bloque tes amis"),
            tr(
                "Ton serveur est allumé, mais le pare-feu de Windows refuse ceux qui veulent entrer. Il l'a demandé au premier démarrage, et la réponse a été non.",
            ),
        ),
    }
}

fn steps(what: What) -> [&'static str; 3] {
    if what == What::Guests {
        return [
            tr(
                "Clique sur le bouton ci-dessous, puis sur « Modifier les paramètres » dans la fenêtre de Windows.",
            ),
            tr("Trouve Zogmate dans la liste, et coche sa case ainsi que « Privé » et « Public »."),
            tr("Valide avec OK, puis reviens ici : Zogmate s'en rend compte tout seul."),
        ];
    }
    let own = update::kind() == update::Kind::Store;
    [
        tr("Clique sur le bouton ci-dessous, puis active les interrupteurs en haut de la page."),
        if own {
            tr("Plus bas, dans la liste des applications, active « Zogmate ».")
        } else {
            tr(
                "Plus bas, active l'accès pour les applications de bureau, et pour Zogmate s'il est dans la liste.",
            )
        },
        match what {
            What::Mic => tr("Reviens ici : ton micro repart tout seul."),
            _ => tr("Reviens ici, puis partage ta webcam à nouveau."),
        },
    ]
}

/// Les étapes et les boutons, dans une fenêtre ou dans le premier lancement.
fn repair(ui: &mut egui::Ui, what: What) -> Option<Out> {
    let mut out = None;
    form::steps(ui, &steps(what));
    form::ending(ui, |ui| {
        if Btn::main(tr("Ouvrir les réglages")).show(ui) {
            out = Some(Out::Open);
        }
        let without = match what {
            What::Mic => tr("Continuer sans micro"),
            _ => tr("Plus tard"),
        };
        if Btn::quiet(without).show(ui) {
            out = Some(Out::Without);
        }
    });
    out
}

/// À la place du test du micro, tant que Windows ne le donne pas. `told` : on a
/// déjà prévenu, et Windows pose sa question en ce moment.
pub(super) fn mic_page(ui: &mut egui::Ui, state: Access, told: bool) -> Option<Out> {
    if state == Access::Refused {
        let (title, text) = words(What::Mic);
        form::subject(ui, title, text, false);
        return repair(ui, What::Mic);
    }
    let mut out = None;
    let text = if told {
        tr(
            "Windows te pose la question en ce moment. Réponds « Oui » : sans cela, personne ne t'entendra.",
        )
    } else {
        tr(
            "Windows va te demander si Zogmate peut utiliser ton micro. Réponds « Oui » : si tu réponds « Non », personne ne t'entendra, et Windows ne reposera pas la question.",
        )
    };
    form::subject(ui, tr("Autorise ton micro"), text, false);
    form::note(
        ui,
        tr("Rien n'est enregistré, et tu coupes ton micro quand tu veux."),
    );
    form::ending(ui, |ui| {
        let label = if told {
            tr("Réessayer")
        } else {
            tr("Continuer")
        };
        if Btn::main(label).show(ui) {
            out = Some(Out::Retry);
        }
        if Btn::quiet(tr("Plus tard")).show(ui) {
            out = Some(Out::Without);
        }
    });
    out
}

impl App {
    /// Relit ce que Windows permet, seulement quand ça sert.
    pub(super) fn consent_tick(&mut self, ctx: &egui::Context) {
        let live = self.session.is_some() && self.trial.is_none();
        if !live {
            self.consent.seen &= self.welcome.is_some() || self.connecting;
        }
        let mut news = Vec::new();
        if let Some(rx) = &self.consent.asked {
            loop {
                match rx.try_recv() {
                    Ok(one) => news.push(one),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.consent.asked = None;
                        break;
                    }
                }
            }
        }
        for (what, state) in news {
            self.learn(what, state);
        }

        let hosting = self.hostings.iter().any(|h| h.running().is_some());
        let mic = live || self.calibrate.is_some() || self.on_voice_page();
        let camera = self.stage.picking() || self.on_voice_page();
        let shown = self.consent.card;
        let wanted: Vec<What> = [
            (What::Mic, mic),
            (What::Camera, camera),
            (What::Guests, hosting),
        ]
        .into_iter()
        .filter(|(what, on)| *on || shown == Some(*what))
        .map(|(what, _)| what)
        .collect();
        if wanted.is_empty() {
            self.consent.looked = None;
            return;
        }
        let waiting = shown.is_some()
            || self.calibrate.is_some()
            // Le serveur s'allume : Windows pose sa question à ce moment-là.
            || self.welcome.is_some() && hosting
            || (wanted.iter())
                .any(|w| matches!(self.consent.of(*w), Access::Ask | Access::Refused));
        let pause = if waiting { SOON } else { LATER };
        let due = (self.consent.looked).is_none_or(|t| t.elapsed() >= pause);
        if due && self.consent.asked.is_none() {
            self.consent.looked = Some(Instant::now());
            let (tx, rx) = mpsc::channel();
            self.consent.asked = Some(rx);
            let ctx = ctx.clone();
            let look = move || {
                for what in wanted {
                    let _ = tx.send((what, access::of(what)));
                }
                drop(tx);
                ctx.request_repaint();
            };
            let _ = std::thread::Builder::new()
                .name("zog-droits".into())
                .spawn(look);
        }
        if waiting {
            ctx.request_repaint_after(SOON);
        }

        let free = matches!(self.dialog, Dialog::None)
            && self.rules_due.is_none()
            && self.calibrate.is_none()
            && self.welcome.is_none();
        let deaf = self.controls.muted.load(Ordering::Relaxed);
        if live && free && !deaf && self.view.is_some() && !self.consent.seen {
            self.mic_refused();
        }
    }

    /// Explique le refus du micro, si c'en est un.
    fn mic_refused(&mut self) {
        if self.consent.mic == Access::Refused {
            self.consent.seen = true;
            self.consent.card = Some(What::Mic);
        }
    }

    fn learn(&mut self, what: What, state: Access) {
        let before = self.consent.of(what);
        match what {
            What::Mic => self.consent.mic = state,
            What::Camera => self.consent.camera = state,
            What::Guests => self.consent.guests = state,
        }
        if before == state {
            return;
        }
        tracing::info!("autorisation de Windows, {what:?} : {before:?} -> {state:?}");
        if state != Access::Allowed || !matches!(before, Access::Ask | Access::Refused) {
            return;
        }
        if self.consent.card == Some(what) {
            self.consent.card = None;
        }
        match what {
            What::Mic => {
                access::mic_granted();
                if std::mem::take(&mut self.consent.muted)
                    && self.controls.muted.load(Ordering::Relaxed)
                {
                    self.controls.toggle_muted();
                    self.sync_state();
                }
                if let Some(simple) = self.calibrating() {
                    self.open_calibration(simple);
                } else if before == Access::Refused {
                    self.toast_to(
                        tr("Ton micro marche : on t'entend."),
                        false,
                        Go::Settings(super::prefs::VOICE),
                    );
                }
            }
            What::Camera => self.toast_to(
                tr("Ta webcam est autorisée."),
                false,
                Go::Settings(super::prefs::VOICE),
            ),
            What::Guests => self.toast(tr("Windows laisse entrer tes amis."), false),
        }
    }

    /// Le micro ne s'ouvre pas : est-ce Windows qui le refuse, ou qui pose la
    /// question ? Demandé tout de suite, pour ne pas montrer d'erreur obscure.
    pub(super) fn mic_held_back(&mut self) -> bool {
        // À part : COM traiterait les messages de la fenêtre.
        let state = std::thread::spawn(|| access::of(What::Mic)).join();
        let state = state.unwrap_or_default();
        self.learn(What::Mic, state);
        matches!(state, Access::Ask | Access::Refused)
    }

    /// Le micro vient d'être rallumé alors que Windows le bloque.
    pub(super) fn mic_wanted(&mut self) {
        self.consent.muted = false;
        if !self.controls.muted.load(Ordering::Relaxed) && self.session.is_some() {
            self.mic_refused();
        }
    }

    pub(super) fn open_consent(&mut self, what: What) {
        if let Err(e) = access::open_settings(what) {
            tracing::warn!("réglages de Windows : {e}");
            self.toast(
                tr(
                    "Windows n'a pas ouvert ses réglages. Ouvre-les depuis le menu Démarrer, puis « Confidentialité et sécurité ».",
                ),
                true,
            );
        }
    }

    pub(super) fn ui_consent(&mut self, ctx: &egui::Context) {
        let Some(what) = self.consent.card else {
            return;
        };
        let (title, text) = words(what);
        let mut out = None;
        let open = form::dialog(ctx, "autorisation", 540.0, title, text, |ui| {
            out = repair(ui, what);
        });
        match out {
            Some(Out::Open) => self.open_consent(what),
            // Micro coupé pour de bon : les autres voient pourquoi je me tais.
            Some(Out::Without) => {
                self.consent.card = None;
                let muted = self.controls.muted.load(Ordering::Relaxed);
                if what == What::Mic && self.session.is_some() && !muted {
                    self.controls.toggle_muted();
                    self.sync_state();
                    self.consent.muted = true;
                }
            }
            _ if !open => self.consent.card = None,
            _ => {}
        }
    }

    /// Un rappel tant que je parle dans le vide.
    pub(super) fn ui_consent_banner(&mut self, ui: &mut egui::Ui) {
        let muted = self.controls.muted.load(Ordering::Relaxed);
        if self.trial.is_some() || muted || self.consent.mic != Access::Refused {
            return;
        }
        let text = tr("Personne ne t'entend : Windows bloque ton micro.");
        if form::banner(ui, icons::MIC_OFF, text, tr("Réactiver")) {
            self.consent.card = Some(What::Mic);
        }
    }

    /// Dans les réglages : ce que Windows permet, et de quoi changer d'avis.
    pub(super) fn ui_consent_rows(&mut self, ui: &mut egui::Ui) {
        let rows = [
            (What::Mic, tr("Accès au micro")),
            (What::Camera, tr("Accès à la webcam")),
            (What::Guests, tr("Accès de tes amis à ton serveur")),
        ];
        let known = |w: &What| self.consent.of(*w) != Access::Unknown;
        if !rows.iter().any(|(w, _)| known(w)) {
            return;
        }
        let mut fix = None;
        form::group(ui, tr(prefs::CONSENT), |ui| {
            for (what, label) in rows.iter().filter(|(w, _)| known(w)) {
                let state = self.consent.of(*what);
                let hint = match (state, what) {
                    (Access::Refused, What::Mic) => tr("Refusé : personne ne t'entend"),
                    (Access::Refused, What::Camera) => tr("Refusé : personne ne peut te voir"),
                    (Access::Refused, _) => tr("Refusé : personne ne peut entrer"),
                    (Access::Ask, _) => tr("Windows te le demandera. Réponds « Oui »"),
                    _ => "",
                };
                form::row(ui, label, hint, 200.0, |ui| match state {
                    Access::Refused => {
                        if Btn::main(tr("Réactiver")).small().show(ui) {
                            fix = Some(*what);
                        }
                    }
                    Access::Allowed => {
                        ui.label(bold(tr("Autorisé"), 14.0).color(pal().green));
                    }
                    _ => {}
                });
            }
        });
        if fix.is_some() {
            self.consent.card = fix;
        }
    }
}

//! L'historique de mes Sparks : ce que j'ai gagné, reçu, envoyé, dépensé et misé.
//! Le registre le garde ; l'application le demande quand la fenêtre s'ouvre.

use super::cards::{day_name, local};
use super::form::{self, Btn};
use super::i18n::tr;
use super::sparks::{VEILED, present_name, reason};
use super::theme::{self, pal};
use super::{App, capitalize};
use eframe::egui;
use zogmate_registre::moves::{KEPT, Kind, Move, What};
use zogmate_registre::rules::Item;
use zogmate_registre::signed::Action;

/// Lignes montrées d'un coup.
const PAGE: usize = 60;

#[derive(Default)]
pub struct History {
    open: bool,
    /// Du plus ancien au plus récent. Rien : pas encore reçu.
    moves: Option<Vec<Move>>,
    /// Une demande attend sa réponse.
    asked: bool,
    failed: bool,
    /// Rien : toutes les familles.
    kind: Option<Kind>,
    shown: usize,
}

impl History {
    pub fn fill(&mut self, moves: Vec<Move>) {
        self.moves = Some(moves);
        (self.asked, self.failed) = (false, false);
    }

    pub fn fail(&mut self) {
        (self.asked, self.failed) = (false, true);
    }
}

pub(super) fn names(items: &[Item]) -> String {
    let names: Vec<_> = items.iter().map(|i| present_name(*i)).collect();
    capitalize(&names.join(", "))
}

impl App {
    /// Ce qui s'est passé, et une précision quand il y en a une.
    fn move_text(&self, what: &What) -> (String, String) {
        let plain = |text: &str| (text.to_string(), String::new());
        match what {
            What::Gain(gain) => (capitalize(reason(*gain)), String::new()),
            What::Season => plain(tr("Un palier de la saison")),
            What::Feedback => plain(tr("Ton feedback a compté")),
            What::Code => (capitalize(tr("code cadeau")), String::new()),
            What::Adjusted => plain(tr("Correction de l'administrateur")),
            What::Received(from) if from.is_empty() => plain(tr("Reçu d'un compte effacé")),
            What::Received(from) => (tf!("Reçu de {}", self.name_of(from)), String::new()),
            What::Sent(to) => (tf!("Envoyé à {}", self.name_of(to)), String::new()),
            What::Offered { to, items } => (tf!("Cadeau pour {}", self.name_of(to)), names(items)),
            What::Bought(item) => (names(&[*item]), tr("Achat").to_string()),
            What::Returned(items) => (names(items), tr("Remboursement").to_string()),
            What::Bet => plain(tr("Mise dans une partie")),
            What::Won => plain(tr("Partie gagnée")),
            What::Refunded => plain(tr("Mise rendue")),
            What::CashedOut => plain(tr("Repris en quittant la table")),
            What::Unknown => plain(tr("Autre chose : mets Zogmate à jour pour le savoir")),
        }
    }

    /// Sur la page Sparks : la ligne qui ouvre l'historique.
    pub(super) fn ui_history_row(&mut self, ui: &mut egui::Ui) {
        let mut open = false;
        form::group(ui, "", |ui| {
            let hint = tr("Ce que tu as gagné, reçu, envoyé et dépensé");
            form::row(ui, tr("Historique de tes Sparks"), hint, 130.0, |ui| {
                open = Btn::plain(tr("Voir")).small().show(ui);
            });
        });
        if open {
            let history = &mut self.sparks.history;
            (history.open, history.kind, history.shown) = (true, None, PAGE);
            self.ask_history();
        }
    }

    /// Demande l'historique, une fois à la fois.
    fn ask_history(&mut self) {
        if !std::mem::replace(&mut self.sparks.history.asked, true) {
            self.sparks.history.failed = false;
            self.ask_sparks(Action::History);
        }
    }

    /// Mon solde vient de changer : la fenêtre ouverte se remet à jour.
    pub(super) fn history_moved(&mut self) {
        if self.sparks.history.open {
            self.ask_history();
        }
    }

    pub(super) fn ui_history(&mut self, ctx: &egui::Context) {
        if !self.sparks.history.open {
            return;
        }
        let title = tr("Historique de tes Sparks");
        let mut again = false;
        let open = form::dialog(ctx, "historique-sparks", 560.0, title, "", |ui| {
            // Toujours la même hauteur : les filtres ne bougent pas sous la souris.
            ui.set_min_height((ctx.screen_rect().height() - 190.0).max(160.0));
            again = self.ui_history_content(ui);
        });
        self.sparks.history.open = open;
        if again {
            self.ask_history();
        }
    }

    /// Rend `true` s'il faut redemander l'historique.
    fn ui_history_content(&mut self, ui: &mut egui::Ui) -> bool {
        if self.sparks_veiled() {
            form::note(ui, tr(VEILED));
            return false;
        }
        let history = &self.sparks.history;
        let mut again = false;
        if history.failed {
            form::note(ui, tr("L'historique n'est pas arrivé."));
            again = Btn::plain(tr("Réessayer")).small().show(ui);
        }
        let Some(moves) = &history.moves else {
            if !history.failed {
                form::note(ui, tr("Je demande ton historique…"));
            }
            return again;
        };
        let (mut kind, mut shown) = (history.kind, history.shown);
        ui.horizontal_wrapped(|ui| {
            for (this, label) in [
                (None, tr("Tout")),
                (Some(Kind::Earned), tr("Gagnés")),
                (Some(Kind::Received), tr("Reçus")),
                (Some(Kind::Sent), tr("Envoyés")),
                (Some(Kind::Spent), tr("Dépensés")),
                (Some(Kind::Played), tr("Jeux")),
            ] {
                if form::pill(ui, label, kind == this) {
                    (kind, shown) = (this, PAGE);
                }
            }
        });
        let of = |k: Kind| moves.iter().filter(move |m| m.kind() == k).count();
        let found = moves.iter().rev();
        let found: Vec<_> = found
            .filter(|m| kind.is_none_or(|k| m.kind() == k))
            .collect();
        if found.is_empty() {
            form::note(ui, tr("Rien pour l'instant."));
        }
        let day = |m: &Move| local(m.at).map(|t| t.date_naive());
        let page = &found[..shown.min(found.len())];
        for (n, moves) in page.chunk_by(|a, b| day(a) == day(b)).enumerate() {
            let title = day(moves[0]).map_or(String::new(), day_name);
            ui.push_id(n, |ui| {
                form::group(ui, &capitalize(&title), |ui| {
                    for (n, m) in moves.iter().enumerate() {
                        ui.push_id(n, |ui| self.ui_move(ui, m));
                    }
                });
            });
        }
        if found.len() > shown {
            if Btn::plain(tr("Voir plus")).small().show(ui) {
                shown += PAGE;
            }
        } else {
            // Une famille pleine a oublié ses plus vieux mouvements.
            let all = [
                Kind::Earned,
                Kind::Received,
                Kind::Sent,
                Kind::Spent,
                Kind::Played,
            ];
            let mut families = all
                .into_iter()
                .filter(|k| kind.is_none_or(|kind| kind == *k));
            if families.any(|k| of(k) >= KEPT) {
                let text = tf!("Seuls les {} derniers de chaque sorte sont gardés.", KEPT);
                form::note(ui, &text);
            }
        }
        (self.sparks.history.kind, self.sparks.history.shown) = (kind, shown);
        again
    }

    fn ui_move(&self, ui: &mut egui::Ui, m: &Move) {
        let p = pal();
        let (label, more) = self.move_text(&m.what);
        let time = local(m.at).map_or(String::new(), |t| t.format("%H:%M").to_string());
        let hint = if more.is_empty() {
            time
        } else {
            format!("{time} · {more}")
        };
        let (sign, ink) = if m.change > 0 {
            ("+", p.green)
        } else {
            ("−", p.strong)
        };
        let amount = format!("{sign}{}", m.change.unsigned_abs());
        form::slim(ui, &label, &hint, 90.0, |ui| {
            ui.label(theme::bold(amount, 14.5).color(ink));
        });
    }
}

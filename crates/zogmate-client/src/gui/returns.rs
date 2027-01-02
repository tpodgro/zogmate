//! Rendre un achat : ce que je peux encore me faire rembourser, et le signal qui dit
//! au registre qu'un objet acheté est porté pour la première fois.

use super::App;
use super::cards::{day_name, local};
use super::form::{self, Btn};
use super::i18n::tr;
use super::moves::names;
use super::sparks::VEILED;
use eframe::egui;
use std::collections::BTreeSet;
use zogmate_proto::{pokes, sparks::earned, voices};
use zogmate_registre::ledger::{Returnable, Returns};
use zogmate_registre::rules::{self, Item};
use zogmate_registre::signed::Action;

#[derive(Default)]
pub struct Desk {
    open: bool,
    /// Le premier objet de l'achat à rendre : j'ai cliqué une fois, il reste à
    /// confirmer.
    sure: Option<Item>,
    /// Portés, et le registre ne le sait pas encore. Un objet enlevé depuis y reste.
    worn: BTreeSet<Item>,
    /// Le signal est parti, sa réponse n'est pas arrivée.
    telling: bool,
}

impl Desk {
    /// La réponse du registre au signal.
    pub fn told(&mut self, items: &[Item], heard: bool) {
        self.telling = false;
        if heard {
            self.worn.retain(|i| !items.contains(i));
        }
    }
}

/// Ce que je demande d'un clic, à côté d'un objet acheté.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Undo {
    Ask,
    Keep,
    Send,
}

/// Le dernier achat qui contient un de ces objets, s'il peut encore se rendre.
fn undoable(returns: &Returns, now: u64, wanted: impl Fn(Item) -> bool) -> Option<&Returnable> {
    let mut latest = returns.purchases.iter().rev();
    let found = latest.find(|p| now < p.until && p.items.iter().any(|i| wanted(*i)));
    found.filter(|_| returns.left > 0)
}

fn months_left(left: u32) -> String {
    match left {
        0 => tr("Tu as fait tes remboursements du mois.").into(),
        1 => tr("Encore un remboursement ce mois-ci.").into(),
        n => tf!("Encore {} remboursements ce mois-ci.", n),
    }
}

/// Cette tenue contient-elle cet objet ? Dans les deux places d'un second objet.
fn wears(skin: &[u8], item: Item) -> bool {
    earned(skin, |slot, n| (slot, n) != item) != earned(skin, |_, _| true)
}

/// Jusqu'à quand un achat se rend, avec l'heure quand c'est aujourd'hui.
fn until(purchase: &Returnable) -> String {
    let Some(end) = local(purchase.until) else {
        return String::new();
    };
    let hour = end.format("%H:%M");
    if purchase.worn {
        return tf!("Déjà porté : jusqu'à {}", hour);
    }
    tf!("Jamais porté : jusqu'au {}", day_name(end.date_naive()))
}

impl App {
    fn returns(&self) -> Option<&Returns> {
        self.sparks.state.as_ref()?.returns.as_ref()
    }

    /// Est-ce que je me sers de cet objet, ici et maintenant ?
    fn uses(&self, item: Item) -> bool {
        let s = &self.settings;
        match item.0 {
            voices::FAMILY => voices::number(&s.sound_speaker) == Some(item.1),
            pokes::FAMILY => s.poke_style == item.1,
            _ => wears(&s.skin, item),
        }
    }

    /// Un achat porté pour la première fois : le registre doit le savoir. S'il est
    /// injoignable, ce sera pour son retour.
    pub(super) fn returns_tick(&mut self) {
        let Some(returns) = self.returns() else {
            return;
        };
        let unworn = returns.purchases.iter().filter(|p| !p.worn);
        let items = unworn.flat_map(|p| p.items.iter().copied());
        let new: Vec<Item> = items.filter(|i| self.uses(*i)).collect();
        let desk = &mut self.sparks.returns;
        desk.worn.extend(new);
        if !desk.telling && !desk.worn.is_empty() {
            desk.telling = true;
            let worn = desk.worn.iter().copied().collect();
            self.ask_sparks(Action::Worn(worn));
        }
    }

    /// Cet achat vient d'être rendu. La tenue perd ses objets toute seule ; la voix et
    /// l'animation reviennent aux premières, pour ne pas compter comme portées si je
    /// les rachète.
    pub(super) fn returned(&mut self, item: Item) {
        let mut purchases = self.returns().into_iter().flat_map(|r| &r.purchases);
        let Some(purchase) = purchases.find(|p| p.items.contains(&item)).cloned() else {
            return;
        };
        for item in &purchase.items {
            if self.uses(*item) {
                match item.0 {
                    voices::FAMILY => self.settings.sound_speaker.clear(),
                    pokes::FAMILY => self.settings.poke_style = 0,
                    _ => {}
                }
            }
        }
        self.settings.save();
        let desk = &mut self.sparks.returns;
        desk.worn.retain(|i| !purchase.items.contains(i));
        desk.sure = None;
        let text = tf!("Remboursé : {} Sparks te reviennent.", purchase.price);
        self.sparks.message = Some((text, false));
    }

    /// Sur la page Sparks : la ligne qui ouvre la liste.
    pub(super) fn ui_returns_row(&mut self, ui: &mut egui::Ui) {
        let mut open = false;
        form::group(ui, "", |ui| {
            let hint = tr("Dans les 14 jours s'il n'a jamais été porté, dans l'heure s'il l'a été");
            form::row(ui, tr("Rembourser un achat"), hint, 130.0, |ui| {
                open = Btn::plain(tr("Voir")).small().show(ui);
            });
        });
        if open {
            (self.sparks.returns.open, self.sparks.returns.sure) = (true, None);
            self.sparks.message = None;
            self.refresh_sparks();
        }
    }

    pub(super) fn ui_returns(&mut self, ctx: &egui::Context) {
        if !self.sparks.returns.open {
            return;
        }
        let title = tr("Rembourser un achat");
        let open = form::dialog(ctx, "remboursement-sparks", 560.0, title, "", |ui| {
            self.ui_returns_content(ui);
        });
        self.sparks.returns.open = open;
    }

    fn ui_returns_content(&mut self, ui: &mut egui::Ui) {
        if self.sparks_veiled() {
            form::note(ui, tr(VEILED));
            return;
        }
        let Some(returns) = self.returns().cloned() else {
            form::note(ui, tr("Je demande ton solde…"));
            return;
        };
        form::note(
            ui,
            tr(
                "Tu récupères le prix payé, et l'objet s'en va. Un pack se rend en entier. Un cadeau ne se rembourse pas.",
            ),
        );
        form::note(ui, &months_left(returns.left));
        ui.add_space(8.0);
        let now = zogmate_registre::now();
        let purchases = returns.purchases.iter().rev();
        let purchases: Vec<_> = purchases.filter(|p| now < p.until).collect();
        if purchases.is_empty() {
            form::note(ui, tr("Aucun achat à rembourser pour l'instant."));
        } else {
            let ready = returns.left > 0 && !self.sparks_busy();
            let sure = &mut self.sparks.returns.sure;
            let mut send = None;
            form::group(ui, "", |ui| {
                for (n, purchase) in purchases.into_iter().enumerate() {
                    let first = purchase.items.first().copied();
                    let hint =
                        format!("{} · {}", tf!("{} Sparks", purchase.price), until(purchase));
                    ui.push_id(n, |ui| {
                        form::row(ui, &names(&purchase.items), &hint, 230.0, |ui| {
                            if *sure != first {
                                let button = Btn::plain(tr("Rembourser")).enabled(ready);
                                if button.small().show(ui) {
                                    *sure = first;
                                }
                                return;
                            }
                            // Annuler prend la place du premier bouton, comme pour
                            // effacer son compte.
                            if Btn::quiet(tr("Annuler")).small().show(ui) {
                                *sure = None;
                            }
                            let button = Btn::main(tr("Confirmer")).enabled(ready);
                            if button.small().show(ui) {
                                send = first;
                            }
                        });
                    });
                }
            });
            if let Some(item) = send {
                self.click_sparks(Action::Return(item));
            }
            // Le temps passe : un achat porté disparaît au bout de l'heure.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(20));
        }
        self.ui_sparks_message(ui);
    }

    /// L'achat de cet objet, s'il peut s'annuler.
    pub(super) fn undo_item(&self, item: Item) -> Option<Returnable> {
        undoable(self.returns()?, zogmate_registre::now(), |i| i == item).cloned()
    }

    pub(super) fn undo_voice(&self, id: &str) -> Option<Returnable> {
        self.undo_item((voices::FAMILY, voices::number(id)?))
    }

    /// Le dernier achat que montre l'atelier, à l'essai ou porté, s'il peut s'annuler.
    fn undo_fitted(&self) -> Option<Returnable> {
        let returns = self.returns()?;
        let skin = self.fitted().outfit.1;
        undoable(returns, zogmate_registre::now(), |i| wears(&skin, i)).cloned()
    }

    /// J'ai cliqué sur « Annuler l'achat », il reste à confirmer.
    fn undo_sure(&self, purchase: &Returnable) -> bool {
        let sure = self.sparks.returns.sure;
        sure.is_some() && sure == purchase.items.first().copied()
    }

    /// Ce que l'annulation me rend, au moment de la confirmer.
    pub(super) fn undo_back(&self, purchase: &Returnable) -> Option<String> {
        let sure = self.undo_sure(purchase);
        sure.then(|| tf!("Tu récupères {} Sparks.", purchase.price))
    }

    /// Pareil, avec les remboursements du mois, là où il y a la place.
    pub(super) fn undo_text(&self, purchase: &Returnable) -> Option<String> {
        let left = months_left(self.returns()?.left);
        Some(format!("{} {left}", self.undo_back(purchase)?))
    }

    /// Annuler un achat, puis le confirmer. « Garder » prend toute la place
    /// du premier bouton : un double clic ne rend rien.
    pub(super) fn undo_buttons(&self, ui: &mut egui::Ui, purchase: &Returnable) -> Option<Undo> {
        let ready = !self.sparks_busy();
        let texts = [tr("Annuler l'achat"), tr("Garder")];
        if !self.undo_sure(purchase) {
            let ask = Btn::plain(texts[0]).small().others(&texts);
            return ask.enabled(ready).show(ui).then_some(Undo::Ask);
        }
        let keep = Btn::quiet(texts[1]).small().others(&texts).show(ui);
        let send = Btn::main(tr("Rembourser")).small().enabled(ready).show(ui);
        if keep {
            return Some(Undo::Keep);
        }
        send.then_some(Undo::Send)
    }

    pub(super) fn undo(&mut self, purchase: &Returnable, undo: Undo) {
        let first = purchase.items.first().copied();
        self.sparks.returns.sure = first.filter(|_| undo == Undo::Ask);
        if let (Undo::Send, Some(item)) = (undo, first) {
            self.click_sparks(Action::Return(item));
        }
    }

    /// Je regarde autre chose : plus rien à confirmer, ni à en dire.
    pub(super) fn undo_forget(&mut self) {
        self.sparks.returns.sure = None;
        self.sparks.message = None;
    }

    /// Dans l'atelier, sous le solde : annuler l'achat de ce qu'il montre.
    pub(super) fn ui_undo_fitted(&self, ui: &mut egui::Ui) -> Option<(Returnable, Undo)> {
        let purchase = self.undo_fitted()?;
        ui.add_space(4.0);
        let text = self
            .undo_text(&purchase)
            .unwrap_or_else(|| tf!("{} : {} Sparks", names(&purchase.items), purchase.price));
        form::note(ui, &text);
        let clicked = ui.horizontal_wrapped(|ui| self.undo_buttons(ui, &purchase));
        clicked.inner.map(|undo| (purchase, undo))
    }

    /// Ce que l'atelier dit après un achat.
    pub(super) fn bought_text(&self) -> String {
        let done = tr("C'est à toi. Valide pour le porter.");
        let Some(returns) = self.returns() else {
            return done.into();
        };
        if returns.left == 0 {
            return format!("{done} {}", months_left(0));
        }
        let days = rules::RETURN_DELAY / rules::DAY;
        let terms = tf!(
            "Il se rembourse pendant {} jours si tu ne le portes pas, une heure sinon.",
            days
        );
        format!("{done} {terms}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::skin;

    #[test]
    fn an_item_counts_as_worn_in_either_place() {
        // Lunettes : 1 est gratuit, 2 non.
        assert!(wears(&[1, 0, 2], (2, 2)));
        assert!(!wears(&[1, 0, 2], (2, 3)));
        assert!(!wears(&[], (2, 2)));
        let mut armed = vec![0; skin::PLACES];
        (armed[skin::TOOL], armed[skin::TOOL_2]) = (1, 9);
        assert!(wears(&armed, (skin::TOOL as u8, 9)));
    }

    #[test]
    fn a_purchase_is_undone_while_it_can_be() {
        let bought = |items: &[Item], until| Returnable {
            items: items.to_vec(),
            price: 10,
            worn: false,
            until,
        };
        let pack = bought(&[(1, 2), (2, 2)], 50);
        let mut returns = Returns {
            left: 1,
            purchases: vec![pack.clone(), bought(&[(3, 4)], 90)],
        };
        // Un objet du pack suffit ; un objet jamais acheté ne s'annule pas.
        assert_eq!(undoable(&returns, 10, |i| i == (2, 2)), Some(&pack));
        assert_eq!(undoable(&returns, 10, |i| i == (5, 5)), None);
        // De plusieurs, le dernier acheté ; puis le délai passe.
        assert_eq!(undoable(&returns, 10, |_| true), returns.purchases.last());
        assert_eq!(undoable(&returns, 50, |i| i == (2, 2)), None);
        returns.left = 0;
        assert_eq!(undoable(&returns, 10, |_| true), None);
    }

    #[test]
    fn a_signal_without_answer_is_kept() {
        let mut desk = Desk {
            telling: true,
            worn: [(1, 2), (2, 1)].into(),
            ..Default::default()
        };
        desk.told(&[(1, 2)], false);
        assert!(!desk.telling && desk.worn.len() == 2);
        desk.told(&[(1, 2)], true);
        assert_eq!(desk.worn, [(2, 1)].into());
    }
}

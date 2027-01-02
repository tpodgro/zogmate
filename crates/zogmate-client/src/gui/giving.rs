//! Offrir un objet de l'atelier, ou un pack : un achat de plus, pour quelqu'un
//! d'autre. Ce que j'ai déjà ne s'envoie pas, et reste à moi.

use super::form::{self, Btn};
use super::i18n::tr;
use super::look::{self, Face, Stir};
use super::sparks::{self, Trying};
use super::theme::{self, pal};
use super::{App, flame::Mood, icons};
use eframe::egui::{self, Sense, pos2, vec2};
use zogmate_proto::skin as slots;
use zogmate_registre::rules;
use zogmate_registre::signed::{Action, Unlocked};

/// Un cadeau que je prépare.
pub struct Giving {
    what: Trying,
    /// Identité de la personne, vide tant qu'elle n'est pas choisie.
    to: String,
}

/// Ce que coûte ce cadeau pour quelqu'un qui a déjà `owned`, si je le sais. Rien :
/// il n'y a rien à acheter pour cette personne.
fn cost(what: Trying, owned: Option<&Unlocked>) -> Option<u32> {
    let price = |slot: usize, n: u8| {
        // Un objet de saison se gagne, il ne s'achète pas.
        let level = slots::level(slot, n).filter(|_| !slots::seasonal(slot, n));
        let theirs = owned.is_some_and(|o| o.all || o.items.contains(&(slot as u8, n)));
        let price = level.and_then(rules::price);
        price.filter(|p| *p > 0 && !theirs)
    };
    match what {
        Trying::Item(slot, n) => price(slot, n),
        Trying::Pack(n) => {
            let (_, pack) = slots::packs().get(usize::from(n).checked_sub(1)?)?;
            let missing = slots::pack_items(pack).filter_map(|(slot, n)| price(slot, n));
            let missing: u32 = missing.sum();
            (missing > 0).then(|| rules::pack_price(missing))
        }
    }
}

impl App {
    /// Le même prix, ou celui de la vitrine du jour.
    fn gift_cost(&self, what: Trying, owned: Option<&Unlocked>) -> Option<u32> {
        let full = cost(what, owned)?;
        let deal = match what {
            Trying::Item(slot, n) => self.deal((slot as u8, n)),
            Trying::Pack(_) => None,
        };
        Some(deal.unwrap_or(full))
    }

    /// Ouvre la fenêtre pour offrir à quelqu'un un objet de sa liste d'envies.
    pub(super) fn give_wish(&mut self, to: String, (slot, n): (usize, u8)) {
        if self.can_give() {
            let what = Trying::Item(slot, n);
            self.sparks.message = None;
            self.sparks.giving = Some(Giving { what, to });
        }
    }

    /// Le registre sait offrir, et mon compte est ouvert.
    pub(super) fn can_give(&self) -> bool {
        let state = self.sparks.state.as_ref();
        let sending = state.and_then(|s| s.sending.as_ref());
        !self.settings.sparks_off && sending.is_some_and(|s| s.gifts)
    }

    /// Sous l'atelier : offrir le dernier objet cliqué, à moi ou non. Toujours là,
    /// pour que rien ne bouge quand on en choisit un.
    pub(super) fn ui_give(&mut self, ui: &mut egui::Ui) {
        if !self.can_give() {
            return;
        }
        let what = self.profile.pointed.filter(|w| cost(*w, None).is_some());
        let label = match what {
            Some(Trying::Pack(_)) => tr("Offrir ce pack à quelqu'un"),
            _ => tr("Offrir cet objet à quelqu'un"),
        };
        ui.add_space(6.0);
        let button = Btn::plain(label).icon(icons::HEART).small().wide();
        let r = button.enabled(what.is_some()).ui(ui);
        let Some(what) = what else {
            r.on_hover_text(tr("Clique d'abord sur un objet qui coûte des Sparks."));
            return;
        };
        if r.clicked() {
            let to = String::new();
            self.sparks.message = None;
            self.sparks.giving = Some(Giving { what, to });
        }
    }

    /// La fenêtre qui choisit à qui l'offrir.
    pub(super) fn ui_giving(&mut self, ctx: &egui::Context) {
        let Some(mut giving) = self.sparks.giving.take() else {
            return;
        };
        if !self.can_give() {
            return;
        }
        let what = giving.what;
        let title = tf!("Offrir « {} »", tr(what.name()));
        let hint = tr("Tu l'achètes pour quelqu'un d'autre : ce que tu as déjà reste à toi.");
        let (mut give, mut cancel) = (false, false);
        let open = form::dialog(ctx, "offrir", 460.0, &title, hint, |ui| {
            self.ui_giving_stage(ui, &giving);
            (give, cancel) = self.ui_giving_choice(ui, &mut giving);
        });
        // La réponse dira si le cadeau est parti : d'ici là, rien ne se ferme.
        if (open && !cancel) || self.sparks_busy() {
            let to = giving.to.clone();
            self.sparks.giving = Some(giving);
            if give {
                let deal = match what {
                    Trying::Item(slot, n) => self.deal((slot as u8, n)),
                    Trying::Pack(_) => None,
                };
                self.click_sparks(match what {
                    Trying::Item(slot, n) if deal.is_some() => Action::Deal {
                        item: (slot as u8, n),
                        price: deal.unwrap_or(0),
                        to: Some(to),
                    },
                    Trying::Item(slot, n) => Action::Gift {
                        to,
                        item: (slot as u8, n),
                    },
                    Trying::Pack(pack) => Action::GiftPack { to, pack },
                });
            }
        } else {
            self.sparks.message = None;
        }
    }

    /// La flamme de cette personne avec son cadeau, ou la mienne tant que je ne
    /// connais pas la sienne.
    fn ui_giving_stage(&self, ui: &mut egui::Ui, giving: &Giving) {
        let size = vec2(ui.available_width(), 170.0);
        let (stage, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(stage, 16.0, pal().rail);
        let view = self.view.as_ref();
        let known = view.and_then(|v| v.clients.values().find(|c| c.identity == giving.to));
        let (name, face) = match (known, view) {
            (Some(c), Some(v)) => (&c.nickname, v.face(&c.identity)),
            _ => (&self.settings.nickname, self.my_face()),
        };
        let (shape, skin) = look::trying_on(face, giving.what);
        let face = Face {
            shape,
            skin: &skin,
            ..face
        };
        let place = (pos2(stage.center().x, stage.center().y + 6.0), 46.0);
        look::paint_with(ui, place, name, face, Mood::Calm, None, Stir::default());
    }

    /// À qui, le prix et les boutons. Rend « offrir » et « annuler ».
    fn ui_giving_choice(&mut self, ui: &mut egui::Ui, giving: &mut Giving) -> (bool, bool) {
        let what = giving.what;
        let coin = self.coin();
        let people = self.sparks_friends();
        let owned = |id: &str| {
            let v = self.view.as_ref()?;
            v.proofs.get(id).map(|(_, owned)| owned)
        };
        let wanted = |id: &str| match what {
            Trying::Item(slot, n) => self.wishes(id).contains(&(slot, n)),
            Trying::Pack(_) => false,
        };
        let label = |id: &str, name: &str| format!("{name} #{}", zogmate_proto::tag_of(id));
        let from = self.sparks.state.as_ref().and_then(|s| s.sending.as_ref());
        let wait = from.map_or(0, |s| s.from.saturating_sub(zogmate_registre::now()));
        let ready = !self.sparks_busy();
        if people.is_empty() {
            let hint = tr("Ajoute un ami, ou rejoins un serveur.");
            form::row(ui, tr("Personne à qui l'offrir"), hint, 0.0, |_| {});
        } else {
            let hint = tr("Tes amis et les personnes de ton serveur");
            form::row(ui, tr("À qui"), hint, 220.0, |ui| {
                let chosen = people.iter().find(|(id, _)| *id == giving.to);
                let chosen = chosen.map(|(id, name)| label(id, name));
                ui.add_enabled_ui(ready, |ui| {
                    egui::ComboBox::from_id_salt("offrir-a")
                        .width(200.0)
                        .selected_text(chosen.unwrap_or_else(|| tr("Choisir").to_string()))
                        .show_ui(ui, |ui| {
                            for (id, name) in &people {
                                let has = cost(what, owned(id)).is_none();
                                let mut label = label(id, name);
                                if has {
                                    label = format!("{label} · {}", tr("l'a déjà"));
                                } else if wanted(id) {
                                    label = format!("{label} · {}", tr("en a envie"));
                                }
                                ui.add_enabled_ui(!has, |ui| {
                                    ui.selectable_value(&mut giving.to, id.clone(), label);
                                });
                            }
                        });
                });
            });
        }
        // Quelqu'un parti du serveur entre-temps n'est plus dans la liste.
        let chosen = people.iter().any(|(id, _)| *id == giving.to);
        let price = self.gift_cost(what, owned(&giving.to));
        let balance = self.sparks_balance();
        let hint = match (price, balance) {
            _ if wait > 0 => tf!(
                "Possible une semaine après ton arrivée : encore {} j",
                wait.div_ceil(rules::DAY)
            ),
            (None, _) => tr("Cette personne l'a déjà.").to_string(),
            (_, None) => tr("Je demande ton solde…").to_string(),
            _ if self.sparks_veiled() => tr(sparks::VEILED).to_string(),
            (Some(p), Some(b)) if b < p => tf!("Il t'en manque {}.", p - b),
            (_, Some(b)) => tf!("Tu en as {}.", b),
        };
        ui.horizontal(|ui| {
            let (at, _) = ui.allocate_exact_size(vec2(30.0, 34.0), Sense::hover());
            sparks::paint_coin(ui, &coin, at.center(), 28.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let price = price.or_else(|| self.gift_cost(what, None)).unwrap_or(0);
                // Un pack coûte moins à qui en a déjà une partie : le registre le sait.
                let unsure = matches!(what, Trying::Pack(_)) && owned(&giving.to).is_none();
                let price = if unsure {
                    tf!("{} Sparks au plus", price)
                } else {
                    tf!("{} Sparks", price)
                };
                ui.label(theme::bold(&price, 15.0));
                form::note(ui, &hint);
            });
        });
        self.ui_sparks_message(ui);
        let enough = price.is_some_and(|p| balance.is_some_and(|b| b >= p));
        let mut done = (false, false);
        form::ending(ui, |ui| {
            let button = Btn::main(tr("Offrir")).icon(icons::HEART);
            let on = chosen && enough && wait == 0 && ready;
            done.0 = button.enabled(on).show(ui);
            done.1 = Btn::quiet(tr("Annuler")).enabled(ready).show(ui);
        });
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owning(items: Vec<(u8, u8)>) -> Unlocked {
        Unlocked {
            identity: String::new(),
            all: false,
            items,
            since: None,
            alpha: false,
            badges: vec![],
            shown: vec![],
            wishes: vec![],
        }
    }

    /// Le prix annoncé est celui du registre, pour chaque objet et chaque pack.
    #[test]
    fn the_price_shown_is_the_price_paid() {
        let shop = rules::Catalogue::builtin();
        for slot in 0..slots::SLOTS.len() {
            for n in 1..=slots::count(slot) {
                let price = shop.price((slot as u8, n)).filter(|p| *p > 0);
                assert_eq!(cost(Trying::Item(slot, n), None), price, "{slot} {n}");
            }
        }
        for n in (1..).take(slots::packs().len()) {
            let items = shop.pack(n).unwrap().iter();
            let full = items.filter_map(|i| shop.price(*i)).sum();
            let price = (full > 0).then(|| rules::pack_price(full));
            assert_eq!(cost(Trying::Pack(n), None), price, "{n}");
        }
        assert_eq!(cost(Trying::Pack(0), None), None);
    }

    #[test]
    fn nothing_to_give_to_someone_who_has_it() {
        // Lunettes : 1 est gratuit, 2 non.
        let glasses = Trying::Item(2, 2);
        assert!(cost(glasses, Some(&owning(vec![]))).is_some());
        assert_eq!(cost(glasses, Some(&owning(vec![(2, 2)]))), None);
        assert_eq!(cost(Trying::Item(2, 1), None), None);
        let mut all = owning(vec![]);
        all.all = true;
        assert_eq!(cost(glasses, Some(&all)), None);
        assert_eq!(cost(Trying::Pack(1), Some(&all)), None);
        // Un pack coûte moins à qui en a déjà une partie. Certains sont gratuits.
        let packs = (1..).zip(slots::packs());
        let mut sold = packs.filter(|(n, _)| cost(Trying::Pack(*n), None).is_some());
        let (pack, (_, items)) = sold.next().unwrap();
        let mut paid = slots::pack_items(items);
        let paid = paid.find(|(slot, n)| cost(Trying::Item(*slot, *n), None).is_some());
        let (slot, n) = paid.unwrap();
        let some = owning(vec![(slot as u8, n)]);
        let full = cost(Trying::Pack(pack), None);
        assert!(cost(Trying::Pack(pack), Some(&some)) < full);
    }
}

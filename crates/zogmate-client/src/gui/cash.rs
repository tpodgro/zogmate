//! Le cashgame, les recaves et les règles d'une partie de poker : ce qu'on
//! apporte à la table, ce qu'on y gagne, et ce que le registre doit en savoir.

use super::alerts::Go;
use super::form::{self, Btn};
use super::games::Play;
use super::i18n::tr;
use super::poker::amount;
use super::theme::{self, pal};
use super::{App, blaze, motion, player, sparks};
use eframe::egui::{self, Color32};
use std::time::{Duration, Instant};
use zogmate_proto::games::{Act, BLINDS, CHIPS, Rebuy, Setup, Table};
use zogmate_registre::pots::{Fate, Stake};
use zogmate_registre::signed::Action;

/// Des nouvelles au registre tant que je suis à la table.
const BEAT: Duration = Duration::from_secs(60);
/// Parti, je redemande mes Sparks jusqu'à les avoir.
const AGAIN: Duration = Duration::from_secs(15);
/// Connexion perdue : au-delà, le serveur ne garde plus ma place.
const LOST: Duration = Duration::from_secs(200);

type Nets = Vec<(String, i64)>;

/// Mes Sparks sur une table de cashgame, tant que le registre ne les a pas rendus.
pub struct Session {
    table: String,
    /// Les derniers comptes vus.
    hand: u32,
    nets: Nets,
    /// Le dernier envoi : après combien de coups, en partant ou non, et quand.
    said: Option<(u32, bool, Instant)>,
    lost: Option<Instant>,
}

impl Session {
    fn new(table: &str) -> Self {
        Self {
            table: table.into(),
            hand: 0,
            nets: vec![],
            said: None,
            lost: None,
        }
    }

    /// Parti, j'attends mes Sparks : ils viennent peut-être d'arriver.
    pub fn news(&mut self) {
        if matches!(self.said, Some((_, true, _))) {
            self.said = None;
        }
    }
}

impl Play {
    /// Ce que je peux encore apporter à cette table, au moins et au plus.
    fn room(&self, t: &Table) -> (u32, u32) {
        let (least, most) = self.felt.house.caves();
        let mine = t.me.map_or(0, |i| self.stack(t, i.into()));
        (least.saturating_sub(mine).max(1), most.saturating_sub(mine))
    }

    /// Les jetons d'une place, avec ceux qui arrivent.
    pub fn stack(&self, t: &Table, i: usize) -> u32 {
        let playing = match &t.stage {
            zogmate_proto::games::Stage::Poker(v) => v.hands.get(i).map_or(0, |h| h.chips),
            _ => 0,
        };
        playing + self.felt.coming.get(i).copied().unwrap_or(0)
    }
}

/// Une règle : son nom à gauche, sa valeur à droite.
fn fact(ui: &mut egui::Ui, label: &str, value: &str) {
    form::row(ui, label, "", 190.0, |ui| {
        ui.label(theme::bold(value, 14.5));
    });
}

impl App {
    /// Tient le registre au courant de mes Sparks en cashgame.
    pub(super) fn cash_tick(&mut self) {
        let play = &mut self.play;
        let table = play.table.as_deref();
        let here = table.filter(|_| play.felt.house.is_cash());
        if play.cash.is_none()
            && let Some(t) = here
            && t.me.is_some()
            && play.felt.brought > 0
            && play.cashed.as_ref() != Some(&t.id)
        {
            // Zogmate a redémarré : mes Sparks sont toujours sur la table.
            play.cash = Some(Session::new(&t.id));
        }
        let away = self.view.is_none();
        let Some(s) = &mut play.cash else { return };
        let mut leaves = true;
        match here.filter(|t| t.id == s.table) {
            Some(t) => {
                s.lost = None;
                (s.hand, s.nets) = (play.felt.hand, play.felt.nets.clone());
                leaves = t.me.is_none();
            }
            None if away => {
                // Je peux revenir : mes Sparks m'attendent un moment.
                if s.lost.get_or_insert_with(Instant::now).elapsed() < LOST {
                    return;
                }
            }
            None => {}
        }
        let every = if leaves { AGAIN } else { BEAT };
        let due = (s.said).is_none_or(|(hand, left, at)| {
            hand != s.hand || left != leaves || at.elapsed() >= every
        });
        if !due {
            return;
        }
        s.said = Some((s.hand, leaves, Instant::now()));
        let (table, hand, nets) = (s.table.clone(), s.hand, s.nets.clone());
        self.ask_sparks(if leaves {
            Action::CashOut { table, hand, nets }
        } else {
            Action::Books { table, hand, nets }
        });
    }

    /// Le registre répond à propos d'une table de cashgame.
    pub(super) fn cash_answer(&mut self, action: &Action, stake: Option<&Stake>) {
        match action {
            Action::Bring { table, .. } => {
                self.play.cash = Some(Session::new(table));
                self.play.cashed = None;
                self.play.caving = false;
            }
            Action::CashOut { table, .. } => {
                let mine = self.play.cash.as_ref().is_some_and(|s| s.table == *table);
                let done = stake.is_none_or(|s| s.fate == Fate::Cashed);
                if !mine || !done {
                    return;
                }
                self.play.cash = None;
                self.play.cashed = Some(table.clone());
                if let Some(back) = stake.map(|s| s.pot).filter(|n| *n > 0) {
                    let text = tf!("Tu quittes la table avec {} Sparks.", amount(back));
                    self.toast_to(&text, false, Go::Sparks);
                }
            }
            _ => {}
        }
    }

    /// De quoi prendre des jetons contre des Sparks.
    pub(super) fn ui_cave(&mut self, ui: &mut egui::Ui, t: &Table) {
        let (least, most) = self.play.room(t);
        let balance = self.sparks_balance();
        let Some(balance) = balance.filter(|_| sparks::live()) else {
            form::note(ui, tr("Active les Sparks dans les réglages pour miser."));
            return;
        };
        if most < least {
            form::note(ui, tr("Tu as déjà le maximum de jetons pour cette table."));
            return;
        }
        let veiled = self.sparks_veiled();
        if balance < least {
            let text = if veiled {
                tr(sparks::VEILED).to_string()
            } else {
                tf!(
                    "Tu as {} Sparks, il t'en manque {}.",
                    balance,
                    least - balance
                )
            };
            form::note(ui, &text);
            return;
        }
        if self.played_enough(least) {
            form::note(ui, tr(sparks::PLAYED));
            self.ui_sparks_message(ui);
            return;
        }
        let most = most.min(balance);
        let most = self.play_left().map_or(most, |left| most.min(left));
        let usual = self.play.felt.house.blinds().1 * 50;
        let n = self.play.cave.get_or_insert(usual);
        *n = (*n).clamp(least, most);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let width = (ui.available_width() - 200.0).clamp(80.0, 360.0);
            stake(ui, n, (least, most), width);
        });
        let n = *n;
        // Mes Sparks d'avant un changement de blindes reviennent d'abord.
        let owed = self.play.cash.as_ref().is_some_and(|s| s.table != t.id);
        let busy = self.sparks_busy() || self.play.felt.leaving || t.me.is_none() || owed;
        let label = tf!("Prendre {} jetons", amount(n));
        if Btn::main(&label).big().wide().enabled(!busy).show(ui) {
            self.click_sparks(Action::Bring {
                table: t.id.clone(),
                amount: n,
                before: self.play.felt.brought,
            });
        }
        let text = if veiled {
            tr("Un jeton vaut un Spark : tu repars avec tes jetons quand tu veux.").to_string()
        } else {
            tf!(
                "Tu as {} Sparks. Un jeton vaut un Spark : tu repars avec tes jetons quand tu veux.",
                amount(balance)
            )
        };
        form::note(ui, &text);
        self.ui_sparks_message(ui);
    }

    /// Les fenêtres ouvertes par-dessus la table : règles et recave.
    pub(super) fn ui_poker_windows(&mut self, ctx: &egui::Context, t: &Table) {
        let Setup::Poker(setup) = &t.setup else {
            return;
        };
        if self.play.caving {
            let title = tr("Prendre des jetons");
            let open = form::dialog(ctx, "cave", 460.0, title, "", |ui| self.ui_cave(ui, t));
            self.play.caving &= open;
        }
        if !self.play.rules {
            return;
        }
        let felt = &self.play.felt;
        let house = felt.house;
        let title = tr("Règles de la partie");
        let open = form::dialog(ctx, "regles-poker", 520.0, title, "", |ui| {
            if house.is_cash() {
                let (small, big) = house.blinds();
                let (least, most) = house.caves();
                form::group(ui, tr("Cashgame"), |ui| {
                    fact(ui, tr("Blindes, fixes"), &format!("{small} / {big}"));
                    let caves = tf!("{} à {} Sparks", amount(least), amount(most));
                    fact(ui, tr("Pour s'asseoir"), &caves);
                    fact(ui, tr("Valeur d'un jeton"), tr("1 Spark"));
                    fact(ui, tr("Temps pour jouer"), &format!("{} s", setup.seconds));
                });
                form::note(
                    ui,
                    tr(
                        "Chacun arrive, se recave et repart quand il veut, avec ses jetons. Arriver en cours de partie coûte une grosse blinde.",
                    ),
                );
                let mut nets: Vec<(String, i64)> = (t.seats.iter())
                    .filter_map(|s| {
                        let net = felt.nets.iter().find(|(id, _)| *id == s.identity);
                        net.map(|(_, n)| (s.name.clone(), *n))
                    })
                    .collect();
                nets.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                if !nets.is_empty() {
                    form::group(ui, tr("Depuis son arrivée"), |ui| {
                        for (name, n) in &nets {
                            let sign = if *n > 0 { "+" } else { "−" };
                            let n = amount(n.unsigned_abs().min(u32::MAX.into()) as u32);
                            fact(ui, name, &format!("{sign}{n}"));
                        }
                    });
                }
                return;
            }
            form::group(ui, tr("Ce qu'on gagne"), |ui| {
                if setup.stake == 0 {
                    fact(ui, tr("Mise"), tr("Gratuit"));
                } else {
                    let prizes = self.play.prizes(t);
                    for (n, won) in prizes.iter().enumerate() {
                        let place = match n {
                            0 => tr("Pour le vainqueur").to_string(),
                            n => tf!("Pour la place {}", n + 1),
                        };
                        fact(ui, &place, &tf!("{} Sparks", amount(*won)));
                    }
                    let stake = tf!("{} Sparks", amount(setup.stake));
                    fact(ui, tr("Mise de chacun"), &stake);
                }
                fact(ui, tr("Jetons de départ"), &amount(CHIPS));
                let rebuy = match house.rebuy {
                    0 => tr("Non").to_string(),
                    n => tf!("Jusqu'au niveau {}", n),
                };
                fact(ui, tr("Recave"), &rebuy);
                fact(ui, tr("Temps pour jouer"), &format!("{} s", setup.seconds));
            });
            if self.play.winners > 1 && setup.stake > 0 {
                let split = super::games::split_text(self.play.winners);
                form::note(
                    ui,
                    &tf!(
                        "Les derniers en jeu se partagent le pot : {}. Il y a toujours moins de gagnants que de joueurs.",
                        split
                    ),
                );
            } else {
                form::note(ui, tr("Le dernier en jeu emporte tout."));
            }
            form::group(ui, tr("Blindes"), |ui| {
                fact(
                    ui,
                    tr("Elles montent toutes les"),
                    &tf!("{} min", setup.level),
                );
                for (n, (small, big)) in BLINDS.iter().enumerate() {
                    let now = n == usize::from(felt.level).min(BLINDS.len() - 1)
                        && matches!(t.stage, zogmate_proto::games::Stage::Poker(_));
                    let ink = if now { pal().accent } else { pal().text };
                    ui.horizontal(|ui| {
                        ui.set_height(26.0);
                        let level = tf!("Niveau {}", n + 1);
                        let end = egui::Layout::right_to_left(egui::Align::Center);
                        ui.label(line(&level, now, ink));
                        ui.with_layout(end, |ui| {
                            let text = format!("{} / {}", amount(*small), amount(*big));
                            ui.label(line(&text, now, ink));
                        });
                    });
                }
                ui.add_space(8.0);
            });
        });
        self.play.rules = open;
    }

    /// Entrer dans un tournoi en cours, tant qu'on peut s'y recaver.
    pub(super) fn ui_enter(&mut self, ui: &mut egui::Ui, stake: u32) {
        let limited = stake > 0 && self.played_enough(stake);
        let rich = sparks::live() && self.sparks_balance().is_some_and(|b| b >= stake);
        if stake > 0 && (limited || !rich) {
            let text = if limited {
                tr(sparks::PLAYED).to_string()
            } else {
                tf!("Il faut {} Sparks pour rejoindre la partie.", amount(stake))
            };
            let font = egui::FontId::proportional(15.5);
            let laid = (ui.painter()).layout(text, font, theme::ON_SCENE, ui.max_rect().width());
            let at = ui.max_rect().center() - laid.size() / 2.0;
            ui.painter().galley(at, laid, theme::ON_SCENE);
            return;
        }
        let label = match stake {
            0 => tr("Rejoindre la partie").to_string(),
            n => tf!("Rejoindre : {} Sparks", amount(n)),
        };
        if Btn::main(&label).wide().show(ui) {
            self.act(Act::Join);
        }
    }

    /// Me recaver en tournoi, si c'est permis.
    pub(super) fn ui_rebuy(&mut self, ui: &mut egui::Ui, stake: u32) {
        let me = (self.play.table.as_ref())
            .and_then(|t| t.me)
            .map(usize::from);
        // Je suis arrivé en cours de partie sans avoir encore misé.
        let first = me.is_some_and(|i| self.play.felt.entries.get(i) == Some(&0));
        match self.play.felt.rebuy {
            Rebuy::No => {}
            Rebuy::Asked => {
                Btn::main(tr("On dépose ta mise…")).enabled(false).show(ui);
            }
            Rebuy::Open => {
                let limited = stake > 0 && self.played_enough(stake);
                let rich = self.sparks_balance().is_some_and(|b| b >= stake);
                let able = stake == 0 || rich && !limited;
                let label = match stake {
                    0 => tr("Se recaver").to_string(),
                    n if first => tf!("Miser {} Sparks", amount(n)),
                    n => tf!("Se recaver : {} Sparks", amount(n)),
                };
                if Btn::main(&label).enabled(able).show(ui) {
                    self.act(Act::Rebuy);
                }
                if limited {
                    form::note(ui, tr(sparks::PLAYED));
                }
            }
        }
    }
}

fn line(text: &str, strong: bool, ink: Color32) -> egui::RichText {
    if strong {
        theme::bold(text, 14.5).color(ink)
    } else {
        egui::RichText::new(text).size(14.5).color(ink)
    }
}

/// Un montant à choisir. Le curseur l'approche avec des nombres ronds ; « − » et
/// « + », la molette et les flèches vont de 1 en 1, et il s'écrit aussi.
pub fn stake(ui: &mut egui::Ui, value: &mut u32, (least, most): (u32, u32), width: f32) {
    let most = most.max(least);
    ui.spacing_mut().slider_width = width;
    let pick = egui::Slider::new(value, least..=most)
        .step_by(1.0)
        .show_value(false)
        .trailing_fill(true);
    let r = blaze::slider(ui, pick);
    if r.changed() && r.interact_pointer_pos().is_some() {
        *value = rounded(*value, (least, most), width);
    }
    let mut by = player::notches(ui, &r) as i64;
    by -= i64::from(one(ui, false));
    number(ui, value, least, most);
    by += i64::from(one(ui, true));
    *value = (i64::from(*value) + by).clamp(least.into(), most.into()) as u32;
}

/// Le nombre rond le plus proche, sans que la poignée quitte la souris : jamais
/// plus gros que ce que vaut un point du curseur.
fn rounded(value: u32, (least, most): (u32, u32), width: f32) -> u32 {
    if value == least || value == most {
        return value;
    }
    let point = f64::from(most - least) / f64::from(width.max(1.0));
    let mut step = 1;
    for next in (0..9).flat_map(|n| [1, 2, 5].map(|k| k * 10u32.pow(n))) {
        if f64::from(next) <= point {
            step = next;
        }
    }
    let near = (u64::from(value) + u64::from(step / 2)) / u64::from(step) * u64::from(step);
    near.clamp(least.into(), most.into()) as u32
}

/// « − » ou « + » : un jeton par clic, et ça défile tant qu'on reste appuyé.
fn one(ui: &mut egui::Ui, more: bool) -> bool {
    let p = pal();
    // Un simple clic serait oublié au bout de 0,8 s d'appui.
    let sense = egui::Sense::click_and_drag();
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(30.0), sense);
    let tip = match more {
        true => tr("Un de plus (reste appuyé pour continuer)"),
        false => tr("Un de moins (reste appuyé pour continuer)"),
    };
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    let lit = motion::hover(ui, &r).max(f32::from(u8::from(r.has_focus())));
    let fill = theme::mix(p.raised, p.hover, lit);
    ui.painter().circle_filled(rect.center(), 15.0, fill);
    let line = egui::Stroke::new(2.0_f32, p.strong);
    let c = rect.center();
    ui.painter().hline(c.x - 5.0..=c.x + 5.0, c.y, line);
    if more {
        ui.painter().vline(c.x, c.y - 5.0..=c.y + 5.0, line);
    }
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    // Le premier jeton part à l'appui, les suivants après un temps.
    let (now, down, pressed) = ui.input(|i| {
        let held = i.pointer.primary_down();
        (i.time, held, i.pointer.primary_pressed())
    });
    let next = r.id.with("suivant");
    if !(down && r.is_pointer_button_down_on()) {
        // Au clavier, le clic vient sans la souris.
        return r.clicked() && !ui.input(|i| i.pointer.any_released());
    }
    let due = ui.data(|d| d.get_temp::<f64>(next)).unwrap_or(f64::MAX);
    if !pressed && now < due {
        ui.ctx().request_repaint();
        return false;
    }
    let wait = if pressed { 0.4 } else { 0.045 };
    ui.data_mut(|d| d.insert_temp(next, now + wait));
    ui.ctx().request_repaint();
    true
}

/// Un nombre à écrire soi-même, dans un champ dont la largeur ne bouge pas.
pub fn number(ui: &mut egui::Ui, value: &mut u32, least: u32, most: u32) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = NUMBER;
        let edit = egui::DragValue::new(value)
            .range(least..=most.max(least))
            .speed(0.0)
            .update_while_editing(false);
        ui.add_sized(NUMBER, edit)
            .on_hover_text(tr("Clique pour écrire le montant"));
    });
}

const NUMBER: egui::Vec2 = egui::vec2(88.0, 34.0);

#[cfg(test)]
mod stake_tests {
    use super::*;

    /// Une image de plus, `at` secondes après le début.
    fn frame(ctx: &egui::Context, at: f64, events: Vec<egui::Event>, n: &mut u32) -> egui::Rect {
        let input = egui::RawInput {
            time: Some(at),
            events,
            ..Default::default()
        };
        let mut used = egui::Rect::NOTHING;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let row = ui.horizontal(|ui| stake(ui, n, (20, 5000), 200.0));
                used = row.response.rect;
            });
        });
        used
    }

    fn press(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
        let button = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(pos), button]
    }

    #[test]
    fn a_stake_moves_one_by_one() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut n = 100;
        let row = frame(&ctx, 0.0, Vec::new(), &mut n);
        let plus = egui::pos2(row.right() - 15.0, row.center().y);
        frame(&ctx, 0.1, vec![egui::Event::PointerMoved(plus)], &mut n);
        // Un appui bref : un seul jeton, au bon endroit.
        frame(&ctx, 0.2, press(plus, true), &mut n);
        frame(&ctx, 0.3, press(plus, false), &mut n);
        frame(&ctx, 0.4, Vec::new(), &mut n);
        assert_eq!(n, 101);
        // Gardé appuyé, ça défile.
        frame(&ctx, 1.0, press(plus, true), &mut n);
        for i in 1..=10 {
            frame(&ctx, 1.4 + f64::from(i) * 0.05, Vec::new(), &mut n);
        }
        frame(&ctx, 2.0, press(plus, false), &mut n);
        assert_eq!(n, 112);
        // Un cran de molette sur le curseur.
        let slider = egui::pos2(row.left() + 100.0, row.center().y);
        frame(&ctx, 2.1, vec![egui::Event::PointerMoved(slider)], &mut n);
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -1.0),
            modifiers: Default::default(),
        };
        frame(&ctx, 2.2, vec![wheel], &mut n);
        assert_eq!(n, 111);
        // Tiré à la souris : un nombre rond, et la flèche ajoute un jeton.
        frame(&ctx, 2.3, press(slider, true), &mut n);
        frame(&ctx, 2.4, press(slider, false), &mut n);
        assert!(n > 2000 && n.is_multiple_of(20), "{n}");
        let before = n;
        let right = egui::Event::Key {
            key: egui::Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(&ctx, 2.5, vec![right], &mut n);
        assert_eq!(n, before + 1);
        // La place ne dépend pas du montant.
        assert_eq!(frame(&ctx, 2.6, Vec::new(), &mut 20), row);
        assert_eq!(frame(&ctx, 2.7, Vec::new(), &mut 5000), row);
    }

    #[test]
    fn round_stakes_stay_under_the_mouse() {
        // Peu de jetons : chaque valeur est à portée.
        assert_eq!(rounded(37, (2, 200), 200.0), 37);
        assert_eq!(rounded(2487, (20, 5000), 200.0), 2480);
        assert_eq!(rounded(20, (20, 5000), 200.0), 20);
        assert_eq!(rounded(4997, (20, 4997), 200.0), 4997);
    }
}

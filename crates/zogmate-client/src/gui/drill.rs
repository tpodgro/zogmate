//! S'entraîner avec des robots, et le mode test : le compte administrateur de Zogmate
//! y déclenche ce qu'il veut voir. Mêmes choix que la fin de `games.js`.

use super::App;
use super::form::{self, Btn};
use super::games::{Seats, pills};
use super::i18n::tr;
use super::theme::{self, pal};
use super::{icons, refuge, wolves};
use eframe::egui::{self, Rect, vec2};
use zogmate_proto::games::{Act, Stage, Table, Test};
use zogmate_proto::refuge::{Ending, RefugePhase, RefugeTest, RefugeView, Trick};
use zogmate_proto::wolves::{Role, WolfEnding, WolfPhase, WolfTest, WolvesView};

/// Les robots proposés d'un clic : assez pour une vraie partie.
const CREW: u8 = 6;

/// Combien de robots tiennent une place.
fn robots(t: &Table) -> u8 {
    t.seats.iter().filter(|s| s.robot()).count() as u8
}

impl App {
    /// Seul dans la salle d'attente : des robots complètent la table.
    pub(super) fn ui_crew(&mut self, ui: &mut egui::Ui, t: &Table) {
        if !self.play.knows_tests || !t.setup.robots() {
            return;
        }
        let now = robots(t);
        if now == 0 && t.seats.len() < t.setup.least() {
            let label = tr("S'entraîner avec des robots");
            let row = ui.vertical_centered(|ui| Btn::quiet(label).small().show(ui));
            if row.inner {
                self.act(Act::Test(Test::Robots(CREW)));
            }
            return;
        }
        if now == 0 {
            return;
        }
        form::group(ui, tr("Entraînement"), |ui| {
            let mut new = now;
            let mut choices = vec![0u8, 3, CREW, 11];
            if !choices.contains(&now) {
                choices.push(now);
                choices.sort_unstable();
            }
            let choices: Vec<_> = choices.iter().map(|n| (*n, n.to_string())).collect();
            let hint = tr(
                "Ils tiennent les places libres. Une partie avec des robots ne rapporte ni Sparks ni étoiles.",
            );
            pills(ui, tr("Robots"), hint, &mut new, &choices);
            if new != now {
                self.act(Act::Test(Test::Robots(new)));
            }
        });
    }

    /// Le bouton du bandeau. Vrai s'il est là.
    pub(super) fn ui_drill_button(&mut self, ui: &mut egui::Ui, t: &Table) -> bool {
        if !self.may_drill(t) {
            return false;
        }
        let on = self.play.drill;
        let tip = tr("Mode test");
        if icons::button_with(ui, icons::TOOL, tip, 40.0, None, on).clicked() {
            self.play.drill = !on;
        }
        true
    }

    /// Le compte administrateur de Zogmate, d'après la preuve que le serveur a de moi :
    /// il la vérifie aussi.
    fn tester(&self) -> bool {
        let v = self.view.as_ref();
        v.and_then(|v| v.proofs.get(&self.my_identity))
            .is_some_and(|(_, owned)| owned.all)
    }

    fn may_drill(&self, t: &Table) -> bool {
        let runs = match &t.stage {
            Stage::Refuge(r) => r.phase != RefugePhase::Over,
            Stage::Wolves(w) => w.phase != WolfPhase::Over,
            _ => false,
        };
        runs && self.play.knows_tests
            && self.my_identity == t.host
            && robots(t) > 0
            && self.tester()
    }

    /// Ce que le gérant déclenche, à côté du jeu. Rend la place qui reste au jeu :
    /// rien n'en est caché.
    pub(super) fn ui_drill(&self, ui: &mut egui::Ui, room: Rect, t: &Table, seats: &Seats) -> Rect {
        if !self.play.drill || !self.may_drill(t) {
            return room;
        }
        // À l'étroit, dessous.
        let (rest, side) = if room.width() < 560.0 {
            room.split_top_bottom_at_fraction(0.64)
        } else {
            room.split_left_right_at_x(room.right() - 240.0)
        };
        ui.painter().rect_filled(side, 0.0, pal().panel);
        let inside = side.shrink2(vec2(12.0, 8.0));
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("mode-test").max_rect(inside));
        let chosen = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut ui, |ui| match &t.stage {
                Stage::Refuge(v) => refuge_choices(ui, t, v, seats),
                Stage::Wolves(v) => wolves_choices(ui, t, v, seats),
                _ => None,
            })
            .inner;
        if let Some(what) = chosen {
            self.act(Act::Test(what));
        }
        rest
    }
}

/// Une ligne de boutons. Rend celui qu'on a pressé.
fn line(ui: &mut egui::Ui, title: &str, list: &[(&str, bool, Test)]) -> Option<Test> {
    let mut out = None;
    ui.add_space(4.0);
    ui.label(theme::bold(title, 13.5).color(pal().dim));
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (label, on, what) in list {
            if Btn::plain(label).small().enabled(*on).show(ui) {
                out = Some(what.clone());
            }
        }
    });
    ui.add_space(4.0);
    out
}

/// Arrêter les robots, ou les relancer.
fn freeze(ui: &mut egui::Ui, t: &Table) -> Option<Test> {
    let still = t.seats.iter().any(|s| s.robot() && !s.here);
    let label = if still {
        tr("Relancer les robots")
    } else {
        tr("Arrêter les robots")
    };
    line(ui, tr("Robots"), &[(label, true, Test::Freeze(!still))])
}

fn wolves_choices(ui: &mut egui::Ui, t: &Table, v: &WolvesView, seats: &Seats) -> Option<Test> {
    let mut out = None;
    let does = Test::Wolves;
    if seats.me.is_some() {
        let cards = [
            Role::Villager,
            Role::Wolf,
            Role::Seer,
            Role::Witch,
            Role::Hunter,
            Role::Cupid,
            Role::Girl,
        ];
        let cards = cards.map(|r| (wolves::name(r), v.role != Some(r), does(WolfTest::Role(r))));
        out = out.or(line(ui, tr("Changer de carte"), &cards));
    }
    let skip = [(tr("Passer à la suite"), true, does(WolfTest::Skip))];
    out = out.or(line(ui, tr("La partie"), &skip));
    out = out.or(freeze(ui, t));
    let ends = [
        WolfEnding::Village,
        WolfEnding::Wolves,
        WolfEnding::Lovers,
        WolfEnding::Nobody,
    ];
    let ends = ends.map(|e| (wolves::ending(e).0, true, does(WolfTest::End(e))));
    out.or(line(ui, tr("Voir une fin"), &ends))
}

fn refuge_choices(ui: &mut egui::Ui, t: &Table, v: &RefugeView, seats: &Seats) -> Option<Test> {
    let mut out = None;
    let does = Test::Refuge;
    let night = v.phase == RefugePhase::Night;
    if let Some(me) = seats.me.map(|m| m as u8) {
        let blower = v.blowers.contains(&me);
        let gone = v.gone.contains(&me);
        let role = if blower {
            tr("Devenir une flamme")
        } else {
            tr("Devenir Souffleur")
        };
        let life = if gone {
            tr("Me rallumer")
        } else {
            tr("M'éteindre")
        };
        out = out.or(line(
            ui,
            tr("Toi"),
            &[
                (role, true, does(RefugeTest::Blower(!blower))),
                (life, night, does(RefugeTest::Out(!gone))),
                (tr("Souffle prêt"), blower, does(RefugeTest::Ready)),
            ],
        ));
    }
    let calm = night && v.trouble.is_none();
    out = out.or(line(
        ui,
        tr("Pendant la nuit"),
        &[
            (tr("Bourrasque"), calm, does(RefugeTest::Trick(Trick::Gust))),
            (tr("Tempête"), calm, does(RefugeTest::Trick(Trick::Storm))),
            (tr("Réunion"), night, does(RefugeTest::Meet)),
            (tr("Passer à la suite"), !night, does(RefugeTest::Skip)),
        ],
    ));
    out = out.or(freeze(ui, t));
    let ends = [
        Ending::Chores,
        Ending::Chased,
        Ending::Outnumbered,
        Ending::Storm,
    ];
    let ends = ends.map(|e| (refuge::ending(e), true, does(RefugeTest::End(e))));
    out.or(line(ui, tr("Voir une fin"), &ends))
}

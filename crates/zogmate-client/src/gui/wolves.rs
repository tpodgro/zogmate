//! « Loup-garou » : le village la nuit puis le jour, une carte par joueur, et ce que
//! chacun peut y faire. Mêmes textes et mêmes écrans que `wolves.js`.

use super::form::{self, Btn};
use super::games::{Seats, pills};
use super::i18n::tr;
use super::refuge::{ashes, note};
use super::{App, emoji, icons, look, motion, pace, parlor, theme};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, pos2, vec2};
use zogmate_client::sounds::Sound;
use zogmate_proto::games::{self, Act, Setup, Table};
use zogmate_proto::wolves::{
    Fate, Glimpse, MIN_VILLAGE, ROLES, Role, WolfAct, WolfEnding, WolfPhase, WolvesSetup,
    WolvesView,
};

const PLATE: Color32 = Color32::from_rgba_premultiplied(0x10, 0x10, 0x26, 0xe0);
const GREEN: Color32 = Color32::from_rgb(0x8c, 0xe0, 0x7c);
const ROSE: Color32 = Color32::from_rgb(0xff, 0x7f, 0x9d);
const PALE: Color32 = Color32::from_rgb(0xff, 0x80, 0x88);
const GOLD: Color32 = Color32::from_rgb(0xff, 0xd2, 0x7a);
/// Largeur d'une carte de rôle, pour une hauteur de 1.
const CARD: f32 = 9.0 / 11.0;

/// Ceux que je m'apprête à désigner, et le moment où je les ai choisis.
#[derive(Default)]
pub struct Village {
    picks: Vec<u8>,
    step: Option<(WolfPhase, u8)>,
}

pub fn name(role: Role) -> &'static str {
    match role {
        Role::Villager => tr("Villageois"),
        Role::Wolf => tr("Loup-garou"),
        Role::Seer => tr("Voyante"),
        Role::Witch => tr("Sorcière"),
        Role::Hunter => tr("Chasseur"),
        Role::Cupid => tr("Cupidon"),
        Role::Girl => tr("Petite fille"),
    }
}

/// Comment la partie a fini : le titre, pourquoi, et la couleur.
pub fn ending(why: WolfEnding) -> (&'static str, &'static str, Color32) {
    match why {
        WolfEnding::Village => (
            tr("Le village gagne !"),
            tr("Plus aucun Loup-garou ne rôde."),
            GOLD,
        ),
        WolfEnding::Wolves => (
            tr("Les Loups-garous gagnent !"),
            tr("Le village ne peut plus leur résister."),
            PALE,
        ),
        WolfEnding::Lovers => (
            tr("Les amoureux gagnent !"),
            tr("Seuls au monde, et de camps opposés."),
            GOLD,
        ),
        WolfEnding::Nobody => (
            tr("Personne ne gagne"),
            tr("Il ne reste plus personne au village."),
            PALE,
        ),
    }
}

fn you_are(role: Role) -> &'static str {
    match role {
        Role::Villager => tr("Tu es Villageois"),
        Role::Wolf => tr("Tu es Loup-garou"),
        Role::Seer => tr("Tu es la Voyante"),
        Role::Witch => tr("Tu es la Sorcière"),
        Role::Hunter => tr("Tu es le Chasseur"),
        Role::Cupid => tr("Tu es Cupidon"),
        Role::Girl => tr("Tu es la Petite fille"),
    }
}

fn hint(role: Role) -> &'static str {
    match role {
        Role::Villager => tr("Tu dors la nuit. Le jour, écoute bien et démasque les Loups-garous."),
        Role::Wolf => {
            tr("Chaque nuit, dévore quelqu'un avec ta meute. Le jour, fais semblant de rien.")
        }
        Role::Seer => tr("Chaque nuit, tu découvres la carte de quelqu'un."),
        Role::Witch => tr("Tu as deux potions, une seule fois chacune : l'une sauve, l'autre tue."),
        Role::Hunter => tr("Si tu meurs, tu emportes quelqu'un avec toi."),
        Role::Cupid => tr("La première nuit, tu unis deux amoureux. Si l'un meurt, l'autre aussi."),
        Role::Girl => tr("Tu peux entrouvrir les yeux pendant que les Loups-garous choisissent."),
    }
}

/// Qui se réveille, quand tout le monde dort.
fn called(phase: WolfPhase) -> &'static str {
    match phase {
        WolfPhase::Cupid => tr("Cupidon se réveille"),
        WolfPhase::Lovers => tr("Les amoureux se reconnaissent"),
        WolfPhase::Seer => tr("La Voyante se réveille"),
        WolfPhase::Wolves => tr("Les Loups-garous se réveillent"),
        WolfPhase::Witch => tr("La Sorcière se réveille"),
        _ => tr("La nuit tombe sur le village"),
    }
}

/// Où en est la partie, en quelques mots.
pub fn state(v: &WolvesView) -> String {
    match v.phase {
        WolfPhase::Over => tr("La partie est finie").to_string(),
        WolfPhase::Roles => tr("La nuit tombe sur le village").to_string(),
        p if p.is_night() => tf!("Nuit {}", v.day),
        _ => tf!("Jour {}", v.day),
    }
}

/// Le son que fait cette nouvelle, si elle ouvre un autre moment.
pub fn turn(now: &WolvesView, then: Option<&WolvesView>) -> Option<Sound> {
    if then.is_some_and(|t| (t.phase, t.day) == (now.phase, now.day)) {
        return None;
    }
    match now.phase {
        WolfPhase::Roles => Some(Sound::GameTurn),
        WolfPhase::News => Some(Sound::GameNew),
        WolfPhase::Over => Some(Sound::GameOver),
        _ => now.may.then_some(Sound::GameTurn),
    }
}

/// Les rôles d'une partie à ce nombre de joueurs, en une ligne.
pub fn cast_text(s: &WolvesSetup, players: usize) -> String {
    let players = players.max(MIN_VILLAGE);
    let cast = s.cast(players);
    let count = |role| cast.iter().filter(|r| **r == role).count();
    let mut all = vec![tf!("{} × Loup-garou", count(Role::Wolf))];
    let special = cast
        .iter()
        .filter(|r| !matches!(r, Role::Wolf | Role::Villager));
    all.extend(special.map(|r| name(*r).to_string()));
    all.push(tf!("{} × Villageois", count(Role::Villager)));
    tf!("À {} joueurs : {}", players, all.join(", "))
}

/// La carte d'un rôle, à cette hauteur.
fn role_card(p: &egui::Painter, center: Pos2, tall: f32, role: Role, tint: Color32) {
    let Some(sheet) = parlor::image(p.ctx(), "village-roles.webp") else {
        return;
    };
    let n = ROLES.iter().position(|r| *r == role).unwrap_or(0) as f32;
    let k = ROLES.len() as f32;
    let uv = Rect::from_min_max(pos2(n / k, 0.0), pos2((n + 1.0) / k, 1.0));
    let rect = Rect::from_center_size(center, vec2(tall * CARD, tall));
    p.image(sheet.id(), rect, uv, tint);
}

/// Les règles, pour qui n'y a jamais joué.
pub fn ui_rules(ui: &mut egui::Ui) {
    // Le village se charge pendant qu'on attend les joueurs.
    for name in ["village-nuit.webp", "village-jour.webp"] {
        parlor::image(ui.ctx(), name);
    }
    form::fold(ui, "règles-village", tr("Comment jouer"), |ui| {
        for text in [
            tr(
                "Des Loups-garous se cachent dans le village. Chaque nuit, ils choisissent ensemble une victime. Chaque jour, le village débat et vote pour éliminer un suspect.",
            ),
            tr(
                "Le village gagne quand il ne reste plus de Loups-garous. Eux gagnent quand il ne reste plus personne d'autre.",
            ),
            tr(
                "La nuit, les micros se coupent tout seuls. Seuls les Loups-garous s'entendent entre eux.",
            ),
            tr(
                "Les morts voient tout et parlent entre eux, mais les vivants ne les entendent plus.",
            ),
            tr("Le maire a deux voix. S'il meurt, il choisit qui le remplace."),
            tr(
                "Si les deux amoureux sont de camps opposés, ils gagnent en restant les deux derniers en vie.",
            ),
        ] {
            form::note(ui, text);
        }
        for role in ROLES {
            ui.horizontal(|ui| {
                let size = vec2(50.0, 58.0);
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                role_card(
                    ui.painter(),
                    rect.center(),
                    rect.height(),
                    role,
                    Color32::WHITE,
                );
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.label(theme::title(name(role)));
                    form::note(ui, hint(role));
                });
            });
        }
    });
}

/// Un bouton sous les cartes : son texte, ce qu'il fait, et s'il est le principal.
struct Deed {
    text: String,
    act: Option<WolfAct>,
    main: bool,
}

/// Ce qui se joue : un titre, une aide, qui l'on peut choisir et les boutons.
#[derive(Default)]
struct Scene {
    title: Vec<String>,
    sub: String,
    /// Une grande carte à la place du village.
    card: Option<Role>,
    /// Rien que ces places.
    only: Option<Vec<u8>>,
    /// Combien de personnes choisir, et lesquelles.
    count: usize,
    can: Vec<u8>,
    /// Un clic désigne aussitôt.
    mark: bool,
    deeds: Vec<Deed>,
    /// Celui dont on parle.
    hot: Option<u8>,
    votes: bool,
    ready: bool,
    /// On dort : qui se réveille à ce moment.
    asleep: Option<&'static str>,
}

impl Scene {
    fn new(title: impl Into<String>, sub: impl Into<String>) -> Self {
        Self {
            title: vec![title.into()],
            sub: sub.into(),
            ..Default::default()
        }
    }

    fn deed(mut self, text: impl Into<String>, act: Option<WolfAct>, main: bool) -> Self {
        let text = text.into();
        self.deeds.push(Deed { text, act, main });
        self
    }

    /// On choisit une personne, puis on confirme.
    fn pick(self, who: Option<(u8, String)>, act: fn(u8) -> WolfAct) -> Self {
        match who {
            Some((i, text)) => self.deed(text, Some(act(i)), true),
            None => self.deed(tr("Choisis quelqu'un"), None, true),
        }
    }
}

fn scene(v: &WolvesView, seats: &Seats, picks: &[u8]) -> Scene {
    let me = seats.me.map(|m| m as u8);
    let name = |i: u8| seats.name(usize::from(i));
    let of = |i: Option<u8>| i.map_or(String::new(), name);
    let card = |i: u8| v.known.iter().find(|k| k.0 == i).map(|k| k.1);
    let alive: Vec<u8> = (0..seats.all.len() as u8)
        .filter(|i| !v.dead.contains(i))
        .collect();
    let others: Vec<u8> = alive.iter().copied().filter(|i| Some(*i) != me).collect();
    let mine = me.is_some() && v.acting == me;
    let out = me.is_none_or(|m| v.dead.contains(&m)) && !mine;
    let watch = match me {
        None => tr("Tu regardes cette partie."),
        _ if out => tr("Tu es mort : tu vois tout, mais tu ne joues plus."),
        _ => "",
    };
    let or = |text: &'static str| if watch.is_empty() { text } else { watch };
    let first = picks.first().copied();
    let voted = tr("Tu as voté. On attend les autres.");
    let asleep = |sub: &str| Scene {
        asleep: Some(called(v.phase)),
        ..Scene::new(tr("Le village dort"), sub)
    };
    match v.phase {
        WolfPhase::Cupid if v.may => {
            let s = Scene {
                count: 2,
                can: alive,
                ..Scene::new(
                    tr("Cupidon, choisis deux amoureux"),
                    tr("Si l'un meurt, l'autre aussi. Tu peux te choisir."),
                )
            };
            match picks {
                [a, b] => {
                    let text = tf!("Unir {} et {}", name(*a), name(*b));
                    s.deed(text, Some(WolfAct::Pair(*a, *b)), true)
                }
                _ => s.deed(tr("Choisis deux personnes"), None, true),
            }
        }
        WolfPhase::Lovers
            if !out
                && v.lovers
                    .is_some_and(|(a, b)| me == Some(a) || me == Some(b)) =>
        {
            let (a, b) = v.lovers.unwrap_or_default();
            let other = if me == Some(a) { b } else { a };
            Scene {
                only: Some(vec![a, b]),
                ..Scene::new(
                    tf!("Vous êtes amoureux, {} et toi", name(other)),
                    tr("Si l'un de vous meurt, l'autre aussi. Vous êtes seuls à vous entendre."),
                )
            }
        }
        WolfPhase::Seer if v.shown.is_some() => {
            let who = v.shown.unwrap_or_default();
            let role = card(who).unwrap_or(Role::Villager);
            Scene {
                card: Some(role),
                ..Scene::new(
                    format!("{} : {}", name(who), self::name(role)),
                    tr("Garde-le pour toi, ou pas."),
                )
            }
        }
        WolfPhase::Seer if v.may => Scene {
            count: 1,
            can: others.into_iter().filter(|i| card(*i).is_none()).collect(),
            ..Scene::new(
                tr("Voyante, quelle carte veux-tu voir ?"),
                tr("Toi seul la verras."),
            )
        }
        .pick(
            first.map(|i| (i, tf!("Voir la carte de {}", name(i)))),
            WolfAct::See,
        ),
        WolfPhase::Wolves if !out && v.role == Some(Role::Wolf) => {
            let wolf = |i: &u8| card(*i) == Some(Role::Wolf);
            let pack = alive.iter().filter(|i| wolf(i)).count();
            Scene {
                can: alive.into_iter().filter(|i| !wolf(i)).collect(),
                mark: true,
                ..Scene::new(
                    tr("Loups-garous, choisissez votre victime"),
                    if pack > 1 {
                        tr("Mettez-vous d'accord : vous êtes seuls à vous entendre.")
                    } else {
                        tr("Tu peux changer d'avis jusqu'au dernier moment.")
                    },
                )
            }
        }
        WolfPhase::Wolves if !out && v.role == Some(Role::Girl) => match v.glimpse {
            Some(Glimpse::Wolf(i)) => Scene {
                only: Some(vec![i]),
                ..Scene::new(
                    tf!("Tu as reconnu {}", name(i)),
                    tr("Loup-garou ! Referme vite les yeux."),
                )
            },
            Some(Glimpse::Caught) => Scene {
                card: Some(Role::Girl),
                ..Scene::new(
                    tr("Les Loups-garous t'ont vue !"),
                    tr("Ils savent maintenant qui tu es."),
                )
            },
            Some(Glimpse::Nothing) => Scene {
                card: Some(Role::Girl),
                ..Scene::new(
                    tr("Il fait trop noir, tu n'as rien vu"),
                    tr("Tu refermes les yeux."),
                )
            },
            None => Scene {
                card: Some(Role::Girl),
                ..Scene::new(
                    tr("Les Loups-garous se réveillent"),
                    tr("Une chance sur trois d'en reconnaître un, une sur six qu'ils te voient."),
                )
            }
            .deed(tr("Entrouvrir les yeux"), Some(WolfAct::Spy), true),
        },
        WolfPhase::Witch if v.may => {
            let title = match v.victim {
                Some(i) if v.healed => tf!("{} est hors de danger", name(i)),
                Some(i) => tf!("Cette nuit, les Loups-garous dévorent {}", name(i)),
                None if v.heal => tr("Cette nuit, personne n'est attaqué").to_string(),
                None => tr("Sorcière, il te reste une potion").to_string(),
            };
            let sub = if v.poison {
                tr("Touche quelqu'un pour l'empoisonner, ou rendors-toi.")
            } else {
                tr("Chaque potion ne sert qu'une fois.")
            };
            let mut s = Scene {
                count: usize::from(v.poison),
                can: if v.poison { others } else { vec![] },
                hot: v.victim.filter(|_| !v.healed),
                ..Scene::new(title, sub)
            };
            if let Some(i) = v.victim.filter(|_| v.heal) {
                s = s.deed(tf!("Sauver {}", name(i)), Some(WolfAct::Heal), true);
            }
            if v.poison {
                s = match first {
                    Some(i) => {
                        let text = tf!("Empoisonner {}", name(i));
                        s.deed(text, Some(WolfAct::Poison(i)), false)
                    }
                    None => s.deed(tr("Empoisonner…"), None, false),
                };
            }
            s.deed(tr("Me rendormir"), Some(WolfAct::Sleep), false)
        }
        p if p.is_night() && out && me.is_some() => Scene::new(called(p), watch),
        p if p.is_night() => asleep(match me {
            None => watch,
            _ => tr("Ferme les yeux et attends le matin."),
        }),
        WolfPhase::News if v.news.is_empty() => Scene {
            card: Some(Role::Villager),
            ..Scene::new(
                tr("Personne n'est mort cette nuit"),
                or(tr("Le village se réveille au complet.")),
            )
        },
        WolfPhase::News => {
            let line = |(i, fate): &(u8, Fate)| match fate {
                Fate::Night => tf!("{} n'a pas passé la nuit", name(*i)),
                Fate::Vote => tf!("Le village élimine {}", name(*i)),
                Fate::Shot => tf!("Le Chasseur emporte {}", name(*i)),
                Fate::Grief => tf!("{} meurt de chagrin", name(*i)),
                Fate::Left => tf!("{} a quitté le village", name(*i)),
            };
            Scene {
                title: v.news.iter().map(line).collect(),
                sub: watch.to_string(),
                only: Some(v.news.iter().map(|n| n.0).collect()),
                ..Default::default()
            }
        }
        WolfPhase::Election | WolfPhase::Vote => {
            let election = v.phase == WolfPhase::Election;
            let (title, help) = if election {
                (
                    tr("Élisez votre maire"),
                    tr("Sa voix comptera double à chaque vote."),
                )
            } else {
                (
                    tr("Qui faut-il éliminer ?"),
                    tr("À égalité, personne ne meurt."),
                )
            };
            let s = Scene::new(title, or(if v.may { help } else { voted }));
            if !v.may {
                return s;
            }
            let who = first.map(|i| {
                let text = if election {
                    tf!("Voter pour {}", name(i))
                } else {
                    tf!("Voter contre {}", name(i))
                };
                (i, text)
            });
            Scene {
                count: 1,
                can: if election { alive } else { others },
                ..s
            }
            .pick(who, |i| WolfAct::Vote(Some(i)))
            .deed(tr("Voter blanc"), Some(WolfAct::Vote(None)), false)
        }
        WolfPhase::Elected => Scene {
            only: Some(v.mayor.into_iter().collect()),
            votes: true,
            ..Scene::new(
                tf!("{} devient maire", of(v.mayor)),
                tr("Sa voix compte double."),
            )
        },
        WolfPhase::Debate => {
            let here = alive.iter().filter(|i| seats.all[usize::from(**i)].here);
            let help = if v.may {
                tr("Qui est Loup-garou ? Parlez-en, puis passez au vote.")
            } else {
                tr("On vote dès que plus de la moitié du village est prête.")
            };
            let s = Scene {
                ready: true,
                ..Scene::new(tr("Le village débat"), or(help))
            };
            if !v.may {
                return s;
            }
            let text = tf!("Passer au vote ({} sur {})", v.voted.len(), here.count());
            s.deed(text, Some(WolfAct::Ready), true)
        }
        WolfPhase::Verdict => {
            let title = match v.chased.map(|i| (name(i), card(i))) {
                None => tr("Personne n'est éliminé").to_string(),
                Some((who, Some(role))) => {
                    tf!("Le village élimine {} : {}", who, self::name(role))
                }
                Some((who, None)) => tf!("Le village élimine {}", who),
            };
            Scene {
                votes: true,
                hot: v.chased,
                ..Scene::new(title, tr("Les voix de chacun sont sous les noms"))
            }
        }
        WolfPhase::Hunter if mine => Scene {
            count: 1,
            can: alive,
            ..Scene::new(
                tr("Chasseur, qui emportes-tu ?"),
                tr("Il te reste une dernière flèche."),
            )
        }
        .pick(first.map(|i| (i, tf!("Tirer sur {}", name(i)))), |i| {
            WolfAct::Shoot(Some(i))
        })
        .deed(tr("Ne pas tirer"), Some(WolfAct::Shoot(None)), false),
        WolfPhase::Hunter => Scene {
            hot: v.acting,
            ..Scene::new(
                tf!("{} était le Chasseur", of(v.acting)),
                tr("Une dernière flèche va partir…"),
            )
        },
        WolfPhase::Heir if mine => Scene {
            count: 1,
            can: alive,
            ..Scene::new(
                tr("Qui sera maire après toi ?"),
                tr("Sa voix comptera double à chaque vote."),
            )
        }
        .pick(first.map(|i| (i, tf!("Nommer {}", name(i)))), WolfAct::Heir),
        WolfPhase::Heir => Scene {
            hot: v.acting,
            ..Scene::new(tf!("{} choisit qui sera maire", of(v.acting)), watch)
        },
        _ => Scene::default(),
    }
}

/// Une carte du village.
struct Face {
    seat: u8,
    /// Réduit en cendres.
    out: bool,
    on: Option<Color32>,
    may: bool,
    under: String,
    ink: Color32,
    /// Ceux qui l'ont désigné.
    by: Vec<u8>,
    won: bool,
}

impl App {
    fn prowl(&self, act: WolfAct) {
        self.act(Act::Wolves(act));
    }

    pub(super) fn ui_wolves(
        &mut self,
        ui: &mut egui::Ui,
        t: &Table,
        v: &WolvesView,
        seats: &Seats,
    ) {
        let all = ui.available_rect_before_wrap();
        let step = (v.phase, v.day);
        let village = &mut self.play.village;
        if village.step != Some(step) {
            village.step = Some(step);
            village.picks.clear();
        }
        village.picks.retain(|i| !v.dead.contains(i));
        let bright = match v.ending {
            Some(end) => matches!(end, WolfEnding::Village | WolfEnding::Lovers),
            None => !v.phase.is_night(),
        };
        let p = ui.painter().with_clip_rect(all);
        p.rect_filled(all, 0.0, look::rgb(0x0b1030));
        let (place, light) = if bright {
            ("village-jour.webp", 125)
        } else {
            ("village-nuit.webp", 105)
        };
        parlor::cover(&p, all, 0.0, place, Color32::from_gray(light));
        pace::animate(ui.ctx(), pace::REST);
        match v.phase {
            WolfPhase::Roles => self.ui_village_cards(ui, all, v, seats),
            WolfPhase::Over => self.ui_village_end(ui, all, t, v, seats),
            _ => self.ui_village_moment(ui, all, v, seats),
        }
    }

    /// Le titre et son aide. Rend la hauteur où ils s'arrêtent.
    fn ui_village_head(
        &self,
        ui: &egui::Ui,
        all: Rect,
        title: &[String],
        sub: &str,
        ink: Color32,
    ) -> f32 {
        let p = ui.painter().with_clip_rect(all);
        let room = all.width() - 32.0;
        let mut size = (all.width() / 26.0).clamp(18.0, 32.0);
        if title.len() > 2 {
            size *= 0.75;
        }
        let mut y = all.top() + 13.0;
        for line in title {
            // Un long titre rapetisse avant d'être coupé.
            let whole = emoji::layout(ui, line, theme::title_font(size), ink, f32::INFINITY);
            let wide = whole.galley.size().x;
            let fits = (size * room / wide.max(1.0)).clamp(15.0, size);
            let laid = emoji::fit(ui, line, &theme::title_font(fits), ink, room);
            let from = pos2(all.center().x - laid.galley.size().x / 2.0, y);
            let shade = p.layout_no_wrap(line.clone(), theme::title_font(fits), Color32::BLACK);
            // L'ombre d'un émoji serait un carré.
            if shade.size().x <= room && emoji::find(line).is_empty() {
                p.galley_with_override_text_color(
                    from + vec2(0.0, 1.5),
                    shade,
                    Color32::from_black_alpha(150),
                );
            }
            p.galley(from, laid.galley.clone(), ink);
            laid.paint(ui, from);
            y += laid.galley.size().y + 2.0;
        }
        if sub.is_empty() {
            return y + 6.0;
        }
        y + 8.0
            + note(
                &p,
                pos2(all.center().x, y + 17.0),
                all,
                sub,
                PLATE,
                Color32::WHITE,
            )
    }

    /// Les boutons, en bas.
    fn ui_village_deeds(&self, ui: &mut egui::Ui, all: Rect, deeds: &[Deed]) {
        if deeds.is_empty() {
            return;
        }
        let wide = (all.width() - 28.0).min(if deeds.len() > 2 { 640.0 } else { 470.0 });
        let low =
            Rect::from_center_size(pos2(all.center().x, all.bottom() - 38.0), vec2(wide, 48.0));
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(low).layout(layout));
        row.spacing_mut().item_spacing.x = 10.0;
        let part = |d: &Deed| if d.main { 1.6 } else { 1.0 };
        let sum: f32 = deeds.iter().map(part).sum();
        let room = wide - 10.0 * (deeds.len() as f32 - 1.0);
        for d in deeds {
            let size = vec2(room * part(d) / sum, 48.0);
            let button = if d.main {
                Btn::main(&d.text)
            } else {
                Btn::plain(&d.text)
            };
            let button = button.enabled(d.act.is_some()).wide();
            if row.allocate_ui(size, |ui| button.show(ui)).inner
                && let Some(act) = &d.act
            {
                self.prowl(act.clone());
            }
        }
    }

    /// Chacun découvre sa carte.
    fn ui_village_cards(&self, ui: &mut egui::Ui, all: Rect, v: &WolvesView, seats: &Seats) {
        let me = seats.me.map(|m| m as u8);
        let k = motion::appears(ui.ctx(), ui.id().with("carte"), 0.7).map_or(1.0, motion::glide);
        let (title, sub, ink, role) = match v.role {
            Some(role) => (
                you_are(role),
                hint(role),
                if role == Role::Wolf { PALE } else { GOLD },
                role,
            ),
            None => (
                tr("La nuit tombe sur le village"),
                tr("Chacun découvre son rôle."),
                Color32::WHITE,
                Role::Villager,
            ),
        };
        let top = self.ui_village_head(ui, all, &[title.to_string()], sub, ink);
        let pack: Vec<String> = (v.known.iter())
            .filter(|(i, r)| *r == Role::Wolf && Some(*i) != me)
            .map(|(i, _)| seats.name(usize::from(*i)))
            .collect();
        let foot = if pack.is_empty() { 78.0 } else { 112.0 };
        let room = Rect::from_min_max(
            pos2(all.left(), top + 12.0),
            pos2(all.right(), all.bottom() - foot),
        );
        let tall = room.height().min(room.width() / CARD - 40.0).min(420.0);
        let p = ui.painter().with_clip_rect(all);
        let scale = (0.9 + 0.1 * k) * tall.max(60.0);
        role_card(
            &p,
            room.center(),
            scale,
            role,
            Color32::WHITE.gamma_multiply(k),
        );
        if !pack.is_empty() {
            let at = pos2(all.center().x, all.bottom() - 88.0);
            let text = tf!("Ta meute : {}", pack.join(", "));
            let laid = emoji::fit(
                ui,
                &text,
                &theme::bold_font(14.5),
                Color32::WHITE,
                (all.width() - 60.0).min(620.0),
            );
            let size = laid.galley.size();
            p.rect_filled(
                Rect::from_center_size(at, size + vec2(26.0, 12.0)),
                14.0,
                PLATE,
            );
            p.galley(at - size / 2.0, laid.galley.clone(), Color32::WHITE);
            laid.paint(ui, at - size / 2.0);
        }
        if v.may {
            let deed = Deed {
                text: tr("J'ai lu ma carte").to_string(),
                act: Some(WolfAct::Ready),
                main: true,
            };
            self.ui_village_deeds(ui, all, &[deed]);
        } else if me.is_some() {
            let at = pos2(all.center().x, all.bottom() - 38.0);
            let text = tr("On attend que tout le monde ait lu la sienne.");
            note(&p, at, all, text, PLATE, Color32::WHITE);
        }
    }

    fn ui_village_moment(&mut self, ui: &mut egui::Ui, all: Rect, v: &WolvesView, seats: &Seats) {
        let s = scene(v, seats, &self.play.village.picks);
        let me = seats.me.map(|m| m as u8);
        let p = ui.painter().with_clip_rect(all);
        if let Some(call) = s.asleep {
            let c = all.center();
            let around = Rect::from_min_max(pos2(all.left(), c.y - 130.0), all.max);
            self.ui_village_head(ui, around, &s.title, &s.sub, Color32::WHITE);
            icons::paint(&p, icons::MOON, c + vec2(0.0, 10.0), 74.0, GOLD);
            note(&p, c + vec2(0.0, 78.0), all, call, PLATE, Color32::WHITE);
            if let Some(role) = v.role {
                // Mon rôle, pour qui l'aurait oublié en dormant.
                let font = theme::bold_font(13.5);
                let text = p.layout_no_wrap(name(role).to_string(), font, Color32::WHITE);
                let heart = v
                    .lovers
                    .is_some_and(|(a, b)| me == Some(a) || me == Some(b));
                let wide = text.size().x + if heart { 78.0 } else { 54.0 };
                let chip =
                    Rect::from_min_size(all.min + vec2(12.0, 12.0), vec2(wide.max(80.0), 48.0));
                p.rect_filled(chip, 12.0, PLATE);
                let at = pos2(chip.left() + 23.0, chip.center().y);
                role_card(&p, at, 40.0, role, Color32::WHITE);
                let x = chip.left() + 44.0;
                let after = x + text.size().x + 14.0;
                let y = chip.center().y - text.size().y / 2.0;
                p.galley(pos2(x, y), text, Color32::WHITE);
                if heart {
                    icons::paint(&p, icons::HEART, pos2(after, chip.center().y), 16.0, ROSE);
                }
            }
            return;
        }
        let top = self.ui_village_head(ui, all, &s.title, &s.sub, Color32::WHITE);
        let foot = if s.deeds.is_empty() { 18.0 } else { 74.0 };
        let area = Rect::from_min_max(
            pos2(all.left() + 14.0, top + 8.0),
            pos2(all.right() - 14.0, all.bottom() - foot),
        );
        if let Some(role) = s.card {
            let tall = area.height().min(area.width() / CARD).min(420.0);
            role_card(&p, area.center(), tall, role, Color32::WHITE);
        } else {
            let role = |i: u8| v.known.iter().find(|k| k.0 == i).map(|k| k.1);
            let mark = v.marks.iter().find(|m| Some(m.0) == me).map(|m| m.1);
            let shown = |i: &u8| s.only.as_ref().is_none_or(|o| o.contains(i));
            let faces: Vec<Face> = (0..seats.all.len() as u8)
                .filter(shown)
                .map(|i| {
                    let dead = v.dead.contains(&i);
                    let fresh = s.only.is_some() || s.hot == Some(i);
                    let on = s.hot == Some(i)
                        || self.play.village.picks.contains(&i)
                        || s.mark && mark == Some(i);
                    let by: Vec<u8> = if !v.marks.is_empty() {
                        let to = v.marks.iter().filter(|m| m.1 == i);
                        to.map(|m| m.0).collect()
                    } else if s.votes {
                        let to = v.ballots.iter().filter(|b| b.1 == Some(i));
                        to.map(|b| b.0).collect()
                    } else {
                        vec![]
                    };
                    let (under, ink) = match role(i) {
                        _ if s.votes || !v.marks.is_empty() => ("", Color32::WHITE),
                        Some(r) if dead => (name(r), theme::ON_SCENE),
                        None if dead => (tr("Mort"), theme::ON_SCENE),
                        _ if v.voted.contains(&i) && s.ready => (tr("Prêt à voter"), GREEN),
                        _ if v.voted.contains(&i) => (tr("A voté"), GREEN),
                        Some(r) if Some(i) != me => (name(r), theme::ON_SCENE),
                        _ => ("", Color32::WHITE),
                    };
                    Face {
                        seat: i,
                        out: dead && !fresh,
                        on: on.then_some(theme::ORANGE),
                        may: s.can.contains(&i),
                        under: under.to_string(),
                        ink,
                        by,
                        won: false,
                    }
                })
                .collect();
            if let Some(i) = self.ui_village(ui, area, v, seats, &faces) {
                let picks = &mut self.play.village.picks;
                if s.mark {
                    self.prowl(WolfAct::Mark(i));
                } else if picks.contains(&i) {
                    picks.retain(|p| *p != i);
                } else {
                    picks.push(i);
                    let extra = picks.len().saturating_sub(s.count);
                    picks.drain(..extra);
                }
            }
        }
        self.ui_village_deeds(ui, all, &s.deeds);
    }

    /// Une carte par personne, les plus grandes possibles. Rend celle qu'on touche.
    fn ui_village(
        &self,
        ui: &egui::Ui,
        area: Rect,
        v: &WolvesView,
        seats: &Seats,
        faces: &[Face],
    ) -> Option<u8> {
        let p = ui.painter().with_clip_rect(area.expand(12.0));
        let (n, gap) = (faces.len(), 10.0);
        let sized = |cols: usize| {
            let rows = n.div_ceil(cols) as f32;
            let w = (area.width() - gap * (cols as f32 - 1.0)) / cols as f32;
            let h = (area.height() - gap * (rows - 1.0)) / rows;
            (w.min(230.0), h.min(190.0))
        };
        let good = |c: &usize| {
            let (w, h) = sized(*c);
            (w.min(h * 1.15) * 100.0) as i32
        };
        let cols = (1..=n.max(1)).max_by_key(good).unwrap_or(1);
        let (w, h) = sized(cols);
        let rows = n.div_ceil(cols);
        let high = rows as f32 * (h + gap) - gap;
        let mut touched = None;
        for (n_th, f) in faces.iter().enumerate() {
            let i = usize::from(f.seat);
            let row = n_th / cols;
            let here = if row + 1 == rows {
                n - row * cols
            } else {
                cols
            };
            let wide = here as f32 * (w + gap) - gap;
            let corner = pos2(
                area.center().x - wide / 2.0 + (n_th % cols) as f32 * (w + gap),
                area.top() + (area.height() - high).max(0.0) / 2.0 + row as f32 * (h + gap),
            );
            let card = Rect::from_min_size(corner, vec2(w, h));
            let sense = if f.may {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let r = ui.interact(card, ui.id().with(("villageois", i)), sense);
            let hot = if f.may { motion::hover(ui, &r) } else { 0.0 };
            let fill = theme::mix(look::rgb(0x211f44), look::rgb(0x46427f), hot);
            p.rect_filled(
                card,
                18.0,
                fill.gamma_multiply(if f.out { 0.6 } else { 0.94 }),
            );
            if let Some(ink) = f.on.or(f.won.then_some(GOLD)) {
                let line = Stroke::new(3.5_f32, ink);
                p.rect_stroke(card, 18.0, line, egui::StrokeKind::Inside);
            }
            let tall = (h - 50.0).min(w * 0.72).max(8.0);
            let ground = pos2(card.center().x, card.top() + 10.0 + tall);
            if f.out {
                let at = ground - vec2(0.0, tall * 0.2);
                ashes(&p, at, tall * 0.62, seats, i, 0.0);
            } else {
                self.pose(&p, seats, i, ground, tall, false);
                let head = ground - vec2(0.0, tall * 0.45);
                seats.spot(&p, i, head, tall * 0.42, false);
            }
            let role = v.known.iter().find(|k| k.0 == f.seat).map(|k| k.1);
            let ink = match role {
                Some(Role::Wolf) => PALE,
                _ if f.out => Color32::from_white_alpha(170),
                _ => Color32::WHITE,
            };
            let laid = emoji::fit(ui, &seats.name(i), &theme::bold_font(14.0), ink, w - 14.0);
            let from = pos2(
                card.center().x - laid.galley.size().x / 2.0,
                card.bottom() - 37.0,
            );
            p.galley(from, laid.galley.clone(), ink);
            laid.paint(ui, from);
            let under = pos2(card.center().x, card.bottom() - 11.0);
            let step = ((w - 24.0) / f.by.len().max(1) as f32).min(21.0);
            for (k, by) in f.by.iter().enumerate() {
                let x = under.x + (k as f32 - (f.by.len() as f32 - 1.0) / 2.0) * step;
                seats.flame_as(ui, usize::from(*by), pos2(x, under.y - 1.0), 8.5, false);
            }
            if f.by.is_empty() {
                let small = FontId::proportional(12.5);
                p.text(under, Align2::CENTER_CENTER, &f.under, small, f.ink);
            }
            if let Some(role) = role {
                let tall = (h * 0.34).clamp(28.0, 52.0);
                let at = card.right_top() + vec2(-7.0 - tall * CARD / 2.0, 7.0 + tall / 2.0);
                role_card(&p, at, tall, role, Color32::WHITE);
            }
            let mut at = card.left_top() + vec2(18.0, 18.0);
            let love = v.lovers.is_some_and(|(a, b)| a == f.seat || b == f.seat);
            for (on, icon, ink) in [
                (f.won, icons::TROPHY, GOLD),
                (!f.won && v.mayor == Some(f.seat), icons::CROWN, GOLD),
                (love, icons::HEART, ROSE),
            ] {
                if on {
                    icons::paint(&p, icon, at, 18.0, ink);
                    at.y += 21.0;
                }
            }
            if r.clicked() {
                touched = Some(f.seat);
            }
        }
        touched
    }

    fn ui_village_end(
        &mut self,
        ui: &mut egui::Ui,
        all: Rect,
        t: &Table,
        v: &WolvesView,
        seats: &Seats,
    ) {
        let Some(ending) = v.ending else { return };
        let (title, why, ink) = self::ending(ending);
        let top = self.ui_village_head(ui, all, &[title.to_string()], why, ink);
        let area = Rect::from_min_max(
            pos2(all.left() + 14.0, top + 8.0),
            pos2(all.right() - 14.0, all.bottom() - 74.0),
        );
        // Les gagnants d'abord.
        let mut order: Vec<u8> = (0..seats.all.len() as u8).collect();
        order.sort_by_key(|i| !v.winners.contains(i));
        let faces: Vec<Face> = order
            .into_iter()
            .map(|i| {
                let won = v.winners.contains(&i);
                let role = v.known.iter().find(|k| k.0 == i);
                Face {
                    seat: i,
                    out: v.dead.contains(&i) && !won,
                    on: None,
                    may: false,
                    under: role.map_or(String::new(), |k| name(k.1).to_string()),
                    ink: theme::ON_SCENE,
                    by: vec![],
                    won,
                }
            })
            .collect();
        self.ui_village(ui, area, v, seats, &faces);
        let low = pos2(all.center().x, all.bottom() - 38.0);
        if self.my_identity == t.host {
            let low = Rect::from_center_size(low, vec2(300.0, 48.0));
            let mut row = ui.new_child(egui::UiBuilder::new().max_rect(low));
            let again = Btn::main(tr("Rejouer")).icon(icons::REFRESH).wide();
            if again.show(&mut row) {
                self.act(Act::Again);
            }
        } else {
            let text = tr("Le gérant de la partie peut en relancer une.");
            let p = ui.painter().with_clip_rect(all);
            note(&p, low, all, text, PLATE, Color32::WHITE);
        }
    }

    pub(super) fn ui_wolves_setup(&mut self, ui: &mut egui::Ui, s: WolvesSetup, t: &Table) {
        let mut new = s.clone();
        let players = t.seats.len().max(MIN_VILLAGE);
        form::group(ui, tr("Réglages"), |ui| {
            let auto = WolvesSetup::default().wolves_for(players);
            let wolves = [0u8, 1, 2, 3, 4, 5].map(|n| match n {
                0 => (n, tf!("Auto ({})", auto)),
                n => (n, n.to_string()),
            });
            let help = tr("Jamais plus d'un pour deux autres joueurs");
            pills(ui, tr("Loups-garous"), help, &mut new.wolves, &wolves);
            ui.add_space(8.0);
            ui.label(theme::title(tr("Rôles")));
            form::note(ui, &cast_text(&s, players));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                for (role, on) in [
                    (Role::Seer, &mut new.seer),
                    (Role::Witch, &mut new.witch),
                    (Role::Hunter, &mut new.hunter),
                    (Role::Cupid, &mut new.cupid),
                    (Role::Girl, &mut new.girl),
                ] {
                    if pick(ui, role, *on) {
                        *on = !*on;
                    }
                }
            });
            ui.add_space(6.0);
            let help = tr("Sa voix compte double");
            form::toggle(ui, &mut new.mayor, tr("Élire un maire"), help);
            let help = tr("Montre la carte de qui meurt");
            form::toggle(ui, &mut new.reveal, tr("Révéler les rôles"), help);
            let talk = [60u16, 120, 180, 300].map(|n| (n, games::turn_label(n)));
            let help = tr("Le village peut voter plus tôt");
            pills(ui, tr("Temps de débat"), help, &mut new.talk, &talk);
        });
        if new != s {
            self.act(Act::Setup(Setup::Wolves(new)));
        }
    }
}

/// Un rôle à garder ou non. Vrai si on le touche.
fn pick(ui: &mut egui::Ui, role: Role, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(98.0, 112.0), egui::Sense::click());
    let r = r.on_hover_text(hint(role));
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, name(role)));
    let pal = theme::pal();
    let p = ui.painter();
    p.rect_filled(
        rect,
        14.0,
        theme::mix(pal.raised, pal.hover, motion::hover(ui, &r)),
    );
    if on {
        let line = Stroke::new(2.0_f32, GOLD);
        p.rect_stroke(rect, 14.0, line, egui::StrokeKind::Inside);
    }
    let tint = Color32::WHITE.gamma_multiply(if on { 1.0 } else { 0.45 });
    let at = pos2(rect.center().x, rect.top() + 46.0);
    role_card(p, at, 74.0, role, tint);
    let ink = if on { pal.strong } else { pal.dim };
    let under = pos2(rect.center().x, rect.bottom() - 15.0);
    let font = FontId::proportional(13.0);
    p.text(under, Align2::CENTER_CENTER, name(role), font, ink);
    r.clicked()
}

/// Sur la carte du jeu : le village endormi, et trois rôles.
pub fn art(p: &egui::Painter, rect: Rect) {
    let p = &p.with_clip_rect(rect.intersect(p.clip_rect()));
    p.rect_filled(rect, 20.0, look::rgb(0x0b1030));
    parlor::cover(p, rect, 20.0, "village-mini.webp", Color32::from_gray(215));
    let h = rect.height();
    for (x, tall, role) in [
        (-0.62, 0.72, Role::Seer),
        (0.62, 0.72, Role::Witch),
        (0.0, 0.88, Role::Wolf),
    ] {
        role_card(
            p,
            rect.center() + vec2(x * h, 0.0),
            tall * h,
            role,
            Color32::WHITE,
        );
    }
}

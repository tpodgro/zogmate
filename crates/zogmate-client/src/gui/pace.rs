//! La cadence des animations : fluide quand on regarde Zogmate, sobre sinon.
//!
//! Une image n'est belle que si l'écran la montre aussi longtemps que ses
//! voisines. Les images tombent donc sur des instants réguliers, un multiple de ce
//! que l'écran sait montrer : sur un écran à 360 Hz, une animation à 120 images par
//! seconde en laisse passer deux, et n'en calcule pas trois fois trop.

use eframe::egui;
use std::cell::Cell;
use std::time::{Duration, Instant};
use zogmate_client::{front, saver};

/// Ce qui réagit : une voix, un geste, un jeu. 120 images par seconde.
pub const LIVELY: Duration = Duration::from_micros(8_333);
/// Ce qui vit tout seul : le feu, une flamme au calme. 60 images par seconde.
pub const REST: Duration = Duration::from_micros(16_667);
/// On est ailleurs, et un jeu occupe un autre écran ou nos images coûtent cher : le PC
/// est d'abord à ce qu'on y fait. 30 images par seconde, bien régulières.
const GAMING: Duration = Duration::from_micros(33_333);
/// Une autre fenêtre cache la nôtre : personne ne regarde.
const COVERED: Duration = Duration::from_millis(500);

/// Part d'un cœur que nos images peuvent prendre pendant qu'on est ailleurs. Au-delà,
/// 30 par seconde suffisent.
const SHARE: f64 = 0.25;
/// Ce que coûte une image se mesure sur cette durée, et vaut pour un moment : la
/// cadence ne change pas sans cesse.
const MEASURE: Duration = Duration::from_secs(2);
const HEAVY: Duration = Duration::from_secs(60);

/// Ce que Windows sait de notre fenêtre est relu à cet intervalle.
const LOOK: Duration = Duration::from_millis(500);
/// L'écran, quand on ne le connaît pas. Un écran plus lent retient de lui-même les
/// images en trop.
const HERTZ: f64 = 144.0;

/// Ce qu'il y a autour de la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Around {
    hertz: f64,
    covered: bool,
    gaming: bool,
    /// Nos images coûtent cher sur ce PC.
    heavy: bool,
}

/// Ce que nos images ont coûté au processeur.
#[derive(Clone, Copy, Default)]
struct Cost {
    /// Début de la mesure, et ce que ce fil avait déjà pris au processeur.
    since: Option<(Instant, Duration)>,
    pictures: u32,
    heavy: Option<Instant>,
    /// Le moment le plus lourd : images par seconde, et millisecondes de processeur
    /// pour chacune.
    worst: Option<(f64, f64)>,
}

impl Cost {
    fn note(&mut self, now: Instant, spent: Option<Duration>) {
        let Some(spent) = spent else { return };
        let since = self.since.unwrap_or((now, spent));
        self.since = Some(since);
        // Une image seule, après un long repos, coûte toujours plus cher.
        if now - since.0 < MEASURE || self.pictures < 20 {
            return;
        }
        let one = spent.saturating_sub(since.1).as_secs_f64() / f64::from(self.pictures);
        let rate = f64::from(self.pictures) / (now - since.0).as_secs_f64();
        if self.worst.is_none_or(|(r, ms)| rate * one * 1e3 > r * ms) {
            self.worst = Some((rate, one * 1e3));
        }
        if one > SHARE * REST.as_secs_f64() {
            self.heavy = Some(now);
        }
        (self.since, self.pictures) = (Some((now, spent)), 0);
    }

    fn heavy(&self, now: Instant) -> bool {
        self.heavy.is_some_and(|at| now - at < HEAVY)
    }
}

/// Ce que dessiner la fenêtre a demandé de plus lourd depuis le lancement, pour le
/// rapport.
pub fn worst() -> Option<(f64, f64)> {
    COST.get().worst
}

/// Ce que ce fil d'exécution a pris au processeur depuis qu'il existe.
#[cfg(windows)]
fn spent() -> Option<Duration> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};

    const NONE: FILETIME = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut born, mut dead, mut kernel, mut user) = (NONE, NONE, NONE, NONE);
    // SAFETY : quatre dates à remplir, et le fil est le nôtre.
    let known = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut born,
            &mut dead,
            &mut kernel,
            &mut user,
        )
    };
    let time = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    // En dixièmes de microseconde.
    (known != 0).then(|| Duration::from_nanos((time(kernel) + time(user)) * 100))
}

#[cfg(not(windows))]
fn spent() -> Option<Duration> {
    None
}

thread_local! {
    /// L'heure de l'image en cours pour egui, et l'instant où elle a commencé.
    static FRAME: Cell<Option<(f64, Instant)>> = const { Cell::new(None) };
    static AROUND: Cell<Option<(Instant, Around)>> = const { Cell::new(None) };
    static COST: Cell<Cost> = Cell::default();
}

/// L'heure des animations, en secondes. Elle recommence toutes les 68 minutes : après
/// des heures, un `f32` ne saurait plus distinguer deux images qui se suivent, et
/// tout avancerait par à-coups. Jamais moins d'une seconde : zéro est l'immobilité.
pub fn clock(ctx: &egui::Context) -> f32 {
    turned(ctx.input(|i| i.time))
}

fn turned(time: f64) -> f32 {
    1.0 + time.rem_euclid(4096.0) as f32
}

/// Le temps écoulé depuis l'image d'avant, en secondes, `most` au plus. egui ne le
/// mesure que si l'image suivante est demandée tout de suite. Avec [`animate`], qui
/// attend le bon moment, son `stable_dt` vaut toujours un soixantième de seconde :
/// sur un écran à 144 Hz, tout irait plus de deux fois trop vite.
pub fn dt(ctx: &egui::Context, most: f32) -> f32 {
    ctx.input(|i| i.unstable_dt).clamp(0.0, most)
}

/// À appeler au début de chaque image.
pub fn begin(ctx: &egui::Context) {
    FRAME.set(Some((ctx.input(|i| i.time), Instant::now())));
    let mut cost = COST.get();
    cost.pictures += 1;
    COST.set(cost);
}

fn around() -> Around {
    if let Some((at, known)) = AROUND.get()
        && at.elapsed() < LOOK
    {
        return known;
    }
    let window = super::alive::window();
    let (at, mut cost) = (Instant::now(), COST.get());
    cost.note(at, spent());
    COST.set(cost);
    let now = Around {
        hertz: front::refresh_rate(window).map_or(HERTZ, f64::from),
        covered: front::covered(window),
        gaming: front::other_app_fullscreen(),
        heavy: cost.heavy(at),
    };
    AROUND.set(Some((at, now)));
    now
}

/// L'intervalle voulu, d'après ce qu'on regarde.
fn wanted(every: Duration, here: bool, around: Around) -> Duration {
    match around {
        _ if here => every,
        Around { covered: true, .. } => every.max(COVERED),
        Around { gaming, heavy, .. } if gaming || heavy => every.max(GAMING),
        _ => every.max(REST),
    }
}

/// Dans combien de temps commencer l'image suivante, quand celle-ci a commencé à
/// `start`, en secondes.
fn next(start: f64, every: f64, hertz: f64) -> f64 {
    let shown = (every * hertz).round().max(1.0);
    if shown <= 1.0 {
        // L'écran donne lui-même la cadence. S'il ne retient rien, on ne s'emballe
        // pas pour autant.
        return 0.8 / hertz;
    }
    let step = shown / hertz;
    // Un réveil un peu en avance compte pour l'instant visé.
    let slot = ((start + 0.2 * step) / step).floor() + 1.0;
    slot * step - start
}

/// Demande l'image suivante d'une animation. Rien ne s'anime dans une fenêtre
/// réduite, et presque rien quand une autre la cache.
pub fn animate(ctx: &egui::Context, every: Duration) {
    let (hidden, here, time, egui_dt) = ctx.input(|i| {
        let hidden = i.viewport().minimized == Some(true);
        (hidden, i.focused, i.time, i.predicted_dt)
    });
    if hidden {
        return;
    }
    let around = around();
    let every = match saver::cpu() || super::weak::slow() {
        true => every.max(GAMING),
        false => every,
    };
    let every = wanted(every, here, around).as_secs_f64();
    let spent =
        (FRAME.get().filter(|(t, _)| *t == time)).map_or(0.0, |(_, at)| at.elapsed().as_secs_f64());
    let wait = (next(time, every, around.hertz) - spent).max(0.0);
    // egui retire de l'attente la durée qu'il prête à une image.
    let wait = Duration::from_secs_f64(wait) + Duration::from_secs_f32(egui_dt);
    ctx.request_repaint_after(wait);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les instants où commencent les images, chacune calculée en `work` secondes.
    fn starts(every: Duration, hertz: f64, late: f64) -> Vec<f64> {
        let mut at = 10.0;
        let start = |at: &mut f64| {
            *at += next(*at, every.as_secs_f64(), hertz) + late;
            *at
        };
        (0..200).map(|_| start(&mut at)).collect()
    }

    #[test]
    fn a_fast_screen_shows_evenly_spaced_pictures() {
        for (hertz, every, rate) in [
            (360.0, LIVELY, 120.0),
            (360.0, REST, 60.0),
            (240.0, LIVELY, 120.0),
            (144.0, REST, 72.0),
            (165.0, REST, 55.0),
            (60.0, GAMING, 30.0),
        ] {
            // Le système réveille toujours un peu après l'heure demandée.
            for late in [0.0, 0.0004] {
                let all = starts(every, hertz, late);
                let mean = (all[199] - all[0]) / 199.0;
                assert!((mean * rate - 1.0).abs() < 0.01, "{hertz} {every:?} {mean}");
                for w in all.windows(2).skip(1) {
                    let gap = (w[1] - w[0]) * rate;
                    assert!((0.94..1.06).contains(&gap), "{hertz} {every:?} {gap}");
                }
            }
        }
    }

    /// Une seconde dure une seconde, quel que soit l'écran : sinon on court trop vite
    /// au refuge, et le serveur ramène sans cesse en arrière.
    #[test]
    fn a_second_lasts_a_second_on_every_screen() {
        for hertz in [30.0, 60.0, 144.0, 240.0] {
            let ctx = egui::Context::default();
            let mut sum = 0.0;
            for n in 0..=hertz as u32 {
                let raw = egui::RawInput {
                    time: Some(5.0 + f64::from(n) / hertz),
                    ..Default::default()
                };
                let _ = ctx.run(raw, |ctx| {
                    begin(ctx);
                    animate(ctx, LIVELY);
                    if n > 0 {
                        sum += dt(ctx, 0.1);
                    }
                });
            }
            assert!((sum - 1.0).abs() < 0.01, "{hertz} Hz : {sum}");
        }
    }

    /// Un réveil un peu en avance ne donne pas deux images coup sur coup.
    #[test]
    fn an_early_start_does_not_double_the_picture() {
        let step = LIVELY.as_secs_f64();
        let wait = next(100.0 * step - 0.0005, step, 360.0);
        assert!(wait > step * 0.9, "{wait}");
    }

    /// Un écran ordinaire donne sa cadence : on ne lui fait jamais attendre une image.
    #[test]
    fn an_ordinary_screen_sets_the_pace() {
        for every in [LIVELY, REST] {
            assert!(next(3.21, every.as_secs_f64(), 60.0) < 1.0 / 60.0);
        }
    }

    #[test]
    fn days_later_two_pictures_are_still_apart() {
        let day = 86_400.0;
        for i in 0..1000 {
            let at = 3.0 * day + f64::from(i) / 120.0;
            let gap = turned(at + 1.0 / 120.0) - turned(at);
            assert!((gap * 120.0 - 1.0).abs() < 0.1, "{gap}");
        }
        assert!(turned(4096.0) >= 1.0);
    }

    /// Un PC que nos images fatiguent en montre moins, et ne change pas d'avis à
    /// chaque instant.
    #[test]
    fn costly_pictures_are_noticed() {
        let start = Instant::now();
        let mut cost = Cost::default();
        let mut spent = Duration::ZERO;
        let mut run = |from: u64, each: Duration| {
            for second in from..from + 5 {
                cost.note(start + Duration::from_secs(second), Some(spent));
                cost.pictures += 30;
                spent += each * 30;
            }
            cost.heavy(start + Duration::from_secs(from + 5))
        };
        assert!(!run(0, Duration::from_millis(2)));
        assert!(run(10, Duration::from_millis(9)));
        assert!(run(20, Duration::from_millis(2)));
        assert!(!run(90, Duration::from_millis(2)));
    }

    #[cfg(windows)]
    #[test]
    fn windows_counts_what_a_thread_costs() {
        let (from, start) = (spent().unwrap(), Instant::now());
        while start.elapsed() < Duration::from_millis(200) {
            std::hint::spin_loop();
        }
        let cost = spent().unwrap() - from;
        assert!(cost > Duration::from_millis(40) && cost < Duration::from_secs(1));
    }

    #[test]
    fn we_slow_down_when_nobody_looks() {
        let mut around = Around {
            hertz: 60.0,
            covered: false,
            gaming: false,
            heavy: false,
        };
        assert_eq!(wanted(LIVELY, true, around), LIVELY);
        // Visible à côté d'une autre fenêtre : elle reste fluide.
        assert_eq!(wanted(LIVELY, false, around), REST);
        around.heavy = true;
        assert_eq!(wanted(LIVELY, false, around), GAMING);
        assert_eq!(wanted(LIVELY, true, around), LIVELY);
        (around.heavy, around.gaming) = (false, true);
        assert_eq!(wanted(REST, false, around), GAMING);
        around.covered = true;
        assert_eq!(wanted(REST, false, around), COVERED);
        // Au premier plan, rien ne la cache.
        assert_eq!(wanted(REST, true, around), REST);
    }
}

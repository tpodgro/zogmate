//! Chercher un réglage par son nom : la liste de tous les réglages, ce qui
//! correspond aux mots tapés, et la ligne qu'on montre une fois sur sa page.
//!
//! Un réglage ajouté à une page doit l'être aussi à [`SPOTS`] : un test le vérifie.
use super::form::Section;
use super::i18n::tr;
use super::prefs::{CHAT, CONTACTS, DEVELOPER, DEVICES, KEYS, LOOK, NOTICES, OVERLAY, SAVER};
use super::prefs::{CONSENT, PROFILE, SCREEN, SPARKS, UPDATES, VOICE};
use super::theme;
use eframe::egui::{self, Id};
use zogmate_proto::games::plain;

/// Volets, côté OBS de l'overlay et onglet du profil : ce qu'il faut ouvrir pour voir une ligne.
pub const ADVANCED: &str = "voix-plus";
pub const ALERTS: &str = "alertes";
pub const VOICES: &str = "voix";
pub const OBS: &str = "obs";
/// Le second onglet du profil.
pub const INFOS: &str = "infos";

/// Un réglage, là où il est écrit. Les textes sont en français, comme partout.
#[derive(Clone, Copy)]
pub struct Spot {
    pub page: usize,
    pub label: &'static str,
    /// Volet qui le contient, ou rien.
    pub scope: &'static str,
    /// Autres mots qui le trouvent, dans les deux langues.
    words: &'static str,
}

const fn at(page: usize, label: &'static str, words: &'static str) -> Spot {
    inside(page, "", label, words)
}

const fn inside(
    page: usize,
    scope: &'static str,
    label: &'static str,
    words: &'static str,
) -> Spot {
    Spot {
        page,
        label,
        scope,
        words,
    }
}

/// Les notifications n'y sont pas : elles viennent de `prefs::notices`.
#[rustfmt::skip]
pub const SPOTS: &[Spot] = &[
    at(PROFILE, "Ma flamme", "couleur pseudo avatar apparence tenue objet objets chapeau lunettes barbe yeux tatouage maquillage tenues favoris possédés color outfit outfits item items hat glasses beard tattoo makeup favorites owned"),
    inside(PROFILE, INFOS, "À propos de moi", "texte présentation bio description"),
    inside(PROFILE, INFOS, "Badges", "ancienneté récompenses succès membre depuis date création compte seniority badges achievements member since"),
    inside(PROFILE, INFOS, "Ma chaîne Twitch", "stream direct live"),
    at(DEVELOPER, "Mode Développeur", "bot bots api application identifiant développer developer"),
    at(SPARKS, "Historique de tes Sparks", "transactions mouvements reçus envoyés dépensés achats history received sent spent"),
    at(SPARKS, "Rembourser un achat", "annuler remboursement rétractation rendre retour cancel refund return"),
    at(SPARKS, "Gagner des Sparks", "activer désactiver enable disable"),
    at(SPARKS, "Parrainage", "code parrain inviter créateur influenceur sponsor invite creator"),
    at(SPARKS, "Code cadeau", "gift"),
    at(SPARKS, "Effacer ton compte Sparks", "supprimer données delete data"),
    at(DEVICES, "Ajouter un appareil", "code qr appairage téléphone scanner pair phone scan"),
    at(DEVICES, "Retrouver mon compte sur cet appareil", "récupérer code restore qr téléphone scanner connecter phone scan"),
    at(DEVICES, "Code de secours", "sauvegarde récupérer perdu clé rescue recovery backup lost"),
    at(DEVICES, "Fichier de compte", "exporter importer sauvegarde mot de passe export import backup password"),
    at(DEVICES, "Garder mes appareils synchronisés", "synchronisation sync"),
    at(VOICE, "Micro", "entrée périphérique casque input device headset microphone"),
    at(VOICE, "On t'entend bien ?", "régler tester mon micro calibrer seuil sensibilité test threshold sensitivity calibrate"),
    at(VOICE, "Mon micro s'ouvre", "activation vocale touche appuyer pour parler ptt push to talk voice"),
    at(VOICE, CONSENT, "permission accès refusé bloqué micro webcam caméra pare-feu privacy access denied blocked camera firewall"),
    at(VOICE, "Volume de mon micro", "gain amplifier fort boost loud"),
    at(VOICE, "Traitement", "son de ma voix filtre naturel processing filter natural"),
    at(VOICE, "Voix plus claire", "aigus clarté clarity"),
    at(VOICE, "Graves", "égaliseur basses equalizer"),
    at(VOICE, "Aigus", "égaliseur equalizer"),
    at(VOICE, "Couper les chocs et le ronflement", "passe-haut vibrations bureau hum rumble"),
    at(VOICE, "Éliminer le bruit de fond", "suppression réduction ventilateur souffle denoise noise suppression fan"),
    at(VOICE, "Atténuer la frappe au clavier", "bruit touches typing noise"),
    at(VOICE, "Annuler l'écho", "retour haut-parleurs cancellation speakers"),
    at(VOICE, "Touche pour parler", "ptt push to talk raccourci shortcut"),
    at(VOICE, "Sortie", "périphérique casque haut-parleurs enceintes son output device headset speakers sound"),
    at(VOICE, "Volume des voix", "autres personnes others people"),
    at(VOICE, "Même volume pour tout le monde", "égaliser normaliser normalize level"),
    inside(VOICE, ADVANCED, "Volume général", "son master sound"),
    inside(VOICE, ADVANCED, "Ce qui ouvre le micro", "activation vocale seuil déclenchement threshold gate"),
    inside(VOICE, ADVANCED, "Force contre le bruit", "réduction denoise strength"),
    inside(VOICE, ADVANCED, "Baisser les autres quand je parle", "atténuation ducking"),
    inside(VOICE, ADVANCED, "Qualité de la voix", "débit kbit bitrate opus"),
    at(SCREEN, "Partager aussi le son", "audio stream"),
    at(SCREEN, "Étirer l'image", "4/3 bandes noires stretched black bars"),
    at(SCREEN, "Accepter les chuchotements", "stream chuchoter whisper partage"),
    at(SCREEN, "Cacher mon solde de Sparks", "masquer stream points hide balance"),
    at(SCREEN, "Résolution", "qualité 720p 1080p 1440p native quality"),
    at(SCREEN, "Images par seconde", "fps fluide qualité ips smooth quality"),
    at(OVERLAY, "Afficher l'overlay", "en jeu superposition ingame"),
    at(OVERLAY, "Afficher ou masquer", "overlay raccourci touche shortcut key"),
    at(OVERLAY, "Style", "overlay apparence look"),
    at(OVERLAY, "Place à l'écran", "overlay position coin corner"),
    at(OVERLAY, "Taille", "overlay grandeur"),
    at(OVERLAY, "Opacité du fond", "overlay transparence transparency"),
    at(OVERLAY, "Seulement les personnes qui parlent", "overlay"),
    at(OVERLAY, "M'afficher aussi", "overlay moi myself"),
    at(OVERLAY, "Écran", "overlay moniteur monitor"),
    inside(OVERLAY, OBS, "Afficher qui parle dans OBS", "stream overlay intégration"),
    inside(OVERLAY, OBS, "Lien à coller dans OBS", "url source navigateur browser stream"),
    inside(OVERLAY, OBS, "Exemple pour le placer", "obs test"),
    inside(OVERLAY, OBS, "Point d'ancrage", "obs coin position corner"),
    at(CHAT, "Afficher automatiquement les images", "photos télécharger download pictures"),
    at(CONTACTS, "Accepter les pokes", "désactiver bloquer refuser block disable"),
    at(CONTACTS, "Pokes par minute, au plus", "limite flood spam limit"),
    at(CONTACTS, "Un poke fait trembler la fenêtre", "secouer wizz shake"),
    at(CONTACTS, "Lire à voix haute le message d'un poke", "synthèse vocale tts speech"),
    at(CONTACTS, "Appels directs entre amis", "téléphone p2p phone"),
    at(CONTACTS, "Personnes bloquées", "débloquer blocage ignorer unblock ignore"),
    at(LOOK, "Thème", "sombre clair couleurs mode nuit dark light colors"),
    at(LOOK, "Langue", "français anglais english french"),
    at(LOOK, "Fermeture directe", "croix fermer quitter réduire minimiser horloge fenêtre close quit minimize tray window"),
    at(LOOK, "Masquer la scène du lobby", "cacher hide"),
    at(LOOK, "Lieu du lobby", "décor scène fond background scenery"),
    at(LOOK, "Jour et nuit", "lumière heure lobby light"),
    at(LOOK, "Réduire les animations", "calme mouvements performances motion"),
    at(LOOK, "Flammes en 3D dans le lobby", "carte graphique performances gpu graphics"),
    at(LOOK, "Revoir la visite", "aide tutoriel guide help tutorial"),
    at(SAVER, "Économiser le réseau", "économie ressources connexion internet débit lag ping adsl bande passante save network bandwidth data"),
    at(SAVER, "Économiser le processeur", "économie ressources cpu performances fps lag jeu save processor"),
    at(SAVER, "Économiser la mémoire", "économie ressources ram performances save memory"),
    at(SAVER, "Économiser en plein écran", "économie automatique jeu ingame application auto full screen game save"),
    at(SAVER, "Réseau en jeu", "économie plein écran connexion lag ping full screen save"),
    at(SAVER, "Processeur en jeu", "économie plein écran cpu fps full screen save"),
    at(SAVER, "Mémoire en jeu", "économie plein écran ram full screen save"),
    at(NOTICES, "Style des sons", "sonnerie choisir changer ringtone tone pack"),
    at(NOTICES, "Activer les sons", "jeux bruitages games couper notifications muet mute"),
    at(NOTICES, "Volume", "sons notifications sounds"),
    at(NOTICES, "Tout annoncer par", "voix son notifications voice sound"),
    at(NOTICES, "Alertes à l'écran", "notifications bulles popup bubbles"),
    at(NOTICES, "Hors de Zogmate, sur le bureau", "alertes notifications réduit minimisé windows alerts minimized"),
    at(NOTICES, "Par-dessus une application en plein écran", "alertes notifications jeu alerts game"),
    at(NOTICES, "Ne garder que l'important", "sons alertes notifications remettre défaut réinitialiser reset default"),
    at(NOTICES, "Choisir les alertes", "notifications"),
    at(NOTICES, "Quelle voix", "annonces annonceur changer announcer"),
    at(NOTICES, "Quand j'ai coupé le son", "rester silencieux notifications silent quiet"),
    at(NOTICES, "Quand je partage mon écran", "rester silencieux notifications stream silent quiet"),
    at(NOTICES, "Quand une application est en plein écran", "rester silencieux notifications jeu silent quiet game"),
    at(NOTICES, "Garder les arrivées et les départs", "rester silencieux notifications silent quiet"),
    at(KEYS, "Touche pour parler", "ptt push to talk raccourci shortcut"),
    at(KEYS, "Couper ou réactiver le micro", "muet mute touche raccourci key"),
    at(KEYS, "Couper ou réactiver le son", "sourdine casque deafen touche raccourci key"),
    at(KEYS, "Partager l'écran, ou arrêter", "touche raccourci key shortcut"),
    at(KEYS, "Monter le volume général", "touche raccourci key shortcut"),
    at(KEYS, "Baisser le volume général", "touche raccourci key shortcut"),
    at(KEYS, "Afficher ou réduire Zogmate", "fenêtre touche raccourci window key shortcut"),
    at(KEYS, "Afficher ou masquer l'overlay", "touche raccourci key shortcut"),
    at(KEYS, "Répondre à qui vient de me chuchoter", "chuchotement touche raccourci whisper key"),
    at(KEYS, "Donner une touche à quelqu'un", "chuchoter raccourci whisper shortcut"),
    at(UPDATES, "Me prévenir quand une nouvelle version est disponible", "mise à jour update"),
    at(UPDATES, "L'installer automatiquement", "mise à jour update"),
    at(UPDATES, "Limiter la vitesse de téléchargement", "frein vitesse ping lent mise à jour update speed slow"),
    at(UPDATES, "Installer les mises à jour dès qu'elles arrivent", "automatique update store"),
    at(UPDATES, "Vérifier maintenant", "mise à jour version update"),
    at(UPDATES, "Nouveautés", "patch notes version changements changelog what's new"),
];

/// Un résultat possible : une page entière, ou une ligne de cette page.
#[derive(Clone)]
pub struct Entry {
    pub page: usize,
    pub label: &'static str,
    /// Où il est, sous son nom.
    pub place: String,
    pub words: &'static str,
    /// Ligne à montrer et volet à ouvrir. Rien pour une page entière.
    pub to: Option<(&'static str, &'static str)>,
}

impl Entry {
    pub fn page(page: usize, label: &'static str, section: &str, hint: &'static str) -> Self {
        Self {
            page,
            label,
            place: section.into(),
            words: hint,
            to: None,
        }
    }

    pub fn line(spot: &Spot, page: &str, group: &str, to: (&'static str, &'static str)) -> Self {
        Self {
            page: spot.page,
            label: tr(spot.label),
            place: match group {
                "" => page.into(),
                group => format!("{page} · {group}"),
            },
            words: spot.words,
            to: Some(to),
        }
    }
}

/// Le nom d'une page, d'après son numéro.
pub fn page_name(sections: &[Section], id: usize) -> Option<&'static str> {
    let mut pages = sections.iter().flat_map(|s| &s.1);
    pages.find(|p| p.id == id).map(|p| p.label)
}

fn words(text: &str) -> Vec<String> {
    let parts = text.split(|c: char| !c.is_alphanumeric());
    parts.map(plain).filter(|w| !w.is_empty()).collect()
}

/// Petits mots qu'on tape sans qu'ils disent ce qu'on cherche.
const SMALL: &[&str] = &[
    "a", "au", "aux", "d", "de", "des", "du", "en", "et", "l", "la", "le", "les", "ma", "mes",
    "mon", "the", "of", "my", "to", "un", "une",
];

/// Les mots de la recherche, sans les petits s'il y en a d'autres.
pub fn wanted(query: &str) -> Vec<String> {
    let all = words(query);
    let mut wanted = all.clone();
    wanted.retain(|w| !SMALL.contains(&w.as_str()));
    if wanted.is_empty() { all } else { wanted }
}

/// Un mot de `list` commence-t-il par celui-ci, au pluriel ou au singulier ?
fn starts(list: &[String], w: &str) -> bool {
    let short = w.strip_suffix(['s', 'x']).filter(|s| s.len() > 3);
    let short = short.unwrap_or(w);
    list.iter().any(|x| x.starts_with(short))
}

/// Chacun de ces mots se trouve-t-il dans l'un de ces textes ?
pub fn matches(wanted: &[String], texts: &[&str]) -> bool {
    let list = words(&texts.join(" "));
    wanted.iter().all(|w| starts(&list, w))
}

/// Ce que valent ces mots pour ce réglage : plus c'est petit, mieux c'est.
fn rank(wanted: &[String], entry: &Entry) -> Option<u8> {
    let label = words(entry.label);
    if wanted.iter().all(|w| starts(&label, w)) {
        let first = label.first().zip(wanted.first());
        return Some(u8::from(!first.is_some_and(|(l, w)| l.starts_with(w))));
    }
    let more = [label, words(entry.words), words(&entry.place)].concat();
    wanted.iter().all(|w| starts(&more, w)).then_some(2)
}

/// Les réglages qui correspondent, le plus proche d'abord.
pub fn search<'a>(query: &str, entries: &'a [Entry]) -> Vec<&'a Entry> {
    let wanted = wanted(query);
    if wanted.is_empty() {
        return Vec::new();
    }
    let ranked = entries.iter().filter_map(|e| Some((rank(&wanted, e)?, e)));
    let mut found: Vec<_> = ranked.collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, e)| e).collect()
}

// --- La ligne à montrer -------------------------------------------------------

/// Combien de temps elle reste éclairée.
const LIT: f64 = 2.4;

#[derive(Clone)]
struct Aim {
    label: &'static str,
    scope: &'static str,
    since: f64,
    reached: bool,
}

fn aim_id() -> Id {
    Id::new("reglage-cherche")
}

fn scope_id() -> Id {
    Id::new("volet-courant")
}

/// La page va s'ouvrir : cette ligne s'y mettra au milieu, éclairée un instant.
pub fn aim(ctx: &egui::Context, (label, scope): (&'static str, &'static str)) {
    let aim = Aim {
        label,
        scope,
        since: ctx.input(|i| i.time),
        reached: false,
    };
    ctx.data_mut(|d| d.insert_temp(aim_id(), aim));
    ctx.request_repaint();
}

fn aimed(ctx: &egui::Context) -> Option<Aim> {
    let aim: Aim = ctx.data(|d| d.get_temp(aim_id()))?;
    if ctx.input(|i| i.time) - aim.since > LIT {
        ctx.data_mut(|d| d.remove::<Aim>(aim_id()));
        return None;
    }
    Some(aim)
}

/// Ce volet doit-il s'ouvrir pour montrer la ligne cherchée ?
pub fn opens(ctx: &egui::Context, scope: &str) -> bool {
    aimed(ctx).is_some_and(|a| !a.reached && (a.scope == scope || a.label == scope))
}

/// Les lignes de `content` sont dans ce volet : un même nom peut servir ailleurs.
pub fn within<R>(ui: &mut egui::Ui, scope: &str, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let set = |ui: &egui::Ui, scope: String| {
        ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default(scope_id()), scope))
    };
    let before: String = set(ui, scope.into());
    let out = content(ui);
    set(ui, before);
    out
}

/// À appeler avant de peindre une ligne : si c'est elle qu'on cherche, la page y
/// défile et elle s'éclaire.
pub fn reached(ui: &egui::Ui, label: &str, rect: egui::Rect) {
    let Some(mut aim) = aimed(ui.ctx()).filter(|a| a.label == label) else {
        return;
    };
    let scope: String = ui.data(|d| d.get_temp(scope_id())).unwrap_or_default();
    if scope != aim.scope {
        return;
    }
    let now = ui.input(|i| i.time);
    if !aim.reached {
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
        aim.reached = true;
        aim.since = now;
        ui.data_mut(|d| d.insert_temp(aim_id(), aim.clone()));
    }
    let left = 1.0 - (now - aim.since) / LIT;
    let light = 0.26 * (left * 2.0).clamp(0.0, 1.0) as f32;
    let around = rect.expand2(egui::vec2(10.0, 0.0));
    ui.painter()
        .rect_filled(around, 12.0, theme::ORANGE.gamma_multiply(light));
    ui.ctx().request_repaint();
}

/// Comme [`reached`], pour un titre qui va être écrit ici.
pub fn title(ui: &egui::Ui, label: &str) {
    let size = egui::vec2(ui.available_width(), 24.0);
    reached(ui, label, egui::Rect::from_min_size(ui.cursor().min, size));
}

#[cfg(test)]
mod tests {
    use super::super::i18n::tests::literal;
    use super::*;

    fn entries() -> Vec<Entry> {
        // Sans traduire : un autre test change la langue pendant ce temps.
        let line = |s: &Spot| Entry {
            page: s.page,
            label: s.label,
            place: String::new(),
            words: s.words,
            to: None,
        };
        SPOTS.iter().map(line).collect()
    }

    fn first(query: &str) -> &'static str {
        let all = entries();
        search(query, &all).first().map_or("", |e| e.label)
    }

    #[test]
    fn finds_by_name_or_by_another_word() {
        assert_eq!(first("theme"), "Thème");
        assert_eq!(first("ÉCHO"), "Annuler l'écho");
        assert_eq!(first("bruit de fond"), "Éliminer le bruit de fond");
        assert_eq!(first("volume du micro"), "Volume de mon micro");
        assert_eq!(first("mode sombre"), "Thème");
        assert_eq!(first("push to talk"), "Mon micro s'ouvre");
        assert_eq!(first("fps"), "Images par seconde");
        assert_eq!(first("langues"), "Langue");
        assert_eq!(first("xyzzy"), "");
        assert_eq!(first(" ' "), "");
    }

    #[test]
    fn the_name_comes_before_the_other_words() {
        let all = entries();
        let found: Vec<_> = search("volume", &all).iter().map(|e| e.label).collect();
        assert!(found[0].starts_with("Volume"));
        assert!(found.contains(&"Monter le volume général"));
    }

    /// Chaque ligne d'une page de réglages se trouve par la recherche.
    #[test]
    fn every_setting_can_be_found() {
        // Ce qui dépend d'une autre ligne déjà trouvable, ou une voix de la liste.
        const LEFT_OUT: &[&str] = &[
            "De combien",
            "Choisie",
            "État",
            "Une autre application utilise ce lien",
        ];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gui");
        // Écrit en deux morceaux : le test des traductions lit aussi ce fichier.
        let open = ["t", "r("].concat();
        let (mut seen, mut missing) = (0, Vec::new());
        for file in ["prefs", "overlay", "keys", "update_ui", "account_ui"] {
            let code = std::fs::read_to_string(dir.join(file).with_extension("rs")).unwrap();
            let code = code.replace("\r\n", "\n");
            for call in ["toggle(", "row(", "row_from(", "pick(", "slide("] {
                for (at, _) in code.match_indices(&format!("form::{call}")) {
                    // Le nom est écrit dans l'appel, ou juste avant dans une variable.
                    let rest = &code[at..];
                    let rest = &rest[..rest.find(';').unwrap_or(rest.len())];
                    let written = rest.find(&open);
                    let named = ["label", "notify"].iter().find_map(|name| {
                        let place = rest.find(&format!(" {name},"))?;
                        written.is_none_or(|w| place < w).then_some(name)
                    });
                    let text = match named {
                        Some(name) => code[..at]
                            .rfind(&format!("let {name} = {open}"))
                            .and_then(|b| literal(&code[b + name.len() + 10..])),
                        None => written.and_then(|w| literal(&rest[w + 3..])),
                    };
                    let Some(text) = text else { continue };
                    seen += 1;
                    let known = SPOTS.iter().any(|s| s.label == text);
                    if !known && !LEFT_OUT.contains(&text.as_str()) {
                        missing.push(text);
                    }
                }
            }
        }
        assert!(seen > 50, "{seen} lignes lues");
        assert!(missing.is_empty(), "à ajouter à SPOTS : {missing:#?}");
    }

    #[test]
    fn every_name_is_translated() {
        let table = super::super::i18n::en::EN;
        for spot in SPOTS {
            let known = table.iter().any(|(fr, _)| *fr == spot.label);
            assert!(known, "sans anglais : {:?}", spot.label);
        }
    }
}

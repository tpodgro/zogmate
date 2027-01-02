//! Réglages du client, enregistrés dans le dossier de configuration.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use zogmate_client::audio::{Blocks, TransmitMode};
use zogmate_client::saver::{self, InGame, Saver};
use zogmate_client::sounds::{Notice, Sound};
use zogmate_server::chimes::{self, Set};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bookmark {
    pub address: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Épinglé dans les favoris (jamais retiré automatiquement).
    #[serde(default)]
    pub favorite: bool,
    /// Serveur hébergé par cette application : s'y connecter le démarre.
    #[serde(default)]
    pub hosted: bool,
    /// Image du serveur (identifiant du fichier rangé dans le cache).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Dossier où ce favori est rangé (0 = aucun).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub folder: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Est-ce le même serveur ? Dans `Nom#CODE`, seul le code compte : le nom
/// change quand le serveur est renommé.
pub fn same_server(a: &str, b: &str) -> bool {
    use zogmate_server::names::parse_code;
    a.eq_ignore_ascii_case(b) || parse_code(a).is_some_and(|code| parse_code(b) == Some(code))
}

/// Un dossier de serveurs dans la barre de gauche.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Folder {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    /// Déplié : ses serveurs sont visibles.
    #[serde(default)]
    pub open: bool,
}

/// Un ami : identifié par son identité (clé publique), sans compte.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Friend {
    pub identity: String,
    pub name: String,
    /// Dernier serveur où il a été vu (adresse et nom), pour le rejoindre.
    #[serde(default)]
    pub last_server: String,
    #[serde(default)]
    pub last_server_name: String,
    /// Secondes Unix.
    #[serde(default)]
    pub last_seen: u64,
    /// Clé de rendez-vous de cet ami : sert à le retrouver sans serveur.
    #[serde(default)]
    pub rendezvous: String,
    /// Ajouté avec son code ami : ma demande ne lui est pas encore parvenue.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
    /// Il n'a pas encore accepté ma demande, parvenue ou non.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waiting: bool,
}

/// Quelqu'un qui possède mon code ami demande à m'ajouter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FriendAsk {
    pub identity: String,
    pub name: String,
    pub rendezvous: String,
}

/// Quelqu'un que j'ajoute avec son code ami, pas encore retrouvé.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Invite {
    pub code: String,
    /// Pseudo écrit devant le code (peut être vide).
    #[serde(default)]
    pub name: String,
}

impl Invite {
    /// `Pseudo#CODE`, ou `#CODE`.
    pub fn label(&self) -> String {
        format!("{}#{}", self.name, self.code)
    }
}

impl Friend {
    /// Ma demande attend encore sa réponse.
    pub fn awaited(&self) -> bool {
        // Les versions précédentes ne notaient pas `waiting`. Un ami déjà
        // vu sur un serveur, lui, a accepté : il ne manque que sa clé.
        let old = self.pending && self.rendezvous.is_empty() && self.last_server.is_empty();
        self.waiting || old
    }

    /// Il a accepté, et voici sa clé.
    pub fn accept(&mut self, key: String) {
        self.rendezvous = key;
        self.pending = false;
        self.waiting = false;
    }

    pub fn tag(&self) -> String {
        zogmate_proto::tag_of(&self.identity)
    }
}

/// Touche qui chuchote à une personne, toujours la même.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhisperKey {
    pub identity: String,
    /// Pseudo au moment du choix, pour s'y retrouver dans les réglages.
    pub name: String,
    pub key: u32,
}

/// Hauteur et images par seconde d'un partage d'écran, au mieux : la taille d'origine,
/// aussi fluide que possible.
const BEST_SHARE: (u32, u32) = (0, 60);

/// Change quand le calibrage du micro ne mesure plus de la même façon.
const MIC_METHOD: u8 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub nickname: String,
    pub servers: Vec<Bookmark>,
    pub mode: TransmitMode,
    pub vad_db: i32,
    pub volume: f32,
    /// Volume de mon micro en décibels, réglé par le calibrage.
    pub mic_gain: f32,
    /// Le calibrage du micro a été fait, ou remis à plus tard.
    pub mic_checked: bool,
    /// Méthode du calibrage qui a donné ces réglages (0 : la première).
    #[serde(default)]
    pub mic_method: u8,
    /// Ce qui ouvre le micro quand on parle sans touche.
    pub gate: zogmate_client::voice::Gate,
    pub denoise: bool,
    /// Force de la suppression du bruit, de 0 à 100.
    pub denoise_level: u8,
    /// Zogmate choisit cette force. Rien : oui, sauf si elle a été réglée à la
    /// main dans une version d'avant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub denoise_auto: Option<bool>,
    /// Couper ce qui est plus grave que la voix.
    pub low_cut: bool,
    /// Rendre des aigus à un micro sourd.
    pub clarity: bool,
    /// Graves et aigus de ma voix, en décibels.
    pub bass: i8,
    pub treble: i8,
    /// Atténuer la frappe au clavier.
    pub typing: bool,
    /// Retirer du micro ce que jouent les haut-parleurs.
    pub echo: bool,
    /// Baisser ce que j'entends pendant que je parle, et de combien.
    pub duck: bool,
    pub duck_db: u8,
    pub bitrate: i32,
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// Code de touche virtuelle Windows pour « appuyer pour parler ».
    pub ptt_key: u32,
    /// Touche pour chuchoter à la dernière personne qui m'a chuchoté (0 = aucune).
    pub reply_key: u32,
    /// Touches pour chuchoter à une personne précise.
    pub whisper_keys: Vec<WhisperKey>,
    /// Raccourcis des autres fonctions (couper le micro, le son…).
    pub shortcuts: std::collections::BTreeMap<String, u32>,
    pub share_height: u32,
    pub share_fps: u32,
    /// La meilleure qualité a déjà remplacé l'ancien choix d'origine.
    #[serde(default)]
    pub share_best: bool,
    /// Mode étiré : pas de bandes noires autour d'un jeu en 4/3.
    pub share_stretched: bool,
    /// Pendant que je partage mon écran, mon solde de Sparks ne s'affiche nulle part.
    pub share_hides_sparks: bool,
    /// Masquer l'aperçu de mon propre partage (il n'est alors plus calculé).
    pub hide_share_preview: bool,
    /// Partager le son avec l'écran (dernier choix).
    pub share_audio: bool,
    /// Avec une fenêtre, partager le son de tout l'ordinateur.
    pub share_all_sound: bool,
    /// Joindre ma webcam à l'écran partagé : laquelle, où, et sa taille.
    pub share_camera: bool,
    pub camera_id: Option<u64>,
    pub camera_place: zogmate_client::screen::CameraPlace,
    pub camera_size: zogmate_client::screen::CameraSize,
    /// Ses couleurs, son cadrage et son arrière-plan.
    pub camera_look: zogmate_client::camera::effects::Look,
    /// Ceux qui regardent mon partage d'un autre canal entendent le mien. Le nom
    /// a changé en 0.24, où c'est devenu le choix de départ : l'ancien réglage,
    /// enregistré même par qui n'y avait jamais touché, ne dit rien.
    #[serde(rename = "share_channel_voices")]
    pub share_voices: bool,
    /// Ne montrer mes partages qu'à mon canal (dernier choix, fait hors d'un canal
    /// fermé : dans un canal fermé, c'est toujours le choix de départ).
    pub share_to_channel: bool,
    /// Mode Développeur : les bots, et les identifiants à leur donner.
    pub developer: bool,
    /// Mes spectateurs m'entendent même quand mon micro est coupé.
    pub stream_voice: bool,
    /// On peut me chuchoter pendant que je partage mon écran.
    pub share_whispers: bool,
    /// Disposition des partages regardés en même temps.
    pub stage_layout: super::stage::Layout,
    /// Place de la fenêtre des partages : gauche, haut, largeur, hauteur.
    pub stage_rect: Option<[f32; 4]>,
    /// Les partages s'ouvrent dans une fenêtre à part, sur l'écran de son choix.
    pub stage_apart: bool,
    /// Halo autour d'un partage en plein écran, pour ne pas le confondre avec
    /// son propre écran.
    pub stage_glow: bool,
    /// Flammes du lobby en volume, calculées par la carte graphique.
    pub solid_flames: bool,
    pub stage_window: Option<super::stage::StageWindow>,
    /// Durée du dernier clip, proposée pour le suivant, en secondes.
    pub clip_seconds: u32,
    /// Volume du lecteur de vidéos et de sons.
    pub media_volume: f32,
    pub auto_download_images: bool,
    /// Règlements acceptés : empreinte du serveur -> condensé du règlement.
    pub accepted_rules: BTreeMap<String, String>,
    /// Canaux repliés : empreinte du serveur -> leurs chemins. Pas leurs numéros,
    /// qui changent quand le serveur redémarre.
    pub folded: BTreeMap<String, BTreeSet<String>>,
    /// Adresses des serveurs que j'administre, vues en y étant.
    pub admin_of: BTreeSet<String>,
    /// Identifiant du thème (voir `theme::THEMES`).
    pub theme: String,
    pub sounds: bool,
    pub sound_volume: f32,
    /// Voix, son ou rien, pour chaque notification (`Sound::key`). Celles qui
    /// n'y sont pas suivent les réglages d'avant : voir [`Settings::notice`].
    pub notices: BTreeMap<String, Notice>,
    /// L'ensemble où prendre les sons (vide : celui de départ), et ceux pris
    /// ailleurs, un par un (`Sound::key`). Voir `zogmate_server::chimes`.
    pub sound_set: String,
    pub sound_choices: BTreeMap<String, String>,
    /// Les bruitages des jeux : crayon, cartes, jetons.
    pub game_sounds: bool,
    /// Leur volume, à part de celui des sons. Gardé quand on les coupe.
    pub game_volume: f32,
    /// Alertes à l'écran, et celles que j'ai réglées (`Sound::key`).
    pub alerts: bool,
    /// Hors de la fenêtre aussi, quand elle est réduite ou en arrière-plan.
    pub alerts_outside: bool,
    /// Même par-dessus un jeu en plein écran.
    pub alerts_full: bool,
    pub alert_choices: BTreeMap<String, bool>,
    pub sound_presence: bool,
    /// Les arrivées et les départs passent outre `quiet_live` et `quiet_full`.
    pub presence_kept: bool,
    /// Une voix annonce les évènements, comme sur TeamSpeak.
    pub sound_voice: bool,
    /// Laquelle (vide : celle qui va avec la langue).
    pub sound_speaker: String,
    /// Se taire quand j'ai coupé le son, quand je partage mon écran, quand une
    /// autre application est en plein écran.
    pub quiet_deaf: bool,
    pub quiet_live: bool,
    pub quiet_full: bool,
    pub sound_messages: bool,
    pub friends: Vec<Friend>,
    /// Codes ami saisis dont on cherche encore la personne.
    pub invites: Vec<Invite>,
    /// Demandes d'ami reçues sans serveur commun, en attente de ma réponse.
    pub asks: Vec<FriendAsk>,
    /// Identités dont j'ai refusé la demande : elle ne revient plus.
    pub refused: Vec<String>,
    /// Panneau de droite (membres) visible.
    pub show_people: bool,
    /// Accepter les pokes des autres utilisateurs.
    pub accept_pokes: bool,
    /// Pokes par minute que j'accepte d'une même personne (0 = sans limite).
    /// Rien : la limite du serveur.
    pub poke_limit: Option<u16>,
    /// Un poke reçu fait trembler la fenêtre.
    pub poke_shake: bool,
    /// Au poker, comment me prévenir que mon temps s'achève.
    pub poker_nudge: super::nudge::Options,
    /// Ma clé de rendez-vous, donnée à mes amis uniquement.
    pub rendezvous: String,
    /// Appels directs entre amis (ouvre un port pour être joignable).
    pub direct_calls: bool,
    /// Langue de l'interface : `auto` (celle du système), `fr` ou `en`.
    pub language: String,
    /// Garder les appareils du même compte synchronisés.
    pub sync_devices: bool,
    /// Combien de temps je garde mes messages privés avec chacun : le même choix
    /// sur tous mes appareils (voir `keep.rs`).
    pub kept: super::keep::Choices,
    /// Vérifier au lancement si une nouvelle version est publiée.
    pub check_updates: bool,
    /// L'installer aussi, sans rien demander.
    pub auto_update: bool,
    /// Les télécharger lentement, pour laisser la connexion au reste.
    pub limit_updates: bool,
    /// Version que cet appareil a déjà tenté d'installer tout seul.
    pub update_tried: String,
    /// La croix ferme Zogmate au lieu de le ranger près de l'horloge.
    pub close_quits: bool,
    /// On a déjà dit que la croix range Zogmate près de l'horloge.
    pub tray_told: bool,
    /// Dernière modification des réglages partagés (secondes Unix).
    pub account_updated: u64,
    /// Dossiers de serveurs de la barre de gauche.
    pub folders: Vec<Folder>,
    /// Derniers émojis utilisés, le plus récent en premier.
    pub recent_emojis: Vec<String>,
    /// Lire à voix haute le message d'un poke quand l'expéditeur le demande.
    pub poke_speech: bool,
    /// Dernière voix choisie pour mes pokes (0 = aucune).
    pub poke_voice: u8,
    /// Dernière animation choisie pour mes pokes (voir `pokes::STYLES`).
    pub poke_style: u8,
    /// Volume de toutes les voix d'un coup.
    pub voice_volume: f32,
    /// Amener toutes les voix au même volume.
    pub even_voices: bool,
    pub overlay: super::overlay::Options,
    pub obs: super::overlay::Obs,
    /// Volume choisi pour chaque personne et pour son partage d'écran, par
    /// identité (seulement ce qui diffère de 100 %).
    pub user_volumes: BTreeMap<String, f32>,
    /// Volume à rendre à ceux qui ont été coupés d'un clic.
    pub muted_volumes: BTreeMap<String, f32>,
    pub share_volumes: BTreeMap<String, f32>,
    /// Volume à rendre aux partages qui ont été coupés d'un clic.
    pub muted_shares: BTreeMap<String, f32>,
    /// Le panneau de droite montre la description du canal, pas les membres.
    /// Onglet du panneau de droite : 0 tchat, 1 membres, 2 infos.
    pub side_tab: u8,
    /// Où se regardent les partages.
    pub stage_place: super::stage::Place,
    /// Taille de l'écran du lobby, en part de la plus grande possible.
    pub screen_size: f32,
    /// La taille que le canal donnait à tous quand j'ai choisi la mienne, en
    /// pour cent : la mienne tient tant que l'autre ne change pas.
    pub screen_against: u8,
    /// Le dernier serveur où je suis entré : l'accueil y ramène en un clic.
    pub last_server: String,
    /// La visite guidée a été faite, ou refusée.
    pub toured: bool,
    /// Mon profil a été réglé au moins une fois (sinon celui que le serveur
    /// connaît déjà n'est pas remplacé).
    pub profile_set: bool,
    /// Nom du fichier de mon image de profil. Elle ne se montre plus : gardée pour
    /// ne rien perdre des réglages d'avant.
    pub avatar: String,
    pub about: String,
    /// Ma chaîne Twitch, une fois réglée (vide = aucune).
    pub twitch: Option<String>,
    /// Couleur de ma flamme et de mon pseudo, et si je l'ai déjà réglée.
    pub look: zogmate_proto::Look,
    pub look_set: bool,
    /// Lieu du lobby chez moi (0 = celui du serveur).
    pub lobby_place: u8,
    /// Lumière du lobby : 0 mon heure, 1 le jour, 2 la nuit.
    pub lobby_light: u8,
    /// Masquer la scène du lobby : les flammes sur un fond uni.
    pub scene_hidden: bool,
    /// Réduire les animations.
    pub calm: bool,
    /// Économie de ressources, propre à cet ordinateur.
    pub saver: Saver,
    /// Ce qui s'y ajoute pendant qu'une application est en plein écran.
    pub saver_game: InGame,
    /// Ma silhouette (0 = celle de mon identité).
    pub shape: u8,
    /// Sa tenue : un numéro par famille (voir `zogmate_proto::skin`), et si je l'ai
    /// déjà réglée.
    pub skin: Vec<u8>,
    pub skin_set: bool,
    /// Mes tenues enregistrées, et mes objets favoris de l'atelier.
    pub outfits: Vec<super::closet::Kept>,
    pub favorites: BTreeSet<super::closet::Item>,
    /// Je refuse les Sparks : plus rien ne part vers le registre.
    pub sparks_off: bool,
    /// J'ai demandé un serveur à Zogmate, et la réponse n'est pas réglée.
    pub offer_asked: bool,
    /// Code d'un ami ou d'un créateur, donné au premier lancement, tant que le registre n'a pas
    /// répondu.
    pub sponsor_code: String,
    /// Le registre n'a plus de compte à mon nom, je l'ai effacé.
    pub sparks_erased: bool,
    /// Dernier reçu du registre : ce que j'ai débloqué, signé.
    pub sparks_receipt: Option<zogmate_registre::signed::Receipt>,
    /// Numéro du dernier don reçu qui m'a été annoncé.
    pub sparks_gift_seen: u32,
    /// Numéro du dernier objet offert qui m'a été annoncé.
    pub sparks_present_seen: u32,
    /// Date du dernier gain d'un feedback qui m'a été annoncé.
    pub sparks_feedback_seen: u64,
    /// Dernier palier de saison qui m'a été annoncé : la saison, puis le palier.
    pub sparks_season_seen: (u32, u8),
    /// Combien de badges d'ancienneté m'ont été annoncés.
    pub sparks_medal_seen: usize,
    /// Le badge des premiers m'a été annoncé.
    pub sparks_alpha_seen: bool,
    /// Badges donnés par le registre qui m'ont été annoncés.
    pub sparks_badges_seen: Vec<u8>,
    /// Dernier jour où une envie m'a été annoncée dans la vitrine.
    pub sparks_shop_seen: u64,
    /// Gains uniques déjà reçus, que je ne veux plus voir dans la liste.
    pub sparks_hidden: Vec<String>,
    /// Ce que j'ai réussi et que le registre n'a peut-être pas encore payé, avec son
    /// jour : fermer Zogmate, pour une mise à jour par exemple, ne le perd pas.
    pub sparks_deeds: Vec<(super::sparks::Deed, u64)>,
    /// Mon code de secours, pour tenir la copie à jour. Vide : je n'en ai pas.
    pub rescue: String,
    /// Mon compte est dans un fichier, ou j'ai noté mon code de secours.
    pub backed_up: bool,
    /// Dernier rappel de sauvegarder mon compte (secondes Unix).
    pub backup_told: u64,
    /// Personnes dont je bloque quelque chose, par identité.
    pub blocked: BTreeMap<String, Blocked>,
}

/// Juste après une mise à jour, un antivirus peut tenir un fichier un instant : on
/// insiste, plutôt que de repartir sans lui.
fn read_patiently(path: &Path) -> Option<String> {
    use std::io::ErrorKind::{InvalidData, NotFound};
    for _ in 0..20 {
        match std::fs::read_to_string(path) {
            Ok(text) => return Some(text),
            Err(e) if matches!(e.kind(), NotFound | InvalidData) => return None,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
    None
}

/// Ce que je ne veux plus recevoir de quelqu'un.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Blocked {
    /// Son pseudo quand je l'ai bloqué.
    pub name: String,
    pub pokes: bool,
    pub whispers: bool,
    pub tosses: bool,
}

impl Blocked {
    pub fn what(&self) -> Blocks {
        Blocks {
            pokes: self.pokes,
            whispers: self.whispers,
            tosses: self.tosses,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // Jamais le nom du compte de l'ordinateur : c'est souvent le vrai
            // nom de la personne, et tout le monde le verrait.
            nickname: String::new(),
            servers: Vec::new(),
            mode: TransmitMode::Vad,
            vad_db: -45,
            volume: 1.0,
            mic_gain: 0.0,
            mic_checked: false,
            mic_method: MIC_METHOD,
            gate: Default::default(),
            denoise: true,
            denoise_level: 100,
            denoise_auto: None,
            low_cut: true,
            clarity: true,
            bass: 0,
            treble: 0,
            typing: true,
            echo: true,
            duck: false,
            duck_db: 10,
            bitrate: 64_000,
            input_device: None,
            output_device: None,
            // Ctrl droit ; F9 là où l'on ne reçoit pas les touches seules.
            ptt_key: if cfg!(windows) { 0xA3 } else { 0x78 },
            reply_key: 0,
            whisper_keys: Vec::new(),
            shortcuts: Default::default(),
            share_height: BEST_SHARE.0,
            share_fps: BEST_SHARE.1,
            share_best: true,
            share_stretched: false,
            share_hides_sparks: false,
            hide_share_preview: false,
            share_audio: true,
            share_all_sound: false,
            share_camera: false,
            camera_id: None,
            camera_place: Default::default(),
            camera_size: Default::default(),
            camera_look: Default::default(),
            share_voices: true,
            share_to_channel: false,
            developer: false,
            stream_voice: true,
            share_whispers: true,
            stage_layout: Default::default(),
            stage_rect: None,
            stage_apart: false,
            stage_glow: true,
            solid_flames: true,
            stage_window: None,
            clip_seconds: 30,
            media_volume: 1.0,
            auto_download_images: true,
            accepted_rules: BTreeMap::new(),
            folded: BTreeMap::new(),
            admin_of: BTreeSet::new(),
            theme: "zogmate".into(),
            sounds: true,
            game_sounds: true,
            game_volume: 1.0,
            sound_volume: 0.8,
            notices: BTreeMap::new(),
            sound_set: String::new(),
            sound_choices: BTreeMap::new(),
            alerts: true,
            alerts_outside: true,
            alerts_full: false,
            alert_choices: BTreeMap::new(),
            sound_presence: true,
            presence_kept: true,
            sound_voice: false,
            sound_speaker: String::new(),
            quiet_deaf: true,
            quiet_live: true,
            quiet_full: true,
            sound_messages: true,
            friends: Vec::new(),
            invites: Vec::new(),
            asks: Vec::new(),
            refused: Vec::new(),
            show_people: true,
            accept_pokes: true,
            poke_limit: None,
            poke_shake: true,
            poker_nudge: Default::default(),
            rendezvous: String::new(),
            direct_calls: true,
            language: "auto".into(),
            sync_devices: false,
            kept: Default::default(),
            check_updates: true,
            auto_update: true,
            limit_updates: false,
            update_tried: String::new(),
            close_quits: false,
            tray_told: false,
            account_updated: 0,
            folders: Vec::new(),
            recent_emojis: Vec::new(),
            poke_speech: true,
            poke_voice: 1,
            poke_style: 0,
            voice_volume: 1.0,
            even_voices: true,
            overlay: Default::default(),
            obs: Default::default(),
            user_volumes: BTreeMap::new(),
            muted_volumes: BTreeMap::new(),
            share_volumes: BTreeMap::new(),
            muted_shares: BTreeMap::new(),
            side_tab: 0,
            lobby_place: 0,
            lobby_light: 0,
            scene_hidden: false,
            calm: false,
            saver: Saver::default(),
            saver_game: InGame::default(),
            shape: 0,
            skin: Vec::new(),
            skin_set: false,
            outfits: Vec::new(),
            favorites: BTreeSet::new(),
            sparks_off: false,
            offer_asked: false,
            sponsor_code: String::new(),
            sparks_erased: false,
            sparks_receipt: None,
            sparks_gift_seen: 0,
            sparks_present_seen: 0,
            sparks_season_seen: (0, 0),
            sparks_medal_seen: 0,
            sparks_alpha_seen: false,
            sparks_badges_seen: Vec::new(),
            sparks_shop_seen: 0,
            sparks_feedback_seen: 0,
            sparks_hidden: Vec::new(),
            sparks_deeds: Vec::new(),
            rescue: String::new(),
            backed_up: false,
            backup_told: 0,
            stage_place: Default::default(),
            screen_size: super::stand::SIZE,
            screen_against: 0,
            last_server: String::new(),
            toured: false,
            profile_set: false,
            look: Default::default(),
            look_set: false,
            blocked: BTreeMap::new(),
            avatar: String::new(),
            about: String::new(),
            twitch: None,
        }
    }
}

/// Traitements de ma voix réglés d'un coup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voicing {
    /// Celui de tout le monde au départ.
    Auto,
    /// Le moins de traitement possible.
    Natural,
    /// Tout contre le bruit.
    Noisy,
    /// Autre chose, choisi un par un.
    Custom,
}

impl Settings {
    /// Ce qu'on entend des bruitages des jeux, de 0 à 1.
    pub fn game_loudness(&self) -> f32 {
        if self.game_sounds {
            self.game_volume.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Règle les bruitages des jeux. À zéro, ils sont coupés, et le volume d'avant
    /// attend qu'on les remette.
    pub fn set_game_loudness(&mut self, volume: f32) {
        self.game_sounds = volume > 0.0;
        if self.game_sounds {
            self.game_volume = volume.min(1.0);
        }
    }

    /// Coupe les bruitages des jeux, ou les remet assez fort pour qu'on les entende.
    pub fn toggle_game_sounds(&mut self) {
        let muted = self.game_loudness() <= 0.0;
        self.set_game_loudness(if muted {
            self.game_volume.max(0.2)
        } else {
            0.0
        });
    }

    /// Zogmate choisit la force contre le bruit.
    pub fn denoise_auto(&self) -> bool {
        self.denoise_auto.unwrap_or(self.denoise_level == 100)
    }

    pub fn voicing(&self) -> Voicing {
        [Voicing::Auto, Voicing::Natural, Voicing::Noisy]
            .into_iter()
            .find(|v| {
                let mut s = self.clone();
                s.set_voicing(*v);
                s.treatment() == self.treatment()
            })
            .unwrap_or(Voicing::Custom)
    }

    fn treatment(&self) -> impl PartialEq + use<> {
        let force = (self.denoise_auto(), self.denoise_level);
        (
            self.denoise.then_some(force),
            (self.typing, self.echo, self.low_cut, self.clarity),
            (self.bass, self.treble),
        )
    }

    pub fn set_voicing(&mut self, voicing: Voicing) {
        let natural = voicing == Voicing::Natural;
        if voicing == Voicing::Custom {
            return;
        }
        self.denoise = !natural;
        self.denoise_level = 100;
        self.denoise_auto = Some(voicing == Voicing::Auto);
        self.typing = !natural;
        self.clarity = !natural;
        self.echo = true;
        self.low_cut = true;
        (self.bass, self.treble) = (0, 0);
    }

    fn path() -> PathBuf {
        zogmate_client::net::config_dir().join("settings.toml")
    }

    pub fn load() -> Self {
        let migrated = zogmate_client::net::migrate_legacy_dir();
        let mut s = Self::read(&Self::path());
        if migrated {
            // Première ouverture sous le nouveau nom : on adopte ses couleurs.
            s.theme = "zogmate".into();
        }
        if s.rendezvous.len() != 40 {
            s.rendezvous = zogmate_client::net::random_hex(20);
            s.save();
        }
        if s.recheck_mic() | s.raise_share() {
            s.save();
        }
        s.tidy_folders();
        s
    }

    /// Le calibrage a changé : le nouveau est proposé à tous, une fois. Rien de
    /// ce qui est déjà réglé ne bouge. Vrai s'il faut enregistrer.
    fn recheck_mic(&mut self) -> bool {
        if self.mic_method == MIC_METHOD {
            return false;
        }
        self.mic_method = MIC_METHOD;
        self.mic_checked = false;
        true
    }

    /// Un partage part désormais de la meilleure qualité. Qui a gardé l'ancien choix
    /// d'origine y passe, une fois ; tout autre choix reste. Vrai s'il faut enregistrer.
    fn raise_share(&mut self) -> bool {
        if self.share_best {
            return false;
        }
        self.share_best = true;
        if (self.share_height, self.share_fps) == (1080, 15) {
            (self.share_height, self.share_fps) = BEST_SHARE;
        }
        true
    }

    /// Relit les réglages. Une mise à jour ne doit jamais les perdre : fichier
    /// abîmé ou introuvable, on reprend la copie du dernier enregistrement.
    fn read(path: &Path) -> Self {
        let copy = path.with_extension("bak");
        let load = |p: &Path| Self::parse(&read_patiently(p)?);
        if let Some(s) = load(path) {
            let _ = std::fs::copy(path, copy);
            return s;
        }
        if path.exists() {
            // Gardé à part : le prochain enregistrement l'écraserait.
            let _ = std::fs::copy(path, path.with_extension("abime"));
        }
        load(&copy).unwrap_or_default()
    }

    /// Un réglage que cette version ne comprend pas reprend sa valeur d'origine,
    /// et lui seul. `None` si le texte entier est illisible ou vide.
    fn parse(text: &str) -> Option<Self> {
        let all: toml::Table = text.parse().ok()?;
        if all.is_empty() {
            return None;
        }
        if let Ok(s) = all.clone().try_into() {
            return Some(s);
        }
        let known = all.into_iter().filter(|(key, value)| {
            let alone = toml::Table::from_iter([(key.clone(), value.clone())]);
            alone.try_into::<Self>().is_ok()
        });
        toml::Table::from_iter(known).try_into().ok()
    }

    /// Ce qui est ménagé en ce moment, plein écran compris.
    pub fn saving(&self) -> Saver {
        self.saver.with(self.saver_game, saver::full())
    }

    /// Presque rien ne bouge : je l'ai demandé, pour ménager le processeur, ou
    /// parce qu'il ne suit pas.
    pub fn still(&self) -> bool {
        self.calm || self.saving().cpu || super::weak::still()
    }

    /// Les flammes en volume, sauf s'il faut ménager l'ordinateur, ou s'il ne suit pas.
    pub fn solid(&self) -> bool {
        self.shows_solid() && !self.saving().cpu && !self.saving().memory
    }

    /// Pareil pour une flamme qu'on regarde de près, même en ménageant l'ordinateur.
    pub fn shows_solid(&self) -> bool {
        self.solid_flames && !super::weak::flat()
    }

    /// Les images du tchat s'affichent sans qu'on les demande.
    pub fn shows_images(&self) -> bool {
        self.auto_download_images && !self.saving().network
    }

    /// Les mises à jour se téléchargent toutes seules.
    pub fn fetches_updates(&self) -> bool {
        self.auto_update && !self.saving().network
    }

    /// Touches de ce raccourci (0 = aucune).
    pub fn shortcut(&self, act: super::keys::Act) -> u32 {
        self.shortcuts.get(act.id()).copied().unwrap_or(0)
    }

    /// Réglages communs à tous les appareils du compte, au format TOML :
    /// tout sauf ce qui dépend de la machine (périphériques audio, touche
    /// pour parler, volumes, serveurs hébergés ici).
    pub fn shared_toml(&self) -> String {
        let d = Settings::default();
        let mut s = self.clone();
        s.input_device = None;
        s.output_device = None;
        s.ptt_key = d.ptt_key;
        s.reply_key = d.reply_key;
        s.whisper_keys = d.whisper_keys;
        s.shortcuts = d.shortcuts;
        s.volume = d.volume;
        s.vad_db = d.vad_db;
        s.gate = d.gate;
        s.denoise = d.denoise;
        s.denoise_level = d.denoise_level;
        s.denoise_auto = d.denoise_auto;
        s.low_cut = d.low_cut;
        s.clarity = d.clarity;
        s.bass = d.bass;
        s.treble = d.treble;
        s.typing = d.typing;
        s.echo = d.echo;
        s.duck = d.duck;
        s.duck_db = d.duck_db;
        s.mic_gain = d.mic_gain;
        s.mic_checked = d.mic_checked;
        s.mic_method = d.mic_method;
        s.voice_volume = d.voice_volume;
        s.even_voices = d.even_voices;
        s.overlay = d.overlay;
        s.obs = d.obs;
        s.user_volumes = d.user_volumes;
        s.muted_volumes = d.muted_volumes;
        s.share_volumes = d.share_volumes;
        s.muted_shares = d.muted_shares;
        s.stage_layout = d.stage_layout;
        s.stage_rect = d.stage_rect;
        s.stage_apart = d.stage_apart;
        s.stage_window = d.stage_window;
        s.media_volume = d.media_volume;
        s.sync_devices = false;
        s.account_updated = 0;
        s.update_tried.clear();
        s.tray_told = d.tray_told;
        s.backup_told = d.backup_told;
        s.sparks_deeds = d.sparks_deeds;
        s.folded = d.folded;
        s.admin_of = d.admin_of;
        s.language = d.language;
        s.saver = d.saver;
        s.saver_game = d.saver_game;
        s.limit_updates = d.limit_updates;
        s.servers.retain(|b| !b.hosted);
        // « Vu pour la dernière fois » change sans cesse : chaque appareil
        // garde le sien.
        for f in &mut s.friends {
            f.last_seen = 0;
            f.last_server.clear();
            f.last_server_name.clear();
        }
        toml::to_string(&s).unwrap_or_default()
    }

    /// Adopte les réglages partagés d'un autre appareil du compte, en
    /// gardant ce qui est propre à celui-ci. Faux si le texte est illisible.
    pub fn apply_shared(&mut self, text: &str) -> bool {
        let Ok(mut r) = toml::from_str::<Settings>(text) else {
            return false;
        };
        r.input_device = self.input_device.clone();
        r.output_device = self.output_device.clone();
        r.ptt_key = self.ptt_key;
        r.reply_key = self.reply_key;
        r.whisper_keys = self.whisper_keys.clone();
        r.shortcuts = self.shortcuts.clone();
        r.volume = self.volume;
        r.vad_db = self.vad_db;
        r.gate = self.gate;
        r.denoise = self.denoise;
        r.denoise_level = self.denoise_level;
        r.denoise_auto = self.denoise_auto;
        r.low_cut = self.low_cut;
        r.clarity = self.clarity;
        r.bass = self.bass;
        r.treble = self.treble;
        r.typing = self.typing;
        r.echo = self.echo;
        r.duck = self.duck;
        r.duck_db = self.duck_db;
        r.mic_gain = self.mic_gain;
        r.mic_checked = self.mic_checked;
        r.mic_method = self.mic_method;
        r.voice_volume = self.voice_volume;
        r.even_voices = self.even_voices;
        r.overlay = self.overlay.clone();
        r.obs = self.obs.clone();
        r.user_volumes = self.user_volumes.clone();
        r.muted_volumes = self.muted_volumes.clone();
        r.share_volumes = self.share_volumes.clone();
        r.muted_shares = self.muted_shares.clone();
        r.stage_layout = self.stage_layout;
        r.stage_rect = self.stage_rect;
        r.stage_apart = self.stage_apart;
        r.stage_window = self.stage_window;
        r.media_volume = self.media_volume;
        r.language = self.language.clone();
        r.saver = self.saver;
        r.saver_game = self.saver_game;
        r.limit_updates = self.limit_updates;
        r.sync_devices = self.sync_devices;
        r.account_updated = self.account_updated;
        r.update_tried = self.update_tried.clone();
        r.tray_told = self.tray_told;
        r.backup_told = self.backup_told;
        r.sparks_deeds = self.sparks_deeds.clone();
        r.folded = self.folded.clone();
        r.admin_of = self.admin_of.clone();
        let mut servers: Vec<Bookmark> =
            self.servers.iter().filter(|b| b.hosted).cloned().collect();
        servers.extend(r.servers.into_iter().filter(|b| !b.hosted));
        r.servers = servers;
        for f in &mut r.friends {
            if let Some(mine) = self.friends.iter().find(|m| m.identity == f.identity) {
                f.last_seen = mine.last_seen;
                f.last_server = mine.last_server.clone();
                f.last_server_name = mine.last_server_name.clone();
            }
        }
        if r.rendezvous.len() != 40 {
            r.rendezvous = self.rendezvous.clone();
        }
        *self = r;
        self.tidy_folders();
        true
    }

    /// Comme [`Self::apply_shared`], pour deux appareils du même compte déjà en
    /// route. Un réglage que l'autre ne connaît pas (sa version est plus ancienne)
    /// ou que je ne comprends pas garde ma valeur, et ce qui est acquis le reste.
    /// Rien si le texte est illisible ; vrai si l'autre appareil a quelque chose à
    /// apprendre de celui-ci.
    pub fn sync_shared(&mut self, text: &str) -> Option<bool> {
        let mut all: toml::Table = text.parse().ok()?;
        all.retain(|key, value| {
            let alone = toml::Table::from_iter([(key.to_string(), value.clone())]);
            alone.try_into::<Self>().is_ok()
        });
        let mine = toml::Table::try_from(&*self).ok()?;
        // Absent des réglages d'origine, un réglage vide ne s'écrit pas : on ne peut
        // pas dire que l'autre l'ignore.
        for key in toml::Table::try_from(Self::default()).ok()?.keys() {
            if let (false, Some(value)) = (all.contains_key(key), mine.get(key)) {
                all.insert(key.clone(), value.clone());
            }
        }
        let before = self.clone();
        if !self.apply_shared(&toml::to_string(&all).ok()?) {
            return None;
        }
        Some(self.keep_marks(&before))
    }

    /// Ce qui ne se défait pas : l'autre appareil a pu l'ignorer en enregistrant
    /// ses réglages après les miens. Vrai si quelque chose lui manquait.
    fn keep_marks(&mut self, mine: &Self) -> bool {
        let marks = |s: &Self| {
            (
                (s.backed_up, s.toured),
                (s.sparks_gift_seen, s.sparks_present_seen),
                (s.sparks_feedback_seen, s.sparks_shop_seen),
                (s.sparks_season_seen, s.sparks_medal_seen),
                s.sparks_badges_seen.len(),
                s.kept.clone(),
            )
        };
        let theirs = marks(self);
        self.backed_up |= mine.backed_up;
        self.toured |= mine.toured;
        super::keep::merge(&mut self.kept, &mine.kept);
        // Compte Sparks effacé là-bas : ses numéros repartent de zéro.
        if !self.sparks_erased {
            self.sparks_gift_seen = self.sparks_gift_seen.max(mine.sparks_gift_seen);
            self.sparks_present_seen = self.sparks_present_seen.max(mine.sparks_present_seen);
            self.sparks_feedback_seen = self.sparks_feedback_seen.max(mine.sparks_feedback_seen);
            self.sparks_shop_seen = self.sparks_shop_seen.max(mine.sparks_shop_seen);
            self.sparks_season_seen = self.sparks_season_seen.max(mine.sparks_season_seen);
            self.sparks_medal_seen = self.sparks_medal_seen.max(mine.sparks_medal_seen);
            let known = self.sparks_badges_seen.clone();
            let mine_too = mine.sparks_badges_seen.iter();
            (self.sparks_badges_seen).extend(mine_too.filter(|n| !known.contains(n)));
            if self.sparks_receipt.is_none() {
                self.sparks_receipt = mine.sparks_receipt.clone();
            }
        }
        marks(self) != theirs
    }

    /// Comment cette notification se fait entendre. Sans choix, comme avant
    /// qu'on puisse choisir pour chacune.
    pub fn notice(&self, sound: Sound) -> Notice {
        use Sound::*;
        if let Some(way) = self.notices.get(sound.key()) {
            return match way {
                Notice::Voice if !sound.is_spoken() => Notice::Sound,
                way => *way,
            };
        }
        let on = match sound {
            Join | Leave => self.sound_presence,
            Message | Private | Mention => self.sound_messages,
            _ => sound.by_default(),
        };
        let quiet = matches!(sound, Message | Private | Mention | Poke | Ring | Error);
        let spoken = sound.is_spoken() && !quiet;
        match (on, self.sound_voice && spoken) {
            (false, _) => Notice::Off,
            (true, true) => Notice::Voice,
            (true, false) => Notice::Sound,
        }
    }

    /// L'ensemble où prendre le son de cette notification.
    pub fn sound_set(&self, sound: Sound) -> &'static Set {
        let own = self.sound_choices.get(sound.key());
        chimes::chosen(own.unwrap_or(&self.sound_set))
    }

    /// L'ensemble de toutes les notifications, si c'est le même.
    pub fn common_set(&self) -> Option<&'static Set> {
        let first = self.sound_set(Sound::ALL[0]);
        let same = |s: Sound| self.sound_set(s).id == first.id;
        Sound::ALL.into_iter().all(same).then_some(first)
    }

    /// Prend tous les sons dans cet ensemble.
    pub fn use_set(&mut self, set: &Set) {
        self.sound_set = set.id.into();
        self.sound_choices.clear();
    }

    pub fn some_voice(&self) -> bool {
        let mut all = Sound::ALL.iter();
        all.any(|s| self.notice(*s) == Notice::Voice)
    }

    /// Ce que font toutes les notifications actives, si c'est la même chose.
    pub fn common_notice(&self) -> Option<Notice> {
        let all = Sound::ALL.into_iter().filter(|s| s.is_spoken());
        let mut on = all.map(|s| self.notice(s)).filter(|w| *w != Notice::Off);
        let first = on.next()?;
        on.all(|w| w == first).then_some(first)
    }

    /// Passe toutes les notifications actives à la voix, ou au son.
    pub fn set_notices(&mut self, way: Notice) {
        for sound in Sound::ALL {
            let now = match self.notice(sound) {
                Notice::Off => Notice::Off,
                _ => way,
            };
            self.notices.insert(sound.key().into(), now);
        }
    }

    /// Oublie mes choix : les notifications conseillées, dites comme avant.
    pub fn usual_notices(&mut self) {
        let spoken = self.common_notice() == Some(Notice::Voice);
        self.notices.clear();
        self.alert_choices.clear();
        self.use_set(chimes::chosen(""));
        (self.sound_presence, self.sound_messages) = (true, true);
        if spoken {
            self.set_notices(Notice::Voice);
        }
    }

    pub fn save(&self) {
        self.write(&Self::path());
    }

    /// Écrit à côté, puis remplace d'un coup : une mise à jour qui ferme
    /// l'application à ce moment-là ne laisse pas un fichier coupé.
    fn write(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(text) = toml::to_string_pretty(self) else {
            return;
        };
        let new = path.with_extension("new");
        // Des mots de passe de serveurs y sont : il n'est lisible que par ce compte.
        let written = zogmate_client::net::write_secret_synced(&new, text.as_bytes())
            .and_then(|()| std::fs::rename(&new, path))
            // Un antivirus peut tenir le fichier : on écrit alors dedans.
            .or_else(|_| zogmate_client::net::write_secret(path, text.as_bytes()));
        match written {
            // La copie suit : si elle sert un jour, il n'y manquera rien.
            Ok(()) => drop(std::fs::copy(path, path.with_extension("bak"))),
            Err(e) => tracing::warn!("enregistrement des réglages : {e}"),
        }
    }

    /// Retient l'image d'un serveur connu. Renvoie vrai si elle a changé.
    pub fn set_icon(&mut self, address: &str, icon: Option<String>) -> bool {
        match self.servers.iter_mut().find(|b| b.address == address) {
            Some(b) if b.icon != icon => {
                b.icon = icon;
                true
            }
            _ => false,
        }
    }

    /// Mémorise un serveur (le plus récent en premier). Les favoris gardent
    /// leur place et ne sont jamais retirés automatiquement, même rejoints
    /// par une invitation écrite autrement que la leur.
    ///
    /// `joined` : la personne vient de le rejoindre, il entre dans les favoris.
    /// Faux après une coupure : un serveur retiré exprès ne revient pas seul.
    pub fn remember_server(
        &mut self,
        address: &str,
        name: &str,
        password: Option<String>,
        joined: bool,
    ) {
        self.last_server = address.into();
        let same = |b: &Bookmark| same_server(&b.address, address);
        let icon = self
            .servers
            .iter()
            .filter(|b| same(b))
            .find_map(|b| b.icon.clone());
        if let Some(i) = self.servers.iter().position(|b| b.favorite && same(b)) {
            let b = &mut self.servers[i];
            b.address = address.into();
            b.name = name.into();
            b.password = password;
            b.icon = icon;
            // Le même, retenu une autre fois sous une autre écriture.
            let mut n = 0;
            self.servers.retain(|b| {
                n += 1;
                n - 1 == i || !same(b)
            });
            self.tidy_folders();
            return;
        }
        self.servers.retain(|b| !same(b));
        let first_recent = self
            .servers
            .iter()
            .position(|b| !b.favorite)
            .unwrap_or(self.servers.len());
        self.servers.insert(
            first_recent,
            Bookmark {
                address: address.into(),
                name: name.into(),
                password,
                favorite: joined,
                hosted: false,
                icon,
                folder: 0,
            },
        );
        // Au plus 8 serveurs récents, en plus des favoris.
        let mut recents = 0;
        self.servers.retain(|b| {
            if b.favorite {
                return true;
            }
            recents += 1;
            recents <= 8
        });
    }

    /// Retient un émoji utilisé, pour l'onglet « Récents ».
    pub fn use_emoji(&mut self, emoji: &str) {
        self.recent_emojis.retain(|e| e != emoji);
        self.recent_emojis.insert(0, emoji.to_string());
        self.recent_emojis.truncate(super::emoji::RECENT);
    }

    // --- Dossiers de serveurs ------------------------------------------

    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    /// Oublie les dossiers vides et les rangements devenus invalides.
    pub fn tidy_folders(&mut self) {
        let known: Vec<u32> = self.folders.iter().map(|f| f.id).collect();
        for b in &mut self.servers {
            if b.folder != 0 && (!b.favorite || !known.contains(&b.folder)) {
                b.folder = 0;
            }
        }
        let used: Vec<u32> = self.servers.iter().map(|b| b.folder).collect();
        self.folders.retain(|f| used.contains(&f.id));
    }

    /// Déplace le favori `address` juste après le favori d'indice `after`.
    fn move_after(&mut self, address: &str, after: &str) {
        let Some(from) = self.servers.iter().position(|b| b.address == address) else {
            return;
        };
        let b = self.servers.remove(from);
        let at = self
            .servers
            .iter()
            .position(|x| x.address == after)
            .map_or(self.servers.len(), |i| i + 1);
        self.servers.insert(at, b);
    }

    /// Un favori est déposé sur un autre : il rejoint son dossier, ou les
    /// deux forment un nouveau dossier.
    pub fn group_servers(&mut self, dragged: &str, target: &str) {
        if dragged == target {
            return;
        }
        let Some(folder) = self
            .servers
            .iter()
            .find(|b| b.address == target && b.favorite)
            .map(|b| b.folder)
        else {
            return;
        };
        if !self.is_favorite(dragged) {
            return;
        }
        let folder = if folder != 0 {
            folder
        } else {
            let id = self.folders.iter().map(|f| f.id).max().unwrap_or(0) + 1;
            self.folders.push(Folder {
                id,
                name: String::new(),
                open: true,
            });
            id
        };
        for b in &mut self.servers {
            if b.address == dragged || b.address == target {
                b.folder = folder;
            }
        }
        self.move_after(dragged, target);
        self.tidy_folders();
    }

    /// Un favori est déposé sur un dossier : il s'y range, en dernier.
    pub fn move_to_folder(&mut self, dragged: &str, folder: u32) {
        if self.folder(folder).is_none() || !self.is_favorite(dragged) {
            return;
        }
        let last = self
            .servers
            .iter()
            .rev()
            .find(|b| b.folder == folder && b.address != dragged)
            .map(|b| b.address.clone());
        if let Some(b) = self.servers.iter_mut().find(|b| b.address == dragged) {
            b.folder = folder;
        }
        if let Some(last) = last {
            self.move_after(dragged, &last);
        }
        self.tidy_folders();
    }

    /// Sort un favori de son dossier : il se place juste en dessous.
    pub fn leave_folder(&mut self, address: &str) {
        let Some(folder) = self
            .servers
            .iter()
            .find(|b| b.address == address)
            .map(|b| b.folder)
            .filter(|f| *f != 0)
        else {
            return;
        };
        let last = self
            .servers
            .iter()
            .rev()
            .find(|b| b.folder == folder && b.address != address)
            .map(|b| b.address.clone());
        if let Some(b) = self.servers.iter_mut().find(|b| b.address == address) {
            b.folder = 0;
        }
        if let Some(last) = last {
            self.move_after(address, &last);
        }
        self.tidy_folders();
    }

    /// Défait un dossier : ses serveurs restent en favoris, à la même place.
    pub fn dissolve_folder(&mut self, folder: u32) {
        for b in &mut self.servers {
            if b.folder == folder {
                b.folder = 0;
            }
        }
        self.tidy_folders();
    }

    pub fn is_favorite(&self, address: &str) -> bool {
        self.servers
            .iter()
            .any(|b| b.favorite && b.address == address)
    }

    /// Ajoute ou retire un serveur des favoris.
    pub fn set_favorite(&mut self, address: &str, name: &str, favorite: bool) {
        match self
            .servers
            .iter()
            .position(|b| same_server(&b.address, address))
        {
            Some(i) => {
                let mut b = self.servers.remove(i);
                b.favorite = favorite;
                if !favorite {
                    b.folder = 0;
                }
                let at = self
                    .servers
                    .iter()
                    .position(|x| !x.favorite)
                    .unwrap_or(self.servers.len());
                self.servers.insert(at, b);
            }
            None if favorite => {
                let at = self
                    .servers
                    .iter()
                    .position(|x| !x.favorite)
                    .unwrap_or(self.servers.len());
                self.servers.insert(
                    at,
                    Bookmark {
                        address: address.into(),
                        name: name.into(),
                        password: None,
                        favorite: true,
                        hosted: false,
                        icon: None,
                        folder: 0,
                    },
                );
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_registre::rules::First;

    #[test]
    fn the_muted_game_comes_back_at_its_volume() {
        let mut s = Settings::default();
        s.set_game_loudness(0.4);
        s.toggle_game_sounds();
        assert_eq!(s.game_loudness(), 0.0);
        s.toggle_game_sounds();
        assert_eq!(s.game_loudness(), 0.4);
        // Glissé jusqu'à zéro, on ne le remet pas inaudible.
        s.set_game_loudness(0.01);
        s.set_game_loudness(0.0);
        s.toggle_game_sounds();
        assert_eq!(s.game_loudness(), 0.2);
    }

    #[test]
    fn a_new_calibration_is_offered_once() {
        let load = |text: &str| {
            let mut s: Settings = toml::from_str(text).unwrap();
            let save = s.recheck_mic();
            assert!(!s.recheck_mic());
            (save, s.mic_gain, s.vad_db, s.mic_checked)
        };
        let old = "mic_gain = 25.0\nvad_db = -32\nmic_checked = true";
        assert_eq!(load(old), (true, 25.0, -32, false));
        let by_hand = "mic_gain = 0.0\nvad_db = -50\nmic_checked = true";
        assert_eq!(load(by_hand), (true, 0.0, -50, false));
        let new = "mic_gain = 6.0\nvad_db = -52\nmic_checked = true\nmic_method = 2";
        assert_eq!(load(new), (true, 6.0, -52, false));
        let live = "mic_gain = 6.0\nvad_db = -52\nmic_checked = true\nmic_method = 3";
        assert_eq!(load(live), (false, 6.0, -52, true));
        assert!(!Settings::default().recheck_mic());
    }

    #[test]
    fn the_webcam_stays_where_it_was_dropped() {
        use zogmate_client::screen::CameraPlace::*;
        for place in [Free(1234, 10_000), TopLeft] {
            let look = zogmate_client::camera::effects::Look {
                zoom: 150,
                behind: zogmate_client::camera::effects::Behind::Scene,
                place: 11,
                moving: false,
                ..Default::default()
            };
            let set = Settings {
                camera_place: place,
                camera_look: look.clone(),
                ..Default::default()
            };
            let text = toml::to_string_pretty(&set).unwrap();
            let back = Settings::parse(&text).unwrap();
            assert_eq!(back.camera_place, place);
            assert_eq!(back.camera_look, look);
        }
    }

    #[test]
    fn an_update_keeps_what_was_set() {
        // Réglages d'une version d'avant la 0.19.2.
        let old = "volume = 0.4\n[user_volumes]\nfort = 0.4\nmuet = 0.0\nfaible = 1.8";
        let mut s = Settings::parse(old).unwrap();
        s.recheck_mic();
        assert_eq!((s.volume, s.user_volumes.len()), (0.4, 3));
        // Une valeur qui n'existe plus ne fait perdre qu'elle.
        let s = Settings::parse(&format!("stage_layout = \"Disparu\"\n{old}")).unwrap();
        assert_eq!((s.volume, s.user_volumes.len()), (0.4, 3));
        assert_eq!(s.stage_layout, Settings::default().stage_layout);
    }

    #[test]
    fn the_settings_of_0_27_come_back_unchanged() {
        // Fichier écrit par la 0.27.0, avec des volumes et un micro réglés à la main.
        let old = include_str!("tests/settings-0.27.0.toml");
        let mut s = Settings::parse(old).unwrap();
        s.recheck_mic();
        let new: toml::Table = toml::to_string_pretty(&s).unwrap().parse().unwrap();
        for (key, value) in old.parse::<toml::Table>().unwrap() {
            // Témoin d'une remise à zéro, écoute de tous les streams et clé GIPHY
            // personnelle : ces trois-là ne sont plus enregistrés.
            if !["volumes_reset", "stage_all_sounds", "giphy_key"].contains(&key.as_str()) {
                assert_eq!(new.get(&key), Some(&value), "{key}");
            }
        }
    }

    #[test]
    fn an_old_giphy_key_is_forgotten() {
        // Une clé saisie avant le retrait du réglage ne gêne pas la lecture du
        // reste, et disparaît au prochain enregistrement.
        let s = Settings::parse("volume = 0.4\ngiphy_key = \"abcdefghij0123456789\"").unwrap();
        assert_eq!(s.volume, 0.4);
        assert!(!toml::to_string_pretty(&s).unwrap().contains("giphy"));
    }

    #[test]
    fn a_share_starts_at_its_best() {
        let new = Settings::default();
        assert_eq!((new.share_height, new.share_fps), (0, 60));
        assert!(new.share_audio && new.share_voices && !new.share_to_channel);
        // L'ancien choix d'origine y passe une fois ; repris ensuite, il reste.
        let mut s = Settings::parse("share_height = 1080\nshare_fps = 15").unwrap();
        assert!(s.raise_share());
        assert_eq!((s.share_height, s.share_fps), (0, 60));
        (s.share_height, s.share_fps) = (1080, 15);
        assert!(!s.raise_share());
        assert_eq!((s.share_height, s.share_fps), (1080, 15));
        // Un choix fait à la main ne bouge pas.
        let mut s = Settings::parse("share_height = 720\nshare_fps = 60").unwrap();
        s.raise_share();
        assert_eq!((s.share_height, s.share_fps), (720, 60));
    }

    #[test]
    fn the_way_my_voice_is_treated() {
        // Réglages de la 0.27.0 : jamais touchés, puis choisis à la main.
        let s = Settings::parse("denoise = true\ndenoise_level = 100").unwrap();
        assert_eq!(s.voicing(), Voicing::Auto);
        let mut s = Settings::parse("denoise = true\ndenoise_level = 60").unwrap();
        assert!(!s.denoise_auto() && s.voicing() == Voicing::Custom);
        let s_off = Settings::parse("denoise = false").unwrap();
        assert!(!s_off.denoise);
        for v in [Voicing::Natural, Voicing::Noisy, Voicing::Auto] {
            s.set_voicing(v);
            assert_eq!(s.voicing(), v);
        }
        s.treble = 3;
        assert_eq!(s.voicing(), Voicing::Custom);
    }

    #[test]
    fn a_damaged_file_gives_back_the_last_good_settings() {
        let dir = std::env::temp_dir().join(format!("zogmate-reglages-{}", std::process::id()));
        let path = dir.join("settings.toml");
        let mut s = Settings {
            volume: 0.4,
            ..Default::default()
        };
        s.user_volumes.insert("fort".into(), 0.3);
        s.write(&path);
        assert_eq!(Settings::read(&path).volume, 0.4);
        // Enregistrer par-dessus un fichier existant marche aussi.
        s.volume = 0.5;
        s.write(&path);
        // Sans même relancer Zogmate, la copie a le dernier enregistrement.
        for broken in ["", "volume = 0.", "volume = 0.2\n[user_vol"] {
            std::fs::write(&path, broken).unwrap();
            let s = Settings::read(&path);
            assert_eq!((s.volume, s.user_volumes["fort"]), (0.5, 0.3), "{broken}");
        }
        std::fs::remove_file(&path).unwrap();
        assert_eq!(Settings::read(&path).volume, 0.5);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_request_waits_until_it_is_accepted() {
        let read = |more: &str| {
            let text = format!("identity = \"id\"\nname = \"Léa\"\n{more}");
            toml::from_str::<Friend>(&text).unwrap()
        };
        assert!(!read("").awaited());
        // Arrivée chez elle, mais sans réponse.
        let mut lea = read("rendezvous = \"r\"\nwaiting = true");
        assert!(lea.awaited());
        lea.accept("k".into());
        assert!(!lea.awaited() && !lea.pending);
        assert_eq!(lea.rendezvous, "k");
        // Demande faite avec une version plus ancienne.
        assert!(read("pending = true").awaited());
        assert!(!read("pending = true\nlast_server = \"ici\"").awaited());
        // J'ai accepté la sienne : seule ma réponse est en route.
        assert!(!read("pending = true\nrendezvous = \"r\"").awaited());

        // Une demande reçue est encore là au prochain démarrage.
        let mut s = Settings::default();
        s.asks.push(FriendAsk {
            identity: "id".into(),
            name: "Max".into(),
            rendezvous: "r".repeat(40),
        });
        let text = toml::to_string(&s).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap().asks, s.asks);
    }

    #[test]
    fn shared_settings_keep_device_specifics() {
        let friend = |name: &str, seen: u64| Friend {
            identity: format!("id-{name}"),
            name: name.into(),
            last_server: "ici".into(),
            last_server_name: "Ici".into(),
            last_seen: seen,
            rendezvous: "r".repeat(40),
            pending: false,
            waiting: false,
        };
        let bookmark = |address: &str, hosted: bool| Bookmark {
            address: address.into(),
            name: address.into(),
            password: None,
            favorite: true,
            hosted,
            icon: None,
            folder: 0,
        };
        // Appareil d'origine.
        let mut a = Settings {
            nickname: "Thomas".into(),
            theme: "nuit".into(),
            saver: Saver {
                cpu: true,
                ..Default::default()
            },
            input_device: Some("Micro A".into()),
            ptt_key: 0x41,
            rendezvous: "a".repeat(40),
            ..Default::default()
        };
        a.servers = vec![
            bookmark("Les-copains#0123456789", false),
            bookmark("127.0.0.1", true),
        ];
        a.friends = vec![friend("Léa", 500)];
        let shared = a.shared_toml();
        assert!(!shared.contains("Micro A"));
        assert!(!shared.contains("127.0.0.1"), "serveur hébergé partagé");

        // Nouvel appareil, avec ses propres périphériques et son serveur.
        let mut b = Settings {
            nickname: "Autre".into(),
            input_device: Some("Micro B".into()),
            ptt_key: 0x42,
            saver: Saver {
                network: true,
                ..Default::default()
            },
            saver_game: InGame {
                on: true,
                memory: false,
                ..Default::default()
            },
            sync_devices: true,
            ..Default::default()
        };
        b.servers = vec![bookmark("192.168.1.2", true)];
        b.friends = vec![friend("Léa", 900)];
        assert!(b.apply_shared(&shared));
        assert_eq!(b.nickname, "Thomas");
        assert_eq!(b.theme, "nuit");
        assert_eq!(b.rendezvous, a.rendezvous);
        assert_eq!(b.input_device.as_deref(), Some("Micro B"));
        assert_eq!(b.ptt_key, 0x42);
        assert!(b.sync_devices);
        assert!(b.saver.network && !b.still());
        assert!(b.saver_game.on && !b.saver_game.memory);
        let addresses: Vec<&str> = b.servers.iter().map(|s| s.address.as_str()).collect();
        assert_eq!(addresses, ["192.168.1.2", "Les-copains#0123456789"]);
        assert_eq!(b.friends[0].last_seen, 900);
        // Les deux appareils partagent désormais exactement la même chose.
        assert_eq!(b.shared_toml(), shared);
        assert!(!b.apply_shared("ceci n'est pas du TOML ["));
    }

    /// Un autre appareil, resté sur une version d'avant ou réglé sans savoir,
    /// ne me fait rien perdre.
    #[test]
    fn another_device_never_undoes_what_is_done() {
        let mut mine = Settings {
            backed_up: true,
            toured: true,
            sparks_gift_seen: 4,
            sparks_season_seen: (0, 3),
            poke_shake: !Settings::default().poke_shake,
            ..Default::default()
        };
        mine.sparks_deeds
            .push((super::super::sparks::Deed::First(First::Clip), 9));
        let theirs = Settings {
            nickname: "Thomas".into(),
            sparks_gift_seen: 6,
            ..Default::default()
        };
        // Sa version ne connaît pas ce réglage, et la mienne ne comprend pas l'autre.
        let mut text: toml::Table = theirs.shared_toml().parse().unwrap();
        text.remove("poke_shake");
        text.insert("mode".into(), "Inconnu".into());
        let text = toml::to_string(&text).unwrap();
        let shake = mine.poke_shake;
        assert_eq!(mine.sync_shared(&text), Some(true));
        assert_eq!(mine.nickname, "Thomas");
        assert!(mine.backed_up && mine.toured && mine.poke_shake == shake);
        assert_eq!(
            (mine.sparks_gift_seen, mine.sparks_season_seen),
            (6, (0, 3))
        );
        assert_eq!(mine.sparks_deeds.len(), 1);
        // L'autre l'apprend à son tour, et la discussion s'arrête là.
        let mut theirs = theirs;
        assert_eq!(theirs.sync_shared(&mine.shared_toml()), Some(false));
        assert!(theirs.backed_up);
        assert_eq!(mine.sync_shared(&theirs.shared_toml()), Some(false));
        assert_eq!(mine.sync_shared("ceci n'est pas du TOML ["), None);
    }

    /// Les durées choisies sur deux appareils se réunissent, même avec une
    /// version qui ne les connaît pas.
    #[test]
    fn kept_choices_follow_the_account() {
        let with = |key: &str, choice| Settings {
            kept: [(key.to_string(), choice)].into(),
            ..Default::default()
        };
        let (mut a, mut b) = (with("x", (5, 30)), with("y", (6, 7)));
        assert_eq!(a.sync_shared(&b.shared_toml()), Some(true));
        assert_eq!(a.kept, [("x".into(), (5, 30)), ("y".into(), (6, 7))].into());
        assert_eq!(b.sync_shared(&a.shared_toml()), Some(false));
        assert_eq!(a.kept, b.kept);
        let mut old: toml::Table = Settings::default().shared_toml().parse().unwrap();
        old.remove("kept");
        a.sync_shared(&toml::to_string(&old).unwrap()).unwrap();
        assert_eq!(a.kept, b.kept);
    }

    /// Une mise à jour ferme Zogmate avant la réponse du registre.
    #[test]
    fn a_deed_waits_for_the_next_launch() {
        use super::super::sparks::Deed;
        let deeds = vec![
            (Deed::First(First::Clip), 3),
            (Deed::Quest(zogmate_registre::rules::Quest::Poke), 20_000),
        ];
        let s = Settings {
            sparks_deeds: deeds.clone(),
            ..Default::default()
        };
        let text = toml::to_string_pretty(&s).unwrap();
        assert_eq!(Settings::parse(&text).unwrap().sparks_deeds, deeds);
        assert!(!s.shared_toml().contains("poke = "));
    }

    #[test]
    fn my_flame_follows_my_account() {
        let worn = Settings {
            look: zogmate_proto::Look {
                badge: Some(0x33AAFF),
                name: Some(0x33AAFF),
                ..Default::default()
            },
            look_set: true,
            shape: 3,
            skin: vec![1, 0, 2],
            skin_set: true,
            outfits: vec![super::super::closet::Kept {
                name: "Soirée".into(),
                color: Some(0x33AAFF),
                shape: 3,
                skin: vec![1, 0, 2],
            }],
            favorites: [(0, 1), (2, 2)].into(),
            ..Default::default()
        };
        let mut new = Settings::default();
        assert!(new.apply_shared(&worn.shared_toml()));
        assert_eq!(new.look, worn.look);
        assert_eq!((new.shape, &new.skin), (3, &worn.skin));
        assert!(new.look_set && new.skin_set);
        assert_eq!(new.outfits, worn.outfits);
        assert_eq!(new.favorites, worn.favorites);
    }

    #[test]
    fn folders_group_and_release_servers() {
        let mut s = Settings::default();
        for name in ["a", "b", "c", "d"] {
            s.set_favorite(name, name, true);
        }
        let order = |s: &Settings| -> Vec<(String, u32)> {
            s.servers
                .iter()
                .map(|b| (b.address.clone(), b.folder))
                .collect()
        };
        // « d » déposé sur « a » : nouveau dossier, « d » vient juste après « a ».
        s.group_servers("d", "a");
        let folder = s.folders[0].id;
        assert_eq!(
            order(&s),
            [
                ("a".to_string(), folder),
                ("d".to_string(), folder),
                ("b".to_string(), 0),
                ("c".to_string(), 0)
            ]
        );
        // « c » déposé sur le dossier : rangé en dernier.
        s.move_to_folder("c", folder);
        assert_eq!(s.servers[2].address, "c");
        assert_eq!(s.servers[2].folder, folder);
        // « b » déposé sur un membre du dossier : il le rejoint, sans en créer un autre.
        s.group_servers("b", "d");
        assert_eq!(s.folders.len(), 1);
        assert!(s.servers.iter().all(|b| b.folder == folder));
        // Sortie d'un serveur : il se place sous le dossier.
        s.leave_folder("a");
        assert_eq!(s.servers.last().unwrap().address, "a");
        assert_eq!(s.servers.last().unwrap().folder, 0);
        // Retirer des favoris sort du dossier ; un dossier vide disparaît.
        s.dissolve_folder(folder);
        assert!(s.folders.is_empty());
        assert!(s.servers.iter().all(|b| b.folder == 0));
        // Se déposer sur soi-même ne crée rien.
        s.group_servers("a", "a");
        assert!(s.folders.is_empty());
    }

    /// Rejoint par une invitation à son ancien nom, un favori reste un seul
    /// favori, à sa place et dans son dossier.
    #[test]
    fn a_favorite_stays_one_however_its_invitation_is_written() {
        let mut s = Settings::default();
        s.set_favorite("Ancien#K7QF2M9XTB", "Ancien", true);
        s.set_favorite("b.fr", "b", true);
        s.group_servers("b.fr", "Ancien#K7QF2M9XTB");
        let folder = s.servers[0].folder;
        // Déjà retenu en double par une version d'avant.
        let mut double = s.servers[0].clone();
        double.address = "nouveau#k7qf2m9xtb".into();
        (double.favorite, double.folder) = (false, 0);
        double.icon = Some("image".into());
        s.servers.push(double);

        s.remember_server("Nouveau#K7QF2M9XTB", "Nouveau", None, false);
        assert_eq!(s.servers.len(), 2);
        let b = &s.servers[0];
        assert_eq!(
            (b.address.as_str(), b.folder),
            ("Nouveau#K7QF2M9XTB", folder)
        );
        assert!(b.favorite);
        assert_eq!(b.icon.as_deref(), Some("image"));
        assert!(s.is_favorite("Nouveau#K7QF2M9XTB"));

        // Ajouté encore à la main : toujours un seul.
        s.set_favorite("Ancien#K7QF2M9XTB", "Ancien", true);
        assert_eq!(s.servers.len(), 2);
        // Un autre code, ou une adresse, est un autre serveur.
        assert!(!same_server("Nouveau#K7QF2M9XTB", "Nouveau#K7QF2M9XTC"));
        assert!(!same_server("a.fr", "b.fr"));
    }

    /// Un serveur rejoint reste dans la barre. Retiré, il n'y revient que si
    /// on le rejoint encore, pas après une simple coupure.
    #[test]
    fn a_joined_server_becomes_a_favorite_until_removed() {
        let mut s = Settings::default();
        s.set_favorite("a.fr", "a", true);
        s.remember_server("b.fr", "b", None, true);
        assert!(s.is_favorite("b.fr"));
        // En dernier : l'ordre choisi ne bouge pas.
        assert_eq!(s.servers[1].address, "b.fr");

        s.set_favorite("b.fr", "b", false);
        s.remember_server("b.fr", "b", None, false);
        assert!(!s.is_favorite("b.fr"));
        s.remember_server("a.fr", "a", None, true);
        assert!(!s.is_favorite("b.fr"));
        s.remember_server("b.fr", "b", None, true);
        assert!(s.is_favorite("b.fr"));
    }

    #[test]
    fn recent_emojis_keep_the_latest_first() {
        let mut s = Settings::default();
        s.use_emoji("😀");
        s.use_emoji("👍");
        s.use_emoji("😀");
        assert_eq!(s.recent_emojis, ["😀", "👍"]);
    }

    /// Un ensemble pour tout, puis un son pris ailleurs.
    #[test]
    fn each_sound_can_come_from_another_set() {
        let mut s = Settings::default();
        assert_eq!(s.common_set().unwrap().id, "zogmate");
        s.use_set(chimes::chosen("doux"));
        s.sound_choices
            .insert(Sound::Ring.key().into(), "arcade".into());
        let text = toml::to_string_pretty(&s).unwrap();
        let mut s: Settings = toml::from_str(&text).unwrap();
        assert_eq!(s.sound_set(Sound::Join).id, "doux");
        assert_eq!(s.sound_set(Sound::Ring).id, "arcade");
        assert!(s.common_set().is_none());
        s.usual_notices();
        assert_eq!(s.common_set().unwrap().id, "zogmate");
    }

    /// Mes choix d'avant valent toujours, tant que je n'ai pas choisi mieux.
    #[test]
    fn each_notice_starts_as_it_was() {
        let mut s = Settings::default();
        assert_eq!(s.common_notice(), Some(Notice::Sound));
        (s.sound_voice, s.sound_messages) = (true, false);
        assert_eq!(s.notice(Sound::Join), Notice::Voice);
        assert_eq!(s.notice(Sound::Message), Notice::Off);
        assert_eq!(s.notice(Sound::Poke), Notice::Sound);
        assert_eq!(s.common_notice(), None);
        s.set_notices(Notice::Voice);
        assert_eq!(s.notice(Sound::Poke), Notice::Voice);
        assert_eq!(s.notice(Sound::Message), Notice::Off);
        assert_eq!(s.common_notice(), Some(Notice::Voice));
        assert_eq!(s.notice(Sound::Whisper), Notice::Sound);
        s.notices.insert(Sound::Message.key().into(), Notice::Sound);
        let text = toml::to_string_pretty(&s).unwrap();
        let s: Settings = toml::from_str(&text).unwrap();
        assert_eq!(s.notice(Sound::Message), Notice::Sound);
        assert_eq!(s.notice(Sound::Poke), Notice::Voice);
        assert!(s.some_voice());
    }

    /// Sans choix, on n'entend que l'important. Y revenir garde la voix.
    #[test]
    fn only_what_matters_is_heard_by_default() {
        let mut s = Settings::default();
        assert_eq!(s.notice(Sound::Private), Notice::Sound);
        assert_eq!(s.notice(Sound::Live), Notice::Off);
        for sound in Sound::ALL {
            s.notices.insert(sound.key().into(), Notice::Voice);
            s.alert_choices.insert(sound.key().into(), true);
        }
        s.usual_notices();
        assert_eq!(s.notice(Sound::Private), Notice::Voice);
        assert_eq!(s.notice(Sound::Live), Notice::Off);
        assert!(s.alert(Sound::Private) && !s.alert(Sound::Live));
    }
}

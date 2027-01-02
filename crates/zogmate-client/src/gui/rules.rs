//! Rôles et droits de chacun, règles et accès des canaux.
use crate::i18n::tr;
use crate::theme::{self, pal};
use crate::{Action, ChatTab, ServerView, i18n, icons, profile};
use eframe::egui::{self, Color32};
use zogmate_proto::rights::{self, Access, Rights};
use zogmate_proto::{
    ChannelId, ChannelRule, ChannelSilence, ClientInfo, CustomRole, Permissions, Role, RoleKey,
    RolePerms, RoleStyle,
};

pub const NO_POKE_QUIET: &str =
    "Cette personne est dans un canal « Ne pas déranger » : seuls ceux qui y sont peuvent la poker";
pub const LOCKED: &str = "Ce canal est privé : tu n'as pas le droit d'y entrer.";

pub const PRIVATE_TIP: &str = "Seules les personnes choisies le voient et y entrent. Pour les autres, ni le canal ni ceux qui y sont n'apparaissent : ils semblent déconnectés.";

pub fn color_of(style: &RoleStyle) -> Color32 {
    let c = style.color;
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Prochain numéro libre pour un rôle ajouté.
pub fn free_key(roles: &[CustomRole]) -> Option<RoleKey> {
    if roles.len() >= zogmate_proto::MAX_CUSTOM_ROLES {
        return None;
    }
    (zogmate_proto::FIRST_CUSTOM_ROLE..=u8::MAX).find(|k| !roles.iter().any(|r| r.id == *k))
}

impl ServerView {
    /// Rôle précis de quelqu'un.
    pub fn key_of(&self, c: &ClientInfo) -> RoleKey {
        match self.role_keys.get(&c.id) {
            Some(k) if self.custom_role(*k).is_some() => *k,
            _ => c.role as RoleKey,
        }
    }

    pub fn my_key(&self) -> RoleKey {
        self.my().map_or(0, |c| self.key_of(c))
    }

    fn custom_role(&self, key: RoleKey) -> Option<&CustomRole> {
        self.custom_roles.iter().find(|r| r.id == key)
    }

    fn style(&self, key: RoleKey) -> Option<&RoleStyle> {
        match self.custom_role(key) {
            Some(r) => Some(&r.style),
            None => self.roles.get(key as usize),
        }
    }

    /// Nom donné à un rôle sur ce serveur.
    pub fn role_name(&self, key: RoleKey) -> String {
        match self.style(key) {
            // Les noms par défaut du serveur sont en français.
            Some(s) => i18n::td(&s.name),
            None => tr("Membre").into(),
        }
    }

    pub fn role_color(&self, key: RoleKey) -> Color32 {
        self.style(key)
            .map_or(pal().dim, |s| theme::readable(color_of(s)))
    }

    /// Ce rôle est-il rangé avec les modérateurs ou les administrateurs ?
    pub fn role_is_staff(&self, key: RoleKey) -> bool {
        match self.custom_role(key) {
            Some(r) => r.base > Role::Member,
            None => key >= Role::Moderator as RoleKey,
        }
    }

    /// Tous les rôles, du plus au moins important.
    pub fn role_order(&self) -> Vec<RoleKey> {
        let customs = |base: Role| {
            self.custom_roles
                .iter()
                .filter(move |r| r.base == base)
                .map(|r| r.id)
        };
        let mut keys = vec![Role::Admin as RoleKey];
        keys.extend(customs(Role::Moderator));
        keys.push(Role::Moderator as RoleKey);
        keys.extend(customs(Role::Member));
        keys.push(Role::Member as RoleKey);
        keys
    }

    /// Ma force suffit-elle à agir sur cette personne ? Il faut dépasser la
    /// protection de son rôle ; un administrateur est intouchable.
    pub fn overcomes(&self, power: u8, c: &ClientInfo) -> bool {
        let protection = match c.role {
            Role::Admin => zogmate_proto::ADMIN_PROTECTION,
            _ => self.style(self.key_of(c)).map_or(0, |s| s.protection),
        };
        Permissions::overcomes(power, protection)
    }

    /// Pourquoi on ne peut pas poker cette personne en ce moment.
    pub fn no_poke(&self, c: &ClientInfo) -> Option<&'static str> {
        if c.sharing {
            Some(tr(profile::NO_POKE))
        } else if c.channel != self.my_channel() && self.quiet(c.channel) {
            Some(tr(NO_POKE_QUIET))
        } else {
            None
        }
    }

    /// Pourquoi on ne peut pas chuchoter à cette personne en ce moment.
    pub fn no_whisper(&self, c: &ClientInfo) -> Option<String> {
        if c.deafened {
            return Some(tf!("{} a coupé son son et ne t'entend pas", c.nickname));
        }
        let refuse = self.share_no_whispers.as_ref();
        if refuse.is_some_and(|r| r.contains(&c.id)) {
            return Some(tf!(
                "{} partage son écran et n'accepte pas les chuchotements",
                c.nickname
            ));
        }
        // Un serveur d'avant le protocole 36 laisse tout passer.
        let shut = self.no_whispers.as_ref()?;
        if c.channel == self.my_channel() {
            None
        } else if self.quiet(c.channel) {
            Some(tf!("{} est dans un canal « Ne pas déranger »", c.nickname))
        } else if shut.contains(&c.channel) {
            Some(tf!("{} est dans un canal sans chuchotements", c.nickname))
        } else {
            None
        }
    }

    /// Ce que fait « Ne pas déranger » sur ce serveur.
    pub fn quiet_tip(&self) -> &'static str {
        tr(if self.no_whispers.is_some() {
            QUIET_HERE
        } else {
            NO_POKE_HERE
        })
    }

    /// Le canal où l'on arrive en se connectant.
    pub fn is_home(&self, channel: ChannelId) -> bool {
        self.home() == Some(channel)
    }

    pub fn home(&self) -> Option<ChannelId> {
        self.channels.keys().copied().find(|c| !self.text_only(*c))
    }

    pub fn quiet(&self, channel: ChannelId) -> bool {
        self.channel_rules.get(&channel).is_some_and(|r| r.quiet)
    }

    pub fn lock(&self, channel: ChannelId) -> Option<&Vec<RoleKey>> {
        self.channel_rules.get(&channel)?.lock.as_ref()
    }

    /// Ce canal est-il privé : invisible pour ceux qui ne peuvent pas entrer ?
    pub fn hides(&self, channel: ChannelId) -> bool {
        self.hidden.as_ref().is_some_and(|h| h.contains(&channel))
    }

    /// Protection d'un canal face aux rôles qui ignorent ce qui le ferme.
    pub fn guard(&self, channel: ChannelId) -> u8 {
        let guards = self.guards.as_ref();
        guards.and_then(|g| g.get(&channel)).copied().unwrap_or(0)
    }

    /// Ce rôle ignore-t-il ce qui ferme un canal de cette protection ? `right` :
    /// un de [`rights::BYPASS`].
    pub fn overrides(&self, key: RoleKey, guard: u8, right: Rights) -> bool {
        let power = self.entry_powers.get(&key).copied();
        key == Role::Admin as RoleKey
            || self.rights_of(key) & right != 0
                // Avant le protocole 32, le droit suffisait.
                && (self.guards.is_none()
                    || Permissions::overcomes(power.unwrap_or(rights::ENTRY_POWER), guard))
    }

    fn bypassed(&self, channel: ChannelId, right: Rights) -> bool {
        self.overrides(self.my_key(), self.guard(channel), right)
    }

    /// Le serveur règle chaque droit à part (protocole 16).
    pub fn fine(&self) -> bool {
        !self.role_rights.is_empty()
    }

    /// Droits d'un rôle. Un serveur plus ancien n'en dit que quelques-uns, et
    /// seulement pour le mien : les autres sont ceux d'office.
    pub fn rights_of(&self, key: RoleKey) -> Rights {
        if let Some(rights) = self.role_rights.get(&key) {
            return *rights;
        }
        let p = &self.perms;
        let perms = RolePerms {
            upload: p.upload,
            screen_share: p.screen_share,
            create_channels: p.create_channels,
            poke: p.poke,
            move_users: p.move_users,
            kick: p.kick,
            ban: p.ban,
            delete_messages: p.delete_messages,
            manage_channels: p.manage_channels,
            global_chat: p.global_chat,
            ..RolePerms::default()
        };
        rights::of_role(self.my_role(), perms, None)
    }

    /// Mon rôle me donne-t-il ce droit sur ce serveur ?
    pub fn may(&self, right: Rights) -> bool {
        self.rights_of(self.my_key()) & right != 0
    }

    fn my_identity(&self) -> &str {
        self.my().map_or("", |c| &c.identity)
    }

    pub fn access(&self, channel: ChannelId) -> Option<&Access> {
        self.accesses.get(&channel)
    }

    /// Ai-je ce droit dans ce canal ?
    pub fn may_in(&self, channel: ChannelId, right: Rights) -> bool {
        let (key, mine) = (self.my_key(), self.rights_of(self.my_key()));
        let here = match self.access(channel) {
            Some(a) => a.rights(key, self.my_identity(), mine),
            None => mine,
        };
        here & right != 0
    }

    /// Même question, là où s'affiche cette conversation.
    pub fn may_at(&self, tab: ChatTab, right: Rights) -> bool {
        match tab {
            ChatTab::Channel(c) => self.may_in(c, right),
            _ => self.may(right),
        }
    }

    /// Puis-je régler ce canal ?
    pub fn manages(&self, channel: ChannelId) -> bool {
        let Some(c) = self.channels.get(&channel) else {
            return false;
        };
        let right = if c.permanent {
            rights::CHANNELS
        } else {
            rights::CHANNELS | rights::TEMPORARY
        };
        self.my_role() == Role::Admin
            || self.is_boss(channel, self.my_identity())
            || self.may(right)
                && !(self.fine() && self.locked_out(channel))
                // Sans son mot de passe, il suffirait sinon de l'enlever.
                && !(self.guards.is_some() && self.wants_password(channel))
    }

    /// Cette personne administre-t-elle ce canal ?
    pub fn is_boss(&self, channel: ChannelId, identity: &str) -> bool {
        self.access(channel).is_some_and(|a| a.is_admin(identity))
    }

    /// Puis-je donner ou retirer ce rôle ? Il ne doit rien avoir de plus que le
    /// mien, sauf si je suis administrateur.
    pub fn may_assign(&self, key: RoleKey) -> bool {
        let mine = self.my_key();
        let protection = |k| self.style(k).map_or(0, |s| s.protection);
        self.my_role() == Role::Admin
            || self.fine()
                && self.may(rights::ROLES)
                && key != Role::Admin as RoleKey
                && self.rights_of(key) & !self.rights_of(mine) == 0
                && protection(key) <= protection(mine)
    }

    /// Puis-je supprimer ce canal ?
    pub fn may_delete(&self, channel: ChannelId) -> bool {
        self.manages(channel)
            && (self.may(rights::CHANNELS)
                || self.channels.get(&channel).is_some_and(|c| !c.permanent))
    }

    /// Mot de passe à demander avant d'entrer dans ce canal ?
    pub fn wants_password(&self, channel: ChannelId) -> bool {
        self.channels.get(&channel).is_some_and(|c| c.has_password)
            && !self.bypassed(channel, rights::NO_PASSWORD)
            && !self.unlocked.contains(&channel)
            && !self
                .access(channel)
                .is_some_and(|a| a.is_welcome(self.my_identity()))
    }

    /// Je n'ai pas le droit d'entrer dans ce canal.
    pub fn locked_out(&self, channel: ChannelId) -> bool {
        if self.my_role() == Role::Admin {
            return false;
        }
        if let Some(a) = self.access(channel) {
            let me = self.my_identity();
            if a.is_admin(me) {
                return false;
            }
            if a.is_banned(me) {
                return true;
            }
            if a.is_welcome(me) {
                return false;
            }
        }
        match self.lock(channel) {
            Some(keys) => {
                !keys.contains(&self.my_key()) && !self.bypassed(channel, rights::NO_LOCK)
            }
            None => !self.may(rights::ENTER) && self.my_channel() != channel,
        }
    }

    /// Suis-je banni de ce canal, moi en particulier ?
    pub fn banned_from(&self, channel: ChannelId) -> bool {
        let me = self.my_identity();
        self.my_role() != Role::Admin
            && self
                .access(channel)
                .is_some_and(|a| a.is_banned(me) && !a.is_admin(me))
    }

    /// Pourquoi [`Self::locked_out`] : le canal est fermé, j'en suis banni, ou
    /// c'est mon rôle qui n'entre nulle part.
    pub fn why_locked_out(&self, channel: ChannelId) -> &'static str {
        if self.banned_from(channel) {
            tr("Tu es banni de ce canal")
        } else if self.lock(channel).is_some() {
            tr(LOCKED)
        } else {
            tr("Ton rôle ne permet pas d'entrer dans les canaux")
        }
    }

    /// Personne ne m'entend ici : voix interdite, rendu muet, ou pas le droit.
    pub fn unheard(&self) -> Option<&'static str> {
        let here = self.my_channel();
        if self.muzzled.contains(&self.me) {
            Some(tr("Un modérateur t'a rendu muet : personne ne t'entend."))
        } else if self.silence(here).voice {
            Some(tr("La voix est désactivée dans ce canal"))
        } else if !self.may_in(here, rights::SPEAK) {
            Some(tr("Ton rôle ne permet pas de parler dans ce canal"))
        } else {
            None
        }
    }

    /// Pourquoi je ne peux pas écrire ici.
    pub fn text_closed(&self, tab: ChatTab) -> Option<&'static str> {
        match tab {
            ChatTab::Channel(c) if self.silence(c).text && !self.may_in(c, rights::NO_SILENCE) => {
                Some(tr("Les messages sont désactivés dans ce canal"))
            }
            ChatTab::Channel(c) if !self.may_in(c, rights::WRITE) => {
                Some(tr("Ton rôle ne permet pas d'écrire dans ce canal"))
            }
            ChatTab::Server if !self.may(rights::GLOBAL) => {
                Some(tr("Ton rôle ne permet pas d'écrire dans Global"))
            }
            ChatTab::Dm(id)
                if id != self.me
                    && !self.may(rights::PRIVATE)
                    && !self.clients.get(&id).is_some_and(|c| self.is_bot(c)) =>
            {
                Some(tr("Ton rôle ne permet pas d'envoyer de message privé"))
            }
            // Le serveur ne garde rien pour les absents : le message serait perdu.
            ChatTab::Dm(id) if !self.clients.contains_key(&id) && !self.callers.contains(&id) => {
                Some(tr(
                    "Pas connecté à ce serveur : tu pourras lui écrire à son retour",
                ))
            }
            _ => None,
        }
    }

    /// Rôles qui passent un verrou posé en un clic : aucun, pas même les
    /// modérateurs. Qui le pose devient administrateur du canal s'il le faut ;
    /// un serveur d'avant le protocole 16 ne sait pas le faire, son rôle passe.
    pub fn default_lock(&self) -> Vec<RoleKey> {
        let mine = self.my_key();
        if self.fine() || mine == Role::Admin as RoleKey {
            Vec::new()
        } else {
            vec![mine]
        }
    }

    pub fn rule(&self, channel: ChannelId) -> ChannelRule {
        let known = self.channel_rules.get(&channel).cloned();
        known.unwrap_or(ChannelRule {
            channel,
            quiet: false,
            lock: None,
        })
    }

    pub fn silence(&self, channel: ChannelId) -> ChannelSilence {
        let known = self.silences.get(&channel).copied();
        known.unwrap_or(ChannelSilence {
            channel,
            text: false,
            voice: false,
        })
    }

    /// Puis-je regarder les partages d'écran de ce canal, quand leur auteur n'a
    /// pas choisi à qui les montrer ? D'un autre canal, il faut avoir de quoi y
    /// entrer.
    pub fn may_visit(&self, channel: ChannelId) -> bool {
        self.may_in(channel, rights::WATCH)
            && (self.my_channel() == channel
                || self.listening.get(&self.me) == Some(&channel)
                || !self.locked_out(channel) && !self.wants_password(channel))
    }

    /// Entrées du menu d'un canal.
    pub fn rule_menu(&self, ui: &mut egui::Ui, channel: ChannelId, actions: &mut Vec<Action>) {
        let mut rule = self.rule(channel);
        let locked = rule.lock.is_some();
        if icons::check(ui, icons::LOCKED, tr("Verrouillé"), locked)
            .on_hover_text(tr(
                "Plus personne ne peut entrer, même les modérateurs, sauf les rôles et les personnes choisis dans « Régler le canal ». \
                 Ceux qui y sont déjà restent.",
            ))
            .clicked()
        {
            rule.lock = (!locked).then(|| self.default_lock());
            actions.push(Action::SetRule(rule));
            return ui.close();
        }
        if self.hidden.is_some()
            && !self.is_home(channel)
            && icons::check(ui, icons::EYE, tr("Canal privé…"), self.hides(channel))
                .on_hover_text(tr(PRIVATE_TIP))
                .clicked()
        {
            actions.push(Action::EditAccess(channel));
            return ui.close();
        }
        if icons::check(ui, icons::QUIET, tr("Ne pas déranger"), rule.quiet)
            .on_hover_text(self.quiet_tip())
            .clicked()
        {
            rule.quiet = !rule.quiet;
            actions.push(Action::SetRule(rule));
            return ui.close();
        }
        let mut silence = self.silence(channel);
        if icons::check(ui, icons::FORUM, tr(TEXT_OFF), silence.text)
            .on_hover_text(tr(TEXT_OFF_TIP))
            .clicked()
        {
            silence.text = !silence.text;
            actions.push(Action::SetSilence(silence));
            return ui.close();
        }
        if !self.text_only(channel)
            && icons::check(ui, icons::MIC_OFF, tr(VOICE_OFF), silence.voice)
                .on_hover_text(tr(VOICE_OFF_TIP))
                .clicked()
        {
            silence.voice = !silence.voice;
            actions.push(Action::SetSilence(silence));
            ui.close();
        }
    }
}

pub const NO_POKE_HERE: &str = "Impossible de poker les personnes de ce canal, sauf entre elles";
pub const QUIET_HERE: &str =
    "Impossible de poker les personnes de ce canal ou de leur chuchoter, sauf entre elles";
pub const TEXT_OFF: &str = "Messages interdits";
pub const TEXT_OFF_TIP: &str =
    "Personne ne peut écrire dans ce canal, sauf ceux qui peuvent gérer les canaux";
pub const VOICE_OFF: &str = "Voix interdite";
pub const VOICE_OFF_TIP: &str = "Personne n'est entendu dans ce canal. \
     Le son des partages d'écran et les chuchotements passent.";

/// Une rubrique de droits, chacun avec son nom et ce qu'il permet.
pub type Rubric = (&'static str, Vec<(Rights, &'static str, &'static str)>);

/// Tous les droits, dans l'ordre où ils se règlent.
pub fn catalog() -> Vec<Rubric> {
    use rights::*;
    vec![
        (
            tr("Voix et écran"),
            vec![
                (
                    ENTER,
                    tr("Entrer dans les canaux"),
                    tr("Sans ce droit, seulement là où on est invité"),
                ),
                (SPEAK, tr("Parler"), tr("Être entendu dans son canal")),
                (SHARE, tr("Partager son écran"), ""),
                (WATCH, tr("Regarder les partages d'écran"), ""),
                (
                    WHISPER,
                    tr("Chuchoter"),
                    tr("Parler à une seule personne, où qu'elle soit"),
                ),
                (
                    LISTEN,
                    tr("Écouter un canal ouvert"),
                    tr("Entendre un canal en écoute ouverte sans y entrer"),
                ),
            ],
        ),
        (
            tr("Tchat"),
            vec![
                (WRITE, tr("Écrire dans les canaux"), ""),
                (
                    GLOBAL,
                    tr("Écrire dans Global"),
                    tr("L'onglet lu par tout le serveur"),
                ),
                (PRIVATE, tr("Envoyer des messages privés"), ""),
                (
                    UPLOAD,
                    tr("Envoyer des fichiers"),
                    tr("Images, GIF, vidéos, sons, documents"),
                ),
                (
                    LINKS,
                    tr("Envoyer des liens"),
                    tr("Pratique à retirer contre la publicité"),
                ),
                (REACT, tr("Réagir aux messages"), ""),
                (CARDS, tr("Créer des sondages et des évènements"), ""),
                (POKE, tr("Poker"), tr("Attirer l'attention de quelqu'un")),
                (NICKNAME, tr("Changer de pseudo"), tr("Sans se reconnecter")),
            ],
        ),
        (
            tr("Canaux"),
            vec![
                (
                    CREATE,
                    tr("Créer un canal temporaire"),
                    tr("Il disparaît quand il est vide. Qui le crée en est l'administrateur"),
                ),
                (
                    TEMPORARY,
                    tr("Régler les canaux temporaires des autres"),
                    tr("Les modifier et les supprimer"),
                ),
                (
                    CHANNELS,
                    tr("Gérer tous les canaux"),
                    tr(
                        "Créer, régler, déplacer et supprimer les canaux permanents où son rôle peut entrer",
                    ),
                ),
                (
                    NO_LOCK,
                    tr("Ignorer les verrous"),
                    tr("Entrer dans un canal verrouillé ou privé, et le voir"),
                ),
                (
                    NO_PASSWORD,
                    tr("Ignorer les mots de passe"),
                    tr("Entrer dans un canal protégé sans le donner"),
                ),
                (
                    NO_LIMIT,
                    tr("Ignorer les limites de places"),
                    tr("Entrer dans un canal plein"),
                ),
                (
                    NO_SILENCE,
                    tr("Écrire là où les messages sont interdits"),
                    "",
                ),
            ],
        ),
        (
            tr("Modération"),
            vec![
                (
                    DELETE,
                    tr("Supprimer les messages des autres"),
                    tr("Chacun peut toujours supprimer les siens"),
                ),
                (PIN, tr("Épingler des messages"), ""),
                (
                    MUZZLE,
                    tr("Rendre muet"),
                    tr(
                        "Plus personne n'entend la personne, sur tout le serveur. Demande la force d'expulsion",
                    ),
                ),
                (
                    MOVE,
                    tr("Déplacer des personnes"),
                    tr("Vers un canal où son rôle peut entrer"),
                ),
                (KICK, tr("Expulser"), tr("La personne peut revenir")),
                (BAN, tr("Bannir"), tr("Et lever les bannissements")),
            ],
        ),
        (
            tr("Administration"),
            vec![
                (
                    SERVER,
                    tr("Régler le serveur"),
                    tr("Nom, image, accueil, mot de passe et limites, mais pas les rôles"),
                ),
                (
                    ROLES,
                    tr("Donner des rôles"),
                    tr("Seulement des rôles qui n'ont pas plus de droits que le sien"),
                ),
            ],
        ),
    ]
}

/// Réglages du serveur ajoutés par le protocole 11, en cours de modification.
#[derive(Clone, PartialEq)]
pub struct Extra {
    pub roles: Vec<CustomRole>,
    pub afk: bool,
    pub afk_minutes: u16,
    pub afk_channel: Option<ChannelId>,
    /// Déconnexion des personnes inactives, si le serveur la connaît.
    pub kick: Option<bool>,
    pub kick_minutes: u16,
    /// Limite de pokes, si le serveur la connaît.
    pub pokes: Option<u16>,
    /// Canaux où l'on peut envoyer les personnes inactives.
    pub channels: Vec<(ChannelId, String)>,
    /// Icônes des rôles, si le serveur les connaît.
    pub icons: Option<std::collections::BTreeMap<RoleKey, String>>,
}

impl Extra {
    pub fn new(v: &ServerView) -> Self {
        let (minutes, channel) = v.afk;
        let mut channels: Vec<_> = v
            .channels
            .values()
            .filter(|c| c.permanent && !v.text_only(c.id))
            .collect();
        channels.sort_by_key(|c| (c.position, c.id));
        let afk_channel = channel.filter(|id| v.channels.contains_key(id));
        Self {
            roles: v.custom_roles.clone(),
            afk: minutes > 0 && afk_channel.is_some(),
            afk_minutes: if minutes > 0 { minutes } else { 30 },
            afk_channel,
            kick: v.idle_kick.map(|m| m > 0),
            kick_minutes: v.idle_kick.filter(|m| *m > 0).unwrap_or(60),
            pokes: v.poke_limit,
            channels: channels.iter().map(|c| (c.id, c.name.clone())).collect(),
            icons: (v.looks.is_some())
                .then(|| v.role_icons.iter().map(|(k, i)| (*k, i.clone())).collect()),
        }
    }
}

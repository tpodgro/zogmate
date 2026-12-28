//! Alertes à l'écran : chaque évènement a sa bulle, en bas à droite, qui mène à
//! ce qu'elle annonce. On choisit lesquelles dans Réglages, « Sons et alertes ».

use super::settings::Settings;
use super::{Action, App, ChatTab, Page, Toast, icons};
use std::sync::atomic::Ordering;
use std::time::Instant;
use zogmate_client::sounds::Sound;
use zogmate_proto::ClientId;

/// Alertes affichées ensemble au plus : la suivante remplace la plus ancienne.
const MOST: usize = 5;

/// Où mène une bulle quand on clique dessus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Go {
    /// Un message, dans sa conversation.
    Talk(ChatTab, u64),
    /// Un partage d'écran.
    Screen(ClientId),
    /// Un direct sur Twitch.
    Twitch(ClientId),
    /// La partie du canal.
    Game,
    /// La page où se choisit un objet de cette famille.
    Item(u8),
}

/// Ce qui distingue une alerte d'une autre : l'évènement, et qui ou quoi. Une
/// nouvelle alerte remplace celle qui a la même clé.
pub(super) type Key = (Sound, u64);

pub(super) struct Alert {
    pub key: Key,
    pub text: String,
    pub go: Option<Go>,
}

impl Alert {
    pub fn new(sound: Sound, who: impl Into<u64>, text: String) -> Self {
        Alert {
            key: (sound, who.into()),
            text,
            go: None,
        }
    }

    pub fn to(mut self, go: Go) -> Self {
        self.go = Some(go);
        self
    }
}

/// Les évènements qui ont une alerte, et si elle est là sans qu'on ait choisi.
/// Les autres n'en ont pas : ils se voient déjà, ou ont leur propre message.
pub(super) fn by_default(sound: Sound) -> Option<bool> {
    use Sound::*;
    match sound {
        // On s'adresse à moi, ou on m'attend.
        Request | Gift | Private | Mention | Poke | Ring | Missed | GameNew | GameTurn
        | GameDraw | MicBlocked | MicFreed => Some(true),
        // Fréquents, ou qui peuvent attendre.
        Join | Leave | ShareStart | ShareStop | Live | Accepted | Message | GameFound
        | GameOver => Some(false),
        Connected | Disconnected | Moved | Mute | Unmute | Deafen | Undeafen | Lost | Back
        | Whisper | WhisperFailed | Kicked | CallEnd | Error => None,
    }
}

pub(super) fn icon(sound: Sound) -> &'static str {
    use Sound::*;
    match sound {
        Join => icons::JOIN,
        Leave => icons::LEAVE,
        ShareStart => icons::SCREEN,
        ShareStop => icons::SCREEN_STOP,
        Live => icons::LIVE,
        Accepted => icons::PEOPLE,
        Request => icons::PERSON_ADD,
        Gift => icons::BOLT,
        Private => icons::MAIL,
        Message | Mention => icons::FORUM,
        Poke => icons::POKE,
        Ring | Missed => icons::CALL,
        GameNew | GameTurn | GameDraw | GameFound | GameOver => icons::GAMEPAD,
        MicBlocked => icons::MIC_OFF,
        MicFreed => icons::MIC,
        _ => icons::INFO,
    }
}

impl Settings {
    /// Cet évènement s'affiche-t-il à l'écran ?
    pub(super) fn alert(&self, sound: Sound) -> bool {
        self.alerts && self.alert_choice(sound)
    }

    /// Ce que j'ai choisi pour cet évènement, même si tout est coupé.
    pub(super) fn alert_choice(&self, sound: Sound) -> bool {
        let usual = by_default(sound);
        usual.is_some_and(|on| *self.alert_choices.get(sound.key()).unwrap_or(&on))
    }
}

/// Fait de la place à une alerte : la même d'avant s'en va, puis la plus ancienne.
fn make_room(toasts: &mut Vec<Toast>, key: Key) {
    toasts.retain(|t| t.alert != Some(key));
    while toasts.iter().filter(|t| t.alert.is_some()).count() >= MOST {
        let Some(old) = toasts.iter().position(|t| t.alert.is_some()) else {
            break;
        };
        toasts.remove(old);
    }
}

impl App {
    /// Affiche une alerte, si elle est voulue.
    pub(super) fn alert(&mut self, a: Alert) {
        let late = self.controls.catching_up.load(Ordering::Relaxed);
        if !late && self.settings.alert(a.key.0) {
            self.show_alert(a);
        }
    }

    /// Un stream emporte aussi ma voix ailleurs : on me le dit, même sans alertes.
    /// La bulle prend la place de celle du partage, et part avec lui.
    pub(super) fn tell_carriers(&mut self) {
        let Some(v) = &mut self.view else { return };
        let now = v.carriers();
        if now == v.carriers {
            return;
        }
        let before = std::mem::replace(&mut v.carriers, now.clone());
        let new = now.difference(&before).filter_map(|id| v.clients.get(id));
        let new: Vec<Alert> = new
            .map(|c| {
                let text = tf!("Les spectateurs de {} t'entendent aussi.", c.nickname);
                Alert::new(Sound::ShareStart, c.id, text).to(Go::Screen(c.id))
            })
            .collect();
        self.drop_alerts(|(sound, who)| {
            sound == Sound::ShareStart
                && before
                    .iter()
                    .any(|id| u64::from(*id) == who && !now.contains(id))
        });
        for a in new {
            self.show_alert(a);
        }
    }

    fn show_alert(&mut self, a: Alert) {
        make_room(&mut self.toasts, a.key);
        self.toasts.push(Toast {
            text: a.text,
            go: a.go,
            alert: Some(a.key),
            swipe: Default::default(),
            out: None,
            missed: false,
            volume: false,
            error: false,
            gains: Vec::new(),
            at: Instant::now(),
        });
    }

    /// Ce que ces alertes annonçaient n'est plus vrai.
    pub(super) fn drop_alerts(&mut self, stale: impl Fn(Key) -> bool) {
        self.toasts.retain(|t| !t.alert.is_some_and(&stale));
    }

    /// Ce message est effacé : son texte ne reste pas dans une bulle.
    pub(super) fn drop_message_alert(&mut self, id: u64) {
        self.toasts
            .retain(|t| !matches!(t.go, Some(Go::Talk(_, m)) if m == id && id != 0));
    }

    /// On lit déjà cette conversation : inutile de l'annoncer encore.
    pub(super) fn drop_read_alerts(&mut self) {
        let Some(v) = self.view.as_ref().filter(|_| self.chat.on_screen) else {
            return;
        };
        let tab = v.tab;
        self.toasts
            .retain(|t| !matches!(t.go, Some(Go::Talk(place, _)) if place == tab));
    }

    /// Clic sur une bulle.
    pub(super) fn follow_alert(&mut self, go: Go) {
        self.toasts.retain(|t| t.go != Some(go));
        self.settings_open = false;
        match go {
            // Un message sans numéro ne se retrouve pas : on ouvre sa conversation.
            Go::Talk(ChatTab::Dm(who), 0) => self.apply(Action::OpenDm(who)),
            Go::Talk(_, id) => self.go_to(id),
            Go::Screen(who) => self.apply(Action::Watch(who)),
            Go::Twitch(who) => self.apply(Action::WatchTwitch(who)),
            Go::Game => {
                self.page = Page::Server;
                self.open_games();
            }
            Go::Item(family) => self.open_item(family),
        }
    }

    /// La partie est-elle sous mes yeux ?
    pub(super) fn game_on_screen(&self) -> bool {
        let desk = self.settings_open || self.desk.is_some() || self.room.is_some();
        self.page == Page::Server && !desk && self.game_shown()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(alert: Option<Key>) -> Toast {
        Toast {
            text: String::new(),
            go: None,
            alert,
            swipe: Default::default(),
            out: None,
            missed: false,
            volume: false,
            error: false,
            gains: Vec::new(),
            at: Instant::now(),
        }
    }

    #[test]
    fn a_choice_wins_over_the_default() {
        let mut s = Settings::default();
        assert!(s.alert(Sound::GameNew) && s.alert(Sound::Poke) && s.alert(Sound::Private));
        assert!(!s.alert(Sound::Join) && !s.alert(Sound::Mute));
        s.alert_choices.insert(Sound::Poke.key().into(), false);
        s.alert_choices.insert(Sound::Join.key().into(), true);
        let text = toml::to_string_pretty(&s).unwrap();
        let mut s: Settings = toml::from_str(&text).unwrap();
        assert!(!s.alert(Sound::Poke) && s.alert(Sound::Join));
        // Tout couper garde les choix pour plus tard.
        s.alerts = false;
        assert!(Sound::ALL.iter().all(|sound| !s.alert(*sound)));
        assert!(s.alert_choice(Sound::Join) && !s.alert_choice(Sound::Poke));
    }

    #[test]
    fn alerts_replace_each_other_but_leave_the_rest() {
        let mut all = vec![toast(None)];
        for who in 0..8 {
            let key = (Sound::Private, who);
            make_room(&mut all, key);
            all.push(toast(Some(key)));
        }
        let kept: Vec<_> = all.iter().filter_map(|t| t.alert).map(|k| k.1).collect();
        assert_eq!(kept, [3, 4, 5, 6, 7]);
        assert!(all[0].alert.is_none(), "un message d'erreur reste");
        // Le même ami écrit encore : une seule bulle pour lui.
        make_room(&mut all, (Sound::Private, 4));
        let kept: Vec<_> = all.iter().filter_map(|t| t.alert).map(|k| k.1).collect();
        assert_eq!(kept, [3, 5, 6, 7]);
    }
}

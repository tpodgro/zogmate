//! Bannir quelqu'un du serveur ou d'un canal, pour la durée qu'on choisit.

use super::i18n::tr;
use super::theme::pal;
use super::{App, ServerView, fmt_time, form, icons};
use eframe::egui;
use zogmate_proto::rights::Person;
use zogmate_proto::{BanInfo, ChannelId, ClientId, ClientMsg};

/// D'où l'on bannit.
#[derive(Clone)]
pub enum Target {
    Server(Vec<ClientId>),
    Channel(ChannelId, Person),
}

/// Une durée à écrire : un nombre et son unité, en secondes (0 = pour toujours).
#[derive(Clone, Copy)]
pub struct Span {
    count: u32,
    unit: u32,
}

impl Default for Span {
    fn default() -> Self {
        Self {
            count: 1,
            unit: 3600,
        }
    }
}

impl Span {
    /// `None` : pour toujours.
    fn seconds(self) -> Option<u32> {
        (self.unit > 0).then(|| self.count.max(1).saturating_mul(self.unit))
    }

    pub fn pick(&mut self, ui: &mut egui::Ui) {
        let units = [
            (1, tr("Secondes")),
            (60, tr("Minutes")),
            (3600, tr("Heures")),
            (86_400, tr("Jours")),
            (0, tr("Toujours")),
        ];
        form::segments(ui, &mut self.unit, &units);
        // La place reste prise : la boîte ne change pas de hauteur.
        ui.add_enabled_ui(self.unit > 0, |ui| {
            egui::Frame::new()
                .fill(pal().rail)
                .corner_radius(17)
                .inner_margin(egui::Margin::symmetric(8, 7))
                .show(ui, |ui| {
                    let number = egui::DragValue::new(&mut self.count)
                        .range(1..=9999)
                        .speed(0.2);
                    ui.add_sized([64.0, 22.0], number)
                        .on_hover_text(tr("Clique pour écrire la durée"));
                });
        });
    }
}

impl ServerView {
    /// Ce serveur sait bannir d'un canal, et à la seconde près.
    pub fn bans_from_channels(&self) -> bool {
        self.protocol >= 41
    }
}

impl App {
    pub(crate) fn ban_nick(&self, who: &Target) -> String {
        match who {
            Target::Server(ids) => self.crowd_of(ids),
            Target::Channel(_, p) => p.name.clone(),
        }
    }

    /// Le titre de la boîte, et ce qui va se passer.
    pub(crate) fn ban_title(&self, who: &Target, time: Span) -> (String, String) {
        let nick = self.ban_nick(who);
        let forever = time.seconds().is_none();
        match who {
            Target::Server(ids) if ids.len() > 1 => {
                let names = self.names_of(ids);
                let hint = if forever {
                    tf!("{} quittent le serveur et ne peuvent plus revenir.", names)
                } else {
                    tf!(
                        "{} quittent le serveur et ne peuvent pas revenir avant la fin.",
                        names
                    )
                };
                (tf!("Bannir {} ?", nick), hint)
            }
            Target::Server(_) => {
                let hint = if forever {
                    tf!("{} quitte le serveur et ne peut plus revenir.", nick)
                } else {
                    tf!(
                        "{} quitte le serveur et ne peut pas revenir avant la fin.",
                        nick
                    )
                };
                (tf!("Bannir {} ?", nick), hint)
            }
            Target::Channel(channel, _) => {
                let view = self.view.as_ref();
                let name = view.map(|v| v.channel_name(*channel)).unwrap_or_default();
                let hint = if forever {
                    tf!("{} sort du canal et ne peut plus y revenir.", nick)
                } else {
                    tf!(
                        "{} sort du canal et ne peut pas y revenir avant la fin.",
                        nick
                    )
                };
                (tf!("Bannir {} de « {} » ?", nick, name), hint)
            }
        }
    }

    pub(crate) fn send_ban(&self, who: &Target, reason: &str, time: Span) {
        let (reason, seconds) = (reason.to_string(), time.seconds());
        let exact = self.view.as_ref().is_some_and(|v| v.bans_from_channels());
        let ids = match who {
            Target::Server(ids) => self.still_here(ids),
            Target::Channel(channel, person) => {
                return self.send(ClientMsg::BanFromChannel {
                    channel: *channel,
                    person: person.clone(),
                    reason,
                    seconds,
                });
            }
        };
        for client in ids {
            let reason = reason.clone();
            self.send(if exact {
                ClientMsg::BanFor {
                    client,
                    reason,
                    seconds,
                }
            } else {
                // Un serveur plus ancien compte en minutes.
                ClientMsg::Ban {
                    client,
                    reason,
                    minutes: seconds.map(|s| s.div_ceil(60)),
                }
            });
        }
    }
}

/// Les personnes bannies, avec de quoi lever chaque bannissement. Renvoie le
/// rang de celui à lever.
pub fn list(ui: &mut egui::Ui, bans: &[BanInfo]) -> Option<usize> {
    let mut lifted = None;
    for (i, b) in bans.iter().enumerate() {
        let until = match b.until {
            Some(u) => tf!("jusqu'au {}", fmt_time(u)),
            None => tr("définitif").into(),
        };
        let reason = if b.reason.is_empty() {
            tr("sans motif")
        } else {
            &b.reason
        };
        let hint = tf!("{}, par {} ({})", reason, b.by, until);
        let (icon, red) = (icons::BLOCK, pal().red);
        form::row_from(ui, icon, red, &b.nickname, &hint, 160.0, |ui| {
            if form::Btn::plain(tr("Laisser revenir")).small().show(ui) {
                lifted = Some(i);
            }
        });
    }
    lifted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_becomes_seconds() {
        let of = |count, unit| Span { count, unit }.seconds();
        assert_eq!(of(30, 1), Some(30));
        assert_eq!(of(2, 86_400), Some(172_800));
        assert_eq!(of(0, 60), Some(60));
        assert_eq!(of(5, 0), None);
    }
}

//! Un message privé ou un poke, au-dessus d'une flamme du lobby : celle de qui me
//! l'envoie s'il est dans la scène, sinon la mienne. Moi seul le vois.
//!
//! Tant que la scène le montre, il ne s'affiche pas aussi dans son coin
//! (`bubbles.rs`, `extras.rs`).

use super::alerts::{self, Go, Key};
use super::theme::{self, pal};
use super::{App, ChatTab, Toast, emoji, icons, motion, pace};
use eframe::egui::{self, FontId, Rect, Sense, Stroke, Vec2, pos2, vec2};
use std::time::{Duration, Instant};
use zogmate_client::sounds::Sound;
use zogmate_proto::ClientId;

/// Largeur du texte, au plus.
const WIDE: f32 = 250.0;
const PAD: Vec2 = vec2(14.0, 10.0);
const ICON: f32 = 27.0;
/// La pointe qui montre la flamme.
const TAIL: f32 = 8.0;
const GAP: f32 = 6.0;
/// Entre une bulle et le bord de la scène.
const EDGE: f32 = 8.0;

/// Une flamme de la scène : le haut de sa tête, sous ce qu'elle dit déjà.
pub struct Head {
    pub who: ClientId,
    pub at: egui::Pos2,
}

struct Note {
    key: Key,
    from: ClientId,
    text: String,
    go: Option<Go>,
    /// Depuis quand elle est là, et le temps qui lui reste.
    age: f32,
    left: f32,
}

impl Note {
    fn of(t: &Toast) -> Option<Self> {
        let key = t.alert.filter(|(sound, _)| *sound == Sound::Private)?;
        // Un message privé d'un autre serveur ne vient d'aucune flamme d'ici.
        let Some(Go::Talk(ChatTab::Dm(from), _)) = t.go else {
            return None;
        };
        let age = t.at.elapsed();
        Some(Note {
            key,
            from,
            text: t.text.clone(),
            go: t.go,
            age: age.as_secs_f32(),
            left: t.life().saturating_sub(age).as_secs_f32(),
        })
    }
}

/// La place d'une bulle au-dessus de `head`, sans cacher celles déjà posées. Rien
/// s'il n'y en a plus.
fn place(head: egui::Pos2, size: Vec2, area: Rect, taken: &[Rect]) -> Option<Rect> {
    let room = area.shrink(EDGE);
    if size.x > room.width() || size.y + TAIL > room.height() {
        return None;
    }
    let x = (head.x - size.x / 2.0).clamp(room.left(), room.right() - size.x);
    let y = (head.y - TAIL - size.y).clamp(room.top(), room.bottom() - TAIL - size.y);
    let mut spot = Rect::from_min_size(pos2(x, y), size);
    while let Some(under) = taken.iter().find(|t| t.expand(GAP - 0.5).intersects(spot)) {
        spot = spot.translate(vec2(0.0, under.top() - GAP - spot.bottom()));
    }
    (spot.top() >= room.top()).then_some(spot)
}

impl App {
    /// La scène montre-t-elle déjà cette alerte ?
    pub(super) fn perched(&self, key: Key) -> bool {
        self.lobby.perched.contains(&key)
    }

    pub(super) fn ui_perched(&mut self, ui: &mut egui::Ui, area: Rect, heads: &[Head]) {
        let ctx = ui.ctx().clone();
        // Pas devant Zogmate, ou derrière une boîte de dialogue : le coin s'en charge.
        if !self.focused || ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        let Some(me) = self.view.as_ref().map(|v| v.me) else {
            return;
        };
        let mut notes: Vec<Note> = self.toasts.iter().filter_map(Note::of).collect();
        notes.extend(self.extras.poke_note().map(|(from, text, age, left)| Note {
            key: (Sound::Poke, from.into()),
            from,
            text,
            go: None,
            age,
            left,
        }));
        let p = pal();
        let dt = pace::dt(&ctx, 0.05);
        let mut taken: Vec<Rect> = Vec::new();
        let mut clicked = None;
        for n in notes {
            let find = |who| heads.iter().find(|h| h.who == who);
            let Some(head) = find(n.from).or_else(|| find(me)) else {
                continue;
            };
            // Posée sur la flamme qu'on vient de poker, elle cacherait l'animation :
            // elle attend la fin, et son temps ne commence qu'après.
            if n.key.0 == Sound::Poke && self.lobby.startled(head.who).is_some() {
                self.lobby.perched.push(n.key);
                self.hold_alert(n.key, Duration::from_secs_f32(n.age));
                ctx.request_repaint();
                continue;
            }
            let wrap = WIDE.min(area.width() - 2.0 * (EDGE + PAD.x) - ICON);
            let font = FontId::proportional(14.5);
            let laid = emoji::layout(ui, &n.text, font, p.strong, wrap.max(40.0));
            let size = laid.galley.size() + PAD * 2.0 + vec2(ICON, 0.0);
            let Some(spot) = place(head.at, size, area, &taken) else {
                continue;
            };
            taken.push(spot);
            self.lobby.perched.push(n.key);

            // Elle sort de la flamme, et s'efface.
            let calm = motion::calm();
            let (come, stay) = match calm {
                true => (1.0, 1.0),
                false => (motion::bounce(n.age / 0.34), motion::glide(n.left / 0.22)),
            };
            if !calm && (n.age < 0.34 || n.left < 0.22) {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_secs_f32(n.left.clamp(0.02, 0.5)));
            }
            let r = ui
                .interact(spot, ui.id().with(("perchée", n.key)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            r.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, n.text.as_str())
            });
            let painted = motion::painted(ui);
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area));
            inside.set_clip_rect(area.intersect(ui.clip_rect()));
            inside.multiply_opacity(come.clamp(0.0, 1.0) * stay);
            let painter = inside.painter();
            let round = 18.0_f32.min(size.y / 2.0);
            let tip_x = (head.at.x).clamp(spot.left() + round + TAIL, spot.right() - round - TAIL);
            let tip = pos2(tip_x, spot.bottom() + TAIL);
            let fill = theme::floating();
            painter.add(theme::shadow().as_shape(spot, round));
            let base = spot.bottom() - 1.0;
            let tail = vec![pos2(tip_x - TAIL, base), pos2(tip_x + TAIL, base), tip];
            painter.add(egui::Shape::convex_polygon(tail, fill, Stroke::NONE));
            painter.rect_filled(spot, round, fill);
            let line = laid.galley.rows.first().map_or(18.0, |r| r.height());
            let from = spot.min + PAD;
            let icon = from + vec2(9.0, line / 2.0);
            icons::paint(painter, alerts::icon(n.key.0), icon, 18.0, p.accent);
            let text = from + vec2(ICON, 0.0);
            painter.galley(text, laid.galley.clone(), p.strong);
            laid.paint(&inside, text);
            painted.scale(ui, tip, come);

            // Sous la souris, elle ne part pas toute seule.
            if r.hovered() {
                self.hold_alert(n.key, Duration::from_secs_f32(dt));
                ctx.request_repaint();
            }
            if r.clicked() {
                clicked = Some((n.key, n.go));
            }
        }
        match clicked {
            Some((_, Some(go))) => self.follow_alert(go),
            Some((_, None)) => self.extras.drop_poke(),
            None => {}
        }
    }

    fn hold_alert(&mut self, key: Key, more: Duration) {
        if key.0 == Sound::Poke {
            return self.extras.hold_poke(more);
        }
        for t in self.toasts.iter_mut().filter(|t| t.alert == Some(key)) {
            t.at = (t.at + more).min(Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_pile_up_above_a_flame_and_never_overlap() {
        let area = Rect::from_min_size(pos2(100.0, 50.0), vec2(600.0, 300.0));
        let size = vec2(200.0, 60.0);
        let head = pos2(400.0, 250.0);
        let first = place(head, size, area, &[]).unwrap();
        assert_eq!(first.center().x, 400.0);
        assert_eq!(first.bottom(), 250.0 - TAIL);
        let second = place(head, size, area, &[first]).unwrap();
        assert_eq!(second.bottom(), first.top() - GAP);
        // Un voisin aussi monte d'un cran.
        let near = place(head + vec2(60.0, 0.0), size, area, &[first, second]);
        // Plus de place dans la scène : elle ira dans le coin.
        assert_eq!(near, None);
        assert!(place(head + vec2(60.0, 0.0), size, area, &[first]).is_some());
        // Loin des autres, rien ne la pousse.
        let far = place(pos2(180.0, 250.0), vec2(100.0, 60.0), area, &[first]).unwrap();
        assert_eq!(far.bottom(), first.bottom());
    }

    #[test]
    fn a_note_stays_inside_the_scene() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0));
        let size = vec2(200.0, 60.0);
        for head in [pos2(0.0, 0.0), pos2(400.0, 10.0), pos2(200.0, 400.0)] {
            let spot = place(head, size, area, &[]).unwrap();
            assert!(area.contains_rect(spot), "{spot:?}");
        }
        assert_eq!(place(pos2(50.0, 50.0), vec2(500.0, 60.0), area, &[]), None);
    }
}

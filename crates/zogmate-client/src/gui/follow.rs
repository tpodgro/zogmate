//! Suivi du dernier message : le tchat reste en bas quand un message arrive,
//! quand une image finit de se charger ou quand la place change (partage
//! d'écran ouvert), et lâche prise dès qu'on remonte la conversation.

use eframe::egui;

pub struct Follow {
    on: bool,
    offset: f32,
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            on: true,
            offset: 0.0,
        }
    }
}

impl Follow {
    /// Revient au dernier message.
    pub fn resume(&mut self) {
        self.on = true;
    }

    /// Le dernier message est-il suivi ?
    pub fn on(&self) -> bool {
        self.on
    }

    /// Des messages plus anciens sont arrivés au-dessus : ce qu'on lisait reste
    /// sous les yeux. `grown` : la hauteur ajoutée.
    pub fn keep_place<R>(
        &mut self,
        ctx: &egui::Context,
        out: &egui::scroll_area::ScrollAreaOutput<R>,
        grown: f32,
    ) {
        if self.on || grown <= 0.0 {
            return;
        }
        let mut state = out.state;
        state.offset.y += grown;
        state.store(ctx, out.id);
        self.offset = state.offset.y;
        ctx.request_discard("messages plus anciens");
    }

    /// Laisse la conversation où elle est (on montre un message précis).
    pub fn release(&mut self) {
        self.on = false;
        self.offset = 0.0;
    }

    /// À appeler juste après avoir dessiné la zone. `stick_to_bottom` d'egui ne
    /// suffit pas : il compare des positions au bit près, et décroche au
    /// moindre arrondi.
    pub fn update<R>(&mut self, ctx: &egui::Context, out: egui::scroll_area::ScrollAreaOutput<R>) {
        let end = (out.content_size.y - out.inner_rect.height()).max(0.0);
        let offset = out.state.offset.y;
        if end - offset < 2.0 {
            self.on = true;
        } else if offset < self.offset - 0.5 {
            // Quelqu'un est remonté : on ne le ramène pas en bas.
            self.on = false;
        }
        self.offset = offset;
        if self.on && end - offset > 0.5 {
            let mut state = out.state;
            state.offset.y = end;
            state.store(ctx, out.id);
            self.offset = end;
            ctx.request_repaint();
        }
    }
}

/// Hauteur d'une image du tchat : elle tient en entier sous le nom de son
/// auteur, même quand un partage d'écran ne laisse que peu de place.
pub fn image_height(view: f32) -> f32 {
    (view - 46.0).clamp(80.0, 280.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Chat {
        ctx: egui::Context,
        follow: Follow,
        /// Hauteur de chaque message.
        rows: Vec<f32>,
        view: f32,
        time: f64,
    }

    impl Chat {
        fn new(rows: &[f32], view: f32) -> Self {
            Self {
                ctx: egui::Context::default(),
                follow: Follow::default(),
                rows: rows.to_vec(),
                view,
                time: 0.0,
            }
        }

        /// Dessine quelques images. Renvoie ce qui dépasse sous la zone visible.
        fn draw(&mut self, wheel: f32) -> f32 {
            let mut hidden = 0.0;
            for i in 0..12 {
                self.time += 0.05;
                let mut events = vec![egui::Event::PointerMoved(egui::pos2(50.0, 50.0))];
                if i == 1 && wheel != 0.0 {
                    events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, wheel),
                        modifiers: Default::default(),
                    });
                }
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, self.view),
                    )),
                    time: Some(self.time),
                    events,
                    ..Default::default()
                };
                let (follow, rows) = (&mut self.follow, &self.rows);
                let _ = self.ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut last = 0.0;
                        let out = egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                for h in rows {
                                    last = ui.allocate_space(egui::vec2(50.0, *h)).1.bottom();
                                }
                            });
                        hidden = last - out.inner_rect.bottom();
                        follow.update(ctx, out);
                    });
                });
            }
            hidden
        }
    }

    #[test]
    fn the_last_message_stays_visible() {
        let mut chat = Chat::new(&[33.3; 40], 600.0);
        assert!(chat.draw(0.0) < 1.0);
        // Un partage d'écran prend la place, puis une image arrive et se charge.
        chat.view = 180.4;
        assert!(chat.draw(0.0) < 1.0);
        chat.rows.push(20.0);
        assert!(chat.draw(0.0) < 1.0);
        *chat.rows.last_mut().unwrap() = 236.25;
        assert!(chat.draw(0.0) < 1.0);
        chat.view = 600.0;
        assert!(chat.draw(0.0) < 1.0);
    }

    #[test]
    fn reading_older_messages_is_not_interrupted() {
        let mut chat = Chat::new(&[33.3; 40], 300.0);
        chat.draw(0.0);
        let up = chat.draw(200.0);
        assert!(up > 100.0, "{up}");
        chat.rows.push(100.0);
        assert!(chat.draw(0.0) > up + 90.0);
        // Écrire un message ramène en bas.
        chat.follow.resume();
        assert!(chat.draw(0.0) < 1.0);
    }

    #[test]
    fn images_fit_under_a_screen_share() {
        assert_eq!(image_height(600.0), 280.0);
        assert!(image_height(160.0) <= 120.0);
    }
}

//! Le lobby en plein écran : la scène seule, une croix pour en sortir et mes
//! commandes en bas, discrètes tant qu'on ne s'en approche pas.

use eframe::egui::{self, Color32, pos2, vec2};

use super::i18n::tr;
use super::{Action, App, Page, icons, theme, tour};

const FILL: Color32 = Color32::from_rgb(0x16, 0x17, 0x1b);
/// Sans bouger la souris, les commandes s'effacent presque.
const STILL: f32 = 3.0;

impl App {
    /// Entre dans le lobby en plein écran, ou en sort.
    pub(super) fn set_whole(&mut self, ctx: &egui::Context, on: bool) {
        self.whole = on;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    /// La scène occupe tout l'écran, sans colonne ni bandeau. Renvoie vrai tant
    /// qu'elle est affichée ; `desk` : des réglages sont ouverts par-dessus.
    pub(super) fn ui_whole(&mut self, ctx: &egui::Context, desk: bool) -> bool {
        let there = self.page == Page::Server && self.lobby_open() && !desk;
        // Sans la scène, il n'y a que les partages à mettre en grand.
        let there = there && (!self.settings.scene_hidden || self.stage_open());
        let f11 = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11));
        if !self.whole {
            if !(there && f11) {
                return false;
            }
            self.set_whole(ctx, true);
        }
        // Échap ferme d'abord ce qui est ouvert par-dessus.
        let over = egui::Popup::is_any_open(ctx)
            || self.card_open()
            || ctx.memory(|m| m.focused().is_some() || m.top_modal_layer().is_some());
        let escape = !over && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if !there || f11 && ctx.input(|i| i.viewport().fullscreen == Some(true)) || escape {
            self.set_whole(ctx, false);
            return false;
        }
        let mut actions = Vec::new();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::pal().chat))
            .show(ctx, |ui| {
                if self.stage_open() {
                    self.ui_stage_center(ui, &mut actions);
                } else {
                    self.ui_lobby(ui, &mut actions);
                }
            });
        self.ui_whole_tools(ctx, &mut actions);
        for a in actions {
            self.apply_ctx(ctx, a);
        }
        true
    }

    fn ui_whole_tools(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let screen = ctx.screen_rect();
        let mouse = ctx.pointer_latest_pos();
        let idle = ctx.input(|i| i.pointer.time_since_last_movement());
        let show = |id: &str, near: bool| {
            let goal = match near {
                true => 1.0,
                false if idle < STILL => 0.6,
                false => 0.25,
            };
            ctx.animate_value_with_time(egui::Id::new(id), goal, 0.18)
        };

        let near = mouse.is_some_and(|m| m.y > screen.bottom() - 130.0);
        let k = show("plein-bas", near);
        // En approchant, la barre se lève un peu.
        let at = vec2(0.0, -14.0 - 6.0 * ((k - 0.6) / 0.4).clamp(0.0, 1.0));
        egui::Area::new(egui::Id::new("plein-commandes"))
            .anchor(egui::Align2::CENTER_BOTTOM, at)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                ui.set_opacity(k);
                egui::Frame::new()
                    .fill(FILL.gamma_multiply(0.88))
                    .corner_radius(30)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            self.ui_voice_buttons(ui, 44.0, actions);
                            let tip = tr("Quitter le serveur");
                            if super::round_button(ui, icons::LEAVE, tip, None, 44.0).clicked() {
                                actions.push(Action::Leave);
                            }
                        });
                    });
            });

        let corner =
            mouse.is_some_and(|m| m.x > screen.right() - 140.0 && m.y < screen.top() + 120.0);
        let k = show("plein-haut", corner);
        let mut leave = false;
        egui::Area::new(egui::Id::new("plein-croix"))
            .anchor(egui::Align2::RIGHT_TOP, vec2(-16.0, 16.0))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                ui.set_opacity(k);
                let tip = tr("Quitter le plein écran (Échap)");
                leave = dot(ui, icons::CLOSE, tip, 44.0).clicked();
            });
        if leave {
            self.set_whole(ctx, false);
        }
    }

    /// Dans le coin de la scène : le tchat quand son panneau est fermé, et le
    /// plein écran.
    pub(super) fn ui_scene_corner(&mut self, ui: &mut egui::Ui, area: egui::Rect) {
        let open = self.side_open();
        let unread = self.view.as_ref().map_or(0, super::ServerView::unread);
        let max = area.max - vec2(14.0, 14.0);
        let row = egui::Rect::from_min_max(pos2(max.x - 100.0, max.y - 40.0), max);
        let line = egui::Layout::right_to_left(egui::Align::Center);
        let mut whole = false;
        let mut chat = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(line), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let tip = tr("Le lobby en plein écran (F11)");
            whole = dot(ui, icons::FULLSCREEN, tip, 40.0).clicked();
            if !open {
                let r = dot(ui, icons::FORUM, tr("Ouvrir le tchat"), 40.0);
                if unread > 0 {
                    let at = r.rect.right_top() + vec2(-5.0, 6.0);
                    let accent = theme::pal().accent;
                    super::rail_badge(ui, at, &unread.min(99).to_string(), accent);
                }
                tour::mark(ui.ctx(), tour::Spot::Side, r.rect);
                chat = r.clicked();
            }
        });
        if whole {
            self.set_whole(ui.ctx(), true);
        } else if chat {
            self.set_side_open(true);
            self.settings.save();
        }
    }
}

/// Un bouton rond posé sur la scène.
fn dot(ui: &mut egui::Ui, icon: &str, tip: &str, side: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    let hot = r.hovered() || r.has_focus();
    let (fill, ink) = if hot {
        (Color32::from_rgb(0x2d, 0x2e, 0x34), Color32::WHITE)
    } else {
        let ink = Color32::from_rgb(0xc5, 0xc7, 0xcf);
        (FILL.gamma_multiply(0.82), ink)
    };
    let painter = ui.painter();
    painter.circle_filled(rect.center(), side / 2.0, fill);
    icons::paint(painter, icon, rect.center(), side * 0.52, ink);
    r.on_hover_text(tip)
}

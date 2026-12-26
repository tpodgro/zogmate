//! Pas de lecteur intégré sur ce système : Zogmate propose le navigateur.

use eframe::egui;

pub struct Player;

impl Player {
    pub fn new(_channel: &str, _ctx: &egui::Context) -> Self {
        Self
    }

    pub fn place(&mut self, _window: Option<&str>, _rect: egui::Rect) -> Result<bool, String> {
        Err("les streams Twitch s'affichent dans l'application Windows et sur le site".into())
    }

    pub fn hide(&mut self) {}

    pub fn listen(&mut self, _on: bool) {}

    pub fn clicked(&self) -> bool {
        false
    }
}

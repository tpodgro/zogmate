//! « Remerciements » : ce que Zogmate doit aux autres.

use super::App;
use super::form::{self, Btn};
use super::i18n::tr;
use eframe::egui;

/// La liste complète, avec les licences et l'origine de chaque voix.
const FULL_LIST: &str = "https://github.com/tpodgro/zogmate#licence";

impl App {
    pub(super) fn ui_thanks(&mut self, ctx: &egui::Context) {
        if !self.thanks {
            return;
        }
        let works = [
            (
                "Twemoji, emoji-data",
                tr("Les émojis (Twitter et autres contributeurs, CC-BY 4.0 ; iamcal, MIT)"),
                "https://github.com/jdecked/twemoji",
            ),
            (
                "GIPHY",
                tr("La recherche de GIF (« Powered by GIPHY »)"),
                "https://giphy.com",
            ),
            (
                "Material Symbols",
                tr("Les icônes (Google, Apache 2.0)"),
                "https://github.com/google/material-design-icons",
            ),
            (
                "Pocket TTS",
                tr("Les voix des annonces (Kyutai, et les personnes qui ont prêté leur voix)"),
                "https://github.com/kyutai-labs/pocket-tts",
            ),
            (
                "Opus, RNNoise, WebRTC, OpenH264",
                tr("Le son et l'image, clairs et légers"),
                "https://opus-codec.org",
            ),
            (
                "Rust, egui, Rubik",
                tr("Le langage, l'interface et la police"),
                "https://github.com/emilk/egui",
            ),
        ];
        let title = tr("Remerciements");
        let hint = tr("Zogmate existe grâce au travail de toutes ces personnes. Merci !");
        let mut close = false;
        let open = form::dialog(ctx, "remerciements", 560.0, title, hint, |ui| {
            form::group(ui, "", |ui| {
                for (name, what, page) in works {
                    form::row(ui, name, what, 90.0, |ui| {
                        if Btn::quiet(tr("Voir")).small().show(ui) {
                            let _ = open::that(page);
                        }
                    });
                }
            });
            form::ending(ui, |ui| {
                close = Btn::main(tr("Fermer")).show(ui);
                if Btn::plain(tr("Toutes les licences")).show(ui) {
                    let _ = open::that(FULL_LIST);
                }
                if Btn::plain(tr("Code source")).show(ui) {
                    let _ = open::that(env!("CARGO_PKG_REPOSITORY"));
                }
            });
        });
        self.thanks = open && !close;
    }
}

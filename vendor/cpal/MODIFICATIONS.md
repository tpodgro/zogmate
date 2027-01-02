# Copie corrigée de cpal 0.18.2

Origine : https://crates.io/crates/cpal/0.18.2 (licence Apache-2.0, voir `LICENSE`).

## Ce qui change

`src/host/wasapi/stream.rs` : un appareil qui disparaît un instant n'empêche plus de
rouvrir le son.

Windows prévient l'originale depuis un de ses propres fils, et elle y initialise COM
en mode « STA ». Ce fil le reste jusqu'à la fin du programme. Quand Windows s'en sert
ensuite pour ouvrir l'appareil par défaut, l'ouverture échoue (`RPC_E_CHANGED_MODE`),
à chaque essai : on n'entend plus personne avant d'avoir relancé Zogmate. Ici, ces
rappels notent seulement ce qui s'est passé, et le fil du flux fait le reste.

Défaut signalé à l'origine : https://github.com/RustAudio/cpal/issues/1402. Cette
copie sera inutile quand une version de cpal le corrigera.

Chaque endroit modifié porte un commentaire « Zogmate ». `Cargo.toml` n'a plus les
exemples, absents de la copie.

# Copie corrigée d'eframe 0.32.3

Origine : https://crates.io/crates/eframe/0.32.3 (licence MIT ou Apache-2.0,
voir `LICENSE-MIT` et `LICENSE-APACHE`).

## Ce qui change

`src/native/glow_integration.rs` : une image que le système refuse d'afficher ne
ferme plus l'application.

L'originale s'arrête à la première erreur de `SwapBuffers`, et panique à la
première erreur de `wglMakeCurrent`. Windows peut refuser une image pendant qu'un
jeu en plein écran exclusif change la définition de l'écran (Alt + Tab dans un
jeu en 4/3, par exemple). Ici, l'erreur est notée une fois dans le journal,
l'application continue, et l'image suivante réessaie. Les textures des images
perdues sont gardées pour la première qui s'affiche.

Les passages modifiés portent la mention « Zogmate ». Les versions 0.33 et 0.34
d'eframe ont le même défaut : cette copie pourra disparaître quand une version
corrigée sera publiée.

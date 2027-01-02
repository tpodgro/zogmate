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

Au même endroit, deux limites sur ce qui part à la carte graphique :

- une fenêtre réduite ne peint plus rien. L'originale continue, sans que rien ne
  la ralentisse, puisque l'écran ne l'attend plus. Les textures passent toujours,
  et la carte les a prises avant l'image suivante ;
- quatre images au plus attendent leur tour. Un pilote peut en garder bien
  davantage quand un jeu occupe la carte, et chacune garde une copie des textures
  qu'elle a changées : 8 Mo pour un écran partagé.

Et une sur la planche des lettres : elle fait 4096 points de large, et non 16384.
egui double sa hauteur dès qu'une grande lettre n'y tient plus, et la garde en double,
en mémoire et sur la carte : 32 Mo pour quelques lignes de texte.

Enfin, la souris ne fait plus redessiner la fenêtre quand elle bouge ailleurs.
L'originale repeint tout à chaque mouvement brut, même loin de la fenêtre, tant que
celle-ci a le clavier. Les mouvements au-dessus d'elle arrivent toujours.

Deux ajouts pour les vieux PC :

- `NativeOptions::prefer_egl` (`src/epi.rs`) demande OpenGL à EGL avant WGL, quand
  l'application sait que celui de Windows ne suffit pas (voir `gui/fallback.rs`) ;
- `IntegrationInfo::paint_time` dit, deux fois par seconde, ce qu'une image a coûté à
  la carte graphique (voir `gui/weak.rs`).

Les passages modifiés portent la mention « Zogmate ». Les versions 0.33 et 0.34
d'eframe ont le même défaut : cette copie pourra disparaître quand une version
corrigée sera publiée.

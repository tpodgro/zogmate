# Copie corrigée de glutin 0.32.3

Origine : https://crates.io/crates/glutin/0.32.3 (licence Apache-2.0, voir `LICENSE`).

## Ce qui change

`src/api/egl/mod.rs` : EGL se trouve aussi dans `av_libglesv2.dll`, le fichier
d'ANGLE livré avec Zogmate (voir `installer/angle.sh`). Il réunit en un seul fichier
ce que Chrome mettait dans deux, et ses fonctions s'appellent `EGL_...` au lieu de
`egl...`.

Zogmate n'y a recours que si l'OpenGL de Windows ne suffit pas (voir `gui/fallback.rs`).
Les passages modifiés portent la mention « Zogmate ».

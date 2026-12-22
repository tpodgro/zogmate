# Copie corrigée d'unsafe-libopus 0.2.0

Origine : https://crates.io/crates/unsafe-libopus/0.2.0 (licence BSD-3-Clause,
voir `LICENSE`). Les tests d'origine ne sont pas repris.

## Ce qui change

`src/silk/PLC.rs` et `src/silk/CNG.rs` : la borne basse de l'écrêtage en
16 bits valait `0x8000` (soit +32768) au lieu de `-0x8000`. En C, la conversion
en `opus_int16` la rend négative ; elle s'est perdue dans la traduction en Rust.

Conséquence : dès qu'un paquet manquait, la trame reconstruite valait presque
partout +32767, c'est-à-dire un claquement à plein volume.

Le test `a_lost_packet_never_bangs` (`crates/zogmate-client/src/opus.rs`)
vérifie la correction. Cette copie pourra disparaître quand une version
corrigée sera publiée.

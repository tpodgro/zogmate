<p align="center"><img src="assets/zogspeak-logo.png" width="160" alt="Logo ZOGSPEAK"></p>

# ZOGSPEAK

**Chat vocal léger, 100 % open source, écrit en Rust.** L'esprit de TeamSpeak
(serveur que vous hébergez vous-même, voix de haute qualité, quasiment aucune
ressource consommée), sans le code propriétaire.

| | ZOGSPEAK 0.1 (mesuré) | Pour comparaison |
|---|---|---|
| RAM du serveur avec 2 clients qui parlent | **~6 Mo** | |
| RAM du client (audio + réseau) | **~8 Mo** | |
| CPU du serveur (2 voix, 14 s) | **< 10 ms au total** | |
| Taille du serveur / du client (Windows) | **3,6 Mo / 5,6 Mo**, sans DLL | |
| Codec | Opus 48 kHz, 48 kbit/s, FEC | même codec que TeamSpeak |
| Chiffrement | TLS 1.3 obligatoire (QUIC) | |
| Ports à ouvrir | **1 seul port UDP** (9987) | TS : UDP 9987 + TCP 10011/30033 |

## Architecture

```
┌──────────── client (zogspeak) ────────────┐        ┌──── serveur (zogspeak-server) ────┐
│ micro ─▶ RNNoise ─▶ VAD ─▶ Opus ─▶ datagramme ═══╗   │                                  │
│                                           │   ║   │  relais : copie le paquet aux     │
│ haut-parleurs ◀─ mixage ◀─ Opus/FEC/PLC ◀─ gigue ◀══╝═▶│  membres du même canal (pas de    │
│                                           │  QUIC  │  décodage ⇒ quasi zéro CPU)       │
│ commandes / chat ◀────────── flux fiable ═══════════▶│  canaux, pseudos, chat, mots de  │
└───────────────────────────────────────────┘        │  passe, état muet/sourd           │
                                                     └──────────────────────────────────┘
```

* **Une seule connexion QUIC** (crate `quinn`) par client : un flux fiable pour
  le contrôle, des *datagrammes non fiables* pour la voix (pas de
  retransmission ⇒ pas de latence ajoutée). Tout est chiffré en TLS 1.3.
* **Serveur = simple relais** : il ne décode jamais l'audio, il fait suivre les
  paquets Opus aux autres membres du canal. C'est ce qui le rend si léger.
* **Opus** via `unsafe-libopus` (libopus traduite en Rust) : aucune bibliothèque C
  à installer, même sous Windows. Trames de 20 ms, FEC intégré pour masquer les
  pertes, dissimulation de perte (PLC) quand un paquet manque.
* **Suppression de bruit RNNoise** (`nnnoiseless`, Rust pur) activée par défaut.
* **Tampon de gigue** par locuteur (40 ms) : remet les paquets dans l'ordre,
  récupère les pertes via FEC, rattrape la latence si elle s'accumule.
* **Sécurité « TOFU »** : le serveur génère son certificat au premier lancement ;
  le client épingle son empreinte à la première connexion et refuse ensuite tout
  autre certificat (comme les identités serveur de TeamSpeak).
* **Protections mémoire** : file d'envoi bornée par client (un client trop lent
  est déconnecté au lieu de faire gonfler la RAM), tailles de trames limitées.

```
crates/
  zogspeak-proto/   protocole commun (messages, format des paquets voix)
  zogspeak-server/  serveur
  zogspeak-client/  client en ligne de commande
```

## Démarrage rapide

### Serveur

```sh
zogspeak-server            # crée zogspeak-server.toml et zogspeak-data/ au 1er lancement
```

Ouvrez/redirigez le **port UDP 9987** sur votre box. Voir
[`zogspeak-server.example.toml`](zogspeak-server.example.toml) pour les canaux,
mots de passe, limites.

### Client

```sh
zogspeak --list-devices                       # voir micros et sorties
zogspeak 192.168.1.10 --nick Thomas           # se connecter (port 9987 par défaut)
zogspeak mon.serveur.fr:9987 -n Thomas -c Jeux --mode toggle
```

Commandes dans le client :

```
/list                 arborescence des canaux et utilisateurs
/join <canal> [mdp]   rejoindre un canal
/create <nom> [mdp]   créer un canal temporaire (supprimé quand il se vide)
/mute  /deaf          couper le micro / le son
/talk                 activer/désactiver l'émission (mode toggle)
/mode vad|continuous|toggle
/vad <dB>             seuil de détection de voix (défaut -45)
/volume <x>           volume de sortie
/msg <pseudo> <txt>   message privé        /all <txt>   message serveur
/stats                ping, paquets envoyés/reçus/perdus
<texte>               message au canal
```

Options utiles : `--bitrate 64000` (qualité), `--no-denoise`,
`--input-device "Yeti"`, `--output-device "Casque"`, `--test-tone` (bip de test
au lieu du micro).

## Compiler

Rust stable ≥ 1.85 (édition 2024).

```sh
cargo build --release
# binaires : target/release/zogspeak(.exe) et target/release/zogspeak-server(.exe)
```

* **Windows** : rien d'autre que Rust (outils MSVC installés par `rustup`).
* **Linux** : `sudo apt install libasound2-dev` (ALSA, pour le client).
* **macOS** : rien de plus.

Tests : `cargo test`.

## Feuille de route

- [x] Serveur : canaux permanents/temporaires, sous-canaux, mots de passe, limites, chat
- [x] Client CLI : voix Opus, RNNoise, VAD, toggle, muet/sourd, gigue + FEC/PLC
- [ ] **Interface graphique** (egui ou Slint) avec arborescence et voyants de parole
- [ ] **Push-to-talk** avec touche globale (nécessite l'interface graphique)
- [ ] Identités utilisateur (paire de clés) + groupes de permissions (admin, modérateur…)
- [ ] Kick / ban / déplacer un utilisateur, volumes par utilisateur
- [ ] Rééchantillonnage haute qualité, annulation d'écho, contrôle de gain automatique
- [ ] Persistance des canaux créés, journal d'administration
- [ ] Envoi de fichiers, signets de serveurs

## Licence

Double licence **MIT** ou **Apache 2.0**, au choix
([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
ZOGSPEAK n'est ni affilié ni compatible avec TeamSpeak.

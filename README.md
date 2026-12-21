<p align="center"><img src="assets/icon.png" width="140" alt="Logo ZOGSPEAK"></p>

# ZOGSPEAK

**Chat vocal léger, 100 % libre, écrit en Rust.** L'esprit de TeamSpeak : un
serveur que vous hébergez vous-même, une voix de haute qualité et très peu de
ressources consommées. Sans licence, sans limite de places, sans compte à créer.

![Fenêtre principale](assets/screenshots/principal.png)

## Ce que ça fait

- **Voix** : Opus 48 kHz, suppression de bruit, détection de la voix ou
  « appuyer pour parler » (touche globale sous Windows), volume par personne.
- **Canaux** : sous-canaux, mots de passe, limites de places, canaux temporaires.
- **Chat** : par canal avec historique, à tout le serveur, ou en messages
  privés. **Envoi de fichiers** en les glissant n'importe où dans la fenêtre :
  les images s'affichent dans la conversation ; vidéos, sons et PDF s'ouvrent
  avec le lecteur de votre système (ils se lisent directement dans le
  navigateur).
- **Glisser-déposer des utilisateurs** : un modérateur déplace quelqu'un en le
  faisant glisser sur un canal ; se glisser soi-même revient à changer de canal.
- **Partage d'écran** : un clic pour partager, un clic pour regarder.
- **Règles et modération** : règlement à accepter en entrant, rôles
  (membre, modérateur, administrateur), expulsion, bannissement temporaire ou
  définitif, déplacement d'utilisateurs, permissions réglables.
- **Sécurité** : tout est chiffré (TLS 1.3), identité du serveur vérifiée,
  identité de chaque utilisateur par clé (pas de mot de passe à voler).
- **Depuis un navigateur** : vos amis peuvent rejoindre le serveur sans rien
  installer, à l'adresse `https://adresse-du-serveur:9987`. La page reprend
  l'interface de l'application : mêmes panneaux, mêmes menus, mêmes thèmes,
  mêmes gestes (voix, chat, fichiers, amis, modération, visionnage des
  partages d'écran).
- **Amis sans compte** : chaque ordinateur a un tag unique, du type
  `TOMAZKI#EUW99`. Ajoutez vos amis, voyez quand ils se connectent et sur quel
  serveur vous les avez vus pour la dernière fois.
- **Serveurs favoris** dans une barre latérale, **sons de notification**
  (arrivées, départs, messages, micro), **six thèmes** dont un clair.
- **Un seul numéro de port** (9987) : UDP pour l'application, TCP pour le
  navigateur.

| Accueil : favoris et amis | Depuis un navigateur |
|---|---|
| ![Accueil](assets/screenshots/accueil.png) | ![Client web](assets/screenshots/navigateur.png) |

## Installer (Windows)

Lancez **`ZOGSPEAK-Setup-0.4.0.exe`**. Il installe l'application, crée les
raccourcis et, si vous cochez « Serveur », ajoute la règle de pare-feu.

Les exécutables ne sont pas signés : Windows SmartScreen peut afficher
« Windows a protégé votre ordinateur ». Cliquez sur *Informations
complémentaires* puis *Exécuter quand même*.

## Héberger un serveur

### Sur votre PC Windows

1. Dans ZOGSPEAK, cliquez sur **« Héberger un serveur sur ce PC »** (ou lancez
   « Serveur ZOGSPEAK » depuis le menu Démarrer).
2. La fenêtre du serveur affiche l'**adresse à donner à vos amis** et une
   **clé administrateur**. Le port est ouvert automatiquement sur votre box.
3. Dans ZOGSPEAK : menu du serveur **☰ → Utiliser une clé de privilège**,
   collez la clé : vous êtes administrateur.

Le serveur fonctionne tant que sa fenêtre reste ouverte.

#### Ouverture automatique du port

Le serveur essaie, dans l'ordre : UPnP par découverte, UPnP en s'adressant
directement à la box (utile quand le PC a plusieurs cartes réseau ou un
pare-feu strict), puis NAT-PMP. Il affiche ensuite l'adresse publique à
partager. Si rien ne passe, il **réessaie tout seul toutes les 90 secondes** :
il suffit d'activer UPnP dans l'interface de la box, sans relancer le serveur.

Deux cas ne peuvent pas être résolus par un logiciel, et le serveur le dit
clairement quand il les détecte :

- la box n'a ni UPnP ni NAT-PMP (ou ils sont désactivés) : il faut l'activer,
  ou rediriger le port UDP 9987 (et TCP 9987 pour le navigateur) à la main ;
- l'opérateur partage une adresse IP entre plusieurs abonnés (4G/5G, certaines
  offres fibre) : demandez une « IP fixe » ou hébergez sur un VPS.

### Rejoindre depuis un navigateur

Le serveur intègre une page web : `https://adresse:9987`. Elle fonctionne avec
Chrome, Edge et Firefox récents (le micro passe par WebCodecs).

Sans nom de domaine, le serveur utilise un certificat auto-signé : le
navigateur affiche un avertissement à la première visite (*Paramètres avancés*
puis *Continuer*). Pour le supprimer, donnez un vrai certificat au serveur :

```toml
web_cert = "/etc/letsencrypt/live/mon-serveur.fr/fullchain.pem"
web_key  = "/etc/letsencrypt/live/mon-serveur.fr/privkey.pem"
```

`web = false` désactive complètement le client web.

### Sur un VPS Linux

```sh
tar xzf zogspeak-server-0.4.0-linux-x86_64.tar.gz
cd zogspeak-server
sudo ./install.sh
```

Le script installe un binaire statique (aucune dépendance), crée un service
systemd durci qui démarre avec la machine, ouvre le port dans `ufw` ou
`firewalld`, puis affiche l'adresse et la clé administrateur.
Pensez à autoriser le **port 9987 en UDP et en TCP** dans le pare-feu de votre
hébergeur (TCP sert au client web).

```sh
sudo journalctl -u zogspeak | grep CLÉ     # retrouver la clé administrateur
sudoedit /var/lib/zogspeak/zogspeak-server.toml && sudo systemctl restart zogspeak
```

### Avec Docker

```sh
docker compose up -d && docker compose logs
```

### Configuration

Le serveur crée `zogspeak-server.toml` au premier lancement ; rien n'est
obligatoire. Voir [`zogspeak-server.example.toml`](zogspeak-server.example.toml)
pour toutes les options : nom, règlement, mot de passe, canaux, permissions des
membres, limites. **Par défaut il n'y a aucune limite** de places ni de taille
de fichier ; vous pouvez en fixer si votre serveur est public.

Sauvegardez le dossier `zogspeak-data` : il contient l'identité du serveur,
les rôles, les bannissements, l'historique et les fichiers.

## Rôles

| | Membre | Modérateur | Administrateur |
|---|---|---|---|
| Parler, écrire, messages privés | ✔ | ✔ | ✔ |
| Envoyer des fichiers, partager son écran, créer un canal temporaire | réglable | ✔ | ✔ |
| Entrer dans les canaux protégés ou pleins | | ✔ | ✔ |
| Expulser, bannir, déplacer, supprimer un canal temporaire | | ✔ | ✔ |
| Créer ou supprimer un canal permanent, nommer des modérateurs | | | ✔ |

Clic droit sur un utilisateur ou un canal pour agir. On ne peut jamais agir sur
quelqu'un de rang égal ou supérieur.

## Sécurité

- **Chiffrement** : QUIC + TLS 1.3 pour la voix, le chat, les fichiers et l'écran.
- **Identité du serveur** : le client retient le certificat du serveur à la
  première connexion. Si quelqu'un tente ensuite de se faire passer pour ce
  serveur, la connexion est refusée avec un message clair.
- **Identité des utilisateurs** : une clé créée au premier lancement. Rôles et
  bannissements y sont attachés ; il n'y a aucun mot de passe de compte.
- **Clé administrateur à usage unique**, générée par le serveur tant qu'aucun
  administrateur n'existe.
- **Fichiers** : noms nettoyés, identifiants aléatoires de 128 bits, jamais de
  chemin fourni par un client. Le client n'ouvre directement que les images,
  vidéos, sons, PDF et textes ; **un fichier reçu n'est jamais exécuté**.
- **Anti-abus** : anti-flood du chat, plafond de paquets voix, tailles de
  messages bornées, files d'attente bornées (un client lent est déconnecté au
  lieu de faire gonfler la mémoire), délai sur les mauvais mots de passe,
  limite de connexions par adresse IP en option.
- **Client web** : HTTPS uniquement, politique de sécurité du contenu stricte,
  origine des WebSocket vérifiée, fichiers servis en téléchargement (seuls les
  images, sons et vidéos s'affichent, dans un bac à sable), jeton de session
  requis pour lire ou envoyer un fichier.
- **Amis** : la liste d'amis reste sur votre ordinateur. Le serveur relaie les
  demandes mais ne stocke rien. Un ami est reconnu par sa clé, pas par son
  pseudo : personne ne peut se faire passer pour lui.
- **Service Linux durci** : utilisateur dédié sans privilèges, système de
  fichiers en lecture seule hors du dossier de données.

## Légèreté (mesuré sous Linux)

| | |
|---|---|
| Serveur, 6 personnes dont 2 navigateurs, voix + partage d'écran | **8 Mo de RAM**, CPU négligeable |
| Cœur du client (voix + réseau, sans fenêtre) | 7 à 10 Mo |
| Installeur Windows | 6 Mo |
| Serveur (binaire) | 5 Mo |

Le serveur ne décode jamais l'audio ni l'image : il relaie des paquets.

## Architecture

```
crates/
  zogspeak-proto/   protocole (messages, paquets voix, trames d'écran)
  zogspeak-server/  serveur : canaux, rôles, relais, fichiers, historique,
                    ouverture de port, client web (web/)
  zogspeak-client/  cœur du client (audio, réseau, écran) + interface (egui)
installer/          installeur Windows (NSIS)
deploy/             installation Linux (systemd)
```

Une seule connexion QUIC par client :

| Flux | Usage |
|---|---|
| Datagrammes non fiables | voix (Opus, trames de 20 ms, FEC) |
| Flux de contrôle | canaux, chat, modération |
| Un flux par transfert | envoi et réception de fichiers |
| Un flux par partage | images d'écran (seules les zones modifiées, en JPEG) |

Les navigateurs passent par HTTPS et un WebSocket sur le même numéro de port
en TCP : contrôle en JSON, voix Opus et images d'écran en messages binaires.
Le serveur relaie les mêmes paquets Opus entre clients natifs et navigateurs,
sans transcodage.

## Compiler

Rust stable ≥ 1.88.

```sh
cargo build --release      # target/release/zogspeak et zogspeak-server
cargo test                 # tests unitaires + scénarios de bout en bout
```

- **Windows** : rien d'autre que Rust.
- **Linux** : `sudo apt install libasound2-dev` (client).
- Installeur : `makensis -DVERSION=0.4.0 -DBIN=../target/release installer/zogspeak.nsi`

## État et limites connues

- Les versions Windows sont compilées depuis Linux ; la capture d'écran Windows
  (GDI) et la touche globale n'ont pas encore été essayées sur une vraie machine.
- L'ouverture automatique du port n'a pas pu être essayée sur une vraie box
  (seules les parties calculables sont testées automatiquement).
- Client web : essayé avec Chrome. La voix passe par TCP (WebSocket), donc un
  peu plus sensible aux pertes réseau que l'application. Le navigateur peut
  regarder un partage d'écran mais pas encore partager le sien.
- Amis : pas de serveur central, donc la présence d'un ami n'est visible que
  sur le serveur où vous êtes connecté. Hors de là, ZOGSPEAK indique le dernier
  serveur où il a été vu. Une demande d'ami se fait entre deux personnes
  connectées au même serveur.
- Le partage d'écran envoie les zones modifiées en JPEG : excellent pour un
  bureau, du code ou un document, plus gourmand qu'un codec vidéo pour un jeu
  ou un film en plein écran. Il partage l'écran principal, sans le son.
- Linux : capture d'écran sous X11 uniquement. macOS : pas de partage d'écran.

## Feuille de route

- [ ] Codec vidéo (H.264 / AV1) pour le partage d'écran, choix de l'écran ou d'une fenêtre, son du PC
- [ ] Partage d'écran depuis le navigateur, voix du navigateur en WebTransport (UDP)
- [ ] Annuaire optionnel pour voir ses amis en ligne sur tous les serveurs
- [ ] Certificat Let's Encrypt automatique pour le client web
- [ ] Annulation d'écho et contrôle automatique du gain
- [ ] Interface d'administration (éditer canaux et permissions sans fichier)
- [ ] Signature des exécutables Windows, mises à jour automatiques
- [ ] Applications mobiles

## Licence

Double licence **MIT** ou **Apache 2.0**, au choix
([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
ZOGSPEAK n'est ni affilié ni compatible avec TeamSpeak.

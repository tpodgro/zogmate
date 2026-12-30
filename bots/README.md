# Écrire un bot pour son serveur Zogmate

Un bot est un programme que tu fais tourner toi-même, sur ton PC ou à côté du
serveur. Il reçoit ce qui se passe et peut agir : écrire, réagir, déplacer
quelqu'un, créer un canal… Il faut un serveur Zogmate 0.32 ou plus récent, avec
son client web actif (`web = true`, le réglage de départ).

## Démarrer

1. Dans l'application : Réglages, « Développeur », active le **mode Développeur**.
2. Réglages du serveur, « Bots » : donne un nom, puis « Créer ». Il faut être
   administrateur du serveur.
3. « Copier les réglages du bot », et colle-les dans un fichier `bot.env` de ce
   dossier. Si tu as rejoint le serveur par son nom (`Nom#CODE`), remplace
   `ADRESSE-DU-SERVEUR` par l'adresse de sa machine.
4. Avec [Node.js](https://nodejs.org) 20.6 ou plus récent, dans ce dossier :

```sh
npm install
npm start
```

Écris `!aide` dans le tchat : le bot répond. Son code est dans
[`exemple.mjs`](exemple.mjs), à modifier comme tu veux.

**Le jeton est un mot de passe.** Ne le publie pas et ne le mets pas dans Git.
S'il a fuité, « Nouveau jeton » rend l'ancien inutilisable.

## Ce qu'un bot voit et peut faire

- **Droits** : ceux du rôle que tu lui donnes, comme pour une personne. Le rôle de
  base suffit pour répondre dans le tchat. Évite « administrateur ».
- **Canaux privés** : il n'en voit ni le nom, ni les occupants, tant qu'il n'y est
  pas invité. Un canal à mot de passe reste fermé, sauf si le bot y est invité.
- **Répondre partout** : dès qu'on lui parle dans un canal, avec `!` ou `@SonNom`, il
  reçoit ce message et peut y écrire jusqu'à sa déconnexion, même si le canal est
  privé, verrouillé ou à mot de passe. Il ne reçoit rien d'autre de ce canal, et
  `place.channel` peut donc être absent de sa liste de canaux. Avant la 0.32.6, il
  ne recevait rien de ces canaux.
- **Expulsion** : personne ne l'expulse, ne l'exclut ni ne le déplace. Un
  administrateur l'arrête dans les réglages du serveur, page Bots : « Supprimer » ou
  « Nouveau jeton ».
- **Messages** : au départ, il ne reçoit que ses messages privés, ceux qui le
  taguent (`@SonNom`) et ceux qui commencent par `!`. « Lire tous les messages » lui
  donne le reste, dans les canaux où il peut entrer et dans Global.
- **Sauvegarde des messages privés** : le serveur accepte pour lui la durée que chacun
  choisit. Ces copies restent sur l'appareil de la personne.
- **Commandes discrètes** : une commande que le bot a déclarée (`commands`) ne se
  montre qu'à la personne qui l'écrit et au bot. Avec `answer`, sa réponse aussi. Ni
  l'une ni l'autre ne reste dans l'historique du canal.
- **Voix** : il n'entend rien et ne parle pas.
- **Place** : il est affiché à part, sous les canaux, et ne prend pas de place dans un
  canal limité. Jusqu'à la 0.32.0, il apparaît, micro et son coupés, dans le canal
  d'arrivée ; `join` l'envoie ailleurs.
- **Badge** : tout le monde voit « BOT » à côté de son nom.
- **Fiche** : elle s'ouvre d'un clic sur le bot. `profile` y écrit un petit texte.
  Une ligne `!commande Pseudo : ce qu'elle fait` y devient un bouton, qui écrit la
  commande dans le tchat.
- **Limites** : 6 messages d'affilée, puis un par seconde. 50 bots par serveur.

## Le protocole

Un WebSocket sur `wss://adresse:port/api/v1/bot`, le port du client web. Chaque
message est un objet JSON. Le premier donne le jeton :

```json
{ "token": "zogbot_…" }
```

Le serveur répond par `ready`, ou par `closed` si le jeton est refusé.

Sans certificat reconnu (`web_cert`), celui du serveur est fait par lui-même. Vérifie
alors que son empreinte SHA-256 est celle de `ZOGMATE_FINGERPRINT` **avant**
d'envoyer le jeton, comme le fait [`zogmate.mjs`](zogmate.mjs).

De nouveaux champs et de nouveaux évènements peuvent s'ajouter : ignore ceux que tu
ne connais pas. Le serveur envoie un ping toutes les 20 secondes, auquel les
bibliothèques WebSocket répondent d'elles-mêmes.

### Évènements reçus

| `type` | Contenu |
|---|---|
| `ready` | `api`, `server.name`, `bot` (`id`, `name`, `reads_all`), `channels`, `members` |
| `message` | un message d'un autre |
| `sent` | un message du bot, avec son `id`, pour le modifier ensuite |
| `message_edited` | `id`, `text` |
| `message_deleted` | `id` |
| `reactions` | `id`, `reactions` : liste complète de `{emoji, names}` |
| `member_joined`, `member_moved`, `member_updated` | `member` |
| `member_left` | `id`, `name`, `reason` |
| `channel_created`, `channel_updated` | `channel` |
| `channel_deleted` | `id` |
| `poke` | `id` et `name` de l'auteur, `text` |
| `ok`, `error` | réponse à une demande : `ref`, et `message` pour une erreur |
| `closed` | `reason` ; `retry` dit s'il est utile de se reconnecter |

Les modifications, suppressions et réactions ne concernent que les messages reçus
pendant cette connexion.

```json
{
  "type": "message", "id": 812, "time": 1798430000,
  "place": { "channel": 3 },
  "author": { "id": 7, "identity": "9f2c…", "name": "Zoé", "bot": false },
  "text": "!de 20",
  "file": null
}
```

- **`place`** : où répondre. `"global"`, `{"channel": 3}`, ou `{"member": 7}` pour un
  message privé.
- **Membre** : `id`, `identity`, `name`, `channel`, `muted`, `deafened`, `sharing`,
  `bot`. `id` change à chaque connexion ; `identity` reste, garde-la pour reconnaître
  quelqu'un.
- **Canal** : `id`, `parent`, `name`, `topic`, `position`, `text_only`, `locked` (le bot
  ne peut pas y entrer), `max_members`. `id` peut changer quand le serveur redémarre.

### Demandes

Ajoute un `ref` de ton choix pour recevoir `ok`, ou pour savoir quelle demande a
échoué.

| `type` | Champs |
|---|---|
| `send` | `place`, `text` |
| `answer` | `message`, `text` : répond à un message reçu, là où il a été écrit ; seul son auteur voit la réponse (après la 0.38.0) |
| `commands` | `names` : ses commandes, sans `!`, 100 au plus ; à redonner à chaque connexion (après la 0.38.0) |
| `edit` | `message`, `text` |
| `delete` | `message` |
| `react` | `message`, `emoji` ; une deuxième fois, la réaction s'enlève |
| `join` | `channel`, `password` si besoin |
| `move` | `member`, `channel` |
| `kick` | `member`, `reason` |
| `poke` | `member`, `text` |
| `create_channel` | `name`, `parent`, `permanent` (sinon il disparaît une fois quitté) |
| `delete_channel` | `channel` |
| `profile` | `about` : le texte de sa fiche, 1000 caractères au plus (190 en 0.32.1, absent avant) |

```json
{ "type": "send", "place": { "channel": 3 }, "text": "Bonjour !", "ref": 1 }
```

Un serveur plus ancien refuse `answer` et `commands` par une erreur : le bot peut alors
répondre en privé, avec `{"member": …}`.

Au clic droit sur un canal ou une personne, le mode Développeur ajoute « Copier
l'identifiant ».

## Licence

Ce dossier est sous licence MIT ([texte](LICENSE)), contrairement au reste de Zogmate :
reprends ce code dans ton bot, modifie-le et publie-le comme tu veux.

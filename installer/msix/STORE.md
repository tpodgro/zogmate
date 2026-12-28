# Publier Zogmate sur le Microsoft Store

Le Store signe lui-même le paquet après validation : l'installation se fait
sans avertissement SmartScreen. L'inscription est gratuite pour un particulier.

## Marche à suivre

1. **Créer le compte développeur** sur <https://storedeveloper.microsoft.com>
   (compte « Individual »). Microsoft vérifie l'identité avec une pièce
   d'identité et un selfie.
2. Dans **Partner Center**, « Apps and games », « New product », « MSIX or PWA
   app », puis réserver le nom **Zogmate**.
3. L'identité du produit (« Product management », « Product identity ») est
   déjà inscrite dans `installer/msix/build.ps1` : `TOMAZKI.Zogmate`. Rien à
   régler dans le dépôt.
4. Identifiant Store : `9PPCV5705M6T`, page
   <https://apps.microsoft.com/detail/9PPCV5705M6T>.
5. Fabriquer le paquet : onglet Actions, « Paquet Store », « Run workflow ».
   Une fois terminé, télécharger l'artefact `msix` en bas de la page du job :
   il contient `Zogmate-Store.msix`. (Chaque version publiée par « Release »
   joint aussi ce fichier à la version.)
6. Dans Partner Center, « Start submission » :
   - **Packages** : déposer `Zogmate-Store.msix` ;
   - **Pricing and availability** : gratuit, tous les marchés ;
   - **Properties** : catégorie « Social », sous-catégorie éventuelle, adresse
     du site et de la déclaration de confidentialité (plus bas) ;
   - **Age ratings** : questionnaire (voir plus bas) ;
   - **Store listings** : textes ci-dessous, en anglais et en français, plus
     au moins une capture d'écran par langue ;
   - **Submission options** : la justification de `runFullTrust` (plus bas).
7. Envoyer. La certification prend en général quelques jours ouvrés.

## Ce qui diffère de la version installée par le site

- Le paquet contient l'application seule. L'hébergement d'un serveur se fait
  depuis la page « Ton serveur », comme d'habitude. Le serveur en ligne de commande
  (`zogmate-server.exe`) reste dans l'installeur du site.
- Pas de règle de pare-feu ajoutée à l'installation : Windows pose la question
  la première fois que vous hébergez.
- Les mises à jour passent par le Store, mais se lancent depuis Zogmate : il les
  télécharge, prévient, puis Windows le ferme, le remplace et le rouvre. Le Store
  ne les propose qu'une fois la soumission validée, parfois quelques heures après.
  Pour l'essayer, il faut deux versions publiées de suite : la mise à jour est
  faite par la version déjà installée, pas par la nouvelle.
- Les réglages et l'identité sont rangés dans l'espace de l'application
  Store : ils ne sont pas partagés avec une installation faite par le site.
  Pour passer de l'une à l'autre, utilisez Réglages, Mes appareils (code
  d'appairage ou fichier de compte).

## Propriétés

| Champ | Valeur |
|---|---|
| Category | Social |
| Website | https://zogmate.com/ |
| Privacy policy URL | https://github.com/tpodgro/zogmate/blob/main/PRIVACY.md |
| Support contact | https://github.com/tpodgro/zogmate/issues |
| System requirements | Windows 10 version 2004 ou plus récent, 64 bits ; micro recommandé |

À la question « Does this product access, collect or transmit personal
information? » : **Yes** (la voix, les messages et les fichiers sont transmis
aux serveurs choisis par l'utilisateur et aux autres participants), d'où
l'adresse de la déclaration de confidentialité.

## Classification par âge (questionnaire IARC)

Type d'application : communication / réseau social. Points à déclarer
honnêtement :

- les utilisateurs peuvent communiquer entre eux (voix, texte) : **oui** ;
- les utilisateurs peuvent échanger des fichiers, images et vidéos : **oui** ;
- le contenu échangé n'est pas modéré par l'éditeur (chaque serveur a ses
  propres modérateurs) ;
- pas d'achats, pas de publicité, pas de partage de position ;
- **jeu d'argent simulé : oui**. Le canal propose un poker (Texas hold'em, en tournoi ou en cashgame), gratuit
  ou en misant des Sparks. Les Sparks se gagnent en utilisant l'application : ils ne
  s'achètent pas, ne se revendent pas et ne s'échangent contre aucun argent ni lot ;
- jeu d'argent réel, mises en argent réel ou en cryptomonnaie : **non**.

**Constaté le 28 décembre 2026** : pour le type « Social or Communication », le
questionnaire ne pose aucune question sur les jeux d'argent simulés, et « purchase digital
goods » ne parle que d'achats payants. Les réponses déjà données restent exactes. Le poker
est donc déclaré ailleurs : dans la fiche, et en anglais dans « Additional Testing
Information », « Notes for certification ». Si Microsoft ajoute la question ou demande une
nouvelle note, réponds comme ci-dessus.

## Justification de la capacité `runFullTrust`

> Zogmate is a classic Win32 desktop application (written in Rust, no UWP
> components) packaged with MSIX. It needs full trust to capture the screen or
> a window for screen sharing, to capture and play audio through WASAPI, to
> register a global push-to-talk key, and to listen on a UDP/TCP port when the
> user chooses to host a voice server on their own PC.

## Fiche en anglais (en-us)

**Product name** : Zogmate

**Short description**

> Voice chat around the fire. Host your own server in one click, see who is talking, watch streams together. Free, no account, no ads.

**Description**

> Zogmate brings back the spirit of classic voice chat servers with today's comfort. One small application is both the client and the server: host your own server in one click, talk with crystal-clear voice, share your screen and call your friends directly.
>
> No account, no seat limit, no ads. Zogmate is free and open source software (AGPL-3.0), written in Rust.
>
> THE LOBBY
> Everyone sits around the fire as a 3D flame that moves its mouth and grows when they talk, so you see at a glance who is there. Ten places, from the living room to orbit, with light that follows the time of day.
>
> YOUR FLAME
> Any color, twenty-one shapes and a wardrobe: eyes, mouths, glasses, hats, beards, wings and things to hold. The others see your choice. Some items unlock with Sparks, points you earn by talking, which you can turn off in the settings.
>
> SCREEN SHARING AND STREAMS
> Share a whole screen or a single application, with its sound. A shared screen takes the center and your friends sit in front of it. When several people share, watch them side by side. When a friend is live on Twitch, one click opens their stream in your browser.
>
> VOICE
> Opus at 48 kHz, noise suppression, voice detection or push-to-talk with a global key, volume per person.
>
> YOUR OWN SERVER
> One button starts a server on your PC, opens the port on your router and gives you an invite for your friends. They never need your IP address, and can also join from a web browser, on a computer or a phone.
>
> CHAT
> Per channel, server-wide or private. Paste images, drop files, play videos in place, color emoji and GIF search.
>
> GAMES
> Start a game in your channel: Scribble, where one draws and the others guess, Who Blew It?, where a traitor hides among you, or Texas hold'em poker, free or with Sparks at stake. Sparks are points you earn in the app: they can't be bought or turned into money.
>
> FRIENDS AND DIRECT CALLS
> Add a friend with a friend code, then call them without any server, machine to machine, end-to-end encrypted.
>
> YOUR ACCOUNT IS YOURS
> Your identity is a key stored on your computer. Pair your other devices with a one-time code to find the same tag, roles, friends and favorites there.
>
> ROLES AND MODERATION
> Rules to accept, custom roles and permissions, kick and ban, channels with passwords and seat limits.

**What's new in this version**

> THE SEASON IS OPEN until March 28: daily and weekly challenges earn stars that unlock Sparks and exclusive items. Free, nothing to buy.
> SCREEN SHARING: choose who can watch, the whole server or only your channel, and change it without stopping the share.
> GAMES can be paused by the host, or by a vote of the players.
> LOBBY: private messages and pokes show above the sender's flame, for your eyes only.
> POKES: the same person can poke you 5 times a minute at most, and you can pick your own limit.
> CALLS between friends ring right away. During a call you stay on your server, muted, and come back when you hang up. Both of you need a recent version.
> WHISPERS: a sound or a voice tells you when your whisper cannot be heard.
> CHANNELS: the chat says who moved, kicked, banned or muted someone.
> SERVERS you join stay in the left bar until you remove them.
> SPARKS: choose your own daily limits for sending and playing.
> BOTS: server admins can add their own, and a click on a bot shows its commands.
> FIXED: Zogmate no longer freezes when Windows Explorer is stuck while an alert shows up.

**Product features**

- Host your own voice server in one click
- A lobby where you see who is talking
- Opus 48 kHz voice with noise suppression
- Share a screen or a single application, with sound
- Watch several screen shares side by side
- Direct end-to-end encrypted calls between friends
- Chat with files, images, videos, color emoji and GIFs
- No account: pair your devices with a one-time code
- Three games to play in a channel: Scribble, Who Blew It? and poker
- Roles, permissions and moderation tools
- Friends can join from a web browser, even on a phone
- Free and open source, no ads

**Keywords** (7 au plus) : voice chat, voip, gaming, screen sharing, self-hosted,
open source, team chat

**Copyright and trademark info** : Free software, AGPL-3.0 licence. The Zogmate name and logo are not covered by it.

## Fiche en français (fr-fr)

**Nom du produit** : Zogmate

**Description courte**

> Le chat vocal autour du feu. Héberge ton serveur en un clic, vois qui parle, regardez des streams ensemble. Gratuit, sans compte, sans publicité.

**Description**

> Zogmate retrouve l'esprit des serveurs vocaux d'autrefois avec le confort d'aujourd'hui. Une seule petite application fait à la fois client et serveur : héberge ton serveur en un clic, parle avec une voix limpide, partage ton écran et appelle tes amis directement.
>
> Sans compte, sans limite de places, sans publicité. Zogmate est un logiciel libre (AGPL-3.0), écrit en Rust.
>
> LE LOBBY
> Chacun est une flamme en 3D assise autour du feu, qui remue la bouche et grandit quand il parle : tu vois d'un coup d'œil qui est là. Dix lieux, du salon à l'orbite, avec la lumière de l'heure qu'il est.
>
> TA FLAMME
> La couleur que tu veux, vingt et une silhouettes et une garde-robe : yeux, bouches, lunettes, chapeaux, barbes, ailes, objets à tenir. Les autres voient ton choix. Certains objets se débloquent avec des Sparks, des points gagnés en parlant, que tu peux refuser dans les réglages.
>
> PARTAGE D'ÉCRAN ET STREAMS
> Partage un écran entier ou une seule application, avec son audio. L'écran partagé prend le centre et ta bande s'installe devant. Quand plusieurs personnes partagent, regarde-les côte à côte. Quand un ami est en direct sur Twitch, un clic ouvre son stream dans ton navigateur.
>
> VOIX
> Opus 48 kHz, suppression de bruit, détection de la voix ou « appuyer pour parler » avec une touche globale, volume par personne.
>
> TON SERVEUR
> Un bouton démarre un serveur sur ton PC, ouvre le port sur ta box et te donne une invitation pour tes amis. Ils n'ont jamais besoin de ton adresse IP, et peuvent aussi venir depuis un navigateur, sur ordinateur ou sur téléphone.
>
> TCHAT
> Par canal, global ou privé. Colle des images, dépose des fichiers, lis les vidéos sur place, émojis en couleur et recherche de GIF.
>
> JEUX
> Lance une partie dans ton canal : Gribouille, où l'un dessine et les autres devinent, Qui a soufflé ?, où un traître se cache parmi vous, ou un poker Texas hold'em, gratuit ou en misant des Sparks. Les Sparks sont des points gagnés dans l'application : ils ne s'achètent pas et ne se changent pas en argent.
>
> AMIS ET APPELS DIRECTS
> Ajoute un ami avec son code ami, puis appelle-le sans serveur, d'une machine à l'autre, chiffré de bout en bout.
>
> TON COMPTE T'APPARTIENT
> Ton identité est une clé rangée sur ton ordinateur. Appaire tes autres appareils avec un code à usage unique pour y retrouver ton tag, tes rôles, tes amis et tes favoris.
>
> RÔLES ET MODÉRATION
> Règlement à accepter, rôles et permissions sur mesure, expulsion et bannissement, canaux avec mot de passe et limite de places.

**Nouveautés de cette version**

> LA SAISON EST OUVERTE jusqu'au 28 mars : les défis du jour et de la semaine donnent des étoiles, qui débloquent des Sparks et des objets exclusifs. C'est gratuit, il n'y a rien à acheter.
> LE PARTAGE D'ÉCRAN : choisis qui le voit, tout le serveur ou ton canal seulement, et change d'avis sans le couper.
> LES JEUX se mettent en pause, par le gérant ou par un vote des joueurs.
> LE LOBBY : messages privés et pokes s'affichent au-dessus de la flamme de qui les envoie. Toi seul les vois.
> LES POKES : une même personne peut te poker 5 fois par minute au plus, et tu peux choisir ta limite.
> LES APPELS entre amis sonnent aussitôt. Pendant l'appel, tu restes sur ton serveur, micro et son coupés, et tu y reviens en raccrochant. Il faut une version récente des deux côtés.
> LES CHUCHOTEMENTS : un son ou une voix te prévient quand on ne peut pas t'entendre.
> LES CANAUX : le tchat dit qui a déplacé, expulsé, banni ou rendu muet quelqu'un.
> LES SERVEURS que tu rejoins restent dans la barre de gauche jusqu'à ce que tu les retires.
> LES SPARKS : choisis tes propres limites d'envoi et de jeu par jour.
> LES BOTS : l'administrateur d'un serveur peut ajouter les siens, et un clic sur un bot montre ses commandes.
> CORRIGÉ : Zogmate ne gèle plus quand l'explorateur de Windows est bloqué au moment d'une alerte.

**Fonctionnalités**

- Héberge ton serveur vocal en un clic
- Un lobby où tu vois qui parle
- Voix Opus 48 kHz avec suppression de bruit
- Partage d'un écran ou d'une seule application, avec le son
- Plusieurs partages d'écran côte à côte
- Appels directs chiffrés de bout en bout entre amis
- Tchat avec fichiers, images, vidéos, émojis en couleur et GIF
- Sans compte : appaire tes appareils avec un code à usage unique
- Trois jeux à lancer dans un canal : Gribouille, Qui a soufflé ? et le poker
- Rôles, permissions et outils de modération
- Tes amis peuvent venir depuis un navigateur, même sur téléphone
- Libre et gratuit, sans publicité

**Mots-clés** : chat vocal, voip, jeux, partage d'écran, auto-hébergé, logiciel
libre, discussion d'équipe

## Captures d'écran

Le Store demande au moins une capture par langue, en PNG, de 1366 × 768 ou
plus. Celles du site (`docs/img/`, 1366 × 768) ont la bonne taille mais sont
en WebP : convertis-les en PNG, ou refais-les depuis l'application installée,
en français puis en anglais (Réglages, Apparence, Langue).
Suggestions : le lobby avec quelques personnes, un stream au centre, la page
« Ton serveur », un appel direct.

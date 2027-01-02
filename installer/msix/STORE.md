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

## Envoi automatique

`.github/workflows/store.yml` regarde toutes les heures, et après chaque
« Release », si une version plus récente que celle du Store est sortie. Dès que
Microsoft n'en vérifie plus aucune, il envoie `Zogmate-Store.msix` avec les fiches
ci-dessous, telles qu'elles sont dans l'étiquette de la version. Les captures, le
prix et la classification par âge ne changent pas. Un brouillon ouvert à la main
dans Partner Center n'est jamais effacé : tant qu'il existe, rien ne part.

À régler une seule fois :

1. Partner Center, « Account settings », « Tenants » : associer ou créer un
   annuaire Microsoft Entra.
2. « User management », « Microsoft Entra applications » : créer une application
   avec le rôle **Manager (Windows)**, puis « Add new key ». La clé ne s'affiche
   qu'une fois.
3. Dans les secrets GitHub Actions du dépôt : `STORE_TENANT_ID`,
   `STORE_CLIENT_ID` et `STORE_CLIENT_SECRET`.
4. Onglet Actions, « Envoi au Store », « Run workflow », en gardant l'essai
   coché : il dit ce qui serait envoyé, sans rien envoyer.
5. Si c'est bon, créer la variable GitHub Actions `STORE_AUTO` avec la valeur
   `oui`. La supprimer arrête les envois.

La clé expire au bout de deux ans au plus : il faut alors en créer une autre.
`python3 tools/store-essai.py` essaie l'envoi contre un faux Store.

## Ce qui diffère de la version installée par le site

- Le paquet contient l'application seule. L'hébergement d'un serveur se fait
  depuis la page « Ton serveur », comme d'habitude. Le serveur en ligne de commande
  (`zogmate-server.exe`) reste dans l'installeur du site.
- Pas de règle de pare-feu ajoutée à l'installation : Windows pose la question
  la première fois que vous hébergez.
- Les mises à jour passent par le Store, mais se lancent depuis Zogmate : il les
  télécharge en montrant l'avancement, prévient, puis Windows le ferme, le remplace
  et le rouvre. Si le moment n'est pas venu (partage, appel, serveur hébergé), elle
  s'installe quand on quitte Zogmate, sans le rouvrir. Après un échec, il retente le
  lendemain. Le téléchargement automatique dépend de Windows : il faut « Mises à jour
  des applications » activé dans le Store et une connexion non limitée, sinon un
  bouton « Mettre à jour » ouvre la demande d'accord de Windows. Le Store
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
- **jeu d'argent simulé : oui**. Le canal propose un poker (Texas hold'em, en tournoi ou en cashgame) et trois
  autres jeux, gratuits ou en misant des Sparks. Les Sparks se gagnent en utilisant l'application : ils ne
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
> No account, no seat limit, no ads. Zogmate is free for noncommercial use, and its source code is public (PolyForm Strict licence). Written in Rust.
>
> THE LOBBY
> Everyone sits around the fire as a 3D flame that moves its mouth and grows when they talk, so you see at a glance who is there. Eleven places, from the living room to the ocean floor, with light that follows the time of day.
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
> Start a game in your channel: Scribble, where one draws and the others guess, Who Blew It?, where a traitor hides among you, Werewolf, where the village hunts its wolves, or Texas hold'em poker. Every game is free, or can be played with Sparks at stake. Sparks are points you earn in the app: they can't be bought or turned into money.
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

> 66 NEW COSMETICS: six per family, all animated. Carousel, Aquarium, Northern lights, Peacock tail, Lava beard, Kitsune…
> LEGENDARY AND MYTHIC ITEMS: they all move all the time now, with real fire, lightning and gleams.
> MOUTHS: Fire breath, Rainbow waterfall and Bubblegum follow your voice, and the mouth stays visible on every beard.
> SERVER SETTINGS: if you administer a server, change its settings without entering it. You stay in your voice channel.
> ALL: one category shows every cosmetic in a row, with its filters.
> RECOVERY CODE: if you lose your PC and your phone, it gives you back your account, friends and preferences. Create it in Settings, "My devices". Whoever has this code has your account: never give it to anyone.
> OLD PCS: Zogmate gets lighter by itself when the computer can't keep up, and uses DirectX when the graphics card has no OpenGL.
> WEBCAM: you see yourself before sharing, and you can flip the picture horizontally.
> Sparks are earned in the app: they can't be bought or turned into money.

**Product features**

- Host your own voice server in one click
- A lobby where you see who is talking
- Opus 48 kHz voice with noise suppression
- Share a screen or a single application, with sound
- Watch several screen shares side by side
- Direct end-to-end encrypted calls between friends
- Chat with files, images, videos, color emoji and GIFs
- No account: pair your devices with a one-time code
- Four games to play in a channel: Scribble, Who Blew It?, Werewolf and poker
- Roles, permissions and moderation tools
- Friends can join from a web browser, even on a phone
- Free, public source code, no ads

**Keywords** (7 au plus) : voice chat, voip, gaming, screen sharing, self-hosted,
voice server, team chat

**Copyright and trademark info** : © 2026 TOMAZKI. PolyForm Strict 1.0.0 licence. The Zogmate name and logo are not covered by it.

## Fiche en français (fr-fr)

**Nom du produit** : Zogmate

**Description courte**

> Le chat vocal autour du feu. Héberge ton serveur en un clic, vois qui parle, regardez des streams ensemble. Gratuit, sans compte, sans publicité.

**Description**

> Zogmate retrouve l'esprit des serveurs vocaux d'autrefois avec le confort d'aujourd'hui. Une seule petite application fait à la fois client et serveur : héberge ton serveur en un clic, parle avec une voix limpide, partage ton écran et appelle tes amis directement.
>
> Sans compte, sans limite de places, sans publicité. Zogmate est gratuit pour un usage non commercial, et son code source est public (licence PolyForm Strict). Il est écrit en Rust.
>
> LE LOBBY
> Chacun est une flamme en 3D assise autour du feu, qui remue la bouche et grandit quand il parle : tu vois d'un coup d'œil qui est là. Onze lieux, du salon au fond de l'océan, avec la lumière de l'heure qu'il est.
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
> Lance une partie dans ton canal : Gribouille, où l'un dessine et les autres devinent, Qui a soufflé ?, où un traître se cache parmi vous, Loup-garou, où le village cherche ses loups, ou un poker Texas hold'em. Chaque jeu est gratuit, ou se joue en misant des Sparks. Les Sparks sont des points gagnés dans l'application : ils ne s'achètent pas et ne se changent pas en argent.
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

> 66 NOUVEAUX COSMÉTIQUES : six par famille, tous animés. Carrousel, Aquarium, Aurore boréale, Queue de paon, Barbe de lave, Kitsune…
> LÉGENDAIRES ET MYTHIQUES : tous bougent maintenant sans cesse, avec du vrai feu, des éclairs et des reflets.
> BOUCHES : Souffle de feu, Cascade arc-en-ciel et Chewing-gum suivent ta voix, et la bouche reste visible sur toutes les barbes.
> RÉGLAGES D'UN SERVEUR : si tu en administres un, règle-le sans y entrer. Tu restes dans ton vocal.
> TOUT : une catégorie montre tous les cosmétiques à la suite, avec ses filtres.
> CODE DE SECOURS : si tu perds ton PC et ton téléphone, il te rend ton compte, tes amis et tes préférences. Crée-le dans Réglages, « Mes appareils ». Qui a ce code a ton compte : ne le donne à personne.
> VIEUX PC : Zogmate s'allège tout seul quand l'ordinateur ne suit pas, et passe par DirectX quand la carte graphique n'a pas OpenGL.
> WEBCAM : tu te vois avant de partager, et tu peux inverser l'image horizontalement.
> Les Sparks se gagnent dans l'application : ils ne s'achètent pas et ne se changent pas en argent.

**Fonctionnalités**

- Héberge ton serveur vocal en un clic
- Un lobby où tu vois qui parle
- Voix Opus 48 kHz avec suppression de bruit
- Partage d'un écran ou d'une seule application, avec le son
- Plusieurs partages d'écran côte à côte
- Appels directs chiffrés de bout en bout entre amis
- Tchat avec fichiers, images, vidéos, émojis en couleur et GIF
- Sans compte : appaire tes appareils avec un code à usage unique
- Quatre jeux à lancer dans un canal : Gribouille, Qui a soufflé ?, Loup-garou et le poker
- Rôles, permissions et outils de modération
- Tes amis peuvent venir depuis un navigateur, même sur téléphone
- Gratuit, avec un code source public, sans publicité

**Mots-clés** : chat vocal, voip, jeux, partage d'écran, auto-hébergé, serveur
vocal, discussion d'équipe

## Captures d'écran

Le Store demande au moins une capture par langue, en PNG, de 1366 × 768 ou
plus. Celles du site (`docs/img/`, 1366 × 768) ont la bonne taille mais sont
en WebP : convertis-les en PNG, ou refais-les depuis l'application installée,
en français puis en anglais (Réglages, Apparence, Langue).
Suggestions : le lobby avec quelques personnes, un stream au centre, la page
« Ton serveur », un appel direct.

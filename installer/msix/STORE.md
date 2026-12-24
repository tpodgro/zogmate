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
  depuis l'onglet Héberger, comme d'habitude. Le serveur en ligne de commande
  (`zogmate-server.exe`) reste dans l'installeur du site.
- Pas de règle de pare-feu ajoutée à l'installation : Windows pose la question
  la première fois que vous hébergez.
- Les mises à jour passent par le Store.
- Les réglages et l'identité sont rangés dans l'espace de l'application
  Store : ils ne sont pas partagés avec une installation faite par le site.
  Pour passer de l'une à l'autre, utilisez Réglages, Mes appareils (code
  d'appairage ou fichier de compte).

## Propriétés

| Champ | Valeur |
|---|---|
| Category | Social |
| Website | https://tpodgro.github.io/zogmate/ |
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
- pas d'achats, pas de publicité, pas de partage de position.

## Justification de la capacité `runFullTrust`

> Zogmate is a classic Win32 desktop application (written in Rust, no UWP
> components) packaged with MSIX. It needs full trust to capture the screen or
> a window for screen sharing, to capture and play audio through WASAPI, to
> register a global push-to-talk key, and to listen on a UDP/TCP port when the
> user chooses to host a voice server on their own PC.

## Fiche en anglais (en-us)

**Product name** : Zogmate

**Short description**

> Voice chat that stays light and belongs to you: host your own server in one
> click, no account, no ads.

**Description**

> Zogmate brings back the spirit of classic voice chat servers with today's
> comfort. One small application is both the client and the server: host your
> own server in one click, talk with crystal-clear voice, share your screen
> and call your friends directly.
>
> No account, no seat limit, no ads, no telemetry. Zogmate is free and open
> source software (MIT / Apache 2.0), written in Rust.
>
> VOICE
> Opus at 48 kHz, noise suppression, voice detection or push-to-talk with a
> global key, volume per person.
>
> YOUR OWN SERVER
> The Host tab starts a server on your PC, opens the port on your router and
> shows a server name to give your friends, such as MyServer#K7QF2M9XTB. They
> never need your IP address. Friends can also join from a web browser.
>
> SCREEN SHARING
> Share a whole screen or a single application, with its sound. When several
> people share at once, watch them side by side in a split view you arrange.
>
> CHAT
> Per channel, server-wide or private. Paste images, drop files, play videos
> in place, animated GIFs, emoji.
>
> DIRECT CALLS
> Double-click a friend to call them without any server, machine to machine,
> end-to-end encrypted.
>
> YOUR ACCOUNT IS YOURS
> Your identity is a key stored on your computer. Pair your other devices with
> a one-time code to find the same tag, roles, friends and favourites there.
>
> ROLES AND MODERATION
> Rules to accept, custom roles and permissions, kick and ban, channels with
> passwords and seat limits.

**What's new in this version**

> MICROPHONE: hear yourself live and drag the threshold that opens your mic. The
> new hybrid activation ignores the keyboard. Echo cancellation added.
> TWITCH: add your channel to your profile. When you are live, friends watch your
> stream inside Zogmate, next to screen shares.
> WEBCAM: share it alone or with your screen, placed over it or separate so each
> viewer can move it. Virtual cameras (OBS, Logi Capture) work too.
> VOICES: everyone is now heard at the same volume, and a loud stream no longer
> turns the voices down. Notification sounds are quieter.
> SCREEN SHARING: choose one app's sound or the whole computer's, get told when
> no sound is picked up, and decide whether people watching from another channel
> hear your channel's voices.

**Product features**

- Host your own voice server in one click
- Opus 48 kHz voice with noise suppression
- Share a screen or a single application, with sound
- Watch several screen shares side by side
- Direct end-to-end encrypted calls between friends
- Chat with files, images, videos and GIFs
- No account: pair your devices with a one-time code
- Roles, permissions and moderation tools
- Friends can join from a web browser
- Free and open source, no ads, no telemetry

**Keywords** (7 au plus) : voice chat, voip, gaming, screen sharing, self-hosted,
open source, team chat

**Copyright and trademark info** : Free software, MIT / Apache 2.0 licences

## Fiche en français (fr-fr)

**Nom du produit** : Zogmate

**Description courte**

> Le chat vocal qui reste léger et qui vous appartient : hébergez votre
> serveur en un clic, sans compte ni publicité.

**Description**

> Zogmate retrouve l'esprit des serveurs vocaux d'autrefois avec le confort
> d'aujourd'hui. Une seule petite application fait à la fois client et
> serveur : hébergez votre serveur en un clic, parlez avec une voix limpide,
> partagez votre écran et appelez vos amis directement.
>
> Sans compte, sans limite de places, sans publicité, sans télémétrie. Zogmate
> est un logiciel libre (MIT / Apache 2.0), écrit en Rust.
>
> VOIX
> Opus 48 kHz, suppression de bruit, détection de la voix ou « appuyer pour
> parler » avec une touche globale, volume par personne.
>
> VOTRE SERVEUR
> L'onglet Héberger démarre un serveur sur votre PC, ouvre le port sur votre
> box et affiche un nom de serveur à donner à vos amis, du type
> MonServeur#K7QF2M9XTB. Ils n'ont jamais besoin de votre adresse IP. Ils
> peuvent aussi venir depuis un navigateur.
>
> PARTAGE D'ÉCRAN
> Partagez un écran entier ou une seule application, avec son audio. Quand
> plusieurs personnes partagent, regardez-les côte à côte dans un écran
> partagé que vous arrangez.
>
> TCHAT
> Par canal, global ou privé. Collez des images, déposez des fichiers, lisez
> les vidéos sur place, GIF animés, émojis.
>
> APPELS DIRECTS
> Double-cliquez sur un ami pour l'appeler sans serveur, d'une machine à
> l'autre, chiffré de bout en bout.
>
> VOTRE COMPTE VOUS APPARTIENT
> Votre identité est une clé rangée sur votre ordinateur. Appairez vos autres
> appareils avec un code à usage unique pour y retrouver votre tag, vos rôles,
> vos amis et vos favoris.
>
> RÔLES ET MODÉRATION
> Règlement à accepter, rôles et permissions sur mesure, expulsion et
> bannissement, canaux avec mot de passe et limite de places.

**Nouveautés de cette version**

> MICRO : entendez-vous en direct et glissez le seuil qui ouvre votre micro. La
> nouvelle activation hybride ignore le clavier. Annulation de l'écho ajoutée.
> TWITCH : ajoutez votre chaîne à votre profil. Quand vous êtes en direct, vos
> amis regardent votre stream dans Zogmate, à côté des partages d'écran.
> WEBCAM : partagez-la seule ou avec votre écran, posée dessus ou séparée pour que
> chacun la place où il veut. Les caméras virtuelles (OBS, Logi Capture) aussi.
> VOIX : tout le monde s'entend au même volume, et un stream bruyant ne fait plus
> baisser les voix. Les sons de notification sont plus discrets.
> PARTAGE D'ÉCRAN : choisissez le son d'une application ou de tout l'ordinateur,
> soyez prévenu si aucun son n'est capté, et décidez si ceux qui regardent d'un
> autre canal entendent les voix du vôtre.

**Fonctionnalités**

- Hébergez votre serveur vocal en un clic
- Voix Opus 48 kHz avec suppression de bruit
- Partage d'un écran ou d'une seule application, avec le son
- Plusieurs partages d'écran côte à côte
- Appels directs chiffrés de bout en bout entre amis
- Tchat avec fichiers, images, vidéos et GIF
- Sans compte : appairez vos appareils avec un code à usage unique
- Rôles, permissions et outils de modération
- Vos amis peuvent venir depuis un navigateur
- Libre et gratuit, sans publicité ni télémétrie

**Mots-clés** : chat vocal, voip, jeux, partage d'écran, auto-hébergé, logiciel
libre, discussion d'équipe

## Captures d'écran

Le Store demande au moins une capture par langue, en PNG, de 1366 × 768 ou
plus. Les captures du dossier `assets/screenshots/` et `docs/img/` (1180 × 720)
sont un peu trop petites : refaites-les en plein écran depuis l'application
installée, en français puis en anglais (Réglages, Apparence, Langue).
Suggestions : la fenêtre principale avec un salon vocal, l'onglet Héberger,
plusieurs partages d'écran côte à côte, un appel direct.

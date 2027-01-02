# Publier Zogmate sur Google Play

Application gratuite, identifiant `com.zogmate`. Le compte de développement est personnel : Google
demande un **test fermé avec 12 personnes inscrites pendant 14 jours de suite** avant d'ouvrir la
publication à tous ([règle](https://support.google.com/googleplay/android-developer/answer/14151465)).

## Marche à suivre

1. Play Console, « Créer une application » : Zogmate, français, application, gratuite.
2. « Contenu de l'application » : réponses plus bas.
3. « Fiche Play Store principale » : textes et images plus bas, puis la traduction anglaise.
4. « Tests fermés » : créer la piste, la liste des testeurs (adresses Google) et y déposer le paquet.
5. Envoyer le lien d'inscription aux testeurs. Compter 14 jours avec au moins 12 inscrits.
6. Demander l'accès à la production, puis publier.

Avant l'envoi, ces pages doivent être en ligne : <https://zogmate.com/conditions/>,
<https://zogmate.com/supprimer-mon-compte/> et `PRIVACY.md` sur la branche principale.

## Le paquet

Le travail `paquet` d'« App Android » joint l'artefact `play` : `app-play.aab`, complet mais signé
d'une clé d'essai. La vraie clé n'est ni dans le dépôt ni dans GitHub. Pour signer :

```sh
zip -d app-play.aab 'META-INF/*.SF' 'META-INF/*.RSA' 'META-INF/MANIFEST.MF'
jarsigner -keystore zogmate-android.jks -sigalg SHA256withRSA -digestalg SHA-256 app-play.aab ALIAS
```

Le numéro de version vient de celui de Zogmate (0.52.0 donne 520000). Google refuse deux fois le même :
chaque envoi demande une nouvelle version.

L'édition du Play Store (`BuildConfig.PLAY`) ne cherche pas de mise à jour elle-même et ne
demande pas à ignorer l'économie de batterie : ce sont des règles de Google.

Google signe ensuite l'application avec sa propre clé. Il faut donc ajouter l'empreinte affichée dans « Intégrité de
l'application » à `docs/.well-known/assetlinks.json`, sinon les liens d'invitation s'ouvrent dans le
navigateur. Un téléphone qui a un essai installé doit d'abord le désinstaller, après avoir créé
un code de secours ou appairé un autre appareil : sinon le compte est perdu.

## Images

```sh
cd android
ZOGMATE_FICHE=fr ./gradlew :app:testDebugUnitTest --rerun --tests '*ListingTest*'
ZOGMATE_FICHE=en ./gradlew :app:testDebugUnitTest --rerun --tests '*ListingTest*'
cd .. && node tools/play-fiche.js fiche
```

Donne l'icône (512 × 512), et pour chaque langue la bannière (1024 × 500), six captures de téléphone
(1080 × 1920) et quatre de tablette (1600 × 2560).

## Fiche en français (fr-FR)

**Nom** (30 au plus) : Zogmate : vocal entre amis

**Description courte** (80 au plus)

> Parle avec tes amis, vois qui est là, joue et regarde leurs écrans ensemble.

**Description complète**

> Zogmate, c'est le vocal de ta bande. Chacun est une flamme qui remue la bouche et grandit quand il parle : tu vois d'un coup d'œil qui est là et qui a la parole.
>
> Choisis un pseudo, et c'est parti. Aucune adresse e-mail ni numéro de téléphone à donner.
>
> LE VOCAL
> Entre dans un canal et parle. Haut-parleur, écouteur, casque ou Bluetooth : tu changes d'un toucher. Le bruit autour de toi est réduit, et chaque personne a son propre volume. Le vocal continue écran éteint ou dans une autre application.
>
> LES APPELS
> Ajoute un ami avec son code, puis appelle-le directement, sans passer par un serveur. L'appel est chiffré de bout en bout.
>
> ÉCRAN ET CAMÉRA
> Regarde ce que partagent tes amis, ou montre ton écran ou ta caméra.
>
> LE TCHAT
> Écris dans un canal, à tout le serveur ou en privé. Envoie des images, des vidéos et des fichiers, réagis avec un émoji, lance un sondage, cherche un GIF.
>
> LES JEUX
> Lance une partie sans quitter le vocal : Gribouille, où l'un dessine et les autres devinent, Qui a soufflé ?, où un traître se cache parmi vous, Loup-garou, ou un poker Texas hold'em entre amis.
>
> TA FLAMME
> Couleur, silhouette, chapeaux, lunettes, barbes, tatouages, ailes, objets à tenir : habille ta flamme, et les autres la voient ainsi. Certains objets se débloquent avec des Sparks, des points gagnés en utilisant Zogmate. Les Sparks ne s'achètent pas et ne se changent ni en argent ni en lot.
>
> TES SERVEURS
> Rejoins le serveur d'un ami avec son invitation. Chaque serveur appartient à la personne qui l'héberge, avec l'application Zogmate pour PC ou sur sa propre machine. Rôles, permissions, expulsion et bannissement se gèrent aussi depuis le téléphone.
>
> SUR TOUS TES APPAREILS
> Scanne un QR code pour retrouver ton compte, tes amis et tes serveurs sur ton PC et ton téléphone.
>
> TU GARDES LA MAIN
> Bloque ou signale quelqu'un en deux touchers. Supprime ton compte depuis l'application quand tu veux. Le code source est public.
>
> Le poker et les mises en Sparks ne proposent ni argent réel, ni occasion d'en gagner.

## Fiche en anglais (en-US)

**Nom** : Zogmate: voice with friends

**Description courte**

> Talk with your friends, see who's around, play and watch screens together.

**Description complète**

> Zogmate is your crew's voice chat. Everyone is a flame that moves its mouth and grows when they talk, so you see at a glance who is there and who is speaking.
>
> Pick a nickname and you're in. No email address or phone number to give.
>
> VOICE
> Join a channel and talk. Loudspeaker, earpiece, headset or Bluetooth: switch with one tap. Background noise is reduced, and each person has their own volume. Voice keeps going with the screen off or in another app.
>
> CALLS
> Add a friend with their code, then call them directly, without going through a server. Calls are end-to-end encrypted.
>
> SCREEN AND CAMERA
> Watch what your friends are sharing, or show your own screen or camera.
>
> CHAT
> Write in a channel, to the whole server or in private. Send pictures, videos and files, react with an emoji, start a poll, search for a GIF.
>
> GAMES
> Start a game without leaving voice: Scribble, where one draws and the others guess, Who Blew It?, where a traitor hides among you, Werewolf, or Texas hold'em poker between friends.
>
> YOUR FLAME
> Color, shape, hats, glasses, beards, tattoos, wings, things to hold: dress up your flame, and the others see it that way. Some items unlock with Sparks, points you earn by using Zogmate. Sparks can't be bought, and can't be turned into money or prizes.
>
> YOUR SERVERS
> Join a friend's server with their invite. Each server belongs to the person who hosts it, with the Zogmate app for PC or on their own machine. Roles, permissions, kicks and bans can be managed from your phone too.
>
> ON ALL YOUR DEVICES
> Scan a QR code to find your account, friends and servers on your PC and your phone.
>
> YOU STAY IN CONTROL
> Block or report someone in two taps. Delete your account from the app whenever you want. The source code is public.
>
> Poker and Sparks stakes involve no real money and no chance to win any.

**Catégorie** : Communication. **E-mail** : contact@zogmate.com. **Site** : <https://zogmate.com/>.
**Confidentialité** : <https://github.com/tpodgro/zogmate/blob/main/PRIVACY.md>.

## Contenu de l'application

- **Publicité** : non. **Actualités, santé, finance, gouvernement** : non.
- **Accès à l'application** : pas d'identifiant, mais il faut un serveur pour tout voir. Donner aux
  examinateurs l'invitation d'un serveur allumé pendant tout l'examen :

  > No sign-in. Open the app, accept the terms, type any nickname and tap "C'est parti" / "Let's go". Tap "Join a server" and paste this invite: (INVITATION). Join the voice channel to test the microphone, screen sharing and camera. Account deletion is at the bottom of the "You" tab.

- **Public visé** : proposition, 18 ans et plus, à cause du poker et des échanges libres. Les
  conditions d'utilisation acceptent dès 15 ans : à trancher avant l'envoi.
- **Identifiant publicitaire** : non.

### Classification (IARC)

Catégorie « Réseaux sociaux, communication ». Les utilisateurs communiquent et s'échangent des
contenus : **oui**. Signalement et blocage : **oui**. Position partagée : **non**. Achats : **non**.
Jeu d'argent simulé : **oui** (poker et mises en Sparks, sans achat ni gain réel). Jeu d'argent
réel : **non**.

### Sécurité des données

Chiffrement en transit : **oui**. Suppression possible : **oui**,
<https://zogmate.com/supprimer-mon-compte/>. Rien n'est vendu ni utilisé pour la publicité.

| Donnée | Collectée | Obligatoire | Pourquoi |
|---|---|---|---|
| Identifiants utilisateur (clé publique, pseudo) | oui | oui | fonctionnement, gestion du compte |
| Enregistrements vocaux ou sonores | oui, traités sans être gardés | non | fonctionnement (voix transmise) |
| Messages dans l'application | oui | non | fonctionnement |
| Photos et vidéos, fichiers | oui | non | fonctionnement (pièces jointes, caméra, écran, image d'un feedback) |
| Interactions avec l'application | oui | non | fonctionnement (Sparks, refusables) |
| Autres contenus (feedback, signalement) | oui | non | fonctionnement, sécurité |
| Recherches dans l'application | oui, traitées sans être gardées | non | recherche de GIF, transmise à GIPHY |

« Partagées » : la recherche de GIF avec GIPHY. Le reste va aux personnes et aux serveurs que
l'utilisateur choisit lui-même, ce que Google ne compte pas comme un partage.

### Services de premier plan

Chaque type demande un texte et une **courte vidéo** prise sur un vrai téléphone.

- **Microphone** : *Keeps the user's voice in the channel or call they joined while the screen is off or another app is open. Starts only when the user joins, shows a notification, and stops when they leave.*
- **Media playback** : *Plays the other participants' voices in the channel or call the user joined, in the background. Stops when they leave.*
- **Media projection** : *Shares the user's screen with the people in their channel, after the system consent dialog. Stops from the notification or the app.*
- **Camera** : *Keeps the camera the user turned on visible to their channel while they check another app. Stops when they turn it off.*
- **Special use** : *Optional, off by default. Zogmate has no central call server: calls go directly between two devices, and no push service knows about them. This service keeps the phone reachable so that a friend's call can ring when the app is closed. The user turns it on in the settings and can turn it off at any time.*

### Notification plein écran

Usage : **recevoir des appels**. *Incoming calls from friends ring and show an answer screen when the phone is locked.*

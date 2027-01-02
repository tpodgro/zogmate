<p align="center">
  <a href="https://zogmate.com/"><img src="assets/readme/banniere.jpg" width="100%" alt="Zogmate : ton serveur, ta bande, vos voix"></a>
</p>

<p align="center">
  <b>Chat vocal léger, gratuit et sans compte, écrit en Rust.</b><br>
  Ton PC devient le serveur, ta bande te rejoint, et chacun prend place autour du feu.
</p>

<p align="center">
  <a href="https://apps.microsoft.com/detail/9PPCV5705M6T"><b>Microsoft Store</b></a> ·
  <a href="https://github.com/tpodgro/zogmate/releases/latest/download/Zogmate-Setup.exe"><b>Installeur Windows</b></a> ·
  <a href="https://app.zogmate.com/"><b>Version web</b></a> ·
  <a href="https://zogmate.com/"><b>Site</b></a>
</p>

![Le lobby : la bande autour du feu, les canaux à gauche, le tchat à droite](assets/screenshots/lobby.webp)

## En bref

- **Ton serveur en un clic.** Il tourne dans l'application, sur ton PC ou sur un
  VPS Linux. Sans licence à acheter et sans limite de places.
- **Une invitation à coller.** Tes amis entrent avec un nom de serveur du type
  `TonServeur#K7QF2M9XTB`, jamais avec ton adresse IP.
- **Un lobby autour du feu.** Chaque canal vocal est un lieu en 3D, parmi dix, et
  chacun y est une flamme qui parle avec sa voix. Tu choisis sa couleur, ses
  yeux, sa bouche et sa tenue.
- **Une voix claire.** Opus 48 kHz, suppression du bruit, de l'écho et du
  clavier, même volume pour tout le monde.
- **Le partage d'écran.** Un jeu ou l'écran entier, avec le son, à plusieurs en
  même temps. Un clic ouvre les 90 dernières secondes : choisis le début et la fin
  de ton clip, puis envoie-le dans le tchat.
- **Les appels directs.** D'une machine à l'autre, sans serveur, chiffrés de bout
  en bout.
- **Rien à installer pour tes invités.** Ils peuvent venir depuis un navigateur,
  même au téléphone.
- **Toutes les fonctions sont incluses.** Seules certaines tenues de ta flamme se
  débloquent, avec des Sparks gagnés en utilisant l'app et en parrainant tes amis.
  C'est facultatif : tu peux les refuser dans les réglages.
- **Léger.** 45 Mo de mémoire vive pour l'application en vocal à quatre, et environ
  22 Mo pour un serveur Linux de six personnes, partage d'écran compris
  ([mesures](#légèreté)).

| Ton serveur | Partage d'écran | Depuis un navigateur |
|---|---|---|
| ![Ton serveur](assets/screenshots/serveur.webp) | ![Partage d'écran](assets/screenshots/partage-ecran.webp) | ![Version web](assets/screenshots/navigateur.webp) |
| **Des lieux à choisir** | **Une flamme à ton image** | **Des clips à garder** |
| ![La plage, l'après-midi](assets/screenshots/lieux.webp) | ![La garde-robe de ta flamme](assets/screenshots/garde-robe.webp) | ![Un clip du partage d'écran](assets/screenshots/clip.webp) |

**Aller à :** [Installer](#installer-windows) · [Toutes les fonctions](#toutes-les-fonctions) · [Héberger un serveur](#héberger-un-serveur) · [Rôles](#rôles) · [Sécurité](#sécurité) · [Compiler](#compiler) · [Limites connues](#état-et-limites-connues)

## Installer (Windows)

Le plus simple : **[Zogmate sur le Microsoft Store](https://apps.microsoft.com/detail/9PPCV5705M6T)**.
Cette version est signée par Microsoft, s'installe sans avertissement et se met
à jour toute seule.

Sinon, télécharge [`Zogmate-Setup.exe`](https://github.com/tpodgro/zogmate/releases/latest/download/Zogmate-Setup.exe) et lance-le. Il installe l'application dans ton dossier
utilisateur, sans droits d'administrateur, et crée les raccourcis. Si une
ancienne version se trouve dans « Program Files », Windows demande une dernière
fois ton accord pour la retirer.

Il faut Windows 10 ou 11, en 64 bits. Sur un vieux PC, Zogmate s'allège de
lui-même quand l'ordinateur ne suit pas : flammes à plat, puis moins d'images par
seconde, puis décor immobile. Si le pilote de la carte graphique n'a pas OpenGL,
il s'affiche par DirectX.

L'installeur n'est pas signé (un certificat coûte plusieurs centaines d'euros,
pour un logiciel gratuit) : Windows SmartScreen peut afficher
« Windows a protégé votre ordinateur ». Clique sur *Informations
complémentaires* puis *Exécuter quand même*.

## Toutes les fonctions

<details>
<summary><b>Le lobby et les flammes</b></summary>

- **Autour du feu** : chaque canal vocal est un lieu, parmi onze, éclairé selon
  l'heure de ton ordinateur. Les personnes du canal y sont assises en cercle, et
  la vue suit ta souris ou se fait glisser. L'heure et l'icône des réglages, en
  haut à droite, ouvrent les réglages de la scène : lumière, lieu et flammes.
  On peut aussi masquer la scène, seulement chez soi : le tchat prend alors tout
  le centre, les membres sa droite, et les partages d'écran comme les jeux
  s'ouvrent à la place du tchat. Un bouton en haut la fait revenir.
- **Une personne, une flamme** : chacun a sa silhouette et sa couleur, à choisir
  dans son profil, parmi vingt et une. La flamme est en 3D, éclairée par le
  feu (en 2D si tu préfères). Elle bouge et parle avec la voix, s'emballe quand on
  crie, et ses yeux disent si la personne écoute, a coupé son micro ou son son, ou
  est inactive.
- **Une garde-robe** : dans le profil, chacun habille sa flamme. Lunettes,
  chapeaux, barbes, parures, maquillage, tatouages, outils animés, yeux, bouche, mèches
  et matière, en six
  raretés, du commun au mythique. Des packs donnent une tenue entière pour moins
  cher. La barbe se teint de la couleur qu'on veut, gratuitement. Tout le monde voit la
  tenue, dans l'application comme dans le navigateur.
  Dans l'application, un cœur range un objet dans tes **favoris**, « Possédés » et « Non
  possédés » trient le reste, et **Mes tenues** garde des tenues complètes sous un nom.
- **Profils** : une flamme et un petit texte par personne. Un clic sur quelqu'un
  ouvre sa carte, avec son temps de connexion et d'inactivité. Un clic sur sa
  flamme la montre en grand : clique dessus ou glisse pour la faire tourner. Ton pseudo prend la couleur de ta flamme, et chaque rôle a son icône.
- **Apparence** : sombre, claire, ou comme Windows.
- **Visite guidée** : elle démarre quand tu crées ton premier serveur, et se
  propose à tes invités.
- **Français et anglais** : l'application et l'installeur prennent la langue du
  système, la page web celle du navigateur, modifiable dans les réglages.

</details>

<details>
<summary><b>La voix</b></summary>

- **Voix** : Opus 48 kHz à 64 kbit/s, suppression de bruit, détection de la voix ou
  « appuyer pour parler » (touche globale sous Windows), volume par personne
  gardé d'une connexion à l'autre, et volume général de toutes les voix.
- **Activation vocale hybride** : le micro s'ouvre quand on reconnaît une voix et
  qu'elle dépasse ton seuil, donc pas pour le clavier. « Volume seul » et
  « Automatique » restent au choix, et le début des mots n'est pas coupé.
- **Réglage du micro en direct** : tu t'entends comme les autres t'entendent, tu
  vois quand le micro s'ouvre et tu glisses le seuil toi-même, sans limite de
  temps. Zogmate propose un réglage si tu veux.
- **Traitement de la voix** : bruit de fond (force au choix), frappe au clavier,
  annulation de l'écho, et baisse des autres pendant que tu parles. Le réglage
  « Automatique » s'adapte à ton micro et à ta pièce ; « Naturel », « Pièce
  bruyante », graves, aigus et coupure des chocs sont là pour aller plus loin.
  La page web n'a ni la force, ni l'atténuation du clavier, ni ces trois
  réglages tout faits.
- **Tes réglages restent les tiens** : une mise à jour ne change ni tes volumes,
  ni ceux des autres, ni ton micro. Un fichier abîmé reprend sa dernière copie.
  Une quête réussie juste avant est payée au retour, et un autre appareil resté sur
  une version plus ancienne n'efface rien.
- **Même volume pour tout le monde** : ceux qui sont trop forts baissent, ceux
  qu'on entend mal remontent, peu à peu et sans suivre chaque mot. À couper dans
  Réglages, « Voix et micro ».
- **Chuchoter** : une à trois touches ensemble par personne, pour autant de personnes
  que tu veux (clic droit, « Touche pour chuchoter… », ou Réglages, « Raccourcis »).
  Tant que tu les tiens, seule cette personne t'entend, même dans un autre canal. Une
  autre touche répond à la dernière personne qui t'a chuchoté. Pendant ce temps, vos
  deux pseudos passent à l'orange. Un son annonce un chuchotement juste avant la voix,
  même en jeu ; il se coupe dans Réglages, « Sons et alertes ».
  Un autre son, ou une voix, prévient quand ton chuchotement ne peut pas arriver :
  la personne a coupé son son, ou son canal refuse les chuchotements.
  On peut aussi chuchoter à quelqu'un qui est dans un canal privé : rien ne dit s'il
  est là, sauf s'il répond.
- **Écoute ouverte** : un canal marqué « Écoute ouverte » s'écoute depuis un
  autre canal, sans le rejoindre ni y être entendu (pratique pendant un stream).
- **Économie de ressources** : dans Réglages, « Économie », trois interrupteurs au
  choix. Le réseau (voix à 24 kbit/s, partages plus légers, fichiers envoyés
  doucement), le processeur (moins d'animations) et la mémoire (décor moins
  détaillé). Tes autres réglages reviennent dès que tu les coupes. Sous Windows, ces
  économies peuvent aussi ne s'activer que pendant qu'un jeu est en plein écran, toutes
  ou seulement celles que tu choisis.
- **Reconnexion** : si le serveur redémarre ou si la connexion tombe,
  l'application revient toute seule dans le canal où tu étais.
- **Casque débranché** : rebranche-le ou rallume-le, le son et le micro
  reviennent tout seuls, sans relancer l'application.

</details>

<details>
<summary><b>L'écran, la webcam et Twitch</b></summary>

- **Partage d'écran** : en vidéo H.264, avec le son en stéréo. Choisis un écran ou
  une seule application, avec un aperçu de chacun. Le son suit ce choix : tout le
  son du PC pour un écran, celui de l'application ou de tout le PC pour une
  application (Windows). Tu es prévenu si aucun son n'est capté, ou si tu partages
  sans le son, qui s'ajoute alors d'un clic. Ceux qui
  regardent d'un autre canal entendent aussi les voix du tien, sauf si tu le
  coupes, et les personnes de ton canal en sont prévenues. Le crayon sur ton aperçu change d'écran ou de fenêtre sans couper le partage.
- **Zapper d'un stream à l'autre** : dès que deux personnes partagent, elles
  deviennent des chaînes numérotées en haut du lobby. Un clic change de stream, comme
  les touches Page suivante et Page précédente, et les chiffres en plein écran.
  Quand elles ne tiennent pas toutes, des flèches font défiler la rangée.
- **Multiplex** : 1, 2, 3 ou 4 streams à la fois, dans l'application comme dans le
  navigateur, aussi en plein écran. On entend celui qu'on choisit, ou tous.
  Ctrl + clic sur une chaîne l'ajoute à côté. Dans l'application : grille, colonnes,
  lignes ou un grand flux avec les autres en vignettes, et volume par flux.
- **Streams d'un autre canal** : un partage d'écran se regarde sans rejoindre son
  canal. Il s'affiche sur le grand écran du lobby, au centre, ou dans une fenêtre
  flottante. Le bouton « − » le réduit en une bulle qui garde l'image en direct,
  comme quand tu vas sur une autre page : un clic la rouvre.
  Celui qui partage peut changer de canal sans couper son partage.
- **Qui peut voir ton stream** : tout le serveur, ou seulement ton canal. Le choix se
  fait au départ, et se change en cours de partage. Dans un canal privé, verrouillé
  ou protégé, on part de « Mon canal ». Montré à tout le serveur depuis un canal
  privé, il affiche ton pseudo, jamais le canal ni ceux qui y sont, et ceux qui ne
  peuvent pas y entrer n'entendent que toi. Si tu passes ensuite dans un canal
  fermé, ou que le tien se ferme, il redevient réservé au canal.
- **Qui regarde** : passe la souris sur l'œil d'un stream, ou clique dessus, pour voir
  la liste de ceux qui le regardent. Un œil apparaît aussi à côté de leur nom, dans la
  liste des canaux et dans le lobby : en couleur, c'est ton stream qu'ils regardent.
- **Un stream sur un autre écran** : fais glisser la fenêtre du stream hors de
  l'application, ou clique sur « Ouvrir dans une fenêtre à part ». Elle devient
  une vraie fenêtre, avec son plein écran, et se rouvre au même endroit la fois
  suivante.
- **Ta voix reste dans ton stream** : micro coupé pendant un partage, le canal ne
  t'entend plus, mais ceux qui regardent ton stream dans ce canal, si. Un bandeau
  le rappelle, avec un bouton pour couper aussi ta voix pour eux.
- **Chuchotements en stream** : « Accepter les chuchotements », dans les options du
  partage, choisit si on peut te chuchoter pendant ce temps. Si tu refuses, celui
  qui essaie en est prévenu.
- **Halo en plein écran** : un contour lumineux rappelle que tu regardes l'écran
  de quelqu'un d'autre. Un bouton du stream l'éteint.
- **Zoomer dans un stream** : la molette agrandit là où pointe la souris, on glisse
  pour se déplacer, et un bouton revient à l'image entière. Sur téléphone, écarte
  deux doigts.
- **Clips** : pendant que tu regardes un stream, le bouton au clap ouvre ses 90
  dernières secondes. Tire les deux poignées de la frise pour choisir le début et
  la fin, donne un titre si tu veux, et la vidéo MP4 est prête : le son du partage
  et la voix de celui qui partage y sont, pas celles des autres. Tu la revois et tu
  l'envoies dans le tchat. L'application range les clips dans `Vidéos/Zogmate` ; le
  navigateur te propose de les télécharger. Compte 10 à 15 Mo pour 30 secondes
  de jeu, en 1080p au plus. Dans l'application, ces 90 secondes attendent dans des
  fichiers temporaires qui s'effacent seuls, pas en mémoire.
- **Webcam** : jointe à ton écran ou partagée seule. Superposée, elle se glisse
  où tu veux sur l'image, avant le partage ou pendant, depuis l'aperçu, ou se pose
  dans un coin. Séparée, chacun la place, l'agrandit ou la masque de son côté. Dans
  l'application, un aperçu la montre avant le partage, à toi seul, et « Son image »
  règle ses couleurs, son sens (comme dans un miroir), son cadrage et son arrière-plan,
  flouté ou remplacé par un des onze lieux de Zogmate, à l'heure de ton choix, animé
  ou non. Tout se calcule sur ton PC, et seulement si tu t'en sers. Dans l'application Windows (caméras virtuelles comprises : OBS, Logi
  Capture…) et dans le navigateur. Sur un téléphone, passe de la caméra selfie à
  celle du dos sans couper le partage.
- **Streams Twitch** : donne ta chaîne dans ton profil. Quand tu es en direct,
  « TWITCH » apparaît à côté de ton pseudo et un clic dessus ouvre ton stream dans
  le navigateur.

</details>

<details>
<summary><b>Le tchat</b></summary>

- **Où tu veux** : par canal avec historique, à tout le serveur (onglet Global), ou
  en messages privés. Un clic sur un canal ouvre sa discussion sans y entrer, un
  double clic y entre.
- **Fichiers** : glisse-les n'importe où dans la fenêtre. Les images s'affichent
  dans la conversation et **les vidéos s'y lisent directement** (MP4 en H.264, avec
  le son, pause et déplacement), en petit, en grand ou en plein écran, les sons
  aussi. Tout se télécharge d'un clic.
- **Coller** : une image, des fichiers ou un long texte (au-delà de 8 000
  caractères, envoyé comme document `message.txt`).
- **Émojis, GIF et réactions** : tous les émojis en couleur avec recherche, GIF
  animés avec recherche sur GIPHY et collection personnelle, réactions par émoji.
- **Modifier et supprimer** ses messages, et ceux des autres pour la modération.
- **Sondages et évènements** : le bouton « + » crée un sondage (2 à 10 réponses,
  choix multiple, durée ; un vote est définitif) ou un évènement (date, heure, lieu, « Je participe »). Le
  canal est prévenu quand l'évènement commence.
- **Jeux** : le bouton manette, en haut du canal, propose une partie. Qui la propose
  la gère. **Gribouille** : chacun dessine un mot à son tour, les autres le devinent
  (12 joueurs, mots en français ou en anglais, et les tiens). **Poker** (8 joueurs) :
  du Texas hold'em en tournoi, gratuit ou en misant des Sparks, où le dernier en jeu
  emporte tout, ou partage le pot avec les deux, trois ou quatre premiers, au choix de
  qui le propose ; il peut aussi permettre la recave jusqu'à un niveau de blindes,
  et jusque-là on peut aussi rejoindre la partie en cours.
  Ou en cashgame : un jeton vaut un Spark, les blindes ne montent pas, chacun arrive et
  repart quand il veut avec ses jetons. Les règles de la partie et l'historique des
  mains restent à portée de clic, et le gagnant montre sa main s'il le veut.
  On peut choisir son coup d'avance (se coucher, parole ou suivre, suivre toute mise,
  relance minimale) : il part quand vient son tour, sauf si une mise ou une carte l'a annulé.
  Le gérant choisit la **salle** avant de commencer : le salon, la plage, le toit, la
  station spatiale ou le coffre-fort (`tools/gen-salles.py`, avec Blender).
  **Qui a soufflé ?** : une nuit dans un refuge, un phare ou une gare (4 à 12 joueurs, le
  gérant choisit la carte). Chaque corvée est un mini-jeu ; il y en a vingt, plus un pour
  rallumer les lanternes. Les flammes font leurs
  corvées pour nourrir le grand feu, un Souffleur caché parmi elles les éteint, et on se
  réunit pour voter. On n'entend que ceux qui sont près de soi, sauf réglage contraire.
  Le nombre de corvées et le temps entre deux souffles s'adaptent au nombre de joueurs.
  Seul, on peut s'**entraîner avec des robots**, qui prennent les places libres : ces
  parties ne rapportent ni Sparks ni étoiles.
  **Loup-garou** (5 à 18 joueurs) : la nuit, les Loups-garous choisissent une victime ; le
  jour, le village débat et vote. Le gérant choisit les rôles : Voyante, Sorcière, Chasseur,
  Cupidon, Petite fille, et un maire dont la voix compte double. Le jeu mène la partie, sans
  meneur. La nuit, seuls les Loups-garous s'entendent entre eux. On s'y entraîne
  aussi avec des robots.
  On y joue aussi depuis un navigateur ; seuls les Sparks demandent l'application.
  Chaque jeu a son style (couleurs, titres, motif) et ses bruitages, décrits dans
  `assets/jeux/styles.json` et partagés par les deux clients. Ceux du refuge, avec ses
  ambiances, sont calculés d'avance par `tools/gen-sons.py` ; ses cartes et les objets de
  ses mini-jeux, par `tools/gen-refuge.py` et `tools/gen-corvees.py` (avec Blender). Seul
  les coupe le volume du jeu, dans son bandeau : ni le son coupé, qui ne fait taire que
  les voix (celles d'un stream qu'on regarde restent, à son volume), ni les réglages des
  notifications n'y changent rien.
  Pendant une partie, un joueur peut **réagir** d'un émoji, qui s'affiche au-dessus de sa
  flamme : une réaction toutes les deux secondes, parmi douze. Il peut aussi **lancer un
  objet** sur un autre joueur (peau de banane, tomate, seau d'eau, bombe, rose…), depuis le
  même bouton ou, au poker, d'un clic sur sa flamme : un objet toutes les trois secondes.
  Au **poker**, une mèche brûle autour de la table pendant tout ton tour, avec les secondes qui
  restent. Quand il n'en reste que dix, Zogmate passe au premier plan, sonne et tremble comme
  pour un poke ; tout se règle ou se coupe avec le bouton des options, en haut de la table.
  Une partie se met en **pause** : le gérant le décide seul, un autre joueur le propose et
  les joueurs présents votent (plus de la moitié des voix, en 30 secondes). La reprise
  marche pareil. Tout s'arrête pendant ce temps, et le jeu est caché.
- **Taguer quelqu'un** : tape `@` et choisis son pseudo. La personne est prévenue
  par un son et une notification, même si elle est dans un autre canal (sauf si ce
  canal lui est fermé).
- **Messages non lus** : un message arrivé pendant que tu regardais ailleurs reste
  surligné jusqu'à ce que tu l'aies vu, avec un point à côté du nom du canal.
- **Mise en forme** : `**gras**`, `*italique*`, `__souligné__`, `~~barré~~`,
  `` `code` ``, bloc entre deux « ``` », citation avec « > ». Le plus simple :
  sélectionne du texte, ou ouvre le menu « Aa » à côté des émojis, pour choisir un
  style ou la **couleur du texte et du fond**. Ou tape `/` (`/quote`, `/code`,
  `/gras`…), ou Ctrl+B, Ctrl+I et Ctrl+U.
- **Blocs de code** : colorés comme dans un éditeur, avec un bouton pour tout
  copier. Le langage est reconnu tout seul, et du code collé dans un message
  devient un bloc de code (« ```rust » reste possible pour l'imposer).
- **Copier et coller** : clic droit sur un message pour le copier, clic droit dans
  la zone de saisie pour coller un texte, une image ou des fichiers.
- **Images en grand** : un clic agrandit l'image dans l'application. Molette pour
  zoomer, clic droit pour l'enregistrer ou la copier.
- **Rechercher** : la loupe du tchat (ou Ctrl+F dans l'application) cherche dans
  Global et dans les canaux que tu peux lire, sans tenir compte des accents. Un
  clic mène au message. En remontant une discussion, les messages plus anciens
  arrivent tout seuls.
- **Messages privés sauvegardés, ou non** : rien n'est gardé, sauf si vous le
  choisissez tous les deux, pour 1 jour, 7 jours, 30 jours ou 1 an. Les messages
  restent sur vos appareils, jamais sur le serveur, et y sont chiffrés. Leurs
  images sont gardées aussi longtemps, en plus petit après 30 jours.
  Ton choix suit ton compte sur tes autres appareils synchronisés.
- **Messages éphémères** : choisis une durée (de quelques secondes à 30 jours), et
  le serveur efface le message et son fichier à l'heure dite.
- **Contenu sensible** : texte chiffré, image et vidéo floutées, jusqu'à ce qu'on
  clique sur l'œil.
- **Épingler et citer** : messages épinglés, liens vers un message affichés comme
  une citation cliquable.

</details>

<details>
<summary><b>Les canaux, les rôles et la modération</b></summary>

- **Canaux** : vocaux ou textuels, sous-canaux, mots de passe, limites de places,
  canaux temporaires. Survole un canal pour y entrer (flèche) ou le régler (« ⋯ »,
  ou clic droit), clic droit dans le vide pour en créer un, et un administrateur
  les réorganise en les faisant glisser.
- **Canaux repliés** : le chevron à gauche d'un canal cache ses sous-canaux et ceux
  qui y sont. Leur nombre reste affiché, et un point signale les nouveaux messages.
  « Tout replier » et « Tout déplier » sont dans son menu. Chacun a son
  rangement, gardé d'une connexion à l'autre.
- **Un serveur à ton image** : bannières avec lien pour le serveur ou un canal,
  description par canal, émojis dans les noms de canaux, les sujets et les
  pseudos. Le pseudo se change sans se reconnecter.
- **Règles par canal** : « Ne pas déranger » refuse les pokes et les chuchotements
  venus d'ailleurs, « Chuchotements » les coupe seuls,
  « Privé » ne laisse plus entrer que les rôles et les personnes choisis,
  « Messages interdits » réserve l'écriture à ceux qui gèrent les canaux, et
  « Voix interdite » coupe les micros (les chuchotements passent).
- **Administrateurs de canal** : une personne sans aucun rôle sur le serveur peut
  administrer un canal : son nom, qui y entre, qui en est exclu. Celui qui crée un
  canal temporaire en est l'administrateur.
- **Canal AFK** : en option, les personnes inactives y sont déplacées après le
  délai de ton choix (30 minutes par défaut).
- **Flammes endormies** : après 5 minutes sans parler, écrire ni toucher à son
  appareil, la flamme de quelqu'un s'endort sous des « Zzz ». Partager son écran
  ou regarder un stream garde éveillé.
- **Déconnexion des inactifs** : en option, les personnes inactives depuis le
  délai de ton choix sont déconnectées du serveur, jamais celles qui partagent
  leur écran ou regardent un stream.
- **Règles et modération** : règlement à accepter en entrant, rôles (membre,
  modérateur, administrateur), expulsion, bannissement temporaire ou définitif.
  L'administrateur règle tout depuis l'application : nom, accueil, règlement, mot
  de passe, **nom et couleur des rôles**, **30 droits par rôle**, que chaque canal
  peut changer chez lui, et des rôles supplémentaires créés en **dupliquant** un
  rôle existant.
- **Bots** : active le mode Développeur (**Réglages › Développeur**), puis crée un
  bot dans les réglages de ton serveur. C'est un petit programme à toi, qui reçoit
  ce qui se passe et peut écrire, réagir ou déplacer quelqu'un, avec les droits de
  son rôle. [Écrire son premier bot](bots/README.md).
- **Déplacer quelqu'un** : un modérateur le fait glisser sur un canal ; se glisser
  soi-même revient à changer de canal.
- **Agir sur plusieurs personnes** : Maj + clic les sélectionne au lieu d'ouvrir leur
  profil. Fais ensuite glisser le groupe sur un canal, ou passe par la barre sous les
  canaux ou un clic droit pour les déplacer, les rendre muettes, changer leur rôle, les
  expulser ou les bannir d'un seul coup. Échap annule la sélection.
- **Qui a fait quoi** : le tchat du canal dit qui a déplacé, expulsé, banni ou rendu
  muet quelqu'un. Celui qu'on déplace voit qui l'a fait, d'où il vient et où il est.

</details>

<details>
<summary><b>Les amis, les serveurs et les appareils</b></summary>

- **Héberger depuis l'application** : la page « Mon serveur » démarre le serveur sur ton
  PC, ouvre le port, affiche l'invitation à partager et qui est là. Il ne
  démarre que si tu le demandes. Tu peux en héberger plusieurs, chacun avec son
  port, ses salons et ses membres, et supprimer ceux qui ne servent plus.
- **Appels directs** : double-clique sur un ami pour l'appeler sans passer par un
  serveur, d'une machine à l'autre, chiffré de bout en bout. Tu peux inviter
  d'autres amis dans l'appel (voix, tchat, fichiers, écran).
- **Amis sans compte** : chaque ordinateur a un tag court. Sur un même serveur, on
  t'ajoute avec ton pseudo et ce tag : `TOMAZKI#EUW99`. Vois quand tes amis se
  connectent et sur quel serveur tu les as vus pour la dernière fois. Avec son **code ami**, du type
  `TOMAZKI#EUW99K7QF2`, tu ajoutes quelqu'un que tu n'as jamais croisé sur un
  serveur, puis tu l'appelles.
- **Badges** : 54 badges à gagner, pour ton ancienneté, tes premiers pas, le vocal, les
  quêtes, les jeux, tes feedbacks retenus, tes partages, tes parrainages et ta garde-robe.
  Ta carte montre ceux que tu as gagnés, six au plus : au-delà, tu choisis lesquels dans ton
  profil. Le survol d'un badge, ou un appui au téléphone, dit à quoi il correspond. Ils
  viennent de ton compte Sparks, signés par le registre. Les comptes ouverts avant le
  31 décembre 2026 à 13 h 54, heure de Paris, ont le badge **Flamme Alpha**.
- **Poke** : attire l'attention de quelqu'un (son, bannière, fenêtre qui tremble).
  Le petit mot peut être **lu à voix haute** chez lui, avec la voix que tu choisis.
  Sa flamme réagit avec l'**animation** que tu choisis (sursaut, salto, crêpe, fusée,
  coup de foudre…), et chacune s'entend avec son propre bruit : deux sont gratuites,
  les autres se débloquent avec des Sparks.
  Réglable par rôle, et chacun peut refuser les pokes ou la lecture. Pas de poke
  vers quelqu'un qui partage son écran.
- **Bloquer** : un clic droit sur quelqu'un bloque ses pokes, ses chuchotements, ou
  les deux. La liste est dans les réglages.
- **Regarder un autre serveur sans quitter le sien** : un clic sur son icône montre
  ses canaux et qui s'y trouve. Ta voix reste où elle est tant que tu n'entres pas
  dans un de ses canaux. Le serveur regardé doit être à jour.
- **Régler son serveur sans y entrer** : un clic droit sur son icône, puis « Réglages du
  serveur ». Tu restes où tu es, et personne ne te voit arriver là-bas. Le serveur doit
  être à jour.
- **Serveurs favoris** dans une barre latérale (un serveur rejoint y reste, jusqu'à
  ce que tu le retires), à ranger en **dossiers** : glisse un
  serveur sur un autre, puis clic droit pour renommer le dossier ou le défaire.
- **Sparks** : des points gagnés en parlant avec tes amis et en les parrainant, qui
  débloquent des objets pour ta flamme, ou que tu envoies à un ami depuis
  Réglages, Sparks. Un objet ou un pack s'**offre** aussi, que tu l'aies ou non : clique
  dessus dans Réglages, Mon profil, puis « Offrir ». C'est un achat de plus, avec tes
  Sparks ; ce que tu as déjà reste à toi. Chaque **saison** dure treize semaines : les défis du jour et de la
  semaine y donnent des étoiles, et douze paliers donnent des Sparks et des objets, dont
  deux qu'on ne trouve que là. Une fois le dernier passé, quinze étoiles de plus valent
  30 Sparks, jusqu'à la fin. C'est gratuit, et les récompenses arrivent toutes seules.
  La **vitrine du jour**, dans Réglages, Mon profil, montre six objets à −30 %, les mêmes
  pour tout le monde. Un objet qui te plaît se met dans ta **liste d'envies** (six au plus) :
  les personnes de ton serveur la voient sur ton profil et peuvent te l'offrir.
  L'**historique**, en haut de Réglages, Sparks, montre ce que tu as gagné, reçu, envoyé,
  dépensé et misé, jour par jour : les 200 derniers mouvements de chaque sorte.
  Un achat se **rembourse** au même endroit, au prix payé : pendant quatorze jours si tu ne
  l'as jamais porté, pendant une heure après l'achat sinon, et trois fois par mois au plus.
  Un pack se rend en entier, un cadeau ne se rend pas.
  « Annuler l'achat » fait la même chose sans quitter l'objet : dans l'atelier, et à côté
  d'une voix ou d'une animation de poke.
  On peut aussi miser des Sparks au poker : celui
  qui propose la partie fixe la mise, sans limite. Le registre garde les mises
  et paie le gagnant quand les autres joueurs ont confirmé, ou ne répondent plus depuis cinq
  minutes ; si la partie n'a pas lieu ou finit en désaccord, chacun est remboursé. Un tournoi
  avec mise ne se ferme pas en cours de route, et personne ne se sert de son rôle pour
  exclure, bannir ou déplacer celui contre qui il joue des Sparks. En
  cashgame, les comptes d'un coup valent quand les joueurs présents ont envoyé les
  mêmes ; en cas de désaccord, chacun repart avec ce qui était confirmé. Les autres jeux se
  jouent aussi avec une mise, de 100 Sparks au plus par joueur : les gagnants se partagent
  tout à parts égales, l'équipe entière au refuge et au Loup-garou, éliminés compris. Partir en
  cours de partie fait perdre sa mise ; si la partie est fermée avant la fin, elle est rendue. Ce que l'application envoie pour les compter
  est décrit dans [PRIVACY.md](PRIVACY.md). Les comptes sont tenus par un petit service à part, `zogmate-registre`
  (installation : `deploy/install-registre.sh`). Un panel web, `zogmate-admin`, crée les
  codes cadeaux, corrige un compte, lit les feedbacks et les emails reçus par `contact@zogmate.com`, classe qui en envoie
  d'utiles, et garde l'historique de ce que
  l'administrateur a fait (`deploy/install-admin.sh`). Il s'installe comme une app depuis le
  navigateur, avec sa propre icône.
- **Codes créateur** : un créateur partage son code, ou son lien `zogmate.com/?code=NOM`. Qui
  le tape au premier lancement (ou dans Réglages, Sparks, la première semaine) reçoit un
  objet tout de suite, puis 150 Sparks après trois jours de vocal ; le créateur en gagne alors
  150, pour 100 nouveaux par mois au plus. Le code s'ajoute à un parrainage. Il se crée, se
  ferme et se suit dans le panel, page « Créateurs » : visites, clics, inscrits du Store ou de
  l'installeur, restés, Sparks versés, mois par mois et en CSV. Des totaux seulement.
- **Feedback** (Réglages) : envoie une idée ou un problème au créateur de Zogmate et
  suis ce qu'il devient. Tu peux y joindre une capture d'écran, choisie, collée ou
  déposée. Retenu, il rapporte 50 Sparks ; traité, 100 de plus. Depuis
  l'application seulement, avec un compte Sparks.
- **La même identité sur tous tes appareils** : sans mot de passe à retenir, un QR code
  ou un code d'appairage à usage unique (ou un fichier protégé par mot de passe) transporte
  ton identité sur un autre appareil. Tu y retrouves ton tag, tes rôles, tes amis,
  tes favoris et tes préférences, qui restent ensuite synchronisés (voir « Mes
  appareils » plus bas).

</details>

<details>
<summary><b>En jeu et au quotidien</b></summary>

- **Overlay en jeu** : par-dessus tes jeux, qui est dans ton canal, qui parle, qui
  a coupé son micro ou son son. Il montre aussi qui te chuchote, même depuis un
  autre canal, et à qui tu chuchotes. Cinq styles, la place et la taille de ton
  choix, visible en jeu seulement ou tout le temps (Réglages, « Overlay »).
- **Qui parle, dans OBS** : une source « Navigateur » transparente montre à tes
  viewers qui est dans ton canal et qui parle, même si l'overlay est éteint chez
  toi. Les chuchotements n'y apparaissent pas. Le lien et le style sont dans
  Réglages, « Overlay », « Intégration dans OBS ».
- **Raccourcis clavier** (Réglages, « Raccourcis ») : couper le micro ou le son,
  partager l'écran, régler le volume, afficher ou réduire la fenêtre. Une à trois
  touches ensemble, boutons de souris compris, même en jeu sous Windows.
- **Près de l'horloge** (Windows) : la croix ne ferme pas Zogmate, elle le range à
  côté de l'horloge, et ta voix ou ton serveur restent en marche. Un clic sur
  l'icône le rouvre, un clic droit permet de chercher une mise à jour ou de quitter.
- **Sons discrets** : pas de son de notification quand tu as coupé le son, quand tu
  partages ton écran, ou quand une autre application est en plein écran (Windows).
  Les arrivées et les départs s'entendent quand même en jeu et pendant un partage,
  comme ce qui t'arrive à toi (micro bloqué, connexion perdue). Tout se règle dans
  Réglages, « Sons et alertes ».
- **Savoir qui vient et qui part** : un son, ou une voix, quand quelqu'un rejoint
  ou quitte ton canal.
- **Une voix, un son ou rien** : pour chaque notification (arrivées, messages, pokes,
  appels, jeux, micro, connexion), dans Réglages, « Sons et alertes ». Un bouton fait
  écouter chacune. Au départ, seules les plus importantes sont actives ; « Ne garder
  que l'important » y revient.
- **Six styles de sons** : Zogmate (au départ), Bruitages, Doux, Cristal, Arcade et
  Classique, chacun avec un son par notification. On en prend un pour tout, ou un
  différent pour chacune, comme les sonneries d'un téléphone. Ils sont calculés d'avance
  par `tools/gen-notifs.py`, sans aucun enregistrement, dans `assets/sons`.
- **Alertes à l'écran** : une bulle pour chaque évènement (message privé, mention,
  poke, demande d'ami, appel, nouvelle partie, ton tour de jouer). Un clic mène à ce
  qu'elle annonce, et on choisit lesquelles au même endroit (aussi : arrivées, partages
  d'écran, messages des canaux). Elles s'affichent sur le bureau, en bas à droite de
  l'écran, que Zogmate soit devant ou réduit (sous Linux : seulement réduit ou en
  arrière-plan). Les autres messages du coin mènent aussi à leur élément (gains et défis,
  fichier enregistré, amis, réglages), et un message écrit au-dessus d'une flamme du lobby
  s'ouvre dans le tchat. Pour en enlever une, fais-la glisser hors de l'écran ; ce que tu as manqué revient quand tu rouvres Zogmate.
- **Centre de notifications** : la cloche, en bas à gauche (sur téléphone : menu
  « Plus »), garde ce que les bulles ont annoncé. Grise au repos, elle flambe et se
  balance quand il y a du nouveau, avec le nombre de nouveautés. Un clic
  sur une ligne mène à ce qu'elle annonce. Ce qui s'adresse à toi y est même si tu as
  coupé sa bulle ; ce que tu lis, ce qui n'est plus vrai et les messages effacés s'en
  vont ou s'éteignent tout seuls. La croix d'une ligne l'enlève de la cloche sans rien
  ouvrir ; « Voir l'historique » mène à une page avec les nouvelles et celles déjà vues,
  cent au plus : les plus anciennes déjà vues s'effacent d'abord. Tout se vide quand tu
  fermes Zogmate.
- **Mises à jour automatiques** : au lancement, Zogmate installe la nouvelle
  version s'il y en a une, puis se relance (version installée sous Windows, réglage
  désactivable). Le téléchargement va à pleine vitesse ; sur une petite connexion, « Limiter la
  vitesse de téléchargement » protège le ping. S'il est déjà ouvert, il prévient, laisse quelques secondes pour
  repousser, puis se met à jour et se relance. La version du Microsoft Store
  fait pareil, par le Store. Si Windows refuse de le faire tout seul (mises à jour
  automatiques coupées dans le Store, connexion limitée), un bandeau propose
  « Mettre à jour », sans quitter Zogmate. « Rechercher une mise à jour » (clic droit
  sur l'icône, ou « Vérifier maintenant » dans les réglages) l'installe aussitôt et
  redémarre ; pendant un partage, un appel, une partie ou un envoi, ou si tu héberges
  un serveur, il attend que ce soit fini. Les nouveautés de chaque version se lisent
  juste en dessous, en français et en anglais (`installer/notes` et `installer/notes/en`).
- **Depuis un navigateur** : tes amis rejoignent le serveur sans rien installer, à
  l'adresse `https://adresse-du-serveur:9987`, avec la même interface. Sur
  téléphone, la voix passe d'abord, et une barre en bas garde sous le pouce le
  micro, le son, le haut-parleur, la discussion et toutes les autres fonctions.
- **Un seul numéro de port** (9987) : UDP pour l'application, TCP pour le
  navigateur.
- **Signaler un problème** (Réglages) : Zogmate prépare un rapport sur ton
  appareil. Rien n'est envoyé : tu le relis, puis tu le transmets toi-même.

</details>

## Héberger un serveur

### Sur ton PC Windows

1. Au premier lancement, choisis **Je crée mon serveur**. Plus tard, c'est
   l'icône **Mon serveur** (en bas de la barre de gauche), puis **Allumer mon
   serveur**. Tu y es administrateur d'office.
2. Clique sur **Copier l'invitation** et envoie-la à tes amis : ils la collent
   telle quelle dans Zogmate. Elle contient le nom du serveur (du type
   `TonServeur#K7QF2M9XTB`) ; l'adresse et le lien pour les navigateurs sont
   sous « Autres façons d'entrer ». Le port est ouvert automatiquement sur ta
   box.
3. **Aller dans le lobby** t'y ramène depuis cette page. **Personnaliser** ouvre
   les paramètres (rôles, permissions, règlement).

Le serveur tourne dans l'application, sans fenêtre de terminal, tant que
Zogmate reste ouvert. Il est ajouté à tes favoris : au prochain lancement,
cliquer dessus le redémarre et t'y connecte.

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
  offres fibre) : demande une « IP fixe » ou héberge sur un VPS.

### Noms de serveur

Plutôt que ton adresse IP, donne le **nom du serveur** : le nom que tu
as choisi, suivi d'un code de dix caractères (`TonServeur#K7QF2M9XTB`).
Seul le code compte ; il est tiré de l'identité du serveur, donc unique et
impossible à imiter. Il ne change pas quand ton adresse IP change.

Aucun serveur central n'intervient. Le serveur dépose son adresse courante,
**chiffrée avec une clé tirée du code**, dans un annuaire décentralisé (la
table de hachage distribuée « Mainline », un réseau public de millions de
machines). L'application de tes amis la retrouve avec le code, puis vérifie
que le serveur joint est bien celui que le code désigne.

Ce que cela protège, et ce que cela ne protège pas :

- ton adresse n'apparaît plus dans tes messages ni dans les captures
  d'écran, et quelqu'un qui n'a pas le code ne peut pas la retrouver ;
- une personne qui a le code et se connecte peut techniquement voir l'adresse
  de la machine qui l'héberge, comme pour tout serveur hébergé chez soi. Pour
  la cacher même à tes invités, héberge le serveur sur un VPS.

Sur un serveur en ligne de commande, le nom s'affiche au démarrage ; `announce
= false` dans la configuration désactive l'annonce.

### Alias court

Ton serveur peut avoir un nom court, sans code : tes amis tapent `zogma` et entrent.
Connecté comme administrateur, ouvre le menu du serveur, puis **Réglages du serveur**,
« Identité », « Alias ». Tu y vois aussi où il en est. Cela marche pour un VPS comme pour
un PC, et depuis le navigateur. Le serveur et l'application doivent être plus récents que
la 0.44.0, et le serveur garder `announce = true` (c'est le cas au départ).

Tu peux aussi l'écrire dans `zogmate-server.toml`, tout en haut : `alias = "zogma"`. Le
dernier des deux que tu changes l'emporte.

- **Réservé aussitôt, ouvert après une semaine** : le serveur doit être resté en ligne
  au moins 151 heures sur les 168 dernières, et avoir vu passer au moins trois personnes
  différentes en une semaine, toi compris. Une réservation qui n'aboutit pas en deux
  semaines peut être prise par un autre serveur. L'administrateur de Zogmate n'attend
  pas : l'alias qu'il choisit avec son compte Admin s'ouvre tout de suite, et il peut
  ouvrir celui d'un autre depuis le panel, « Serveurs offerts », ou avec
  `zogmate-registre alias ouvrir zogma`.
- **Un serveur actif le garde**, sur un VPS comme sur un PC. Sans trois personnes
  différentes par semaine, ses administrateurs sont prévenus dans l'application au bout
  de 7 jours, l'alias est suspendu à 14 jours, puis libéré à 30 jours. Suspendu, il
  revient dès que le serveur est de nouveau actif. Un serveur éteint ne peut prévenir
  personne, mais les mêmes délais courent.
- **Un alias par serveur**, de 3 à 24 lettres sans accent, chiffres ou tirets. Certains
  noms sont refusés.
- **Si l'alias passe à un autre serveur**, l'application prévient ceux qui étaient déjà
  entrés avec lui, et ne les fait pas entrer sans leur accord. La version web ne le
  vérifie pas.

C'est le registre de Zogmate qui attribue les alias. S'il est en panne, le nom complet
`TonServeur#K7QF2M9XTB` marche toujours.

### Alias : un nom de domaine, sans port

Si tu as un nom de domaine, tes amis peuvent entrer avec lui seul : `exemple.fr` au
lieu de `vocal.exemple.fr:9988`. Il leur faut une version plus récente que la 0.44.0.
Le même guide est sur [zogmate.com/alias](https://zogmate.com/alias/).

1. Ta machine doit avoir un nom. Sinon, ajoute un enregistrement **A**, par exemple
   `vocal`, avec l'adresse IP de ton serveur.
2. Là où tu gères ton domaine, ouvre la « zone DNS » et ajoute un enregistrement **SRV** :

   | Champ | Valeur |
   |---|---|
   | Type | `SRV` |
   | Nom, source ou sous-domaine | `_zogmate._udp` |
   | Priorité, poids | `0`, `0` |
   | Port | celui de ton serveur (`9987` au départ, `9988` dans l'exemple) |
   | Cible | `vocal.exemple.fr` (le nom qui mène à ta machine, jamais une adresse IP) |
   | TTL | laisse la valeur proposée |

3. Vérifie, dans un terminal Windows ou Linux. Ton port et ta cible doivent s'afficher :

   ```sh
   nslookup -type=SRV _zogmate._udp.exemple.fr
   ```

   Un changement prend souvent quelques minutes, parfois quelques heures.
4. Tape `exemple.fr` dans « Invitation ou adresse ».

Si le formulaire est différent :

- **Le protocole a son propre champ** (Infomaniak) : mets seulement `_zogmate` en source
  et choisis **UDP**, pas TCP. Le nom affiché doit donner `_zogmate._udp.exemple.fr`.
- **Pour un sous-domaine** comme `potes.exemple.fr`, ce formulaire d'Infomaniak ne suffit
  pas. Ouvre « Zone DNS », « Vue avancée », et ajoute une ligne, points finaux compris :
  `_zogmate._udp.potes.exemple.fr. 3600 IN SRV 0 0 9988 vocal.exemple.fr.`
- **Le domaine apparaît deux fois dans la cible** : termine-la par un point,
  `vocal.exemple.fr.`
- **Cloudflare** : mets l'enregistrement A de la cible en « DNS only ». Son proxy ne
  laisse pas passer la voix.

Ton site web sur `exemple.fr` n'est pas touché, et l'ancienne adresse marche toujours.
« Inviter des amis » donne ce nom court (ou l'alias, s'il est ouvert), même à ceux qui
sont entrés avec l'adresse complète.
La version web comprend aussi l'alias. Les amis restés sur une version plus ancienne de
l'application gardent l'adresse complète. Si l'alias mène un jour à un autre serveur,
l'application le signale à ceux qui connaissaient le premier, et ne les fait pas entrer
sans leur accord. La version web, elle, ne le vérifie pas.

### Appels directs

Chaque application tient un petit salon privé qui n'accepte que tes amis.
Double-clique sur un ami (ou clic droit, **Appeler**) : son application
sonne, il répond, et te voilà dans un appel avec voix, tchat, fichiers et
partage d'écran. Pendant l'appel, appeler un autre ami l'invite à te
rejoindre. La conversation va directement de ta machine à la sienne.

Tu entends une tonalité tant que ça sonne chez lui. Si tu étais sur un serveur,
tu y restes : les autres te voient dans ton canal, micro et son coupés, et tu
le retrouves en raccrochant ou quand ton ami s'en va. Un message privé, un tag
ou un poke t'est signalé pendant l'appel. Un partage d'écran, lui, s'arrête ;
une connexion au serveur coupée pendant l'appel se rétablit à la fin.

Les box et le pare-feu de Windows bloquent d'habitude ce qui vient de
l'extérieur. Zogmate s'en occupe seul : il ouvre le port si la box l'accepte,
utilise l'IPv6 s'il y en a, et sinon **perce** un passage. L'application qui
appelle laisse un mot chiffré à l'autre dans l'annuaire, et les deux s'envoient
des paquets au même moment : chaque box croit recevoir une réponse et laisse
passer. Les applications de deux amis en ligne gardent ce passage ouvert à
l'avance, donc l'appel sonne aussitôt. Juste après le démarrage, le temps de
l'ouvrir, il peut encore mettre jusqu'à 45 secondes.

Il n'y a jamais qu'un appel entre deux amis. Si vous vous appelez en même
temps, vous arrivez dans le même ; raccrocher avant la réponse arrête la
sonnerie chez l'autre, et refuser le dit à celui qui appelle. Les deux applications doivent être à jour.

Pas besoin de s'être déjà croisés sur un serveur. Copie ton **code ami** (en
bas de ta liste d'amis), envoie-le ; l'autre le colle dans « Ajouter », tu
acceptes, et vous pouvez vous appeler. Le code est ton tag, suivi de cinq
caractères : `TOMAZKI#EUW99K7QF2`. La demande passe par l'annuaire
décentralisé, chiffrée et signée, sans connexion directe : elle arrive même si
une box bloque. Vous n'avez pas besoin d'être là au même moment, à deux heures
près ; au-delà, elle attend que l'application de l'autre soit ouverte. Les deux
applications doivent être à jour. Les appels directs se désactivent dans les
réglages, et les demandes à distance avec eux.

### Mes appareils

Ton identité, c'est une clé rangée sur ton appareil : c'est elle
que les serveurs reconnaissent pour te rendre ton tag et tes rôles. Pour
l'avoir sur un deuxième appareil, ouvre Réglages, « Mes appareils » :

- sur l'appareil déjà configuré, crée un **code d'appairage** (valable dix
  minutes, utilisable une fois) ;
- sur un téléphone, scanne le **QR code** affiché avec l'appareil photo : une page
  de zogmate.com propose d'ouvrir l'application. Le code reste dans le téléphone, il n'est
  pas envoyé au site ;
- sur un autre ordinateur, ou sans appareil photo, tape le code. Zogmate redémarre
  avec ton identité.

Si ton compte est sur ton téléphone et pas sur ton PC, fais l'inverse. Au premier
lancement sur le PC, choisis « J'ai déjà Zogmate » (ou, plus tard, Réglages, « Mes
appareils ») : un **QR code** s'affiche. Sur le téléphone, ouvre Toi, « Mes
appareils », « Connecter un PC », scanne-le et donne ton accord. Ce QR code ne
contient que la clé publique du PC, valable cinq minutes : le photographier ne
donne pas accès au compte. Mais qui te ferait scanner le sien recevrait ton
compte, alors n'accepte que pour un ordinateur à toi, devant toi.

Le compte voyage chiffré par l'annuaire décentralisé : seul celui qui a le
code peut le lire, et il est retiré dès qu'il a servi. Sans accès à
l'annuaire, exporte un **fichier de compte** protégé par un mot de passe et
importe-le sur l'autre appareil.

Pour retrouver ton compte même si tu perds tous tes appareils, crée un **code de
secours** au même endroit, et garde-le ailleurs que sur ton PC : en photo, en image ou
sur papier. Au premier lancement sur un nouveau PC, choisis « J'ai déjà Zogmate », puis
tape ce code ou ouvre son image. Ton tag, tes rôles, tes amis, tes favoris et tes Sparks
reviennent ; pas les messages privés gardés sur l'ancien PC, ni les serveurs qu'il
hébergeait. Le registre de Zogmate garde la copie du compte, chiffrée avec ce code qu'il
ne reçoit jamais. Perdu avec tes appareils, le code ne peut être rendu par personne, et
qui le trouve a ton compte : tu peux le changer ou le supprimer à tout moment.

Tant que ton compte n'est pas sauvegardé, par ce code ou par un fichier, Zogmate te le
rappelle une fois par semaine, et le faire rapporte 30 Sparks.

Avant de désinstaller, pense à cette sauvegarde. Le désinstalleur propose le fichier, et garde
ton compte sur le PC sauf si tu demandes de l'effacer. Avec la version du
Microsoft Store, Windows efface le compte sans rien demander : sauvegarde-le avant.

Les appareils appairés gardent ensuite en commun le pseudo, les favoris, les
amis, le thème et les préférences (chiffrés avec la clé du compte). Restent
propres à chaque appareil : micro et haut-parleurs, touche pour parler,
volume, langue. Un appareil éteint se met à jour à son prochain lancement si
un autre a été allumé dans les deux heures qui précèdent.

### Rejoindre depuis un navigateur

Le serveur intègre une page web : `https://adresse:9987`. Elle fonctionne avec
Chrome, Edge et Firefox récents (le micro passe par WebCodecs).

La page s'adapte aux téléphones, debout ou couchés : un appui sur un canal le
rejoint, la bulle à côté de son nom ouvre sa discussion, un appui sur une
personne ouvre sa carte, un appui long ouvre les options, et un grand bouton
« Maintenir pour parler » remplace la touche du clavier. Le bouton
« Haut-parleur » passe du haut-parleur à l'écouteur ou au casque quand le
navigateur le permet (Chrome sur Android, Safari depuis iOS 26). Le bouton
« retour » du téléphone revient à l'accueil sans couper la conversation.
L'écran reste allumé pendant la connexion. Un téléphone qui met le navigateur
en arrière-plan coupe le micro de la page : c'est une limite des navigateurs
mobiles, la page se reconnecte au retour.

Le bouton « écran » de la barre du bas **partage un écran, une fenêtre ou un
onglet** depuis un ordinateur. Sur téléphone, seul Safari le permet, à partir
d'iOS 27 (menu « Plus ») ; aucun navigateur Android ne le propose. Un clic droit règle la taille et la fluidité. Le son part aussi quand le
navigateur le propose ; pour un écran entier, il faut une version récente de
Chrome ou Edge, capable d'en retirer les voix de Zogmate.

La page **vérifie que le vocal marche**. Si le micro est refusé, coupé, absent ou
déjà pris, elle dit pourquoi et le redemande. Après un refus, Chrome et Edge
(version 152 ou plus récente) reposent la question d'un clic ; ailleurs, la page
montre où redonner l'autorisation, puis le micro repart tout seul. Le micro à
utiliser se choisit dans Réglages, « Voix et micro ».

Sans nom de domaine, le serveur utilise un certificat auto-signé : le
navigateur affiche un avertissement à la première visite (*Paramètres avancés*
puis *Continuer*). Un serveur installé sur le VPS du projet envoie ensuite ses
visiteurs sur `app.zogmate.com`, sauf un navigateur qui y est déjà venu ;
`https://adresse:9987/?direct` l'évite. Les autres serveurs ne le font pas.
Pour supprimer l'avertissement, donne un vrai certificat au serveur :

```toml
web_cert = "/etc/letsencrypt/live/mon-serveur.fr/fullchain.pem"
web_key  = "/etc/letsencrypt/live/mon-serveur.fr/privkey.pem"
```

`web = false` désactive complètement le client web.

### Depuis un téléphone Android

L'application Android est native (Kotlin et Jetpack Compose, avec le cœur Rust de
l'application Windows) et marche à partir d'Android 7. Le vocal continue écran
éteint, un casque Bluetooth se choisit d'un doigt, et on y retrouve le lobby, les
jeux, les partages d'écran, les appels entre amis et les Sparks. Ton compte se
partage avec ton PC par « Mes appareils ».

Certains téléphones, Xiaomi et Redmi surtout, coupent les applications en
arrière-plan : la page « Application » de l'onglet Toi dit quoi autoriser.

Pour la compiler, il faut le SDK et le NDK d'Android, puis :

```sh
android/coeur.sh arm64-v8a          # le cœur, en Rust
cd android && ./gradlew :app:assembleDebug
```

### Sur un VPS Linux

```sh
tar xzf zogmate-server-linux-x86_64.tar.gz
cd zogmate-server-*/
sudo ./deploy/install.sh
```

Le script installe un binaire statique (aucune dépendance), crée un service
systemd durci qui démarre avec la machine, ouvre le port dans `ufw` ou
`firewalld`, puis affiche l'adresse et la clé administrateur.
Pense à autoriser le **port 9987 en UDP et en TCP** dans le pare-feu de ton
hébergeur (TCP sert au client web).

```sh
sudo journalctl -u zogmate | grep CLÉ     # retrouver la clé administrateur
sudoedit /var/lib/zogmate/zogmate-server.toml && sudo systemctl restart zogmate
```

### Site et client web sur un VPS

`zogmate-web` sert le site de présentation et un client web public : tes
visiteurs ouvrent `https://ton.domaine/app/`, tapent un nom de serveur
(`TonServeur#K7QF2M9XTB`) ou une adresse, et discutent sans rien installer et
sans avertissement de certificat. Un lien `https://ton.domaine/app/?s=NOM`
ouvre directement un serveur.

```sh
tar xzf zogmate-web-linux-x86_64.tar.gz && cd zogmate-web-*/
sudo ./install-web.sh ton.domaine
```

Le script installe un service systemd qui écoute en local, et s'occupe du
certificat HTTPS avec Caddy si les ports 80 et 443 sont libres ; sinon il
affiche le bloc à ajouter à ton nginx ou à ton Caddy.

Le site et le client web peuvent avoir chacun leur nom, et une ancienne adresse
renvoyer vers eux :

```sh
sudo ./install-web.sh ton.domaine --app app.ton.domaine --ancien ancien.domaine
```

Le client web est alors à la racine de `https://app.ton.domaine/`. Les anciens
liens d'invitation restent valables, et le navigateur de chacun y récupère son
identité, ses amis et ses réglages au premier passage ; il redemande seulement
l'accès au micro. L'ancienne adresse n'est redirigée qu'une fois les nouvelles
en HTTPS. Le script retient les noms : pour une mise à jour,
`sudo ./install-web.sh` suffit.

À savoir :

- la passerelle retrouve le serveur dans l'annuaire et, pour un nom de
  serveur, vérifie que c'est bien lui (le code du nom est l'empreinte de son
  certificat). Une adresse IP seule ne permet pas cette vérification ;
- ce qu'elle relaie (voix, messages, fichiers, écrans) passe par ton VPS,
  qui le voit en clair et en paie le débit. L'application installée, elle, se
  connecte toujours directement au serveur ;
- elle refuse les adresses privées ou locales, pour ne pas servir de porte
  d'entrée vers le réseau du VPS ;
- elle annonce au serveur l'adresse réelle de chaque visiteur. Un serveur
  installé sur la même machine s'y fie d'office, et tous les serveurs
  connaissent déjà celle du projet (`app.zogmate.com`, avant
  `zogmate.zogma.club`). Pour une autre,
  déclare-la dans la configuration du serveur :
  `trusted_gateways = ["ton.domaine"]`. Sinon, la limite
  de connexions par adresse compte ensemble tous les visiteurs de cette
  passerelle, et un bannissement repose sur une adresse non vérifiée ;
- derrière un nginx déjà en place, il faut la ligne
  `proxy_set_header X-Forwarded-For $remote_addr;` (elle est dans le bloc
  affiché par le script). Caddy le fait tout seul.

### Afficher ton serveur sur un site

Le serveur peut montrer ses canaux et qui est connecté sur n'importe quelle page
web. C'est éteint par défaut. Pour l'activer, mets dans `zogmate-server.toml`, puis
redémarre le serveur :

```toml
[api]
public = true
```

La section existe déjà si le fichier a été créé par une version récente : change
alors `false` en `true`. Colle ensuite ceci dans ta page, là où la liste doit
apparaître, avec le nom de ton serveur :

```html
<script async src="https://app.zogmate.com/widget.js"
        data-server="TonServeur#K7QF2M9XTB"></script>
```

L'affichage se met à jour tout seul, prend la police et la couleur du texte de ta
page, et propose de rejoindre le serveur. Il fonctionne aussi pour un serveur sans
certificat reconnu, puisque la passerelle lit l'activité à sa place. Options :
`data-target="#zone"` (où l'afficher), `data-lang="en"`, `data-closed` (canaux vides
repliés), `data-refresh="30"` (secondes). Couleurs, dans ton CSS :
`zogmate-server { --zogmate-accent: #8b5cf6; --zogmate-line: #ffffff22; }`.

**Ce qui devient public** : le nom du serveur, ses canaux et leur sujet, et pour chaque
personne son pseudo, son rôle, sa couleur, son temps de connexion, et si elle a coupé
son micro ou son son, partage son écran ou est inactive. C'est visible même si le
serveur a un mot de passe : préviens tes membres. Les canaux privés, ceux qui s'y
trouvent, les messages, les identités et les adresses IP n'y sont jamais.

**Pour tes propres programmes**, la même chose en JSON, en lecture seule, depuis
n'importe quel site ou script :

```
https://app.zogmate.com/gw/TonServeur%23K7QF2M9XTB/api/v1/server
https://adresse-du-serveur:9987/api/v1/server
```

```json
{
  "name": "TonServeur", "online": 1, "max_members": null, "password": false, "version": "…",
  "channels": [{
    "id": 1, "parent": null, "name": "Accueil", "topic": "", "text_only": false,
    "password": false, "locked": false, "max_members": null,
    "members": [{
      "id": 7, "name": "Alice", "channel": 1, "role": { "name": "Membre", "color": "#8d8f99" },
      "color": "#ff502b", "muted": false, "deafened": false, "sharing": false,
      "bot": false, "away": false, "connected_seconds": 3600
    }],
    "channels": []
  }]
}
```

`channels` contient les sous-canaux, dans l'ordre d'affichage. `online` ne compte pas les
bots, qui apparaissent quand même dans `members`. La réponse est gardée
cinq secondes : inutile de demander plus souvent. En cas d'erreur, `error` vaut
`api_disabled` (non activée) ou `unreachable` (serveur éteint). Les champs de
`/api/v1` ne changeront pas de nom ; d'autres pourront s'ajouter.

### Avec Docker

```sh
docker compose up -d && docker compose logs
```

### Configuration

Le serveur crée `zogmate-server.toml` au premier lancement ; rien n'est
obligatoire. Voir [`zogmate-server.example.toml`](zogmate-server.example.toml)
pour toutes les options : nom, règlement, mot de passe, canaux, permissions des
membres, limites. **Par défaut il n'y a aucune limite** de places, et un fichier
peut peser 100 Mo ; les deux se règlent.

Tu prêtes un serveur à quelqu'un ? La section `[limits]` fixe des **plafonds qu'aucun
administrateur ne dépasse** : personnes connectées, taille et place des fichiers, débit
des streams. Au débit maximum, un spectateur de plus est refusé avec un message clair, et
la voix passe toujours.

Pour en prêter plusieurs sur un VPS, après `install.sh` :

```sh
sudo ./deploy/offrir.sh installer
sudo zogmate-offrir creer les-potes "Les potes" --places 20
sudo zogmate-offrir liste
```

Chaque groupe a son serveur, avec son port, ses plafonds et un compte système à lui : il
ne voit ni les autres, ni le reste de la machine. La commande affiche le nom et la clé à
lui envoyer. `places` change le nombre de places, et `couper`, `relancer`, `exporter`, `supprimer` et `recuperer` font le reste ; un serveur
supprimé reste récupérable 30 jours. Le panel `zogmate-admin` fait la même chose depuis sa
page « Serveurs offerts », quand il est installé sur la même machine que le serveur.

On peut aussi te demander un serveur depuis l'application, dans « Ton serveur ». Le
panel règle le nombre de places offertes, et montre les demandes à accepter ou à refuser.
À zéro, ou quand tout est pris, l'application n'en parle pas. La personne acceptée entre
d'un clic et devient administratrice, sans recopier la clé.

**Mettre à jour sans donner root.** `deploy/acces/` sert au VPS officiel, où un compte
d'administration, `claude`, ne peut lancer avec sudo que des commandes de Zogmate :

```sh
sudo sh deploy/acces/installer.sh 0.47.1    # la version déjà installée
sudo acces-claude limiter                   # s'annule en 15 minutes sans « confirmer »
sudo zogmate-maj 0.48.0                     # programmes et site, permis au compte limité
sudo zogmate-maj-complet 0.48.0             # si la version change aussi ses services
sudo acces-claude ouvrir 2h                 # root complet, refermé tout seul
```

Le serveur garde 2 000 messages par canal (`history_size`). Un message supprimé
l'est pour de bon, avec son fichier.

Il fait aussi **une sauvegarde par jour** de son identité, des rôles, des
bannissements, des canaux et de l'historique, dans `zogmate-data/backups`, et garde
les sept dernières (`backups`). La clé privée du serveur est à part, dans
`backups/cles` : ne donne ce dossier à personne. Le dossier d'un jour n'a pas cette
clé, mais il contient les messages et les mots de passe des canaux. Pour en remettre une en place, arrête le serveur et
lance `zogmate-server --restore` (la dernière) ou `--restore 2026-12-24`.

Ces sauvegardes sont sur le même disque et ne contiennent pas les fichiers
envoyés : copie de temps en temps le dossier `zogmate-data` ailleurs.

## Rôles

Tout se règle dans **☰ → Paramètres du serveur**. La page « Droits des rôles »
donne à chaque rôle 30 droits séparés : entrer dans les canaux, parler, écrire,
envoyer des liens, des fichiers ou des messages privés, réagir, partager ou
regarder un écran, poker, changer de pseudo, déplacer, expulser, rendre muet,
épingler, donner des rôles, régler le serveur… L'administrateur les a tous.

**Droits d'un canal** : clic droit sur le canal, « Régler le canal… ».

- « Qui peut entrer » : ouvert à tous, ou privé. Un canal privé ne laisse entrer
  que les rôles et les personnes choisis. « Verrouillé », dans le menu du canal,
  le ferme à tous d'un clic, modérateurs compris. Un modérateur qui n'est pas choisi
  n'entre pas et ne peut pas changer ce réglage.
- « Invisible pour les autres », activé d'office sur un canal privé : ceux qui ne
  peuvent pas y entrer ne voient ni le canal, ni ses sous-canaux, ni les personnes
  qui y sont. Elles leur semblent déconnectées, et ne peuvent pas leur écrire en
  privé tant qu'elles y restent. Les administrateurs du serveur voient tout. On
  peut aussi cocher « Canal privé » dès la création du canal et choisir les invités.
- « Droits des rôles » : ce que chaque rôle peut faire dans ce canal, quand
  c'est différent du reste du serveur.
- « Administrateurs » : des personnes qui règlent ce canal et décident qui y
  entre, sans rôle ni droit sur le reste du serveur. Elles ne peuvent pas y
  accorder un droit qu'elles n'ont pas.

« Dupliquer » crée un rôle supplémentaire (vingt au plus) à partir d'un rôle
membre ou modérateur, avec sa couleur et ses permissions, à modifier ensuite.

Chaque rôle a une force pour déplacer, une pour expulser et une pour bannir,
ainsi qu'une protection, de 0 à 100. Une action n'est possible que si la force
de celui qui agit dépasse la protection du rôle visé. Par défaut un modérateur
a 50 partout : il peut agir sur les membres mais pas sur un autre modérateur.
Monte sa force au-dessus de 50 pour le lui permettre. On peut aussi limiter la
durée des bannissements qu'un rôle peut prononcer.

**Passer outre un canal fermé** : trois droits permettent à un rôle d'« Ignorer les
verrous », les « mots de passe » ou les « limites de places ». Ils ne suffisent que
si la **force d'entrée** du rôle (50 au départ) dépasse la **protection du canal**
(0 au départ, dans « Qui peut entrer »). À 100, seuls les administrateurs passent.
D'office, un modérateur n'ignore que les limites de places. Qui ne peut pas entrer
dans un canal ne peut ni le régler, ni y déplacer quelqu'un.

L'administrateur est intouchable : personne ne peut le déplacer, l'expulser ou
le bannir, et il a toujours tous les droits au niveau le plus élevé.

L'administrateur peut choisir une **image de serveur**. Elle remplace les deux
lettres dans la barre des serveurs, dans l'app comme dans le navigateur.

Clic droit sur un utilisateur ou un canal pour agir.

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
  limite de connexions par adresse IP en option,
  nombre d'arrivées borné par foyer. Quand trop de monde frappe à la fois, chacun doit
  prouver son adresse avant que le serveur calcule quoi que ce soit pour lui.
- **Client web** : HTTPS uniquement, politique de sécurité du contenu stricte,
  origine des WebSocket vérifiée, fichiers servis en téléchargement (seuls les
  images, sons et vidéos s'affichent, dans un bac à sable), jeton de session
  requis pour lire ou envoyer un fichier.
- **Amis** : la liste d'amis reste sur ton ordinateur. Le serveur relaie les
  demandes mais ne stocke rien. Un ami est reconnu par sa clé, pas par son
  pseudo : personne ne peut se faire passer pour lui.
- **Noms de serveur** : l'adresse déposée dans l'annuaire est chiffrée et
  signée avec des clés tirées du code ; le client refuse tout serveur dont le
  certificat ne correspond pas au code.
- **Appels directs** : TLS 1.3 de bout en bout entre les deux machines,
  identités vérifiées des deux côtés. Le salon n'admet que tes amis (et les
  personnes qu'un participant invite) ; les autres ne peuvent ni entrer ni
  faire sonner. L'adresse du salon est chiffrée avec une clé connue de tes
  seuls amis.
- **Service Linux durci** : utilisateur dédié sans privilèges, système de
  fichiers en lecture seule hors du dossier de données.

## Légèreté

**L'application**, sous Windows 11 (Core i7-14700KF, 64 Go), en vocal, micro ouvert,
fenêtre affichée, sans partage d'écran. Médiane sur 5 minutes, les 31 décembre 2026 et
1er janvier 2027 :

| | Personnes | Mémoire vive occupée |
|---|---|---|
| Zogmate 0.44.0, réglages « Économie » | 4 | **34 Mo** |
| Zogmate 0.44.0 | 4 | **45 Mo** |
| TeamSpeak 3.6.2 | 3 | 74 Mo |
| TeamSpeak 6 | 3 | 295 Mo |
| Discord 1.0.9275 | 1 | 604 Mo |

« Occupée » est la mémoire vive que le programme est seul à utiliser. Zogmate rend à
Windows ce dont il ne se sert plus. Le résultat change d'un PC à l'autre.

**Le serveur**, sous Linux, version 0.48.1, le 2 janvier 2027 : environ **22 Mo** au plus
avec 6 personnes dont 2 navigateurs, la voix et un écran partagé en 1080p (9 Mo à vide). Il
ne décode jamais l'audio ni l'image : il relaie des paquets.

## Architecture

```
crates/
  zogmate-proto/   protocole (messages, paquets voix, trames d'écran)
  zogmate-server/  serveur : canaux, rôles, relais, fichiers, historique,
                    ouverture de port, noms de serveur, client web (web/)
  zogmate-client/  cœur du client (audio, réseau, écran, lecteur vidéo)
                    + interface (egui), appels directs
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

Rust stable ≥ 1.95.

```sh
cargo build --release      # target/release/zogmate et zogmate-server
cargo test                 # tests unitaires + scénarios de bout en bout
```

- **Windows** : Rust et un compilateur C++ (le décodeur vidéo OpenH264 est
  compilé avec l'application).
- **Linux** : `sudo apt install libasound2-dev g++` (client).
- Installeur Windows depuis Linux (MinGW, NSIS) : `installer/build-windows.sh <version>`

## État et limites connues

- Zogmate est un projet jeune : la première version publique date du 21 décembre
  2026. Une petite communauté s'en sert, surtout sous Windows, pour parler et
  partager son écran. Il reste des bugs : dis-les dans Réglages, « Feedback », ou
  dans les [tickets](https://github.com/tpodgro/zogmate/issues).
- Un jeu en plein écran exclusif peut donner une image noire quand on ne partage que
  sa fenêtre : partage alors l'écran, ou passe le jeu en plein écran fenêtré.
- Le son d'un partage est capté sous Windows 10 (version 2004) ou plus récent,
  et diffusé en stéréo (en mono pour une version plus ancienne que la 0.22). Sous
  Linux le partage se fait sans le son.
- Mes appareils : avec le même compte sur deux appareils allumés en même temps,
  l'appel direct d'un ami arrive sur celui qui s'est annoncé en dernier.
- L'ouverture automatique du port dépend de ta box : il lui faut UPnP ou NAT-PMP, et
  une adresse IP qui ne soit pas partagée entre plusieurs abonnés. Nous n'avons pas la
  liste des box qui marchent. Sinon, redirige le port à la main ou prends un VPS.
- Noms de serveur et appels directs : un nom ou un ami peut mettre quelques secondes à
  être trouvé, et jusqu'à une minute juste après le démarrage.
- Appels directs entre deux box fermées : surtout essayés avec des box simulées. Ils
  échouent sans IPv6 quand une des deux connexions change de port à chaque
  destinataire (4G/5G, certaines entreprises) et que l'autre n'a pas pu ouvrir
  le sien, ou quand un réseau interdit l'UDP : l'application le dit, et il
  reste à se retrouver sur un serveur. Quelqu'un qu'un participant invite sans
  que l'hôte l'ait en ami peut aussi être bloqué par la box de l'hôte.
  Si celui qui a lancé l'appel raccroche, l'appel se termine pour tous.
- Lecteur vidéo : MP4/MOV en H.264 avec son AAC. Les autres formats (WebM,
  HEVC, AV1) s'ouvrent dans le lecteur du système. Le son est joué en mono.
  Le H.264 est un format breveté : le décodeur libre OpenH264 est ici compilé
  depuis ses sources.
- Client web : essayé avec Chrome. La voix passe par TCP (WebSocket), donc un
  peu plus sensible aux pertes réseau que l'application. Partager
  son écran depuis le navigateur demande un serveur
  0.17.1 ou plus récent.
- Amis : pas de serveur central, donc la présence d'un ami n'est visible que
  sur le serveur où tu es connecté. Hors de là, Zogmate indique le dernier
  serveur où il a été vu. Une demande d'ami se fait entre deux personnes
  connectées au même serveur, ou avec un code ami (« Ajouter ») : la demande
  met alors de quelques minutes à un quart d'heure, et demande que les appels
  directs soient activés chez les deux. Sans réponse, elle reste « En attente »
  dans la liste d'amis, où on peut l'annuler. Faute de serveur central, c'est
  l'application qui la redépose, de moins en moins souvent (jusqu'à une fois par
  heure), sans que l'ami la revoie. Qui a ton code peut encombrer ta boîte et retarder les
  demandes des autres, sans pouvoir les lire.
- Recherche de GIF : elle demande une clé GIPHY, fournie dans les versions
  publiées quand le secret `GIPHY_API_KEY` du dépôt est renseigné. Pour
  l'avoir en compilant soi-même, définir `ZOGMATE_GIPHY_KEY` avant la
  compilation ; sans clé, la recherche n'est pas proposée. Une clé gratuite est
  limitée à 100 recherches par heure, pour tout le monde à la fois.
- Voix du poke : c'est la synthèse vocale du système de celui qui écoute
  (Windows, macOS, `spd-say` ou `espeak` sous Linux, le navigateur pour le
  client web). L'expéditeur choisit un genre de voix, pas une voix précise :
  chaque réglage prend une voix différente du système quand il en a
  plusieurs (sous Windows, les voix récentes comme Hortense, Julie et Paul
  comptent), et sinon change nettement la hauteur et le débit.
- Une application ou un serveur plus anciens que la 0.17 ne se connectent plus : il
  faut les mettre à jour. Entre deux versions acceptées, chacune ne montre que ce que
  l'autre comprend.
- Les droits précis, les canaux privés avec invités, les
  administrateurs de canal et « Rendre muet » demandent un serveur 0.18 ou plus
  récent.
- Rendre un canal privé invisible demande un serveur 0.29 ou plus récent. Une
  application plus ancienne n'en voit rien non plus : c'est le serveur qui trie.
- L'icône des rôles et la couleur de la flamme demandent un serveur
  0.19 ou plus récent. Le réglage du micro, les blocages, le halo et la
  reconnexion marchent avec tous les serveurs.
- La silhouette de chacun et le lieu d'un canal demandent un serveur 0.23 ou plus
  récent pour être vus par les autres.
- La tenue de chacun demande un serveur 0.24 ou plus récent pour être vue par les
  autres.
- Rester entendu de ses spectateurs micro coupé demande un serveur 0.24 ou plus
  récent.
- Le silence pendant un plein écran n'existe que dans l'application Windows :
  un navigateur ne voit pas les autres applications.
- Un message éphémère disparaît du serveur et des écrans, mais personne ne
  peut empêcher quelqu'un de l'avoir copié, photographié ou enregistré avant.
  « Sensible » cache un contenu à l'affichage : le serveur, lui, le connaît.
- Overlay : il n'existe que dans l'application (Windows, et Linux avec X11 ou
  XWayland). Un jeu en plein écran exclusif le cache ; en plein écran fenêtré
  ou sans bordure, il reste visible.
- Overlay dans OBS : OBS doit tourner sur le même PC que l'application Zogmate.
  Si OBS a été ouvert avant Zogmate, la source reste vide jusqu'à ce que tu
  l'actualises.
- Son d'un partage d'écran : Zogmate en est exclu, mais pas un Zogmate ouvert
  dans un navigateur sur le même PC : Windows n'y voit que le son du
  navigateur.
- Raccourcis, touches pour parler et chuchoter : elles marchent partout sous Windows ;
  sous Linux, macOS et dans un navigateur, seulement quand la fenêtre de
  Zogmate est au premier plan.
- Partage d'écran : la résolution et le nombre d'images par seconde sont
  choisis par celui qui partage. Ceux qui regardent ont le plein écran, le
  volume et la fermeture, mais reçoivent tous le même flux.
- Le partage d'écran passe en vidéo H.264 quand toutes les personnes qui regardent la
  lisent (version 0.22 ou plus récente, ou un navigateur qui sait la décoder). Sinon,
  il envoie les zones modifiées en JPEG, plus gourmand pour un jeu ou un film.
- Recherche, messages plus anciens et H.264 demandent un serveur 0.22 ou plus récent.
  La recherche ne couvre pas les messages privés, que le serveur ne garde pas.
- La barre de titre colorée demande Windows 11 ; sous Windows 10 elle passe
  seulement en sombre ou clair. Le collage d'image par Ctrl+V est géré sous
  Windows ; ailleurs, passe par le bouton « + » du tchat.
- Émojis : les teintes de peau s'affichent avec l'émoji de base.
- Webcam : sous Linux, elle se partage depuis le navigateur, pas encore depuis
  l'application. Une version plus ancienne que la 0.20 montre une webcam
  séparée sous l'écran, dans la même image. Une caméra virtuelle (OBS, Logi
  Capture) doit avoir été démarrée au moins une fois dans son logiciel.
- Twitch : un début ou une fin de direct se voit avec quelques minutes de retard.
  `twitch_lookup = false` dans la configuration du serveur coupe cette
  vérification.
- Linux : capture d'écran sous X11 uniquement. macOS : pas de partage d'écran.

## Feuille de route

- [x] Codec vidéo H.264 pour le partage d'écran, son du partage en stéréo
- [x] Client web en anglais
- [x] Plusieurs partages à la fois dans le navigateur
- [ ] Voix du navigateur en WebTransport (UDP)
- [ ] Annuaire optionnel pour voir ses amis en ligne sur tous les serveurs
- [ ] Certificat Let's Encrypt automatique pour le client web
- [x] Annulation d'écho, même volume pour tout le monde
- [ ] Relais optionnel pour les appels quand aucune des deux box ne s'ouvre
- [x] Recherche de GIF en ligne, émojis en couleur
- [ ] Qualité du partage d'écran réglable par celui qui regarde
- [x] Application Android
- [ ] Application iPhone

## Origine des fichiers

- Tous les fichiers publiés, paquet du Microsoft Store compris, sont fabriqués
  par GitHub Actions à partir de ce dépôt (`.github/workflows/release.yml`),
  jamais sur un poste personnel, et seulement si tous les tests passent.
- La version du Microsoft Store est signée par Microsoft. L'installeur n'est
  pas signé ; GitHub affiche l'empreinte SHA-256 de
  chaque fichier sur la page des versions.
- Pas de statistiques sur ce que tu fais. L'application compte tes Sparks, et un serveur
  hébergé se signale comme allumé, sans son nom. Les deux se coupent, et
  [PRIVACY.md](PRIVACY.md) décrit tout ce qui est envoyé.

## Licence

Copyright (C) 2026 TOMAZKI (tpodgro).

À partir de la version 0.37.0, Zogmate est sous licence **PolyForm Strict 1.0.0**
([LICENSE](LICENSE), en anglais, seul texte qui fait foi). Son code est public, mais ce
n'est pas un logiciel libre.

- **Tu peux** lire le code et utiliser Zogmate gratuitement pour un usage non
  commercial : entre amis, dans une association, une école ou un service public. Tu
  peux aussi compiler le code tel quel pour toi, et héberger un serveur non modifié pour
  ta bande, version web comprise.
- **Streamers et créateurs** : tu peux utiliser et montrer Zogmate dans tes lives, tes
  vidéos et tes podcasts, même s'ils te rapportent de l'argent.
- **Tu ne peux pas** vendre Zogmate, le redistribuer, ni le modifier ou en tirer un
  autre logiciel. Pour le partager, donne le lien de téléchargement.
- **Pour tout autre usage commercial**, dans une entreprise par exemple, demande
  l'autorisation dans les [tickets](https://github.com/tpodgro/zogmate/issues).

Ce qui suit d'autres règles :

- **Les versions déjà publiées** gardent leur licence d'origine : MIT ou Apache 2.0 au
  choix jusqu'à la 0.32.0, puis GNU AGPL version 3 jusqu'à la 0.36.0.
- **Sous licence MIT**, à reprendre librement, même dans un projet fermé : le dossier
  [`bots`](bots) et le [widget](crates/zogmate-server/web/widget.js) à poser sur un
  site ([texte](bots/LICENSE)).
- **Le nom « Zogmate » et son logo** ne sont couverts par aucune de ces licences.
- **Les éléments d'autres auteurs**, cités ci-dessous ou rangés dans `vendor`, gardent
  leur propre licence. Les bibliothèques Symphonia et attohttpc sont sous MPL 2.0 :
  leur code source est sur [crates.io](https://crates.io).

Zogmate n'est ni affilié ni compatible avec TeamSpeak.

Les images des émojis viennent de [Twemoji](https://github.com/jdecked/twemoji)
(© Twitter, Inc. et autres contributeurs, licence CC-BY 4.0), la table des
émojis de [emoji-data](https://github.com/iamcal/emoji-data) (MIT) et leurs
mots-clés français du CLDR d'Unicode. `tools/gen-emoji.py` les rassemble. La
recherche de GIF utilise l'API de GIPHY (« Powered by GIPHY »).

Les icônes de l'interface viennent de
[Material Symbols](https://github.com/google/material-design-icons) (Google,
Apache 2.0) ; `tools/gen-icons.py` les assemble.

Le modèle qui détoure la personne devant sa webcam est « Selfie Segmenter » de
[MediaPipe](https://github.com/google-ai-edge/mediapipe) (Google, Apache 2.0) ;
`tools/gen-webcam.py` le range. Le portrait des tests est une photo de la NASA, dans
le domaine public.

Les voix qui annoncent les évènements sont des voix de synthèse, faites avec
[Pocket TTS](https://github.com/kyutai-labs/pocket-tts) de Kyutai (code MIT,
modèle CC-BY 4.0) et ses [voix](https://huggingface.co/kyutai/tts-voices) :
Estelle et Alex (Kyutai, CC0) ; Robin, Sacha, Camille, Louise, Manon, Juliette et
Charlie ([CML-TTS](https://openslr.org/146/), CC-BY 4.0, modifiées, prénoms
inventés) ; Stuart et Peter ([Voice-Zero](https://github.com/OwenTyme/voice-zero),
CC0) ; Alba (Alba MacKenna, CC-BY 4.0, modifiée) ; Anna, Paul, Vera, Éponine,
Fantine, Jane, George et Michael
([VCTK](https://datashare.ed.ac.uk/handle/10283/3443), université d'Édimbourg,
CC-BY 4.0, modifiées). Yass, Momo, Toma, Lucas, Karim et Ludo imitent la voix de
membres du club de Zogmate, avec leur accord. `tools/gen-voix.py` les fabrique.
Bruno, lui, a enregistré ses phrases au micro.

Le site utilise la police [Rubik](https://github.com/googlefonts/rubik) (SIL Open
Font License 1.1, texte dans `docs/fonts/LICENSE`).

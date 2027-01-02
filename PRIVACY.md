# Confidentialité

Zogmate n'a ni compte à créer, ni publicité, et tes conversations ne passent par aucun
serveur central.
L'application ne transmet aucune information à des systèmes en réseau, sauf
pour compter tes Sparks et les serveurs allumés (voir plus bas), et faire ce que tu lui
demandes :

- **Se connecter à un serveur** : ton pseudo, ta clé publique d'identité,
  ton profil (image, texte, couleur et silhouette de ta flamme) et ce que tu y
  envoies (voix, messages, fichiers, écran, webcam) vont au serveur
  que tu as choisi, qui appartient à la personne qui l'héberge. Tout est
  chiffré en transit (TLS 1.3).
- **Webcam** : elle ne s'allume que si tu choisis de la partager ou de
  la régler, et s'éteint dès que tu arrêtes. Dans l'application, l'aperçu qui
  t'aide à la choisir reste sur ton PC. Partagée, son image ne va qu'aux personnes qui regardent
  ton partage, par le serveur, et n'est enregistrée nulle part.
- **Héberger un serveur** : l'application demande à ta box d'ouvrir un port
  (UPnP ou NAT-PMP, sur ton réseau local) et interroge un serveur STUN
  public (`stun.l.google.com` par défaut, modifiable) pour connaître ton
  adresse publique. Ce serveur voit ton adresse IP, rien d'autre.
- **Nom de serveur** (option « annoncer », activée par défaut pour un serveur
  hébergé) : l'adresse du serveur est déposée, chiffrée avec une clé tirée du
  code du nom, dans la table de hachage distribuée publique Mainline. Les
  machines de ce réseau voient l'adresse IP qui dépose l'annonce, comme tout
  pair d'un réseau pair à pair, mais ne peuvent pas lire son contenu.
- **Compte des serveurs allumés** (activé par défaut, pour qui héberge) : une minute
  après son démarrage, puis toutes les cinq minutes, un serveur envoie au registre de
  Zogmate un numéro tiré au hasard, refait à chaque démarrage, et s'il est sur un PC ou
  sur un VPS. Jamais son nom, son code, son adresse de connexion ni qui s'y trouve. Le
  registre voit l'adresse IP qui l'envoie. Il la garde en mémoire onze minutes au plus
  après la dernière nouvelle, pour que personne ne fausse le compte, et ne l'écrit
  nulle part. L'administrateur de Zogmate ne voit que des totaux. Pour couper : serveur
  arrêté, « Compter ce serveur » dans ses réglages avancés, ou `count = false` dans la
  configuration.
- **Alias court d'un serveur** (seulement si la personne qui héberge en choisit un) : toutes
  les cinq minutes, le serveur envoie au registre de Zogmate l'alias voulu, son
  certificat public, et depuis combien de temps trois personnes différentes n'y sont
  plus passées. Jamais qui, ni son adresse de connexion. Pour faire ce calcul, le serveur
  garde chez lui le dernier passage de chaque identité, pendant trente jours. Le registre
  garde l'alias, l'empreinte du serveur, ses heures en ligne de la semaine et la date de sa
  dernière activité. Il voit l'adresse IP qui l'envoie, et la garde en mémoire sans
  l'écrire, pour limiter le nombre d'alias par foyer. L'alias est public : qui le connaît
  peut trouver le serveur. Quand tu tapes un nom court, l'application demande au registre
  quel serveur il désigne : il voit ce nom et ton adresse IP, et ne les note pas.
- **Activité publique d'un serveur** (désactivée par défaut) : la personne qui
  héberge un serveur peut le montrer sur un site web. N'importe qui voit alors ses
  canaux et, pour chaque personne connectée, son pseudo, son rôle, sa couleur, son
  temps de connexion et son état (micro, son, partage d'écran, inactivité). Jamais les canaux privés ni ceux qui s'y
  trouvent, les messages, les identités ou les adresses IP.
- **Appels directs** (désactivables dans les réglages) : l'adresse de ton
  salon privé est déposée de la même façon, chiffrée avec une clé connue de
  tes seuls amis. Un appel va directement de ta machine à celle de ton
  ami, qui voit donc ton adresse IP. Tant qu'ils sont activés, l'application
  interroge aussi deux serveurs STUN publics (`stun.l.google.com` et
  `stun.cloudflare.com`), qui voient ton adresse IP, rien d'autre. Si la box
  d'un ami bloque ton appel, ton adresse lui est laissée dans cette même table,
  chiffrée avec sa clé. Pour qu'un appel sonne aussitôt, ton application et
  celles de tes amis en ligne s'envoient aussi un petit paquet toutes les
  quinze secondes : ils peuvent donc voir ton adresse IP sans appel en cours.
- **Mises à jour** (désactivables dans Réglages, Apparence) : au lancement
  puis toutes les six heures, l'application demande à GitHub
  (`api.github.com`) le numéro de la dernière version publiée. GitHub voit
  ton adresse IP et le numéro de version de l'application, rien d'autre.
  Le fichier de mise à jour est téléchargé depuis GitHub, au lancement si les
  mises à jour automatiques sont actives, sinon quand tu cliques sur
  « Mettre à jour ». La version du Microsoft Store ne fait pas cette
  demande : le Store s'en charge. Celle de Google Play non plus. Sur Android, l'application
  installée depuis un fichier demande seulement le numéro de la dernière version, et c'est toi
  qui télécharges le fichier.
- **Recherche de GIF** : rien n'est demandé à GIPHY tant que tu n'ouvres
  pas l'onglet GIPHY du sélecteur de GIF. À ce moment, tes mots de recherche
  partent vers `api.giphy.com` et les aperçus sont téléchargés depuis GIPHY,
  qui voit ton adresse IP. Le GIF choisi est ensuite envoyé comme un fichier
  ordinaire : ceux qui le reçoivent ne contactent pas GIPHY. Ta collection
  « Mes GIF » reste sur ton ordinateur.
- **Streams Twitch** : si tu donnes ta chaîne dans ton profil, elle est
  envoyée aux serveurs où tu es connecté, et leurs membres la voient. Le
  serveur demande à Twitch si les chaînes de ses membres connectés sont en
  direct ; Twitch voit l'adresse IP du serveur, pas la tienne. Quand tu
  regardes un stream, c'est le site de Twitch qui s'ouvre dans ton navigateur :
  Zogmate n'en charge rien.
- **Code ami** : c'est ton pseudo et le début de ton identité. Tant que les
  appels directs sont activés, l'application dépose dans la même table de
  hachage une carte signée : ton identité, ton pseudo et de quoi t'écrire,
  sans ton adresse IP. Qui a ton code peut la lire et t'envoyer une demande,
  chiffrée pour toi seul. Envoyer une demande, ou en accepter une, donne à
  l'autre personne la clé qui permet de trouver l'adresse IP de ton
  application. Les longs codes `Pseudo@…` des versions d'avant contenaient
  déjà cette clé et restent valables : ne les publie pas.
- **Voix du poke** : le message est lu par la synthèse vocale de ton
  système, sur ton ordinateur. Rien n'est envoyé à un service en ligne.
- **Mes appareils** : un code d'appairage ou la synchronisation déposent
  ton identité ou tes réglages, chiffrés, dans la même table de hachage
  distribuée. Seul le détenteur du code, ou de la clé de ton identité, peut
  les lire. Le QR code contient ce même code, dans un lien vers zogmate.com : ton
  navigateur ne l'envoie pas au site. Le QR code qu'un PC affiche pour être
  connecté par ton téléphone ne contient qu'une clé publique : le compte est
  chiffré pour ce PC seul, puis retiré dès qu'il l'a reçu.
- **Code de secours** (seulement si tu en crées un, dans Réglages, « Mes appareils ») :
  le registre de Zogmate garde une copie de ton compte (ta clé d'identité, tes amis, tes
  favoris et tes préférences), chiffrée sur ton appareil avec ce code. Le registre ne
  reçoit jamais le code et ne peut pas ouvrir la copie. Il connaît ta clé publique
  d'identité, le poids de la copie et sa date, et voit ton adresse IP sans l'écrire.
  L'application renvoie la copie quand tes réglages changent, même si tu refuses les
  Sparks. Chercher un compte avec un code envoie une empreinte du code, pas le code.
  « Le supprimer » efface la copie ; le registre retient seulement que cette identité a
  supprimé la sienne. Comme le reste, elle reste trente jours dans ses sauvegardes,
  toujours chiffrée. Qui a le code a ton compte : ne le donne à personne.

- **Ce que garde un serveur** : ses messages de canal, avec leurs fichiers, et une
  sauvegarde par jour de ses données pendant sept jours. Un message supprimé est
  retiré de l'historique et des sauvegardes, et son fichier est effacé. Le texte des
  messages privés n'est pas gardé ; un fichier envoyé en privé y reste un mois au
  plus. La personne qui héberge le serveur peut changer ces durées.
- **Messages privés** : ils disparaissent quand tu fermes Zogmate, sauf si vous
  choisissez tous les deux de les sauvegarder (1 jour, 7 jours, 30 jours ou 1 an).
  La durée la plus courte s'applique. Chacun garde alors sa copie, chiffrée,
  sur son ordinateur ou dans son navigateur. Les images y sont aussi ; quand leur
  message a plus de 30 jours, il n'en reste qu'une version réduite. Sous Windows,
  la clé est protégée par ta session : ces copies ne se lisent pas depuis un autre
  compte ou un autre ordinateur, mais un programme lancé dans ta session le
  pourrait. Les autres fichiers (vidéos, sons, documents) ne sont pas repris : ceux
  que tu ouvres restent, non chiffrés, dans le cache de l'application. Une image
  gardée que tu ouvres avec un autre programme y est copiée en clair jusqu'au
  prochain lancement. Le serveur transmet ce choix sans le
  retenir. Si l'un de vous arrête, les copies sont effacées des deux côtés, dès que
  l'autre est connecté. Un message éphémère n'est jamais sauvegardé.
- **Jeux** : le serveur tient la partie en mémoire (dessins, propositions, cartes,
  scores) et l'oublie quand elle se ferme. Rien n'en est enregistré.
- **Sparks** (tu peux les refuser dans Réglages, Sparks) : pour les compter,
  l'application envoie au registre de Zogmate, dès
  que l'accueil est terminé, ta clé publique d'identité, une
  nouvelle par minute passée en vocal à plusieurs (avec une empreinte du salon, qui
  change chaque jour et ne donne pas son nom), le fait que ton écran partagé soit
  regardé, que tu joues à un jeu de Zogmate, le nombre de personnes dans le salon
  (compté jusqu'à cinq), tes défis du jour réussis (poker quelqu'un, réagir à un
  message, etc., sans dire qui ni quoi), tes premières fois (rejoindre un serveur,
  ajouter un ami, etc.), tes
  parrainages, les parties que tu gagnes (à quel jeu, et le numéro de la partie, tiré au
  hasard), dix au plus par jeu, les badges que tu choisis de montrer, tes codes, tes achats, le moment où tu portes pour la première fois un objet
  acheté depuis moins de quatorze jours (il ne se rembourse alors plus que dans l'heure qui
  suit l'achat), et les Sparks
  et les objets que tu offres (à qui, et combien ou lesquels).
  Les défis de la semaine et ta saison se calculent avec ces mêmes nouvelles : le
  registre retient tes étoiles, tes défis réussis et tes paliers.
  Jamais tes messages, ta voix ni l'adresse des serveurs, et ton pseudo seulement si
  tu envoies un feedback. Tant que l'application est ouverte, elle reste
  connectée au registre, qui la prévient dès que ton solde ou tes objets changent. Il voit
  donc ton adresse IP pendant ce temps, et ne l'enregistre pas. La liste des objets que tu as débloqués, signée, est
  transmise aux serveurs où tu te connectes, qui la montrent à leurs membres. Elle dit aussi
  quel jour ton compte Sparks a été ouvert, sans l'heure : c'est ta date de création,
  affichée sur ton profil avec ton badge d'ancienneté. Elle dit de même si ton compte fait
  partie des tout premiers, qui ont le badge Flamme Alpha. Elle donne tous les badges que tu
  as gagnés et ceux que tu montres : ta carte n'en affiche que six, mais un serveur peut lire
  toute la liste. Elle contient aussi ta liste
  d'envies, si tu en fais une : les membres de ces serveurs la voient sur ton profil. Le
  registre la garde tant que tu n'en retires pas les objets.
  Si tu donnes le **code d'un créateur** en arrivant, le registre retient que ton compte est
  venu avec ce code, et si ton application vient du Microsoft Store, de l'installeur ou
  d'ailleurs. Il en tire des totaux par code et par mois : combien d'inscrits, combien sont
  restés trois jours. Le créateur et l'administrateur voient ces totaux, jamais qui s'est inscrit.
  Si tu mises des Sparks dans un jeu, le registre reçoit aussi le numéro de la partie,
  tiré au hasard, ta mise, et qui a gagné : il sait donc quels comptes
  ont misé dans la même partie. Au poker en cashgame, il reçoit après chaque coup ce que chaque
  compte de la table a gagné ou perdu depuis son arrivée, ce que chacun apporte et ce
  avec quoi il repart. Il ne reçoit ni les cartes, ni le nom du serveur.
  L'administrateur du registre peut retrouver un compte par son tag ou son code de
  parrainage, voir son solde, ses objets et les codes cadeaux utilisés, et les
  corriger. Il ne voit pas quand ou avec qui tu parles, et ne voit ton pseudo que sur tes
  feedbacks. Le journal du
  registre garde les dons, avec l'identité des deux personnes. Celle qui reçoit voit
  de qui vient le don. Un objet offert suit la même règle.
  Le registre te rend, quand tu ouvres l'historique de tes Sparks, les derniers mouvements
  de ton solde. Personne d'autre ne peut le demander.
  Si tu envoies un feedback (Réglages, Feedback), le registre garde ton texte, son
  sujet, sa date et la version de l'application, avec ton pseudo du moment et ta clé
  publique d'identité. L'administrateur lit le texte et voit ton pseudo et ton tag, puis dit si le feedback est retenu ou
  traité. Il voit aussi un classement des comptes selon leurs feedbacks envoyés, retenus
  et traités. Si tu y joins une capture d'écran, il la voit aussi : elle part réduite, sans ce
  que le fichier disait d'autre (lieu, appareil, date). Le registre garde les 200
  dernières captures reçues, hors de ses sauvegardes, et efface les tiennes avec ton compte.
  Une copie du feedback (texte, capture, pseudo, tag, date et version) arrive aussi dans la boîte
  `contact@zogmate.com`, hébergée par Infomaniak. Effacer ton compte n'efface pas cette copie :
  écris à cette adresse pour la faire retirer.
  Si tu demandes un **serveur hébergé par Zogmate**, le registre garde ta demande : le nom du
  serveur, le nombre de personnes, ta phrase sur le groupe, ton pseudo du moment, sa date et ta clé publique
  d'identité. L'administrateur la lit pour répondre. Une demande refusée s'efface au bout de
  trente jours, et tu peux retirer la tienne tant qu'elle attend. Une demande acceptée reste tant que le
  serveur existe. L'application demande s'il reste des places quand tu ouvres « Ton
  serveur », sauf si tu as refusé les Sparks.
  Refuser les Sparks arrête les envois et garde tes objets. Au même endroit, tu peux
  effacer ton compte Sparks : le registre retire aussitôt ton identité, ton solde,
  tes objets, tes parrainages, tes codes et tes feedbacks. Ton code de secours, s'il
  existe, se supprime à part. Un don reste compté chez l'autre personne,
  sans ton identité. Ton compte reste dans les sauvegardes du registre, gardées trente
  jours. Si l'administrateur a corrigé ton compte, ton tag reste dans son
  journal. Les serveurs oublient tes objets à ta prochaine connexion.
- **Signaler quelqu'un** (application Android) : si tu envoies un signalement, l'administrateur
  de Zogmate reçoit le motif choisi, tes précisions, le message en cause s'il y en a un, le nom du
  serveur, le pseudo et l'identité de la personne signalée, et les tiens. Il passe par le registre
  et arrive dans la boîte `contact@zogmate.com`, comme un feedback, ou part de ton application
  d'e-mail si tu as refusé les Sparks. La personne signalée n'est pas prévenue. Bloquer quelqu'un
  ne se dit à personne : la liste reste sur tes appareils.
- **Application Android** : le micro ne s'ouvre que dans un canal vocal, un appel ou un
  essai de micro, y compris écran éteint : une notification reste alors affichée. La
  caméra et l'écran ne partent que si tu les partages. Scanner un QR code se fait sur le
  téléphone, sans garder d'image. L'application ne lit ni tes contacts, ni ta position, ni tes
  fichiers : tu choisis ceux que tu envoies. Elle n'a ni publicité, ni mesure d'audience, ni
  identifiant publicitaire. « Supprimer mon compte », en bas de l'onglet Toi, efface ton compte
  Sparks, ta copie de secours et tout ce que garde le téléphone. Le détail est sur
  [cette page](https://zogmate.com/supprimer-mon-compte/).
- **Nous écrire** : un message envoyé à `contact@zogmate.com` arrive dans une boîte hébergée
  par Infomaniak. L'administrateur le lit et y répond, aussi depuis son panel, qui n'en garde
  pas de copie. Le journal du panel retient à quelle adresse une réponse est partie.
- **Lien d'un créateur** (`zogmate.com/?code=…`) : sur cette adresse seulement, le site
  prévient le registre de la visite et des clics vers le Microsoft Store, l'installeur ou la
  version web. Il n'y a ni cookie ni identifiant. Pour ne compter chacun qu'une fois par jour,
  le registre garde en mémoire une empreinte de l'adresse IP et du nom du navigateur, avec le
  nombre de clics de chaque adresse, et oublie tout au premier clic du lendemain ou à son
  redémarrage. Seuls les totaux du mois sont
  écrits. Le lien vers le Store porte le nom du code : Microsoft compte à son tour les
  installations qui en viennent.
- **Signaler un problème** : l'application tient un petit journal technique
  (`zogmate.log`, à côté de tes réglages) et la page web en garde un en mémoire. Le
  rapport est préparé sur ton appareil, sans message, adresse IP ni mot de passe, et
  les noms connus y sont masqués. Il n'est envoyé nulle part : tu le relis et tu
  choisis à qui le donner.

Tes réglages, ta liste d'amis et ta clé d'identité restent sur ton
ordinateur (`%APPDATA%\Zogmate` sous Windows), sauf la copie chiffrée d'un code de
secours, si tu en crées un. L'installeur n'envoie rien ;
la désinstallation se fait depuis « Applications installées » de Windows ou
par `Desinstaller.exe` dans le dossier d'installation. Le désinstalleur propose
d'exporter ton compte dans un fichier, puis te laisse choisir : le garder sur ce
PC (sans rien cocher) ou l'effacer. Les serveurs que tu héberges restent. La
version du Microsoft Store, elle, est effacée par Windows avec ton compte, sans
question : crée un code de secours ou exporte-le avant, dans Réglages, « Mes appareils ».

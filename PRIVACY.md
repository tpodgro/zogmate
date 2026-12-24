# Confidentialité

Zogmate n'a ni compte, ni serveur central, ni télémétrie, ni publicité.
L'application ne transmet aucune information à des systèmes en réseau, sauf
ce que vous lui demandez de faire :

- **Se connecter à un serveur** : votre pseudo, votre clé publique d'identité
  et ce que vous y envoyez (voix, messages, fichiers, écran, webcam) vont au serveur
  que vous avez choisi, qui appartient à la personne qui l'héberge. Tout est
  chiffré en transit (TLS 1.3).
- **Webcam** : elle ne s'allume que si vous choisissez de la partager, et
  s'éteint dès que vous arrêtez. Son image ne va qu'aux personnes qui regardent
  votre partage, par le serveur, et n'est enregistrée nulle part.
- **Héberger un serveur** : l'application demande à votre box d'ouvrir un port
  (UPnP ou NAT-PMP, sur votre réseau local) et interroge un serveur STUN
  public (`stun.l.google.com` par défaut, modifiable) pour connaître votre
  adresse publique. Ce serveur voit votre adresse IP, rien d'autre.
- **Nom de serveur** (option « annoncer », activée par défaut pour un serveur
  hébergé) : l'adresse du serveur est déposée, chiffrée avec une clé tirée du
  code du nom, dans la table de hachage distribuée publique Mainline. Les
  machines de ce réseau voient l'adresse IP qui dépose l'annonce, comme tout
  pair d'un réseau pair à pair, mais ne peuvent pas lire son contenu.
- **Appels directs** (désactivables dans les réglages) : l'adresse de votre
  salon privé est déposée de la même façon, chiffrée avec une clé connue de
  vos seuls amis. Un appel va directement de votre machine à celle de votre
  ami, qui voit donc votre adresse IP.
- **Mises à jour** (désactivables dans Réglages, Apparence) : au lancement
  puis toutes les six heures, l'application demande à GitHub
  (`api.github.com`) le numéro de la dernière version publiée. GitHub voit
  votre adresse IP et le numéro de version de l'application, rien d'autre.
  Le fichier de mise à jour est téléchargé depuis GitHub, au lancement si les
  mises à jour automatiques sont actives, sinon quand vous cliquez sur
  « Mettre à jour ». La version du Microsoft Store ne fait pas cette
  demande : le Store s'en charge.
- **Recherche de GIF** : rien n'est demandé à GIPHY tant que vous n'ouvrez
  pas l'onglet GIPHY du sélecteur de GIF. À ce moment, vos mots de recherche
  partent vers `api.giphy.com` et les aperçus sont téléchargés depuis GIPHY,
  qui voit votre adresse IP. Le GIF choisi est ensuite envoyé comme un fichier
  ordinaire : ceux qui le reçoivent ne contactent pas GIPHY. Votre collection
  « Mes GIF » reste sur votre ordinateur.
- **Streams Twitch** : si vous donnez votre chaîne dans votre profil, elle est
  envoyée aux serveurs où vous êtes connecté, et leurs membres la voient. Le
  serveur demande à Twitch si les chaînes de ses membres connectés sont en
  direct ; Twitch voit l'adresse IP du serveur, pas la vôtre. Quand vous
  regardez un stream dans Zogmate, c'est le lecteur de Twitch qui s'ouvre :
  Twitch voit alors votre adresse IP et peut déposer ses cookies, comme sur son
  site. Rien n'est chargé tant que vous n'ouvrez pas de stream.
- **Code ami** : il contient votre pseudo, votre identité et la clé qui permet
  de joindre votre application. Qui le possède peut vous envoyer une demande
  d'ami et, si vos appels directs sont activés, trouver l'adresse IP de votre
  application : ne le donnez qu'aux personnes que vous voulez retrouver.
- **Voix du poke** : le message est lu par la synthèse vocale de votre
  système, sur votre ordinateur. Rien n'est envoyé à un service en ligne.
- **Mes appareils** : un code d'appairage ou la synchronisation déposent
  votre compte ou vos réglages, chiffrés, dans la même table de hachage
  distribuée. Seul le détenteur du code, ou de la clé de votre compte, peut
  les lire.

- **Ce que garde un serveur** : ses messages de canal, avec leurs fichiers, et une
  sauvegarde par jour de ses données pendant sept jours. Un message supprimé est
  retiré de l'historique et des sauvegardes, et son fichier est effacé. Les messages
  privés ne sont pas gardés. La personne qui héberge le serveur peut changer ces durées.
- **Signaler un problème** : l'application tient un petit journal technique
  (`zogmate.log`, à côté de vos réglages) et la page web en garde un en mémoire. Le
  rapport est préparé sur votre appareil, sans message, adresse IP ni mot de passe, et
  les noms connus y sont masqués. Il n'est envoyé nulle part : vous le relisez et vous
  choisissez à qui le donner.

Vos réglages, votre liste d'amis et votre clé d'identité restent sur votre
ordinateur (`%APPDATA%\Zogmate` sous Windows). L'installeur n'envoie rien ;
la désinstallation se fait depuis « Applications installées » de Windows ou
par `Desinstaller.exe` dans le dossier d'installation.

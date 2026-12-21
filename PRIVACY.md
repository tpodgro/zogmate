# Confidentialité

Zogmate n'a ni compte, ni serveur central, ni télémétrie, ni publicité.
L'application ne transmet aucune information à des systèmes en réseau, sauf
ce que vous lui demandez de faire :

- **Se connecter à un serveur** : votre pseudo, votre clé publique d'identité
  et ce que vous y envoyez (voix, messages, fichiers, écran) vont au serveur
  que vous avez choisi, qui appartient à la personne qui l'héberge. Tout est
  chiffré en transit (TLS 1.3).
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
  Le fichier de mise à jour est téléchargé depuis GitHub quand vous cliquez
  sur « Mettre à jour ». La version du Microsoft Store ne fait pas cette
  demande : le Store s'en charge.
- **Mes appareils** : un code d'appairage ou la synchronisation déposent
  votre compte ou vos réglages, chiffrés, dans la même table de hachage
  distribuée. Seul le détenteur du code, ou de la clé de votre compte, peut
  les lire.

Vos réglages, votre liste d'amis et votre clé d'identité restent sur votre
ordinateur (`%APPDATA%\Zogmate` sous Windows). L'installeur n'envoie rien ;
la désinstallation se fait depuis « Applications installées » de Windows ou
par `Desinstaller.exe` dans le dossier d'installation.

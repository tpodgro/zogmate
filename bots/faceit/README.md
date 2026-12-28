# Bot FACEIT

| Commande | Réponse |
|---|---|
| `!elo Pseudo` | Élo, niveau, statistiques des 20 derniers matchs et depuis toujours |
| `!match Pseudo` | Dernier match : résultat, carte, kills, ADR, et le lien |
| `!club` | Classement du club par élo, avec K/D, ADR et victoires récentes |
| `!faceit` | L'aide |

Sans pseudo, `!elo` et `!match` prennent le nom de la personne sur le serveur. Les
réponses de FACEIT sont gardées deux minutes.

## Installer

1. Crée le bot dans Zogmate et colle ses réglages dans `bots/bot.env`, comme
   dans [le guide des bots](../README.md). Le rôle de base suffit.
2. Sur [developers.faceit.com](https://developers.faceit.com), connecte-toi avec ton
   compte FACEIT, ouvre **App Studio**, crée une application, puis une clé de type
   **Server side** dans ses **API Keys**.
3. Ajoute cette clé à la fin de `bots/bot.env`, sans la montrer à personne :

   ```
   FACEIT_API_KEY=ta-clé
   ```

4. Copie `club.exemple.txt` sous le nom `club.txt` et mets-y les pseudos FACEIT du
   club, un par ligne. Le bot le relit à chaque `!club`.
5. Dans le dossier `bots`, avec Node.js 20.6 ou plus récent :

   ```sh
   npm install
   npm run faceit
   ```

## Le laisser allumé sur un serveur Linux

Le bot ne répond que pendant qu'il tourne. Copie le dossier `bots`, prêt et avec
ses `node_modules`, dans `/opt/zogmate-bots`, puis :

```sh
sudo chown -R root:root /opt/zogmate-bots
sudo chmod 600 /opt/zogmate-bots/bot.env
sudo cp /opt/zogmate-bots/faceit/zogmate-faceit.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now zogmate-faceit
journalctl -u zogmate-faceit -f
```

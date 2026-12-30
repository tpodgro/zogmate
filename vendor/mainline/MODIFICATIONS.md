# Copie corrigée de mainline 8.0.1

Origine : https://crates.io/crates/mainline/8.0.1 (licence MIT, voir `LICENSE`).

## Ce qui change

Chaque recherche interroge des dizaines de nœuds, et l'originale leur écrit à tous
en même temps. Zogmate en mène plusieurs à la fois : jusqu'à 50 Ko partaient en un
vingtième de seconde. Sur une connexion ADSL, tout ce qui vient derrière attend, et
le ping d'un jeu se fige.

- `src/rpc/socket.rs` : les demandes attendent leur tour et partent à un rythme
  régulier, 16 Ko par seconde. `set_pace` le change pour tous les nœuds du
  programme. Le délai de réponse d'une demande ne commence qu'à son départ. Les
  réponses aux autres nœuds, elles, partent tout de suite.
- `src/rpc/iterative_query.rs` : l'originale envoie aussi un « ping » à chaque nœud
  interrogé. La demande elle-même dit déjà s'il répond : ce ping est retiré.

Chaque endroit modifié porte un commentaire « Zogmate ».

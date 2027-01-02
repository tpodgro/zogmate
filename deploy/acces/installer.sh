#!/bin/sh
# Pose les commandes qui permettent de limiter un compte d'administration à Zogmate.
#
#   sudo sh deploy/acces/installer.sh 0.47.0      la version déjà installée
#
# Ne change les droits de personne : voir ensuite « sudo acces-claude limiter ».
# À relancer, depuis un compte qui a root, pour mettre ces commandes à jour.
set -eu
umask 022
HERE="$(cd "$(dirname "$0")" && pwd)"
[ "$(id -u)" -eq 0 ] || { echo "Lance ce script avec sudo." >&2; exit 1; }
[ -n "${1:-}" ] || { echo "Indique la version installée : sudo sh $0 0.47.0" >&2; exit 1; }
for outil in python3 visudo systemd-run; do
    command -v "$outil" >/dev/null || { echo "$outil est requis." >&2; exit 1; }
done
install -d -o root -g root -m 755 /usr/local/lib/zogmate-maj
install -d -o root -g root -m 700 /var/lib/zogmate-maj
install -o root -g root -m 644 "$HERE/maj.py" /usr/local/lib/zogmate-maj/maj.py
for commande in zogmate-maj zogmate-maj-complet zogmate-etat zogmate-bot acces-claude; do
    install -o root -g root -m 755 "$HERE/$commande" "/usr/local/sbin/$commande"
done
/usr/local/sbin/zogmate-maj-complet "$1" --reference

#!/bin/sh
# Désinstalle le service Zogmate. Les données (/var/lib/zogmate) sont conservées.
set -eu
[ "$(id -u)" -eq 0 ] || { echo "Lancez avec sudo." >&2; exit 1; }
for f in /etc/zogmate-offerts/*.toml; do
    [ ! -f "$f" ] || { echo "Des serveurs offerts utilisent ce programme : supprimez-les d'abord (offrir.sh liste)." >&2; exit 1; }
done
systemctl disable --now zogmate 2>/dev/null || true
rm -f /etc/systemd/system/zogmate.service /usr/local/bin/zogmate-server
systemctl daemon-reload
echo "Service supprimé. Données conservées dans /var/lib/zogmate (supprimez ce dossier pour tout effacer)."

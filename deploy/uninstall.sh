#!/bin/sh
# Désinstalle le service ZOGSPEAK. Les données (/var/lib/zogspeak) sont conservées.
set -eu
[ "$(id -u)" -eq 0 ] || { echo "Lancez avec sudo." >&2; exit 1; }
systemctl disable --now zogspeak 2>/dev/null || true
rm -f /etc/systemd/system/zogspeak.service /usr/local/bin/zogspeak-server
systemctl daemon-reload
echo "Service supprimé. Données conservées dans /var/lib/zogspeak (supprimez ce dossier pour tout effacer)."

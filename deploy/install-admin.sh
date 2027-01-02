#!/bin/sh
# Installation du panel d'administration de Zogmate sur un VPS Linux.
#
#   sudo sh ./install-admin.sh admin.exemple.org
#   sudo sh ./install-admin.sh admin.exemple.org --nouvel-acces
#   sudo sh ./install-admin.sh admin.exemple.org --courrier
#
# À lancer sur la machine du registre des Sparks (install-registre.sh), après
# lui. Le panel écoute en local ; le serveur web déjà en place (nginx ou Caddy)
# fournit le HTTPS.
#
# Le script est relançable : il met à jour le programme sans changer l'accès.
# Il installe aussi zogmate-offrir, par lequel le panel prête des serveurs vocaux
# (offrir.sh), si le serveur vocal est sur cette machine.
# --nouvel-acces remplace la clé et le téléphone, si l'un des deux est perdu.
# --courrier relie la boîte mail, ou change son mot de passe. Une mise à jour la
# garde. Autre boîte que contact@zogmate.com chez Infomaniak : variables
# ZOGMATE_COURRIER, ZOGMATE_IMAP et ZOGMATE_SMTP (machine:port).
set -eu

DOMAIN="${1:-}"
MODE="${2:-}"
PORT="${ZOGMATE_ADMIN_PORT:-8789}"
REGISTRE="${ZOGMATE_REGISTRE_PORT:-8788}"
WEB="${ZOGMATE_WEB_PORT:-8787}"
# Serveur vocal : le port de son service sur cette machine, sinon 9987.
VOCAL="$(sed -n 's/^ExecStart=.*--bind [^ ]*:\([0-9][0-9]*\).*$/\1/p' /etc/systemd/system/zogmate.service 2>/dev/null | head -n 1)"
VOCAL="${ZOGMATE_PORT:-${VOCAL:-9987}}"
DATA=/var/lib/zogmate-admin
KEY=/var/lib/zogmate-registre/admin.key
BIN=/usr/local/bin/zogmate-admin
HERE="$(cd "$(dirname "$0")" && pwd)"

if [ "$(id -u)" -ne 0 ]; then
    echo "Lancez ce script avec sudo : sudo sh ./install-admin.sh votre.domaine" >&2
    exit 1
fi
case "$DOMAIN" in
    ""|-*) echo "Indiquez le domaine du panel : sudo sh ./install-admin.sh admin.exemple.org" >&2; exit 1 ;;
    *[!A-Za-z0-9.-]*) echo "Nom de domaine invalide : $DOMAIN" >&2; exit 1 ;;
esac
# Le navigateur envoie toujours le domaine en minuscules.
DOMAIN="$(printf %s "$DOMAIN" | tr 'A-Z' 'a-z')"
case "$MODE" in
    ""|--nouvel-acces|--courrier) ;;
    *) echo "Option inconnue : $MODE" >&2; exit 1 ;;
esac
if [ ! -f "$HERE/zogmate-admin" ]; then
    echo "Fichier zogmate-admin introuvable à côté du script." >&2
    exit 1
fi
if ! command -v systemctl >/dev/null 2>&1; then
    echo "systemd est requis." >&2
    exit 1
fi
# LoadCredential, qui confie la clé du registre au panel, date de la version 247.
VERSION="$(systemctl --version | sed -n '1s/^systemd \([0-9]*\).*/\1/p')"
if [ "${VERSION:-0}" -lt 247 ]; then
    echo "systemd 247 ou plus récent est requis (Debian 11, Ubuntu 22.04 ou après)." >&2
    exit 1
fi
if [ ! -f "$KEY" ]; then
    echo "Registre des Sparks introuvable : lancez d'abord install-registre.sh." >&2
    exit 1
fi

if ! id zogmate-admin >/dev/null 2>&1; then
    useradd --system --home-dir "$DATA" --shell /usr/sbin/nologin zogmate-admin
fi
install -d -m 700 -o zogmate-admin -g zogmate-admin "$DATA"
install -m 755 "$HERE/zogmate-admin" "$BIN"

acces() {
    runuser -u zogmate-admin -- "$BIN" --dossier "$DATA" --origine "https://$DOMAIN" acces "$@"
}
if [ ! -f "$DATA/acces.json" ]; then
    # La clé et le QR code ne doivent s'afficher que devant leur propriétaire :
    # sans terminal, on installe le reste et l'accès se crée ensuite.
    if [ -t 0 ] && [ -t 1 ]; then acces; fi
elif [ "$MODE" = --nouvel-acces ]; then
    acces --remplacer
fi

if [ "$MODE" = --courrier ]; then
    ADRESSE="${ZOGMATE_COURRIER:-contact@zogmate.com}"
    if [ -t 0 ]; then
        printf 'Mot de passe de %s (il ne s'"'"'affiche pas) : ' "$ADRESSE"
        trap 'stty echo; exit 1' INT TERM
        stty -echo
    fi
    IFS= read -r SECRET || true
    if [ -t 0 ]; then stty echo; trap - INT TERM; echo; fi
    # Par l'entrée standard : un mot de passe dans la commande se lirait dans ps.
    printf '%s\n' "$SECRET" | runuser -u zogmate-admin -- "$BIN" --dossier "$DATA" courrier --adresse "$ADRESSE" \
        --imap "${ZOGMATE_IMAP:-mail.infomaniak.com:993}" --smtp "${ZOGMATE_SMTP:-mail.infomaniak.com:587}"
    unset SECRET
fi
# Sans boîte mail, le panel ne parle qu'à cette machine. Avec, il doit joindre
# le serveur de la boîte, dont les adresses peuvent changer.
RESEAU="IPAddressDeny=any
IPAddressAllow=localhost"
if [ -f "$DATA/courrier.json" ]; then RESEAU=""; fi

cat > /etc/systemd/system/zogmate-admin.service <<UNIT
[Unit]
Description=Panel d'administration de Zogmate
After=network-online.target zogmate-registre.service
Wants=network-online.target

[Service]
User=zogmate-admin
Group=zogmate-admin
# La clé qui donne des ordres au registre. Celle qui signe les objets reste à lui.
LoadCredential=admin.key:$KEY
ExecStart=$BIN --dossier $DATA --origine https://$DOMAIN servir --adresse 127.0.0.1:$PORT --registre 127.0.0.1:$REGISTRE --service "Registre des Sparks=$REGISTRE" --service "Site et app web=$WEB" --service "Serveur vocal=$VOCAL"
Restart=on-failure
RestartSec=3

# Durcissement : le service n'écrit que dans son dossier et, sans boîte mail,
# ne parle qu'à cette machine.
NoNewPrivileges=true
ProtectSystem=strict
ReadWritePaths=$DATA
ProtectHome=true
PrivateTmp=true
PrivateDevices=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
$RESEAU
CapabilityBoundingSet=
UMask=0077

[Install]
WantedBy=multi-user.target
UNIT

# Un outil à part, avec son propre compte : le panel garde ses droits réduits.
if [ -f "$HERE/offrir.sh" ] && [ -x /usr/local/bin/zogmate-server ]; then
    sh "$HERE/offrir.sh" installer || echo "Serveurs offerts : indisponibles dans le panel." >&2
fi

systemctl daemon-reload
systemctl enable zogmate-admin >/dev/null 2>&1
if [ -f "$DATA/acces.json" ]; then
    systemctl restart zogmate-admin
    STATE="Le panel tourne sur 127.0.0.1:$PORT et démarre avec la machine."
else
    STATE="Le panel est installé, mais pas lancé : il lui manque ton accès.
Dans TON terminal, relance : sudo sh $HERE/install-admin.sh $DOMAIN"
fi

cat <<TEXTE

$STATE

À FAIRE, une seule fois : reliez $DOMAIN au panel.

--- nginx : /etc/nginx/sites-available/$DOMAIN ---
server {
    listen 80;
    server_name $DOMAIN;
    location / {
        proxy_pass http://127.0.0.1:$PORT;
        proxy_set_header Host \$host;
        proxy_set_header X-Forwarded-For \$remote_addr;
    }
}
puis :
    sudo ln -s /etc/nginx/sites-available/$DOMAIN /etc/nginx/sites-enabled/
    sudo nginx -t && sudo systemctl reload nginx
    sudo certbot --nginx -d $DOMAIN --redirect

--- ou Caddy, dans le Caddyfile ---
$DOMAIN {
    reverse_proxy 127.0.0.1:$PORT
}

  Panel   : https://$DOMAIN/
  Journal : journalctl -u zogmate-admin -f
TEXTE

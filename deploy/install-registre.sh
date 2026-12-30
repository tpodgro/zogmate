#!/bin/sh
# Installation du registre des Sparks de Zogmate sur un VPS Linux.
#
#   sudo ./install-registre.sh
#
# Un seul registre sert toute la communauté : inutile d'installer celui-ci pour
# héberger un simple serveur. Il écoute en local ; le serveur web déjà en place
# (nginx ou Caddy) lui transmet les adresses qui commencent par /sparks/.
#
# Le script est relançable : il met à jour le programme sans toucher aux comptes.
set -eu

PORT="${ZOGMATE_REGISTRE_PORT:-8788}"
DATA=/var/lib/zogmate-registre
SAVE=/var/backups/zogmate-registre
BIN=/usr/local/bin/zogmate-registre
HERE="$(cd "$(dirname "$0")" && pwd)"

if [ "$(id -u)" -ne 0 ]; then
    echo "Lancez ce script avec sudo : sudo ./install-registre.sh" >&2
    exit 1
fi
if [ ! -f "$HERE/zogmate-registre" ]; then
    echo "Fichier zogmate-registre introuvable à côté du script." >&2
    exit 1
fi
if ! command -v systemctl >/dev/null 2>&1; then
    echo "systemd est requis." >&2
    exit 1
fi

if ! id zogmate-registre >/dev/null 2>&1; then
    useradd --system --home-dir "$DATA" --shell /usr/sbin/nologin zogmate-registre
fi
install -d -m 700 -o zogmate-registre -g zogmate-registre "$DATA"
install -d -m 700 "$SAVE"
install -m 755 "$HERE/zogmate-registre" "$BIN"

cat > /etc/systemd/system/zogmate-registre.service <<UNIT
[Unit]
Description=Registre des Sparks de Zogmate
After=network-online.target
Wants=network-online.target

[Service]
User=zogmate-registre
Group=zogmate-registre
ExecStart=$BIN servir --dossier $DATA --adresse 127.0.0.1:$PORT
Restart=on-failure
RestartSec=3
# Une connexion reste ouverte par application.
LimitNOFILE=16384

# Durcissement : le service n'écrit que dans son dossier.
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
CapabilityBoundingSet=

[Install]
WantedBy=multi-user.target
UNIT

# Une copie par jour, gardée trente jours : le journal contient tous les
# comptes, et registre.key signe tous les objets débloqués. Les captures des
# feedbacks n'y sont pas : elles pèsent lourd et s'effacent avec le compte.
cat > /etc/systemd/system/zogmate-registre-copie.service <<UNIT
[Unit]
Description=Copie du registre des Sparks

[Service]
Type=oneshot
UMask=0077
ExecStart=/bin/sh -c 'tar czf $SAVE/registre-\$\$(date +%%F).tar.gz --exclude=./captures -C $DATA . && find $SAVE -name "registre-*.tar.gz" -mtime +30 -delete'
UNIT
cat > /etc/systemd/system/zogmate-registre-copie.timer <<UNIT
[Unit]
Description=Copie quotidienne du registre des Sparks

[Timer]
OnCalendar=daily
Persistent=true

[Install]
WantedBy=timers.target
UNIT

systemctl daemon-reload
systemctl enable zogmate-registre >/dev/null 2>&1
systemctl restart zogmate-registre
systemctl enable --now zogmate-registre-copie.timer >/dev/null 2>&1

# Mise à jour : un nginx configuré avant la 0.31.0 ne transmet pas les WebSockets.
# Les soldes attendraient alors la minute suivante au lieu d'arriver en direct.
if [ -d /etc/nginx ]; then
    for conf in $(grep -rlsE "proxy_pass[[:space:]]+http://(127\.0\.0\.1|localhost):$PORT" /etc/nginx); do
        sed -n '/location[^{]*\/sparks\//,/}/p' "$conf" | grep -qi "Upgrade" && continue
        echo
        echo "À FAIRE : dans $conf, dans le bloc location /sparks/, ajoutez"
        echo "    proxy_http_version 1.1;"
        echo "    proxy_set_header Upgrade \$http_upgrade;"
        echo "    proxy_set_header Connection \$http_connection;"
        echo "puis : nginx -t && systemctl reload nginx"
    done
fi

cat <<TEXTE

Le registre tourne sur 127.0.0.1:$PORT et démarre avec la machine.
Copies quotidiennes : $SAVE (à recopier aussi hors du VPS).

À FAIRE : ajoutez ceci à votre site, puis rechargez le serveur web.

--- nginx, dans le bloc server ---
    location /sparks/ {
        access_log off;
        proxy_pass http://127.0.0.1:$PORT;
        proxy_set_header X-Forwarded-For \$remote_addr;
        # Le solde se met à jour en direct, par WebSocket.
        proxy_http_version 1.1;
        proxy_set_header Upgrade \$http_upgrade;
        proxy_set_header Connection \$http_connection;
    }

--- ou Caddy, dans le bloc du domaine, avant reverse_proxy ---
    handle /sparks/* {
        reverse_proxy 127.0.0.1:$PORT
    }

Clé publique du registre, à mettre dans assets/sparks-cle-publique.txt avant de publier
l'application (sans elle, les Sparks restent éteints) :
    sudo journalctl -u zogmate-registre | grep "clé publique"

Créer un code cadeau :
    sudo zogmate-registre code creer alpha --utilisations 100 --jours 60
    sudo zogmate-registre code creer vip --note "Tim"
Les voir, en annuler un :
    sudo zogmate-registre code liste
    sudo zogmate-registre code annuler IDENTIFIANT
TEXTE

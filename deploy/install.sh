#!/bin/sh
# Installation du serveur Zogmate sur un VPS Linux (systemd).
#
#   tar xzf zogmate-server-linux-x86_64.tar.gz && cd zogmate-server-*/ && sudo ./deploy/install.sh
#
# Le script est relançable : il met à jour le binaire sans toucher aux données.
set -eu

# Port : celui demandé, sinon celui du service déjà installé, sinon 9987.
# Une mise à jour garde donc le port choisi à la première installation.
UNIT_FILE=/etc/systemd/system/zogmate.service
OLD_PORT=""
if [ -f "$UNIT_FILE" ]; then
    OLD_PORT="$(sed -n 's/^ExecStart=.*--bind [^ ]*:\([0-9][0-9]*\).*$/\1/p' "$UNIT_FILE" | head -n 1)"
fi
PORT="${ZOGMATE_PORT:-${OLD_PORT:-9987}}"
DATA=/var/lib/zogmate
BIN=/usr/local/bin/zogmate-server
HERE="$(cd "$(dirname "$0")" && pwd)"

if [ "$(id -u)" -ne 0 ]; then
    echo "Lancez ce script avec sudo : sudo ./install.sh" >&2
    exit 1
fi
# Le binaire est à côté du script, ou un dossier au-dessus (archive des releases).
SRC="$HERE/zogmate-server"
[ -f "$SRC" ] || SRC="$HERE/../zogmate-server"
if [ ! -f "$SRC" ]; then
    echo "Binaire zogmate-server introuvable à côté du script." >&2
    exit 1
fi
if ! command -v systemctl >/dev/null 2>&1; then
    echo "systemd est requis. Sans systemd, lancez simplement ./zogmate-server (ou utilisez Docker)." >&2
    exit 1
fi

# Utilisateur système dédié, sans shell ni mot de passe.
if ! id zogmate >/dev/null 2>&1; then
    useradd --system --home-dir "$DATA" --shell /usr/sbin/nologin zogmate
fi
install -d -o zogmate -g zogmate -m 750 "$DATA"
install -m 755 "$SRC" "$BIN"

cat > "$UNIT_FILE" <<UNIT
[Unit]
Description=Serveur Zogmate
After=network-online.target
Wants=network-online.target

[Service]
User=zogmate
Group=zogmate
WorkingDirectory=$DATA
ExecStart=$BIN --no-upnp --bind 0.0.0.0:$PORT
Restart=on-failure
RestartSec=3

# Durcissement : le service ne peut écrire que dans son dossier de données.
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateTmp=true
PrivateDevices=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
ReadWritePaths=$DATA
# Fichiers créés lisibles par le seul compte du service.
UMask=0077
CapabilityBoundingSet=
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable zogmate >/dev/null 2>&1
systemctl restart zogmate
# Les serveurs offerts (offrir.sh) tournent avec le même programme.
systemctl try-restart 'zogmate-offert@*' 2>/dev/null || true

# Pare-feu : ouvre le port UDP si ufw ou firewalld est actif.
if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
    ufw allow "$PORT/udp" >/dev/null && ufw allow "$PORT/tcp" >/dev/null && echo "Pare-feu ufw : port $PORT ouvert (UDP et TCP)."
elif command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
    firewall-cmd --permanent --add-port="$PORT/udp" >/dev/null && firewall-cmd --permanent --add-port="$PORT/tcp" >/dev/null && firewall-cmd --reload >/dev/null
    echo "Pare-feu firewalld : port $PORT ouvert (UDP et TCP)."
fi

sleep 2
echo
echo "Zogmate est installé et démarre automatiquement avec la machine."
echo
journalctl -u zogmate -n 25 --no-pager -o cat 2>/dev/null | grep -E "Zogmate|Adresse|CLÉ|Empreinte" || true
echo
echo "  Configuration : $DATA/zogmate-server.toml   (puis : sudo systemctl restart zogmate)"
echo "  Journal       : journalctl -u zogmate -f"
echo "  Clé admin     : sudo journalctl -u zogmate | grep CLÉ"
echo "  Chez votre hébergeur, pensez à autoriser le port UDP $PORT dans le pare-feu du VPS."

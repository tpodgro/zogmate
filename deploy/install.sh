#!/bin/sh
# Installation du serveur ZOGSPEAK sur un VPS Linux (systemd).
#
#   tar xzf zogspeak-server-linux-x86_64.tar.gz && cd zogspeak-server && sudo ./install.sh
#
# Le script est relançable : il met à jour le binaire sans toucher aux données.
set -eu

PORT="${ZOGSPEAK_PORT:-9987}"
DATA=/var/lib/zogspeak
BIN=/usr/local/bin/zogspeak-server
HERE="$(cd "$(dirname "$0")" && pwd)"

if [ "$(id -u)" -ne 0 ]; then
    echo "Lancez ce script avec sudo : sudo ./install.sh" >&2
    exit 1
fi
if [ ! -f "$HERE/zogspeak-server" ]; then
    echo "Binaire zogspeak-server introuvable à côté du script." >&2
    exit 1
fi
if ! command -v systemctl >/dev/null 2>&1; then
    echo "systemd est requis. Sans systemd, lancez simplement ./zogspeak-server (ou utilisez Docker)." >&2
    exit 1
fi

# Utilisateur système dédié, sans shell ni mot de passe.
if ! id zogspeak >/dev/null 2>&1; then
    useradd --system --home-dir "$DATA" --shell /usr/sbin/nologin zogspeak
fi
install -d -o zogspeak -g zogspeak -m 750 "$DATA"
install -m 755 "$HERE/zogspeak-server" "$BIN"

cat > /etc/systemd/system/zogspeak.service <<UNIT
[Unit]
Description=Serveur ZOGSPEAK
After=network-online.target
Wants=network-online.target

[Service]
User=zogspeak
Group=zogspeak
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
CapabilityBoundingSet=
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable zogspeak >/dev/null 2>&1
systemctl restart zogspeak

# Pare-feu : ouvre le port UDP si ufw ou firewalld est actif.
if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
    ufw allow "$PORT/udp" >/dev/null && ufw allow "$PORT/tcp" >/dev/null && echo "Pare-feu ufw : port $PORT ouvert (UDP et TCP)."
elif command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
    firewall-cmd --permanent --add-port="$PORT/udp" >/dev/null && firewall-cmd --permanent --add-port="$PORT/tcp" >/dev/null && firewall-cmd --reload >/dev/null
    echo "Pare-feu firewalld : port $PORT ouvert (UDP et TCP)."
fi

sleep 2
echo
echo "ZOGSPEAK est installé et démarre automatiquement avec la machine."
echo
journalctl -u zogspeak -n 25 --no-pager -o cat 2>/dev/null | grep -E "ZOGSPEAK|Adresse|CLÉ|Empreinte" || true
echo
echo "  Configuration : $DATA/zogspeak-server.toml   (puis : sudo systemctl restart zogspeak)"
echo "  Journal       : journalctl -u zogspeak -f"
echo "  Clé admin     : sudo journalctl -u zogspeak | grep CLÉ"
echo "  Chez votre hébergeur, pensez à autoriser le port UDP $PORT dans le pare-feu du VPS."

#!/bin/sh
# Installation du site et de la passerelle web de Zogmate sur un VPS Linux.
#
#   tar xzf zogmate-web-linux-x86_64.tar.gz && cd zogmate-web-*
#   sudo ./install-web.sh zogmate.exemple.org
#
# La passerelle sert le site et le client web (https://domaine/app/), et relie
# les navigateurs à n'importe quel serveur Zogmate. Elle écoute en local ; le
# certificat HTTPS est fourni par Caddy (installé par ce script si les ports
# 80 et 443 sont libres) ou par le serveur web déjà en place.
#
# Le script est relançable : il met à jour le binaire et le site.
set -eu

DOMAIN="${1:-}"
PORT="${ZOGMATE_WEB_PORT:-8787}"
SITE=/var/lib/zogmate-web/site
BIN=/usr/local/bin/zogmate-web
HERE="$(cd "$(dirname "$0")" && pwd)"

if [ "$(id -u)" -ne 0 ]; then
    echo "Lancez ce script avec sudo : sudo ./install-web.sh votre.domaine" >&2
    exit 1
fi
if [ -z "$DOMAIN" ]; then
    echo "Indiquez le nom de domaine : sudo ./install-web.sh zogmate.exemple.org" >&2
    exit 1
fi
case "$DOMAIN" in
    *[!A-Za-z0-9.-]*) echo "Nom de domaine invalide : $DOMAIN" >&2; exit 1 ;;
esac
if [ ! -f "$HERE/zogmate-web" ] || [ ! -f "$HERE/site/index.html" ]; then
    echo "Fichiers zogmate-web et site/ introuvables à côté du script." >&2
    exit 1
fi
if ! command -v systemctl >/dev/null 2>&1; then
    echo "systemd est requis." >&2
    exit 1
fi

if ! id zogmate-web >/dev/null 2>&1; then
    useradd --system --home-dir /var/lib/zogmate-web --shell /usr/sbin/nologin zogmate-web
fi
install -d -m 755 /var/lib/zogmate-web
rm -rf "$SITE.nouveau"
cp -r "$HERE/site" "$SITE.nouveau"
chmod -R a+rX "$SITE.nouveau"
rm -rf "$SITE.ancien"
[ -d "$SITE" ] && mv "$SITE" "$SITE.ancien"
mv "$SITE.nouveau" "$SITE"
rm -rf "$SITE.ancien"
install -m 755 "$HERE/zogmate-web" "$BIN"

cat > /etc/systemd/system/zogmate-web.service <<UNIT
[Unit]
Description=Site et passerelle web de Zogmate
After=network-online.target
Wants=network-online.target

[Service]
User=zogmate-web
Group=zogmate-web
ExecStart=$BIN --bind 127.0.0.1:$PORT --site $SITE
Restart=on-failure
RestartSec=3

# Durcissement : le service n'écrit nulle part.
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateTmp=true
PrivateDevices=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
CapabilityBoundingSet=
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable zogmate-web >/dev/null 2>&1
systemctl restart zogmate-web

CADDY_BLOCK="$DOMAIN {
    encode zstd gzip
    reverse_proxy 127.0.0.1:$PORT
}"

NGINX_BLOCK="server {
    listen 443 ssl http2;
    server_name $DOMAIN;
    # ssl_certificate et ssl_certificate_key : ceux de votre domaine
    # (par exemple avec : certbot --nginx -d $DOMAIN)
    client_max_body_size 0;
    location / {
        proxy_pass http://127.0.0.1:$PORT;
        proxy_http_version 1.1;
        proxy_set_header Upgrade \$http_upgrade;
        proxy_set_header Connection \"upgrade\";
        proxy_set_header Host \$host;
        # Adresse réelle de chaque visiteur (limites et bannissements).
        proxy_set_header X-Forwarded-For \$remote_addr;
        proxy_read_timeout 1h;
        proxy_send_timeout 1h;
        proxy_buffering off;
        proxy_request_buffering off;
    }
}"

busy() {
    command -v ss >/dev/null 2>&1 && ss -ltn 2>/dev/null | grep -Eq "[:.]$1[[:space:]]"
}

echo
echo "La passerelle tourne sur 127.0.0.1:$PORT et démarre avec la machine."
echo

# Mise à jour : un nginx configuré avant la 0.11.1 ne transmet pas l'adresse
# des visiteurs, les serveurs les verraient tous avec celle du VPS.
if [ -d /etc/nginx ]; then
    for conf in $(grep -rlsE "proxy_pass[[:space:]]+http://(127\.0\.0\.1|localhost):$PORT" /etc/nginx); do
        grep -qi "X-Forwarded-For" "$conf" && continue
        echo "À FAIRE : dans $conf, à côté des autres proxy_set_header, ajoutez"
        echo "    proxy_set_header X-Forwarded-For \$remote_addr;"
        echo "puis : nginx -t && systemctl reload nginx"
        echo
    done
fi

if command -v caddy >/dev/null 2>&1 && [ -f /etc/caddy/Caddyfile ]; then
    if grep -q "^$DOMAIN" /etc/caddy/Caddyfile; then
        echo "Caddy connaît déjà $DOMAIN : rien à changer."
    else
        printf '\n%s\n' "$CADDY_BLOCK" >> /etc/caddy/Caddyfile
        systemctl reload caddy
        echo "Caddy : $DOMAIN ajouté à /etc/caddy/Caddyfile (certificat automatique)."
    fi
elif busy 80 || busy 443; then
    echo "Un serveur web occupe déjà les ports 80 ou 443 : ajoutez-lui ce site."
    echo
    echo "--- nginx (/etc/nginx/sites-available/$DOMAIN) ---"
    echo "$NGINX_BLOCK"
    echo
    echo "--- ou Caddy (Caddyfile) ---"
    echo "$CADDY_BLOCK"
elif command -v apt-get >/dev/null 2>&1; then
    echo "Installation de Caddy pour le certificat HTTPS..."
    apt-get update -qq && apt-get install -y -qq caddy
    printf '%s\n' "$CADDY_BLOCK" > /etc/caddy/Caddyfile
    systemctl enable caddy >/dev/null 2>&1
    systemctl restart caddy
    echo "Caddy installé : le certificat de $DOMAIN est demandé automatiquement."
else
    echo "Installez un serveur web pour le certificat HTTPS, par exemple Caddy :"
    echo "$CADDY_BLOCK"
fi

if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
    ufw allow 80/tcp >/dev/null && ufw allow 443/tcp >/dev/null && echo "Pare-feu ufw : ports 80 et 443 ouverts."
fi

echo
echo "  Le domaine $DOMAIN doit pointer (enregistrement DNS A) vers ce VPS."
echo "  Site        : https://$DOMAIN/"
echo "  Client web  : https://$DOMAIN/app/"
echo "  Journal     : journalctl -u zogmate-web -f"
echo "  Mise à jour : relancez ce script avec la nouvelle archive."

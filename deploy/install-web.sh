#!/bin/sh
# Installation du site et de la passerelle web de Zogmate sur un VPS Linux.
#
#   tar xzf zogmate-web-linux-x86_64.tar.gz && cd zogmate-web-*
#   sudo ./install-web.sh zogmate.exemple.org
#
# Ou avec un nom pour le site et un pour le client web, et une ancienne adresse
# à faire suivre :
#   sudo ./install-web.sh exemple.org --app app.exemple.org --ancien vocal.exemple.org
#
# La passerelle sert le site et le client web (https://domaine/app/), et relie
# les navigateurs à n'importe quel serveur Zogmate. Elle écoute en local ; le
# certificat HTTPS est fourni par Caddy (installé par ce script si les ports
# 80 et 443 sont libres) ou par le serveur web déjà en place.
#
# Le script est relançable : il met à jour le binaire et le site. Il retient les
# noms de domaine : « sudo ./install-web.sh » suffit pour une mise à jour.
set -eu

PORT="${ZOGMATE_WEB_PORT:-8787}"
SITE=/var/lib/zogmate-web/site
BIN=/usr/local/bin/zogmate-web
NOMS=/var/lib/zogmate-web/domaines
HERE="$(cd "$(dirname "$0")" && pwd)"

if [ "$(id -u)" -ne 0 ]; then
    echo "Lancez ce script avec sudo : sudo ./install-web.sh votre.domaine" >&2
    exit 1
fi
usage() {
    echo "Usage : sudo ./install-web.sh DOMAINE [--app DOMAINE_DU_CLIENT_WEB] [--ancien ANCIEN_DOMAINE]" >&2
    exit 1
}
DOMAIN="" APP="" OLD=""
while [ $# -gt 0 ]; do
    case "$1" in
        --app) [ $# -ge 2 ] || usage; APP="$2"; shift 2 ;;
        --ancien) [ $# -ge 2 ] || usage; OLD="$2"; shift 2 ;;
        -*) usage ;;
        *) [ -z "$DOMAIN" ] || usage; DOMAIN="$1"; shift ;;
    esac
done
# Sans options, une mise à jour garde les noms de la fois précédente.
if [ -z "$APP$OLD" ] && [ -f "$NOMS" ]; then
    read -r SITE_AVANT APP_AVANT OLD_AVANT < "$NOMS" || true
    case "$DOMAIN" in
        ""|"$SITE_AVANT"|"$APP_AVANT"|"$OLD_AVANT")
            DOMAIN="$SITE_AVANT" APP="$APP_AVANT" OLD="$OLD_AVANT" ;;
    esac
fi
[ -n "$DOMAIN" ] || usage
if [ -n "$OLD" ] && [ -z "$APP" ]; then usage; fi
for nom in "$DOMAIN" "$APP" "$OLD"; do
    case "$nom" in
        *[!A-Za-z0-9.-]*) echo "Nom de domaine invalide : $nom" >&2; exit 1 ;;
    esac
done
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
# La passerelle envoie ces copies compressées aux navigateurs qui les acceptent.
find "$SITE.nouveau" -type f \( -name '*.js' -o -name '*.css' -o -name '*.svg' \
    -o -name '*.json' -o -name '*.glsl' \) -exec gzip -9 -k -f {} +
chmod -R a+rX "$SITE.nouveau"
rm -rf "$SITE.ancien"
[ -d "$SITE" ] && mv "$SITE" "$SITE.ancien"
mv "$SITE.nouveau" "$SITE"
rm -rf "$SITE.ancien"
install -m 755 "$HERE/zogmate-web" "$BIN"

if [ -n "$APP" ]; then
    echo "$DOMAIN $APP $OLD" > "$NOMS"
else
    rm -f "$NOMS"
fi

# L'ancienne adresse ne renvoie vers les nouvelles que si elles répondent.
repond() { curl -fsS -m 10 "https://$1/healthz" 2>/dev/null | grep -qx ok; }
OPTIONS="" ATTENTE=""
if [ -n "$APP" ]; then
    OPTIONS=" --domain $DOMAIN --app-domain $APP"
    if [ -n "$OLD" ]; then
        if repond "$DOMAIN" && repond "$APP"; then
            OPTIONS="$OPTIONS --old-domain $OLD"
        else
            ATTENTE=1
        fi
    fi
fi

cat > /etc/systemd/system/zogmate-web.service <<UNIT
[Unit]
Description=Site et passerelle web de Zogmate
After=network-online.target
Wants=network-online.target

[Service]
User=zogmate-web
Group=zogmate-web
ExecStart=$BIN --bind 127.0.0.1:$PORT --site $SITE$OPTIONS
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

CADDY_NAMES="$DOMAIN" NGINX_NAMES="$DOMAIN"
if [ -n "$APP" ]; then
    CADDY_NAMES="$DOMAIN, www.$DOMAIN, $APP"
    NGINX_NAMES="$DOMAIN www.$DOMAIN $APP"
fi

CADDY_BLOCK="$CADDY_NAMES {
    encode zstd gzip
    reverse_proxy 127.0.0.1:$PORT
}"

NGINX_BLOCK="server {
    listen 80;
    server_name $NGINX_NAMES;
    # Le certificat HTTPS s'ajoute ensuite tout seul :
    # certbot --nginx$(for n in $NGINX_NAMES; do printf ' -d %s' "$n"; done)
    # Ces adresses contiennent le nom du serveur rejoint et un jeton.
    access_log off;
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
    if grep -qF "$CADDY_NAMES {" /etc/caddy/Caddyfile; then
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
if [ -n "$ATTENTE" ]; then
    echo "  À FAIRE : https://$DOMAIN/ ou https://$APP/ ne répond pas encore. $OLD marche"
    echo "  comme avant. Une fois le certificat en place, relancez : sudo ./install-web.sh"
    echo
fi
echo "  À faire pointer (enregistrement DNS A) vers ce VPS : $NGINX_NAMES"
echo "  Site        : https://$DOMAIN/"
if [ -n "$APP" ]; then
    echo "  Client web  : https://$APP/"
else
    echo "  Client web  : https://$DOMAIN/app/"
fi
echo "  Journal     : journalctl -u zogmate-web -f"
echo "  Mise à jour : relancez ce script avec la nouvelle archive."

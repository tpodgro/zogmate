#!/bin/sh
# Serveurs Zogmate prêtés à d'autres groupes, sur un VPS Linux (systemd).
#
#   sudo ./offrir.sh creer les-potes "Les potes"     crée un serveur et l'allume
#   sudo ./offrir.sh liste                           qui tourne, et ce qu'il consomme
#   sudo ./offrir.sh couper les-potes                éteint, sans rien effacer
#   sudo ./offrir.sh relancer les-potes
#   sudo ./offrir.sh exporter les-potes              archive à rendre au groupe
#   sudo ./offrir.sh supprimer les-potes --oui       met de côté, effacé sous 30 jours
#   sudo ./offrir.sh panel                           laisse le panel donner ces ordres
#
# Plafonds, au choix à la création :
#   --places 20 --fichier 25 --disque 1024 --debit 50     (Mo, Mo, Mbit/s)
#
# Chaque serveur a son compte système, son dossier et son port. Il ne lit ni les
# données des autres, ni celles de la machine. Il partage le programme installé par
# install.sh, qui le met donc à jour lui aussi.
set -eu

BIN=/usr/local/bin/zogmate-server
CONF=/etc/zogmate-offerts
DATA=/var/lib/private/zogmate-offerts
# Archives et serveurs supprimés. systemd-tmpfiles y efface ce qui a plus de 30 jours.
SAVE=/var/backups/zogmate-offerts
UNIT=/etc/systemd/system/zogmate-offert@.service
FIRST="${ZOGMATE_OFFERTS_PORT:-10110}"
LAST=$((FIRST + 39))

stop() { echo "$1" >&2; exit 1; }
usage() { sed -n '4,13s/^# \{0,1\}//p' "$0" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || stop "Lancez ce script avec sudo."
command -v systemctl >/dev/null 2>&1 || stop "systemd est requis."
VERSION="$(systemctl --version | sed -n '1s/^systemd \([0-9]*\).*/\1/p')"
[ "${VERSION:-0}" -ge 250 ] || stop "systemd 250 ou plus récent est requis."

ORDER="${1:-}"
[ -n "$ORDER" ] || usage
shift

# Le panel, par le socket : un argument par ligne, puis une ligne vide. Il ne peut
# demander que ceci, et chaque ordre vérifie ses arguments comme au terminal.
if [ "$ORDER" = ordre ]; then
    while IFS= read -r LINE && [ -n "$LINE" ] && [ $# -lt 12 ]; do set -- "$@" "$LINE"; done
    case "${1:-}" in
        etat|creer|couper|relancer|supprimer) CODE=0; "$0" "$@" 2>&1 || CODE=$? ;;
        *) echo "Ordre inconnu."; CODE=1 ;;
    esac
    echo "FIN $CODE"
    exit 0
fi

# Un ordre à la fois : deux créations simultanées prendraient le même port.
exec 9>/run/zogmate-offrir.lock
flock 9

# L'identifiant nomme le service et les dossiers : rien d'autre que ceci n'y entre.
known() {
    case "$1" in
        ""|-*|*-|*[!a-z0-9-]*) stop "Identifiant invalide : des lettres minuscules, des chiffres et des tirets." ;;
    esac
    [ "${#1}" -le 24 ] || stop "Identifiant trop long (24 caractères au plus)."
}
exists() {
    known "$1"
    [ -f "$CONF/$1.toml" ] || stop "Aucun serveur offert « $1 »."
}
port_of() { sed -n 's/^bind = ".*:\([0-9]*\)"$/\1/p' "$CONF/$1.toml"; }
limit_of() { sed -n "s/^$2 = \([0-9]*\)$/\1/p" "$CONF/$1.toml"; }
name_of() { sed -n 's/^name = "\(.*\)"$/\1/p' "$CONF/$1.toml"; }

# Le service est le même pour tous : « %i » est l'identifiant.
prepare() {
    install -d -m 700 "$CONF" "$SAVE"
    echo "d $SAVE 0700 root root 30d" > /etc/tmpfiles.d/zogmate-offerts.conf
    cat > "$UNIT" <<'SERVICE'
[Unit]
Description=Serveur Zogmate offert (%i)
After=network-online.target
Wants=network-online.target

[Service]
# Un compte à lui, et un dossier que lui seul peut ouvrir.
DynamicUser=true
# Sans ce nom, systemd donnerait le même compte à tous les serveurs offerts.
User=zog-%i
StateDirectory=zogmate-offerts/%i
StateDirectoryMode=0700
WorkingDirectory=%S/zogmate-offerts/%i
LoadCredential=serveur.toml:/etc/zogmate-offerts/%i.toml
ExecStart=/usr/local/bin/zogmate-server --no-upnp --config %d/serveur.toml
Restart=on-failure
RestartSec=5

# Ce qu'il peut prendre à la machine.
MemoryHigh=96M
MemoryMax=128M
MemorySwapMax=0
CPUQuota=50%
CPUWeight=50
IOWeight=50
TasksMax=64
LimitNOFILE=4096
LimitCORE=0
IPAccounting=true

# Il ne parle pas aux services internes de la machine, dont le registre des Sparks.
# Seule exception : le résolveur de noms de domaine.
IPAddressDeny=localhost link-local 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 fc00::/7
IPAddressAllow=127.0.0.53/32 127.0.0.54/32

UMask=0077
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateDevices=true
ProtectClock=true
ProtectHostname=true
ProtectKernelLogs=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
ProtectProc=invisible
ProcSubset=pid
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX AF_NETLINK
RestrictNamespaces=true
RestrictRealtime=true
LockPersonality=true
MemoryDenyWriteExecute=true
SystemCallArchitectures=native
SystemCallFilter=@system-service
SystemCallFilter=~@privileged @resources
CapabilityBoundingSet=

[Install]
WantedBy=multi-user.target
SERVICE
    systemctl daemon-reload
}

firewall() { # allow | delete, port
    if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
        for proto in udp tcp; do
            if [ "$1" = allow ]; then
                ufw allow "$2/$proto" >/dev/null
            else
                ufw delete allow "$2/$proto" >/dev/null 2>&1 || true
            fi
        done
    elif command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
        if [ "$1" = allow ]; then verb=add; else verb=remove; fi
        for proto in udp tcp; do
            firewall-cmd --permanent "--$verb-port=$2/$proto" >/dev/null || true
        done
        firewall-cmd --reload >/dev/null
    fi
}

free_port() {
    used="$(ss -Hlntu | awk '{ n = split($5, a, ":"); print a[n] }')"
    port=$FIRST
    while [ "$port" -le "$LAST" ]; do
        # Un serveur coupé garde son port.
        if ! echo "$used" | grep -qx "$port" && ! grep -qs "^bind = \".*:$port\"$" "$CONF"/*.toml; then
            echo "$port"
            return
        fi
        port=$((port + 1))
    done
    stop "Plus de port libre entre $FIRST et $LAST."
}

# Le journal du dernier démarrage.
lines() {
    run="$(systemctl show -p InvocationID --value "zogmate-offert@$1")"
    journalctl "_SYSTEMD_INVOCATION_ID=$run" --no-pager -o cat 2>/dev/null || true
}
# Ce qu'il faut envoyer au groupe.
welcome() {
    seen="$(lines "$1")"
    echo "  À envoyer au groupe :"
    echo "$seen" | sed -n 's/^ *Nom du serveur *: /    Serveur            : /p'
    echo "$seen" | sed -n 's/^ *CLÉ ADMINISTRATEUR[^:]*: /    Clé administrateur : /p'
}

# Une ligne par serveur, champs séparés par des tabulations. Le panel les lit
# dans cet ordre (offers.rs).
mo() { # « [not set] » quand il est éteint
    case "$1" in ""|*[!0-9]*) echo 0 ;; *) echo "$1" | awk '{ print int($1 / 1048576) }' ;; esac
}
states() {
    for f in "$CONF"/*.toml; do
        [ -f "$f" ] || break
        ID="$(basename "$f" .toml)"
        UNITE="zogmate-offert@$ID"
        DISK="$(du -sm "$DATA/$ID" 2>/dev/null | cut -f1)"
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$ID" "$(name_of "$ID")" "$(port_of "$ID")" \
            "$(systemctl is-active "$UNITE" || true)" "$(limit_of "$ID" max_clients)" \
            "$(mo "$(systemctl show -p MemoryCurrent --value "$UNITE")")" "${DISK:-0}" \
            "$(limit_of "$ID" max_storage_mb)" "$(mo "$(systemctl show -p IPEgressBytes --value "$UNITE")")"
    done
}

# Le nom et la clé s'affichent à la fin du démarrage, parfois après quelques
# secondes de recherches sur le réseau.
running() {
    tries=0
    while [ "$tries" -lt 30 ]; do
        sleep 1
        systemctl is-active --quiet "zogmate-offert@$1" || return 1
        if lines "$1" | grep -q "Serveur démarré"; then return 0; fi
        tries=$((tries + 1))
    done
}

case "$ORDER" in
creer)
    ID="${1:-}"
    NAME="${2:-}"
    known "$ID"
    [ -n "$NAME" ] || usage
    shift 2
    PLACES=20 FILE=25 DISK=1024 OUT=50
    while [ $# -gt 0 ]; do
        [ $# -ge 2 ] || usage
        # Zéro voudrait dire « sans plafond ».
        case "$2" in ""|0*|*[!0-9]*) stop "$1 attend un nombre supérieur à zéro." ;; esac
        [ "${#2}" -le 6 ] || stop "$1 : nombre trop grand."
        case "$1" in
            --places) PLACES="$2" ;;
            --fichier) FILE="$2" ;;
            --disque) DISK="$2" ;;
            --debit) OUT="$2" ;;
            *) usage ;;
        esac
        shift 2
    done
    # Une ligne de plus dans le nom changerait la configuration.
    if [ "$(printf %s "$NAME" | tr -d '\000-\037\177"\\')" != "$NAME" ]; then
        stop "Nom invalide : ni guillemet, ni barre oblique inverse, ni retour à la ligne."
    fi
    [ -x "$BIN" ] || stop "Installez d'abord le serveur : sudo ./install.sh"
    [ ! -e "$CONF/$ID.toml" ] || stop "« $ID » existe déjà."
    [ ! -e "$DATA/$ID" ] || stop "Des données restent dans $DATA/$ID : déplacez-les d'abord."
    prepare
    PORT="$(free_port)"
    (umask 077; cat > "$CONF/$ID.toml" <<TOML
# Serveur offert « $ID », créé le $(date +%F). Seul l'hébergeur lit et change ce fichier.
name = "$NAME"
motd = "Bienvenue ! Ce serveur est prêté par Zogmate pendant l'alpha."
rules = """
Ce serveur est prêté par Zogmate pendant l'alpha.
1. Rien d'illégal, pas de harcèlement.
2. Il peut être coupé s'il sert à nuire, ou s'il reste vide.
3. Un problème ? Écris à contact@zogmate.com.
"""
bind = "0.0.0.0:$PORT"
upnp = false
backups = 3
data_dir = "/var/lib/zogmate-offerts/$ID"

[limits]
max_clients = $PLACES
max_file_mb = $FILE
max_storage_mb = $DISK
max_out_mbps = $OUT
TOML
    )
    firewall allow "$PORT"
    systemctl enable --now "zogmate-offert@$ID" >/dev/null 2>&1 || true
    running "$ID" || stop "Il n'a pas démarré : journalctl -u zogmate-offert@$ID
Pour recommencer : sudo $0 supprimer $ID --oui"
    echo "« $NAME » tourne sur le port $PORT (UDP et TCP)."
    welcome "$ID"
    ;;
liste)
    states | awk -F '\t' '
        { printf "%s : « %s », port %s, %s places, %s\n", $1, $2, $3, $5, $4
          printf "    mémoire %s Mo, disque %s sur %s Mo, envoyé %s Mo depuis son démarrage\n", $6, $7, $8, $9 }
        END { if (!NR) print "Aucun serveur offert." }'
    ;;
etat) states ;;
panel)
    id zogmate-admin >/dev/null 2>&1 || stop "Installez d'abord le panel : install-admin.sh"
    # Une copie que seul root change : c'est elle que le panel déclenche.
    [ "$0" -ef /usr/local/sbin/zogmate-offrir ] || install -m 755 "$0" /usr/local/sbin/zogmate-offrir
    cat > /etc/systemd/system/zogmate-offrir.socket <<'SOCKET'
[Unit]
Description=Ordres du panel pour les serveurs Zogmate offerts

[Socket]
ListenStream=/run/zogmate-offrir.sock
SocketUser=zogmate-admin
SocketMode=0600
Accept=yes
MaxConnections=8

[Install]
WantedBy=sockets.target
SOCKET
    # La réponse porte la clé d'un serveur : elle va au panel, pas au journal.
    cat > /etc/systemd/system/zogmate-offrir@.service <<'SERVICE'
[Unit]
Description=Un ordre du panel pour les serveurs Zogmate offerts
CollectMode=inactive-or-failed

[Service]
ExecStart=/usr/local/sbin/zogmate-offrir ordre
StandardInput=socket
StandardOutput=socket
StandardError=journal
RuntimeMaxSec=120
SERVICE
    systemctl daemon-reload
    systemctl enable zogmate-offrir.socket >/dev/null 2>&1
    systemctl restart zogmate-offrir.socket
    echo "Le panel peut prêter des serveurs."
    ;;
couper)
    exists "${1:-}"
    systemctl disable --now "zogmate-offert@$1" >/dev/null 2>&1
    echo "« $1 » est coupé. Ses données restent en place."
    ;;
relancer)
    exists "${1:-}"
    prepare
    systemctl enable "zogmate-offert@$1" >/dev/null 2>&1
    systemctl restart "zogmate-offert@$1" || true
    running "$1" || stop "Il n'a pas démarré : journalctl -u zogmate-offert@$1"
    echo "« $1 » tourne."
    welcome "$1"
    ;;
exporter)
    exists "${1:-}"
    prepare
    OUT="$SAVE/$1-$(date +%F-%H%M%S).tar.gz"
    (umask 077; tar czf "$OUT" -C "$DATA" --exclude='*.part' "$1")
    echo "Archive, gardée 30 jours : $OUT"
    echo "Elle contient l'identité du serveur : ne la donne qu'à son administrateur."
    ;;
supprimer)
    exists "${1:-}"
    [ "${2:-}" = --oui ] || stop "Le serveur disparaîtra pour tous. Pour confirmer : sudo $0 supprimer $1 --oui"
    PORT="$(port_of "$1")"
    prepare
    systemctl disable --now "zogmate-offert@$1" >/dev/null 2>&1 || true
    systemctl reset-failed "zogmate-offert@$1" 2>/dev/null || true
    firewall delete "$PORT"
    OUT="$SAVE/supprime-$1-$(date +%F-%H%M%S)"
    install -d -m 700 "$OUT"
    if [ -d "$DATA/$1" ]; then mv "$DATA/$1" "$OUT/donnees"; fi
    mv "$CONF/$1.toml" "$OUT/serveur.toml"
    # Les 30 jours partent d'aujourd'hui, pas de la date des fichiers.
    find "$OUT" -exec touch -h {} +
    echo "« $1 » est supprimé. Ses données sont dans $OUT, et s'effacent dans 30 jours."
    ;;
*) usage ;;
esac

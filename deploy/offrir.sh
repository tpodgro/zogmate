#!/bin/sh
# Serveurs Zogmate prêtés à d'autres groupes, sur un VPS Linux (systemd).
#
#   sudo ./offrir.sh installer                       une fois, et à chaque mise à jour
#   sudo zogmate-offrir creer les-potes "Les potes"  crée un serveur et l'allume
#   sudo zogmate-offrir liste                        qui tourne, et ce qu'il consomme
#   sudo zogmate-offrir couper les-potes             éteint, sans rien effacer
#   sudo zogmate-offrir relancer les-potes
#   sudo zogmate-offrir places les-potes 40          change ses places, et le relance
#   sudo zogmate-offrir supprimer les-potes --oui    éteint, et efface 30 jours après
#   sudo zogmate-offrir recuperer les-potes          annule une suppression
#   sudo zogmate-offrir exporter les-potes           archive à rendre au groupe
#
# Plafonds, au choix à la création :
#   --places 20 --fichier 25 --disque 1024 --debit 50     (Mo, Mo, Mbit/s)
#
# Root ne sert qu'à installer et à exporter. Le reste tourne sous le compte
# zogmate-offrir, même lancé avec sudo. Il n'a qu'un droit sur la machine : démarrer,
# arrêter et vider les serveurs offerts, dont root garde le modèle de service.
#
# Chaque serveur a son compte, son dossier et son port. Il ne lit ni les données des
# autres, ni celles de la machine. Il partage le programme installé par install.sh,
# qui le met donc à jour lui aussi.
set -eu
# Ce que root écrit ici, lui seul le change, quel que soit le réglage de la machine.
umask 022

COMPTE=zogmate-offrir
SELF=/usr/local/bin/zogmate-offrir
BIN=/usr/local/bin/zogmate-server
# La configuration de chaque serveur. Rien de secret : chacun lit la sienne.
CONF=/var/lib/zogmate-offrir
# Ouverts dans le pare-feu à l'installation, une fois pour toutes.
FIRST=10110
LAST=10129

stop() { echo "$1" >&2; exit 1; }
usage() { sed -n '4,15s/^# \{0,1\}//p' "$0" >&2; exit 1; }

ORDER="${1:-}"
[ -n "$ORDER" ] || usage
shift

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

# --- Avec root

install_all() {
    command -v systemctl >/dev/null 2>&1 || stop "systemd est requis."
    VERSION="$(systemctl --version | sed -n '1s/^systemd \([0-9]*\).*/\1/p')"
    [ "${VERSION:-0}" -ge 250 ] || stop "systemd 250 ou plus récent est requis."
    [ -d /etc/polkit-1/rules.d ] || stop "polkit est requis : sudo apt install polkitd"
    [ -x "$BIN" ] || stop "Installez d'abord le serveur : sudo ./install.sh"

    id "$COMPTE" >/dev/null 2>&1 || useradd --system --home-dir "$CONF" --shell /usr/sbin/nologin "$COMPTE"
    install -d -m 751 -o "$COMPTE" -g "$COMPTE" "$CONF"
    install -d -m 700 -o "$COMPTE" -g "$COMPTE" "$CONF/supprimes"
    [ "$0" -ef "$SELF" ] || install -m 755 "$0" "$SELF"

    # Le seul droit du compte. Le modèle du service est à root : il choisit quels
    # serveurs tournent, jamais ce qu'ils ont le droit de faire.
    cat > /etc/polkit-1/rules.d/50-zogmate-offrir.rules <<'RULES'
polkit.addRule(function (action, subject) {
    if (subject.user === "zogmate-offrir" &&
        action.id === "org.freedesktop.systemd1.manage-units" &&
        /^zogmate-offert(-vide)?@[a-z0-9-]+\.service$/.test(action.lookup("unit")) &&
        ["start", "stop", "restart", "reset-failed"].indexOf(action.lookup("verb")) >= 0) {
        return polkit.Result.YES;
    }
});
RULES

    # Le même service pour tous : « %i » est l'identifiant.
    cat > /etc/systemd/system/zogmate-offert@.service <<'SERVICE'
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
ExecStart=/usr/local/bin/zogmate-server --no-upnp --config /var/lib/zogmate-offrir/%i.toml
Restart=on-failure
RestartSec=5
# Un journal à part : zogmate-offrir y lit le nom et la clé, sans voir celui du VPS.
LogNamespace=zogmate-offerts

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
SERVICE

    # Vide le dossier d'un serveur supprimé, sous le compte de ce serveur : il
    # n'atteint donc aucun autre dossier.
    cat > /etc/systemd/system/zogmate-offert-vide@.service <<'SERVICE'
[Unit]
Description=Efface les données du serveur Zogmate offert %i
Conflicts=zogmate-offert@%i.service

[Service]
Type=oneshot
DynamicUser=true
User=zog-%i
StateDirectory=zogmate-offerts/%i
StateDirectoryMode=0700
WorkingDirectory=%S/zogmate-offerts/%i
ExecStart=/usr/bin/find . -mindepth 1 -delete
ProtectHome=true
PrivateDevices=true
PrivateNetwork=true
CapabilityBoundingSet=
SERVICE

    cat > /etc/systemd/journald@zogmate-offerts.conf <<'JOURNAL'
[Journal]
Storage=persistent
SystemMaxUse=100M
MaxRetentionSec=30day
JOURNAL
    LOGS="/var/log/journal/$(cat /etc/machine-id).zogmate-offerts"
    install -d -m 2755 /var/log/journal
    install -d -m 2750 -g systemd-journal "$LOGS"
    cat > /etc/tmpfiles.d/zogmate-offerts.conf <<TMP
a+ $LOGS - - - - u:$COMPTE:r-x,d:u:$COMPTE:r--
d /var/backups/zogmate-offerts 0700 root root 30d
TMP
    systemd-tmpfiles --create /etc/tmpfiles.d/zogmate-offerts.conf

    # Au démarrage de la machine, rallume ceux qui n'étaient pas coupés. Chaque jour,
    # efface ceux qui sont supprimés depuis 30 jours.
    for job in reprendre menage; do
        cat > "/etc/systemd/system/zogmate-offrir-$job.service" <<SERVICE
[Unit]
Description=Serveurs Zogmate offerts ($job)
After=network-online.target polkit.service
Wants=network-online.target

[Service]
Type=oneshot
ExecStart=$SELF $job
$(confined)

[Install]
WantedBy=multi-user.target
SERVICE
    done
    cat > /etc/systemd/system/zogmate-offrir-menage.timer <<'TIMER'
[Unit]
Description=Efface les serveurs Zogmate offerts supprimés depuis 30 jours

[Timer]
OnCalendar=daily
Persistent=true

[Install]
WantedBy=timers.target
TIMER

    # Le panel, s'il est là, donne ses ordres par un socket que lui seul ouvre.
    if id zogmate-admin >/dev/null 2>&1; then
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
        cat > /etc/systemd/system/zogmate-offrir@.service <<SERVICE
[Unit]
Description=Un ordre du panel pour les serveurs Zogmate offerts
CollectMode=inactive-or-failed

[Service]
ExecStart=$SELF ordre
StandardInput=socket
StandardOutput=socket
StandardError=journal
RuntimeMaxSec=120
$(confined)
SERVICE
    fi

    systemctl daemon-reload
    systemctl enable zogmate-offrir-reprendre.service >/dev/null 2>&1
    systemctl enable --now zogmate-offrir-menage.timer >/dev/null 2>&1
    if [ -f /etc/systemd/system/zogmate-offrir.socket ]; then
        systemctl enable zogmate-offrir.socket >/dev/null 2>&1
        systemctl restart zogmate-offrir.socket
    fi
    if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q "Status: active"; then
        for proto in udp tcp; do ufw allow "$FIRST:$LAST/$proto" >/dev/null; done
    elif command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
        for proto in udp tcp; do firewall-cmd --permanent "--add-port=$FIRST-$LAST/$proto" >/dev/null; done
        firewall-cmd --reload >/dev/null
    fi
    echo "Serveurs offerts : prêts, ports $FIRST à $LAST (UDP et TCP). Aucun serveur n'est créé."
}
confined() {
    cat <<CONFINED
User=$COMPTE
Group=$COMPTE
NoNewPrivileges=true
CapabilityBoundingSet=
ProtectSystem=strict
ReadWritePaths=$CONF
ProtectHome=true
PrivateTmp=true
PrivateDevices=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictAddressFamilies=AF_UNIX AF_NETLINK
RestrictNamespaces=true
IPAddressDeny=any
UMask=0022
CONFINED
}

# Lit les données d'un serveur : seul root le peut.
export_one() {
    exists "${1:-}"
    SAVE=/var/backups/zogmate-offerts
    install -d -m 700 "$SAVE"
    OUT="$SAVE/$1-$(date +%F-%H%M%S).tar.gz"
    (umask 077; tar czf "$OUT" -C /var/lib/private/zogmate-offerts --exclude='*.part' "$1")
    echo "Archive, gardée 30 jours : $OUT"
    echo "Elle contient l'identité du serveur : ne la donne qu'à son administrateur."
}

if [ "$(id -u)" -eq 0 ]; then
    case "$ORDER" in
        installer) install_all; exit 0 ;;
        exporter) export_one "$@"; exit 0 ;;
    esac
    [ -x "$SELF" ] || stop "À installer d'abord : sudo $0 installer"
    cd /
    exec runuser -u "$COMPTE" -- "$SELF" "$ORDER" "$@"
fi
[ "$(id -un)" = "$COMPTE" ] || stop "Lancez ce script avec sudo."

# --- Sous le compte zogmate-offrir

# Le panel, par le socket : un argument par ligne, puis une ligne vide. Il ne peut
# demander que ceci, et chaque ordre vérifie ses arguments comme au terminal.
if [ "$ORDER" = ordre ]; then
    while IFS= read -r LINE && [ -n "$LINE" ] && [ $# -lt 12 ]; do set -- "$@" "$LINE"; done
    case "${1:-}" in
        etat|creer|couper|relancer|places|supprimer) CODE=0; "$SELF" "$@" 2>&1 || CODE=$? ;;
        *) echo "Ordre inconnu."; CODE=1 ;;
    esac
    echo "FIN $CODE"
    exit 0
fi

# Un ordre à la fois : deux créations simultanées prendraient le même port.
exec 9>"$CONF/.verrou"
flock 9

port_of() { sed -n 's/^bind = ".*:\([0-9]*\)"$/\1/p' "$CONF/$1.toml"; }
# Zéro voudrait dire « sans plafond ».
count() { # ce que c'est, nombre
    case "$2" in ""|0*|*[!0-9]*) stop "$1 attend un nombre supérieur à zéro." ;; esac
    [ "${#2}" -le 6 ] || stop "$1 : nombre trop grand."
}
limit_of() { sed -n "s/^$2 = \([0-9]*\)$/\1/p" "$CONF/$1.toml"; }
name_of() { sed -n 's/^name = "\(.*\)"$/\1/p' "$CONF/$1.toml"; }
unit() { # stop | restart | reset-failed, identifiant
    systemctl --no-ask-password "$1" "zogmate-offert@$2.service"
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
    journalctl --namespace=zogmate-offerts "_SYSTEMD_INVOCATION_ID=$run" --no-pager -o cat 2>/dev/null || true
}
# Ce qu'il faut envoyer au groupe.
welcome() {
    seen="$(lines "$1")"
    echo "  À envoyer au groupe :"
    echo "$seen" | sed -n 's/^ *Nom du serveur *: /    Serveur            : /p'
    echo "$seen" | sed -n 's/^ *CLÉ ADMINISTRATEUR[^:]*: /    Clé administrateur : /p'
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
failed() {
    stop "Il n'a pas démarré : sudo journalctl --namespace=zogmate-offerts -u zogmate-offert@$1"
}
light() {
    rm -f "/var/lib/zogmate-offrir/$1.coupe"
    unit restart "$1" || true
    running "$1" || failed "$1"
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
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$ID" "$(name_of "$ID")" "$(port_of "$ID")" \
            "$(systemctl is-active "$UNITE" || true)" "$(limit_of "$ID" max_clients)" \
            "$(mo "$(systemctl show -p MemoryCurrent --value "$UNITE")")" \
            "$(limit_of "$ID" max_storage_mb)" "$(mo "$(systemctl show -p IPEgressBytes --value "$UNITE")")"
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
        count "$1" "$2"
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
    # L'identifiant sert aussi de sous-domaine : il ne doit pas passer pour officiel.
    case "$ID" in
        *zogmate*|www|web|site|app|api|admin|administrateur|administration|registre|vocal|lobby|alias|mail|smtp|imap|pop|ftp|ns[0-9]*|dns|support|aide|contact|staff|moderateur|moderation|officiel|securite|compte|sparks)
            stop "« $ID » est réservé. Prenez un autre identifiant." ;;
    esac
    [ ! -e "$CONF/$ID.toml" ] || stop "« $ID » existe déjà."
    [ ! -e "$CONF/supprimes/$ID.toml" ] || stop "« $ID » a été supprimé il y a moins de 30 jours. Prenez un autre identifiant, ou : sudo zogmate-offrir recuperer $ID"
    PORT="$(free_port)"
    cat > "$CONF/$ID.toml" <<TOML
# Serveur offert « $ID », créé le $(date +%F). Seul l'hébergeur change ce fichier.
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
    light "$ID"
    echo "« $NAME » tourne sur le port $PORT (UDP et TCP)."
    welcome "$ID"
    ;;
liste)
    states | awk -F '\t' '
        { printf "%s : « %s », port %s, %s places, %s\n", $1, $2, $3, $5, $4
          printf "    mémoire %s Mo, disque plafonné à %s Mo, envoyé %s Mo depuis son démarrage\n", $6, $7, $8 }
        END { if (!NR) print "Aucun serveur offert." }'
    ;;
etat) states ;;
couper)
    exists "${1:-}"
    # Gardé éteint au prochain démarrage de la machine.
    : > "$CONF/$1.coupe"
    unit stop "$1"
    echo "« $1 » est coupé. Ses données restent en place."
    ;;
relancer)
    exists "${1:-}"
    light "$1"
    echo "« $1 » tourne."
    welcome "$1"
    ;;
places)
    exists "${1:-}"
    count places "${2:-}"
    sed "s/^max_clients = .*/max_clients = $2/" "$CONF/$1.toml" > "$CONF/.$1.nouveau"
    mv "$CONF/.$1.nouveau" "$CONF/$1.toml"
    # Un serveur coupé reste coupé. Les autres ne lisent leurs plafonds qu'au démarrage.
    [ -e "$CONF/$1.coupe" ] || light "$1"
    echo "« $1 » a maintenant $2 places."
    ;;
supprimer)
    exists "${1:-}"
    [ "${2:-}" = --oui ] || stop "Le serveur disparaîtra pour tous. Pour confirmer : sudo zogmate-offrir supprimer $1 --oui"
    unit stop "$1"
    unit reset-failed "$1" 2>/dev/null || true
    mv "$CONF/$1.toml" "$CONF/supprimes/$1.toml"
    touch "$CONF/supprimes/$1.toml"
    rm -f "/var/lib/zogmate-offrir/$1.coupe"
    echo "« $1 » est supprimé. Ses données s'effacent dans 30 jours. D'ici là : sudo zogmate-offrir recuperer $1"
    ;;
recuperer)
    known "${1:-}"
    [ -f "$CONF/supprimes/$1.toml" ] || stop "Aucun serveur « $1 » supprimé depuis moins de 30 jours."
    # Son port a pu être repris entre-temps.
    PORT="$(free_port)"
    sed "s/^bind = .*/bind = \"0.0.0.0:$PORT\"/" "$CONF/supprimes/$1.toml" > "$CONF/$1.toml"
    rm -f "/var/lib/zogmate-offrir/supprimes/$1.toml"
    light "$1"
    echo "« $1 » est de retour, sur le port $PORT."
    ;;
reprendre)
    for f in "$CONF"/*.toml; do
        [ -f "$f" ] || break
        ID="$(basename "$f" .toml)"
        [ -e "$CONF/$ID.coupe" ] || systemctl --no-ask-password --no-block start "zogmate-offert@$ID.service" || true
    done
    ;;
menage)
    find "$CONF/supprimes" -name '*.toml' -mtime +29 | while read -r f; do
        ID="$(basename "$f" .toml)"
        # En cas d'échec, on réessaie demain.
        systemctl --no-ask-password start "zogmate-offert-vide@$ID.service" || continue
        rm -f "/var/lib/zogmate-offrir/supprimes/$ID.toml"
        echo "« $ID » est effacé."
    done
    ;;
*) usage ;;
esac

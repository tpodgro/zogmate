"""Met à jour Zogmate sur son VPS sans confier root à qui lance la commande.

Deux commandes s'en servent, posées par installer.sh :

  zogmate-maj VERSION [--occupe]   remplace les programmes et le site, rien d'autre
  zogmate-maj-complet VERSION      lance aussi les scripts d'installation de la version

La première peut être permise par sudo à un compte limité. Elle ne lit aucun fichier
de ce compte, et n'exécute en root rien de ce qu'elle télécharge : les programmes ne
tournent que sous le compte de leur service. Si une version change ses scripts
d'installation, elle s'arrête avant d'avoir touché à quoi que ce soit.

La seconde donne root à la version installée : elle reste au propriétaire du VPS.
"""
import collections
import datetime
import fcntl
import filecmp
import hashlib
import http.client
import io
import json
import os
import re
import shutil
import socket
import ssl
import stat
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.request

DEPOT = "tpodgro/zogmate"
ETAT = "/var/lib/zogmate-maj"  # à root seul : version installée, scripts de référence
COPIES = "/var/backups"
PROGRAMMES = "/usr/local/bin"
UNITES = "/etc/systemd/system"
SITE = "/var/lib/zogmate-web/site"
REGISTRE = "/var/lib/zogmate-registre"
MAX_ARCHIVE = 300 << 20
MAX_CONTENU = 1 << 30
LIBRE = 5 << 30

# Dans l'ordre d'installation : archive, service, scripts que root lancerait.
PARTIES = {
    "registre": ("zogmate-registre", ["install-registre.sh"]),
    "web": ("zogmate-web", ["install-web.sh"]),
    "server": ("zogmate", ["deploy/install.sh", "deploy/offrir.sh"]),
    "admin": ("zogmate-admin", ["install-admin.sh", "offrir.sh"]),
}


class Arret(Exception):
    pass


def run(*args, **options):
    options.setdefault("stdin", subprocess.DEVNULL)
    return subprocess.run(args, capture_output=True, text=True, errors="replace", **options)


def dire(texte):
    print(f"{time.strftime('%H:%M:%S', time.gmtime())}  {texte}", flush=True)


def ordre(version):
    return tuple(int(n) for n in version.split("."))


# --- Téléchargement et contrôle


def telecharger(url, limite):
    demande = urllib.request.Request(url, headers={"User-Agent": "zogmate-maj"})
    with urllib.request.urlopen(demande, timeout=60) as reponse:
        contenu = reponse.read(limite + 1)
    if len(contenu) > limite:
        raise Arret(f"Trop gros : {url}")
    return contenu


def archive(version, partie, release):
    nom = f"zogmate-{partie}-linux-x86_64.tar.gz"
    empreinte = next((a.get("digest") for a in release["assets"] if a["name"] == nom), None)
    if not empreinte:
        raise Arret(f"{nom} manque dans la version {version}, ou n'a pas d'empreinte.")
    contenu = telecharger(f"https://github.com/{DEPOT}/releases/download/v{version}/{nom}", MAX_ARCHIVE)
    if "sha256:" + hashlib.sha256(contenu).hexdigest() != empreinte:
        raise Arret(f"{nom} ne correspond pas à l'empreinte donnée par GitHub.")
    return contenu


def deballer(contenu, racine, vers):
    """Écrit les fichiers de l'archive un par un. Ni lien, ni droit, ni propriétaire
    venus de l'archive, et rien hors de son dossier."""
    total = 0
    with tarfile.open(fileobj=io.BytesIO(contenu), mode="r:gz") as tar:
        for membre in tar:
            morceaux = membre.name.rstrip("/").split("/")
            if morceaux[0] != racine or any(m in ("", ".", "..") for m in morceaux):
                raise Arret(f"Chemin inattendu dans l'archive : {membre.name!r}")
            cible = os.path.join(vers, *morceaux[1:])
            if membre.isdir():
                os.makedirs(cible, mode=0o755, exist_ok=True)
                continue
            if not membre.isreg():
                raise Arret(f"Ni fichier ni dossier dans l'archive : {membre.name!r}")
            total += membre.size
            if total > MAX_CONTENU:
                raise Arret("Archive trop grosse une fois ouverte.")
            os.makedirs(os.path.dirname(cible), mode=0o755, exist_ok=True)
            with open(cible, "xb") as sortie:
                shutil.copyfileobj(tar.extractfile(membre), sortie)
            os.chmod(cible, 0o644)


def preparer(version, dossier):
    try:
        release = json.loads(
            telecharger(f"https://api.github.com/repos/{DEPOT}/releases/tags/v{version}", 4 << 20)
        )
    except urllib.error.HTTPError as e:
        raise Arret(f"Version {version} introuvable sur GitHub ({e.code}).")
    if release.get("draft") or release.get("prerelease"):
        raise Arret(f"La version {version} n'est pas publiée.")
    for partie in PARTIES:
        ou = os.path.join(dossier, partie)
        os.mkdir(ou, 0o755)
        deballer(archive(version, partie, release), f"zogmate-{partie}-{version}", ou)
        if not os.path.isfile(f"{ou}/zogmate-{partie}"):
            raise Arret(f"Programme zogmate-{partie} absent de l'archive.")
        os.chmod(f"{ou}/zogmate-{partie}", 0o755)
    if not os.path.isfile(f"{dossier}/web/site/index.html"):
        raise Arret("Site absent de l'archive.")


def scripts():
    for partie, (_, liste) in PARTIES.items():
        for script in liste:
            yield partie, script, f"{partie}-{os.path.basename(script)}"


def scripts_changes(dossier):
    return sorted(
        {
            os.path.basename(script)
            for partie, script, garde in scripts()
            if not os.path.isfile(f"{ETAT}/scripts/{garde}")
            or not os.path.isfile(f"{dossier}/{partie}/{script}")
            or not filecmp.cmp(f"{ETAT}/scripts/{garde}", f"{dossier}/{partie}/{script}", shallow=False)
        }
    )


def retenir(version, dossier):
    os.makedirs(f"{ETAT}/scripts", mode=0o700, exist_ok=True)
    for partie, script, garde in scripts():
        shutil.copyfile(f"{dossier}/{partie}/{script}", f"{ETAT}/scripts/{garde}")
    noter_version(version)


def version_installee():
    try:
        with open(f"{ETAT}/version") as f:
            return f.read().strip()
    except FileNotFoundError:
        return None


def noter_version(version):
    with open(f"{ETAT}/version.nouveau", "w") as f:
        f.write(version + "\n")
    os.replace(f"{ETAT}/version.nouveau", f"{ETAT}/version")


# --- État des services


def lire_du_service(chemin):
    """Un fichier que le service peut remplacer : root ne suit aucun lien, et ne lit que
    ce qui appartient au service. Sinon, il lui montrerait les secrets de la machine."""
    try:
        fichier = os.open(chemin, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    except OSError as e:
        raise Arret(f"Illisible : {chemin} ({e.strerror})")
    vu = os.fstat(fichier)
    if not stat.S_ISREG(vu.st_mode) or vu.st_uid != os.stat(os.path.dirname(chemin)).st_uid:
        os.close(fichier)
        raise Arret(f"Fichier inattendu : {chemin}")
    return os.fdopen(fichier, "rb")


def unite(service):
    with open(f"{UNITES}/{service}.service") as f:
        return f.read()


def port(service):
    motif = r"--adresse [^ ]*?:(\d+)" if service in ("zogmate-registre", "zogmate-admin") else r"--bind [^ ]*?:(\d+)"
    trouve = re.search(motif, unite(service))
    if not trouve:
        raise Arret(f"Port introuvable dans {service}.service")
    return int(trouve[1])


def mises_en_cours():
    """Tables de jeu où des Sparks sont en attente : couper les ferait perdre."""
    tables = collections.defaultdict(set)
    with lire_du_service(f"{REGISTRE}/journal.jsonl") as journal:
        for ligne in journal:
            if not ligne.endswith(b"\n"):
                break
            for evenement in json.loads(ligne)["events"]:
                if not isinstance(evenement, dict):
                    continue
                nom, v = next(iter(evenement.items()))
                table = v.get("table") if isinstance(v, dict) else None
                if nom in ("staked", "restaked", "caved"):
                    tables[table].add(v["id"])
                elif nom in ("unstaked", "conceded", "cashed"):
                    tables[table].discard(v["id"])
                elif nom in ("pot_paid", "pot_shared", "pot_refunded"):
                    tables.pop(table, None)
    return sum(1 for joueurs in tables.values() if joueurs)


def comptes():
    """Comptes, Sparks et objets, vus par le registre."""
    with lire_du_service(f"{REGISTRE}/admin.key") as f:
        cle = f.read().decode().strip()
    demande = urllib.request.Request(
        f"http://127.0.0.1:{port('zogmate-registre')}/admin", b'"overview"', {"X-Registre-Key": cle}
    )
    with urllib.request.urlopen(demande, timeout=5) as reponse:
        vu = json.load(reponse)
    return {"comptes": vu["accounts"], "Sparks": vu["held"], "objets": vu["items"]}


def personnes():
    """Humains connectés au vocal, d'après son journal : l'API cache les canaux privés."""
    lancement = run("systemctl", "show", "zogmate", "-p", "InvocationID", "--value").stdout.strip()
    if not lancement:
        return 0
    journal = run("journalctl", "_SYSTEMD_INVOCATION_ID=" + lancement, "-u", "zogmate", "-q", "--no-pager", "-o", "cat")
    presents = {}
    for ligne in journal.stdout.splitlines():
        ligne = re.sub(r"\x1b\[[0-9;]*m", "", ligne)
        qui = re.search(r"\bid=(\d+)", ligne)
        if not qui:
            continue
        if re.search(r"INFO connexion (remote|ip)=", ligne):
            presents[qui[1]] = 'client="bot"' not in ligne
        elif re.search(r"INFO .*(remote|ip)=", ligne):
            presents.pop(qui[1], None)
    return sum(presents.values())


def api_vocal():
    sans_verifier = ssl._create_unverified_context()  # certificat auto-signé, en local
    url = f"https://127.0.0.1:{port('zogmate')}/api/v1/server"
    with urllib.request.urlopen(url, timeout=5, context=sans_verifier) as reponse:
        return json.load(reponse)


def en_marche(service):
    """Actif, sans relance automatique, et son port répond."""
    numero = port(service)
    for _ in range(40):
        try:
            socket.create_connection(("127.0.0.1", numero), timeout=1).close()
            break
        except OSError:
            time.sleep(0.25)
    else:
        return False
    time.sleep(2)
    vu = run("systemctl", "show", service, "-p", "ActiveState", "-p", "NRestarts").stdout.split()
    return "ActiveState=active" in vu and "NRestarts=0" in vu


# --- Installation


def sauvegarder(version):
    if shutil.disk_usage(COPIES).free < LIBRE:
        raise Arret("Moins de 5 Go libres : rien n'est installé.")
    quand = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%d-%H%M%S")
    copie = f"{COPIES}/zogmate-avant-{version}-{quand}"
    os.mkdir(copie, 0o700)
    for nom in ("bin", "units"):
        os.mkdir(f"{copie}/{nom}", 0o700)
    for partie in PARTIES:
        shutil.copy2(f"{PROGRAMMES}/zogmate-{partie}", f"{copie}/bin/")
    for nom in os.listdir(UNITES):
        if nom.startswith("zogmate") and os.path.isfile(f"{UNITES}/{nom}"):
            shutil.copy2(f"{UNITES}/{nom}", f"{copie}/units/")
    for nom in ("zogmate-registre", "zogmate-admin", "zogmate-web", "zogmate-offrir", "zogmate"):
        if os.path.isdir(f"/var/lib/{nom}"):
            # 1 : un fichier a changé pendant la lecture, ce qui est normal en marche.
            fait = run("tar", "czf", f"{copie}/{nom}.tar.gz", "-C", "/var/lib", nom)
            if fait.returncode > 1 or run("gzip", "-t", f"{copie}/{nom}.tar.gz").returncode:
                raise Arret(f"Sauvegarde de {nom} ratée : rien n'est installé.")
    return copie


def remplacer(source, cible):
    """D'un coup : un programme en marche garde l'ancien fichier jusqu'à sa relance."""
    provisoire = f"{os.path.dirname(cible)}/.{os.path.basename(cible)}.nouveau"
    shutil.copyfile(source, provisoire)
    os.chmod(provisoire, 0o755)
    os.replace(provisoire, cible)


def echanger_site(nouveau):
    shutil.rmtree(f"{SITE}.nouveau", ignore_errors=True)
    shutil.copytree(nouveau, f"{SITE}.nouveau")
    shutil.rmtree(f"{SITE}.ancien", ignore_errors=True)
    os.rename(SITE, f"{SITE}.ancien")
    os.rename(f"{SITE}.nouveau", SITE)


def remettre_site():
    if os.path.isdir(f"{SITE}.ancien"):
        shutil.rmtree(SITE, ignore_errors=True)
        os.rename(f"{SITE}.ancien", SITE)


def relancer(service):
    run("systemctl", "reset-failed", service)
    run("systemctl", "restart", service)


def domaine_panel():
    trouve = re.search(r"--origine https://([a-z0-9.-]+)", unite("zogmate-admin"))
    if not trouve:
        raise Arret("Domaine du panel introuvable dans zogmate-admin.service")
    return trouve[1]


def script(partie, dossier):
    nom = PARTIES[partie][1][0]
    suite = [domaine_panel()] if partie == "admin" else []
    fait = run("sh", f"{dossier}/{partie}/{nom}", *suite)
    if fait.returncode:
        print(fait.stdout[-2000:], fait.stderr[-2000:], sep="\n")
    return fait.returncode == 0


def poser(partie, dossier, copie, complet):
    service = PARTIES[partie][0]
    neuf, cible = f"{dossier}/{partie}/zogmate-{partie}", f"{PROGRAMMES}/zogmate-{partie}"
    avant = comptes() if partie == "registre" else None
    lignes = b""
    if partie == "registre":
        with lire_du_service(f"{REGISTRE}/journal.jsonl") as f:
            lignes = f.read()

    if complet:
        bon = script(partie, dossier)
    else:
        bon = True
        if partie == "web":
            echanger_site(f"{dossier}/web/site")
        remplacer(neuf, cible)
        relancer(service)
        if partie == "server":
            # Les serveurs offerts tournent avec le même programme.
            run("systemctl", "try-restart", "zogmate-offert@*")
    bon = en_marche(service) and filecmp.cmp(neuf, cible, shallow=False) and bon

    if partie == "registre":
        # Un nouveau registre a pu écrire ce que l'ancien ne sait pas lire.
        with lire_du_service(f"{REGISTRE}/journal.jsonl") as f:
            intact = f.read(len(lignes)) == lignes
        if not bon or not intact:
            raise Arret(f"ÉCHEC du registre, laissé tel quel : préviens le propriétaire. Copie : {copie}")
        dire(f"registre en marche, anciennes lignes intactes : {avant} -> {comptes()}")
        return
    if bon and partie == "server":
        try:
            dire(f"version annoncée par le vocal : {api_vocal()['version']}")
        except (OSError, ValueError, KeyError, http.client.HTTPException):
            dire("l'API du vocal ne répond pas (elle peut être fermée dans ses réglages)")
    if not bon:
        if not complet and partie == "web":
            remettre_site()
        remplacer(f"{copie}/bin/zogmate-{partie}", cible)
        relancer(service)
        if partie == "server":
            run("systemctl", "try-restart", "zogmate-offert@*")
        etat = "en marche" if en_marche(service) else "TOUJOURS ARRÊTÉ"
        raise Arret(f"ÉCHEC de {service}. Ancien programme remis : {etat}. Copie : {copie}")
    if not complet and partie == "web":
        shutil.rmtree(f"{SITE}.ancien", ignore_errors=True)
    dire(f"{service} en marche")


def installer(version, complet, occupe):
    actuelle = version_installee()
    if not actuelle:
        raise Arret("Version de départ inconnue : relance installer.sh.")
    if ordre(version) < ordre(actuelle):
        raise Arret(f"La {actuelle} est installée : revenir en arrière pourrait perdre des Sparks.")
    with tempfile.TemporaryDirectory(dir=ETAT) as dossier:
        dire(f"téléchargement de la {version}")
        preparer(version, dossier)
        changes = scripts_changes(dossier)
        if changes and not complet:
            raise Arret(
                f"La {version} change ce que root installe ({', '.join(changes)}). Rien n'est installé.\n"
                f"Le propriétaire du VPS peut la relire, puis lancer : sudo zogmate-maj-complet {version}"
            )
        libre_de_couper(occupe)
        copie = sauvegarder(version)
        dire(f"copie de sécurité : {copie}")
        for partie in PARTIES:
            if partie in ("registre", "server"):
                # La sauvegarde prend du temps : quelqu'un a pu commencer une partie.
                libre_de_couper(occupe)
            if partie == "registre":
                # Dès maintenant : si la suite échoue, on reprend cette version ou une
                # plus récente, jamais un registre plus ancien.
                noter_version(version)
            poser(partie, dossier, copie, complet)
        if complet:
            retenir(version, dossier)
    dire(f"Zogmate {version} installé")


def libre_de_couper(occupe):
    tables = mises_en_cours()
    if tables:
        raise Arret(f"{tables} table(s) avec des Sparks en jeu : réessaie plus tard.")
    la = personnes()
    if la > 1 and not occupe:
        raise Arret(f"{la} personnes sont dans le vocal. Avec l'accord du propriétaire : --occupe")


def reference(version):
    """Retient les scripts de la version déjà installée, après l'avoir vérifiée."""
    with tempfile.TemporaryDirectory(dir=ETAT) as dossier:
        preparer(version, dossier)
        for partie in PARTIES:
            if not filecmp.cmp(
                f"{dossier}/{partie}/zogmate-{partie}", f"{PROGRAMMES}/zogmate-{partie}", shallow=False
            ):
                raise Arret(f"zogmate-{partie} installé n'est pas celui de la {version}.")
        retenir(version, dossier)
    dire(f"version de départ : {version}")


def main(complet):
    nom = "zogmate-maj-complet" if complet else "zogmate-maj"
    args = sys.argv[1:]
    options = {a for a in args if a.startswith("-")}
    versions = [a for a in args if not a.startswith("-")]
    connues = {"--occupe", "--reference"} if complet else {"--occupe"}
    if len(versions) != 1 or options - connues or not re.fullmatch(r"\d{1,4}(\.\d{1,4}){2}", versions[0], re.ASCII):
        sys.exit(f"Usage : sudo {nom} VERSION [--occupe]     (exemple : sudo {nom} 0.48.0)")
    if os.geteuid():
        sys.exit(f"Lance cette commande avec sudo : sudo {nom} {versions[0]}")
    os.umask(0o022)
    os.chdir("/")
    os.makedirs(ETAT, mode=0o700, exist_ok=True)
    verrou = open(f"{ETAT}/.verrou", "w")
    try:
        fcntl.flock(verrou, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        sys.exit("Une installation est déjà en cours.")
    try:
        if "--reference" in options:
            reference(versions[0])
        else:
            installer(versions[0], complet, "--occupe" in options)
    except Arret as e:
        sys.exit(str(e))
    except urllib.error.URLError as e:
        sys.exit(f"Réseau : {e}")

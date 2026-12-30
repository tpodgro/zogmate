#!/usr/bin/env python3
"""Envoie la dernière version publiée sur GitHub au Microsoft Store.

    python3 tools/store.py --essai    # dit ce qui serait fait, sans rien envoyer
    python3 tools/store.py

Lancé par .github/workflows/store.yml. Une seule version à la fois passe chez
Microsoft : tant qu'il en vérifie une, on ne touche à rien et on réessaie plus
tard. Un brouillon ouvert à la main dans Partner Center n'est jamais effacé.

Demande STORE_TENANT_ID, STORE_CLIENT_ID et STORE_CLIENT_SECRET (voir
installer/msix/STORE.md), et GITHUB_REPOSITORY.
"""

import base64
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

APP = "9PPCV5705M6T"
# Remplacés par le faux Store des essais (tools/store-essai.py).
LOGIN = os.environ.get("STORE_LOGIN", "https://login.microsoftonline.com")
API = os.environ.get("STORE_API", "https://manage.devcenter.microsoft.com")
GITHUB = os.environ.get("GITHUB_API_URL", "https://api.github.com")
PACKAGE = "Zogmate-Store.msix"
BLOCK = 4 << 20
FAILED = {
    "CommitFailed", "PreProcessingFailed", "CertificationFailed", "PublishFailed",
    "ReleaseFailed", "Canceled",
}  # fmt: skip


class Refused(Exception):
    pass


def call(method, url, body=None, headers=None):
    req = urllib.request.Request(url, data=body, method=method, headers=headers or {})
    try:
        with urllib.request.urlopen(req, timeout=300) as r:
            return r.read()
    except urllib.error.HTTPError as e:
        # L'adresse d'envoi contient une signature secrète : seul l'hôte s'affiche.
        text = e.read().decode("utf-8", "replace")[:1500]
        host = urllib.parse.urlsplit(url).netloc
        raise Refused(f"{method} {host} : {e.code} {text}") from None


def section(text, title):
    """Le contenu sous « ## title », jusqu'au titre suivant."""
    found = re.search(rf"^## {re.escape(title)}\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    if not found:
        raise SystemExit(f"STORE.md : « ## {title} » introuvable")
    return found[1]


def field(text, label):
    """Le texte d'un champ : cité, en liste, ou sur la ligne du titre."""
    found = re.search(
        rf"^\*\*{re.escape(label)}\*\*(.*?)(?=^\*\*|\Z)", text, re.M | re.S
    )
    if not found or not found[1].strip():
        raise SystemExit(f"STORE.md : champ « {label} » introuvable ou vide")
    lines = found[1].strip().splitlines()
    if lines[0].startswith(">"):
        return "\n".join(l[1:].strip() for l in lines if l.startswith(">")).strip()
    if lines[0].startswith("- "):
        return [l[2:].strip() for l in lines if l.startswith("- ")]
    return " ".join(l.strip() for l in lines).split(":", 1)[1].strip()


def listings(text):
    """Les fiches de STORE.md, par langue."""
    en = section(text, "Fiche en anglais (en-us)")
    fr = section(text, "Fiche en français (fr-fr)")
    rights = field(en, "Copyright and trademark info")
    out = {}
    for lang, page, names in (
        ("en-us", en, ("Short description", "Description", "What's new in this version",
                       "Product features", "Keywords")),
        ("fr-fr", fr, ("Description courte", "Description", "Nouveautés de cette version",
                       "Fonctionnalités", "Mots-clés")),
    ):  # fmt: skip
        short, long, news, features, words = (field(page, n) for n in names)
        sheet = {
            "shortDescription": short,
            "description": long,
            "releaseNotes": news,
            "features": features,
            "keywords": [w.strip() for w in words.split(",")],
            "copyrightAndTrademarkInfo": rights,
        }
        for name, size, most in (
            ("description", len(long), 10000),
            ("releaseNotes", len(news), 1500),
            ("features", len(features), 20),
            ("keywords", len(sheet["keywords"]), 7),
        ):
            if size > most:
                raise SystemExit(f"STORE.md, {lang} : {name} fait {size}, {most} au plus")
        out[lang] = sheet
    return out


def number(version):
    parts = [int(n) for n in re.findall(r"\d+", version)]
    return tuple((parts + [0] * 4)[:4])


def upload(url, data):
    """Par morceaux : un seul envoi est limité à 64 Mo selon la version d'Azure."""
    url = url.replace("+", "%2B")
    ids = []
    for n, at in enumerate(range(0, len(data), BLOCK)):
        ids.append(base64.b64encode(b"%06d" % n).decode())
        where = f"{url}&comp=block&blockid={urllib.parse.quote(ids[-1], safe='')}"
        for wait in (2, 8, None):
            try:
                call("PUT", where, data[at : at + BLOCK])
                break
            except (Refused, OSError):
                if wait is None:
                    raise
                time.sleep(wait)
    blocks = "".join(f"<Latest>{i}</Latest>" for i in ids)
    xml = f'<?xml version="1.0" encoding="utf-8"?><BlockList>{blocks}</BlockList>'
    call("PUT", f"{url}&comp=blocklist", xml.encode(), {"Content-Type": "application/xml"})


def main():
    trial = "--essai" in sys.argv[1:]
    keys = [os.environ.get(f"STORE_{k}", "") for k in ("TENANT_ID", "CLIENT_ID", "CLIENT_SECRET")]
    if not all(keys):
        print("::notice::L'accès au Store n'est pas réglé (voir installer/msix/STORE.md) : rien à faire.")
        return

    auth = {}
    if os.environ.get("GITHUB_TOKEN"):
        auth["Authorization"] = f"Bearer {os.environ['GITHUB_TOKEN']}"
    repo = os.environ["GITHUB_REPOSITORY"]
    release = json.loads(call("GET", f"{GITHUB}/repos/{repo}/releases/latest", headers=auth))
    tag = release["tag_name"]
    asset = next((a for a in release["assets"] if a["name"] == PACKAGE), None)
    if not asset:
        raise SystemExit(f"{tag} n'a pas de {PACKAGE}")

    tenant, client, secret = keys
    form = urllib.parse.urlencode({
        "grant_type": "client_credentials",
        "client_id": client,
        "client_secret": secret,
        "resource": "https://manage.devcenter.microsoft.com",
    }).encode()  # fmt: skip
    token = json.loads(call("POST", f"{LOGIN}/{tenant}/oauth2/token", form))["access_token"]
    base = f"{API}/v1.0/my/applications/{APP}"

    def store(method, path="", body=None):
        head = {"Authorization": f"Bearer {token}", "Content-Type": "application/json; charset=utf-8"}
        data = json.dumps(body).encode() if body is not None else (b"" if method == "POST" else None)
        answer = call(method, base + path, data, head)
        return json.loads(answer) if answer.strip() else {}

    app = store("GET")
    last = (app.get("lastPublishedApplicationSubmission") or {}).get("id")
    if not last:
        raise SystemExit("Aucune version publiée au Store : la première s'envoie à la main.")
    packages = store("GET", f"/submissions/{last}")["applicationPackages"]
    online = max((number(p["version"]) for p in packages if p.get("version")), default=(0,) * 4)
    print(f"Store : {'.'.join(map(str, online[:3]))}. GitHub : {tag}.")

    pending = (app.get("pendingApplicationSubmission") or {}).get("id")
    if pending:
        status = store("GET", f"/submissions/{pending}/status")["status"]
        if status in FAILED:
            print(f"::warning::Le dernier envoi a échoué ({status}) : à voir dans Partner Center.")
        elif status == "PendingCommit":
            print("::warning::Un brouillon est ouvert dans Partner Center : envoyez-le ou effacez-le.")
        else:
            print(f"Microsoft vérifie déjà une version ({status}) : on réessaiera.")
        return
    if number(tag) <= online:
        print("Le Store est à jour.")
        return

    # Les textes de la version envoyée, pas ceux de la prochaine.
    text = subprocess.run(
        ["git", "show", f"{tag}:installer/msix/STORE.md"],
        check=True, capture_output=True, encoding="utf-8",
    ).stdout  # fmt: skip
    sheets = listings(text)
    if trial:
        print(f"Essai : {tag} serait envoyée, avec ces nouveautés.")
        for lang, sheet in sheets.items():
            print(f"\n[{lang}]\n{sheet['releaseNotes']}")
        return

    data = call("GET", asset["browser_download_url"])
    want = (asset.get("digest") or "").removeprefix("sha256:")
    if hashlib.sha256(data).hexdigest() != want:
        raise SystemExit(f"{PACKAGE} ne correspond pas à la somme donnée par GitHub")
    name = f"Zogmate-{tag}.msix"
    box = io.BytesIO()
    with zipfile.ZipFile(box, "w", zipfile.ZIP_STORED) as z:
        z.writestr(name, data)

    draft = store("POST", "/submissions")
    path = f"/submissions/{draft['id']}"
    try:
        have = {lang.lower(): lang for lang in draft["listings"]}
        for lang, sheet in sheets.items():
            if lang not in have:
                raise SystemExit(f"La fiche {lang} n'existe pas au Store")
            draft["listings"][have[lang]]["baseListing"].update(sheet)
        for p in draft["applicationPackages"]:
            p["fileStatus"] = "PendingDelete"
        draft["applicationPackages"].append({
            "fileName": name,
            "fileStatus": "PendingUpload",
            "minimumDirectXVersion": "None",
            "minimumSystemRam": "None",
        })  # fmt: skip
        # En ligne dès que Microsoft l'accepte.
        draft["targetPublishMode"] = "Immediate"
        where = draft["fileUploadUrl"]
        store("PUT", path, draft)
        upload(where, box.getvalue())
    except BaseException:
        # Rien n'est parti : on efface notre brouillon pour pouvoir recommencer.
        store("DELETE", path)
        raise
    store("POST", f"{path}/commit")

    step = float(os.environ.get("STORE_WAIT", "20"))
    for _ in range(60):
        state = store("GET", f"{path}/status")
        if state["status"] not in ("PendingCommit", "CommitStarted"):
            break
        time.sleep(step)
    if state["status"] in FAILED:
        details = json.dumps(state.get("statusDetails"), ensure_ascii=False)
        raise SystemExit(f"Envoi refusé ({state['status']}) : {details}")
    print(f"::notice::{tag} est envoyée au Store ({state['status']}).")


if __name__ == "__main__":
    try:
        main()
    except Refused as e:
        raise SystemExit(f"::error::{e}")

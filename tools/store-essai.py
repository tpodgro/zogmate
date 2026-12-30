#!/usr/bin/env python3
"""Essaie tools/store.py contre un faux Store et un faux GitHub, sur ce PC.

    python3 tools/store-essai.py

Rien ne part chez Microsoft. À lancer après un changement de store.py ou de la
mise en page de installer/msix/STORE.md.
"""

import hashlib
import http.server
import io
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import threading
import urllib.parse
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
MSIX = os.urandom((9 << 20) + 5)
STATE = {}


class Fake(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def answer(self, body, code=200):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def handle_all(self):
        s, me = STATE, f"http://127.0.0.1:{self.server.server_port}"
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        url = urllib.parse.urlsplit(self.path)
        query = urllib.parse.parse_qs(url.query)
        what = f"{self.command} {url.path}"
        app = "/v1.0/my/applications/9PPCV5705M6T"
        if what.startswith("GET /repos/"):
            digest = "sha256:" + hashlib.sha256(MSIX).hexdigest()
            asset = {"name": "Zogmate-Store.msix", "digest": digest, "browser_download_url": me + "/msix"}
            return self.answer({"tag_name": "v9.9.0", "assets": [asset]})
        if what == "GET /msix":
            return self.answer(MSIX)
        if what == "POST /annuaire/oauth2/token":
            assert urllib.parse.parse_qs(body.decode())["client_secret"] == ["s+e&cret"]
            return self.answer({"access_token": "jeton"})
        if url.path == "/blob":
            assert query["sig"] == ["a+b="], query
            if s["upload_fails"]:
                return self.answer(b"non", 403)
            if query["comp"] == ["block"]:
                s["blocks"][query["blockid"][0]] = body
            else:
                order = re.findall(r"<Latest>(.*?)</Latest>", body.decode())
                s["blob"] = b"".join(s["blocks"][i] for i in order)
            return self.answer(b"", 201)
        assert self.headers["Authorization"] == "Bearer jeton"
        s["calls"].append(what.replace(app, ""))
        if what == f"GET {app}":
            out = {"lastPublishedApplicationSubmission": {"id": "1"}}
            if s["pending"]:
                out["pendingApplicationSubmission"] = {"id": "2"}
            return self.answer(out)
        old = {"id": "p", "fileName": "a.msix", "fileStatus": "Uploaded", "version": s["online"]}
        sheet = {"baseListing": {"title": "Zogmate", "images": ["capture"], "releaseNotes": "ancien"}}
        sub = {"id": "3", "applicationPackages": [old], "pricing": {"priceId": "Free"},
               "listings": {"en-us": sheet, "fr-FR": sheet}, "fileUploadUrl": me + "/blob?sig=a+b%3D"}  # fmt: skip
        if what == f"GET {app}/submissions/1" or what == f"POST {app}/submissions":
            return self.answer(sub)
        if what == f"GET {app}/submissions/2/status":
            return self.answer({"status": s["pending"]})
        if what == f"PUT {app}/submissions/3":
            s["sent"] = json.loads(body)
            return self.answer(sub)
        if what == f"POST {app}/submissions/3/commit":
            return self.answer({"status": "CommitStarted"}, 202)
        if what == f"GET {app}/submissions/3/status":
            s["polls"] += 1
            return self.answer({"status": "CommitStarted" if s["polls"] < 3 else s["ends"]})
        if what == f"DELETE {app}/submissions/3":
            return self.answer(b"", 204)
        self.answer({"inattendu": what}, 500)

    do_GET = do_POST = do_PUT = do_DELETE = handle_all


def run(repo, port, *args, **state):
    STATE.clear()
    STATE.update(calls=[], blocks={}, polls=0, pending=None, online="0.38.0.0", upload_fails=False, ends="PreProcessing", sent=None, blob=None)
    keys = state.pop("keys", True)
    STATE.update(state)
    me = f"http://127.0.0.1:{port}"
    env = {**os.environ, "STORE_LOGIN": me, "STORE_API": me, "GITHUB_API_URL": me, "STORE_WAIT": "0",
           "GITHUB_REPOSITORY": "moi/zogmate", "GITHUB_TOKEN": "", "NO_PROXY": "127.0.0.1", "no_proxy": "127.0.0.1",
           "STORE_TENANT_ID": "annuaire" if keys else "", "STORE_CLIENT_ID": "c", "STORE_CLIENT_SECRET": "s+e&cret"}  # fmt: skip
    r = subprocess.run([sys.executable, ROOT / "tools/store.py", *args], cwd=repo, env=env, capture_output=True, encoding="utf-8")
    out = r.stdout + r.stderr
    assert "s+e&cret" not in out and "sig=" not in out, out
    wrote = [c for c in STATE["calls"] if not c.startswith("GET")]
    return r.returncode, out, wrote


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fake)
    port = server.server_port
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory() as repo:
        sheet = pathlib.Path(repo, "installer/msix/STORE.md")
        sheet.parent.mkdir(parents=True)
        sheet.write_bytes((ROOT / "installer/msix/STORE.md").read_bytes())
        git = ["git", "-c", "user.name=essai", "-c", "user.email=essai@invalid", "-c", "commit.gpgsign=false"]
        for args in (["init", "-q"], ["add", "."], ["commit", "-qm", "essai"], ["tag", "v9.9.0"]):
            subprocess.run([*git, *args], cwd=repo, check=True)
        sheet.write_text("les textes de la version suivante", encoding="utf-8")

        code, out, wrote = run(repo, port, keys=False)
        assert code == 0 and "pas réglé" in out and not STATE["calls"], out
        code, out, wrote = run(repo, port, online="9.9.0.0")
        assert code == 0 and "à jour" in out and not wrote, out
        for status in ("Certification", "PendingCommit", "CertificationFailed"):
            code, out, wrote = run(repo, port, pending=status)
            assert code == 0 and not wrote, out
        code, out, wrote = run(repo, port, "--essai")
        assert code == 0 and "[fr-fr]" in out and not wrote, out

        code, out, wrote = run(repo, port)
        assert code == 0 and "envoyée" in out, out
        assert wrote == ["POST /submissions", "PUT /submissions/3", "POST /submissions/3/commit"], wrote
        with zipfile.ZipFile(io.BytesIO(STATE["blob"])) as z:
            assert z.namelist() == ["Zogmate-v9.9.0.msix"] and z.read(z.namelist()[0]) == MSIX
        sent = STATE["sent"]
        assert [p["fileStatus"] for p in sent["applicationPackages"]] == ["PendingDelete", "PendingUpload"]
        assert sent["pricing"] == {"priceId": "Free"}
        fr = sent["listings"]["fr-FR"]["baseListing"]
        assert fr["images"] == ["capture"] and fr["title"] == "Zogmate" and fr["releaseNotes"] != "ancien"
        assert len(fr["features"]) > 5 and len(fr["keywords"]) == 7

        code, out, wrote = run(repo, port, ends="CommitFailed")
        assert code == 1 and "CommitFailed" in out, out
        # Lent : trois tentatives avant d'abandonner et d'effacer le brouillon.
        code, out, wrote = run(repo, port, upload_fails=True)
        assert code == 1 and wrote[-1] == "DELETE /submissions/3", out
    print("Tout est bon.")


main()

#!/usr/bin/env python3
"""Marque les fichiers du site avec leur empreinte, dans docs/index.html.

La passerelle laisse les navigateurs garder scripts, styles et images une
heure. Sans marque, qui revient juste après une mise à jour voit la nouvelle
page avec les anciens fichiers. À relancer après toute modification de docs/ :

    python3 tools/site-versions.py && python3 tools/site-pages.py
"""
import hashlib
import pathlib
import re

DOCS = pathlib.Path(__file__).resolve().parent.parent / "docs"
FICHIER = re.compile(r'(?<=[" ])((?:img/(?:en/)?|lobby/)?[\w-]+\.(?:js|css|webp))(?:\?v=\w+)?(?=[" ])')


def marque(m):
    chemin = DOCS / m[1]
    if not chemin.is_file():
        return m[0]
    return f"{m[1]}?v={hashlib.sha256(chemin.read_bytes()).hexdigest()[:8]}"


page = DOCS / "index.html"
page.write_text(FICHIER.sub(marque, page.read_text(encoding="utf-8")), encoding="utf-8")

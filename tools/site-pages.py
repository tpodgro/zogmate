#!/usr/bin/env python3
"""Fabrique les pages du site tirées de docs/index.html, et son plan.

    python3 tools/site-versions.py && python3 tools/site-pages.py

docs/index.html porte les deux langues : le français dans la page, l'anglais
dans les attributs data-en. Un moteur de recherche a besoin d'une adresse par
langue, donc ce script écrit :

    docs/en/index.html                      l'accueil en anglais
    docs/alternative-teamspeak/index.html   la page de tools/site/, en français
    docs/en/teamspeak-alternative/          la même en anglais
    docs/alias/index.html                   le guide des alias, en français
    docs/en/alias/                          le même en anglais
    docs/mentions-legales/index.html        les mentions légales, en français
    docs/en/legal-notice/                   les mêmes en anglais
    docs/sitemap.xml                        le plan du site

Ne pas modifier ces fichiers à la main.
"""
import html
import pathlib
import re
from html.parser import HTMLParser

RACINE = pathlib.Path(__file__).resolve().parent.parent
DOCS = RACINE / "docs"
SITE = "https://zogmate.com/"
VIDES = {"img", "source", "br", "meta", "link", "input", "hr"}
ENTETE = re.compile(r"<!-- textes -->.*?<!-- /textes -->", re.S)

PAGES = {
    "accueil": {
        "fr": ("", None, None),
        "en": (
            "en/",
            "Zogmate: free voice chat for friends, no account, no limits",
            "Free voice chat to play and talk with friends. Create your server in one click, send an invite, and your friends join, even from their browser. No account, no ads, no seat limit.",
        ),
    },
    "teamspeak": {
        "fr": (
            "alternative-teamspeak/",
            "Alternative gratuite à TeamSpeak, sans licence ni compte : Zogmate",
            "TeamSpeak arrête ses licences gratuites pour les communautés. Zogmate est un serveur vocal gratuit, à héberger chez toi, sans licence ni nombre de places fixé.",
        ),
        "en": (
            "en/teamspeak-alternative/",
            "Free TeamSpeak alternative, no licence, no account: Zogmate",
            "TeamSpeak is ending its free community licences. Zogmate is a free voice server you host yourself, with no licence and no set number of slots.",
        ),
    },
    "alias": {
        "fr": (
            "alias/",
            "Rejoindre ton serveur avec un nom court ou ton domaine : Zogmate",
            "Donne à ton serveur vocal Zogmate une adresse facile à retenir : ton nom de domaine, avec un enregistrement DNS SRV, ou un nom court gratuit.",
        ),
        "en": (
            "en/alias/",
            "Join your server with a short name or your domain: Zogmate",
            "Give your Zogmate voice server an address people remember: your domain name, with a DNS SRV record, or a free short name.",
        ),
    },
    "mentions": {
        "fr": (
            "mentions-legales/",
            "Mentions légales : Zogmate",
            "Qui édite Zogmate, qui héberge le site, et comment nous écrire.",
        ),
        "en": (
            "en/legal-notice/",
            "Legal notice: Zogmate",
            "Who publishes Zogmate, who hosts the site, and how to write to us.",
        ),
    },
}


class Anglais(HTMLParser):
    """Relève les remplacements qui passent une page en anglais."""

    def __init__(self, source):
        super().__init__(convert_charrefs=False)
        self.source, self.pile, self.coupes = source, [], []
        self.lignes = [0]
        for ligne in source.splitlines(keepends=True):
            self.lignes.append(self.lignes[-1] + len(ligne))
        self.feed(source)
        assert not self.pile, self.pile

    def ici(self):
        ligne, colonne = self.getpos()
        return self.lignes[ligne - 1] + colonne

    def balise(self, attrs):
        debut, texte = self.ici(), self.get_starttag_text()
        a = dict(attrs)
        neuf = texte
        for cle, cible in (("data-en-alt", "alt"), ("data-en-src", "src")):
            if a.get(cle) and cible in a:
                valeur = html.escape(a[cle], quote=True)
                neuf = re.sub(rf'(?<= ){cible}="[^"]*"', lambda _: f'{cible}="{valeur}"', neuf, count=1)
        if neuf != texte:
            self.coupes.append((debut, debut + len(texte), neuf))
        return debut + len(texte), a.get("data-en")

    def handle_starttag(self, tag, attrs):
        fin, anglais = self.balise(attrs)
        if tag not in VIDES:
            self.pile.append((tag, fin, anglais))

    def handle_startendtag(self, tag, attrs):
        self.balise(attrs)

    def handle_endtag(self, tag):
        ouvert, debut, anglais = self.pile.pop()
        assert ouvert == tag, (ouvert, tag, self.getpos())
        if anglais is not None:
            self.coupes.append((debut, self.ici(), anglais))

    def page(self):
        sortie, ici = [], 0
        # Un texte anglais remplace tout ce que contenait sa balise.
        for debut, fin, neuf in sorted(self.coupes, key=lambda c: (c[0], -c[1])):
            if debut < ici:
                continue
            sortie += [self.source[ici:debut], neuf]
            ici = fin
        return "".join(sortie) + self.source[ici:]


def sans_marques(page):
    """Retire les attributs data-en, sauf ceux dont les captures se servent."""
    page = re.sub(r' data-en(?:-alt)?="[^"]*"', "", page)
    return re.sub(r'(<img\b[^>]*?) data-en-src="[^"]*"', r"\1", page)


def entete(page, langue):
    adresse, titre, description = PAGES[page][langue]
    fr, en = SITE + PAGES[page]["fr"][0], SITE + PAGES[page]["en"][0]
    e = html.escape
    return f"""<!-- textes -->
<title>{e(titre)}</title>
<meta name="description" content="{e(description)}">
<meta property="og:title" content="{e(titre)}">
<meta property="og:description" content="{e(description)}">
<meta property="og:url" content="{SITE}{adresse}">
<link rel="canonical" href="{SITE}{adresse}">
<link rel="alternate" hreflang="fr" href="{fr}">
<link rel="alternate" hreflang="en" href="{en}">
<link rel="alternate" hreflang="x-default" href="{en}">
<!-- /textes -->"""


def fabrique(source, page, langue):
    if langue == "en":
        source = Anglais(source).page()
    source = sans_marques(source)
    adresse = PAGES[page][langue][0]
    source = source.replace('<html lang="fr">', f'<html lang="{langue}">', 1)
    source = ENTETE.sub(lambda _: entete(page, langue), source, count=1)
    # Les fichiers restent à la racine : la base y ramène tous les chemins.
    source = source.replace('<meta charset="utf-8">', f'<meta charset="utf-8">\n<base href="{"../" * adresse.count("/")}">', 1)
    ids = set(re.findall(r'\bid="([^"]+)"', source))
    accueil = PAGES["accueil"][langue][0] or "./"

    def ancre(m):
        return f'href="{adresse if m[1] in ids else accueil}#{m[1]}"'

    source = re.sub(r'(?<!<use )href="#([\w-]+)"', ancre, source)
    if langue == "en":
        source = re.sub(r"""href=(["'])alternative-teamspeak/""", r"href=\1en/teamspeak-alternative/", source)
        source = re.sub(r"""href=(["'])alias/""", r"href=\1en/alias/", source)
        source = source.replace('href="mentions-legales/', 'href="en/legal-notice/')
    autre = "fr" if langue == "en" else "en"
    lien = PAGES[page][autre][0] or "./"
    source = re.sub(
        r'<a id="lang"[^>]*>[^<]*</a>',
        f'<a id="lang" class="lang" href="{lien}" hreflang="{autre}" lang="{autre}" aria-label="{"English version" if autre == "en" else "Version française"}">{autre.upper()}</a>',
        source,
        count=1,
    )
    avis = "<!-- Fait par tools/site-pages.py : ne pas modifier ici. -->"
    source = source.replace("<!DOCTYPE html>", f"<!DOCTYPE html>\n{avis}", 1)
    cible = DOCS / adresse / "index.html"
    cible.parent.mkdir(parents=True, exist_ok=True)
    cible.write_text(source, encoding="utf-8")


def main():
    accueil = (DOCS / "index.html").read_text(encoding="utf-8")
    assert ENTETE.search(accueil)
    fabrique(accueil, "accueil", "en")
    for nom, fichier in (("teamspeak", "alternative-teamspeak"), ("alias", "alias"), ("mentions", "mentions-legales")):
        corps = (RACINE / f"tools/site/{fichier}.html").read_text(encoding="utf-8")
        page = accueil[: accueil.index('<main id="top">')] + corps + accueil[accueil.index("<footer>") :]
        page = re.sub(r'<script type="application/ld\+json">.*?</script>\n', "", page, flags=re.S)
        # Le lobby animé n'est que sur l'accueil.
        page = re.sub(r'<script src="lobby/lobby\.js[^>]*></script>\n', "", page)
        for langue in ("fr", "en"):
            fabrique(page, nom, langue)
    urls = ""
    for page in PAGES.values():
        liens = "".join(f'<xhtml:link rel="alternate" hreflang="{l}" href="{SITE}{page[l][0]}"/>' for l in ("fr", "en"))
        urls += "".join(f"  <url><loc>{SITE}{page[l][0]}</loc>{liens}</url>\n" for l in ("fr", "en"))
    (DOCS / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" '
        f'xmlns:xhtml="http://www.w3.org/1999/xhtml">\n{urls}</urlset>\n',
        encoding="utf-8",
    )


main()

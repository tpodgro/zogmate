#!/usr/bin/env python3
"""Refait docs/lobby/ : le lobby animé du site, tiré de la version web.

    python3 tools/site-lobby.py      (demande Pillow)

À relancer quand le lobby, les flammes, la garde-robe ou les lieux changent.
"""
import json
import pathlib
import re
import shutil

from PIL import Image

RACINE = pathlib.Path(__file__).resolve().parent.parent
WEB, ASSETS, SORTIE = RACINE / "crates/zogmate-server/web", RACINE / "assets", RACINE / "docs/lobby"
LARGEUR = 1600
LIEUX = {"salon": "nuit", "toit": "nuit", "plage": "coucher", "chalet": "nuit"}

# Ce que l'application fournit d'habitude au lobby.
DEBUT = """// Fait par tools/site-lobby.py à partir de la version web : ne pas modifier ici.
(() => {
'use strict';
const tr = (s, ...v) => (typeof s === 'string' ? (document.documentElement.lang === 'en' && EN[s]) || s : s.reduce((a, b, i) => a + v[i - 1] + b));
const FAUX = {}, $ = (id) => (id === 'spots' ? document.getElementById('places') : FAUX[id] ||= document.createElement(id === 'screen' ? 'canvas' : 'div'));
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
const S = { me: 1, clients: new Map(), channels: new Map(), talking: new Set(), levels: new Map(), muzzled: new Set(), asleep: new Set(), afk: {}, settings: { lobbyPlace: 1 }, userVolume: {}, watching: 0 };
const myChannel = () => 1, textOnly = () => false, layScreen = () => {}, chosenScreen = () => ({ width: 0, height: 0 }), eyeOf = () => null, log = () => {};
const peopleIn = (canal) => [...S.clients.values()].filter((c) => c.channel === canal);
const earnedSkin = (qui) => [...S.clients.values()].find((c) => c.identity === qui).skin;
const lookOf = (qui) => qui, badgeColor = (nom) => BANDE.find((p) => p[1] === nom)[2];
"""


def anglais():
    """Les noms des tenues, des objets et des raretés, traduits comme dans la version web."""
    lang = dict(re.findall(r'^  \["([^"]+)", "([^"]+)"\],$', (WEB / "lang.js").read_text(), re.M))
    garde_robe = json.loads((ASSETS / "accessoires.json").read_text())
    familles = ["packs", *garde_robe["niveaux"]]
    noms = [n[0] for f in familles for n in garde_robe.get(f, [])] + [r[0] for r in garde_robe["raretes"]]
    noms += re.findall(r"\['([^']+)', (?:E_|'|\[)", (WEB / "skin.js").read_text())
    traduits = {n: lang[n] for n in noms if n in lang and lang[n] != n}
    return "const EN = " + json.dumps({"Toi": "You", "Te retourner": "Turn around", **traduits}, ensure_ascii=False, separators=(",", ":")) + ";\n"


def icones(source):
    trouve = [re.search(rf"^  {n}: '[^']*',$", source, re.M).group(0) for n in ("micOff", "headsetOff", "moon")]
    return "const ICONS = {\n" + "\n".join(trouve) + "\n};\n"


def main():
    shutil.rmtree(SORTIE, ignore_errors=True)
    SORTIE.mkdir(parents=True)
    lire = lambda n: (WEB / n).read_text().replace("'use strict';\n", "")
    code = DEBUT + anglais() + icones(lire("app.js"))
    code += "const WARDROBE = " + (ASSETS / "accessoires.json").read_text().strip() + ";\n"
    code += lire("skin.js") + lire("lobby.js") + lire("scene.js")
    # `lobby.js` se sert de constantes de `scene.js` seulement une fois lancé.
    for avant, apres in (("`lieux/${name}.webp`", "`lobby/${name}.webp`"), ("later('feu.glsl'", "later('lobby/feu.glsl'"),
                         ("later('flamme.glsl'", "later('lobby/flamme.glsl'"), ("`outils/${name}.webp`", "`lobby/outils/${name}.webp`"),
                         ('href="outils/repos.webp"', 'href="lobby/outils/repos.webp"')):
        assert avant in code, avant
        code = code.replace(avant, apres)
    # Les panneaux de l'application n'ont rien à faire ici.
    debut, fin = code.index("// Un choix parmi quelques valeurs"), code.index("// Ce que la carte graphique dessine")
    code = code[:debut] + code[fin:]
    code += (RACINE / "tools/site-lobby.js").read_text() + "})();\n"
    (SORTIE / "lobby.js").write_text(code)
    for nom in ("feu.glsl", "flamme.glsl"):
        shutil.copy(ASSETS / nom, SORTIE / nom)
    # La planche des premières images sert au repos ; la boucle d'un outil ne se
    # télécharge que quand une flamme le tient.
    shutil.copytree(ASSETS / "outils", SORTIE / "outils", ignore=shutil.ignore_patterns("plan.json"))
    plans = json.loads((ASSETS / "lieux/places.json").read_text())
    (SORTIE / "places.json").write_text(json.dumps({n: plans[n] for n in LIEUX}, separators=(",", ":")))
    for lieu, heure in LIEUX.items():
        for couche in ("", "-sieges", "-loin", "-feu"):
            nom = f"{lieu}-{heure}{couche}.webp"
            image = Image.open(ASSETS / "lieux" / nom)
            if image.width > LARGEUR:
                image = image.resize((LARGEUR, round(LARGEUR * image.height / image.width)), Image.LANCZOS)
                image.save(SORTIE / nom, quality=80, method=6)
            else:
                shutil.copy(ASSETS / "lieux" / nom, SORTIE / nom)
    print(sum(f.stat().st_size for f in SORTIE.rglob("*.webp")) // 1024, "Ko dans", SORTIE.relative_to(RACINE))


main()

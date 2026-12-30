#!/usr/bin/env python3
"""Modélise les autres salles de poker avec Blender (`bpy`) et les rend d'avance.

    python3 tools/gen-salles.py [--essai] [salle…]      (demande bpy, numpy, Pillow et Chromium)

La première salle, le salon, a ses propres images. Celles-ci gardent sa caméra, sa table
et ses places, relues dans `assets/jeux/salle.json` : le jeu se pose dessus sans rien
savoir du décor. Pour chaque salle, écrit dans `assets/jeux/` la pièce en largeur et en
hauteur (`salle-plage-large.webp`), ce que son feu éclaire (`…-feu.webp`), ses gradins
(`gradins-plage-large.webp`), une petite image pour la choisir (`salle-plage-mini.webp`),
et dans `salles.json` son feu, ses lueurs, leur couleur et celle de l'ombre sous mes cartes.
"""
import importlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from volume import *  # noqa: E402,F403

cartes, gradins = importlib.import_module("gen-cartes"), importlib.import_module("gen-gradins")
ICI = Path(__file__).resolve().parent.parent / "assets/jeux"
ESSAI = "--essai" in sys.argv
TAS = Path("/tmp/salles")
FEU = (0, 9.6, 0.25)
alea = random.Random(7)


# --- Ce que toutes les salles partagent ---------------------------------------------------
def page(svg, w, h, nom):
    """Un dessin SVG, rendu par Chromium."""
    TAS.mkdir(exist_ok=True)
    source, image = TAS / f"{nom}.html", TAS / f"{nom}.png"
    source.write_text(f'<style>*{{margin:0}}svg{{display:block}}</style><svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{svg}</svg>')
    chromium = os.environ.get("CHROMIUM") or shutil.which("chromium") or "/opt/pw-browsers/chromium"
    flags = ["--headless", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--default-background-color=00000000", f"--window-size={w},{h}"]
    subprocess.run([chromium, *flags, f"--screenshot={image}", source.as_uri()], check=True, capture_output=True, timeout=120)
    return image


def imprime(image, demi, rough=0.8, bump=0.0, grain=60.0, metal=0.0, vernis=0.0, glow=0.0):
    """Une matière qui porte cette image, posée à plat sur `±demi` autour de la table."""
    m = mat("#ffffff", rough, metal, bump=bump, grain=grain, vernis=vernis).copy()
    nt = m.node_tree
    b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    geo, pt, im = nt.nodes.new("ShaderNodeNewGeometry"), nt.nodes.new("ShaderNodeMapping"), nt.nodes.new("ShaderNodeTexImage")
    im.image, im.extension = bpy.data.images.load(str(image)), "EXTEND"
    pt.inputs["Location"].default_value = (0.5, 0.5, 0)
    pt.inputs["Scale"].default_value = (0.5 / demi[0], 0.5 / demi[1], 1)
    nt.links.new(geo.outputs["Position"], pt.inputs[0])
    nt.links.new(pt.outputs[0], im.inputs[0])
    nt.links.new(im.outputs[0], b.inputs["Base Color"])
    if glow:
        nt.links.new(im.outputs[0], b.inputs["Emission Color"])
        b.inputs["Emission Strength"].default_value = glow
    return m


def signes(a, b, combien, taille, encre, k=100):
    """Les quatre signes, à la suite, le long d'un ovale de demi-axes `a` et `b`."""
    r, long_ = min(a, b), abs(a - b)
    tour_ = math.tau * r + 4 * long_
    out = ""
    for i in range(combien):
        d = (i + 0.5) / combien * tour_
        # En haut, à droite, en bas, à gauche, sur un ovale couché.
        if d < 2 * long_:
            x, y, t = -long_ + d, -r, 0
        elif d < 2 * long_ + math.pi * r:
            t = (d - 2 * long_) / r
            x, y = long_ + r * math.sin(t), -r * math.cos(t)
        elif d < 4 * long_ + math.pi * r:
            x, y, t = long_ - (d - 2 * long_ - math.pi * r), r, math.pi
        else:
            t = math.pi + (d - 4 * long_ - math.pi * r) / r
            x, y = -long_ + r * math.sin(t), -r * math.cos(t)
        if b > a:
            x, y, t = -y, x, t + math.pi / 2
        # Le pied vers la table ou vers soi : on les lit tous depuis sa place.
        out += f'<g transform="translate({x * k:.1f} {y * k:.1f})">{cartes.suit(i % 4, 0, 0, taille * k, encre, encre)}</g>'
    return out


def ovale(a, b, k=100, **style):
    r = min(a, b)
    attrs = " ".join(f'{n.replace("_", "-")}="{v}"' for n, v in style.items())
    return f'<rect x="{-a * k}" y="{-b * k}" width="{2 * a * k}" height="{2 * b * k}" rx="{r * k}" {attrs}/>'


def drap(a, b, c, nom):
    """Le tapis de la table : le fond, le dessin, le filet."""
    k = 200
    rayons = "".join(
        f'<path transform="rotate({i * 15})" d="M-{0.035 * k} -{1.02 * k}L0 -{(1.95 if i % 2 else 1.6) * k}L{0.035 * k} -{1.02 * k}z" fill="{c[1]}"/>' for i in range(24)
    )
    visage = f'<g transform="translate({-0.8 * k} {-0.86 * k}) scale({1.6 * k / 400})"><path d="{cartes.BODY}" fill="{c[1]}"/><path d="M92 229L184 239C184 307.6 92 307.6 92 229zM216 239L308 229C308 307.6 216 307.6 216 239z" fill="{c[0]}"/></g>'
    svg = f'<defs><radialGradient id="g" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="{max(a, b) * k}"><stop offset="0" stop-color="{c[3]}"/><stop offset="1" stop-color="{c[0]}"/></radialGradient></defs>'
    svg += f'<g transform="translate({a * k} {b * k})"><rect x="{-a * k}" y="{-b * k}" width="{2 * a * k}" height="{2 * b * k}" fill="url(#g)"/>'
    svg += rayons + visage
    svg += ovale(a - 1.26, b - 1.26, k, fill="none", stroke=c[2], stroke_width=7) + ovale(a - 1.34, b - 1.34, k, fill="none", stroke=c[2], stroke_width=3)
    svg += signes(a - 0.96, b - 0.96, 20 if a > b else 16, 0.25, c[1], k) + "</g>"
    return page(svg, round(2 * a * k), round(2 * b * k), nom)


def bague(profil, m, ou=None, cotes=48, lisse=True):
    """Comme `tour`, mais creuse : le profil se referme sur lui-même."""
    n = len(profil)
    v = [(math.cos(i / cotes * math.tau) * r, math.sin(i / cotes * math.tau) * r, z) for r, z in profil for i in range(cotes)]
    f = [[j * cotes + i, j * cotes + (i + 1) % cotes, (j + 1) % n * cotes + (i + 1) % cotes, (j + 1) % n * cotes + i] for j in range(n) for i in range(cotes)]
    return objet(v, f, m, ou, lisse)


def stade(a, b, retrait, n=40):
    """Le contour de la table, rentré de `retrait`."""
    r, long_ = min(a, b), abs(a - b)
    out = []
    for q in range(4):
        for i in range(n):
            t = (q + i / (n - 1)) * math.pi / 2
            c, s = math.cos(t), math.sin(t)
            sx, sy = (1 if q in (0, 3) else -1), (1 if q < 2 else -1)
            q_ = ((r - retrait) * c + (long_ * sx if a > b else 0), (r - retrait) * s + (long_ * sy if b > a else 0))
            # Deux quarts qui se touchent partagent leur point.
            if not out or math.dist(q_, out[-1]) > 1e-6:
                out.append(q_)
    return out[:-1] if math.dist(out[0], out[-1]) < 1e-6 else out


def anneau(profil, m, a, b, ferme=False, lisse=True, z=0.0):
    """Une moulure qui fait le tour de la table. `profil` : son retrait et sa hauteur."""
    v, f, n = [], [], len(stade(a, b, 0))
    for retrait, h in profil:
        v += [(x, y, h + z) for x, y in stade(a, b, retrait)]
    rangs = len(profil)
    for j in range(rangs if ferme else rangs - 1):
        for i in range(n):
            k, l = (i + 1) % n, (j + 1) % rangs
            f.append([j * n + i, j * n + k, l * n + k, l * n + i])
    return objet(v, f, m, lisse=lisse)


def filet(m, a, b, retrait, z, r=0.03):
    return anneau([(retrait + r * math.cos(t), z + r * math.sin(t)) for t in (i / 8 * math.tau for i in range(8))], m, a, b, True)


def dalle(m, a, b, z, bas=None):
    """Un plateau de la forme de la table."""
    n = len(stade(a, b, 0))
    v = [(x, y, z) for x, y in stade(a, b, 0)]
    f = [list(range(n))]
    if bas is not None:
        v += [(x, y, bas) for x, y in stade(a, b, 0)]
        f += [[i, i + n, (i + 1) % n + n, (i + 1) % n] for i in range(n)]
    return objet(v, f, m)


def table(plan, d, nom):
    """La table. `d` : ses couleurs."""
    a, b, _ = plan["table"]
    cuir = mat(d["cuir"], d.get("poli", 0.38), d.get("cuir_metal", 0.0), bump=0.05, grain=40, vernis=0.25)
    bois, metal = mat(d["bois"], 0.4, d.get("bois_metal", 0.0), bump=0.08, grain=5, vernis=0.4), mat(d["metal"], 0.25, 0.9)
    anneau([(0.62, 1.31), (0.6, 1.37), (0.5, 1.43), (0.36, 1.45), (0.2, 1.43), (0.08, 1.35), (0.02, 1.24), (0.04, 1.12), (0.1, 1.04)], cuir, a, b)
    anneau([(0.1, 1.06), (0.14, 0.98), (0.22, 0.72), (0.4, 0.56), (0.7, 0.5)], bois, a, b)
    dalle(bois, a - 1.3, b - 1.3, 0.6, 0.0)
    anneau([(1.1, 0.0), (1.1, 0.16), (1.3, 0.2)], bois, a, b, lisse=False)
    fil = mat(d["fil"], 0.4, glow=d["neon"]) if d.get("neon") else metal
    filet(fil, a, b, 0.62, 1.35, 0.028)
    filet(fil, a, b, 0.09, 1.045, 0.032)
    # Le tapis ne vaut que sur le dessus : son image couvre la table entière.
    dalle(imprime(drap(a, b, d["drap"], f"{nom}-drap"), (a, b), 0.85, bump=0.04, grain=90, glow=d.get("drap_glow", 0)), a - 0.6, b - 0.6, 1.33)
    for sx in (-1, 1):
        for sy in (-1, 1):
            r = min(a, b) - 0.36
            x, y = (sx * (a - b) * 0.98, sy * r) if a > b else (sx * r, sy * (b - a) * 0.98)
            bague([(0.15, 1.44), (0.2, 1.45), (0.22, 1.475), (0.2, 1.5), (0.15, 1.49)], metal, place(x, y, 0), 32)
            tour([(0.01, 1.492), (0.14, 1.494)], mat("#120a0c", 0.8), place(x, y, 0), 32, False)
    # Un tabouret par place, sauf à la mienne : elle est sous mes cartes.
    for p in plan["places"][1:]:
        tabouret(p["siege"], d)


def tabouret(siege, d):
    x, y, z = siege
    ou = place(x, y, z)
    tissu, liser, pied = mat(d["tissu"], 0.5, bump=0.05, grain=26), mat(d["liser"], 0.35, 0.6), mat(d["pied"], 0.25, 0.9)
    bas = mat(d["fil"], 0.4, glow=d["neon"]) if d.get("neon") else liser
    r = 0.82
    tour([(0.02, -0.34), (0.86 * r, -0.34), (0.98 * r, -0.28), (r, -0.17), (0.95 * r, -0.07), (0.72 * r, -0.015), (0.35 * r, 0.0), (0.02, -0.02)], tissu, ou, 56)
    for h, w in ((-0.3, 0.965), (-0.09, 0.97)):
        bague([(w * r - 0.03, h - 0.02), (w * r + 0.02, h - 0.01), (w * r + 0.02, h + 0.02), (w * r - 0.03, h + 0.03)], bas if h < -0.2 else liser, ou, 56)
    for n in range(5):
        t = n * math.pi / 5
        c, s = math.cos(t), math.sin(t)
        ligne = [(0.95 * r, -0.05), (0.72 * r, 0.012), (0.35 * r, 0.026), (0.0, 0.016)]
        tuyau(liser, [(-q * c, -q * s, h) for q, h in ligne] + [(q * c, q * s, h) for q, h in ligne[-2::-1]], 0.014, ou)
    boule(liser, 0, 0, 0.01, 0.055, (1, 1, 0.6), ou=ou)
    tour([(0.02, -z), (0.5, -z), (0.5, -z + 0.05), (0.14, -z + 0.12), (0.12, -0.36), (0.45, -0.33)], pied, ou, 40)


def rond_de_tapis(plan, c, combien, nom, rough=0.9, metal=0.0):
    """Le tapis de sol, sous la table et les tabourets : bord, bande, fond, filet, signes."""
    a, b, _ = plan["table"]
    a, b, k = a + 3.45, b + 3.3, 110
    svg = f'<g transform="translate({a * k} {b * k})">' + ovale(a, b, k, fill=c[0])
    svg += ovale(a - 0.18, b - 0.18, k, fill=c[1], stroke=c[3], stroke_width=11)
    svg += ovale(a - 1.3, b - 1.3, k, fill=c[2], stroke=c[3], stroke_width=11)
    svg += ovale(a - 2.45, b - 2.45, k, fill=c[0], stroke=c[4], stroke_width=9)
    svg += signes(a - 0.74, b - 0.74, combien, 0.62, c[3], k) + signes(a - 1.88, b - 1.88, combien - 8, 0.62, c[4], k) + "</g>"
    m = imprime(page(svg, round(2 * a * k), round(2 * b * k), nom), (a, b), rough, bump=0.1, grain=50, metal=metal)
    dalle(m, a, b, 0.05, 0.0)


def trace(d, taille, fin=10):
    """Un tracé SVG simple (M, L, C, H, z), en points centrés, hauteur `taille`."""
    mots = re.findall(r"[MLCHz]|-?\d+\.?\d*", d)
    tours, i, ordre, p = [], 0, "", (0, 0)
    while i < len(mots):
        if mots[i].isalpha():
            ordre = mots[i]
            i += 1
            if ordre == "z":
                continue
            if ordre == "M":
                tours.append([])
        n = {"M": 2, "L": 2, "H": 1, "C": 6}[ordre]
        q = [float(v) for v in mots[i:i + n]]
        i += n
        if ordre == "C":
            for s in range(1, fin + 1):
                t, u = s / fin, 1 - s / fin
                tours[-1].append(tuple(u ** 3 * p[e] + 3 * u * u * t * q[e] + 3 * u * t * t * q[2 + e] + t ** 3 * q[4 + e] for e in (0, 1)))
            p = (q[4], q[5])
        else:
            p = (q[0], p[1]) if ordre == "H" else (q[0], q[1])
            tours[-1].append(p)
    return tours


FLAMME = [cartes.BODY]
YEUX = ["M92 229L184 239C184 307.6 92 307.6 92 229z", "M216 239L308 229C308 307.6 216 307.6 216 239z"]
COEUR = ["M50 98C20 76 3 58 3 37C3 22 14 12 27 12C31 12 34 13 37 14C41 11 43 6 42 1C52 3 59 9 62 16C66 13 70 12 74 12C87 12 97 22 97 37C97 58 80 76 50 98z"]
CARREAU = ["M50 1C56 20 72 38 90 50C72 62 56 80 50 99C44 80 28 62 10 50C28 38 44 20 50 1z"]


def forme(chemins, h, cote=100):
    """Ces tracés, debout et centrés, hauts d'environ `h`."""
    return [[((x / cote - 0.5) * h, (0.5 - y / cote) * h) for x, y in t] for d in chemins for t in trace(d, h)]


def neon(m, chemins, h, ou, cote=100, r=0.05):
    for t in forme(chemins, h, cote):
        c = bpy.data.curves.new("n", "CURVE")
        c.dimensions, c.bevel_depth, c.bevel_resolution = "3D", r, 3
        s = c.splines.new("POLY")
        s.points.add(len(t) - 1)
        for i, (x, z) in enumerate(t):
            s.points[i].co = (x, 0, z, 1)
        s.use_cyclic_u = True
        c.materials.append(m)
        o = bpy.data.objects.new("n", c)
        bpy.context.scene.collection.objects.link(o)
        o.matrix_world = ou


def jetons(x, y, z, couleurs, n):
    for i in range(n):
        ou = place(x + alea.uniform(-0.02, 0.02), y + alea.uniform(-0.02, 0.02), z + i * 0.075, rz=alea.random())
        m = mat(couleurs[i % len(couleurs)], 0.45)
        tour([(0.02, 0), (0.19, 0), (0.2, 0.01), (0.2, 0.055), (0.19, 0.068), (0.02, 0.068)], m, ou, 24, False)
        for t in range(6):
            q = t / 6 * math.tau
            l = Lot(ou)
            l.pave(mat("#fff2dc", 0.5), math.cos(q) * 0.185, math.sin(q) * 0.185, 0.008, 0.04, 0.05, 0.053, rz=q)
            l.pose(0)


def buches(ou, m, bout, n=5):
    for i in range(n):
        t = i / n * math.pi + 0.3
        c, s = math.cos(t), math.sin(t)
        tuyau(m, [(-c * 0.62, -s * 0.62, 0.12 + 0.05 * i), (c * 0.62, s * 0.62, 0.16 + 0.05 * i)], 0.11, ou)


def flamme_debout(m, x, y, z, h):
    """Une petite flamme immobile : bougie ou torche."""
    boule(m, x, y, z + h * 0.45, h * 0.3, (0.75, 0.75, 1.7), fin=16)


def ciel_degrade(bas, haut, force):
    """Un ciel qui change du bas vers le haut : il se voit surtout dans les reflets."""
    nt = bpy.context.scene.world.node_tree
    fond = next(n for n in nt.nodes if n.type == "BACKGROUND")
    co, sep, rp = nt.nodes.new("ShaderNodeTexCoord"), nt.nodes.new("ShaderNodeSeparateXYZ"), nt.nodes.new("ShaderNodeValToRGB")
    e = rp.color_ramp.elements
    e[0].color, e[1].color, e[1].position = lin(bas), lin(haut), 0.55
    nt.links.new(co.outputs["Generated"], sep.inputs[0])
    nt.links.new(sep.outputs["Z"], rp.inputs[0])
    nt.links.new(rp.outputs[0], fond.inputs[0])
    fond.inputs[1].default_value = force


def guirlande(a, b, creux, n, lueurs, verre):
    a, b = Vector(a), Vector(b)
    pts = [a.lerp(b, t / 14) - Vector((0, 0, creux * 4 * (t / 14) * (1 - t / 14))) for t in range(15)]
    tuyau(mat("#1a1418", 0.7), pts, 0.018)
    for i in range(n):
        t = (i + 0.5) / n
        p = a.lerp(b, t) - Vector((0, 0, creux * 4 * t * (1 - t) + 0.13))
        boule(verre, *p, 0.09, fin=16)
        lueurs.append([round(q, 3) for q in p])


# --- La plage au coucher du soleil --------------------------------------------------------
def plage(plan, lueurs):
    ciel_degrade("#ff9a5c", "#5a74c8", 0.75)
    lampe((-14, 16, 9), "#ffb070", 4.6, math.radians(3), "SUN", cible=(0, 0, 0))
    lampe((3, -9, 12), "#c9b4ff", 700, sorte="AREA", taille=9, cible=(0, 1, 0))

    def rive(x):
        return 11.6 + 0.8 * math.sin(x * 0.33 + 0.6) + 0.3 * math.sin(x * 0.9)

    def sol(x, y):
        d = rive(x) - y
        pente = 0.0 if d > 2.4 else -0.13 * (2.4 - d)
        # Des rides de vent, sauf sous le plancher.
        loin = min(1.0, max(0.0, (math.hypot(x / 1.35, y) - 6.0) / 2))
        return pente + loin * (0.05 * math.sin(x * 1.1 + 1.6 * math.sin(y * 0.6)) + 0.035 * math.sin(y * 2.1 + x * 0.7))

    n = 220
    pts = [(-26 + 52 * i / n, -9 + 32 * j / n) for j in range(n + 1) for i in range(n + 1)]
    v = [(x, y, sol(x, y) - 0.03) for x, y in pts]
    f = [[j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i] for j in range(n) for i in range(n)]
    sable = degrade("#a8683c", "#f0c288", -0.38, -0.08, 0.95, bump=0.25, grain=14, objet=False)
    objet(v, f, sable, lisse=True)
    # La mer : claire au bord, profonde au loin, avec ses vagues et leur écume.
    eau = mat("#1fa0a8", 0.12, bump=0.0).copy()
    nt = eau.node_tree
    b = next(q for q in nt.nodes if q.type == "BSDF_PRINCIPLED")
    geo, sep, rg, rp = (nt.nodes.new(q) for q in ("ShaderNodeNewGeometry", "ShaderNodeSeparateXYZ", "ShaderNodeMapRange", "ShaderNodeValToRGB"))
    rg.inputs["From Min"].default_value, rg.inputs["From Max"].default_value = 11, 48
    e = rp.color_ramp.elements
    e[0].color, e[1].color = lin("#5fd6c4"), lin("#0f3f78")
    e.new(0.22).color = lin("#1fa3b0")
    ondes, bu = nt.nodes.new("ShaderNodeTexNoise"), nt.nodes.new("ShaderNodeBump")
    etire = nt.nodes.new("ShaderNodeMapping")
    etire.inputs["Scale"].default_value = (0.35, 1.1, 1)
    ondes.inputs["Scale"].default_value, ondes.inputs["Detail"].default_value = 1.5, 6
    bu.inputs["Strength"].default_value, bu.inputs["Distance"].default_value = 0.55, 0.5
    for x, y in ((geo.outputs["Position"], sep.inputs[0]), (sep.outputs["Y"], rg.inputs[0]), (rg.outputs[0], rp.inputs[0]), (rp.outputs[0], b.inputs["Base Color"]), (geo.outputs["Position"], etire.inputs[0]), (etire.outputs[0], ondes.inputs[0]), (ondes.outputs[0], bu.inputs["Height"]), (bu.outputs[0], b.inputs["Normal"])):
        nt.links.new(x, y)
    objet([(-140, 9, -0.2), (140, 9, -0.2), (140, 260, -0.2), (-140, 260, -0.2)], [(0, 1, 2, 3)], eau)
    ecume = mat("#fff4e6", 0.8)
    for dist, larg in ((0.75, 0.3), (2.3, 0.18), (4.4, 0.14), (7.5, 0.16)):
        v, f = [], []
        for i in range(1201):
            x = -30 + i * 0.05
            y = rive(x) + dist + 0.22 * math.sin(x * 1.3 + dist * 3) + 0.1 * math.sin(x * 3.1)
            w = larg * max(0.0, 0.25 + 0.6 * math.sin(x * 0.8 + dist * 2) + 0.45 * math.sin(x * 2.1 + dist)) if dist > 1 else larg * (0.85 + 0.3 * math.sin(x * 1.7))
            # Nette devant, dentelée derrière ; là où elle se perd, elle plonge sous l'eau.
            w2 = w * (0.75 + 0.45 * math.sin(x * 6.3 + dist) + 0.3 * math.sin(x * 14.7))
            v += [(x, y - w, -0.21), (x, y, -0.21 + min(0.06, w * 0.5)), (x, y + w2, -0.21)]
            if i:
                k = i * 3
                f += [[k - 3, k, k + 1, k - 2], [k - 2, k + 1, k + 2, k - 1]]
        objet(v, f, ecume, lisse=True)

    # Un plancher de bois flotté, sous la table et les tabourets.
    a, b_, _ = plan["table"]
    a, b_ = a + 2.75, b_ + 2.35
    r, long_ = min(a, b_), abs(a - b_)
    planches = [mat(c, 0.7, bump=0.22, grain=7, autre=d) for c, d in (("#a8713f", "#8a562c"), ("#b98350", "#96622f"), ("#9c6638", "#7d4c26"), ("#c08c58", "#a06c3a"))]
    lot, w = Lot(), 0.44
    y = -b_ + w / 2
    while y < b_:
        # La moitié de la corde, à cette hauteur de l'ovale.
        h = abs(y) if a > b_ else max(0.0, abs(y) - long_)
        demi = math.sqrt(max(0.0, r * r - h * h)) + (long_ if a > b_ else 0)
        x = -demi
        while x < demi - 0.05:
            l = min(alea.uniform(2.2, 4.6), demi - x)
            lot.pave(alea.choice(planches), x + l / 2, y, 0.0, l - 0.03, w - 0.035, 0.1 + alea.uniform(0, 0.012))
            x += l
        y += w
    lot.pose(0.015)
    corde = mat("#d9b57c", 0.9, bump=0.3, grain=30)
    filet(corde, a, b_, -0.02, 0.1, 0.075)

    # Le feu de camp dans son cercle de pierres.
    pierre = [mat(c, 0.9, bump=0.4, grain=5) for c in ("#7b6a66", "#8f7d74", "#695a5a")]
    for i in range(13):
        t = i / 13 * math.tau
        boule(alea.choice(pierre), math.cos(t) * 1.12, 9.6 + math.sin(t) * 1.0, 0.12, alea.uniform(0.24, 0.32), (1, 0.85, 0.75), rz=t, fin=14)
    tour([(0.02, 0.05), (1.0, 0.03)], mat("#2b1a16", 1.0, bump=0.4, grain=12), place(0, 9.6, 0), 32)
    buches(place(0, 9.6, 0), mat("#5b3420", 0.85, bump=0.35, grain=9), None)
    lampe((0, 9.4, 0.9), "#ff7a2a", 300, 0.4).name = "feu"

    # Les palmiers penchés au-dessus de l'eau.
    tronc, palme = mat("#8f6540", 0.85, bump=0.3, grain=8, autre="#6e4a2c"), [mat(c, 0.55) for c in ("#2f8a4a", "#3f9f4e", "#23703f")]
    noix = mat("#5c3519", 0.6, bump=0.2)

    def palmier(x, y, dx, dy, h, graine):
        r_ = random.Random(graine)
        pts = [Vector((x + dx * t ** 1.8, y + dy * t ** 1.8, h * t - 0.2)) for t in (i / 9 for i in range(10))]
        tuyau(tronc, pts, 0.3, bout=0.17, fin=12)
        for i in range(1, 22):
            t = i / 22
            p = Vector((x + dx * t ** 1.8, y + dy * t ** 1.8, h * t - 0.2))
            bague([(0.31 - 0.13 * t, 0), (0.35 - 0.13 * t, 0.07), (0.3 - 0.13 * t, 0.1)], tronc, Matrix.Translation(p), 18)
        cime = pts[-1]
        for i in range(4):
            boule(noix, cime.x + 0.24 * math.cos(i * 1.7), cime.y + 0.24 * math.sin(i * 1.7), cime.z - 0.16, 0.16, fin=16)
        for i in range(13):
            t = i / 13 * math.tau + r_.uniform(-0.15, 0.15)
            long__, leve = r_.uniform(2.5, 3.1), r_.uniform(0.25, 0.95)
            c, s = math.cos(t), math.sin(t)
            axe = [cime + Vector((c * long__ * u, s * long__ * u, leve * 2.0 * u - (1.6 + leve) * u * u * 1.3)) for u in (k / 16 for k in range(17))]
            v, f = [], []
            for k in range(1, 17):
                p, q = axe[k], axe[k - 1]
                u = k / 16
                larg = 0.62 * math.sin(math.pi * min(1, u * 0.86 + 0.1)) + 0.04
                cote = Vector((-s, c, 0))
                sens = (p - q).normalized()
                for g in (-1, 1):
                    m_ = len(v)
                    pointe = q + cote * g * larg + sens * 0.3 - Vector((0, 0, larg * 0.42))
                    v += [q, p, pointe]
                    f.append([m_, m_ + 1, m_ + 2])
            objet(v, f, palme[i % 3])
            tuyau(palme[2], axe[::4], 0.035, bout=0.01)

    palmier(-6.6, 10.4, 1.9, 1.5, 4.0, 1)
    palmier(-9.6, 8.6, -0.6, 2.2, 4.9, 2)
    palmier(7.6, 10.2, -1.3, 1.9, 3.7, 3)
    palmier(10.2, 8.4, 0.4, 1.8, 4.8, 5)

    # Des torches, allumées pour de bon par le jeu.
    bambou, flamme = mat("#c79a4e", 0.5, bump=0.1, grain=9), mat("#ffc061", 0.4, glow=9)
    for x, y, h in ((-3.5, 9.7, 2.3), (3.5, 9.7, 2.3), (-8.4, -0.4, 1.9), (8.4, -0.4, 1.9)):
        tuyau(bambou, [(x, y, -0.1), (x + 0.04, y, h)], 0.07)
        for i in range(1, 5):
            bague([(0.075, 0), (0.095, 0.03), (0.075, 0.06)], bambou, place(x, y, i * h / 5), 16)
        tour([(0.05, 0), (0.17, 0.32), (0.21, 0.38), (0.16, 0.36), (0.05, 0.3)], mat("#7a4a22", 0.7, bump=0.4, grain=20), place(x + 0.04, y, h - 0.05), 20)
        flamme_debout(flamme, x + 0.04, y, h + 0.26, 0.38)
        lampe((x, y - 0.25, h + 0.6), "#ff9440", 60, 0.2).name = "feu"
        lueurs.append([x + 0.04, y, h + 0.45])

    # Des planches de surf plantées dans le sable.
    def surf(x, y, rz, penche, c1, c2):
        profil = [(math.sin(math.pi * (t ** 0.8)) ** 0.75 * 0.42, t * 3.1) for t in (i / 24 for i in range(25))]
        contour = [(-w, z) for w, z in profil] + [(w, z) for w, z in profil[-2:0:-1]]
        ou = place(x, y, -0.35, ry=penche, rz=rz)
        plaque(mat(c1, 0.22, vernis=0.6), [contour], 0.07, ou, 0.03)
        bande = [(-w * 0.3, z) for w, z in profil[2:-2]] + [(w * 0.3, z) for w, z in profil[-3:1:-1]]
        plaque(mat(c2, 0.25, vernis=0.6), [bande], 0.09, ou, 0.022)

    surf(5.0, 9.4, -0.25, 0.1, "#ff5a36", "#fff1d8")
    surf(5.95, 9.2, -0.4, 0.17, "#ffc24a", "#e8481c")
    # Une paillote et son comptoir, à gauche.
    lot = Lot(place(-5.2, 9.1, 0, rz=0.28))
    lot.pave(planches[1], 0, 0, 0, 1.9, 0.7, 0.95)
    for i in range(8):
        lot.pave(planches[i % 4], -0.84 + i * 0.24, -0.37, 0.02, 0.21, 0.05, 0.9)
    lot.pave(planches[3], 0, -0.05, 0.95, 2.15, 0.95, 0.09)
    lot.pose(0.02)
    ou = place(-5.2, 9.1, 0, rz=0.28)
    for x, c in ((-0.7, "#ff7a3c"), (-0.35, "#ffd04a"), (0.55, "#f0486a")):
        verre = tour([(0.03, 0), (0.12, 0), (0.03, 0.04), (0.03, 0.12), (0.13, 0.25), (0.14, 0.42), (0.02, 0.4)], mat(c, 0.12, vernis=0.8), ou @ place(x, -0.15, 1.04), 24)
        tour([(0.02, 0), (0.26, 0.0), (0.02, 0.09)], mat("#ff5a7a" if x < 0 else "#4ab8d8", 0.6), ou @ place(x + 0.08, -0.15, 1.6, ry=0.3), 10, False)
        tuyau(bambou, [(x + 0.02, -0.15, 1.3), (x + 0.09, -0.15, 1.66)], 0.01, ou)
    boule(mat("#e0a832", 0.7, bump=0.6, grain=16), -5.0, 9.05, 1.3, 0.17, (1, 1, 1.45), fin=20)
    for i in range(7):
        t = i / 7 * math.tau
        tuyau(palme[0], [(-5.0, 9.05, 1.5), (-5.0 + math.cos(t) * 0.1, 9.05 + math.sin(t) * 0.1, 1.72), (-5.0 + math.cos(t) * 0.22, 9.05 + math.sin(t) * 0.22, 1.78)], 0.035, bout=0.004)

    # Coquillages, étoiles de mer, noix de coco et un ballon.
    etoile = mat("#ef6a4a", 0.8, bump=0.4, grain=22)
    for x, y, r_ in ((-8.9, 1.6, 0.36), (8.0, 6.3, 0.3), (-3.0, 7.9, 0.24), (8.9, -2.6, 0.3), (2.1, 11.3, 0.22)):
        for i in range(5):
            t = i / 5 * math.tau + x
            z = sol(x, y) + 0.05
            tuyau(etoile, [(x, y, z + 0.02), (x + math.cos(t) * r_, y + math.sin(t) * r_, z)], r_ * 0.3, bout=r_ * 0.06)
    for x, y in ((6.3, 7.8), (6.75, 8.0), (-7.4, 7.6)):
        boule(noix, x, y, sol(x, y) + 0.2, 0.24, (1, 1, 1.1), fin=20)
    coquille = mat("#ffe3d0", 0.4, vernis=0.4)
    for i in range(26):
        x, y = alea.uniform(-10, 10), alea.uniform(6.8, 11.2)
        if abs(x) > 1.8:
            boule(coquille, x, y, sol(x, y) + 0.02, alea.uniform(0.05, 0.1), (1, 0.8, 0.5), rz=x, fin=10)
    for i, c in enumerate(("#ff502b", "#fff3df", "#2f9c86", "#fff3df", "#f2b84b", "#fff3df")):
        t0, t1 = i / 6 * math.tau, (i + 1) / 6 * math.tau
        v, f = [], []
        for j in range(13):
            p = j / 12 * math.pi
            for k in range(7):
                t = t0 + (t1 - t0) * k / 6
                v.append((math.sin(p) * math.cos(t) * 0.46, math.sin(p) * math.sin(t) * 0.46, math.cos(p) * 0.46))
        for j in range(12):
            for k in range(6):
                f.append([j * 7 + k, j * 7 + k + 1, (j + 1) * 7 + k + 1, (j + 1) * 7 + k])
        objet(v, f, mat(c, 0.35, vernis=0.4), place(3.2, 8.0, 0.42, rx=0.6, ry=0.4), True)
    # Un voilier, au large.
    coque = Lot(place(4.4, 19.5, -0.25, rz=-0.25, k=0.62))
    coque.faces(mat("#7a3a22", 0.5), [(-1.6, 0, 0.7), (-1.1, 0, 0), (1.0, 0, 0), (1.9, 0, 0.8), (-1.5, 0.5, 0.7), (-1.0, 0.3, 0), (0.9, 0.3, 0), (-1.5, -0.5, 0.7), (-1.0, -0.3, 0), (0.9, -0.3, 0)], [[7, 8, 9, 3], [4, 5, 6, 3], [7, 3, 4]])
    coque.pave(bambou, 0.1, 0, 0.5, 0.08, 0.08, 4.2)
    coque.faces(mat("#fff0dc", 0.8), [(0.0, 0, 1.0), (0.0, 0, 4.6), (-1.7, 0.1, 1.0), (0.25, 0, 0.95), (0.25, 0, 4.2), (1.75, 0.1, 1.05)], [[0, 1, 2], [3, 4, 5]])
    coque.pose(0)
    guirlande((-5.4, 10.6, 4.1), (0.0, 12.2, 5.0), 0.5, 8, lueurs, mat("#ffd58a", 0.4, glow=7))
    guirlande((0.0, 12.2, 5.0), (6.6, 10.8, 3.8), 0.5, 9, lueurs, mat("#ffd58a", 0.4, glow=7))


def lumieres_plage():
    ciel("#c98a90", 0.6)
    lampe((-14, 16, 9), "#ffb070", 4.6, math.radians(3), "SUN", cible=(0, 0, 0))
    lampe((3, -9, 12), "#c9b4ff", 700, sorte="AREA", taille=9, cible=(0, 1, 0))


PLAGE = dict(
    decor=plage,
    lumieres=lumieres_plage,
    table=dict(cuir="#8a5228", bois="#7a4420", metal="#e8b355", fil="#e8b355", tissu="#1f9fae", liser="#f3d9a0", pied="#d29a45", drap=("#c8402a", "#f28a5c", "#ffd98a", "#d9523a")),
    halo="#ffb866",
    ombre="#2a1418",
    gradins=("#8a562c", "#a8713f", "#b98350", "#c99a62", "#3a2214", "#e8c070", "#1f9fae", "#f3d9a0"),
)

# --- Le toit, au-dessus de la ville la nuit -------------------------------------------------
def facade(teinte, lumiere, part, seed):
    """Un immeuble de nuit : des fenêtres allumées au hasard, noyées au loin dans la brume."""
    m = bpy.data.materials.new("facade")
    m.use_nodes = True
    nt = m.node_tree
    N, L = nt.nodes, nt.links
    b = next(q for q in N if q.type == "BSDF_PRINCIPLED")
    b.inputs["Base Color"].default_value, b.inputs["Roughness"].default_value = lin(teinte), 0.5
    geo, sep, nor, sn = N.new("ShaderNodeNewGeometry"), N.new("ShaderNodeSeparateXYZ"), N.new("ShaderNodeVectorMath"), N.new("ShaderNodeSeparateXYZ")
    L.new(geo.outputs["Position"], sep.inputs[0])
    nor.operation = "ABSOLUTE"
    L.new(geo.outputs["Normal"], nor.inputs[0])
    L.new(nor.outputs[0], sn.inputs[0])

    def calcul(op, x, y=None):
        n = N.new("ShaderNodeMath")
        n.operation = op
        for i, q in enumerate((x, y)):
            if q is None:
                continue
            if isinstance(q, (int, float)):
                n.inputs[i].default_value = q
            else:
                L.new(q, n.inputs[i])
        return n.outputs[0]

    # Le long de la façade, x ou y selon le côté.
    cote = calcul("ADD", calcul("MULTIPLY", sep.outputs["X"], calcul("GREATER_THAN", sn.outputs["Y"], 0.5)), calcul("MULTIPLY", sep.outputs["Y"], calcul("GREATER_THAN", sn.outputs["X"], 0.5)))
    u, v = calcul("DIVIDE", cote, 0.95), calcul("DIVIDE", sep.outputs["Z"], 1.25)
    dedans = calcul("MULTIPLY", calcul("LESS_THAN", calcul("ABSOLUTE", calcul("SUBTRACT", calcul("FRACT", u), 0.5)), 0.33), calcul("LESS_THAN", calcul("ABSOLUTE", calcul("SUBTRACT", calcul("FRACT", v), 0.5)), 0.3))
    case, alea_ = N.new("ShaderNodeCombineXYZ"), N.new("ShaderNodeTexWhiteNoise")
    L.new(calcul("FLOOR", u), case.inputs[0])
    L.new(calcul("FLOOR", v), case.inputs[1])
    case.inputs[2].default_value = seed
    L.new(case.outputs[0], alea_.inputs["Vector"])
    allume = calcul("MULTIPLY", dedans, calcul("LESS_THAN", alea_.outputs["Value"], part))
    mur = calcul("LESS_THAN", sn.outputs["Z"], 0.5)
    teintes = N.new("ShaderNodeValToRGB")
    e = teintes.color_ramp.elements
    teintes.color_ramp.interpolation = "CONSTANT"
    e[0].color, e[1].position, e[1].color = lin(lumiere), 0.6, lin("#ffe2b0")
    e.new(0.85).color = lin("#8fd0ff")
    couleur = N.new("ShaderNodeSeparateColor")
    L.new(alea_.outputs["Color"], couleur.inputs[0])
    L.new(couleur.outputs[1], teintes.inputs[0])
    L.new(teintes.outputs[0], b.inputs["Emission Color"])
    L.new(calcul("MULTIPLY", calcul("MULTIPLY", allume, mur), 1.5), b.inputs["Emission Strength"])
    # La brume violette de la ville.
    cam, brume, mele = N.new("ShaderNodeCameraData"), N.new("ShaderNodeEmission"), N.new("ShaderNodeMixShader")
    brume.inputs[0].default_value, brume.inputs[1].default_value = lin("#3a2260"), 0.7
    L.new(calcul("MINIMUM", calcul("DIVIDE", cam.outputs["View Z Depth"], 210), 0.8), mele.inputs[0])
    L.new(b.outputs[0], mele.inputs[1])
    L.new(brume.outputs[0], mele.inputs[2])
    L.new(mele.outputs[0], next(q for q in N if q.type == "OUTPUT_MATERIAL").inputs[0])
    return m


def lumieres_toit():
    ciel("#3a2a78", 0.5)
    lampe((-6, -4, 11), "#8f8cff", 900, sorte="AREA", taille=6, cible=(0, 1, 0))
    lampe((0, 1, 8), "#ffc890", 620, sorte="AREA", taille=4, cible=(0, 0, 0))
    lampe((-6.6, 9.4, 3.4), "#ff4fa0", 260, 0.6)
    lampe((6.6, 9.4, 3.4), "#35d6ff", 240, 0.6)


def toit(plan, lueurs):
    lumieres_toit()
    # La terrasse : de grandes dalles sombres et leurs joints.
    dalles = [mat(c, 0.28, bump=0.05, grain=5, autre=d) for c, d in (("#2a2740", "#332f4c"), ("#302c48", "#282540"), ("#262338", "#2f2b45"))]
    lot = Lot()
    lot.pave(mat("#141220", 0.8), 0, 1.5, -0.4, 30, 21.4, 0.36)
    for i in range(-9, 9):
        for j in range(-6, 8):
            lot.pave(alea.choice(dalles), i * 1.55 + 0.77, j * 1.55 + 0.35, -0.08, 1.5, 1.5, 0.08)
    lot.pose(0.02)
    rond_de_tapis(plan, ("#1c1436", "#4b1f63", "#2a1a50", "#f2a64b", "#ff5a9a"), 40, f"toit-{len(plan['places'])}-{plan['taille'][0]}")
    # Le garde-corps : du verre, une main courante et un filet de néon.
    acier, verre = mat("#c9c6d8", 0.25, 0.9), mat("#bcd4ff", 0.03, verre=1.0)
    rose, bleu, orange = mat("#ff3f94", 0.4, glow=7), mat("#2fd0ff", 0.4, glow=6), mat("#ff6a2e", 0.4, glow=6)
    lot = Lot()
    lot.pave(dalles[0], 0, 11.55, -0.3, 30, 0.7, 0.62)
    lot.pave(rose, 0, 11.18, 0.1, 30, 0.03, 0.06)
    for i in range(-7, 8):
        lot.pave(acier, i * 2 + 1, 11.55, 0.3, 0.09, 0.09, 1.0)
    lot.pave(acier, 0, 11.55, 1.28, 30, 0.14, 0.08)
    lot.pose(0.015)
    # La ville : des rues lumineuses et des tours, plus bas que nous.
    sol = -62
    rue = mat("#1a1026", 0.6)
    objet([(-260, 14, sol), (260, 14, sol), (260, 420, sol), (-260, 420, sol)], [(0, 1, 2, 3)], rue)
    feux = [mat("#ffb052", 0.5, glow=5), mat("#ff5a3a", 0.5, glow=4), mat("#fff0d0", 0.5, glow=5)]
    murs = [facade(*q) for q in (("#1b1836", "#ffc46a", 0.3, 1), ("#241a44", "#ff9d5c", 0.2, 2), ("#161a38", "#ffd890", 0.4, 3), ("#2a1c40", "#ff7ab0", 0.16, 4))]
    lot, traits = Lot(), Lot()
    pas = 15
    for i in range(-13, 14):
        for j in range(0, 20):
            x, y = i * pas + pas / 2, 24 + j * pas
            loin = max(0.0, 1 - math.hypot(x, y - 60) / 260)
            h = alea.uniform(12, 30) + 26 * loin * alea.random() ** 1.6
            if j < 2:
                h = min(h, 34 + 6 * abs(i + 0.5))
            h = min(h, 62 - 13 + min(8, abs(i + 0.5) * 1.2))
            w, d = alea.uniform(7.5, 11), alea.uniform(7.5, 11)
            m = alea.choice(murs)
            lot.pave(m, x, y, sol, w, d, h)
            if alea.random() < 0.6:
                k = alea.uniform(0.45, 0.75)
                lot.pave(m, x, y, sol + h, w * k, d * k, alea.uniform(2, 6))
            else:
                lot.pave(acier, x + w * 0.2, y, sol + h, 1.6, 1.6, 1.2)
            if alea.random() < 0.22:
                lot.pave(alea.choice([rose, bleu, orange]), x, y - d / 2 - 0.1, sol + h - 3, w * 0.7, 0.2, 1.1)
            if alea.random() < 0.14:
                lot.pave(acier, x, y, sol + h, 0.25, 0.25, 10)
                boule(mat("#ff3030", 0.4, glow=12), x, y, sol + h + 10, 0.45, fin=10)
        for j in range(0, 170):
            for c in (-1, 1):
                if alea.random() < 0.7:
                    traits.pave(feux[1 if c > 0 else 2], i * pas + c * 1.1, 16 + j * 1.8 + alea.random(), sol + 0.2, 0.5, 1.0, 0.3)
    lot.pose(0)
    traits.pose(0)
    # Le brasero, sur son socle.
    fonte = mat("#2b2430", 0.4, 0.7, bump=0.1, grain=12)
    tour([(0.6, 0.05), (0.72, 0.1), (0.5, 0.22), (1.05, 0.34), (1.28, 0.62), (1.32, 0.7), (1.22, 0.7), (1.02, 0.45), (0.02, 0.4)], fonte, place(0, 9.6, -0.3), 48)
    bague([(1.0, 0.0), (1.14, 0.0), (1.14, 0.06), (1.0, 0.06)], mat("#e8a23c", 0.25, 0.9), place(0, 9.6, 0.36), 48)
    buches(place(0, 9.6, 0.05), mat("#4a2a1c", 0.85, bump=0.35, grain=9), None)
    lampe((0, 9.4, 1.1), "#ff7a2a", 300, 0.4).name = "feu"
    # Les enseignes au néon, sur leurs cadres.
    for x, rz, chemins, cote, m, h in ((-3.7, 0.12, COEUR, 100, rose, 1.55), (3.7, -0.12, CARREAU, 100, bleu, 1.7)):
        ou = place(x, 10.7, 2.0, rz=rz)
        neon(m, chemins, h, ou, cote, 0.055)
        cadre = Lot(place(x, 10.78, 0, rz=rz))
        for c in (-1, 1):
            cadre.pave(fonte, c * 0.5, 0, 0, 0.07, 0.07, 2.4)
        cadre.pave(fonte, 0, 0, 1.75, 1.0, 0.05, 0.05)
        cadre.pave(fonte, 0, 0, 2.25, 1.0, 0.05, 0.05)
        cadre.pose(0)
        lampe((x, 10.2, 2.0), "#ff3f94" if x < 0 else "#2fd0ff", 60, 0.5)
    neon(orange, FLAMME + YEUX, 2.3, place(0, 11.9, 3.5), 400, 0.06)
    # Sur un panneau sombre : la ville ne se mêle pas à l'enseigne.
    plaque(mat("#171226", 0.5, 0.3), forme(FLAMME, 2.75, 400), 0.08, place(0, 12.02, 3.5), 0.02)
    cadre = Lot(place(0, 12.1, 0))
    for c in (-0.55, 0.55):
        cadre.pave(fonte, c, 0, 0.3, 0.08, 0.08, 3.6)
    cadre.pose(0)
    # Des bacs de verdure et des canapés, de chaque côté.
    bac, feuille = mat("#3a3350", 0.5, bump=0.06), [mat(c, 0.6) for c in ("#2f7a55", "#3d9460", "#22604a")]
    for x in (-8.6, -1.9, 1.9, 8.6):
        lot = Lot(place(x, 10.55, 0))
        l = 1.0 if abs(x) < 3 else 2.0
        lot.pave(bac, 0, 0, 0, l, 0.7, 0.62)
        for _ in range(int(150 * l)):
            px, py, t = alea.uniform(-l / 2, l / 2) * 0.94, alea.uniform(-0.3, 0.3), alea.uniform(0, math.tau)
            z, r_ = 0.55 + alea.uniform(0, 0.5) * (1 - (2 * px / l) ** 2 * 0.5), alea.uniform(0.09, 0.16)
            q = [(px, py, z), (px + math.cos(t) * r_, py + math.sin(t) * r_, z + r_ * 0.9), (px + math.cos(t + 0.9) * r_, py + math.sin(t + 0.9) * r_, z + r_ * 0.7)]
            lot.faces(alea.choice(feuille), q, [[0, 1, 2]])
        lot.pose(0.01)
    tissu = mat("#7a2a78", 0.7, bump=0.05, grain=30)
    for x, rz in ((-6.0, 0.35), (6.0, -0.35)):
        lot = Lot(place(x, 9.5, 0, rz=rz))
        lot.pave(fonte, 0, 0, 0.08, 2.4, 1.0, 0.1)
        for c in (-0.6, 0.6):
            lot.pave(tissu, c, -0.05, 0.2, 1.16, 0.95, 0.34)
            lot.pave(tissu, c, 0.42, 0.45, 1.14, 0.3, 0.68, rx=-0.12)
        for c in (-1.32, 1.32):
            lot.pave(tissu, c, 0.05, 0.12, 0.28, 1.05, 0.68)
        lot.pave(mat("#ffb14a", 0.7, bump=0.05), -0.75, 0.12, 0.56, 0.5, 0.16, 0.42, rx=-0.35, rz=0.2)
        lot.pose(0.09)
    # Les guirlandes, d'un mât à l'autre.
    chaud = mat("#ffd58a", 0.4, glow=8)
    for x in (-9.6, 9.6):
        tuyau(fonte, [(x, 10.9, 0), (x, 10.9, 5.4)], 0.06)
    guirlande((-9.6, 10.9, 4.9), (-0.7, 11.9, 4.6), 0.55, 11, lueurs, chaud)
    guirlande((0.7, 11.9, 4.6), (9.6, 10.9, 4.9), 0.55, 11, lueurs, chaud)


TOIT = dict(
    decor=toit,
    lumieres=lumieres_toit,
    table=dict(cuir="#1f1a2c", bois="#241c38", metal="#d8a24a", fil="#ff3f94", neon=5, tissu="#5b2a86", liser="#f2a64b", pied="#c9c6d8", drap=("#33206a", "#7a52c8", "#ffb45c", "#45308a")),
    halo="#ffb866",
    ombre="#140d24",
    gradins=("#2c2540", "#352c4e", "#4a3a68", "#574577", "#120e1e", "#ff3f94", "#5b2a86", "#f2a64b"),
)


# --- La station spatiale --------------------------------------------------------------------
def lumieres_station():
    ciel("#101c38", 0.5)
    lampe((0, -1, 9), "#dff0ff", 620, sorte="AREA", taille=6, cible=(0, 0, 0))
    lampe((-9, 5, 5), "#38c8ff", 260, 0.8)
    lampe((9, 5, 5), "#8a6aff", 260, 0.8)
    lampe((5, 22, 9), "#ffb48a", 2600, sorte="AREA", taille=6, cible=(0, 2, 0))


def planete():
    """Une géante gazeuse et son anneau, derrière la baie."""
    m = bpy.data.materials.new("planete")
    m.use_nodes = True
    N, L = m.node_tree.nodes, m.node_tree.links
    b = next(q for q in N if q.type == "BSDF_PRINCIPLED")
    co, pt, no, rp = N.new("ShaderNodeTexCoord"), N.new("ShaderNodeMapping"), N.new("ShaderNodeTexNoise"), N.new("ShaderNodeValToRGB")
    pt.inputs["Scale"].default_value = (0.012, 0.012, 0.2)
    no.inputs["Detail"].default_value, no.inputs["Scale"].default_value, no.inputs["Distortion"].default_value = 7, 1.0, 0.5
    e = rp.color_ramp.elements
    e[0].position, e[0].color, e[1].position, e[1].color = 0.3, lin("#7a2f4a"), 0.72, lin("#ffd9a0")
    e.new(0.44).color, e.new(0.55).color, e.new(0.62).color = lin("#d8603c"), lin("#f29a5a"), lin("#b8484a")
    L.new(co.outputs["Object"], pt.inputs[0])
    L.new(pt.outputs[0], no.inputs["Vector"])
    L.new(no.outputs[0], rp.inputs[0])
    L.new(rp.outputs[0], b.inputs["Base Color"])
    L.new(rp.outputs[0], b.inputs["Emission Color"])
    b.inputs["Emission Strength"].default_value, b.inputs["Roughness"].default_value = 0.16, 1.0
    ou = place(17, 82, -20, rx=0.35, ry=-0.4)
    boule(m, 0, 0, 0, 21, fin=96, ou=ou)
    for r0, r1, c in ((27, 31, "#e8b48a"), (31.6, 36, "#b87a6a"), (37, 39, "#f0cfa0")):
        v = [(math.cos(i / 180 * math.tau) * r, math.sin(i / 180 * math.tau) * r, 0) for r in (r0, r1) for i in range(180)]
        objet(v, [[i, (i + 1) % 180, (i + 1) % 180 + 180, i + 180] for i in range(180)], mat(c, 0.9, glow=0.22), ou)
    boule(mat("#8a92b8", 0.9, bump=0.8, grain=0.5, glow=0.12), -25, 70, -11, 4.2, fin=40)


def station(plan, lueurs):
    lumieres_station()
    lampe((60, 10, 40), "#fff0dc", 3.2, 0.02, "SUN", cible=(17, 82, -20))
    planete()
    etoiles = Lot()
    for _ in range(1500):
        t, p = alea.uniform(-1.1, 1.1), alea.uniform(-0.75, 0.05)
        d, r = Vector((math.sin(t) * math.cos(p), math.cos(t) * math.cos(p), math.sin(p))) * 200, alea.uniform(0.1, 0.32)
        etoiles.pave(mat("#ffffff" if alea.random() < 0.75 else "#a8c8ff", 0.5, glow=4), *d, r, r, r, rx=0.6, rz=0.7)
    etoiles.pose(0)
    # Le sol : des plaques, et sous la table un disque cerclé de lumière. Le fond s'arrête
    # au mur de la baie : au-delà, c'est le vide.
    blanc, gris, noir = mat("#c4cddb", 0.35, 0.1, bump=0.03, grain=20), mat("#5a657c", 0.35, 0.5, bump=0.05, grain=20), mat("#1a2236", 0.4, 0.4)
    cyan, violet, chaud = mat("#36dcff", 0.4, glow=6), mat("#9a6aff", 0.4, glow=5), mat("#ff8a3a", 0.4, glow=6)
    plaques = [mat(c, 0.3, 0.55, bump=0.05, grain=9, autre=d) for c, d in (("#39435c", "#424d68"), ("#333c54", "#3c4660"), ("#404b66", "#38425a"))]
    tour([(11.8, -0.4), (11.8, -0.1)], mat("#0b1020", 0.7), None, 96, lisse=False)
    lot = Lot()
    for i in range(-8, 8):
        for j in range(-5, 8):
            if math.hypot(i * 1.8 + 0.9, max(0, j * 1.8 - 0.4)) > 12.4:
                continue
            lot.pave(alea.choice(plaques), i * 1.8 + 0.9, j * 1.8 - 0.4 + 0.9 * (i % 2), -0.1, 1.74, 1.74, 0.1)
            for sx in (-0.76, 0.76):
                for sy in (-0.76, 0.76):
                    lot.pave(noir, i * 1.8 + 0.9 + sx, j * 1.8 - 0.4 + 0.9 * (i % 2) + sy, 0.0, 0.07, 0.07, 0.012)
    lot.pose(0.025)
    a, b, _ = plan["table"]
    a, b = a + 2.7, b + 2.3
    dalle(mat("#222c44", 0.25, 0.5, bump=0.03, grain=20), a, b, 0.12, 0.0)
    filet(blanc, a, b, 0.0, 0.08, 0.1)
    filet(cyan, a, b, 0.24, 0.12, 0.035)
    filet(violet, a, b, 1.75, 0.12, 0.022)
    # Des repères, tout autour, comme sur un pas de tir.
    lot, tour_ = Lot(), stade(a, b, 0.62)
    for i in range(0, len(tour_), 4):
        (x, y), (x1, y1) = tour_[i], tour_[(i + 1) % len(tour_)]
        if math.dist((x, y), (x1, y1)) < 0.6:
            lot.pave(gris if i % 8 else chaud, x, y, 0.12, 0.12, 0.3, 0.012, rz=math.atan2(y1 - y, x1 - x))
    lot.pose(0)
    # La baie : un mur courbe, des montants, et le vide derrière.
    R, haut = 11.9, 6.6
    pans = 15
    for i in range(-7, 8):
        t = i * math.pi / pans * 1.02
        ou = place(R * math.sin(t), R * math.cos(t), 0, rz=-t)
        large = 2 * R * math.sin(math.pi / pans / 2) * 1.03
        mur, vitre = Lot(ou), abs(i) <= 4
        mur.pave(blanc, 0, 0.1, 0, large, 0.5, 0.95)
        mur.pave(gris, 0, -0.18, 0.12, large * 0.8, 0.06, 0.55)
        mur.pave(cyan, 0, -0.19, 0.74, large, 0.04, 0.05)
        if not vitre:
            mur.pave(blanc, 0, 0.1, 0.95, large, 0.4, haut)
            for z in (1.3, 2.5, 3.7):
                mur.pave(gris, 0, -0.12, z, large * 0.82, 0.08, 1.0)
                mur.pave(cyan if z == 2.5 else noir, -0.5, -0.18, z + 0.42, 0.7, 0.04, 0.12)
        for c in (-1, 1):
            mur.pave(blanc, c * large / 2, 0.02, 0, 0.2, 0.62, haut)
            mur.pave(noir, c * large / 2, -0.3, 0.2, 0.07, 0.03, haut)
        mur.pose(0.03)
    # Le réacteur : c'est lui qui tient le feu.
    tour([(0.02, 0.0), (1.5, 0.0), (1.5, 0.2), (1.28, 0.3), (1.2, 0.42), (1.05, 0.42), (0.98, 0.3), (0.02, 0.28)], blanc, place(0, 9.6, -0.15), 56)
    bague([(1.51, 0.08), (1.53, 0.1), (1.53, 0.14), (1.51, 0.16)], chaud, place(0, 9.6, -0.15), 56)
    tour([(0.02, 0.0), (0.95, 0.0)], mat("#1a0f0c", 0.9), place(0, 9.6, 0.14), 40)
    for i in range(3):
        t = math.radians(90 + 120 * i)
        x, y = math.cos(t) * 1.28, 9.6 + math.sin(t) * 1.28
        tuyau(blanc, [(x, y, 0.1), (x * 1.02, y, 1.2), (x * 0.95, 9.6 + (y - 9.6) * 0.95, 2.5)], 0.09)
    bague([(0.95, 0.0), (1.32, 0.0), (1.36, 0.1), (1.3, 0.24), (1.0, 0.24), (0.95, 0.1)], blanc, place(0, 9.6, 2.45), 56)
    bague([(1.33, 0.08), (1.375, 0.1), (1.375, 0.14), (1.33, 0.16)], chaud, place(0, 9.6, 2.45), 56)
    lampe((0, 9.5, 1.2), "#ff7a2a", 300, 0.4).name = "feu"
    # Les pupitres et leurs écrans.
    for x, y, rz, m in ((-4.0, 10.1, 0.36, cyan), (4.0, 10.1, -0.36, violet), (-6.3, 8.9, 0.6, violet), (6.3, 8.9, -0.6, cyan)):
        ou = place(x, y, 0, rz=rz)
        lot = Lot(ou)
        lot.pave(blanc, 0, 0.1, 0, 1.9, 0.7, 0.8)
        lot.pave(gris, 0, -0.27, 0.1, 1.5, 0.05, 0.5)
        lot.brut(noir, place(0, 0.0, 0.98, rx=0.55), 1.86, 0.86, 0.12)
        for i in range(5):
            for j in range(3):
                if alea.random() < 0.8:
                    lot.brut(alea.choice([cyan, violet, chaud, gris]), place(-0.7 + i * 0.16, 0, 0.98) @ place(0, -0.25 + j * 0.15, 0.07, rx=0.55), 0.1, 0.08, 0.03)
        lot.brut(m, place(0.42, 0.02, 1.06, rx=0.55), 0.72, 0.46, 0.02)
        lot.pose(0.02)
        lueurs.append([round(q, 3) for q in ou @ Vector((0.42, 0, 1.15))])
    # Les signes, en hologrammes au-dessus de deux socles.
    for x, chemins, m in ((-2.35, COEUR, mat("#ff4f9a", 0.4, glow=5)), (2.35, CARREAU, cyan)):
        tour([(0.02, 0), (0.5, 0), (0.46, 0.3), (0.34, 0.42), (0.02, 0.42)], blanc, place(x, 10.3, 0), 40)
        bague([(0.3, 0), (0.36, 0.0), (0.36, 0.04), (0.3, 0.04)], m, place(x, 10.3, 0.42), 40)
        neon(m, chemins, 1.05, place(x, 10.3, 1.45), 100, 0.035)
        lampe((x, 10.0, 1.4), "#ff4f9a" if x < 0 else "#36dcff", 40, 0.3)
        lueurs.append([x, 10.3, 1.45])
    # Un petit robot de service, et deux serres sous cloche.
    def robot(x, y, rz):
        ou = place(x, y, 0, rz=rz)
        boule(blanc, 0, 0, 0.62, 0.5, (1, 1, 0.95), ou=ou)
        tour([(0.02, 0), (0.34, 0), (0.42, 0.1), (0.34, 0.24)], noir, ou, 32)
        boule(blanc, 0, -0.02, 1.28, 0.36, (1.15, 1, 0.85), ou=ou)
        boule(noir, 0, -0.14, 1.28, 0.28, (1.2, 0.95, 0.72), ou=ou)
        for c in (-0.13, 0.13):
            boule(cyan, c, -0.39, 1.3, 0.055, fin=12, ou=ou)
        tuyau(gris, [(0, 0, 1.55), (0, 0, 1.85)], 0.02, ou)
        boule(chaud, 0, 0, 1.88, 0.06, fin=12, ou=ou)
        for c in (-1, 1):
            tuyau(gris, [(c * 0.46, 0, 0.8), (c * 0.7, -0.15, 0.6), (c * 0.62, -0.42, 0.66)], 0.06, ou)
        plaque(chaud, forme(FLAMME, 0.3, 400), 0.02, ou @ place(0, -0.5, 0.66), 0.005)

    robot(8.4, 6.9, -0.7)
    vert = [mat(c, 0.6) for c in ("#3fae6a", "#2f8f5a", "#5cc77a")]
    for x, y in ((-8.6, 7.0), (-9.3, -0.4), (9.3, -0.4)):
        tour([(0.02, 0), (0.62, 0), (0.62, 0.5), (0.52, 0.58), (0.02, 0.55)], blanc, place(x, y, 0), 40)
        bague([(0.625, 0.3), (0.64, 0.31), (0.64, 0.36), (0.625, 0.37)], cyan, place(x, y, 0), 40)
        for i in range(16):
            t, l = i * 2.4, alea.uniform(0.5, 0.95)
            c, s, r_ = math.cos(t), math.sin(t), alea.uniform(0.2, 0.48)
            v = [(x, y, 0.55), (x + c * r_ * 0.5 - s * 0.09, y + s * r_ * 0.5 + c * 0.09, 0.55 + l * 0.75), (x + c * r_, y + s * r_, 0.55 + l), (x + c * r_ * 0.5 + s * 0.09, y + s * r_ * 0.5 - c * 0.09, 0.55 + l * 0.75)]
            objet(v, [(0, 1, 2), (0, 2, 3)], vert[i % 3])


STATION = dict(
    decor=station,
    lumieres=lumieres_station,
    table=dict(cuir="#9aa6ba", poli=0.34, bois="#5a657c", bois_metal=0.5, metal="#c4cddb", fil="#36dcff", neon=5, tissu="#e8602c", liser="#d4dbe6", pied="#aab4c6", drap=("#142a4e", "#3f7fb8", "#5fe0ff", "#1f3f6e")),
    halo="#5fd8ff",
    ombre="#0c1424",
    gradins=("#8d98ac", "#9aa5b8", "#b4becd", "#c4cddb", "#141c2e", "#36dcff", "#e8602c", "#d4dbe6"),
)


# --- Le coffre-fort -------------------------------------------------------------------------
def lumieres_coffre():
    ciel("#4a3a24", 0.5)
    lampe((0, 0.5, 9), "#ffe0a8", 1500, sorte="AREA", taille=5, cible=(0, 0, 0))
    lampe((-8, 6, 5.5), "#ffc26a", 420, 0.6)
    lampe((8, 6, 5.5), "#ffc26a", 420, 0.6)
    lampe((-3.5, 5.5, 7.5), "#e8f0ff", 260, sorte="AREA", taille=1.5, cible=(0, 12, 3.4))


def coffre(plan, lueurs):
    lumieres_coffre()
    acier = [mat(c, 0.32, 0.85, bump=0.04, grain=14) for c in ("#8d95a0", "#7c8590", "#9ca3ac")]
    sombre, or_, laiton = mat("#2a2d36", 0.45, 0.7), mat("#ffbe3c", 0.22, 1.0), mat("#d89a34", 0.28, 0.95)
    # Un sol de marbre noir, rayé d'or.
    marbre = [mat(c, 0.12, bump=0.0, grain=1.6, autre=d, vernis=0.5) for c, d in (("#17191f", "#33363f"), ("#1c1e25", "#2b2e36"), ("#14161b", "#3a3a40"))]
    lot = Lot()
    lot.pave(laiton, 0, 2, -0.3, 32, 26, 0.285)
    for i in range(-7, 7):
        for j in range(-5, 7):
            lot.pave(alea.choice(marbre), i * 2.1 + 1.05, j * 2.1 + 0.4, -0.1, 2.05, 2.05, 0.1)
    lot.pose(0.008)
    rond_de_tapis(plan, ("#131a18", "#0f4a37", "#0b2c24", "#e2ac48", "#c98a2c"), 40, f"coffre-{plan['taille'][0]}")
    # Les murs : des casiers, chacun avec sa serrure et son numéro.
    R, pans = 12.0, 13
    for i in range(-6, 7):
        t = i * math.pi / pans
        ou = place(R * math.sin(t), R * math.cos(t), 0, rz=-t)
        large = 2 * R * math.tan(math.pi / pans / 2)
        mur = Lot(ou)
        mur.pave(sombre, 0, 0.35, 0, large + 0.1, 0.3, 7.2)
        mur.pave(laiton, 0, 0.02, 0, large + 0.06, 0.4, 0.3)
        for c in (-1, 1):
            mur.pave(acier[1], c * large / 2, 0.05, 0, 0.3, 0.5, 7.2)
            for z in range(14):
                boule(laiton, c * (large / 2 - 0.07), -0.21, 0.5 + z * 0.5, 0.04, fin=8, ou=ou)
        if abs(i) > 1:
            cols = 4
            w = (large - 0.36) / cols
            z = 0.42
            while z < 6.6:
                h = alea.choice([0.42, 0.42, 0.62])
                for k in range(cols):
                    x = (k - (cols - 1) / 2) * w
                    mur.pave(alea.choice(acier) if alea.random() > 0.06 else laiton, x, 0.14, z, w - 0.04, 0.14, h - 0.04)
                    mur.pave(sombre, x, 0.06, z + h * 0.62, w * 0.42, 0.02, 0.09)
                    mur.pave(laiton, x + w * 0.24, 0.045, z + h * 0.2, 0.07, 0.05, 0.09)
                    mur.pave(laiton, x - w * 0.24, 0.045, z + h * 0.2, 0.07, 0.05, 0.09)
                z += h
        mur.pose(0.012)
    # La grande porte ronde, au fond.
    ou = place(0, 11.75, 3.15, rx=math.pi / 2)
    bague([(3.35, -0.2), (3.5, 0.1), (3.42, 0.42), (3.1, 0.5), (2.92, 0.3), (2.92, -0.2)], acier[0], ou, 96)
    tour([(0.02, 0.0), (2.86, 0.0), (2.86, 0.3), (2.7, 0.42), (2.3, 0.42), (2.24, 0.34), (1.55, 0.34), (1.48, 0.5), (0.02, 0.5)], mat("#59626e", 0.5, 0.55, bump=0.05, grain=10), ou, 96, False)
    for r, z, e in ((3.25, 0.5, 0.05), (2.27, 0.43, 0.04), (1.5, 0.52, 0.045)):
        bague([(r - e, z - e), (r + e, z - e), (r + e, z + e), (r - e, z + e)], or_, ou, 96)
    for i in range(20):
        t = i / 20 * math.tau
        boule(or_, math.cos(t) * 3.26, math.sin(t) * 3.26, 0.52, 0.09, fin=14, ou=ou)
    for i in range(12):
        t = i / 12 * math.tau
        tour([(0.02, 0.3), (0.17, 0.3), (0.17, 0.5), (0.13, 0.54), (0.02, 0.54)], laiton, ou @ place(math.cos(t) * 1.9, math.sin(t) * 1.9, 0), 24)
    # Le volant, et la flamme au milieu.
    bague([(1.0, 0.86), (1.08, 0.8), (1.16, 0.86), (1.08, 0.94)], or_, ou, 64)
    for i in range(5):
        t = i / 5 * math.tau + math.pi / 2
        tuyau(or_, [(math.cos(t) * 0.3, math.sin(t) * 0.3, 0.84), (math.cos(t) * 1.4, math.sin(t) * 1.4, 0.86)], 0.055, ou)
        boule(or_, math.cos(t) * 1.44, math.sin(t) * 1.44, 0.86, 0.12, fin=16, ou=ou)
    tour([(0.02, 0.5), (0.24, 0.5), (0.24, 0.8), (0.48, 0.84), (0.48, 0.96), (0.42, 1.0), (0.02, 1.0)], or_, ou, 48)
    plaque(sombre, forme(FLAMME, 0.62, 400), 0.03, place(0, 10.73, 3.15), 0.006)
    plaque(or_, forme(YEUX, 0.62, 400), 0.03, place(0, 10.71, 3.15), 0.004)
    # Deux charnières massives.
    lot = Lot()
    for z in (1.7, 4.2):
        lot.pave(acier[1], 3.7, 11.3, z, 1.2, 0.5, 0.5)
        lot.pave(laiton, 3.7, 11.02, z + 0.2, 1.0, 0.05, 0.1)
    lot.pose(0.04)

    # Le brasero d'or devant la porte.
    tour([(0.02, 0.0), (0.85, 0.0), (0.85, 0.1), (0.35, 0.22), (0.4, 0.3), (0.95, 0.42), (1.2, 0.7), (1.26, 0.72), (1.24, 0.8), (1.12, 0.8), (0.9, 0.55), (0.02, 0.5)], or_, place(0, 9.6, -0.3), 64)
    buches(place(0, 9.6, 0.1), mat("#4a2a1c", 0.85, bump=0.35, grain=9), None)
    lampe((0, 9.3, 1.1), "#ff7a2a", 300, 0.4).name = "feu"

    # Les tas de pièces : chacune posée sur la pente du tas.
    profil = [(0.02, 0), (0.15, 0), (0.16, 0.01), (0.16, 0.03), (0.15, 0.04), (0.02, 0.04)]
    piece = tour(profil, or_, place(0, 0, -5), 20, False)
    autre = tour(profil, mat("#ffd25e", 0.25, 1.0), place(0, 0, -5), 20, False)

    def tas(x, y, r, h, n):
        tour([(r, 0), (r * 0.72, h * 0.3), (r * 0.4, h * 0.68), (r * 0.15, h * 0.92), (0.02, h * 0.97)], laiton, place(x, y, -0.02), 40)
        for _ in range(n):
            t, q = alea.uniform(0, math.tau), alea.random() ** 0.6
            z = h * (1 - q) ** 1.12
            penche = math.atan2(h, r) * alea.uniform(0.3, 1.1)
            ou = place(x + math.cos(t) * r * q * 1.06, y + math.sin(t) * r * q * 1.06, max(0.0, z) + 0.02, rz=t) @ place(0, 0, 0, rx=alea.uniform(-0.35, 0.35), ry=penche)
            copie(alea.choice((piece, autre)), ou)

    tas(-3.6, 10.0, 1.45, 1.35, 900)
    tas(-5.3, 9.3, 1.0, 0.75, 450)
    tas(3.7, 10.0, 1.5, 1.2, 900)
    tas(8.7, 0.4, 0.75, 0.42, 260)
    tas(-8.9, -1.0, 0.7, 0.4, 240)
    for _ in range(150):
        x, y = alea.uniform(-7.5, 7.5), alea.uniform(8.0, 10.6)
        if abs(x) > 1.4:
            copie(piece, place(x, y, 0.0, rz=x))
    # Une pyramide de lingots.
    lingot = Lot()

    def barre(x, y, z, rz):
        ou = place(x, y, z, rz=rz)
        v = [ou @ Vector(p) for p in ((-0.36, -0.16, 0), (0.36, -0.16, 0), (0.36, 0.16, 0), (-0.36, 0.16, 0), (-0.3, -0.105, 0.17), (0.3, -0.105, 0.17), (0.3, 0.105, 0.17), (-0.3, 0.105, 0.17))]
        lingot.faces(or_, v, [[3, 2, 1, 0], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]])

    for cx, cy, rz, base in ((5.8, 9.2, -0.45, 5), (-7.2, 7.9, 0.75, 4)):
        for e in range(base):
            for i in range(base - e):
                for c in (0, 1):
                    p = place(cx, cy, 0, rz=rz) @ Vector(((c - 0.5) * 0.76, (i - (base - e - 1) / 2) * 0.35, e * 0.175))
                    barre(*p, rz)
    lingot.pose(0.015)
    # Un coffre au trésor ouvert, et des sacs.
    bois = mat("#5a2c18", 0.6, bump=0.2, grain=7, autre="#74391f")
    lot = Lot(place(7.4, 7.6, 0, rz=-0.7))
    lot.pave(bois, 0, 0, 0, 1.5, 0.9, 0.7)
    for x in (-0.7, 0, 0.7):
        lot.pave(laiton, x, 0, 0, 0.1, 0.94, 0.72)
    lot.pave(laiton, 0, -0.45, 0.6, 1.52, 0.06, 0.12)
    lot.pave(bois, 0, 0.62, 0.72, 1.5, 0.16, 0.85, rx=-0.3)
    for x in (-0.7, 0, 0.7):
        lot.pave(laiton, x, 0.62, 0.72, 0.1, 0.2, 0.87, rx=-0.3)
    lot.pose(0.02)
    ici = place(7.4, 7.6, 0.66, rz=-0.7)
    for _ in range(170):
        copie(alea.choice((piece, autre)), ici @ place(alea.uniform(-0.62, 0.62), alea.uniform(-0.32, 0.32), alea.uniform(0, 0.2), rx=alea.uniform(-0.6, 0.6), ry=alea.uniform(-0.6, 0.6)))
    toile = mat("#c9a878", 0.95, bump=0.25, grain=18)
    for x, y, k in ((-6.4, 9.4, 1.0), (-2.2, 10.6, 0.85), (2.2, 10.7, 0.9)):
        ou = place(x, y, 0, k=k)
        tour([(0.02, 0), (0.42, 0.02), (0.55, 0.22), (0.5, 0.5), (0.28, 0.74), (0.14, 0.82), (0.2, 0.92), (0.24, 1.0), (0.05, 0.94)], toile, ou, 28)
        bague([(0.13, 0.79), (0.18, 0.8), (0.18, 0.85), (0.13, 0.86)], mat("#8a3a1a", 0.8), ou, 24)
        plaque(mat("#3a2414", 0.9), forme(FLAMME, 0.36, 400), 0.02, ou @ place(0, -0.545, 0.34, rx=-0.05), 0.004)
    # Des appliques entre les casiers.
    verre = mat("#ffe0a0", 0.4, glow=8)
    for i in (-4, -3, -2, 2, 3, 4):
        t = (i - 0.5 * math.copysign(1, i)) * math.pi / pans
        ou = place((R - 0.5) * math.sin(t), (R - 0.5) * math.cos(t), 3.5, rz=-t)
        tour([(0.02, -0.3), (0.12, -0.24), (0.2, -0.05), (0.2, 0.0), (0.02, 0.0)], or_, ou, 24)
        boule(verre, 0, 0, 0.18, 0.19, (1, 1, 1.15), fin=20, ou=ou)
        lueurs.append([round(q, 3) for q in ou @ Vector((0, 0, 0.2))])
        lampe(ou @ Vector((0, -0.4, 0.2)), "#ffc870", 45, 0.2)


COFFRE = dict(
    decor=coffre,
    lumieres=lumieres_coffre,
    table=dict(cuir="#16181d", bois="#3a1d12", metal="#ffbe3c", fil="#ffbe3c", tissu="#0f5a42", liser="#e8b04a", pied="#d89a34", drap=("#0d5238", "#2f9068", "#ffcf6a", "#167050")),
    halo="#ffcf7a",
    ombre="#10120f",
    gradins=("#4a2415", "#5c2f1b", "#74401f", "#8a5028", "#170c08", "#ffbe3c", "#0f5a42", "#e8b04a"),
)

SALLES = {"plage": PLAGE, "toit": TOIT, "station": STATION, "coffre": COFFRE}


# --- Les images ---------------------------------------------------------------------------
def eteint():
    """Ne laisse que le feu : ce qui reste s'ajoute à la salle, et vacille."""
    for l in [o for o in bpy.data.objects if o.type == "LIGHT" and not o.name.startswith("feu")]:
        bpy.data.objects.remove(l)
    for m in bpy.data.materials:
        for n in m.node_tree.nodes if m.node_tree else []:
            force = {"BSDF_PRINCIPLED": "Emission Strength", "EMISSION": "Strength"}.get(n.type)
            if force:
                # Une force calculée par d'autres nœuds (les fenêtres de la ville) s'éteint aussi.
                for lien in list(n.inputs[force].links):
                    m.node_tree.links.remove(lien)
                n.inputs[force].default_value = 0
    for n in bpy.context.scene.world.node_tree.nodes:
        if n.type == "BACKGROUND":
            n.inputs[1].default_value = 0


def fondre(image):
    """L'ombre des gradins s'efface avant le bord du cadre, celui du salon, au lieu de s'y couper."""
    a = np.asarray(image).astype(float)
    h, w = a.shape[:2]
    y, x = np.mgrid[0:h, 0:w]
    bord = np.clip(np.minimum(np.minimum(x, w - 1 - x) / (0.16 * w), (h - 1 - y) / (0.26 * h)), 0, 1)
    ombre = a[..., 3] < 245
    a[..., 3] = np.where(ombre, a[..., 3] * bord * bord * (3 - 2 * bord), a[..., 3])
    return Image.fromarray(a.round().astype("uint8"), "RGBA")


def salle(nom, d, sens, plan):
    k = 0.4 if ESSAI else 1
    w, h = (round(v * k) for v in plan["taille"])
    alea.seed(7)
    s = neuf(w, h, 14 if ESSAI else 44, transparent=False)
    s.cycles.sample_clamp_indirect, s.cycles.adaptive_threshold = 4, 0.025
    camera(plan)
    lueurs = []
    d["decor"](plan, lueurs)
    table(plan, d["table"], f"{nom}-{sens}")
    brut = TAS / f"{nom}-{sens}.png"
    rendre(brut)
    sortie = TAS if ESSAI else ICI
    Image.open(brut).convert("RGB").save(sortie / f"salle-{nom}-{sens}.webp", quality=88, method=6)
    if not ESSAI:
        eteint()
        s.render.resolution_x, s.render.resolution_y, s.cycles.samples = w // 2, h // 2, 40
        rendre(TAS / f"{nom}-{sens}-feu.png")
        Image.open(TAS / f"{nom}-{sens}-feu.png").convert("RGB").save(sortie / f"salle-{nom}-{sens}-feu.webp", quality=80, method=6)
        # Les mêmes gradins, au même endroit, sous la lumière de cette salle.
        cadre = json.loads((ICI / "gradins.json").read_text())[sens]["cadre"]
        tout, _ = gradins.rendu(plan, gradins.TRIBUNES[sens], TAS / f"{nom}-{sens}-gradins.png", 80, d["lumieres"], d["gradins"])
        fondre(tout.crop([round(v * c) for v, c in zip(cadre, (w, h, w, h))])).save(sortie / f"gradins-{nom}-{sens}.webp", quality=88, method=6)
    if sens == "large":
        petite = Image.open(brut).convert("RGB")
        petite = petite.crop([round(v * c) for v, c in zip((0.1, 0.0, 0.9, 0.73), (w, h, w, h))])
        petite.resize((640, 390), Image.LANCZOS).save(sortie / f"salle-{nom}-mini.webp", quality=84, method=6)
    return {"feu": d.get("feu", FEU), "lueurs": lueurs, "halo": d["halo"], "ombre": d["ombre"]}


if __name__ == "__main__":
    demandes = [a for a in sys.argv[1:] if not a.startswith("--")]
    plans = json.loads((ICI / "salle.json").read_text())
    fichier = ICI / "salles.json"
    tous = json.loads(fichier.read_text()) if fichier.exists() else {}
    for nom in demandes or SALLES:
        d = SALLES[nom]
        for sens in ("large",) if "--large" in sys.argv else plans:
            tous[nom] = salle(nom, d, sens, plans[sens])
    if not ESSAI:
        fichier.write_text(json.dumps({n: tous[n] for n in SALLES if n in tous}, separators=(",", ":")))

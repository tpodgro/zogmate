#!/usr/bin/env python3
"""Modélise le village de « Loup-garou » et le rend d'avance, en plusieurs plans.

    python3 tools/gen-village.py [--essai]      (demande bpy, numpy et Pillow)

Écrit dans `assets/jeux/` : le village sans son ciel, de nuit et de jour
(`village-nuit.webp`, `village-jour.webp`), ce que ses fenêtres et son feu éclairent
(`village-lueurs.webp`, deux images l'une sur l'autre qui vacillent chacune à son
rythme), les branches du premier plan (`village-devant.webp`), et `village.json` : d'où
montent la fumée et les flammes. Le ciel, les nuages et la brume viennent de
`gen-village-ciel.py`, les cartes de `gen-village-roles.py`.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

sys.path.insert(0, str(Path(__file__).resolve().parent))
from volume import *  # noqa: E402,F403
from bpy_extras.object_utils import world_to_camera_view  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SORTIE = ROOT / "assets/jeux"
ESSAI = "--essai" in sys.argv
W, H = 1920, 1200
K = 0.4 if ESSAI else 1
TMP = Path("/tmp/village")
TMP.mkdir(exist_ok=True)
alea = random.Random(11)

s = neuf(round(W * K), round(H * K), 16 if ESSAI else 64)
oeil = vue((0, -21, 4.3), (0, 8, 4.75), 27)

# Les fenêtres s'allument en deux groupes, qui ne vacillent pas ensemble.
VITRES = [mat("#ffb84d", 0.4).copy() for _ in range(2)]
LAMPES = [[], []]
FUMEES, FEUX = [], []


def relief(x, y):
    """La hauteur du sol : plat sur la place, puis une butte sous l'église."""
    butte = 2.3 * math.exp(-((x + 0.5) ** 2 / 60 + (y - 21) ** 2 / 55))
    loin = max(0.0, y - 24) * 0.12
    cotes = max(0.0, abs(x) - 11) * 0.09
    return butte + loin + cotes + 0.05 * math.sin(x * 1.3 + y) * math.cos(y * 0.9)


BOIS, FONCE = mat("#5a3a26", 0.75, bump=0.25, grain=9), mat("#3b2519", 0.8, bump=0.25, grain=9)
PIERRE = [mat("#8b8590", 0.9, bump=0.4, grain=5), mat("#77717f", 0.9, bump=0.4, grain=5), mat("#9c948f", 0.9, bump=0.4, grain=5)]
CREPIS = [mat("#ead9b8", 0.9, bump=0.12, grain=5, autre="#d8c199"), mat("#e6c9a0", 0.9, bump=0.12, grain=5, autre="#cfa877"), mat("#f1e6d2", 0.9, bump=0.12, grain=5, autre="#dccfb6"), mat("#d9b7a0", 0.9, bump=0.12, grain=5, autre="#c49a82")]
TOITS = [
    [mat(c, 0.75, bump=0.2) for c in ("#a8492f", "#97402a", "#b65838", "#8a3a28")],
    [mat(c, 0.75, bump=0.2) for c in ("#5f5a78", "#544f6c", "#6d6786", "#4b4663")],
    [mat(c, 0.75, bump=0.2) for c in ("#8a5a3a", "#7a4e32", "#996645", "#6b442c")],
]
FER = mat("#3a3d4c", 0.45, 0.8)
HERBE = [mat("#4f8a4a", 0.85), mat("#61994f", 0.85), mat("#3f7a46", 0.85)]


def fenetre(lot, x, y, z, w, h, groupe, volets=None):
    """Une fenêtre à croisillons sur une façade tournée vers -y."""
    lot.pave(VITRES[groupe], x, y - 0.02, z, w, 0.05, h)
    for c in (-1, 1):
        lot.pave(FONCE, x + c * w / 2, y - 0.05, z - 0.05, 0.09, 0.14, h + 0.1)
    lot.pave(FONCE, x, y - 0.05, z + h - 0.02, w + 0.18, 0.16, 0.1)
    lot.pave(BOIS, x, y - 0.1, z - 0.1, w + 0.28, 0.28, 0.1)
    lot.pave(FONCE, x, y - 0.05, z, 0.05, 0.06, h)
    lot.pave(FONCE, x, y - 0.05, z + h * 0.5, w, 0.06, 0.05)
    if volets:
        for c in (-1, 1):
            lot.pave(volets, x + c * (w / 2 + 0.26), y - 0.08, z - 0.02, 0.4, 0.07, h + 0.04, rz=c * 0.12)
    p = lot.ou @ Vector((x, y - 0.55, z + h * 0.4))
    LAMPES[groupe].append((p, 26 * w * h))


def pan(lot, teintes, a, b, haut, pente, rang=0.34):
    """Un pan de toit : des rangées de tuiles, de l'égout `a`-`b` jusqu'au faîte."""
    a, b, monte = Vector(a), Vector(b), Vector(pente)
    long_, large = monte.length, (b - a).length
    droite = (b - a).normalized()
    n = droite.cross(monte).normalized()
    if n.z < 0:
        n = -n
    base = Matrix((droite, monte.normalized(), n)).transposed().to_4x4()
    for j in range(int(long_ / rang) + 1):
        x = -0.15 * (j % 2)
        while x < large:
            w = alea.uniform(0.26, 0.4)
            p = a + droite * (x + w / 2) + monte.normalized() * (j * rang + 0.1 + alea.uniform(-0.03, 0.03)) + n * (0.07 + alea.uniform(0, 0.03))
            ou = Matrix.Translation(p) @ base @ Euler((0.13, alea.uniform(-0.03, 0.03), alea.uniform(-0.04, 0.04))).to_matrix().to_4x4()
            lot.brut(alea.choice(teintes), ou, w * 0.96, rang * 1.5, 0.07)
            x += w
    # Le dessous, pour qu'on ne voie pas au travers.
    q = [a, b, b + monte, a + monte]
    lot.faces(FONCE, q, [[0, 1, 2, 3]])


def maison(x, y, rz, w, d, h, toit, crepi, groupe, pignon=True, etage=True, cheminee=1, volets="#3f7f86", k=1.0):
    lot = Lot(place(x, y, relief(x, y) - 0.1, rz=rz, k=k))
    mur, tuiles, v = CREPIS[crepi], TOITS[toit], mat(volets, 0.6, bump=0.1)
    f = -d / 2
    for i in range(int(w / 0.5) + 1):
        for r in range(2):
            lot.pave(alea.choice(PIERRE), -w / 2 + i * w / int(w / 0.5), f - 0.02, r * 0.3, 0.46, 0.2, 0.28, rz=alea.uniform(-0.05, 0.05))
    lot.pave(PIERRE[1], 0, 0, 0, w + 0.05, d + 0.05, 0.6)
    bas = h * (0.5 if etage else 1.0)
    lot.pave(mur, 0, 0, 0.5, w, d, bas - 0.5)
    sup, av = w + (0.44 if etage else 0), f - (0.24 if etage else 0)
    if etage:
        lot.pave(mur, 0, -0.02, bas, sup, d + 0.44, h - bas)
        for i in range(6):
            lot.pave(FONCE, -w / 2 + i * w / 5, f - 0.18, bas - 0.12, 0.13, 0.4, 0.14)
    # Les colombages, de face et de côté.
    for z in ({0.55, bas, bas + 0.1, h - 0.08} if etage else {0.55, h - 0.08}):
        front, larg = (av, sup) if z >= bas and etage else (f, w)
        lot.pave(FONCE, 0, front - 0.03, z - 0.07, larg + 0.08, 0.1, 0.16)
        for c in (-1, 1):
            lot.pave(FONCE, c * (larg / 2 + 0.02), 0, z - 0.07, 0.1, d + (0.44 if z >= bas and etage else 0), 0.16)
    for n, (z0, z1, front, larg) in enumerate([(0.55, bas, f, w), (bas, h, av, sup)] if etage else [(0.55, h, f, w)]):
        for t in (-0.5, -0.17, 0.17, 0.5):
            lot.pave(FONCE, t * (larg - 0.1), front - 0.03, z0, 0.14, 0.1, z1 - z0)
        for c in (-1, 1):
            for t in (-0.5, 0, 0.5):
                lot.pave(FONCE, c * (larg / 2 + 0.02), t * d, z0, 0.1, 0.14, z1 - z0)
            if n or not etage:
                lot.poutre(FONCE, (c * larg * 0.49, front - 0.03, z0), (c * larg * 0.2, front - 0.03, z1), 0.12, 0.09)
    ph = w * 0.62
    deb = 0.4
    if pignon:
        half = sup / 2 + deb
        pente = (half, 0, ph * half / (sup / 2))
        z0 = h - ph * deb / (sup / 2)
        y0, y1 = av - deb, d / 2 + deb
        pan(lot, tuiles, (-half, y0, z0), (-half, y1, z0), 0, pente)
        pan(lot, tuiles, (half, y1, z0), (half, y0, z0), 0, (-half, 0, pente[2]))
        lot.faces(mur, [(-sup / 2, av, h), (sup / 2, av, h), (0, av, h + ph)], [[0, 1, 2]])
        lot.poutre(FONCE, (0, av - 0.03, h), (0, av - 0.03, h + ph - 0.1), 0.14, 0.1)
        lot.poutre(FONCE, (-sup * 0.24, av - 0.03, h + ph * 0.45), (sup * 0.24, av - 0.03, h + ph * 0.45), 0.13, 0.1)
        for c in (-1, 1):
            lot.poutre(BOIS, (c * half, y0, z0 - 0.02), (0, y0, h + ph + 0.02), 0.2, 0.12)
        lot.poutre(BOIS, (0, y0 - 0.1, h + ph + 0.12), (0, y1, h + ph + 0.12), 0.24, 0.2)
        fenetre(lot, 0, av, h + ph * 0.12, 0.62, 0.62, groupe)
        cx, cy, cz = sup * 0.27, d * 0.12, h + ph * 0.3
    else:
        half = d / 2 + 0.22 + deb
        ph = d * 0.62
        z0 = h - ph * deb / (d / 2 + 0.22)
        pente = (0, half, ph * half / (d / 2 + 0.22))
        x0 = sup / 2 + deb
        pan(lot, tuiles, (-x0, -half, z0), (x0, -half, z0), 0, pente)
        pan(lot, tuiles, (x0, half, z0), (-x0, half, z0), 0, (0, -half, pente[2]))
        for c in (-1, 1):
            lot.faces(mur, [(c * sup / 2, -d / 2 - 0.22, h), (c * sup / 2, d / 2 + 0.22, h), (c * sup / 2, 0, h + ph)], [[0, 1, 2]])
            lot.poutre(BOIS, (c * x0, -half, z0), (c * x0, 0, h + ph + 0.02), 0.12, 0.2)
            lot.poutre(BOIS, (c * x0, half, z0), (c * x0, 0, h + ph + 0.02), 0.12, 0.2)
        lot.poutre(BOIS, (-x0, 0, h + ph + 0.12), (x0, 0, h + ph + 0.12), 0.24, 0.22)
        cx, cy, cz = sup * 0.3, 0.1, h + ph * 0.45
    if cheminee:
        for r in range(6):
            lot.pave(alea.choice(PIERRE), cx, cy, cz + r * 0.32, 0.66 + alea.uniform(-0.04, 0.04), 0.66, 0.31, rz=alea.uniform(-0.04, 0.04))
        lot.pave(PIERRE[1], cx, cy, cz + 1.92, 0.86, 0.86, 0.14)
        FUMEES.append(lot.ou @ Vector((cx, cy, cz + 2.1)))
    # La porte, sa lanterne, et les fenêtres.
    porte = -w * 0.02 if w > 3 else 0
    lot.pave(FONCE, porte, f - 0.05, 0.05, 1.06, 0.16, 1.72)
    lot.pave(mat("#7a4526", 0.6, bump=0.2), porte, f - 0.12, 0.08, 0.84, 0.1, 1.55)
    for c in (-0.2, 0, 0.2):
        lot.pave(FONCE, porte + c, f - 0.18, 0.1, 0.03, 0.02, 1.5)
    lot.pave(PIERRE[0], porte, f - 0.4, 0, 1.3, 0.7, 0.14)
    for c in (-1, 1):
        fenetre(lot, c * w * 0.32, f, 1.0, 0.62, 0.72, groupe, v if w > 3.4 else None)
    if etage:
        for c in (-1, 0, 1):
            fenetre(lot, c * sup * 0.33, av, bas + 0.45, 0.6, 0.72, groupe if c else 1 - groupe)
    lot.pose(0.025)
    return lot


def eglise(x, y):
    z = relief(x, y) - 0.2
    lot = Lot(place(x, y, z))
    A, B = mat("#cfc4b4", 0.9, bump=0.25, grain=4, autre="#b5a898"), PIERRE[0]
    lot.pave(A, 0, 0, 0, 3.0, 3.0, 8.4)
    for zz in (0, 3.6, 6.2, 8.3):
        lot.pave(B, 0, 0, zz, 3.3, 3.3, 0.26)
    for c in (-1, 1):
        for t in range(12):
            for d in (-1.5, 1.5):
                lot.pave(alea.choice(PIERRE), c * 1.5, d, 0.3 + t * 0.66, 0.5 + 0.14 * (t % 2), 0.4, 0.5)
    # La nef, derrière.
    lot.pave(A, 2.9, 1.4, 0, 6.2, 3.6, 3.6)
    pan(lot, TOITS[1], (-0.2, -0.8, 3.4), (6.4, -0.8, 3.4), 0, (0, 2.2, 2.5))
    pan(lot, TOITS[1], (6.4, 3.6, 3.4), (-0.2, 3.6, 3.4), 0, (0, -2.2, 2.5))
    for i in range(3):
        fenetre(lot, 2.3 + i * 1.5, -0.42, 1.3, 0.55, 1.4, 1)
    # La flèche.
    o = Vector((0, 0, 8.5))
    coins = [Vector((c * 1.95, d * 1.95, 8.4)) for c, d in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    pointe = Vector((0, 0, 14.4))
    for i in range(4):
        a, b = coins[i], coins[(i + 1) % 4]
        mid = (a + b) / 2
        monte = pointe - mid
        droite, haut = (b - a).normalized(), monte.normalized()
        n = droite.cross(haut)
        if n.z < 0:
            n = -n
        base = Matrix((droite, haut, n)).transposed().to_4x4()
        rangs = 20
        for j in range(rangs):
            t = j / rangs
            larg = (b - a).length * (1 - t)
            c = max(1, round(larg / 0.36))
            for q in range(c):
                p = mid + monte * t + droite * ((q + 0.5) / c - 0.5) * larg + n * 0.05
                ou = Matrix.Translation(p) @ base @ Euler((0.12, 0, alea.uniform(-0.04, 0.04))).to_matrix().to_4x4()
                lot.brut(alea.choice(TOITS[1]), ou, larg / c * 0.97, monte.length / rangs * 1.5, 0.07)
    lot.faces(FONCE, coins + [pointe], [[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]])
    lot.pave(FER, 0, 0, 14.2, 0.1, 0.1, 1.5)
    lot.pave(FER, 0, 0, 15.1, 0.7, 0.1, 0.1)
    lot.pave(FONCE, 0, -1.52, 0.2, 1.5, 0.12, 2.1)
    lot.pave(mat("#7a4526", 0.6, bump=0.2), 0, -1.58, 0.2, 1.2, 0.12, 1.95)
    for c in (-0.42, 0.42):
        fenetre(lot, c, -1.52, 6.75, 0.5, 1.2, 0)
    lot.pose(0.03)
    # La rosace.
    ou = place(x, y - 1.53, z + 4.95, rx=math.pi / 2)
    tour([(0.78, 0), (0.78, 0.04)], VITRES[1], ou, 32, False)
    tour([(0.76, -0.02), (0.96, -0.02), (0.96, 0.14), (0.76, 0.14), (0.76, -0.02)], PIERRE[0], ou, 32, False)
    r = Lot(place(x, y - 1.6, z + 4.95))
    for i in range(6):
        a = i / 6 * math.pi
        r.poutre(PIERRE[1], (-math.cos(a) * 0.78, 0, -math.sin(a) * 0.78), (math.cos(a) * 0.78, 0, math.sin(a) * 0.78), 0.06)
    r.pose(0)
    tour([(0.2, 0.05), (0.2, 0.16)], PIERRE[0], ou, 20, False)
    LAMPES[1].append((Vector((x, y - 2.3, z + 4.95)), 60))


# --- Le sol, le chemin et l'herbe ---------------------------------------------------------
def chemin(x, y):
    """Vrai sur la place et le long du chemin qui monte à l'église."""
    axe = -0.5 + 1.5 * math.sin((y + 21) / 14) * max(0.0, 1 - abs(y + 4) / 40)
    large = 2.3 + 0.5 * math.sin(y * 0.8)
    place_ = (x / 7.2) ** 2 + ((y - 1.5) / 4.6) ** 2
    return min(abs(x - axe) / large, place_)


def sol():
    n, v, f, teintes = 240, [], [], []
    xs = [(-1 + 2 * i / n) for i in range(n + 1)]
    ys = [-22 + 92 * (j / 160) ** 1.7 for j in range(161)]
    for y in ys:
        for t in xs:
            x = t * (18 + (y + 22) * 0.95)
            c = chemin(x, y)
            v.append((x, y, relief(x, y) - (0.05 if c < 1 else 0)))
            teintes.append(max(0.0, min(1.0, (1.25 - c) / 0.35)) if y < 22 else 0.0)
    for j in range(160):
        for i in range(n):
            a = j * (n + 1) + i
            f.append([a, a + 1, a + n + 2, a + n + 1])
    m = bpy.data.materials.new("sol")
    m.use_nodes = True
    nt = m.node_tree
    N, L = nt.nodes, nt.links
    b = next(q for q in N if q.type == "BSDF_PRINCIPLED")
    b.inputs["Roughness"].default_value = 0.9
    geo, att = N.new("ShaderNodeNewGeometry"), N.new("ShaderNodeVertexColor")
    att.layer_name = "chemin"
    vo, no = N.new("ShaderNodeTexVoronoi"), N.new("ShaderNodeTexNoise")
    vo.feature, vo.inputs["Scale"].default_value = "DISTANCE_TO_EDGE", 1.7
    no.inputs["Scale"].default_value, no.inputs["Detail"].default_value = 0.9, 6
    L.new(geo.outputs["Position"], vo.inputs["Vector"])
    L.new(geo.outputs["Position"], no.inputs["Vector"])
    pave, herbe, mix, joint = (N.new("ShaderNodeValToRGB") for _ in range(4))
    for r, (p, a), (q, c) in ((herbe, (0.35, "#3d6b3c"), (0.68, "#6f9a4c")), (pave, (0.3, "#9a8a78"), (0.7, "#c2ae90"))):
        e = r.color_ramp.elements
        e[0].position, e[0].color, e[1].position, e[1].color = p, lin(a), q, lin(c)
        L.new(no.outputs[0], r.inputs[0])
    e = joint.color_ramp.elements
    e[0].position, e[0].color, e[1].position, e[1].color = 0.02, (0.25, 0.25, 0.25, 1), 0.11, (1, 1, 1, 1)
    L.new(vo.outputs[0], joint.inputs[0])
    mul, fin = N.new("ShaderNodeMixRGB"), N.new("ShaderNodeMixRGB")
    mul.blend_type, mul.inputs[0].default_value = "MULTIPLY", 1
    L.new(pave.outputs[0], mul.inputs[1])
    L.new(joint.outputs[0], mul.inputs[2])
    L.new(att.outputs["Color"], fin.inputs[0])
    L.new(herbe.outputs[0], fin.inputs[1])
    L.new(mul.outputs[0], fin.inputs[2])
    L.new(fin.outputs[0], b.inputs["Base Color"])
    bu = N.new("ShaderNodeBump")
    bu.inputs["Strength"].default_value = 0.6
    L.new(joint.outputs[0], bu.inputs["Height"])
    L.new(bu.outputs[0], b.inputs["Normal"])
    o = objet(v, f, m, lisse=True)
    couche = o.data.color_attributes.new("chemin", "FLOAT_COLOR", "POINT")
    couche.data.foreach_set("color", [q for t in teintes for q in (t, t, t, 1)])


def herbes():
    lots = [([], []) for _ in HERBE]
    for _ in range(9000 if ESSAI else 26000):
        y = -19.5 + 34 * alea.random() ** 1.6
        x = alea.uniform(-1, 1) * (9 + (y + 21) * 0.75)
        if chemin(x, y) < 1.08 or abs(x) < 3 and y > 16:
            continue
        v, f = lots[alea.randrange(3)]
        z, h = relief(x, y), alea.uniform(0.12, 0.42)
        for _ in range(3):
            a, p = alea.uniform(0, math.tau), alea.uniform(0.05, 0.2)
            dx, dy = math.cos(a) * 0.025, math.sin(a) * 0.025
            n = len(v)
            v += [(x - dx, y - dy, z), (x + dx, y + dy, z), (x + math.sin(a) * p, y - math.cos(a) * p, z + h)]
            f.append([n, n + 1, n + 2])
    for (v, f), m in zip(lots, HERBE):
        objet(v, f, m)


def sapin(m1, m2, etages=9, seed=1):
    """Un sapin : des couronnes de branches pointues qui retombent."""
    r = random.Random(seed)
    v, f = [], []
    for e in range(etages):
        t = e / etages
        z, long_ = 0.9 + 6.4 * t, 2.1 * (1 - t) ** 0.85 + 0.18
        n = max(7, round(17 * (1 - t) + 5))
        for i in range(n):
            a = (i + 0.5 * (e % 2) + r.uniform(-0.2, 0.2)) / n * math.tau
            l = long_ * r.uniform(0.8, 1.12)
            u, w = Vector((math.cos(a), math.sin(a), 0)), Vector((-math.sin(a), math.cos(a), 0))
            b = 0.28 * l + 0.1
            c = Vector((0, 0, z))
            k = len(v)
            v += [c + Vector((0, 0, 0.85 * (1 - t * 0.5))), c + u * l * 0.55 - w * b + Vector((0, 0, -0.05)), c + u * l + Vector((0, 0, -0.42 * l * 0.6)), c + u * l * 0.55 + w * b + Vector((0, 0, -0.05)), c + u * l * 0.6 + Vector((0, 0, 0.24)), c + u * l * 0.3 + Vector((0, 0, -0.2))]
            f += [[k, k + 1, k + 4], [k + 1, k + 2, k + 4], [k + 2, k + 3, k + 4], [k + 3, k, k + 4], [k + 1, k + 5, k + 2], [k + 5, k + 3, k + 2]]
    o = objet(v, f, m1)
    o.data.materials.append(m2)
    for i, p in enumerate(o.data.polygons):
        p.material_index = 1 if (i // 6) % 3 == 0 else 0
    tour([(0.24, 0), (0.17, 1.4), (0.05, 6)], FONCE, cotes=8).parent = o
    return o


def foret():
    a = [sapin(mat("#2f6a4a", 0.85), mat("#3c7d52", 0.85), 9, i) for i in range(3)]
    for o in a:
        o.location = (0, -200, 0)
    def plante(x, y, k):
        copie(alea.choice(a), place(x, y, relief(x, y) - 0.15, alea.uniform(-0.03, 0.03), alea.uniform(-0.03, 0.03), alea.uniform(0, 6), (k, k, k * alea.uniform(0.95, 1.2))))
    for _ in range(420):
        y = 27 + 38 * alea.random()
        x = alea.uniform(-1, 1) * (24 + y * 0.85)
        plante(x, y, alea.uniform(0.75, 1.35))
    for x, y, k in ((-19, 14, 1.3), (-16.5, 19, 1.2), (-22, 9, 1.5), (18.5, 15, 1.25), (22, 9, 1.5), (16, 20, 1.1), (-13, 23, 1.15), (12.5, 23.5, 1.1), (-9.4, 21, 0.9), (9.5, 20.5, 0.8), (-25, 14, 1.5), (26, 15, 1.5)):
        plante(x, y, k)


def montagnes():
    for y, h, n, c, d in ((120, 50, 9, "#5c6a92", "#7d8bb0"), (92, 31, 13, "#465a72", "#5f7688")):
        pts, m = [], mat(c, 1, autre=d, grain=0.15)
        r = random.Random(int(y))
        v, f = [], []
        for i in range(n * 8 + 1):
            t = i / (n * 8)
            x = (t - 0.5) * y * 2.7
            z = h * (0.45 + 0.35 * math.sin(t * n * 2.1 + y) + 0.2 * math.sin(t * n * 5.3)) + r.uniform(-0.055, 0.055) * h
            z *= 0.6 + 0.4 * min(1, abs(t - 0.5) * 3)
            v += [(x, y, max(3, z)), (x, y - h * 1.4, 0)]
            if i:
                k = 2 * i
                f.append([k - 2, k - 1, k + 1, k])
        objet(v, f, m, lisse=True)


# --- Ce qui fait vivre la place -----------------------------------------------------------
def puits(x, y):
    z = relief(x, y)
    lot = Lot(place(x, y, z, rz=0.3))
    for r in range(4):
        for i in range(14):
            a = (i + 0.5 * (r % 2)) / 14 * math.tau
            lot.pave(alea.choice(PIERRE), math.cos(a) * 0.92, math.sin(a) * 0.92, r * 0.24, 0.3, 0.4, 0.23, rz=a)
    for c in (-1, 1):
        lot.pave(BOIS, c * 0.95, 0, 0.2, 0.17, 0.17, 2.3)
    lot.poutre(BOIS, (-1.05, 0, 2.1), (1.05, 0, 2.1), 0.15)
    pan(lot, TOITS[2], (-1.35, -0.95, 2.3), (1.35, -0.95, 2.3), 0, (0, 0.98, 0.85), 0.28)
    pan(lot, TOITS[2], (1.35, 0.95, 2.3), (-1.35, 0.95, 2.3), 0, (0, -0.98, 0.85), 0.28)
    lot.pose(0.03)
    tour([(0.17, 0), (0.22, 0.34)], BOIS, place(x + 0.1, y, z + 1.15), 16)
    tuyau(FER, [(x + 0.1, y, z + 1.45), (x + 0.1, y, z + 2.1)], 0.02)


def feu(x, y):
    z = relief(x, y)
    for i in range(13):
        a = i / 13 * math.tau
        boule(alea.choice(PIERRE), x + math.cos(a) * 0.95, y + math.sin(a) * 0.95, z + 0.08, 0.24, (1, 1, 0.8), fin=10)
    for i in range(6):
        a = i / 6 * math.tau + 0.3
        tuyau(FONCE, [(x + math.cos(a) * 0.72, y + math.sin(a) * 0.72, z + 0.08), (x - math.cos(a) * 0.05, y - math.sin(a) * 0.05, z + 0.62)], 0.1)
    for i in range(8):
        boule(VITRES[0], x + alea.uniform(-0.4, 0.4), y + alea.uniform(-0.3, 0.3), z + 0.1, 0.13, (1, 1, 0.6), fin=8)
    FEUX.append(Vector((x, y, z + 0.25)))
    LAMPES[0].append((Vector((x, y - 0.1, z + 1.1)), 330))
    for a, r in ((2.6, 2.1), (0.4, 2.2)):
        bx, by = x + math.cos(a) * r, y + math.sin(a) * r * 0.8
        tuyau(BOIS, [(bx - 0.7, by - 0.2, z + 0.26), (bx + 0.7, by + 0.2, z + 0.26)], 0.23)


def lanterne(x, y, groupe, sens=1):
    z = relief(x, y)
    lot = Lot(place(x, y, z))
    lot.pave(BOIS, 0, 0, 0, 0.16, 0.16, 2.7)
    lot.poutre(BOIS, (0, 0, 2.55), (0.75 * sens, 0, 2.6), 0.11)
    lot.poutre(BOIS, (0, 0, 2.1), (0.42 * sens, 0, 2.55), 0.08)
    lot.pave(VITRES[groupe], 0.66 * sens, 0, 1.98, 0.21, 0.21, 0.32)
    for a in (-0.12, 0.12):
        for b in (-0.12, 0.12):
            lot.pave(FER, 0.66 * sens + a, b, 1.95, 0.04, 0.04, 0.38)
    lot.pave(FER, 0.66 * sens, 0, 1.92, 0.32, 0.32, 0.05)
    lot.pave(FER, 0.66 * sens, 0, 2.31, 0.34, 0.34, 0.06)
    lot.pose(0.01)
    LAMPES[groupe].append((Vector((x + 0.66 * sens, y - 0.4, z + 2.1)), 45))


def barriere(points):
    lot = Lot()
    for (x, y), (u, v) in zip(points, points[1:]):
        n = max(1, round(math.dist((x, y), (u, v)) / 0.75))
        for i in range(n):
            t = i / n
            a, b = x + (u - x) * t, y + (v - y) * t
            lot.pave(BOIS, a, b, relief(a, b) - 0.1, 0.13, 0.13, alea.uniform(0.95, 1.15), rx=alea.uniform(-0.05, 0.05), ry=alea.uniform(-0.06, 0.06))
        for h in (0.4, 0.75):
            lot.poutre(BOIS, (x, y - 0.08, relief(x, y) + h), (u, v - 0.08, relief(u, v) + h + alea.uniform(-0.05, 0.05)), 0.1, 0.06)
    lot.pose(0.015)


def bricoles():
    def tonneau(x, y, k=1.0):
        z = relief(x, y)
        tour([(0.3, 0), (0.37, 0.25), (0.38, 0.45), (0.37, 0.65), (0.3, 0.9), (0.27, 0.9), (0.27, 0.84)], mat("#8a5a34", 0.7, bump=0.25), place(x, y, z, k=k), 20)
        for h in (0.2, 0.68):
            tour([(0.37, h), (0.395, h), (0.395, h + 0.07), (0.37, h + 0.07)], FER, place(x, y, z, k=k), 20)
    def citrouille(x, y, k):
        z = relief(x, y)
        for i in range(9):
            a = i / 9 * math.tau
            boule(mat("#e0762a", 0.5, autre="#c95f1e"), x + math.cos(a) * 0.17 * k, y + math.sin(a) * 0.17 * k, z + 0.2 * k, 0.2 * k, (1, 1, 1.05), fin=14)
        tuyau(mat("#5a7a3a"), [(x, y, z + 0.36 * k), (x + 0.04 * k, y, z + 0.52 * k), (x + 0.14 * k, y, z + 0.6 * k)], 0.045 * k)
    for x, y in ((-6.2, 4.0), (-6.95, 3.7), (6.2, 5.0), (9.0, 1.0)):
        tonneau(x, y)
    for x, y, k in ((-7.4, -7.2, 1.3), (-6.55, -7.8, 0.95), (6.7, -7.4, 1.25), (7.5, -8.0, 0.9), (-5.3, 3.4, 0.9), (5.0, -8.8, 0.8)):
        citrouille(x, y, k)
    # Une charrette de foin.
    x, y = 6.7, -1.6
    z = relief(x, y)
    lot = Lot(place(x, y, z, rz=-0.35))
    lot.pave(BOIS, 0, 0, 0.62, 2.3, 1.2, 0.12)
    for c in (-0.6, 0.6):
        for i in range(6):
            lot.pave(BOIS, -1 + i * 0.4, c, 0.7, 0.1, 0.07, 0.5)
        lot.pave(BOIS, 0, c, 1.12, 2.35, 0.09, 0.1)
        lot.poutre(BOIS, (-1.1, c * 0.7, 0.66), (-2.5, c * 0.7, 0.2), 0.1)
    lot.pose(0.02)
    ou = place(x, y, z, rz=-0.35)
    for i in range(170):
        a, r = alea.uniform(0, math.tau), alea.random() ** 0.5
        p = ou @ Vector((math.cos(a) * r * 0.95, math.sin(a) * r * 0.45, 0.8 + 0.6 * (1 - r * r) * alea.uniform(0.5, 1)))
        q = p + Vector((alea.uniform(-0.4, 0.4), alea.uniform(-0.3, 0.3), alea.uniform(-0.12, 0.2)))
        tuyau(mat("#d9b04e" if i % 2 else "#c4983c", 0.9), [p, q], 0.035, fin=2)
    for c in (-0.72, 0.72):
        m = ou @ place(0.25, c, 0.5, rx=math.pi / 2)
        tour([(0.42, -0.05), (0.52, -0.05), (0.52, 0.05), (0.42, 0.05), (0.42, -0.05)], FONCE, m, 24, False)
        tour([(0.1, -0.08), (0.1, 0.08)], FONCE, m, 12, False)
        r = Lot(m)
        for i in range(4):
            a = i / 4 * math.pi
            r.poutre(BOIS, (-math.cos(a) * 0.45, -math.sin(a) * 0.45, 0), (math.cos(a) * 0.45, math.sin(a) * 0.45, 0), 0.06)
        r.pose(0)
    # Des buissons au pied des murs.
    for x, y, k in ((-9.7, 2.0, 0.8), (-4.6, 9.2, 0.7), (4.4, 10.0, 0.7), (10.1, 2.2, 0.8), (-3.4, 14.5, 0.8), (3.6, 14.2, 0.7), (-10.4, -4.2, 1.0), (10.6, -4.6, 1.0)):
        for _ in range(26):
            a, r = alea.uniform(0, math.tau), alea.random() ** 0.5 * k
            boule(alea.choice(HERBE), x + math.cos(a) * r, y + math.sin(a) * r * 0.6, relief(x, y) + 0.45 * k * alea.random(), 0.3 * k * alea.uniform(0.6, 1), fin=8)


# --- La scène -------------------------------------------------------------------------------
sol()
herbes()
montagnes()
foret()
eglise(-0.4, 20)
maison(-9.3, 4.6, 0.5, 4.3, 4.0, 4.6, 0, 0, 0, volets="#3f7f86")
maison(-5.3, 11.2, 0.22, 3.7, 3.6, 4.4, 1, 1, 1, pignon=False, volets="#a8493a")
maison(-14.6, 9.8, 0.55, 4.0, 3.8, 3.0, 2, 2, 1, etage=False, volets="#5a7a4a")
maison(9.0, 5.4, -0.46, 4.2, 4.0, 4.7, 1, 2, 1, volets="#a8493a")
maison(5.0, 12.0, -0.2, 3.6, 3.5, 4.3, 0, 3, 0, pignon=False, volets="#4a5a9a")
maison(14.6, 10.4, -0.55, 4.2, 3.8, 3.0, 0, 0, 0, etage=False, volets="#3f7f86")
maison(-10.2, 17.0, 0.35, 3.6, 3.4, 4.2, 0, 2, 0, volets="#5a7a4a")
maison(9.8, 17.6, -0.35, 3.6, 3.4, 4.2, 2, 1, 1, volets="#3f7f86")
maison(-15.2, -1.8, 0.95, 4.4, 4.2, 4.5, 2, 3, 1, volets="#4a5a9a")
maison(15.4, -1.6, -0.95, 4.4, 4.2, 4.5, 0, 1, 0, volets="#5a7a4a")
puits(-4.3, 1.2)
feu(1.6, 2.2)
lanterne(-3.3, 6.6, 1)
lanterne(3.4, 7.4, 0, -1)
lanterne(-6.7, -4.4, 0)
lanterne(6.4, -5.0, 1, -1)
barriere([(-13, -7.2), (-10, -6.3), (-7.4, -5.9)])
barriere([(13, -7.4), (10, -6.6), (7.2, -6.3)])
bricoles()

ampoules = []
for groupe, liste in enumerate(LAMPES):
    ampoules.append([lampe(p, "#ff9a3c", e * 0.6, 0.25) for p, e in liste])


def fenetres(force):
    """Allume chaque groupe de fenêtres à cette force."""
    for g, k in enumerate(force):
        b = next(n for n in VITRES[g].node_tree.nodes if n.type == "BSDF_PRINCIPLED")
        b.inputs["Base Color"].default_value = lin("#ffb84d" if k else "#2a3350")
        b.inputs["Emission Color"].default_value = lin("#ffab3d")
        b.inputs["Emission Strength"].default_value = 2.1 * k
        for o in ampoules[g]:
            o.hide_render = not k


def ouvre(nom):
    return Image.open(TMP / f"{nom}.png").convert("RGBA")


def voile(nom, teinte, fort):
    """Le lointain se fond dans l'air."""
    a = np.asarray(ouvre(nom)).astype(float)
    h = a.shape[0]
    y = np.linspace(0, 1, h)[:, None]
    k = np.clip(1 - abs(y - 0.40) / 0.16, 0, 1) ** 1.5 * fort
    for c in range(3):
        a[..., c] = a[..., c] * (1 - k) + teinte[c] * k
    return Image.fromarray(a.clip(0, 255).astype("uint8"), "RGBA")


soleil = lampe((22, 34, 26), "#a9c0ff", 4.4, 0.03, "SUN", (0, 0, 0))
face = lampe((-16, -30, 22), "#7f8fe0", 0.8, 0.3, "SUN", (0, 5, 0))
only = [a for a in sys.argv[1:] if not a.startswith("-")]
if not only or "nuit" in only:
    ciel("#3a4690", 0.55)
    fenetres((0, 0))
    rendre(TMP / "nuit.png")
if not only or "lueurs" in only:
    ciel("#000000", 0)
    soleil.hide_render = face.hide_render = True
    for g in (0, 1):
        fenetres((1 - g, g))
        rendre(TMP / f"lueur{g}.png")
    soleil.hide_render = face.hide_render = False
if not only or "jour" in only:
    ciel("#a9cdf5", 0.95)
    fenetres((0, 0))
    soleil.data.color, soleil.data.energy = lin("#fff0cf")[:3], 4.6
    soleil.rotation_euler = (Vector((0, 0, 0)) - Vector((-20, -16, 22))).to_track_quat("-Z", "Y").to_euler()
    face.data.color, face.data.energy = lin("#ffd9a8")[:3], 0.5
    face.rotation_euler = (Vector((0, 5, 0)) - Vector((22, -26, 12))).to_track_quat("-Z", "Y").to_euler()
    rendre(TMP / "jour.png")

vue_ = lambda p: [round(float(c), 4) for c in (lambda q: (q.x, 1 - q.y, 1 / q.z))(world_to_camera_view(s, oeil, p))]
(SORTIE / "village.json").write_text(json.dumps({
    "taille": [W, H],
    "fumees": sorted(vue_(p) for p in FUMEES if 0 < vue_(p)[0] < 1),
    "feu": vue_(FEUX[0]),
}, separators=(",", ":")) + "\n")
sort = SORTIE if not ESSAI else TMP
if (TMP / "nuit.png").exists():
    voile("nuit", (58, 66, 138), 0.42).save(sort / "village-nuit.webp", quality=86, method=6, exact=False)
if (TMP / "jour.png").exists():
    voile("jour", (190, 220, 240), 0.38).save(sort / "village-jour.webp", quality=84, method=6)
if (TMP / "lueur0.png").exists():
    deux = []
    for g in (0, 1):
        a = Image.new("RGB", ouvre(f"lueur{g}").size)
        a.paste(ouvre(f"lueur{g}"), mask=ouvre(f"lueur{g}").getchannel("A"))
        b = np.asarray(a).astype(float)
        flou = np.asarray(a.filter(ImageFilter.GaussianBlur(a.width / 60))).astype(float)
        deux.append(Image.fromarray((b * 0.9 + flou * 0.55).clip(0, 255).astype("uint8")).resize((round(W * K * 0.7), round(H * K * 0.7)), Image.LANCZOS))
    w, h = deux[0].size
    pile = Image.new("RGB", (w, h * 2))
    pile.paste(deux[0], (0, 0))
    pile.paste(deux[1], (0, h))
    pile.save(sort / "village-lueurs.webp", quality=80, method=6)

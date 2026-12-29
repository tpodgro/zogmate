#!/usr/bin/env python3
"""Modélise les cartes des rôles de « Loup-garou ».

    python3 tools/gen-village-roles.py [--essai] [Wolf Seer …]      (demande bpy et Pillow)

Écrit dans `assets/jeux/` : `village-roles.webp`, les sept rôles puis le dos sur quatre
colonnes et deux rangées, `village-tetes.webp`, les mêmes en médaillons pour les petites
tailles, et `village-tombe.webp`. Le bandeau du bas reste vide : l'application et la page
web y écrivent le nom du rôle, dans la langue de chacun.
"""
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

sys.path.insert(0, str(Path(__file__).resolve().parent))
from volume import *  # noqa: E402,F403

ROOT = Path(__file__).resolve().parent.parent
SORTIE = ROOT / "assets/jeux"
ESSAI = "--essai" in sys.argv
CHOIX = [a for a in sys.argv[1:] if not a.startswith("-")]
TMP = Path("/tmp/roles")
TMP.mkdir(exist_ok=True)
CW, CH = 560, 800
K = 0.6 if ESSAI else 1.25
FIN = 20 if ESSAI else 64
ORDRE = ["Villager", "Wolf", "Seer", "Witch", "Hunter", "Cupid", "Girl"]
alea = random.Random(5)
# Les volutes des coins débordent un peu de la carte.
AIR = 1.035

# --- La flamme : un corps, deux yeux ------------------------------------------------------
PROFIL = [(0.02, -1.0), (0.42, -0.985), (0.68, -0.9), (0.85, -0.72), (0.94, -0.46), (0.95, -0.18), (0.89, 0.12), (0.77, 0.42), (0.62, 0.7), (0.46, 0.96), (0.31, 1.2), (0.18, 1.42), (0.08, 1.6), (0.015, 1.72)]


def penche(p):
    """La pointe de la flamme se courbe."""
    t = max(0.0, (p.z - 0.5) / 1.2)
    return Vector((p.x + 0.28 * t * t, p.y, p.z))


def rayon(z):
    """Le rayon du corps à cette hauteur."""
    for (a, y), (b, w) in zip(PROFIL, PROFIL[1:]):
        if y <= z <= w:
            return a + (b - a) * (z - y) / (w - y)
    return 0.1


def corps(bas, haut, coiffe=False):
    # Sous un chapeau, la pointe ne dépasse pas.
    profil = [q for q in PROFIL if q[1] < 0.9] + [(0.3, 0.92), (0.02, 0.96)] if coiffe else PROFIL
    o = tour(profil, degrade(bas, haut, -1.1, 0.75, 0.42, sss=0.25, bump=0.02), cotes=64, tordre=penche, subdiv=1)
    return o


def surface(x, z, plus=0.0):
    """Le point de la face avant du corps, à cette place."""
    r = rayon(z)
    return Vector((x, -math.sqrt(max(0.01, r * r - x * x)) - plus, z))


def pose(o, x, z, plus=0.0, rz=0.0, k=1.0):
    """Pose un objet dessiné face à -y contre le visage."""
    p, r = surface(x, z, plus), rayon(z)
    o.matrix_world = place(*p, rz=math.asin(max(-0.99, min(0.99, x / r))) * 0.8 + rz, k=k) @ o.matrix_world
    return o


NOIR = lambda: mat("#120d18", 0.12, vernis=1.0)
BLANC = lambda: mat("#ffffff", 0.3, glow=0.8)


def yeux(ecart=0.33, z=0.02, w=0.125, h=0.18, iris=None, ferme=False, seul=None):
    for c in (-1, 1):
        if seul is not None and c != seul:
            continue
        if ferme:
            pose(tuyau(mat("#2a1420", 0.5), [(-0.14, 0, 0.04), (-0.05, -0.02, -0.05), (0.05, -0.02, -0.05), (0.14, 0, 0.04)], 0.028), c * ecart, z, 0.01)
            continue
        if iris:
            pose(boule(mat(iris, 0.2, glow=1.5), 0, 0, 0, 1, (w * 1.15, 0.06, h * 0.95), fin=28), c * ecart, z, -0.02)
            pose(boule(NOIR(), 0, 0, 0, 1, (0.036, 0.05, h * 0.75), fin=20), c * ecart, z, 0.025)
        else:
            pose(boule(NOIR(), 0, 0, 0, 1, (w, 0.06, h), fin=28), c * ecart, z, -0.015)
        pose(boule(BLANC(), 0, 0, 0, 1, (0.042, 0.02, 0.05), fin=14), c * ecart - 0.035, z + h * 0.45, 0.045)
        if not iris:
            pose(boule(BLANC(), 0, 0, 0, 1, (0.02, 0.012, 0.022), fin=10), c * ecart + 0.045, z - h * 0.4, 0.042)


def sourcils(couleur, bas, haut, z=0.33, ecart=0.34, e=0.045):
    for c in (-1, 1):
        a = surface(c * (ecart - 0.17), z + bas, 0.02)
        b = surface(c * ecart, z + (bas + haut) / 2 + 0.03, 0.05)
        d = surface(c * (ecart + 0.17), z + haut, 0.02)
        tuyau(mat(couleur, 0.7), [a, b, d], e, bout=e * 0.5)


def joues(couleur="#ff5a4a"):
    for c in (-1, 1):
        o = pose(boule(mat(couleur, 0.7), 0, 0, 0, 1, (0.12, 0.012, 0.07), fin=20), c * 0.56, -0.24, 0.0)
        del o


def bouche(w=0.14, z=-0.3, creux=0.09, e=0.028):
    tuyau(mat("#3a1420", 0.6), [surface(-w, z, 0.012), surface(-w * 0.5, z - creux, 0.018), surface(w * 0.5, z - creux, 0.018), surface(w, z, 0.012)], e)


def chapeau(profil, m, z, rx=0.0, ry=0.0, tordre=None, x=0.0, y=0.0):
    return tour(profil, m, place(x, y, z, rx, ry), 64, tordre=tordre, subdiv=1)


def decor(bas, haut, sol, z0=-1.2, z1=3.0):
    """La toile de fond et le sol."""
    m = degrade(bas, haut, z0, z1, 1.0, glow=0.75, objet=False)
    objet([(-9, 5.5, -3), (9, 5.5, -3), (9, 5.5, 9), (-9, 5.5, 9)], [[0, 1, 2, 3]], m)
    v, f, n = [], [], 60
    for j in range(n + 1):
        for i in range(n + 1):
            x, y = -7 + 14 * i / n, -8 + 13.6 * j / n
            v.append((x, y, -1.02 + 0.05 * math.sin(x * 2.1 + y) + max(0, y - 1.5) * 0.09))
            if i and j:
                k = j * (n + 1) + i
                f.append([k - n - 2, k - n - 1, k, k - 1])
    objet(v, f, sol, lisse=True)


def herbe(couleurs, nombre=1600, haut=0.3, creux=1.1):
    lots = [([], []) for _ in couleurs]
    for _ in range(nombre):
        x, y = alea.uniform(-4, 4), alea.uniform(-2.6, 4.5)
        if x * x + y * y < creux * creux:
            continue
        v, f = alea.choice(lots)
        for _ in range(3):
            a, h, p = alea.uniform(0, 6.3), haut * alea.uniform(0.5, 1.3), alea.uniform(0.03, 0.16)
            n = len(v)
            v += [(x - math.cos(a) * 0.022, y - math.sin(a) * 0.022, -1.05), (x + math.cos(a) * 0.022, y + math.sin(a) * 0.022, -1.05), (x + math.sin(a) * p, y - math.cos(a) * p, -1.02 + h)]
            f.append([n, n + 1, n + 2])
    for (v, f), c in zip(lots, couleurs):
        objet(v, f, mat(c, 0.8))


def sapins(couleurs, ou):
    for x, y, k in ou:
        r = random.Random(x * 7 + y)
        for e in range(6):
            t = e / 6
            n, prof = 11, []
            v, f = [(0, 0, (0.5 + t * 2.4 + 0.95) * k)], []
            for i in range(n * 2):
                a = i / (n * 2) * math.tau + e
                l = (0.95 * (1 - t) + 0.12) * (1.0 if i % 2 else 0.68) * r.uniform(0.92, 1.08) * k
                v.append((math.cos(a) * l, math.sin(a) * l, (0.5 + t * 2.4 - (0.16 if i % 2 else 0)) * k))
            for i in range(n * 2):
                f.append([0, 1 + i, 1 + (i + 1) % (n * 2)])
            objet(v, f, mat(couleurs[e % len(couleurs)], 0.9), place(x, y, -1.1))
        tour([(0.12 * k, 0), (0.09 * k, 0.8 * k)], mat("#3b2519", 0.8), place(x, y, -1.1), 10)


def lune(x, z, r, couleur="#ffe9b8", force=0.8, y=5.0):
    # Ses taches se voient : sa lumière suit sa couleur.
    boule(marbre(couleur, force), x, y, z, r, (1, 0.05, 1), fin=48)


def marbre(couleur, force):
    m = mat(couleur, 1.0, glow=force, autre="#c9a86a", grain=1.6).copy()
    nt = m.node_tree
    b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    r = next(n for n in nt.nodes if n.type == "VALTORGB")
    nt.links.new(r.outputs[0], b.inputs["Emission Color"])
    return m


def etoiles(n, couleur="#fff2c4"):
    for _ in range(n):
        x, z = alea.uniform(-3.4, 3.4), alea.uniform(1.4, 5)
        boule(mat(couleur, 1, glow=3.5), x, 5.2, z, alea.uniform(0.012, 0.035), fin=8)


def coeur(m, ou, k=1.0, e=0.16):
    pts = []
    for i in range(48):
        t = i / 48 * math.tau
        pts.append((k * 0.062 * 16 * math.sin(t) ** 3 / 1.0, k * 0.062 * (13 * math.cos(t) - 5 * math.cos(2 * t) - 2 * math.cos(3 * t) - math.cos(4 * t))))
    return plaque(m, [pts], e * k, ou, 0.07 * k)


def etoile(m, x, y, z, k):
    pts = []
    for i in range(8):
        a, r = i / 8 * math.tau, k * (1 if i % 2 == 0 else 0.32)
        pts.append((math.sin(a) * r, math.cos(a) * r))
    return plaque(m, [pts], 0.02, place(x, y, z), 0.01)


def main(m, x, y, z, k=1.0, rx=0.0, ry=0.0, rz=0.0, doigts=4):
    """Une petite main : une paume et des doigts ronds, face à -y."""
    ou = place(x, y, z, rx, ry, rz, k)
    boule(m, 0, 0, 0, 0.15, (1, 0.62, 1.02), ou=ou, fin=20)
    for i in range(doigts):
        t = (i - (doigts - 1) / 2)
        a, b = ou @ Vector((t * 0.082, -0.01, 0.06)), ou @ Vector((t * 0.108, -0.03, 0.27 - abs(t) * 0.035))
        tuyau(m, [a, (a + b) / 2, b], 0.047 * k)
    a, b = ou @ Vector((0.09, -0.02, -0.02)), ou @ Vector((0.23, -0.04, 0.09))
    tuyau(m, [a, (a + b) / 2, b], 0.046 * k)


def lumieres(clef="#fff0d8", fond="#8fa0ff", force=1.0, contre=1.0):
    lampe((-3.2, -4.6, 3.8), clef, 520 * force, sorte="AREA", cible=(0, 0, 0.1), taille=2.2)
    lampe((3.6, -3.6, 1.2), clef, 170 * force, sorte="AREA", cible=(0, 0, 0), taille=3)
    lampe((2.6, 3.2, 3.6), fond, 420 * contre, sorte="AREA", cible=(0, 0, 0.4), taille=1.6)
    lampe((-2.8, 3.0, 2.6), fond, 220 * contre, sorte="AREA", cible=(0, 0, 0.4), taille=1.6)


# --- Les rôles ------------------------------------------------------------------------------
def villager():
    decor("#ffd48a", "#6fb7c9", mat("#8a7a3c", 0.95, bump=0.4))
    boule(mat("#fff1c0", 1, glow=2.6), 1.35, 5.3, 1.9, 0.62, (1, 0.05, 1))
    # Un champ de blé.
    for _ in range(620):
        x, y = alea.uniform(-4, 4), alea.uniform(0.9, 4.6)
        h = alea.uniform(0.9, 1.35)
        p = alea.uniform(-0.12, 0.12)
        tuyau(mat("#d9a63c", 0.8), [(x, y, -1.0), (x + p * 0.4, y, -1 + h * 0.6), (x + p, y, -1 + h)], 0.014, fin=2)
        boule(mat("#f0c45a" if alea.random() < 0.6 else "#d99a32", 0.7), x + p, y, -1 + h + 0.1, 0.05, (0.8, 0.8, 2.6), ry=p, fin=8)
    herbe(["#6f8a3c", "#8a9a45", "#b09a45"], 900, 0.24)
    corps("#f0702c", "#ffcf6a", True)
    yeux()
    joues()
    bouche(0.17, -0.27, 0.11)
    paille = mat("#e6bd62", 0.85, bump=0.5, grain=22, autre="#c99a40")
    bord = lambda p: Vector((p.x, p.y, p.z + 0.10 * math.cos(math.atan2(p.y, p.x) * 2) * (p.xy.length / 1.4) ** 2))
    chapeau([(0.55, -0.02), (0.9, -0.05), (1.36, -0.14), (1.4, -0.11), (1.0, 0.02), (0.68, 0.09), (0.63, 0.36), (0.53, 0.58), (0.3, 0.68), (0.01, 0.7)], paille, 0.56, -0.13, 0.08, bord)
    chapeau([(0.66, 0.06), (0.71, 0.08), (0.69, 0.25), (0.63, 0.27)], mat("#b8402f", 0.7, bump=0.2), 0.56, -0.13, 0.08)
    for r in (0.84, 1.0, 1.16, 1.3):
        tour([(r, -0.10 - (r - 0.8) * 0.02), (r + 0.02, 0.05 - (r - 0.8) * 0.2)], mat("#c99a40", 0.9), place(0, 0, 0.56, -0.13, 0.08), 64, tordre=bord)
    # La fourche.
    fer, b = mat("#a7afc0", 0.3, 0.9), mat("#7a4a2a", 0.6, bump=0.2)
    ou = place(0.98, -0.6, -1.0, ry=0.08)
    tuyau(b, [(0, 0, 0), (0, 0, 1.7)], 0.055, ou)
    for x in (-0.24, 0, 0.24):
        tuyau(fer, [(0, 0, 1.62), (x * 1.1, 0, 1.68), (x * 1.15, 0, 1.95), (x, -0.03, 2.42)], 0.042, ou, 0.014)
    main(mat("#f7893c", 0.5, sss=0.2), 0.92, -0.74, -0.28, 0.95, 0.2, -1.35, 0)
    lumieres("#ffe6b0", "#ffb070", 1.05, 0.9)


def wolf():
    decor("#a03a4a", "#1a1236", mat("#2a2238", 0.95, bump=0.4))
    lune(0.0, 1.75, 1.75, "#ffdca4", 0.78)
    sapins(["#1d1b33", "#26223f"], [(-2.6, 3.4, 1.25), (2.7, 3.6, 1.35), (-1.9, 4.2, 0.95), (1.8, 4.3, 0.9), (-3.4, 2.6, 1.4), (3.5, 2.7, 1.4)])
    herbe(["#2c2a44", "#3a3450", "#1f1d33"], 1500, 0.32)
    poil = [mat(c, 0.75) for c in ("#7d819e", "#666a88", "#9195b4", "#575a76")]
    clair = [mat(c, 0.8) for c in ("#dcd8e6", "#c6c3d6")]
    corps("#50536e", "#80849f")
    # Le pelage : des mèches couchées vers le bas.
    lots = {m: ([], []) for m in poil + clair}
    for _ in range(5200):
        z = alea.uniform(-0.95, 1.5)
        a = alea.uniform(0, math.tau)
        r = rayon(z)
        if alea.random() > r + 0.15:
            continue
        x, y = math.cos(a) * r, math.sin(a) * r
        devant = y < 0
        if devant and abs(abs(x) - 0.34) < 0.19 and abs(z - 0.06) < 0.19:
            continue
        ventre = devant and abs(x) < 0.52 and z < -0.3 or devant and 0.12 < abs(x) < 0.62 and -0.3 < z < -0.12
        m = alea.choice(clair if ventre else poil)
        n = Vector((math.cos(a), math.sin(a), 0.25)).normalized()
        p = penche(Vector((x, y, z)))
        l = alea.uniform(0.15, 0.27) * (1.25 if abs(x) > 0.6 else 0.62 if z > 0.95 else 0.85)
        bas = (Vector((0, 0, -1)) + n * 0.62 + Vector((math.cos(a), math.sin(a), 0)) * 0.15).normalized()
        if z > 0.95:
            bas = (Vector((0.2, 0, 0.75)) + n * 0.8).normalized()
        c = n.cross(bas).normalized() * alea.uniform(0.04, 0.065)
        v, f = lots[m]
        k = len(v)
        v += [p - n * 0.03 - c, p - n * 0.03 + c, p + bas * l * 0.45 + n * 0.055, p + bas * l]
        f += [[k, k + 1, k + 2], [k + 1, k + 3, k + 2], [k + 3, k, k + 2]]
    for m, (v, f) in lots.items():
        objet(v, f, m)
    # Les oreilles.
    for c in (-1, 1):
        ou = place(c * 0.6, 0.05, 0.62, 0.05, c * 0.42, 0)
        tour([(0.33, 0), (0.3, 0.25), (0.2, 0.55), (0.09, 0.82), (0.005, 1.0)], poil[1], ou @ Matrix.Diagonal((1, 0.5, 1, 1)), 20)
        tour([(0.2, 0.08), (0.18, 0.28), (0.11, 0.55), (0.005, 0.82)], mat("#b0607a", 0.8), ou @ place(0, -0.09, 0, k=(1, 0.45, 1)), 20)
    yeux(0.33, 0.07, 0.13, 0.16, "#ffc21f")
    for c in (-1, 1):
        for i in range(7):
            t = i / 6
            a = surface(c * (0.13 + 0.42 * t), 0.2 + 0.17 * t, 0.06)
            tuyau(poil[3], [a, a + Vector((c * 0.07, -0.05, 0.07)), a + Vector((c * 0.17, -0.02, 0.1))], 0.045, bout=0.006, fin=4)
    # Le museau.
    boule(clair[0], 0, -0.98, -0.27, 0.34, (1.02, 0.95, 0.72), fin=32)
    for c in (-1, 1):
        boule(clair[0], c * 0.13, -1.22, -0.29, 0.19, (1, 0.9, 0.82), fin=24)
    boule(NOIR(), 0, -1.4, -0.13, 0.12, (1.25, 0.8, 0.85), fin=24)
    boule(mat("#5a1624", 0.5), 0, -1.12, -0.5, 0.23, (1.05, 0.9, 0.5), fin=24)
    boule(mat("#e0596e", 0.35), 0, -1.24, -0.55, 0.13, (0.9, 0.9, 0.35), fin=20)
    for c in (-1, 1):
        tour([(0.05, 0), (0.035, -0.12), (0.002, -0.24)][::-1], mat("#fff8ea", 0.25), place(c * 0.17, -1.27, -0.38, 0.12), 14)
        tour([(0.03, 0), (0.002, -0.11)][::-1], mat("#fff8ea", 0.25), place(c * 0.07, -1.35, -0.4, 0.1), 12)
        tour([(0.035, 0), (0.002, 0.15)], mat("#fff8ea", 0.25), place(c * 0.12, -1.24, -0.58, -0.1), 12)
        # Les pattes griffues.
        px = c * 0.74
        boule(poil[1], px, -0.86, -0.78, 0.25, (1.05, 1.1, 0.85), fin=24)
        for i in range(3):
            d = (i - 1) * 0.14
            boule(poil[0], px + d, -1.07, -0.86, 0.09, fin=16)
            tuyau(mat("#efe6d6", 0.3), [(px + d, -1.12, -0.85), (px + d, -1.23, -0.85), (px + d, -1.29, -0.96)], 0.035, bout=0.004, fin=6)
    lumieres("#ffd0b0", "#ff8a6a", 0.75, 1.9)
    lampe((0, 3.6, 2.2), "#ffc890", 160, 0.5)


def seer():
    decor("#7a3fae", "#1c1450", mat("#3a2468", 0.8, bump=0.2))
    etoiles(60)
    # Des tentures.
    for c in (-1, 1):
        for i in range(9):
            tuyau(mat("#5a2a8f" if i % 2 else "#6f38ac", 0.6), [(c * (0.9 + i * 0.32), 3.4, 5.4), (c * (1.5 + i * 0.28), 3.1, 2.8), (c * (2.1 + i * 0.16), 3.0, 1.2), (c * (2.0 + i * 0.26), 2.9, -1.1)], 0.24)
        tuyau(mat("#ffcf5c", 0.3, 0.8), [(c * 1.95, 2.72, 1.15), (c * 2.6, 2.6, 1.02), (c * 3.4, 2.7, 1.12)], 0.1)
    lune(-1.02, 2.75, 0.46, "#ffeec0", 0.85)
    corps("#d46ac0", "#ffd3ec")
    yeux(0.33, 0.04)
    joues("#ff5a9a")
    bouche(0.1, -0.29, 0.06)
    # Le capuchon : le corps, plus grand, ouvert devant.
    tissu, dedans = mat("#6a35b8", 0.55, bump=0.12, grain=14), mat("#3a1a78", 0.8)
    v, f, n = [], [], 60
    prof = [(1.06, -1.02), (1.12, -0.7), (1.13, -0.35), (1.1, 0.0), (1.04, 0.32), (0.93, 0.62), (0.78, 0.9), (0.58, 1.17), (0.36, 1.42), (0.17, 1.66), (0.02, 1.86)]
    for r, z in prof:
        ouvre = 1.12 if z < 0.35 else max(0.0, 1.12 - (z - 0.35) * 1.75)
        for i in range(n + 1):
            a = -math.pi / 2 + ouvre + (math.tau - 2 * ouvre) * i / n
            pli = 1 + 0.03 * math.sin(a * 9) * max(0, -z + 0.3)
            v.append(penche(Vector((math.cos(a) * r * pli, math.sin(a) * r * pli, z))))
    for j in range(len(prof) - 1):
        for i in range(n):
            k = j * (n + 1) + i
            f.append([k, k + 1, k + n + 2, k + n + 1])
    o = objet(v, f, tissu, lisse=True)
    o.data.materials.append(dedans)
    q = o.modifiers.new("e", "SOLIDIFY")
    q.thickness, q.offset = 0.07, 1
    q = o.modifiers.new("s", "SUBSURF")
    q.levels = q.render_levels = 1
    OR = mat("#ffc94f", 0.22, 0.9)
    bords = [[v[j * (n + 1) + e] for j in range(8)] for e in (0, n)]
    for b in bords:
        tuyau(OR, b, 0.035)
    # Le diadème.
    tuyau(OR, [surface(-0.68, 0.36, 0.03), surface(-0.3, 0.52, 0.05), surface(0, 0.44, 0.06), surface(0.3, 0.52, 0.05), surface(0.68, 0.36, 0.03)], 0.035)
    boule(OR, 0, -0.84, 0.5, 0.13, (0.9, 0.5, 1.15), fin=24)
    boule(mat("#3ff0e0", 0.08, glow=1.6), 0, -0.9, 0.5, 0.09, (0.9, 0.6, 1.2), fin=24)
    # La boule de cristal.
    boule(mat("#9a6bff", 0.05, glow=0.55, vernis=1), 0, -1.3, -0.62, 0.36, fin=48)
    boule(mat("#e9f6ff", 0.0, verre=1.0), 0, -1.3, -0.62, 0.4, fin=48)
    for i in range(3):
        pts = [Vector((math.cos(a := i * 2.1 + t * 0.7) * 0.2 * (1 - t / 9), -1.52 - 0.05 * math.sin(t), -0.75 + t * 0.055)) for t in range(6)]
        tuyau(mat("#8ffcff", 1, glow=4), pts, 0.02, bout=0.004)
    etoile(mat("#ffffff", 1, glow=5), 0.02, -1.66, -0.55, 0.13)
    tour([(0.38, 0), (0.42, 0.05), (0.3, 0.12), (0.27, 0.2), (0.33, 0.27), (0.29, 0.27)], OR, place(0, -1.3, -1.12), 32)
    for c in (-1, 1):
        main(mat("#ec8fd0", 0.5, sss=0.2), c * 0.62, -1.28, -0.62, 1.0, 0.1, c * -0.9, 0)
    for x, y, z, k in ((-1.25, -0.6, 0.85, 0.13), (1.32, -0.4, 0.6, 0.17), (1.12, -0.6, 1.35, 0.09), (-1.05, -0.5, 1.5, 0.1), (-1.38, -0.4, 0.1, 0.07)):
        etoile(mat("#ffe9a0", 1, glow=3), x, y, z, k)
    lumieres("#ffe2ff", "#9a7bff", 0.8, 1.3)
    lampe((0, -2.0, -0.45), "#a08bff", 30, 0.3)


def witch():
    decor("#3f9a7a", "#0d2438", mat("#1f3a34", 0.95, bump=0.4))
    lune(-1.15, 2.7, 0.62, "#eaffc8", 0.8)
    sapins(["#12302f", "#183c38"], [(-2.7, 3.6, 1.2), (2.6, 3.2, 1.3), (1.6, 4.4, 0.9), (-3.5, 2.8, 1.4)])
    herbe(["#2c5a44", "#3a6f4e", "#1f453a"], 1400, 0.3, 1.75)
    corps("#4f9a3c", "#c9f07a", True)
    yeux(0.33, -0.02)
    sourcils("#2a4a1c", -0.04, 0.1, 0.24)
    bouche(0.17, -0.31, 0.09)
    boule(mat("#7fc24f", 0.5, sss=0.2), 0, -0.97, -0.14, 0.12, (0.85, 1.3, 0.85), fin=20)
    boule(mat("#5f9a3c", 0.6), 0.07, -1.1, -0.08, 0.03, fin=10)
    feutre = mat("#3d2a6a", 0.8, bump=0.3, grain=18)
    bord = lambda p: Vector((p.x, p.y, p.z + 0.13 * math.cos(math.atan2(p.y, p.x) * 2 + 0.4) * (p.xy.length / 1.35) ** 2))
    def pointe(p):
        t = max(0.0, (p.z - 0.45) / 1.3)
        return Vector((p.x + 0.62 * t * t, p.y, p.z - 0.28 * t ** 3))
    chapeau([(0.5, 0), (0.95, -0.02), (1.34, -0.1), (1.38, -0.06), (0.95, 0.07), (0.72, 0.13)], feutre, 0.5, -0.14, -0.05, bord)
    chapeau([(0.72, 0.05), (0.69, 0.25), (0.6, 0.5), (0.47, 0.82), (0.37, 1.0), (0.4, 1.08), (0.29, 1.3), (0.17, 1.52), (0.07, 1.68), (0.005, 1.76)], feutre, 0.5, -0.14, -0.05, pointe)
    chapeau([(0.7, 0.08), (0.755, 0.1), (0.71, 0.33), (0.65, 0.34)], mat("#f08a2c", 0.5, bump=0.2), 0.5, -0.14, -0.05)
    OR = mat("#ffd35c", 0.2, 0.9)
    b = Lot(place(0, -0.76, 0.6, -0.2))
    for w, d, h, x, z in ((0.36, 0.06, 0.06, 0, -0.03), (0.36, 0.06, 0.06, 0, 0.23), (0.06, 0.06, 0.3, -0.15, -0.02), (0.06, 0.06, 0.3, 0.15, -0.02)):
        b.pave(OR, x, 0, z, w, d, h)
    b.pose(0.015)
    # Le chaudron qui bout.
    fonte = mat("#2a2c38", 0.4, 0.6, bump=0.15)
    ou = place(0.02, -1.28, -1.1)
    tour([(0.2, 0.06), (0.42, 0.12), (0.54, 0.3), (0.55, 0.45), (0.47, 0.6), (0.52, 0.65), (0.52, 0.7), (0.44, 0.7), (0.42, 0.6)], fonte, ou, 48)
    tour([(0.01, 0.62), (0.44, 0.62)], mat("#7dff5a", 0.2, glow=1.7), ou, 40)
    for _ in range(16):
        a, r = alea.uniform(0, 6.3), alea.uniform(0, 0.34)
        boule(mat("#a4ff7a", 0.15, glow=1.2, vernis=1), math.cos(a) * r, math.sin(a) * r, 0.63, alea.uniform(0.04, 0.1), ou=ou, fin=16)
    for i in range(7):
        boule(mat("#8dff66", 0.1, glow=0.9, verre=0.3), 0.02 + 0.2 * math.sin(i * 2.4), -1.35, -0.2 + i * 0.17 if i < 2 else -0.35 + 0.12 * i, 0.055 - i * 0.004, fin=14) if i < 3 else None
    # Les deux potions.
    def fiole(x, y, z, c, ry):
        ou = place(x, y, z, ry=ry)
        tour([(0.02, 0), (0.2, 0.02), (0.27, 0.16), (0.24, 0.32), (0.1, 0.42), (0.08, 0.6), (0.11, 0.62)], mat("#f4fbff", 0.02, verre=1.0), ou, 32)
        tour([(0.02, 0.03), (0.18, 0.04), (0.24, 0.16), (0.22, 0.27), (0.01, 0.275)], mat(c, 0.15, glow=1.3), ou, 32)
        tour([(0.075, 0.55), (0.09, 0.72), (0.01, 0.73)], mat("#a8743f", 0.8, bump=0.3), ou, 16)
    fiole(-1.12, -0.75, -0.98, "#3dff8a", -0.12)
    fiole(1.14, -0.75, -0.98, "#c04bff", 0.12)
    lumieres("#f0ffd8", "#5fd0b0", 0.85, 1.4)
    lampe((0, -1.75, -0.1), "#8dff5a", 26, 0.25)


def hunter():
    decor("#e08a4a", "#3a2a3f", mat("#5a4028", 0.95, bump=0.5))
    boule(mat("#ffe0a0", 1, glow=2.0), -1.2, 5.3, 1.5, 0.55, (1, 0.05, 1))
    sapins(["#4a3a2a", "#5c4830", "#3d3026"], [(-2.5, 3.2, 1.3), (2.4, 3.4, 1.35), (1.4, 4.5, 0.95), (-1.5, 4.6, 0.9), (3.5, 2.6, 1.4), (-3.5, 2.6, 1.3)])
    herbe(["#7a6a30", "#8f7436", "#5f5a2c"], 1500, 0.3)
    for _ in range(70):
        x, y = alea.uniform(-3, 3), alea.uniform(-2.2, 3)
        if x * x + y * y > 1:
            boule(mat(alea.choice(["#d9622a", "#e8a03a", "#b8442a"]), 0.7), x, y, -0.98, 0.08, (1, 0.7, 0.2), rx=alea.uniform(-0.5, 0.5), rz=alea.uniform(0, 3), fin=8)
    corps("#c8481f", "#ffad5c", True)
    yeux(0.33, 0.06)
    sourcils("#4a2414", 0.02, 0.05, 0.31, e=0.06)
    joues()
    m = mat("#4a2414", 0.75, bump=0.4, grain=20)
    for c in (-1, 1):
        for i in range(3):
            tuyau(m, [(c * 0.02, -1.0 - 0.02 * i, -0.21 - 0.03 * i), (c * 0.2, -1.03, -0.28 - 0.035 * i), (c * 0.4, -0.95, -0.24 - 0.03 * i), (c * 0.5, -0.86, -0.1 - 0.02 * i)], 0.085, bout=0.01)
    boule(mat("#e06a30", 0.5, sss=0.2), 0, -1.03, -0.12, 0.1, (1.1, 1, 0.9), fin=20)
    feutre = mat("#3f7a4b", 0.85, bump=0.3, grain=18)
    bord = lambda p: Vector((p.x, p.y, p.z + 0.17 * (p.x / 1.1) ** 2 - 0.05 * max(0, -p.y)))
    chapeau([(0.5, 0), (0.85, -0.02), (1.08, -0.03), (1.1, 0.02), (0.85, 0.05), (0.7, 0.1), (0.66, 0.35), (0.55, 0.62), (0.36, 0.76), (0.16, 0.7), (0.01, 0.62)], feutre, 0.52, -0.16, -0.06, bord)
    chapeau([(0.68, 0.06), (0.735, 0.08), (0.715, 0.22), (0.64, 0.23)], mat("#6b3a20", 0.5, bump=0.2), 0.52, -0.16, -0.06, bord)
    # La plume.
    a, b, d, e = Vector((0.55, -0.42, 0.72)), Vector((0.85, -0.32, 1.2)), Vector((1.0, -0.2, 1.6)), Vector((0.92, -0.1, 2.0))
    tuyau(mat("#ffe8d0", 0.5), [a, b, d, e], 0.02, bout=0.005)
    for i in range(46):
        t = i / 45
        p = a * (1 - t) ** 3 + b * 3 * t * (1 - t) ** 2 + d * 3 * t * t * (1 - t) + e * t ** 3
        l = 0.24 * math.sin(math.pi * min(1, t * 0.9 + 0.12)) + 0.03
        for c in (-1, 1):
            tuyau(mat("#e0402f" if t < 0.75 else "#ffcf5c", 0.6), [p, p + Vector((c * l * 0.7, 0, l * 0.4)), p + Vector((c * l * 0.85, 0, l * 0.95))], 0.022, bout=0.004, fin=4)
    # L'arc et sa flèche.
    ou = place(0.98, -0.82, -0.2, 0, -0.12, 0.0)
    tuyau(mat("#8a4f26", 0.45, bump=0.1), [(-0.12, 0, 1.05), (0.2, 0, 0.8), (0.42, 0, 0.32), (0.34, 0, 0), (0.42, 0, -0.32), (0.2, 0, -0.62), (-0.12, 0, -0.85)], 0.05, ou)
    tuyau(mat("#fff6e6", 0.5), [(-0.12, 0, 1.03), (-0.12, 0, -0.84)], 0.01, ou)
    tuyau(mat("#d9a865", 0.6), [(-0.75, -0.05, 0.0), (0.72, -0.05, 0.0)], 0.024, ou)
    tour([(0.075, 0), (0.05, 0.03), (0.002, 0.22)], mat("#d6dcea", 0.2, 0.9), ou @ place(0.7, -0.05, 0, 0, math.pi / 2, 0, (0.5, 1, 1)), 4, False)
    for i in range(3):
        plaque(mat("#e0402f", 0.6), [[(-0.78, 0.0), (-0.86, 0.1), (-0.66, 0.1), (-0.56, 0.0)]], 0.008, ou @ place(0, -0.05, 0, rx=i * 2.09), 0.004)
    main(mat("#e2632c", 0.5, sss=0.2), 1.28, -0.92, -0.24, 0.95, 0, -0.2, 0.2)
    # Le carquois, sur l'épaule.
    ou = place(-0.86, 0.5, 0.1, 0.1, -0.45, 0)
    tour([(0.17, -0.4), (0.2, 0.45), (0.17, 0.45), (0.15, 0.3)], mat("#7a4526", 0.6, bump=0.3), ou, 24)
    for i in range(4):
        x, y = 0.07 * math.cos(i * 1.7), 0.07 * math.sin(i * 1.7)
        tuyau(mat("#d9a865", 0.6), [(x, y, 0.2), (x * 1.5, y * 1.5, 0.78)], 0.018, ou)
        for q in range(2):
            plaque(mat(["#e0402f", "#fff0d8"][i % 2], 0.6), [[(-0.055, 0.6), (-0.055, 0.8), (0, 0.86), (0.055, 0.8), (0.055, 0.6)]], 0.008, ou @ place(x * 1.4, y * 1.4, 0, rz=q * 1.57), 0.004)
    lumieres("#ffe4b8", "#ff9a5a", 0.95, 1.3)


def cupid():
    decor("#ffc2b8", "#b05a9a", mat("#ffd9e4", 0.95, bump=0.15))
    nuage = mat("#fff0f4", 0.95, sss=0.3)
    for x, y, z, k in ((-1.9, 3.4, 0.6, 1.0), (2.0, 3.6, 1.5, 0.9), (-1.6, 4.2, 2.6, 0.7), (1.5, 2.6, -0.4, 0.9), (0, -0.2, -1.28, 1.7), (-1.6, 0.6, -1.15, 1.2), (1.6, 0.4, -1.15, 1.2)):
        for i in range(9):
            a = i / 9 * math.tau
            boule(nuage, x + math.cos(a) * 0.62 * k, y + math.sin(a) * 0.25 * k, z + 0.12 * k * math.sin(a * 2.3) + 0.1 * k, 0.36 * k * (0.8 + 0.3 * math.sin(i * 2.1)), (1, 1, 0.82), fin=24)
    corps("#f2607f", "#ffd9c4")
    yeux(0.33, 0.04)
    joues("#ff4a6a")
    bouche(0.18, -0.24, 0.13)
    # Les ailes, plume à plume.
    for c in (-1, 1):
        for rang, (n, long_, m) in enumerate(((9, 1.18, mat("#ffffff", 0.7, sss=0.2)), (8, 0.82, mat("#fff2f5", 0.7, sss=0.2)), (7, 0.5, mat("#ffe2ea", 0.7, sss=0.2)))):
            for i in range(n):
                t = i / (n - 1)
                a = 1.12 - t * 1.75
                l = long_ * (1 - 0.42 * t)
                d = Vector((c * math.cos(a), 0, math.sin(a)))
                p = Vector((c * (0.62 + 0.1 * (1 - t)), 0.42 - rang * 0.09, 0.28 - t * 0.4)) + d * l * 0.5
                boule(m, *p, l * 0.56, (0.2, 0.07, 1), ry=c * (math.pi / 2 - a), fin=18)
    OR = mat("#ffd45c", 0.18, 0.9)
    for i in range(1):
        tour([(0.4, 0), (0.45, -0.045), (0.5, 0), (0.45, 0.045), (0.4, 0)], mat("#ffd45c", 0.2, 0.7, glow=0.35), place(0.18, -0.05, 1.62, 0.28, 0.12), 48)
    # L'arc doré, chargé d'une flèche au bout en cœur.
    ou = place(0.0, -1.28, -0.74, 0, 0, 0)
    tuyau(OR, [(-0.88, 0, 0.0), (-0.72, 0, 0.12), (-0.38, 0, 0.36), (0, 0, 0.2), (0.38, 0, 0.36), (0.72, 0, 0.12), (0.88, 0, 0.0)], 0.045, ou)
    tuyau(mat("#ffffff", 0.5), [(-0.86, 0, 0.0), (0, 0, -0.24), (0.86, 0, 0.0)], 0.011, ou)
    tuyau(mat("#fff0c8", 0.5), [(0, -0.04, -0.26), (0, -0.04, 0.52)], 0.024, ou)
    coeur(mat("#e8204f", 0.2, vernis=1), ou @ place(0, -0.05, 0.62), 0.16)
    for c in (-1, 1):
        plaque(mat("#ff8fa8", 0.6), [[(0, -0.3), (c * 0.11, -0.37), (c * 0.11, -0.2), (0, -0.12)]], 0.01, ou @ place(0, -0.04, 0), 0.004)
    main(mat("#f77a92", 0.5, sss=0.2), 0.16, -1.36, -0.56, 0.8, 0, -1.2, 0)
    main(mat("#f77a92", 0.5, sss=0.2), -0.12, -1.36, -1.0, 0.8, 0, 0.9, 0)
    for x, y, z, k, ry in ((-1.18, -0.6, 1.25, 0.2, -0.2), (1.22, -0.4, 1.0, 0.15, 0.25), (-1.3, -0.3, -0.2, 0.11, 0.1), (1.1, -0.2, 1.72, 0.1, -0.1), (-0.75, 0, 1.85, 0.1, 0.2)):
        coeur(mat("#ff3f6c", 0.18, glow=0.25, vernis=1), place(x, y, z, 0, ry), k)
    lumieres("#fff0e4", "#ff9ac8", 0.46, 0.7)


def girl():
    decor("#2a4a8a", "#0c1638", mat("#3a4a78", 0.8, bump=0.1))
    # Une porte entrouverte, et la lumière de la lune au travers.
    b, c = mat("#5a4a72", 0.7, bump=0.2), mat("#43365c", 0.7, bump=0.2)
    lot = Lot()
    for i in range(8):
        lot.pave(b if i % 2 else c, -3.15 + i * 0.42, 1.9, -1.1, 0.4, 0.14, 5.2)
        lot.pave(b if i % 2 else c, 1.3 + i * 0.42, 1.9, -1.1, 0.4, 0.14, 5.2)
    lot.pave(mat("#2f2546", 0.7), 0.35, 1.86, -1.1, 0.16, 0.3, 5.2)
    lot.pave(mat("#2f2546", 0.7), 1.12, 1.86, -1.1, 0.16, 0.3, 5.2)
    lot.pose(0.02)
    lune(0.75, 1.95, 0.75, "#fff0c0", 0.85)
    etoiles(40)
    boule(mat("#ffc94f", 0.2, 0.9), 0.14, 1.72, 0.7, 0.08, fin=16)
    corps("#f0862c", "#ffe0a0")
    yeux(0.33, 0.06, 0.13, 0.19)
    joues()
    boule(mat("#4a1420", 0.5), 0, -0.95, -0.34, 0.075, (0.9, 0.5, 1.15), fin=18)
    # Les cheveux, leur frange et les deux couettes.
    ch, ch2 = mat("#a34a24", 0.6, bump=0.15, grain=16), mat("#bf5e30", 0.6, bump=0.15, grain=16)
    for i in range(46):
        a = math.radians(-20 + 220 * i / 45)
        pts = [penche(Vector((math.cos(a) * (rayon(z) + 0.05), math.sin(a) * (rayon(z) + 0.05), z))) for z in (1.45, 1.0, 0.55, 0.1, -0.3)]
        tuyau(ch if i % 2 else ch2, pts, 0.05, bout=0.085)
    for i in range(9):
        t = -1 + 2 * i / 8
        z0 = 0.52 - 0.06 * t * t
        pts = [penche(Vector((0.02, -0.12, 1.5))), penche(Vector((t * 0.36, -rayon(1.0) * 0.95 - 0.04, 1.02))), Vector((t * 0.62, -math.sqrt(max(0.02, 0.76 ** 2 - (t * 0.62) ** 2)) - 0.05, 0.68)), Vector((t * 0.74 + 0.05, -math.sqrt(max(0.02, 0.84 ** 2 - (t * 0.74) ** 2)) - 0.05, z0 - 0.12))]
        tuyau(ch if i % 2 else ch2, pts, 0.1, bout=0.035)
    for s in (-1, 1):
        for i in range(8):
            a = i / 8 * math.tau
            tuyau(ch if i % 2 else ch2, [(s * 0.86, 0, 0.42), (s * (1.12 + 0.1 * math.cos(a)), 0.13 * math.sin(a), 0.42), (s * (1.3 + 0.13 * math.cos(a)), 0.15 * math.sin(a), 0.02), (s * (1.22 + 0.02 * math.cos(a)), 0.03 * math.sin(a), -0.52)], 0.1, bout=0.02)
        for q in (-1, 1):
            boule(mat("#ff4f7a", 0.45, bump=0.1), s * 0.98 + q * 0.0, -0.12, 0.5 + q * 0.13, 0.15, (0.75, 0.5, 1), rx=0, ry=q * 0.5 * s, fin=20)
        boule(mat("#d9305a", 0.4), s * 0.98, -0.2, 0.5, 0.075, fin=16)
    # Les mains devant les yeux, un doigt écarté.
    peau = mat("#f79a48", 0.5, sss=0.2)
    main(peau, -0.36, -1.12, -0.1, 1.15, -0.1, -0.12, 0.25)
    main(peau, 0.5, -1.08, -0.42, 1.1, -0.1, 0.35, -0.3)
    # Une chemise de nuit.
    tour([(1.04, -1.02), (1.05, -0.8), (1.0, -0.62), (0.965, -0.56)], mat("#e8ecff", 0.8, bump=0.15), None, 64, tordre=lambda p: Vector((p.x * (1 + 0.025 * math.sin(math.atan2(p.y, p.x) * 14)), p.y * (1 + 0.025 * math.sin(math.atan2(p.y, p.x) * 14)), p.z)), subdiv=1)
    # Une bougie, posée à côté d'elle.
    tour([(0.19, 0), (0.22, 0.03), (0.17, 0.06)], mat("#c08a3a", 0.3, 0.8), place(-1.1, -0.85, -1.02), 24)
    tour([(0.08, 0.05), (0.08, 0.42), (0.03, 0.44)], mat("#fff3da", 0.6, sss=0.4), place(-1.1, -0.85, -1.02), 20)
    boule(mat("#ffc04a", 1, glow=7), -1.1, -0.85, -0.47, 0.055, (0.9, 0.9, 1.9), fin=14)
    lampe((-1.1, -1.0, -0.38), "#ffa040", 22, 0.12)
    lumieres("#ffe8c8", "#7f9aff", 0.75, 1.5)
    lampe((0.75, 3.4, 1.6), "#cfe0ff", 260, 0.4)


# --- Le cadre et le dos --------------------------------------------------------------------
# Les cartes tiennent dans 5,6 × 8, centrées, face à -y.
def arrondi(w, h, r, n=10):
    p = []
    for cx, cy, a0 in ((w / 2 - r, h / 2 - r, 0), (-w / 2 + r, h / 2 - r, 90), (-w / 2 + r, -h / 2 + r, 180), (w / 2 - r, -h / 2 + r, 270)):
        for i in range(n + 1):
            a = math.radians(a0 + 90 * i / n)
            p.append((cx + math.cos(a) * r, cy + math.sin(a) * r))
    return p


def eclaire_cadre():
    ciel("#5a5570", 0.55)
    lampe((-4, -9, 8), "#fff3dc", 1300, sorte="AREA", cible=(0, 0, 0), taille=3)
    lampe((5, -8, -2), "#ffc98a", 420, sorte="AREA", cible=(0, 0, 0), taille=4)
    lampe((0, -9, 0.0), "#ffffff", 220, sorte="AREA", cible=(0, 0, 0), taille=8)


def vue_plate():
    o = vue((0, -20, 0), (0, 0, 0), 50)
    o.data.type, o.data.ortho_scale = "ORTHO", 8 * AIR


def volute(m, x, z, sx, sz, k=1.0, e=0.05, y=-0.2):
    """Une volute de feuillage, dans un coin."""
    for (r0, tours, ang, l) in ((0.42, 1.35, 0.0, 1.0), (0.3, 1.2, 1.25, 0.8)):
        pts = []
        for i in range(26):
            t = i / 25
            a = ang + t * tours * math.tau
            r = r0 * (1 - t) ** 0.9 + 0.02
            cx, cz = 0.62 * l * math.cos(ang * 0.8) + 0.1, 0.62 * l * math.sin(ang * 0.8) + 0.1
            pts.append(Vector((x + sx * k * (cx - math.cos(a) * r), y, z + sz * k * (cz - math.sin(a) * r))))
        tuyau(m, pts, e * k, bout=e * 0.45 * k)
        boule(m, *pts[-1], e * 1.5 * k, fin=12)


def cadre(couleur, sombre, gemme, nom=True):
    OR, OR2 = mat("#f0b445", 0.24, 0.95, bump=0.03, grain=3), mat("#c98528", 0.32, 0.95)
    email = mat(couleur, 0.32, vernis=0.6, bump=0.04, grain=3, autre=sombre)
    ext, inn = arrondi(5.56, 7.96, 0.5), arrondi(4.62, 6.98, 0.3)
    plaque(email, [ext, inn[::-1]], 0.16, place(0, 0, 0), 0.03)
    for w, h, r, e in ((5.44, 7.84, 0.46, 0.085), (4.64, 7.0, 0.3, 0.07)):
        t = arrondi(w, h, r)
        tuyau(OR, [(x, -0.12, z) for x, z in t] + [(t[0][0], -0.12, t[0][1])], e, fin=12)
    # Des clous dorés le long du liseré.
    for i in range(15):
        z = -2.6 + i * 0.4
        if abs(z) < 3.0:
            for c in (-1, 1):
                boule(OR2, c * 2.52, -0.13, z, 0.045, fin=12)
    for sx in (-1, 1):
        for sz in (-1, 1):
            volute(OR, sx * 2.72, sz * 3.92, -sx, -sz, 0.86, 0.075, -0.26)
            boule(OR, sx * 2.5, -0.26, sz * 3.7, 0.16, (1, 0.7, 1), fin=20)
    # La pierre, en haut.
    for r, m in ((0.4, OR), (0.33, OR2)):
        plaque(m, [[(math.cos(a / 24 * math.tau) * r, math.sin(a / 24 * math.tau) * r) for a in range(24)]], 0.16, place(0, -0.2 - (0.4 - r), 3.62), 0.05)
    boule(mat(gemme, 0.06, glow=0.35, vernis=1), 0, -0.4, 3.62, 0.24, (1, 0.6, 1), fin=32)
    for c in (-1, 1):
        for i in range(3):
            boule(OR, c * (0.52 + i * 0.2), -0.24, 3.62 - i * 0.02, 0.1 - i * 0.02, fin=16)
    if not nom:
        return
    # Le bandeau du nom.
    b = [(-2.34, -0.42), (-2.1, 0), (-2.34, 0.42), (2.34, 0.42), (2.1, 0), (2.34, -0.42)]
    plaque(OR, [b], 0.14, place(0, -0.3, -3.12), 0.06)
    d = [(x * 0.955, z * 0.76) for x, z in b]
    plaque(mat("#1c1130", 0.8), [d], 0.1, place(0, -0.4, -3.12), 0.03)


def tete_de_loup(m, k, ou, creux=None):
    """Un loup de face, tout en facettes."""
    demi = [(0, 0.30), (0.17, 0.42), (0.30, 0.98), (0.56, 0.52), (0.64, 0.12), (0.86, -0.12), (0.62, -0.16), (0.70, -0.42), (0.46, -0.36), (0.30, -0.62), (0.17, -0.92), (0, -1.0)]
    pts = demi + [(-x, z) for x, z in demi[-2:0:-1]]
    contours = [[(x * k, z * k) for x, z in pts]]
    for c in (-1, 1):
        oeil = [(c * 0.13, -0.04), (c * 0.40, 0.14), (c * 0.36, -0.06), (c * 0.2, -0.14)]
        contours.append([(x * k, z * k) for x, z in oeil])
    nez = [(-0.12, -0.62), (0.12, -0.62), (0.05, -0.78), (-0.05, -0.78)]
    contours.append([(x * k, z * k) for x, z in nez])
    return plaque(m, contours, 0.12 * k, ou, 0.035 * k)


def dos():
    OR = mat("#f0b445", 0.24, 0.95, bump=0.03, grain=3)
    nuit = mat("#1d1f78", 0.75, bump=0.05, grain=2, autre="#3a1f80")
    plaque(nuit, [arrondi(5.0, 7.4, 0.3)], 0.1, place(0, 0.05, 0), 0.02)
    # Un croisillon discret, étoilé.
    fil = mat("#6a5fd0", 0.5, 0.3)
    for i in range(-12, 13):
        for s in (-1, 1):
            a = Vector((i * 0.62 - 4 * s, -0.03, -4))
            tuyau(fil, [a, a + Vector((8 * s, 0, 8))], 0.018, fin=4)
    # Les rayons et la lune.
    for i in range(24):
        a = i / 24 * math.tau
        l = 2.12 if i % 2 else 1.88
        p, q = Vector((math.sin(a) * 1.56, -0.12, math.cos(a) * 1.56)), Vector((math.sin(a) * l, -0.12, math.cos(a) * l))
        tuyau(OR, [p, q], 0.05, bout=0.012, fin=6)
    disque = lambda r: [(math.cos(i / 64 * math.tau) * r, math.sin(i / 64 * math.tau) * r) for i in range(64)]
    plaque(OR, [disque(1.48)], 0.12, place(0, -0.06, 0), 0.05)
    plaque(mat("#a01c3a", 0.6, autre="#5e0f34", grain=2), [disque(1.34)], 0.1, place(0, -0.14, 0), 0.02)
    tete_de_loup(OR, 1.12, place(0, -0.3, 0.02))
    for c in (-1, 1):
        boule(mat("#ff5a3c", 0.2, glow=2.2), c * 0.3, -0.24, 0.0, 0.2, (1.1, 0.2, 0.7), fin=16)
    for z in (-1, 1):
        # Un croissant de lune, en haut et en bas.
        n, out = 24, []
        for i in range(n + 1):
            a = math.radians(-110 + 220 * i / n)
            out.append((math.sin(a) * 0.42, -math.cos(a) * 0.42 * z))
        for i in range(n, -1, -1):
            a = math.radians(-110 + 220 * i / n)
            out.append((math.sin(a) * 0.4, (-math.cos(a) * 0.24 + 0.05) * z))
        plaque(OR, [out], 0.08, place(0, -0.1, z * 2.72), 0.03)
        etoile(OR, 0, -0.12, z * 2.82, 0.15)
        for c in (-1, 1):
            etoile(OR, c * 0.95, -0.1, z * 2.62, 0.13)
            etoile(OR, c * 1.62, -0.1, z * 2.2, 0.09)


def cadre_du_dos():
    cadre("#4a3aa8", "#2a1f70", "#ff4a4a", False)


def tombe():
    """Une pierre tombale, une bougie et quelques fleurs."""
    p = mat("#8d8a9c", 0.9, bump=0.5, grain=5, autre="#6d6a80")
    haut = [(math.cos(math.radians(a)) * 0.78, 0.55 + math.sin(math.radians(a)) * 0.72) for a in range(0, 181, 10)]
    plaque(p, [[(0.78, -0.95)] + haut + [(-0.78, -0.95)]], 0.3, place(0, 0, 0, ry=0.05), 0.06)
    plaque(mat("#6a667c", 0.9, bump=0.4), [arrondi(2.1, 0.34, 0.08)], 0.7, place(0, 0, -0.98), 0.05)
    tete_de_loup(mat("#57536a", 0.9), 0.42, place(-0.02, -0.2, 0.5, ry=0.05))
    lot = Lot(place(0, -0.21, 0, ry=0.05))
    for z, w in ((-0.16, 0.86), (-0.36, 0.62)):
        lot.pave(mat("#57536a", 0.9), 0, 0, z, w, 0.05, 0.07)
    lot.pose(0.01)
    for _ in range(420):
        x, y = alea.uniform(-1.35, 1.35), alea.uniform(-0.75, 0.6)
        if (x / 1.35) ** 2 + (y / 0.75) ** 2 > 1:
            continue
        h, a = alea.uniform(0.1, 0.32), alea.uniform(0, 6.3)
        objet([(x - 0.02, y, -1.16), (x + 0.02, y, -1.16), (x + 0.09 * math.sin(a), y + 0.09 * math.cos(a), -1.14 + h)], [[0, 1, 2]], mat(alea.choice(["#4f8a5a", "#3a6f4e", "#5f9a5c"]), 0.8))
    boule(mat("#4a6a4a", 0.95, bump=0.4), 0, 0, -1.2, 1.3, (1, 0.6, 0.12))
    for x, c in ((-0.62, "#ff7f9d"), (-0.78, "#ffd27a"), (-0.45, "#c9a0ff")):
        tuyau(mat("#4f8a5a"), [(x, -0.55, -1.1), (x + 0.03, -0.6, -0.72)], 0.018)
        for i in range(5):
            a = i / 5 * math.tau
            boule(mat(c, 0.6), x + 0.03 + 0.07 * math.cos(a), -0.62, -0.7 + 0.07 * math.sin(a), 0.055, fin=10)
        boule(mat("#fff3c0", 0.5), x + 0.03, -0.67, -0.7, 0.04, fin=10)
    tour([(0.1, 0), (0.1, 0.4), (0.05, 0.42)], mat("#fff3da", 0.6, sss=0.4), place(0.62, -0.55, -1.14), 20)
    boule(mat("#ffc04a", 1, glow=7), 0.62, -0.55, -0.6, 0.06, (0.9, 0.9, 1.9), fin=14)
    lampe((0.6, -0.85, -0.5), "#ffa040", 26, 0.12)
    lampe((-3, -4, 4), "#dfe4ff", 620, sorte="AREA", cible=(0, 0, 0), taille=2)
    lampe((3, 2.5, 3), "#8f9cff", 420, sorte="AREA", cible=(0, 0, 0), taille=2)


COULEURS = {
    "Villager": ("#4f9a3a", "#2f6a2c", "#ffb52e"), "Wolf": ("#a01f38", "#5e1028", "#ff3a2a"), "Seer": ("#5a35a8", "#382070", "#3ff0e0"),
    "Witch": ("#1f6a58", "#11403c", "#8dff4a"), "Hunter": ("#8a4f24", "#592e18", "#ff8a2a"), "Cupid": ("#b8436c", "#7f2850", "#ff4f7f"),
    "Girl": ("#2f63a0", "#1c3d70", "#8fc8ff"),
}
SCENES = dict(zip(ORDRE, (villager, wolf, seer, witch, hunter, cupid, girl)))
VOIR = CHOIX or [*ORDRE, "dos", "tombe"]
for nom in VOIR:
    graine = random.Random(5)
    alea.setstate(graine.getstate())
    if nom in SCENES:
        s = neuf(round(CW * K), round(CH * K), FIN, False)
        ciel("#8088b0", 0.35)
        vue((0, -9.6, 0.95), (0, 0, 0.4), 65)
        SCENES[nom]()
        rendre(TMP / f"{nom}.png")
    if nom in SCENES or nom == "dos":
        s = neuf(round(CW * K), round(CH * K), FIN // 2)
        vue_plate()
        eclaire_cadre()
        cadre_du_dos() if nom == "dos" else cadre(*COULEURS[nom])
        if nom == "dos":
            dos()
        rendre(TMP / f"{nom}-cadre.png")
    if nom == "tombe":
        s = neuf(round(400 * K), round(400 * K), FIN)
        ciel("#6a70a0", 0.5)
        vue((0, -9, 1.0), (0, 0, -0.1), 95)
        tombe()
        rendre(TMP / "tombe.png")


def eclat(im, seuil=205, fort=0.55, r=0.018):
    """Ce qui brille déborde un peu."""
    vif = im.convert("RGB").point(lambda v: max(0, v - seuil) * 255 // (255 - seuil))
    halo = vif.filter(ImageFilter.GaussianBlur(im.width * r)).point(lambda v: int(v * fort))
    return ImageChops.add(im.convert("RGB"), halo)


def carte(nom):
    c = Image.open(TMP / f"{nom}-cadre.png").convert("RGBA")
    fond, dedans = Image.new("RGBA", c.size), Image.new("L", c.size)
    u, x, y = c.width / 5.6 / AIR, c.width / 2, c.height / 2
    ImageDraw.Draw(dedans).rounded_rectangle((x - 2.34 * u, y - 3.52 * u, x + 2.34 * u, y + 3.52 * u), 0.3 * u, 255)
    if nom == "dos":
        # Le treillis du dos s'arrête au cadre, le même que celui des rôles.
        bord = Image.open(TMP / "Wolf-cadre.png").getchannel("A")
        c.putalpha(ImageChops.darker(c.getchannel("A"), ImageChops.lighter(bord, dedans)))
    if nom in SCENES:
        image = eclat(Image.open(TMP / f"{nom}.png")).convert("RGBA")
        # Le bas et les bords s'assombrissent sous le cadre.
        ombre = c.getchannel("A").filter(ImageFilter.GaussianBlur(u * 0.22)).point(lambda v: int(v * 0.75))
        image.paste((10, 6, 24, 255), (0, 0), ombre)
        fond.paste(image, (0, 0), dedans)
    fond.alpha_composite(c)
    return fond.resize((CW, CH), Image.LANCZOS)


def medaillon(nom):
    """Le visage dans un anneau, pour les petites tailles."""
    n = 192
    image = eclat(Image.open(TMP / f"{nom}.png"))
    w, h = image.size
    haut = {"Witch": 0.47, "Villager": 0.49, "Hunter": 0.49, "Cupid": 0.5, "Girl": 0.5}.get(nom, 0.5)
    r = w * 0.39
    g = 4 * n
    tete = image.crop((round(w / 2 - r), round(h * haut - r), round(w / 2 + r), round(h * haut + r))).resize((g, g), Image.LANCZOS)
    rond, sortie = Image.new("L", (g, g)), Image.new("RGBA", (g, g))
    d = ImageDraw.Draw(sortie)
    d.ellipse((8, 8, g - 8, g - 8), "#3a2208")
    for i in range(44):
        t = i / 43
        a, b, c = [round(x + (y - x) * (1 - abs(t - 0.4) * 1.5)) for x, y in zip((140, 84, 26), (255, 214, 120))]
        d.ellipse((16 + i, 16 + i, g - 16 - i, g - 16 - i), (a, b, c))
    ImageDraw.Draw(rond).ellipse((62, 62, g - 62, g - 62), 255)
    sortie.paste(tete, (0, 0), rond)
    return sortie.resize((n, n), Image.LANCZOS)


tout = [*ORDRE, "dos"]
sort = TMP if ESSAI else SORTIE
if all((TMP / f"{n}-cadre.png").exists() for n in tout):
    planche, tetes = Image.new("RGBA", (CW * 4, CH * 2)), Image.new("RGBA", (192 * 7, 192))
    for i, n in enumerate(tout):
        planche.paste(carte(n), (i % 4 * CW, i // 4 * CH))
        if n != "dos":
            tetes.paste(medaillon(n), (i * 192, 0))
    planche.save(sort / "village-roles.webp", quality=88, method=6)
    tetes.save(sort / "village-tetes.webp", quality=88, method=6)
if (TMP / "tombe.png").exists():
    Image.open(TMP / "tombe.png").convert("RGBA").resize((400, 400), Image.LANCZOS).save(sort / "village-tombe.webp", quality=88, method=6)

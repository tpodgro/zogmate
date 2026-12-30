#!/usr/bin/env python3
"""Modélise les bêtes qui nagent autour du lieu « Sous l'océan » et les rend d'avance.

    python3 tools/gen-mer.py [--essai] [espèce…]      (demande bpy, numpy et Pillow)

Écrit `assets/lieux/ocean-betes.webp`, la nage de chaque espèce image par image, et range
dans `assets/lieux/places.json`, sous `ocean.mer`, où trouver chacune, qui passe, à quelle
hauteur et à quelle allure, d'où montent les bulles et la couleur de l'eau aux quatre
heures. L'application et la page web lisent les mêmes nombres. Toutes nagent vers la droite.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from volume import *  # noqa: E402,F403
from mathutils import noise  # noqa: E402  (vient avec bpy)

LIEUX = Path(__file__).resolve().parent.parent / "assets/lieux"
TMP = Path("/tmp/mer")
TMP.mkdir(exist_ok=True)
ESSAI = "--essai" in sys.argv
TAU, PI, sin, cos = math.tau, math.pi, math.sin, math.cos
LARGE = 2048  # et la feuille se coupe tous les 2048 points : aucune espèce n'est à cheval

# Espèce : largeur et hauteur d'une image, nombre d'images, largeur vue par la caméra,
# d'où elle regarde (tour, hauteur, en degrés), battements par seconde, et part de l'eau
# qui la voile.
ESPECES = {
    "clown": (112, 80, 12, 1.35, -24, 8, 1.5, 0.10),
    "chirurgien": (112, 80, 12, 1.35, -24, 8, 1.3, 0.20),
    "lutjan": (112, 64, 12, 1.35, -24, 8, 1.7, 0.30),
    "tortue": (224, 168, 16, 2.6, -30, 24, 0.34, 0.16),
    "raie": (256, 176, 16, 3.05, -38, 26, 0.30, 0.34),
    "pieuvre": (248, 152, 16, 3.3, -22, 10, 0.50, 0.10),
    "meduse": (112, 184, 16, 1.25, 0, 10, 0.36, 0.10),
    "lune": (112, 184, 16, 1.25, 0, 10, 0.30, 0.10),
    "requin": (288, 128, 16, 2.75, -30, 9, 0.42, 0.24),
    "marteau": (288, 128, 16, 2.90, -34, 16, 0.36, 0.30),
    "baleine": (640, 304, 12, 3.36, -30, 11, 0.11, 0.30),
}


def hexa(c):
    return np.array(lin(c)[:3])


def mele(a, b, k):
    return a + (b - a) * min(1.0, max(0.0, k))


def doux(a, b, x):
    k = min(1.0, max(0.0, (x - a) / (b - a)))
    return k * k * (3 - 2 * k)


def peau(rough=0.42, clair=0.10, alpha=1.0, vernis=0.35):
    """Une peau peinte point par point ; `clair` la garde lisible à l'ombre."""
    m = bpy.data.materials.new("peau")
    m.use_nodes = True
    nt = m.node_tree
    b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    a = nt.nodes.new("ShaderNodeAttribute")
    a.attribute_name = "teinte"
    nt.links.new(a.outputs["Color"], b.inputs["Base Color"])
    nt.links.new(a.outputs["Color"], b.inputs["Emission Color"])
    b.inputs["Emission Strength"].default_value = clair
    b.inputs["Roughness"].default_value = rough
    b.inputs["Coat Weight"].default_value = vernis
    b.inputs["Alpha"].default_value = alpha
    return m


class Bete:
    """Des morceaux de peau, tous pliés par la même nage."""

    def __init__(self, nage=lambda p: p):
        self.nage, self.objets = nage, []

    def nappe(self, m, points, teintes, ferme=False, epais=0.0, subdiv=1):
        """Une surface donnée en rangées de points ; `ferme` : chaque rangée fait le tour."""
        n, k = len(points), len(points[0])
        v = [self.nage(Vector(p)) for r in points for p in r]
        f = [(i * k + j, (i + 1) * k + j, (i + 1) * k + (j + 1) % k, i * k + (j + 1) % k) for i in range(n - 1) for j in range(k if ferme else k - 1)]
        o = objet(v, f, m, lisse=True)
        t = o.data.attributes.new("teinte", "FLOAT_COLOR", "POINT")
        t.data.foreach_set("color", np.hstack([np.array([c for r in teintes for c in r]), np.ones((n * k, 1))]).astype(np.float32).ravel())
        if epais:
            q = o.modifiers.new("e", "SOLIDIFY")
            q.thickness, q.offset = epais, 0
        if subdiv:
            q = o.modifiers.new("s", "SUBSURF")
            q.levels = q.render_levels = subdiv
        return o

    def corps(self, m, section, teinte, n=34, k=28):
        """`section(s)` : centre, demi-hauteur et demi-largeur, du nez (0) à la queue (1)."""
        pts, tns = [], []
        for i in range(n + 1):
            s = i / n
            c, h, w = section(s)
            pts.append([(c[0], c[1] + sin(a) * w, c[2] + cos(a) * h) for a in (j / k * TAU for j in range(k))])
            tns.append([teinte(s, cos(j / k * TAU), sin(j / k * TAU)) for j in range(k)])
        return self.nappe(m, pts, tns, True)

    def oeil(self, p, r, blanc="#f6f3ea", iris="#101418", cote=1):
        p = self.nage(Vector(p))
        boule(mat(blanc, 0.2), *p, r)
        boule(mat(iris, 0.08), p.x + r * 0.22, p.y - cote * r * 0.42, p.z, r * 0.78)
        boule(mat("#ffffff", 0.2, glow=1.5), p.x + r * 0.42, p.y - cote * r * 1.05, p.z + r * 0.34, r * 0.2, fin=12)


def poisson(ph, haut, teinte, nageoire, bout, queue=1.0, voile=1.0):
    """Un petit poisson de récif : une unité du nez au bout de la queue."""

    def nage(p):
        s = 0.5 - p.x
        return Vector((p.x, p.y + 0.085 * (0.12 + max(0, s)) ** 1.4 * 1.5 * sin(TAU * ph - 4.2 * s), p.z))

    b, m, mf = Bete(nage), peau(0.34, 0.16), peau(0.5, 0.25)

    def section(s):
        h = haut * (sin(PI * min(1, s * 0.93 + 0.035)) ** 0.72) * (1 - 0.30 * s) + 0.028
        return (0.5 - 0.78 * s, 0, 0.012 * sin(PI * s)), h if 0 < s < 1 else h * 0.4, h * (0.46 if haut > 0.2 else 0.6)

    b.corps(m, section, teinte)
    n1, n2 = hexa(nageoire), hexa(bout)

    def aile(base, sens, larg, n=9, k=6, y=0.0, onde=0.0):
        """Une nageoire : `base` donne son pied, `sens` où elle pousse."""
        pts, tns = [], []
        for i in range(n + 1):
            t = i / n
            p, l = Vector(base(t)), larg(t)
            pts.append([p + Vector(sens(t)) * l * j / k + Vector((0, y + onde * sin(TAU * ph + t * 5) * (j / k) ** 2, 0)) for j in range(k + 1)])
            tns.append([mele(n1, n2, (j / k) ** 2.2 + 0.12 * (i % 2)) for j in range(k + 1)])
        b.nappe(mf, pts, tns, epais=0.008)

    dessus = lambda s: section(s)[1] * 0.93
    aile(lambda t: (0.5 - 0.78 * (0.22 + 0.68 * t), 0, dessus(0.22 + 0.68 * t)), lambda t: (-0.45 - 0.35 * t, 0, 1), lambda t: 0.13 * voile * (sin(PI * (0.10 + 0.82 * t)) ** 0.6), onde=0.02)
    aile(lambda t: (0.5 - 0.78 * (0.52 + 0.36 * t), 0, -dessus(0.52 + 0.36 * t)), lambda t: (-0.6 - 0.3 * t, 0, -1), lambda t: 0.12 * voile * (sin(PI * (0.12 + 0.80 * t)) ** 0.6), onde=0.02)
    aile(lambda t: (0.5 - 0.78 * 0.30 - 0.05 * t, 0.01, -dessus(0.32)), lambda t: (-0.7, 0, -1), lambda t: 0.13 * voile * (1 - 0.6 * t))
    # La queue, en éventail à deux lobes.
    pts, tns = [], []
    for i in range(13):
        a = (i / 12 - 0.5) * 1.75
        l = 0.25 * queue * (0.72 + 0.42 * abs(a / 0.875) ** 1.5)
        pts.append([(-0.27 - cos(a) * l * j / 6, 0, sin(a) * l * j / 6 * 1.05 + 0.026 * a) for j in range(7)])
        tns.append([mele(n1, n2, (j / 6) ** 2 + 0.12 * (i % 2)) for j in range(7)])
    b.nappe(mf, pts, tns, epais=0.009)
    # Les nageoires de côté, qui godillent.
    for c in (-1, 1):
        ouvre = 0.7 + 0.35 * sin(TAU * ph + 1)
        pts, tns = [], []
        for i in range(8):
            a = -0.75 + 1.25 * i / 7
            l = 0.17 * sin(PI * (0.2 + 0.65 * i / 7))
            pts.append([(0.17 - cos(a) * l * j / 5 * cos(ouvre), c * (section(0.42)[2] * 0.92 + sin(ouvre) * l * j / 5), -0.03 + sin(a) * l * j / 5) for j in range(6)])
            tns.append([mele(n1, n2, (j / 5) ** 2 * 0.8) for j in range(6)])
        b.nappe(mf, pts, tns, epais=0.006)
        b.oeil((0.375, c * section(0.16)[2] * 0.86, 0.045), 0.036, cote=-c)


def clown(ph):
    o, bl, n = hexa("#ff7a1c"), hexa("#fff8ee"), hexa("#1b1512")

    def teinte(s, z, y):
        c = mele(o, hexa("#ffa040"), -z * 0.7)
        for x, l in ((0.235, 0.05), (0.53, 0.062), (0.86, 0.034)):
            d = abs(s + 0.03 * z * z - x)
            c = mele(c, n, 1 - doux(l + 0.014, l + 0.028, d))
            c = mele(c, bl, 1 - doux(l - 0.006, l + 0.008, d))
        return c

    poisson(ph, 0.175, teinte, "#ff8a2a", "#241712", 0.85, 0.9)


def chirurgien(ph):
    bleu, nuit, or_ = hexa("#2467ee"), hexa("#0e1740"), hexa("#ffd23c")

    def teinte(s, z, y):
        c = mele(bleu, hexa("#57a0ff"), -z * 0.8)
        dos = doux(0.10, 0.22, z - 0.35 + 0.35 * sin(s * 5.2)) * doux(0.2, 0.3, s) * (1 - doux(0.86, 0.92, s))
        oeillet = 1 - doux(0.10, 0.17, math.hypot(s - 0.52, (z - 0.32) * 0.35))
        return mele(mele(c, nuit, dos * (1 - oeillet)), or_, doux(0.90, 0.96, s))

    poisson(ph, 0.215, teinte, "#ffd23c", "#ffe88a", 0.95, 0.85)


def lutjan(ph):
    jaune, blanc, bleu = hexa("#ffcf3a"), hexa("#fff4d6"), hexa("#4fb2f2")

    def teinte(s, z, y):
        c = mele(jaune, blanc, doux(0.1, -0.7, z))
        for h in (0.62, 0.34, 0.06, -0.22):
            c = mele(c, bleu, (1 - doux(0.045, 0.09, abs(z - h))) * (1 - doux(0.86, 0.95, s)))
        return c

    poisson(ph, 0.125, teinte, "#ffd84a", "#ffeb9a", 1.05, 0.75)


def tortue(ph):
    b, m, me = Bete(), peau(0.55, 0.10, vernis=0.1), peau(0.35, 0.10, vernis=0.5)
    leve = 0.05 * sin(TAU * ph + 0.6)
    vert, clair, creme = hexa("#5f8a4c"), hexa("#cfd694"), hexa("#efe6bd")
    brun, ambre, fonce = hexa("#8a5a2c"), hexa("#d99a48"), hexa("#4a2f1c")
    # La carapace : des écailles cernées de sombre.
    centres = [(x, 0) for x in (0.52, 0.2, -0.14, -0.46)] + [(x, s * 0.42) for x in (0.40, 0.04, -0.32) for s in (-1, 1)]
    pts, tns, vtr = [], [], []
    for i in range(41):
        r = i / 40
        rang, trang, bas = [], [], []
        for j in range(72):
            a = j / 72 * TAU
            bord = 0.76 * (1 - 0.10 * cos(a) - 0.05 * cos(2 * a)) * (1 + 0.012 * abs(sin(a * 9)))
            x, y = cos(a) * r * bord, sin(a) * r * bord * 0.80
            d = sorted(math.hypot((x - cx) * 0.9, y - cy) for cx, cy in centres)
            joint = doux(0.0, 0.045, d[1] - d[0]) if r < 0.84 else doux(0.02, 0.10, abs(sin(a * 9)))
            if 0.82 < r < 0.86:
                joint *= 0.3
            z = 0.36 * math.sqrt(max(0, 1 - r ** 2.3)) + 0.012 * joint
            rang.append((x, y, z + leve))
            rayon = 0.5 + 0.5 * sin(math.atan2(y - 0.01, x) * 23 + d[0] * 20)
            trang.append(mele(fonce, mele(brun, ambre, 0.25 + 0.6 * rayon * doux(0.0, 0.3, d[0]) + 0.3 * (r > 0.86)), 0.15 + 0.85 * joint))
            bas.append((x * 0.96, y * 0.96, -0.13 * math.sqrt(max(0, 1 - r ** 4)) + leve))
        pts.append(rang)
        tns.append(trang)
        vtr.append(bas)
    b.nappe(me, pts, tns, True)
    b.nappe(m, vtr, [[creme] * 72] * 41, True)

    def taches(u, v, k=1.0):
        """Des plaques brunes sur une peau claire."""
        t = sin(u * 31 * k + 2 * sin(v * 13)) * sin(v * 27 * k + 2 * sin(u * 11))
        return mele(clair, vert * 0.62, doux(-0.35, 0.1, t))

    # Tête et cou.
    hoche = 0.03 * sin(TAU * ph)

    def tete(s):
        x = 1.17 - 0.55 * s
        h = 0.135 * (sin(PI * min(1, 0.12 + s * 1.15)) ** 0.6 if s < 0.42 else 1 - 0.32 * doux(0.42, 0.7, s)) + 0.005
        return (x, 0, 0.13 + hoche * (1 - s) - 0.08 * s + leve), h * (0.35 if s == 0 else 1), h * (0.30 if s == 0 else 0.88)

    b.corps(m, tete, lambda s, z, y: mele(taches(s * 1.2, math.atan2(y, z) / 3), creme, doux(-0.3, -0.8, z)))
    for c in (-1, 1):
        b.oeil((1.02, c * 0.108, 0.17 + hoche + leve), 0.036, "#2a2118", cote=-c)

    def palme(x, y, c, long, large, a0, balaie, bat, vrille):
        pts, tns = [], []
        for i in range(15):
            t = i / 14
            a = a0 + balaie * t
            dx, dy = -sin(a), cos(a)
            z = bat * long * t * (0.55 + 0.45 * t)
            l = large * (sin(PI * (0.20 + 0.76 * t)) ** 0.7) * (1 - 0.35 * t)
            rang, trang = [], []
            for j in range(11):
                u = j / 10 - 0.5
                bombe = 0.028 * (1 - (2 * u) ** 2)
                rang.append((x + dx * long * t + cos(a) * u * l, c * (y + dy * long * t + sin(a) * u * l), z + bombe + vrille * u * l * t - 0.02 + leve))
                trang.append(mele(taches(t * 1.4, u * 0.9 + c), clair, doux(0.36, 0.5, abs(u))))
            pts.append(rang)
            tns.append(trang)
        b.nappe(m, pts, tns, epais=0.05)

    bat = sin(TAU * ph)
    for c in (-1, 1):
        palme(0.42, 0.42, c, 1.0, 0.40, 0.12 - 0.35 * cos(TAU * ph), 0.85, 0.62 * bat + 0.05, -0.9 * cos(TAU * ph))
        palme(-0.52, 0.34, c, 0.42, 0.28, 0.75 + 0.16 * sin(TAU * ph + c), 0.4, 0.12 * sin(TAU * ph + 2), 0.0)


def raie(ph):
    dos, bord, blanc = hexa("#223a5c"), hexa("#3f6d96"), hexa("#eef4f4")
    b, m = Bete(), peau(0.4, 0.09)

    def bosse(y):
        """La nage : une vague qui court vers le bout des ailes."""
        d = abs(y)
        return 0.40 * d ** 1.5 * sin(TAU * ph - 1.1 * d) + 0.03 * sin(TAU * ph + 2.6)

    for face in (1, -1):
        pts, tns = [], []
        for i in range(61):
            y = (i / 60 * 2 - 1) * 1.28
            d = abs(y) / 1.28
            av = 0.44 * (1 - d ** 1.7) - 0.34 * d ** 1.3 + (0.05 * (1 - doux(0.05, 0.22, d)))
            ar = -0.46 * (1 - d) ** 0.55 * (1 - 0.35 * sin(PI * min(1, d * 1.2))) - 0.42 * d ** 1.2
            rang, trang = [], []
            for j in range(25):
                u = j / 24
                x = av + (ar - av) * u
                e = 0.165 * (sin(PI * u ** 0.75) ** 0.8) * (0.12 + 0.88 * math.exp(-((d / 0.30) ** 2))) if 0 < j < 24 else 0
                rang.append((x, y, bosse(y) + e * (1 if face > 0 else 0.55) * face))
                if face > 0:
                    c = mele(dos, bord, doux(0.55, 1, d) + 0.5 * doux(0.86, 1, u))
                    epaule = math.hypot((d - 0.20) / 0.17, (u - 0.27) / 0.10)
                    c = mele(c, blanc, 0.85 * (1 - doux(0.55, 1.1, epaule)))
                else:
                    c = mele(blanc, bord, 0.8 * doux(0.75, 1, d) + 0.6 * doux(0.9, 1, u))
                    if d < 0.17 and any(abs(u - 0.40 - 0.06 * q) < 0.012 for q in range(4)) and d > 0.06:
                        c = bord
                trang.append(c)
            pts.append(rang)
            tns.append(trang)
        b.nappe(m, pts, tns)
    for c in (-1, 1):
        pts = []
        for i in range(9):
            t = i / 8
            pts.append([(0.42 + 0.30 * t, c * (0.21 - 0.05 * t + 0.02 * cos(q)), bosse(0.2) - 0.02 - 0.08 * t * t + 0.065 * (1 - 0.4 * t) * sin(q)) for q in (k / 8 * TAU for k in range(8))])
        b.nappe(m, pts, [[mele(dos, bord, i / 8)] * 8 for i in range(9)], True)
        b.oeil((0.36, c * 0.265, bosse(0.26) + 0.035), 0.03, "#0c1420", cote=-c)
    queue = [(-0.42 - 1.0 * t, 0.10 * sin(TAU * ph - 3 * t) * t, bosse(0) + 0.05 * sin(TAU * ph - 2 * t) * t) for t in (i / 12 for i in range(13))]
    tuyau(mat("#223a5c", 0.5), queue, 0.026, bout=0.006)


def pieuvre(ph):
    corail, rose, creme, lie = hexa("#e8553c"), hexa("#ff9270"), hexa("#ffdcc0"), hexa("#9c2a35")
    b, m = Bete(), peau(0.38, 0.13, vernis=0.5)
    # Elle s'ouvre lentement, puis se referme d'un coup et file.
    ouvre = 0.5 + 0.5 * cos(TAU * (ph ** 0.72 if ph else 0))

    def taches(u, v):
        t = sin(u * 17 + 3 * sin(v * 3)) * sin(v * 9 + 2 * sin(u * 8))
        return mele(corail, rose, doux(0.1, 0.7, t))

    def manteau(s):
        x = 1.28 - 1.36 * s
        g = 1 + 0.07 * ouvre
        h = 0.40 * g * sin(PI * min(1, 0.03 + s * 0.90)) ** 0.62 * (1 - 0.40 * doux(0.45, 0.85, s)) + 0.10 * doux(0.75, 1, s)
        return (x, 0, 0.10 * sin(PI * s) - 0.02), max(0.01, h * 0.86), max(0.01, h)

    b.corps(m, manteau, lambda s, z, y: mele(mele(taches(s * 2, math.atan2(y, z)), lie, 0.45 * doux(0.2, 1, z)), creme, 0.8 * doux(-0.2, -0.95, z)), 44, 36)
    for c in (-1, 1):
        q = Vector((0.13, c * 0.27, 0.19))
        boule(m_unie("#e8553c"), *q, 0.13)
        b.oeil((q.x + 0.02, q.y + c * 0.075, q.z + 0.03), 0.085, "#ffd76a", "#1a0f14", cote=-c)
    # Huit bras, et la peau qui les relie.
    racines = []
    for i in range(8):
        a = (i + 0.5) / 8 * TAU
        axe, dehors = [], Vector((0, sin(a), cos(a)))
        n, long = 30, 1.62 + 0.12 * sin(i * 2.3)
        p, ang = Vector((-0.02, 0, 0.02)) + dehors * 0.17, (0.22 + 0.95 * ouvre)
        for j in range(n + 1):
            t = j / n
            axe.append(p.copy())
            w = ang * (1 - 1.35 * t) + 0.55 * t * sin(TAU * ph - 5.0 * t + i * 0.9)
            p = p + (Vector((-cos(w), 0, 0)) + dehors * sin(w)) * long / n + Vector((0, 0.012 * sin(5 * t + i + TAU * ph) * t, 0))
        racines.append(axe)
        pts, tns = [], []
        for j, q in enumerate(axe):
            t = j / n
            d = (axe[min(n, j + 1)] - axe[max(0, j - 1)]).normalized()
            u = d.cross(dehors).normalized()
            v = u.cross(d).normalized()
            r = 0.105 * (1 - t) ** 0.8 + 0.010
            pts.append([q + u * cos(k / 10 * TAU) * r + v * sin(k / 10 * TAU) * r for k in range(10)])
            tns.append([mele(taches(t * 2.4 + i, k / 10 * TAU), creme, 0.9 * doux(0.35, 0.8, sin(k / 10 * TAU) * (1 if v.dot(dehors) < 0 else -1))) for k in range(10)])
        b.nappe(m, pts, tns, True)
        ventouse = mat("#ffe6d2", 0.4, glow=0.08)
        for j in range(3, 24, 2):
            t = j / n
            q = axe[j] - dehors * (0.105 * (1 - t) ** 0.8)
            boule(ventouse, *q, 0.030 * (1 - t) + 0.006, (1, 1, 0.8), fin=10)
    for i in range(8):
        a, c = racines[i], racines[(i + 1) % 8]
        pts = []
        for j in range(11):
            milieu = sum(((r[j]) for r in racines), Vector()) / 8
            pts.append([(a[j].lerp(c[j], k / 6)).lerp(milieu, 0.55 * sin(PI * k / 6) * (0.25 + 0.75 * j / 10)) for k in range(7)])
        b.nappe(m, pts, [[mele(corail, rose, j / 14) for _ in range(7)] for j in range(11)], epais=0.02)


def m_unie(c):
    return mat(c, 0.38, vernis=0.5, glow=0.13)


def lune(ph):
    """La même méduse, bleue comme la lune."""
    meduse(ph, ("#8fdcff", "#4f7dff", "#f0fbff"))


def meduse(ph, tons=("#ff9ed8", "#9a7cff", "#e9f4ff")):
    b = Bete()
    serre = 0.5 + 0.5 * sin(TAU * ph)
    rose, violet, clair = (hexa(c) for c in tons)
    voile, coeur = peau(0.25, 0.75, 0.42), peau(0.4, 1.0, 0.8)
    large, haut = 0.45 * (1 - 0.20 * serre), 0.40 * (1 + 0.16 * serre)
    z0 = 0.52 + 0.05 * sin(TAU * ph - 0.9)

    def cloche(k, m, teinte, creux=0.0):
        pts, tns = [], []
        for i in range(19):
            t = i / 18
            a = t * (PI / 2 + 0.38)
            rang = []
            for j in range(48):
                q = j / 48 * TAU
                r = sin(a) * large * k * (1 + 0.035 * cos(q * 8) * t ** 3) * (1 - 0.35 * serre * doux(0.8, 1, t))
                rang.append((cos(q) * r, sin(q) * r, z0 + cos(a) * haut * k - creux))
            pts.append(rang)
            tns.append([mele(teinte[0], teinte[1], t ** 1.5 + 0.25 * (cos(j / 48 * TAU * 8) > 0.7)) for j in range(48)])
        b.nappe(m, pts, tns, True)

    cloche(1.0, voile, (clair, rose))
    cloche(0.72, voile, (rose, violet), 0.02)
    for i in range(4):
        a = i / 4 * TAU + 0.5
        tuyau_teint(b, coeur, [(cos(a) * 0.13 + cos(a + q) * 0.075, sin(a) * 0.13 + sin(a + q) * 0.075, z0 + haut * 0.42) for q in (k / 12 * TAU for k in range(13))], 0.024, 0.024, rose, rose)
    for i in range(20):
        a = i / 20 * TAU
        l = 0.95 + 0.3 * sin(i * 2.4)
        pts = []
        for j in range(17):
            t = j / 16
            r = large * 0.93 * (1 - 0.35 * serre) * (1 - 0.35 * t) + 0.05 * sin(TAU * ph - 5 * t + i) * t
            pts.append((cos(a) * r + 0.05 * sin(TAU * ph - 6 * t + i * 0.4) * t, sin(a) * r, z0 - 0.12 - l * t * (1 - 0.10 * serre)))
        tuyau_teint(b, voile if i % 2 else coeur, pts, 0.011, 0.004, rose, violet)
    for i in range(5):
        a = i / 5 * TAU + 0.3
        pts, tns = [], []
        for j in range(25):
            t = j / 24
            x, y = cos(a) * 0.08 + 0.09 * sin(TAU * ph - 5.5 * t + i) * t, sin(a) * 0.08
            w = 0.075 * (1 - 0.75 * t) * (1 + 0.4 * sin(t * 30 + i))
            pts.append([(x - w, y + 0.03 * sin(t * 26), z0 + 0.08 - 0.95 * t), (x, y - 0.03, z0 + 0.08 - 0.95 * t), (x + w, y + 0.03 * cos(t * 26), z0 + 0.08 - 0.95 * t)])
            tns.append([clair, rose, clair])
        b.nappe(coeur, pts, tns)


def tuyau_teint(b, m, pts, r0, r1, c0, c1):
    n = len(pts) - 1
    b.nappe(m, [[Vector(p) + Vector((cos(k / 6 * TAU), sin(k / 6 * TAU), 0)) * (r0 + (r1 - r0) * i / n) for k in range(6)] for i, p in enumerate(pts)], [[mele(c0, c1, i / n)] * 6 for i in range(n + 1)], True)


def marteau(ph):
    requin(ph, True)


def requin(ph, tete_large=False):
    dos, flanc, blanc = (hexa("#6d6a5c"), hexa("#8f8b78"), hexa("#f1efe4")) if tete_large else (hexa("#42566a"), hexa("#6c8296"), hexa("#eef3f4"))
    bout = dos * 0.45

    def nage(p):
        s = max(0, 1.2 - p.x)
        a = 0.17 * (0.10 + s / 2.4) ** 1.7 * sin(TAU * ph - 2.5 * s)
        return Vector((p.x, p.y + a, p.z))

    b, m = Bete(nage), peau(0.40, 0.09, vernis=0.25)

    def section(s):
        x = 1.18 - 2.05 * s
        h = 0.245 * sin(PI * min(1, 0.015 + s ** 0.80 * 0.97)) ** 0.88 * (1 - 0.15 * s) + 0.026
        l = h * 0.86
        if tete_large and s < 0.10:
            h *= 0.55 + 4.5 * s
        return (x, 0, 0.04 - 0.02 * (1 - doux(0, 0.25, s)) + 0.02 * s), (h if 0 < s < 1 else 0.004), (l if 0 < s < 1 else 0.004)

    def teinte(s, z, y):
        c = mele(dos, flanc, doux(0.75, -0.05, z))
        c = mele(c, blanc, doux(-0.08, -0.30, z + 0.10 * sin(s * 9)))
        for i in range(5):
            # Les ouïes, cinq traits penchés
            if abs(s - 0.262 - 0.015 * i - 0.014 * z) < 0.0032 and -0.40 < z < 0.38:
                c = c * 0.30
        if not tete_large and abs(z + 0.62 - 3.2 * (s - 0.06)) < 0.075 and 0.05 < s < 0.15:
            c = c * 0.30
        return c

    b.corps(m, section, teinte, 260, 72)

    def aileron(pied, fleche, haut_, corde, ep=0.035, dy=(0, 0), n=14, noir=0.0, creux=0.35):
        """Une nageoire en faux : elle part de `pied`, pousse selon `haut_`, et se couche en arrière."""
        pts, tns = [], []
        for i in range(n + 1):
            t = i / n
            l = corde * (1 - t) ** 0.75 * (1 - 0.18 * t) + 0.012
            p0 = Vector(pied) + Vector(haut_) * t + Vector((-fleche * t ** 1.25, 0, 0))
            rang, tr = [], []
            for k in range(11):
                u = k / 10
                rang.append(p0 + Vector((-u * l + creux * l * sin(PI * t) * 0.35 * u * u, 0, 0)))
                tr.append(mele(mele(dos, flanc, 0.35 * u), bout, noir * doux(0.72, 0.9, t)))
            pts.append(rang)
            tns.append(tr)
        b.nappe(m, pts, tns, epais=ep)

    grand = 1.15 if tete_large else 1.0
    aileron((0.30, 0, 0.225), 0.24, (0, 0, 0.36 * grand), 0.36, noir=1)
    aileron((-0.44, 0, 0.115), 0.09, (0, 0, 0.09), 0.13, 0.022)
    aileron((-0.42, 0, -0.095), 0.09, (0, 0, -0.09), 0.13, 0.022)
    for c in (-1, 1):
        aileron((0.44, c * 0.16, -0.07), 0.34, (0, c * 0.58, -0.20), 0.30, 0.035, noir=0.8)
        aileron((-0.16, c * 0.09, -0.13), 0.10, (0, c * 0.14, -0.09), 0.16, 0.022)
        if not tete_large:
            b.oeil((1.18 - 2.05 * 0.095, c * section(0.095)[2] * 0.93, 0.05), 0.024, "#20262c", "#050708", cote=-c)
    # La queue : le lobe du haut, bien plus long que celui du bas
    aileron((-0.80, 0, 0.045), 0.40, (0, 0, 0.50), 0.20, 0.030, noir=0.6)
    aileron((-0.80, 0, 0.055), 0.17, (0, 0, -0.27), 0.18, 0.028, noir=0.6)
    if tete_large:
        pts, tns = [], []
        for i in range(33):
            y = (i / 32 * 2 - 1) * 0.47
            d = abs(y) / 0.47
            av, l = 1.24 - 0.13 * d ** 2 + 0.014 * cos(y * 34), 0.25 * (1 - 0.35 * d ** 3)
            e = 0.052 * (1 - 0.35 * d) * (0.35 if i in (0, 32) else 1)
            pts.append([(av - l * (0.5 - 0.5 * cos(a)), y, 0.0 + e * sin(a)) for a in (k / 20 * TAU for k in range(20))])
            tns.append([mele(blanc, dos, doux(-0.5, 0.2, sin(k / 20 * TAU))) for k in range(20)])
        b.nappe(m, pts, tns, True)
        for c in (-1, 1):
            b.oeil((1.05, c * 0.468, 0.0), 0.032, "#e8d9a0", "#050708", cote=-c)


def baleine(ph):
    """Une baleine à bosse : gorge plissée, tête et nageoires bosselées, balanes et cicatrices."""
    dos, flanc, blanc = hexa("#22374a"), hexa("#45647c"), hexa("#dfe8e6")
    balane = hexa("#cfc8b0")
    hasard = random.Random(8)
    bruit = lambda x, y, z=0.0, k=1.0: noise.noise(Vector((x * k, y * k, z * k)))

    def nage(p):
        s = max(0, 0.7 - p.x)
        return Vector((p.x, p.y, p.z + 0.075 * (s / 1.6) ** 1.8 * 2.4 * sin(TAU * ph - 1.5 * s) + 0.015 * sin(TAU * ph + 1)))

    b, m, mb = Bete(nage), peau(0.62, 0.07, vernis=0.12), peau(0.85, 0.12, vernis=0)

    # Le profil d'une baleine à bosse : (s, dessus, dessous, demi-largeur)
    PROFIL = [(0, 0.004, -0.004, 0.004), (0.02, 0.040, -0.055, 0.075), (0.07, 0.078, -0.140, 0.150), (0.15, 0.125, -0.245, 0.220), (0.24, 0.185, -0.330, 0.270), (0.34, 0.235, -0.360, 0.300), (0.45, 0.255, -0.315, 0.295), (0.56, 0.240, -0.235, 0.250), (0.68, 0.195, -0.155, 0.175), (0.80, 0.130, -0.095, 0.100), (0.90, 0.085, -0.060, 0.052), (1.0, 0.055, -0.038, 0.030)]

    def profil(s):
        for (s0, *a), (s1, *c) in zip(PROFIL, PROFIL[1:]):
            if s <= s1:
                k = (s - s0) / (s1 - s0)
                k = k if s0 == 0 else k * k * (3 - 2 * k) * 0.35 + k * 0.65
                return [mele(x, y, k) for x, y in zip(a, c)]
        return PROFIL[-1][1:]

    n, k = 300, 200
    bosses = [(hasard.uniform(0.025, 0.17), hasard.choice((-1, 1)) * hasard.uniform(0.15, 1.25)) for _ in range(34)]
    plaques = [(hasard.uniform(0.02, 0.30), hasard.uniform(0, TAU), hasard.uniform(0.010, 0.026)) for _ in range(16)] + [(0.045 + 0.012 * i, 2.0 + 0.05 * i, 0.017) for i in range(5)]
    raies = [(hasard.uniform(0.25, 0.85), hasard.uniform(0, 2.6), hasard.uniform(-3, 3), hasard.uniform(0.02, 0.07)) for _ in range(26)]
    pts, tns = [], []
    for i in range(n + 1):
        s = (i / n) ** 1.12
        x = 1.42 - 2.45 * s
        haut, bas, large = profil(s)
        centre, demi = (haut + bas) / 2, (haut - bas) / 2
        rang, trang = [], []
        for j in range(k):
            a = j / k * TAU
            z, y = cos(a), sin(a)
            # La gorge : une vingtaine de plis, du menton au nombril
            gorge = doux(-0.10, -0.32, z) * doux(0.015, 0.05, s) * (1 - doux(0.50, 0.60, s))
            pli = abs(sin(math.atan2(y, -z) * 11))
            sillon = (1 - doux(0.0, 0.42, pli)) * gorge
            r = 1 - 0.050 * sillon
            # La mâchoire du bas déborde, et une lèvre la sépare du haut
            ligne = 0.02 + 0.36 * doux(0.05, 0.24, s) * -1 + 0.10
            levre = (1 - doux(0.0, 0.075, abs(z - ligne))) * (1 - doux(0.225, 0.25, s)) * doux(0.004, 0.02, s)
            r -= 0.075 * levre
            if z < ligne and s < 0.24:
                r += 0.035 * doux(0.0, 0.15, ligne - z)
            p = [x, y * large * r, centre + z * demi * r]
            grain = bruit(x, y * 0.4, z * 0.4, 9) * 0.5 + bruit(x, y * 0.4, z * 0.4, 23) * 0.3
            c = mele(dos, flanc, 0.45 + 0.9 * grain - 0.45 * z)
            # Le ventre pâle, par taches déchiquetées
            clair = doux(-0.30, -0.62, z + 0.55 * bruit(x, y * 0.5, 3, 4) + 0.55 * doux(0.45, 0.7, s))
            c = mele(c, blanc, 0.80 * clair)
            c = mele(c, dos * 0.55, 0.75 * sillon)
            c = mele(c, dos * 0.25, 0.90 * levre)
            for s0, a0, pente, long in raies:
                ds = s - s0
                if abs(ds) < long and abs((a if a < PI else TAU - a) - a0 - pente * ds) < 0.026:
                    c = mele(c, blanc, 0.42 * (1 - abs(ds) / long))
            for s0, a0, r0 in plaques:
                d = math.hypot(s - s0, (((a - a0 + PI) % TAU) - PI) * 0.09)
                if d < r0:
                    c = mele(c, balane, (0.45 + 0.5 * (bruit(x, y, z, 60) > -0.05)) * (1 - d / r0) ** 0.5)
            rang.append(p)
            trang.append(c)
        pts.append(rang)
        tns.append(trang)
    b.nappe(m, pts, tns, True)

    def au_corps(s, a, dehors=0.0):
        haut, bas, large = profil(s)
        return Vector((1.42 - 2.45 * s, sin(a) * (large + dehors), (haut + bas) / 2 + cos(a) * ((haut - bas) / 2 + dehors)))

    def galet(p, r, c, e=(1, 1, 0.7)):
        pts, tns = [], []
        for i in range(7):
            q = i / 6 * PI
            pts.append([(p.x + sin(q) * cos(t) * r * e[0], p.y + sin(q) * sin(t) * r * e[1], p.z + cos(q) * r * e[2]) for t in (u / 10 * TAU for u in range(10))])
            tns.append([c * (0.8 + 0.35 * cos(q))] * 10)
        b.nappe(mb, pts, tns, True)

    # Les tubercules de la tête, et des grappes de balanes au menton et sur la mâchoire
    for s, a in bosses:
        galet(au_corps(s, a, -0.002), hasard.uniform(0.010, 0.016), flanc * 1.05)
    for s0, a0, r0 in plaques:
        for _ in range(9):
            galet(au_corps(max(0.012, s0 + hasard.gauss(0, r0 * 0.5)), a0 + hasard.gauss(0, r0 * 5), 0.0), hasard.uniform(0.005, 0.010), balane, (1, 1, 1))
    for c in (-1, 1):
        # L'œil, bas et loin derrière, avec sa paupière
        o = au_corps(0.235, c * 1.86, -0.004)
        for r, t in ((0.034, 0.0), (0.024, 0.010)):
            galet(o + Vector((0, c * t, 0)), r, flanc * (1.0 if t == 0 else 0.35), (1.25, 0.6, 0.8))
        b.oeil((o.x, o.y + c * 0.014, o.z), 0.016, "#1a1512", "#050608", cote=-c)
        # De très longues nageoires blanches, au bord d'attaque bosselé
        bat = 0.30 * sin(TAU * ph + 0.8)
        pts, tns = [], []
        for i in range(61):
            t = i / 60
            l = 0.215 * (sin(PI * (0.20 + 0.78 * t)) ** 0.62) * (1 - 0.25 * t)
            q = Vector((0.62 - 0.40 * t - 0.34 * t * t, c * (0.245 + 0.62 * t), -0.215 - (0.50 - bat) * t + 0.12 * t * t))
            rang, trang = [], []
            for j in range(25):
                a = j / 24 * TAU
                u, e = cos(a) * 0.5, sin(a) * 0.024 * (1 - 0.6 * t)
                bord = 0.020 * max(0, sin(t * 46)) ** 2 * (1 - 0.4 * t) * doux(0.2, 0.5, u)
                rang.append(q + Vector((u * l + bord, 0, e)))
                g = bruit(t * 3 + c, u * 2, 1, 3)
                trang.append(mele(mele(dos, flanc, 0.4), blanc, doux(0.02, 0.45, t * 0.9 + 0.5 * g + 0.12 * (e < 0)) * 0.92))
            pts.append(rang)
            tns.append(trang)
        b.nappe(m, pts, tns, True)
        for i in range(4):
            t = 0.25 + 0.2 * i
            galet(Vector((0.62 - 0.40 * t - 0.34 * t * t + 0.082 * (1 - 0.35 * t), c * (0.245 + 0.62 * t), -0.215 - (0.50 - bat) * t + 0.12 * t * t)), 0.011, balane)
        # La caudale, large, échancrée, au bord de fuite dentelé
        pts, tns = [], []
        for i in range(41):
            t = i / 40
            l = 0.27 * (1 - t) ** 0.60 + 0.012
            q = Vector((-0.98 - 0.40 * t ** 1.25 + 0.10 * sin(PI * t), c * 0.60 * t, 0.010 + 0.05 * t * sin(TAU * ph - 2.6)))
            rang, trang = [], []
            for j in range(21):
                u = j / 20
                dent = 0.014 * sin(t * 60) * u ** 4 * (1 - t)
                rang.append(q + Vector((0.10 * (1 - t) - u * l - 0.05 * (1 - doux(0, 0.10, t)) * -u + dent, 0, 0.012 * sin(PI * u))))
                trang.append(mele(mele(dos, flanc, 0.5 * u + 0.5 * bruit(t, u, c, 5)), blanc, 0.5 * doux(0.75, 1, u) * (0.5 + bruit(t, u, 2, 14))))
            pts.append(rang)
            tns.append(trang)
        b.nappe(m, pts, tns, epais=0.026)
    galet(au_corps(1.0, 0, -0.040), 0.056, dos, (1.5, 0.6, 0.85))
    # La petite dorsale sur sa bosse, puis les crêtes du pédoncule
    b.nappe(m, [[(-0.02 - 0.17 * t - u * 0.24 * (1 - t) ** 0.8, 0, profil(0.62)[0] - 0.035 + 0.125 * t - 0.03 * u) for u in (q / 8 for q in range(9))] for t in (i / 10 for i in range(11))], [[mele(dos, flanc, 0.3 * q / 8) for q in range(9)]] * 11, epais=0.045)
    for i in range(7):
        s = 0.74 + 0.03 * i
        galet(au_corps(s, 0, -0.008), 0.026 - 0.002 * i, dos * 1.2, (1.3, 0.6, 0.8))


def filmer(nom):
    w, h, n, vu, tour_, haut, *_ = ESPECES[nom]
    for i in range(n):
        if ESSAI and i % (n // 4):
            continue
        k = 2
        s = neuf(w * k, h * k, 14 if ESSAI else 40)
        ciel("#a9dcec", 0.62)
        globals()[nom](i / n)
        # Le jour vient d'en haut ; un reflet du sable remonte sous le ventre.
        lampe((0, 0, 9), "#f2fffb", 3.4, 0.25, "SUN", (0.4, 1.6, 0))
        lampe((0, -6, -3), "#7fd0d8", 0.9, 0.6, "SUN", (0, 0, 0.5))
        c = Vector((0.0, 0, 0))
        if nom == "pieuvre":
            c = Vector((-0.22, 0, 0.0))
        elif nom == "raie":
            c = Vector((-0.22, 0, 0))
        elif nom == "tortue":
            c = Vector((0.10, 0, -0.04))
        elif nom == "baleine":
            c = Vector((0.02, 0, -0.20))
        elif nom in ("requin", "marteau"):
            c = Vector((0.0, 0, 0.06))
        a, e = math.radians(tour_), math.radians(haut)
        o = vue(c + Vector((sin(a) * cos(e), -cos(a) * cos(e), sin(e))) * 20, c, 50)
        o.data.type, o.data.ortho_scale = "ORTHO", max(vu, vu * h / w) if w >= h else vu * h / w
        rendre(TMP / f"{nom}-{i:02}.png")
    print("BÊTE", nom, flush=True)


# Qui passe : espèce, largeur en parts du lointain, hauteur, montée pendant la traversée,
# secondes pour traverser (une pause hors de vue suit), départ, sens, combien ils sont, et
# leur écart. Du plus loin au plus près.
PASSANTS = [
    ("baleine", 0.46, 0.41, 0.04, 105, 0.30, 1, 1, 0),
    ("lutjan", 0.016, 0.31, -0.04, 74, 0.10, -1, 26, 0.20),
    ("marteau", 0.150, 0.40, 0.06, 70, 0.92, -1, 1, 0),
    ("raie", 0.115, 0.36, -0.08, 74, 0.05, -1, 1, 0),
    ("lutjan", 0.024, 0.38, 0.05, 52, 0.55, 1, 20, 0.20),
    ("chirurgien", 0.032, 0.46, -0.05, 60, 0.80, -1, 9, 0.15),
    ("raie", 0.165, 0.33, 0.12, 63, 0.62, 1, 1, 0),
    ("tortue", 0.125, 0.42, -0.14, 82, 0.40, -1, 1, 0),
    ("requin", 0.215, 0.44, -0.07, 48, 0.55, 1, 1, 0),
    ("clown", 0.030, 0.52, 0.03, 46, 0.25, 1, 7, 0.11),
    ("pieuvre", 0.150, 0.44, 0.08, 58, 0.18, 1, 1, 0),
    ("requin", 0.170, 0.47, 0.05, 61, 0.15, -1, 1, 0),
    ("tortue", 0.085, 0.35, 0.06, 97, 0.88, 1, 1, 0),
    ("pieuvre", 0.110, 0.50, -0.16, 71, 0.72, -1, 1, 0),
]
# Les méduses montent doucement : espèce, largeur, abscisse, secondes, départ. Il y en a
# toujours quelques-unes en vue, de part et d'autre du dôme.
MONTANTS = [
    ("meduse", 0.030, 0.64, 150, 0.10),
    ("lune", 0.034, 0.42, 165, 0.62),
    ("lune", 0.046, 0.30, 140, 0.30),
    ("meduse", 0.050, 0.71, 150, 0.52),
    ("lune", 0.058, 0.80, 160, 0.22),
    ("meduse", 0.062, 0.21, 155, 0.68),
    ("lune", 0.040, 0.55, 145, 0.88),
    ("meduse", 0.042, 0.10, 135, 0.42),
    ("lune", 0.052, 0.91, 150, 0.78),
]
BULLES = [0.13, 0.27, 0.41, 0.585, 0.71, 0.86]
EAU = ["#3c9a9c", "#1a80a4", "#7d4a80", "#0e2f66"]
# Ce que chaque battement pousse en avant celles qui nagent par à-coups.
ELANS = {"pieuvre": 0.007, "meduse": 0.006, "lune": 0.006}
CLARTE = [0.96, 1.0, 0.84, 0.62]
LUEUR = ["#fff0d0", "#dffff4", "#ffb8a0", "#6fa8ff"]


def ranger():
    """Les images, rangées espèce après espèce, et ce que les clients en savent."""
    y, blocs, plans = 0, [], {}
    for nom, (w, h, n, *_, rythme, voile) in ESPECES.items():
        cols = min(n, LARGE // w)
        rangs = math.ceil(n / cols)
        if y // LARGE != (y + rangs * h - 1) // LARGE:
            y = (y // LARGE + 1) * LARGE
        for i in range(n):
            im = Image.open(TMP / f"{nom}-{i:02}.png").convert("RGBa").resize((w, h), Image.LANCZOS).convert("RGBA")
            blocs.append((im, (i % cols * w, y + i // cols * h)))
        plans[nom] = {"y": y, "taille": [w, h], "images": n, "rang": cols, "rythme": rythme, "voile": voile, "elan": ELANS.get(nom, 0), "luit": nom in ("meduse", "lune")}
        y += rangs * h
    large = max(p["rang"] * p["taille"][0] for p in plans.values())
    feuille = Image.new("RGBA", (large, y))
    for im, ou in blocs:
        feuille.paste(im, ou)
    feuille.save(LIEUX / "ocean-betes.webp", quality=86, alpha_quality=90, method=6)
    lieux = json.loads((LIEUX / "places.json").read_text())
    teinte = lambda c: [int(c[i:i + 2], 16) for i in (1, 3, 5)]
    lieux["ocean"]["mer"] = {"feuille": [large, y], "betes": plans, "passants": PASSANTS, "montants": MONTANTS, "bulles": BULLES, "eau": [teinte(c) for c in EAU], "lueur": [teinte(c) for c in LUEUR], "clarte": CLARTE}
    (LIEUX / "places.json").write_text(json.dumps(lieux, separators=(",", ":"), ensure_ascii=False))
    print(feuille.size, (LIEUX / "ocean-betes.webp").stat().st_size // 1024, "Ko")


for nom in [a for a in sys.argv[1:] if a in ESPECES] or ([] if "--ranger" in sys.argv else ESPECES):
    filmer(nom)
if not ESSAI and ("--ranger" in sys.argv or len(sys.argv) == 1):
    ranger()

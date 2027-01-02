#!/usr/bin/env python3
"""Dessine les accessoires des flammes, pour l'application et le client web.

Un seul dessin, lu par les deux : `assets/accessoires.json`.

    python3 tools/gen-accessoires.py

Repère : celui de `flame.rs`. Les yeux sont en (138, 246) et (262, 246), la
bouche vers y = 313, le haut du crâne à y = 128, le pied à y = 368.

Un accessoire est une liste de couches, dans l'ordre où on les peint :
[drapeaux, couleur, opacité, épaisseur, points, vie, tenue, motif, vif]. Une épaisseur nulle remplit la
forme. Les points sont un départ puis des courbes de Bézier : x, y, puis
six nombres par courbe ; aucun point, ceux de la couche d'avant. La couleur « F » est celle de la flamme. La vie, facultative,
fait bouger la couche : voir `vit`, puis `onde` et `bat`. La tenue, facultative aussi, dit comment elle
tourne avec une flamme en volume : voir `TENUES`. Un point tient un petit motif : voir `motifs`. Une
couche vive, enfin, calcule ses formes à chaque image, un feu ou un éclair : voir `vive`.

Ce qui est légendaire ou mythique bouge sans cesse : un essai y veille dans `skin.rs`.

Drapeaux : m, la couche a sa jumelle en miroir ; v, un verre (le Cyclope n'en
porte qu'un, au milieu) ; b, derrière la flamme ; f, invisible de dos ; u, sous
le visage ; s, posé au pied, sans suivre le visage ; o, trait fermé ; k, dans le
dos, donc devant la flamme quand on la voit de dos ; l, une lumière, que le lieu
n'assombrit pas. Trois font vivre un objet : c, il scintille ; d, il flotte ; a,
il bat comme une aile ; r, il monte et s'efface, comme une bulle ; t, il tourne
sur lui-même ; e, il lance un éclat de temps en temps. Enfin : q, il ne se voit que de
dos ; h, il suit la main ; n, une ombre, qui s'efface quand un cri soulève le chapeau ;
j, au cou, il descend quand la bouche s'ouvre en grand ; x, une facette, coupée au bord de la flamme :
en volume, `flamme.glsl` taille la pierre lui-même ; p et y, des yeux dessinés sur
des lunettes, qui suivent le regard et se ferment. Le générateur ajoute w aux poils
d'une barbe : ils prennent la couleur choisie ; et i à une barbe qui descend sous le
menton : une cravate, qui porte aussi i, passe alors devant elle au lieu de derrière.
3, seulement à plat : en volume, un objet de `SOLIDES` ou `flamme.glsl` le remplace.
z, un costume : il dépasse sous la tête et tourne
avec le corps. De dos, on voit dépasser de la flamme les barbes et ce qui porte i. Yeux et bouches ont les leurs.

Les outils sont des images en 3D, rendues d'avance par `gen-outils.py` ; ici, seulement
la main qui les tient et leurs gestes.

Ne jamais changer l'ordre d'une liste : le numéro voyage entre les membres. Un
nouvel accessoire se met à la fin.
"""
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

INK, CREAM, WHITE = "#17181d", "#f4f1ea", "#ffffff"
ORANGE, GOLD, TEAL, BLUE, PINK = "#ff502b", "#f2b63c", "#4fb3a0", "#7d93dc", "#e889a8"
RED, BROWN = "#d8323a", "#7a4a2b"
K = 0.5523


def path(text):
    """Un chemin SVG (M, L, C, Q, Z) en départ et courbes ; des points déjà prêts restent tels quels."""
    if isinstance(text, list):
        return text
    parts = text.replace(",", " ").split()
    out, at, i, op = [], None, 0, None
    start = None

    def take(n):
        nonlocal i
        got = [float(v) for v in parts[i:i + n]]
        i += n
        return got

    while i < len(parts):
        if parts[i].isalpha():
            op = parts[i]
            i += 1
        if op == "M":
            at = start = take(2)
            out += at
            op = "L"
        elif op == "L":
            to = take(2)
            out += at + to + to
            at = to
        elif op == "C":
            c = take(6)
            out += c
            at = c[4:]
        elif op == "Q":
            q = take(4)
            a = [at[k] + (q[k] - at[k]) * 2 / 3 for k in (0, 1)]
            b = [q[2 + k] + (q[k] - q[2 + k]) * 2 / 3 for k in (0, 1)]
            out += a + b + q[2:]
            at = q[2:]
        elif op == "Z":
            if math.dist(at, start) > 0.01:
                out += at + start + start
            op = None
        else:
            raise ValueError(op)
    return out


def move(d, turn=0, about=(0, 0), by=(0, 0), size=1):
    c, s = math.cos(math.radians(turn)) * size, math.sin(math.radians(turn)) * size
    out = []
    for x, y in zip(d[::2], d[1::2]):
        x, y = x - about[0], y - about[1]
        out += [about[0] + x * c - y * s + by[0], about[1] + x * s + y * c + by[1]]
    return out


def reduit(k, about, layers):
    """Les mêmes couches, plus petites autour de `about` : leurs points, leurs traits et leur vie."""
    out = []
    for flags, color, alpha, width, d, *vie in layers:
        if vie:
            x, y, turn, vite, phase, gonfle, spin, dx, dy = vie[0]
            vie = [[*move([x, y], 0, about, (0, 0), k), turn, vite, phase, gonfle, spin, dx * k, dy * k]]
        out.append([flags, color, alpha, width and round(width * k, 2), move(d, 0, about, (0, 0), k), *vie])
    return out


def oval(x, y, rx, ry=None, turn=0):
    ry = ry or rx
    a, b = rx * K, ry * K
    d = [x, y - ry, x + a, y - ry, x + rx, y - b, x + rx, y,
         x + rx, y + b, x + a, y + ry, x, y + ry,
         x - a, y + ry, x - rx, y + b, x - rx, y,
         x - rx, y - b, x - a, y - ry, x, y - ry]
    return move(d, turn, (x, y))


def box(x, y, w, h, r, turn=0):
    q = r * (1 - K)
    X, Y = x + w, y + h
    d = path(f"M {x+r} {y} L {X-r} {y} C {X-q} {y} {X} {y+q} {X} {y+r} L {X} {Y-r} C {X} {Y-q} {X-q} {Y} {X-r} {Y} "
             f"L {x+r} {Y} C {x+q} {Y} {x} {Y-q} {x} {Y-r} L {x} {y+r} C {x} {y+q} {x+q} {y} {x+r} {y} Z")
    return move(d, turn, (x + w / 2, y + h / 2))


def star(x, y, r, inner=0.5, turn=0, points=5):
    """Une étoile aux pointes adoucies."""
    p = []
    for i in range(points * 2):
        a = math.radians(turn - 90 + i * 180 / points)
        q = r if i % 2 == 0 else r * inner
        p.append((x + math.cos(a) * q, y + math.sin(a) * q))
    mix = lambda a, b, k: (a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k)
    text = ""
    for i in range(0, len(p), 2):
        before, tip, after = p[i - 1], p[i], p[i + 1]
        a, b = mix(tip, before, 0.22), mix(tip, after, 0.22)
        text += f"{'M' if not text else 'L'} {a[0]} {a[1]} Q {tip[0]} {tip[1]} {b[0]} {b[1]} L {after[0]} {after[1]} "
    return path(text + "Z")


def demi(x, y, rx, ry, turn=0):
    """La moitié d'un ovale, de gauche à droite : le haut, ou le bas si `ry` est négatif."""
    a, b = rx * K, ry * K
    return move([x - rx, y, x - rx, y - b, x - a, y - ry, x, y - ry, x + a, y - ry, x + rx, y - b, x + rx, y], turn, (x, y))


def heart(x, y, r, turn=0):
    d = path("M 0 0.92 C -0.35 0.62 -1.05 0.2 -1.02 -0.34 C -1 -0.82 -0.36 -1.02 0 -0.5 "
             "C 0.36 -1.02 1 -0.82 1.02 -0.34 C 1.05 0.2 0.35 0.62 0 0.92 Z")
    d = [v * r for v in d]
    return move(d, turn, (0, 0), (x, y))


def flower(x, y, r, color, heart_color=GOLD, turn=0, flags=""):
    petals = [oval(x + math.cos(a) * r * 0.6, y + math.sin(a) * r * 0.6, r * 0.46)
              for a in (math.radians(turn + i * 72) for i in range(5))]
    return [[flags, color, 1, 0, p] for p in petals] + [[flags, heart_color, 1, 0, oval(x, y, r * 0.34)]]


def fill(color, d, flags="", alpha=1):
    return [flags, color, alpha, 0, d if isinstance(d, list) else path(d)]


def line(color, width, d, flags=""):
    return [flags, color, 1, width, d if isinstance(d, list) else path(d)]


def vit(about, *layers, tourne=0, vite=1.8, phase=0, gonfle=0, spin=0, dx=0, dy=0):
    """Donne une vie à des couches : autour de `about`, elles se balancent de `tourne`
    degrés, gonflent, glissent, à la vitesse `vite` ; `spin` les fait tourner sans fin."""
    vie = [*about, round(math.radians(tourne), 4), vite, round(phase, 2), gonfle, spin, dx, dy]
    return [[*layer[:5], vie, *layer[6:]] for layer in layers]


def souple(points, ferme=False):
    """Une courbe douce qui passe par tous ces points."""
    n = len(points)
    at = (lambda i: points[i % n]) if ferme else (lambda i: points[min(max(i, 0), n - 1)])
    out = [*points[0]]
    for i in range(n if ferme else n - 1):
        a, b, c, d = at(i - 1), at(i), at(i + 1), at(i + 2)
        out += [b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6, c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6, *c]
    return out


def tournant(cx, cy, r, a, b, n=9, ry=None):
    """Des points sur un arc, de l'angle `a` à l'angle `b`."""
    return [(cx + math.cos(t) * r, cy + math.sin(t) * (ry or r)) for t in (math.radians(a + (b - a) * i / (n - 1)) for i in range(n))]


def trace(points, ferme=True):
    """Une ligne brisée, fermée ou non."""
    return path("M " + " L ".join(f"{x} {y}" for x, y in points) + (" Z" if ferme else ""))


def vivre(layers, change):
    """Ajoute un mouvement à des couches, qui gardent celui qu'elles ont."""
    out = []
    for layer in layers:
        vie, reste = (list(layer[5]) if len(layer) > 5 and layer[5] else [200, 246, 0, 0, 0, 0, 0, 0, 0]), layer[6:]
        vie += [0] * (20 - len(vie))
        change(vie)
        out.append([*layer[:5], vie if any(vie[17:]) else vie[:17], *reste])
    return out


def onde(*layers, x=0, y=0, kx=0.0, ky=0.0, vite=3.0, ancre=(200, 246), loin=0):
    """Une houle parcourt ces couches : chaque point glisse de (x, y) au plus, à son heure selon sa
    place (`kx`, `ky`). Elle est nulle à l'`ancre` et entière à `loin` d'elle ; `loin` négatif ne
    compte que la hauteur ; zéro, tout bouge autant."""
    def change(vie):
        vie[9:17] = [x, y, kx, ky, vite, *ancre, loin]
    return vivre(layers, change)


def bat(axe, *layers, force=0.6, vite=6.0, phase=0.0):
    """Ces couches se referment vers la verticale `axe`, et se rouvrent. Une force de 2 les retourne."""
    def change(vie):
        # Elles gardent leur vie si elle tourne autour du même axe.
        if not any(vie[2:9]):
            vie[0] = axe
        vie[17:] = [force, vite, round(phase, 2)]
    return vivre(layers, change)


# --- Les couches vives : leurs formes se calculent à chaque image (`vivid` dans `skin.js`,
# `vivid.rs`, `Vivid.kt`). Leur dessin dit où : l'endroit qu'un feu occupe, le chemin d'une lueur.

def grains(encres, n, duree, chemin, taille, ecart=(0, 0, 0.5), pointe=0, elan=1, voix=(0, 0), souffle=(0, 0), vague=0, forme=0, une=False, fond=False):
    """`n` grains qui naissent, suivent `chemin` (une courbe : départ, milieu, arrivée) et meurent
    en `duree` secondes, sans fin. `encres` : [couleur, part de la taille, âge où elle s'éteint,
    opacité], peintes l'une après l'autre sur tous les grains ; `une` : chaque grain a la sienne.
    `taille` : à la naissance, au plus gros, l'âge où il l'est, à la mort. `ecart` : de combien ils
    s'éparpillent, au départ et à l'arrivée, et la part qui va en hauteur ; une encre
    plus petite reste plus près du milieu. `pointe` : il s'étire devant lui, ou derrière si elle
    est négative. `elan` : au-dessus de 1, il accélère. `voix` : ce qu'elle ajoute au chemin et à la
    taille. `souffle` : des bouffées, leur force et leur vitesse. `vague` : il ondule. `forme` : 0, une goutte ;
    1, un éclat. `fond` : il s'efface en mourant."""
    a, b, c = chemin
    return ["grains", [list(e) for e in encres], [n, duree, *a, *b, *c, *taille, *ecart, pointe, elan, *voix, *souffle, vague, forme, int(une), int(fond)]]


def vive(d, sorte, encres, nombres, flags="l", alpha=1, dedans=False):
    return [flags, WHITE, alpha, 0, d if isinstance(d, list) else path(d), None, None, [sorte, [list(e) for e in encres], [round(v, 4) for v in nombres], *([1] if dedans else [])]]


FEU = (("#a81c0a", 1.25, 1, 1), ("#ff4d12", 1, 1, 1), ("#ff9420", 0.72, 0.9, 1), ("#ffd23f", 0.47, 0.74, 1), ("#fff7cf", 0.26, 0.55, 1))


def pluie(d, encres, n, duree, chemin, taille, flags="l", alpha=1, dedans=False, **reste):
    """Des grains (voir `grains`) à plat, dans le repère de la flamme. `dedans` : coupés au bord de `d`, qui
    doit être sans creux. `chemin` : départ, milieu, arrivée."""
    _, encres, nombres = grains(encres, n, duree, tuple((*p, 0) for p in chemin), taille, **reste)
    return vive(d, "grains", encres, nombres, flags, alpha, dedans)


def brasier(x, y, large, haut, taille=12, n=16, duree=0.8, flags="l", encres=FEU, penche=0, d=None, dedans=False, vague=4):
    """Un feu qui brûle pour de bon : posé en (x, y), demi-largeur `large`, hauteur `haut`."""
    return pluie(d or box(x - large, y - haut, 2 * large, haut, 2), encres, n, duree, ((x, y), (x, y - haut * 0.5), (x + penche, y - haut)), (taille * 0.45, taille, 0.35, taille * 0.1), flags, dedans=dedans, ecart=(large, large * 0.35, 0.12), pointe=1.5, elan=0.9, voix=(0.12, 0.25), souffle=(0.25, 8), vague=vague)


def braises(x, y, large, haut, n=7, r=3, duree=1.7, flags="l", couleurs=("#ffd23f", "#ff9420", "#ff6a1c"), penche=0, vague=9):
    """Des braises, ou des poussières, qui montent et s'éteignent. `haut` négatif : elles tombent."""
    return pluie(box(x - large, min(y, y - haut), 2 * large, abs(haut), 2), [(c, 1, 1, 1) for c in couleurs], n, duree, ((x, y), (x, y - haut * 0.5), (x + penche, y - haut)), (r * 0.3, r, 0.3, r * 0.3), flags, ecart=(large, large * 1.1, 0.2), pointe=0.5, voix=(0.2, 0.3), vague=vague, une=True)


def poussiere(x, y, large, haut, n=6, r=8, duree=2.4, flags="l", couleurs=(WHITE, "#ffe9a8"), monte=10):
    """Des étoiles qui naissent çà et là, brillent et s'éteignent."""
    return pluie(box(x - large, y - haut, 2 * large, 2 * haut, 2), [(c, 1, 1, 1) for c in couleurs], n, duree, ((x, y), (x, y - monte * 0.5), (x, y - monte)), (r * 0.1, r, 0.5, r * 0.1), flags, ecart=(large, large, haut / large), voix=(0.05, 0.3), forme=1, une=True)


def lueur(d, couleur, large=7, duree=3.0, long=0.25, flags="l", coeur=WHITE, retard=0.0, part=1.0, alpha=1):
    """Une lueur qui court le long de `d` en `duree` secondes ; `part` : la part du temps où elle court."""
    return vive(d, "filet", [(couleur, 1, 0.55), (couleur, 0.62, 1), (coeur, 0.3, 1)], [duree * 1.0, long, large, retard, part], flags, alpha)


def reflet(d, couleur=WHITE, large=16, duree=4.0, part=0.35, angle=20, flags="l", retard=0.0, alpha=0.6, bandes=None):
    """Un reflet qui traverse `d`. `bandes` : d'autres encres (couleur, opacité, décalage, largeur)."""
    return vive(d, "reflet", bandes or [(couleur, alpha, 0, large), (couleur, alpha * 0.75, large * 0.95, large * 0.28)], [duree, part, math.radians(angle), retard], flags)


def foudre(x0, y0, x1, y1, duree=2.0, part=0.3, ecarts=12, coudes=6, large=5, retard=0.0, flags="l", couleur="#ffd84a", coeur="#fffbe0"):
    """Un éclair, qui change de chemin tant qu'il dure."""
    return vive(f"M {x0} {y0} L {x1} {y1}", "eclair", [(couleur, 0.35, large * 2.4), (couleur, 1, large), (coeur, 1, large * 0.42)], [duree, part, ecarts, coudes, retard], flags)


def eclat(x, y, r, flags="", color=WHITE):
    """Un éclat, une fois de temps en temps."""
    return fill(color, star(x, y, r, 0.24, points=4), "le" + flags)


def miroir(d, x=200):
    """La même forme, retournée autour de la verticale `x`."""
    d = d if isinstance(d, list) else path(d)
    return [v if i % 2 else 2 * x - v for i, v in enumerate(d)]


def bulle(x, y, r, flags="", color="#8fe3ff"):
    """Une bulle qui monte. Ses couches partent de points de même phase : elles restent ensemble."""
    a = r * 0.34
    return [fill(color, oval(x, y, r), "lr" + flags, 0.45), line("#e6f8ff", 2, oval(x, y, r), "lro" + flags), fill(WHITE, oval(x - a, y - r + a * 1.93 + r * 0.26, r * 0.26), "lr" + flags)]


# Les ailes d'un papillon, une fraise, un éclair, un œuf, un bras de spirale : une forme
# pour chaque verre. Puis un masque de plongée, un masque de nuit et une paire de plumes.
AILE_HAUT = path("M 138 250 C 142 212 170 186 200 196 C 204 224 184 250 138 254 Z")
AILE_BAS = path("M 138 248 C 162 248 188 262 184 286 C 168 306 142 290 138 256 Z")
FRAISE = "M 138 308 C 102 294 76 254 86 222 C 94 200 120 202 138 210 C 156 202 182 200 190 222 C 200 254 174 294 138 308 Z"
ECLAIR = "M 124 196 L 172 196 L 152 232 L 184 232 L 118 304 L 132 260 L 92 260 Z"
OEUF = "M 90 232 C 84 204 108 190 130 198 C 148 186 178 192 184 214 C 200 228 196 256 184 268 C 182 292 156 302 138 292 C 114 304 88 290 90 268 C 78 258 80 242 90 232 Z"
BRAS = path("M 0 0 C 10 -14 30 -14 40 -2 C 46 6 46 16 42 24 C 36 8 18 -2 0 0 Z")
MATRICE = "M 78 214 C 82 202 180 202 194 214 C 198 244 182 286 140 290 C 100 290 78 250 78 214 Z"
MASQUE = path("M 104 198 C 150 188 250 188 296 198 C 322 204 330 222 328 246 C 326 280 310 298 282 298 C 254 298 236 274 200 274 C 164 274 146 298 118 298 C 90 298 74 280 72 246 C 70 222 78 204 104 198 Z")
NUITEE = "M 100 202 C 150 190 250 190 300 202 C 326 208 332 226 330 248 C 326 280 306 292 278 290 C 246 288 228 270 200 270 C 172 270 154 288 122 290 C 94 292 74 280 70 248 C 68 226 74 208 100 202 Z"
PLUMES = "M 92 236 C 62 238 36 222 26 196 C 34 200 40 200 44 199 C 32 186 28 170 32 154 C 54 162 88 186 100 216 Z"
DISCO = ("#e8ecf6", "#ff9ae0", "#9fe8ff", "#c3cad9", "#ffe58a", "#b79bff", "#f7f9ff")


# --- Lunettes : le verre de gauche, son jumeau, puis le pont ----------------------------------

def bridge(color, width=9, y=236):
    return line(color, width, f"M 184 {y} Q 200 {y-12} 216 {y}")


def arm(color, width=9, y=232):
    return line(color, width, f"M 90 {y} L 63 {y-8}", "m")


def lisse(d, n=3):
    """Les mêmes courbes, coupées en `n` : un grand arrondi reste rond une fois tracé."""
    d = path(d) if isinstance(d, str) else d
    out = list(d[:2])
    for i in range(2, len(d), 6):
        a, (b, c, e) = tuple(out[-2:]), zip(d[i:i + 6:2], d[i + 1:i + 6:2])
        for k in range(n, 0, -1):
            m = lambda u, v: (u[0] + (v[0] - u[0]) / k, u[1] + (v[1] - u[1]) / k)
            ab, bc, ce = m(a, b), m(b, c), m(c, e)
            abc, bce = m(ab, bc), m(bc, ce)
            a = m(abc, bce)
            out += [*ab, *abc, *a]
            b, c = bce, ce
    return out


def couture(d, color, n, flags="", width=2.6):
    """Une piqûre : `n` points réguliers le long de la courbe."""
    d = lisse(d, 12)
    p = list(zip(d[0::6], d[1::6]))
    long = [0]
    for a, b in zip(p, p[1:]):
        long.append(long[-1] + math.dist(a, b))

    def ici(v):
        i = next(i for i in range(1, len(long)) if long[i] >= v - 1e-6)
        k = (v - long[i - 1]) / (long[i] - long[i - 1])
        return tuple(p[i - 1][q] + (p[i][q] - p[i - 1][q]) * k for q in (0, 1))
    pas = long[-1] / (n - 0.4)
    points = [(ici(i * pas), ici(i * pas + pas * 0.6)) for i in range(n)]
    return [line(color, width, f"M {a[0]:.1f} {a[1]:.1f} L {b[0]:.1f} {b[1]:.1f}", flags) for a, b in points]


def verres(forme, sombre, couleur, clair, metal=False):
    """Une monture à verres transparents : `forme` est le verre de gauche."""
    w = 8 if metal else 13
    y = 238 if metal else 230
    # Les branches et le pont s'arrêtent sur la monture, pas dans le verre.
    bord, nez = min(forme[0::2]) + (1 if forme is RECTANGLE else 3), max(forme[0::2]) - (0 if forme is RECTANGLE else 2)
    pont = [line(sombre, w, f"M {nez} {y} Q 200 {y - 12} {400 - nez} {y}"), line(clair, w * 0.36, f"M {nez + 1} {y - 2} Q 200 {y - 13} {399 - nez} {y - 2}")]
    if metal:
        # Une barre fine au-dessus du pont, et les plaquettes du nez.
        pont += [line(couleur, 5, "M 178 214 Q 200 208 222 214"), fill("#fff6ea", oval(190, 256, 4, 8, 14), "m", 0.85)]
    return [
        fill("#eaf6ff", forme, "mv", 0.2), line(sombre, w, f"M {bord} {y} L 60 {y - 9}", "m"), line(clair, w * 0.34, f"M {bord - 3} {y - 2.5} L 63 {y - 10}", "m"), *pont,
        line(sombre, w, lisse(forme), "mvo"), line(couleur, w * 0.66, move(lisse(forme), 0, (0, 0), (-0.6, -0.8)), "mvo"),
        line(clair, w * 0.24, [v - (1.6 if metal else 2.6) for v in forme[:len(forme) // 2 // 6 * 6 + 2]], "mv"),
        *vit((138, 246), fill(WHITE, "M 112 222 L 128 218 L 106 262 C 103 248 104 232 112 222 Z", "v", 0.6), fill(WHITE, "M 236 222 L 252 218 L 230 262 C 227 248 228 232 236 222 Z", "", 0.6), fill(WHITE, "M 137 217 L 143 216 L 121 264 L 116 262 Z", "v", 0.45), fill(WHITE, "M 261 217 L 267 216 L 245 264 L 240 262 Z", "", 0.45), dx=6, vite=1.1),
        eclat(174, 214, 21, "v"), eclat(298, 214, 21),
    ]


# Les montures à verres transparents : foncé, couleur, reflet, et le métal.
MONTURES = {"marron": ("#4a2614", "#7d4524", "#c98a56", False), "beige": ("#b08d62", "#e6cda4", "#fff4dc", False), "noir": ("#101116", "#24262f", "#6c7183", False),
            "argenté": ("#7e8799", "#c9d0de", "#ffffff", True), "doré": ("#a8690f", "#ffc94a", "#fff0b8", True)}
ROND, RECTANGLE = oval(138, 246, 51), box(83, 208, 107, 76, 17)


def ruban(forme, t0, t1, a, b, n=9, vague=0.0, phase=0.0, rond=True, biais=0.0):
    """Un morceau de monture : il suit le bord du verre de `t0` à `t1` (le tour vaut 1),
    entre les écarts `a` et `b` à ce bord ; `vague` le rend irrégulier,
    `biais` le penche."""
    d = lisse(forme, 6)
    p = list(zip(d[0::6], d[1::6]))
    long = [0]
    for u, v in zip(p, p[1:]):
        long.append(long[-1] + math.dist(u, v))

    def ici(t):
        t = t % 1 * long[-1]
        i = next(i for i in range(1, len(long)) if long[i] >= t)
        k = (t - long[i - 1]) / ((long[i] - long[i - 1]) or 1)
        (x, y), (z, w) = p[i - 1], p[i]
        far = math.dist(p[i - 1], p[i]) or 1
        return x + (z - x) * k, y + (w - y) * k, (w - y) / far, (x - z) / far
    dehors, dedans = [], []
    for i in range(n + 1):
        k = i / n
        x, y, nx, ny = ici(t0 + (t1 - t0) * k)
        plein = min(1, math.sin(k * math.pi) * 1.7) if rond else 1
        q = (a + b) / 2
        e = (b - a) / 2 * plein * (1 - vague * (0.5 + 0.5 * math.sin(k * 9 + phase)))
        e2 = (b - a) / 2 * plein * (1 - vague * (0.5 + 0.5 * math.cos(k * 8 + phase * 1.7)))
        dehors.append((x + nx * (q + e), y + ny * (q + e)))
        x, y, nx, ny = ici(t0 + (t1 - t0) * k + biais)
        dedans.append((x + nx * (q - e2), y + ny * (q - e2)))
    return "M " + " L ".join(f"{x:.1f} {y:.1f}" for x, y in dehors + dedans[::-1]) + " Z"


def monture(forme, fond, sombre, clair, *motif, brille=False):
    """Des verres transparents dans une monture à texture. `motif` : des couches (couleur,
    début, fin, écart, écart, options de `ruban`, drapeaux) posées sur son pourtour."""
    w, y = 14, 230
    bord, nez = min(forme[0::2]) + (1 if forme is RECTANGLE else 3), max(forme[0::2]) - (0 if forme is RECTANGLE else 2)
    branche = lambda k: f"M {bord} {y} L {bord + (60 - bord) * k:.1f} {y - 9 * k:.1f}"
    return [
        fill("#eaf6ff", forme, "mv", 0.2), line(sombre, w, branche(1), "m"), line(fond, w * 0.62, branche(1), "m"), line(motif[0][0], w * 0.5, f"M {bord - 9} {y - 3.4} L {bord - 15} {y - 5.4}", "m"),
        line(sombre, w, f"M {nez} {y} Q 200 {y - 12} {400 - nez} {y}"), line(fond, w * 0.62, f"M {nez + 1} {y} Q 200 {y - 12} {399 - nez} {y}"), line(clair, 2.6, f"M {nez + 2} {y - 3} Q 200 {y - 14} {398 - nez} {y - 3}"),
        line(sombre, w, lisse(forme), "mvo"), line(fond, w - 4, lisse(forme), "mvo"),
        *[fill(c, ruban(forme, t0, t1, a, b, **o), "mv" + f) for c, t0, t1, a, b, o, f in motif],
        *([] if brille else [fill(clair, ruban(forme, t, t + 0.17, 1.2, 3.6), "mv", 0.75) for t in (0.52, 0.72)]),
        *vit((138, 246), fill(WHITE, "M 112 222 L 128 218 L 106 262 C 103 248 104 232 112 222 Z", "v", 0.6), fill(WHITE, "M 236 222 L 252 218 L 230 262 C 227 248 228 232 236 222 Z", "", 0.6), fill(WHITE, "M 137 217 L 143 216 L 121 264 L 116 262 Z", "v", 0.45), fill(WHITE, "M 261 217 L 267 216 L 245 264 L 240 262 Z", "", 0.45), dx=6, vite=1.1),
        eclat(178, 208, 25 if brille else 20, "v"), eclat(302, 208, 25 if brille else 20), *([eclat(98, 284, 18, "v"), eclat(222, 284, 18)] if brille else []),
    ]


def poli(nuit, ombre_, jour, blanc):
    """Un métal poli : du sombre au blanc, les reflets se suivent en biais, les blancs scintillent."""
    droit = dict(rond=False, biais=0.022)
    out = []
    for t, k in ((0.03, 1), (0.2, 0.7), (0.36, 1.1), (0.55, 0.8), (0.7, 1.1), (0.88, 0.8)):
        out += [(ombre_, t - 0.03 * k, t + 0.035 * k, -5, 5, dict(droit, n=4), ""), (nuit, t - 0.012 * k, t + 0.014 * k, -5, 5, dict(droit, n=3), "")]
        out += [(jour, t + 0.055 * k, t + 0.115 * k, -5, 5, dict(droit, n=5), ""), (blanc, t + 0.068 * k, t + 0.1 * k, -5, 5, dict(droit, n=4), "c" if k < 1 else "")]
    return out


def taches(n, couleurs, large=0.055, vague=0.55):
    """Des taches irrégulières tout autour, chacune avec son cœur plus clair."""
    out = []
    for i in range(n):
        t, l = (i + 0.35 * math.sin(i * 2.7)) / n, large * (1 + 0.35 * math.sin(i * 1.9))
        for k, c in enumerate(couleurs):
            z = 1 - 0.42 * k
            out.append((c, t - l * z, t + l * z, -5.2 * z + 1.4 * math.sin(i * 2.1), 5.2 * z + 1.4 * math.sin(i * 2.1), dict(vague=vague, phase=i * 1.3, n=max(4, round(large * 130))), ""))
    # Rien ne sort de la monture.
    return [(c, a, b, max(-5, u), min(5, v), o, f) for c, a, b, u, v, o, f in out]


TEXTURES = {
    "argent brillant": ("#c6ceda", "#5c6475", WHITE, *poli("#6f7a90", "#9aa4b8", "#e6ebf4", WHITE)),
    "or brillant": ("#ffc53a", "#8f5608", "#fff6cf", *poli("#b8720c", "#e09a1c", "#ffe187", "#fffbe6")),
    "or rose": ("#f2a48e", "#9a4a44", "#fff0ea", *poli("#b9625a", "#d98274", "#ffcdbd", "#fff4ef")),
    "écaille de tortue": ("#5a2a12", "#2e1409", "#ffdca0", *taches(11, ("#b5651f", "#eda54a"))),
    "en bois": ("#b87a42", "#6b3f1d", "#ffe0b0", *[("#8a5428", t, t + l, a, a + 1.5, {}, "") for t, l, a in ((0, 0.2, -3), (0.1, 0.16, 1.6), (0.24, 0.2, -1), (0.33, 0.15, 3), (0.46, 0.18, -3.6), (0.52, 0.2, 0.6), (0.68, 0.17, -2), (0.74, 0.19, 2.6), (0.88, 0.14, -0.4))], *[("#7a4620", t, t + 0.03, -2.2, 2.2, {}, "") for t in (0.21, 0.63, 0.93)]),
    "en marbre": ("#f4f5f8", "#a3a9b8", WHITE, *[(c, t, t + l, a, b, dict(vague=0.5, phase=t * 20), "") for c, t, l, a, b in (("#b4bac9", 0.02, 0.1, -5, 1), ("#6d7588", 0.05, 0.07, -3, -1), ("#b4bac9", 0.2, 0.09, -1, 5), ("#6d7588", 0.24, 0.08, 1, 3), ("#b4bac9", 0.4, 0.12, -4, 3), ("#6d7588", 0.43, 0.09, -1, 0.8), ("#b4bac9", 0.6, 0.08, -5, 0), ("#d9a03a", 0.66, 0.1, 0, 1.8), ("#b4bac9", 0.8, 0.1, -2, 5), ("#6d7588", 0.84, 0.08, 0, 1.8), ("#d9a03a", 0.31, 0.07, -3, -1.4))]),
    "léopard": ("#eab25c", "#7a4a18", "#fff0c4", *taches(15, ("#3a2010", "#b5702a"), 0.021, 0.3)),
    "en nacre": ("#f7eef6", "#b9a9c9", WHITE, *[(c, i / 10, i / 10 + 0.11, -4.8, 4.8, {}, "c" if i % 3 == 1 else "") for i, c in enumerate(("#ffd0e6", "#d9ccff", "#c4ecff", "#d0ffe6", "#fff0c4") * 2)]),
}


SUN = "M 82 214 C 82 208 86 206 92 206 L 178 208 C 188 208 192 212 191 220 C 189 266 172 292 138 292 C 102 292 84 262 82 214 Z"
PILOT = "M 88 218 C 96 206 172 204 186 216 C 194 240 182 296 142 296 C 104 296 80 254 88 218 Z"
SQUARE = box(86, 202, 102, 86, 20)

def cristal():
    """Deux pierres taillées à facettes : chacune prend la lumière à son tour."""
    bords = [(104, 192), (172, 192), (200, 230), (184, 264), (140, 312), (94, 264), (76, 230)]
    table = [(118, 210), (158, 210), (174, 234), (162, 252), (139, 272), (115, 252), (102, 234)]
    face = lambda c, *p, f="mvl", a=1: fill(c, "M " + " L ".join(f"{x} {y}" for x, y in p) + " Z", f, a)
    gros = [(138 + (x - 138) * 1.1, 248 + (y - 248) * 1.1) for x, y in bords]
    tons = ("#d6f6ff", "#9fe4ff", "#58b4f0", "#3f8fe0", "#58b4f0", "#7fd0ff", "#bfeeff")
    feux = ("#ffc4f0", "#fff0b0", "#b8ffd9", "#d9c4ff")
    out = [arm("#1d5a9a", 10, 232), line("#9fe4ff", 4, "M 90 237 L 63 229", "mfl"), bridge("#1d5a9a", 13, 234), line("#bfeeff", 5, "M 186 232 Q 200 225 214 232", "l"), face("#1d5a9a", *gros, f="mv")]
    for i in range(7):
        a, b, c, d = bords[i], bords[(i + 1) % 7], table[(i + 1) % 7], table[i]
        m = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
        out += [face(tons[i], a, m, d), face(tons[(i + 3) % 7], m, c, d), face(tons[(i + 1) % 7], m, b, c)]
        # Un éclat de couleur, qui va et vient d'une facette à l'autre.
        out += [face(WHITE if i % 2 else feux[i // 2], m, c, d, f="mvlc", a=0.75)]
    out += [face("#8fdcff", *table), *[face(c, (138, 238), table[i], table[(i + 1) % 7], a=0.8) for i, c in enumerate(("#e6fbff", "#bfeeff", "#6cc4f5", "#4a9fe8", "#6cc4f5", "#a8e6ff", "#f4feff"))]]
    out += [face(c, (138, 238), table[i], table[(i + 1) % 7], f="mvlc", a=0.55) for i, c in ((1, "#ffd6f4"), (3, "#d9ffe8"), (5, WHITE))]
    contour = "M " + " L ".join(f"{x} {y}" for x, y in bords) + " Z"
    return [*out, line("#f2fdff", 2.4, contour, "mvlo"),
            reflet(contour, duree=3.4, part=0.42, angle=22, flags="mvl", bandes=[("#ff9ae0", 0.45, -13, 8), ("#fff0a0", 0.45, -5, 8), (WHITE, 0.8, 6, 14), ("#9fffd9", 0.45, 17, 8), ("#9fc4ff", 0.45, 25, 8)]),
            *[eclat(x, y, r, "mv" if x < 200 else "") for x, y, r in ((96, 204, 26), (150, 300, 20), (182, 244, 18))], poussiere(138, 214, 74, 40, 5, 12, 2.2, "ml", (WHITE, "#d6f6ff"), 14)]


LUNETTES = [
    ("Rondes", [
        fill(WHITE, oval(138, 246, 50), "mv", 0.2),
        line(GOLD, 9, oval(138, 246, 50), "mvo"),
        bridge(GOLD), arm(GOLD),
        *vit((138, 246), fill(WHITE, "M 108 236 C 112 220 124 210 140 208 C 126 218 118 228 116 242 Z", "v", 0.7), fill(WHITE, "M 232 236 C 236 220 248 210 264 208 C 250 218 242 228 240 242 Z", "", 0.7), dx=5, vite=1.1),
        eclat(172, 212, 22, "v"), eclat(298, 214, 22),
    ]),
    ("Noires", [
        arm(INK, 13, 222), line(INK, 13, "M 184 218 Q 200 212 216 218"),
        fill(INK, SUN, "mv"),
        *vit((138, 246),
        fill(WHITE, "M 104 218 L 130 218 L 108 262 C 100 250 97 236 97 224 Z", "v", 0.26),
        fill(WHITE, "M 142 218 L 154 218 L 126 280 C 122 278 118 275 115 272 Z", "v", 0.16),
        fill(WHITE, "M 226 218 L 252 218 L 230 262 C 222 250 219 236 219 224 Z", "", 0.26),
        fill(WHITE, "M 264 218 L 276 218 L 248 280 C 244 278 240 275 237 272 Z", "", 0.16), dx=7, vite=0.9),
        eclat(178, 216, 24, "v"), eclat(224, 216, 20),
    ]),
    ("Aviateur", [
        arm(GOLD, 7, 226), line(GOLD, 7, "M 180 222 L 220 222"), line(GOLD, 7, "M 184 238 Q 200 230 216 238"),
        fill("#1f4a4a", PILOT, "mv"),
        fill("#5fa79b", "M 92 224 C 100 212 170 211 183 221 C 186 232 185 243 181 254 C 150 240 116 240 92 250 C 89 240 89 232 92 224 Z", "mv", 0.75),
        line(GOLD, 7, PILOT, "mvo"),
        *vit((138, 246), fill(WHITE, "M 112 214 L 128 212 L 104 258 C 100 252 97 246 95 240 Z", "v", 0.5), fill(WHITE, "M 236 214 L 252 212 L 228 258 C 224 252 221 246 219 240 Z", "", 0.5), dx=8, vite=0.9),
        eclat(178, 220, 24, "v"), eclat(302, 220, 20),
    ]),
    ("Carrées", [
        fill(WHITE, SQUARE, "mv", 0.2),
        line(INK, 14, SQUARE, "mvo"),
        line(INK, 14, "M 190 232 L 210 232"), arm(INK, 14, 222),
        fill(CREAM, box(190, 220, 20, 26, 4)),
        line("#cfc8b8", 3, "M 194 229 L 206 227"), line("#cfc8b8", 3, "M 194 239 L 206 237"),
        *vit((138, 246), fill(WHITE, "M 104 214 L 124 214 L 104 246 Z", "v", 0.6), fill(WHITE, "M 228 214 L 248 214 L 228 246 Z", "", 0.6), dx=6, vite=1),
        eclat(180, 210, 20, "v"), eclat(304, 210, 20),
    ]),
    ("Cœurs", [
        arm("#b3203f", 9, 224), bridge("#b3203f", 10, 232),
        *vit((138, 246), fill("#b3203f", heart(138, 246, 62), "mv"),
             fill("#ff4f73", heart(138, 245, 51), "mv"), fill(WHITE, oval(112, 224, 13, 8, -35), "mv", 0.6), gonfle=0.05, vite=5),
        eclat(176, 216, 20, "v"), eclat(300, 216, 20),
    ]),
    ("Étoiles", [
        arm("#c4801a", 9, 224), bridge("#c4801a", 10, 234),
        *vit((138, 250), fill("#c4801a", star(138, 250, 68, 0.56), "mv"), fill("#ffd34f", star(138, 250, 55, 0.56), "mv"), tourne=8, vite=2.2),
        fill(WHITE, oval(124, 232, 11, 7, -35), "v", 0.7),
        fill(WHITE, oval(248, 232, 11, 7, -35), "", 0.7),
        eclat(170, 226, 22, "v"), eclat(296, 226, 22),
    ]),
    ("Pixel", [
        fill("#101114", "M 60 212 L 340 212 L 340 230 L 326 230 L 326 248 L 312 248 L 312 266 L 298 266 L 298 280 L 240 280 L 240 266 "
             "L 226 266 L 226 248 L 212 248 L 212 230 L 188 230 L 188 248 L 174 248 L 174 266 L 160 266 L 160 280 L 102 280 L 102 266 "
             "L 88 266 L 88 248 L 74 248 L 74 230 L 60 230 Z"),
        *vit((200, 246), *[fill(WHITE, f"M {x} {y} L {x+14} {y} L {x+14} {y+14} L {x} {y+14} Z")
          for a in (102, 240) for x, y in ((a, 230), (a + 14, 244), (a + 28, 230), (a + 28, 258))], dx=9, vite=1.3),
        eclat(170, 222, 22), eclat(310, 222, 20),
    ]),
    ("3D", [
        arm(CREAM, 14, 222),
        fill(CREAM, "M 78 200 L 322 200 C 330 200 334 204 333 212 L 326 280 C 325 288 320 292 312 292 L 236 292 C 224 292 214 268 200 268 "
             "C 186 268 176 292 164 292 L 88 292 C 80 292 75 288 74 280 L 67 212 C 66 204 70 200 78 200 Z"),
        fill("#e8374a", box(92, 214, 88, 62, 10)),
        fill("#23a6d8", box(220, 214, 88, 62, 10)),
        *vit((138, 246), fill(WHITE, "M 104 220 L 124 220 L 104 254 Z", "", 0.35),
        fill(WHITE, "M 232 220 L 252 220 L 232 254 Z", "", 0.35), dx=9, vite=1),
        eclat(172, 220, 20), eclat(300, 220, 20),
    ]),
    ("Ski", [
        fill(INK, "M 58 224 C 62 214 70 210 78 210 L 78 272 C 68 272 60 264 57 254 Z", "m"),
        fill(CREAM, "M 104 190 C 150 180 250 180 296 190 C 324 196 334 216 332 244 C 330 280 312 300 280 300 C 248 300 226 282 200 282 "
             "C 174 282 152 300 120 300 C 88 300 70 280 68 244 C 66 216 76 196 104 190 Z"),
        fill("#ff7a34", "M 108 202 C 152 193 248 193 292 202 C 314 207 322 222 320 244 C 318 272 304 288 280 288 C 250 288 228 270 200 270 "
             "C 172 270 150 288 120 288 C 96 288 82 272 80 244 C 78 222 86 207 108 202 Z"),
        fill("#ffb45a", "M 108 202 C 152 193 248 193 292 202 C 306 205 314 212 317 222 C 270 210 130 210 83 222 C 86 212 94 205 108 202 Z"),
        fill("#c93a5a", "M 82 254 C 130 244 270 244 318 254 C 313 276 300 288 280 288 C 250 288 228 270 200 270 C 172 270 150 288 120 288 C 100 288 87 276 82 254 Z", "", 0.6),
        *vit((200, 246), fill(WHITE, "M 116 208 L 148 204 L 108 268 C 98 262 92 252 91 240 Z", "", 0.4),
        fill(WHITE, "M 160 204 L 172 203 L 128 276 L 118 274 Z", "", 0.3), dx=14, vite=0.8),
        eclat(292, 206, 24), eclat(104, 278, 16),
    ]),
    ("Monocle", [
        *vit((99, 288), line("#c4963a", 4, "M 99 288 C 86 304 92 328 110 340"), tourne=7, vite=2),
        fill(WHITE, oval(138, 246, 52), "v", 0.24),
        line(GOLD, 11, oval(138, 246, 52), "vo"),
        fill(WHITE, "M 112 214 L 128 208 L 106 262 C 98 250 98 230 112 214 Z", "v", 0.4),
        fill(GOLD, oval(99, 286, 8)), eclat(172, 208, 24, "v"),
    ]),
    ("Pirate", [
        line(INK, 10, "M 64 264 C 120 214 250 172 320 178"),
        fill(INK, "M 92 212 C 118 196 164 196 186 212 C 194 262 172 296 140 298 C 106 296 84 262 92 212 Z", "v"),
        line("#3a3d47", 5, "M 104 222 C 124 212 156 212 175 222", "v"),
        *vit((139, 252), fill(CREAM, oval(139, 246, 17, 15), "v"), fill(CREAM, box(130, 254, 18, 14, 4), "v"),
             fill(INK, oval(132, 247, 4.5, 5), "v"), fill(INK, oval(146, 247, 4.5, 5), "v"), tourne=9, vite=2.4),
        eclat(174, 214, 16, "v"),
    ]),
    ("Visière", [
        fill("#2b2e38", box(46, 214, 34, 62, 12), "m"),
        fill("#14161f", "M 70 208 C 140 192 260 192 330 208 C 338 212 338 262 328 274 C 290 292 240 288 222 276 C 210 268 190 268 178 276 C 160 288 110 292 72 274 C 62 262 62 212 70 208 Z"),
        fill("#20e0e6", "M 80 222 C 144 208 256 208 320 222 C 324 230 323 246 318 254 C 256 242 144 242 82 254 C 77 246 76 230 80 222 Z", "l"),
        fill("#b9fbff", "M 88 228 C 148 216 252 216 312 228 L 312 234 C 252 222 148 222 88 234 Z", "lc"),
        line("#ff3fa4", 5, "M 88 270 C 120 278 150 276 172 266", "ml"),
    ]),
    ("Flammèches", [
        # La monture brûle : le feu part de derrière elle et monte.
        fill("#3a0d08", oval(138, 246, 54), "mv"), brasier(138, 226, 46, 84, 18, 20, 0.85, "mvl", d="M 92 142 L 184 142 L 184 226 L 92 226 Z"), braises(138, 196, 44, 78, 6, 3.2, 1.5, "mvl"),
        arm("#7a1a0e", 10, 232), bridge("#7a1a0e", 12, 240), line("#ffb02e", 4, "M 186 238 Q 200 229 214 238", "l"),
        fill("#7a1a0e", oval(138, 246, 55), "mv"), fill("#ff9420", oval(138, 246, 51), "mvl"), fill("#ffd76a", oval(138, 246, 47.5), "mvl"), fill("#2a0705", oval(138, 246, 44), "mv"),
        pluie(oval(138, 246, 43.5), FEU, 18, 0.9, ((138, 288), (138, 262), (138, 212)), (7, 18, 0.35, 2), "mvl", dedans=True, ecart=(34, 12, 0.1), pointe=1.3, elan=0.9, voix=(0.1, 0.25), souffle=(0.25, 7), vague=5),
        braises(138, 276, 30, 62, 4, 2.4, 1.3, "mvl", (WHITE, "#ffe9a8"), vague=5),
        lueur(oval(138, 246, 50), "#fff2b0", 6, 2.6, 0.3, "mvlo"), fill(WHITE, "M 104 236 C 107 220 118 210 132 207 C 120 215 113 225 111 239 Z", "mvl", 0.55),
    ]),
    ("Nébuleuse", [
        line("#8a6cff", 9, "M 66 246 L 334 246"), line("#e6dcff", 3, "M 66 244 L 334 244", "l"),
        # Une étoile à huit branches respire autour de chaque verre.
        *vit((138, 246), fill("#1c0f4e", star(138, 246, 78, 0.64, points=8), "mv"), fill("#7a4bff", star(138, 246, 69, 0.66, points=8), "mvl"), fill("#b79bff", star(138, 246, 58, 0.78, points=8), "mvl"), tourne=5, gonfle=0.035, vite=1.5),
        fill("#1c0f4e", oval(138, 246, 46), "mv"), fill("#150a3e", oval(138, 246, 42), "mv"),
        # Au fond, une galaxie qui tourne.
        *vit((138, 246), fill("#4a24b8", "M 138 208 C 164 204 180 228 176 250 C 168 232 152 224 138 226 C 120 228 110 244 114 262 C 98 246 108 212 138 208 Z", "mvl", 0.95), fill("#4a24b8", "M 138 284 C 112 288 96 264 100 242 C 108 260 124 268 138 266 C 156 264 166 248 162 230 C 178 246 168 280 138 284 Z", "mvl", 0.95),
             fill("#ff6ad0", "M 140 214 C 162 212 174 230 171 246 C 162 232 150 228 138 231 C 124 234 117 246 120 258 C 106 244 116 216 140 214 Z", "mvl", 0.85), fill("#4ad8ff", "M 136 278 C 114 280 102 262 105 246 C 114 260 126 264 138 261 C 152 258 159 246 156 234 C 170 248 160 276 136 278 Z", "mvl", 0.85),
             *[fill(c, oval(138 + math.cos(a) * r, 246 + math.sin(a) * r, q), "mvlc") for a, r, q, c in ((0.3, 34, 2.4, WHITE), (1.2, 27, 1.8, "#ffe9a8"), (2.2, 36, 2, WHITE), (3.1, 22, 1.7, "#bfe8ff"), (4, 33, 2.6, WHITE), (4.9, 26, 1.8, "#ffc4f0"), (5.7, 37, 1.8, WHITE))], spin=0.75),
        *vit((138, 246), fill("#e88ae0", oval(138, 246, 13), "mvl"), fill("#fffbe6", oval(138, 246, 7.5), "mvl"), gonfle=0.18, vite=2.6),
        pluie(oval(138, 246, 41), [("#ffffff", 1, 1, 1), ("#ffe9a8", 1, 1, 1), ("#9fe8ff", 1, 1, 1)], 6, 2.2, ((138, 252), (138, 247), (138, 242)), (0.5, 7, 0.5, 0.5), "mvl", ecart=(26, 30, 0.9), forme=1, une=True),
        line("#d9c8ff", 3, oval(138, 246, 43), "mvlo"), lueur(oval(138, 246, 44), "#9fe8ff", 6, 3.4, 0.35, "mvlo"),
        fill(WHITE, "M 106 236 C 109 221 120 212 132 210 C 121 217 115 227 113 239 Z", "mvl", 0.4),
        poussiere(138, 212, 76, 52, 6, 12, 2.6, "ml"),
    ]),
    ("Œil de chat", [
        arm("#8c1540", 10, 220), bridge("#8c1540", 10, 234),
        fill("#8c1540", "M 62 192 C 98 200 150 200 186 214 C 198 236 182 288 142 290 C 100 292 78 262 76 232 C 74 216 68 204 62 192 Z", "mv"),
        fill("#ffd9e6", "M 88 216 C 116 212 150 214 176 224 C 182 244 168 276 142 278 C 112 280 92 256 90 232 Z", "mv", 0.9),
        fill("#5a2136", "M 88 216 C 116 212 150 214 176 224 C 178 234 176 244 172 252 C 146 236 116 230 91 240 Z", "mv", 0.55),
        *[fill("#ffe08a", oval(x, y, 4), "mv") for x, y in ((74, 200), (86, 204))],
        eclat(82, 200, 24, "v"), eclat(318, 200, 24),
    ]),
    ("Hippie", [
        arm(GOLD, 7, 236), bridge(GOLD, 7, 240),
        fill("#ff8a3d", oval(138, 248, 46), "mv", 0.9), fill("#ffc65c", "M 94 238 C 100 212 122 202 140 202 C 160 203 178 216 182 238 C 154 226 122 226 94 238 Z", "mv", 0.9),
        fill(WHITE, oval(118, 228, 12, 7, -35), "v", 0.6), fill(WHITE, oval(242, 228, 12, 7, -35), "", 0.6),
        line(GOLD, 7, oval(138, 248, 46), "mvo"), eclat(170, 214, 20, "v"), eclat(294, 214, 20),
    ]),
    ("Stores", [
        arm("#0f7f8f", 13, 222),
        fill("#12b5c9", box(84, 200, 106, 92, 22), "mv"), line("#12b5c9", 14, "M 186 222 L 214 222"),
        *[one for i, y in enumerate((213, 230, 247, 264)) for one in vit((138, y), fill(INK, box(96, y, 82, 9, 4), "mv"), dy=2.5, vite=2.4, phase=i * 0.8)], fill(WHITE, box(94, 204, 60, 5, 2.5), "mv", 0.5),
        eclat(180, 208, 22, "v"), eclat(304, 208, 22),
    ]),
    ("Demi-lune", [
        arm("#8d97ab", 6, 252), line("#8d97ab", 6, "M 186 254 Q 200 244 214 254"),
        fill(WHITE, "M 92 252 L 184 252 C 184 280 164 298 138 298 C 112 298 92 280 92 252 Z", "mv", 0.22),
        line("#8d97ab", 7, "M 92 252 L 184 252 C 184 280 164 298 138 298 C 112 298 92 280 92 252 Z", "mvo"),
        *vit((138, 270), line(WHITE, 4, "M 108 264 L 122 264", "mv"), dx=8, vite=1.2), eclat(180, 256, 18, "v"), eclat(304, 256, 18),
    ]),
    ("Natation", [
        line("#e8374a", 14, "M 60 236 L 92 242", "m"), line("#e8374a", 9, "M 180 240 Q 200 232 220 240"),
        fill("#0d2f5e", oval(138, 246, 54, 44, 8), "mv"), fill("#2a8be0", oval(138, 246, 44, 34, 8), "mv"),
        fill("#8fdcff", "M 98 236 C 108 216 150 212 172 226 C 150 226 118 232 100 250 Z", "mv", 0.85), *vit((138, 246), fill(WHITE, oval(160, 264, 7, 5), "mv", 0.6), fill(WHITE, oval(146, 270, 3.5), "mv", 0.6), dy=5, dx=3, vite=1.6), eclat(172, 222, 20, "v"), eclat(296, 222, 20),
    ]),
    ("Steampunk", [
        line("#4a2a16", 18, "M 60 226 L 92 238", "m"), fill("#8a5a2a", box(184, 232, 32, 22, 5)),
        fill("#6d3f12", oval(138, 246, 58), "mv"), fill("#c98a3a", oval(138, 246, 51), "mv"), fill("#2a1a10", oval(138, 246, 41), "mv"), fill("#3f8f7a", oval(138, 246, 36), "mv"),
        fill("#a8f0d4", "M 108 236 C 114 218 134 210 152 214 C 134 222 122 236 116 254 C 110 250 107 244 108 236 Z", "mv", 0.8),
        *vit((138, 246), *[fill("#6d3f12", oval(138 + 46 * math.cos(a), 246 + 46 * math.sin(a), 4), "mv") for a in (math.radians(i * 60 + 30) for i in range(6))], spin=0.7),
        line("#f0c070", 4, "M 98 224 C 108 206 128 198 146 200", "mv"), eclat(176, 212, 20, "v"), eclat(300, 212, 20),
    ]),
    ("Loup", [
        line("#3a1050", 8, "M 62 226 L 84 230", "m"),
        fill("#5b1a80", "M 200 226 C 168 196 104 188 58 204 C 62 244 82 290 130 296 C 164 298 184 278 200 270 C 216 278 236 298 270 296 C 318 290 338 244 342 204 C 296 188 232 196 200 226 Z"),
        fill("#8a35b8", "M 200 226 C 168 196 104 188 58 204 C 60 214 62 224 66 234 C 104 210 162 214 200 244 C 238 214 296 210 334 234 C 338 224 340 214 342 204 C 296 188 232 196 200 226 Z"),
        fill("#2a0b3a", oval(138, 248, 35, 27), "m"), fill(WHITE, oval(138, 248, 34, 26), "my"), fill(INK, oval(138, 248, 15), "mpy"), fill(WHITE, oval(133, 242, 5), "py"), fill(WHITE, oval(257, 242, 5), "py"),
        line(GOLD, 4, oval(138, 248, 37, 29), "mo"), fill(GOLD, star(200, 226, 13, 0.4), "c"), *[fill(GOLD, oval(x, y, 4), "m") for x, y in ((76, 212), (94, 206), (112, 203))],
    ]),
    ("Casque VR", [
        line("#23262f", 26, "M 58 236 L 84 240", "m"),
        fill("#23262f", box(70, 190, 260, 112, 34)), fill("#e8ebf3", box(76, 188, 248, 104, 32)), fill("#c3c9d8", "M 76 256 L 324 256 L 324 262 C 322 282 308 292 292 292 L 108 292 C 92 292 78 282 76 262 Z"),
        fill("#14161f", box(94, 204, 212, 66, 24)), line("#5ad9ff", 5, "M 118 238 C 150 214 172 262 200 238 C 228 214 250 262 282 238", "lc"),
        *[fill("#5ad9ff", oval(x, 280, 4), "lc") for x in (186, 200, 214)],
    ]),
    ("Marguerites", [
        arm("#3f7d4c", 9, 226), bridge("#3f7d4c", 9, 238),
        *vit((138, 246), *[fill(WHITE, move(oval(0, -42, 14, 22), i * 45, (0, 0), (138, 246)), "mv") for i in range(8)], spin=0.4),
        fill("#ffc02e", oval(138, 246, 31), "mv"), fill("#e08a12", "M 108 254 C 118 272 158 272 168 254 C 166 270 154 277 138 277 C 122 277 110 270 108 254 Z", "mv", 0.8), fill(WHITE, oval(128, 234, 8, 5, -35), "mv", 0.7),
    ]),
    ("Bandeau ninja", [
        *vit((324, 228), fill("#8f1622", "M 326 214 C 356 206 378 222 392 244 C 374 238 358 240 346 246 C 360 254 368 268 370 286 C 352 266 336 250 322 240 Z"), tourne=9, vite=3.2),
        fill("#23262f", "M 60 202 C 140 186 260 186 340 202 C 344 240 338 280 326 296 C 250 306 150 306 74 296 C 62 280 56 240 60 202 Z"),
        fill("#c62a3d", "M 60 202 C 140 186 260 186 340 202 L 341 218 C 260 203 140 203 59 218 Z"),
        fill(WHITE, "M 96 238 C 122 222 160 232 178 256 C 158 274 112 272 96 238 Z", "my"), fill(INK, oval(140, 252, 13), "mpy"), fill(WHITE, oval(135, 247, 4), "py"), fill(WHITE, oval(255, 247, 4), "py"),
    ]),
    ("Scanner", [
        fill("#2b2e38", box(46, 208, 36, 66, 12)), fill("#4b5060", box(52, 214, 14, 54, 6)), line("#2b2e38", 12, "M 76 222 L 104 210"),
        fill("#ff2e4d", box(88, 198, 104, 96, 22), "vl", 0.28), line("#ff6a7f", 6, box(88, 198, 104, 96, 22), "vol"),
        line("#ff6a7f", 3, "M 98 246 L 182 246", "vlc"), line("#ff6a7f", 3, "M 140 206 L 140 286", "vlc"), line("#ffd0d8", 4, oval(140, 246, 24), "volc"),
        fill("#7dffb0", oval(59, 226, 4.5), "lc"),
    ]),
    ("Cristal", cristal()),
    ("Éclipse", [
        line("#b4560c", 9, "M 60 246 L 340 246"), line("#ffd36a", 4, "M 60 245 L 340 245", "l"),
        # La couronne : de longues langues qui ondulent, et des courtes qui tournent à l'envers.
        *onde(*vit((138, 246), *[fill(c, move(path(d), i * 30 + o, (0, 0), (138, 246)), "mvl") for c, d, o in (("#e8470c", "M -13 -40 C -10 -58 4 -62 0 -84 C 16 -66 14 -54 13 -40 Z", 0), ("#ff9a2e", "M -9 -42 C -8 -54 3 -58 1 -74 C 11 -60 10 -52 9 -42 Z", 0), ("#ffd34f", "M -7 -42 C -6 -50 -3 -56 2 -64 C 6 -56 7 -50 7 -42 Z", 15)) for i in range(12)], spin=0.35, gonfle=0.05, vite=2.6), x=4, y=4, kx=0.09, ky=0.07, vite=5, ancre=(138, 246), loin=84),
        fill("#ff9a2e", oval(138, 246, 51), "mvl"), *vit((138, 246), fill("#fff2c2", oval(138, 246, 47), "mvl"), gonfle=0.03, vite=3.1), fill("#0c0616", oval(138, 246, 42), "mv"),
        fill("#2c1444", oval(138, 246, 39), "mv"), fill("#0c0616", oval(141, 249, 38), "mv"),
        # L'anneau de diamant : un point de soleil qui perce et fait le tour de la lune.
        lueur(oval(138, 246, 44), "#ffe08a", 11, 4.2, 0.42, "mvlo"), *vit((138, 246), fill("#ffe9a8", star(138, 202, 22, 0.2, points=4), "mvlc"), fill(WHITE, star(138, 202, 13, 0.34, points=4), "mvl"), spin=1.496),
        braises(138, 214, 56, 60, 6, 3, 1.8, "mvl", ("#fff2c2", "#ffb52e", "#ff7a1f")),
    ]),
    ("Papillons", [
        arm("#4a1a78", 8, 226), bridge("#4a1a78", 9, 240),
        *vit((138, 246), *[fill(c, move(d, 0, (138, 246), size=z), f"mv{more}") for c, z, more in (("#4a1a78", 1, ""), ("#c06bff", 0.84, "")) for one in (AILE_HAUT, AILE_BAS) for d in (one, miroir(one, 138))],
             *[fill("#ff9be0", d, "mv") for d in (move(oval(172, 222, 13, 9, -40), 0), miroir(oval(172, 222, 13, 9, -40), 138))], *[fill("#ffe08a", oval(x, 280, 6), "mv") for x in (110, 166)],
             *[fill(WHITE, oval(x, y, 3), "mvc") for x, y in ((188, 212), (88, 212), (178, 288), (98, 288))], gonfle=0.06, tourne=3, vite=4.2),
        fill("#2b0f4a", box(133, 214, 10, 72, 5), "mv"), line("#2b0f4a", 4, "M 138 218 C 134 204 126 198 118 198", "mv"), line("#2b0f4a", 4, "M 138 218 C 142 204 150 198 158 198", "mv"),
        eclat(180, 206, 20, "v"), eclat(306, 206, 20),
    ]),
    ("Fraises", [
        arm("#a8142e", 9, 226), bridge("#a8142e", 10, 236),
        fill("#a8142e", FRAISE, "mv"), fill("#f0304c", move(path(FRAISE), 0, (138, 248), size=0.86), "mv"), fill("#ff7f8f", oval(112, 232, 10, 16, 20), "mv", 0.7),
        *[fill("#ffe08a", oval(x, y, 3, 4.5), "mvc") for x, y in ((122, 256), (140, 246), (158, 256), (130, 276), (150, 276), (166, 236))],
        *vit((138, 210), fill("#2f7d3a", "M 138 196 C 124 188 106 192 98 206 C 112 204 116 210 118 220 C 126 212 132 212 138 222 C 144 212 150 212 158 220 C 160 210 164 204 178 206 C 170 192 152 188 138 196 Z", "mv"),
             fill("#5cbc58", "M 138 200 C 128 194 114 196 108 203 C 120 202 124 208 125 212 C 131 207 135 208 138 214 C 141 208 145 207 151 212 C 152 208 156 202 168 203 C 162 196 148 194 138 200 Z", "mv"), tourne=6, vite=2.6),
        eclat(172, 226, 20, "v"), eclat(298, 226, 20),
    ]),
    ("Perles", [
        fill(WHITE, oval(138, 246, 48), "mv", 0.16), arm("#d9b25a", 6, 232), bridge("#d9b25a", 7), line("#d9b25a", 5, oval(138, 246, 50), "mvo"),
        *vit((138, 246), *[one for i in range(14) for x, y in [(138 + 50 * math.cos(i / 14 * math.tau), 246 + 50 * math.sin(i / 14 * math.tau))] for one in (fill("#cfc3b4", oval(x, y, 9.5), "mv"), fill("#fff8ee", oval(x - 1, y - 1, 7.8), "mv"))], spin=0.22),
        *vit((138, 246), fill(WHITE, "M 110 234 C 114 220 126 210 140 210 C 128 218 120 228 118 242 Z", "v", 0.6), fill(WHITE, "M 234 234 C 238 220 250 210 264 210 C 252 218 244 228 242 242 Z", "", 0.6), dx=5, vite=1.1),
        eclat(174, 214, 20, "v"), eclat(298, 214, 20),
    ]),
    ("Diva", [
        arm("#7a0f52", 12, 218), bridge("#7a0f52", 12, 236),
        fill("#7a0f52", "M 48 176 C 92 188 156 188 190 208 C 204 238 186 300 138 300 C 92 300 70 264 68 228 C 66 208 58 192 48 176 Z", "mv"), fill("#ff4fa8", "M 60 184 C 98 194 152 194 184 212 C 194 238 178 292 138 292 C 98 292 78 260 76 228 C 74 210 68 196 60 184 Z", "mv"),
        fill("#3a0f3a", "M 86 218 C 114 210 150 212 176 222 C 184 244 168 280 138 280 C 108 280 90 256 86 218 Z", "mv"), fill("#a03a90", "M 88 238 C 116 228 150 232 177 244 C 172 266 158 280 138 280 C 112 280 94 262 88 238 Z", "mv", 0.75), fill("#ff9ad0", "M 100 262 C 122 256 146 258 166 266 C 158 276 148 280 138 280 C 122 280 108 274 100 262 Z", "mv", 0.6),
        *[fill("#ffe9f6", star(x, y, r, 0.45, points=4), "mvc") for x, y, r in ((68, 192, 9), (86, 198, 7.5), (104, 201, 7.5), (122, 202, 7.5), (140, 203, 7.5), (158, 206, 7.5), (174, 212, 7.5), (78, 212, 6.5), (80, 230, 6.5))],
        *vit((138, 246), fill(WHITE, "M 104 218 L 124 216 L 106 256 C 100 248 97 238 96 228 Z", "v", 0.3), fill(WHITE, "M 228 218 L 248 216 L 230 256 C 224 248 221 238 220 228 Z", "", 0.3), dx=7, vite=0.9),
        eclat(62, 188, 28, "v"), eclat(338, 188, 28), eclat(172, 222, 18, "v"),
    ]),
    ("Petits cœurs", [
        fill(WHITE, heart(138, 248, 62), "mv", 0.18), arm("#ff5f9a", 7, 226), bridge("#ff5f9a", 7, 234),
        *vit((138, 246), line("#c8246a", 11, heart(138, 248, 60), "mvo"), line("#ff7fb0", 6, heart(138, 248, 60), "mvo"), gonfle=0.045, vite=5),
        *vit((138, 246), fill(WHITE, "M 98 230 C 98 216 108 208 118 208 C 110 216 106 226 108 240 Z", "v", 0.7), fill(WHITE, "M 222 230 C 222 216 232 208 242 208 C 234 216 230 226 232 240 Z", "", 0.7), dx=4, vite=1.1),
        fill("#ff7fb0", heart(196, 196, 8, -12), "ld"), fill("#ffb0d0", heart(70, 188, 7, 14), "ld"), fill("#ffb0d0", heart(330, 192, 8, -14), "ld"),
        eclat(176, 214, 20, "v"), eclat(300, 214, 20),
    ]),
    ("Rétro", [
        arm("#d9d2c4", 12, 236), line("#d9d2c4", 13, "M 182 244 Q 200 234 218 244"),
        fill("#d9d2c4", oval(138, 247, 60, 44, -5), "mv"), fill("#fffaf0", oval(138, 245, 57, 41, -5), "mv"), fill("#17181d", oval(138, 246, 43, 29, -5), "mv"), fill("#3b3f52", "M 98 248 C 106 224 164 214 180 238 C 152 230 122 236 98 248 Z", "mv", 0.8),
        *vit((138, 246), fill(WHITE, "M 112 232 L 126 226 L 118 266 L 106 260 Z", "v", 0.32), fill(WHITE, "M 236 232 L 250 226 L 242 266 L 230 260 Z", "", 0.32), dx=11, vite=0.9),
        fill(WHITE, oval(98, 226, 10, 4, -38), "mv", 0.9), eclat(180, 220, 22, "v"), eclat(304, 220, 22),
    ]),
    ("Écaille", [
        fill(WHITE, box(90, 202, 98, 88, 34), "mv", 0.18), arm("#4a2412", 13, 224), line("#4a2412", 13, "M 184 232 Q 200 222 216 232"),
        line("#4a2412", 15, box(90, 202, 98, 88, 34), "mvo"), *[line("#c47a2c", 7, d, "mv") for d in ("M 104 204 C 112 201 120 201 128 202", "M 92 226 C 90 236 90 246 91 256", "M 112 289 C 120 291 128 291 138 290", "M 187 230 C 189 240 189 248 188 258", "M 156 202 C 164 202 170 204 176 208")],
        *[fill("#e8a85a", oval(x, y, 3), "mv") for x, y in ((142, 202), (91, 270), (156, 289), (184, 220))],
        *vit((138, 246), fill(WHITE, "M 106 214 L 124 213 L 102 254 C 100 238 101 224 106 214 Z", "v", 0.6), fill(WHITE, "M 230 214 L 248 213 L 226 254 C 224 238 225 224 230 214 Z", "", 0.6), dx=6, vite=1), eclat(178, 212, 20, "v"), eclat(302, 212, 20),
    ]),
    ("Farceuses", [
        fill(WHITE, oval(138, 246, 47), "mv", 0.18), arm(INK, 12, 230), line(INK, 12, oval(138, 246, 49), "mvo"),
        *vit((138, 190), fill("#2a1a12", "M 84 200 C 92 172 150 166 184 188 C 190 196 184 204 176 202 C 146 190 116 194 96 208 C 88 212 82 208 84 200 Z", "mv"), line("#5a4032", 4, "M 98 194 C 118 182 146 182 168 192", "mv"), dy=6, tourne=3, vite=3.2),
        fill("#c9805e", "M 184 226 C 188 218 212 218 216 226 C 222 246 236 262 236 278 C 234 298 214 300 200 296 C 186 300 166 298 164 278 C 164 262 178 246 184 226 Z"), fill("#f0ac88", "M 188 228 C 192 222 206 222 209 228 C 212 246 228 262 228 276 C 226 290 212 292 199 288 C 186 292 171 290 170 277 C 170 262 184 246 188 228 Z"), fill(WHITE, oval(188, 264, 6, 10, 20), "", 0.6),
        *vit((200, 296), fill("#2a1a12", "M 200 292 C 176 284 140 292 132 308 C 144 316 176 312 200 302 C 224 312 256 316 268 308 C 260 292 224 284 200 292 Z"), *[line("#5a4032", 4, f"M {200 + s * 14} 298 C {200 + s * 30} 296 {200 + s * 44} 298 {200 + s * 56} 304") for s in (-1, 1)], tourne=3.5, vite=5),
        eclat(172, 212, 20, "v"), eclat(298, 212, 20),
    ]),
    ("Hypnose", [
        arm("#2b1a5a", 11, 230), bridge("#2b1a5a", 11), fill("#2b1a5a", oval(138, 246, 57), "mv"), fill("#fff6e0", oval(138, 246, 48), "mv"),
        *vit((138, 246), *[fill(c, move(BRAS, a, (0, 0), (138, 246)), "mv") for c, a in (("#5a2fd0", 0), ("#ff4f9a", 72), ("#5a2fd0", 144), ("#ff4f9a", 216), ("#20b5cf", 288))], spin=2.2), fill("#2b1a5a", oval(138, 246, 7), "mv"),
        line("#9f7bff", 4, "M 94 222 C 102 206 118 196 134 194", "mv"), eclat(178, 212, 20, "v"), eclat(302, 212, 20),
    ]),
    ("Plongée", [
        line("#1b1d25", 20, "M 58 232 L 82 238", "m"),
        *vit((336, 260), line("#0f6f8f", 19, "M 268 318 C 316 330 350 312 350 268 L 350 128"), line("#20b5cf", 11, "M 268 316 C 312 326 347 310 347 268 L 347 130"), fill("#ff6a2a", box(337, 116, 26, 44, 9)), fill("#ffb08a", box(341, 120, 7, 34, 3.5)), tourne=1.6, vite=1.7),
        fill("#7fdcff", MASQUE, "", 0.3), line("#1b1d25", 22, MASQUE, "o"), line("#20b5cf", 11, MASQUE, "o"), line("#a8f0ff", 4, "M 92 206 C 130 192 270 192 308 206"),
        *vit((200, 246), fill(WHITE, "M 100 218 L 128 214 L 98 268 C 92 252 92 232 100 218 Z", "", 0.5), fill(WHITE, "M 138 213 L 148 212 L 112 280 L 105 276 Z", "", 0.36), dx=9, vite=0.8),
        *[layer for x, y, r in ((352, 104, 9), (364, 92, 6), (342, 82, 7)) for layer in bulle(x, y, r)], eclat(300, 212, 22),
    ]),
    ("Éclairs", [
        arm("#b56a08", 9, 226), line("#b56a08", 10, "M 176 240 L 224 240"),
        *vit((138, 246), fill("#b56a08", ECLAIR, "mv"), fill("#ffd21f", move(path(ECLAIR), 0, (138, 246), size=0.82), "mvl"), fill("#fff6b8", "M 128 208 L 146 208 L 124 246 L 108 246 Z", "mvl", 0.9), tourne=4, gonfle=0.03, vite=6),
        *[line("#fff2a0", 4, d, "mlc") for d in ("M 78 204 L 70 192 L 78 188 L 70 176", "M 82 288 L 72 294 L 78 300 L 66 308")], fill(WHITE, star(182, 200, 13, 0.28, points=4), "vlc"), fill(WHITE, star(306, 200, 13, 0.28, points=4), "lc"),
    ]),
    ("Œufs au plat", [
        arm("#cfc8b8", 9, 232), bridge("#cfc8b8", 11, 242),
        fill("#cfc8b8", OEUF, "mv"), fill("#fffdf6", move(path(OEUF), 0, (138, 246), (-1, -3), 0.93), "mv"), *[line("#c98a4a", 3.5, d, "mv") for d in ("M 90 276 C 98 284 104 286 112 288", "M 172 200 C 178 202 182 206 184 212")],
        *vit((138, 246), fill("#e8940f", oval(140, 249, 27), "mv"), fill("#ffc62a", oval(139, 246, 25), "mv"), fill("#ffe27a", oval(134, 241, 16, 14), "mv"), fill(WHITE, oval(128, 234, 7, 4.5, -35), "v"), fill(WHITE, oval(252, 234, 7, 4.5, -35)), gonfle=0.06, dx=1.5, vite=4),
        *[line("#f4efe2", 4, f"M {x} 190 C {x - 6} 182 {x + 6} 176 {x} 166", "mldc") for x in (118, 146)],
    ]),
    ("Donuts", [
        fill(WHITE, oval(138, 246, 16), "mv", 0.12), arm("#b8713a", 9, 232), bridge("#b8713a", 10, 242),
        line("#a8622c", 33, oval(138, 248, 39), "mvo"), line("#e0a05a", 28, oval(138, 247, 39), "mvo"), line("#e0528f", 27, oval(138, 245, 39), "mvo"), line("#ff8fbe", 21, oval(138, 244, 39), "mvo"),
        *vit((138, 246), *[line(c, 5, move(path("M 0 -44 L 0 -35"), i * 36, (0, 0), (138, 245)) if i % 2 else move(path("M -5 -39 L 5 -39"), i * 36, (0, 0), (138, 245)), "mv") for i, c in enumerate(("#ffe04a", "#5fd0ff", WHITE, "#8cf07a", "#ffe04a", "#a86bff", WHITE, "#5fd0ff", "#ffe04a", "#8cf07a"))], spin=0.5),
        line("#ffd6e8", 5, "M 104 222 C 112 210 124 204 136 203", "mv"), eclat(172, 212, 20, "v"), eclat(296, 212, 20),
    ]),
    ("Disco", [
        arm("#8d97ab", 8, 230), bridge("#8d97ab", 9), fill("#4a5268", oval(138, 246, 58), "mv"), fill("#8d97ab", oval(138, 246, 53), "mv"),
        *[fill(DISCO[(row * 3 + i * 2) % 7], box(138 + (i - (n - 1) / 2) * 17 - 7.4, 246 + (row - 2) * 18 - 7.6, 14.8, 15.2, 2.5), "mv" + ("lc" if (row + i) % 2 else "")) for row, n in enumerate((3, 5, 5, 5, 3)) for i in range(n)],
        fill(WHITE, oval(116, 218, 12, 7, -35), "mv", 0.6),
        *vit((138, 246), *[fill(c, move(path("M -4 -60 L 0 -86 L 4 -60 Z"), a, (0, 0), (138, 246)), "mvl", 0.85) for c, a in (("#ff7ad9", 0), ("#6fe3ff", 60), ("#ffe04a", 120), ("#8cf07a", 180), ("#ff7ad9", 240), ("#6fe3ff", 300))], spin=0.8), eclat(172, 208, 26, "v"), eclat(296, 208, 26),
    ]),
    ("Matrice", [
        arm("#0c120f", 12, 222), line("#0c120f", 13, "M 184 224 L 216 224"), fill("#0c120f", MATRICE, "mv"), fill("#06321c", move(path(MATRICE), 0, (138, 246), size=0.87), "mv"),
        *[one for x, h, q in ((100, 0, 0), (113, 1, 1.4), (126, 0, 2.8), (139, 1, 4.1), (152, 0, 5.2), (165, 1, 0.8)) for one in vit((x, 246), *[line(c, 4.5, f"M {x} {y + 6 * h} L {x} {y + 6 * h + (7 if k % 2 else 3)}", "mvl") for k, (y, c) in enumerate(((222, "#0f8a48"), (235, "#22c96a"), (248, "#5affa0"), (261, "#d9ffe8")))], dy=7, vite=2.4, phase=q)],
        *vit((138, 246), fill(WHITE, "M 98 212 L 116 211 L 100 250 C 96 238 95 224 98 212 Z", "v", 0.22), fill(WHITE, "M 222 212 L 240 211 L 224 250 C 220 238 219 224 222 212 Z", "", 0.22), dx=8, vite=0.9), line("#22c96a", 3, "M 88 208 C 118 203 158 203 186 210", "mvl"),
    ]),
    ("Arcs-en-ciel", [
        arm("#4a86d8", 9, 236), bridge("#4a86d8", 10, 244), fill("#4a86d8", oval(138, 248, 57), "mv"), fill("#a8dcff", oval(138, 248, 50), "mv"),
        *[one for i, (c, r) in enumerate((("#ff4a5e", 42), ("#ff9a2e", 35), ("#ffe04a", 28), ("#5fd06a", 21), ("#6a7bf0", 14))) for one in vit((138, 266), line(c, 7.6, demi(138, 266, r, r), "mv"), gonfle=0.035, vite=3, phase=i * 0.7)],
        *vit((138, 270), *[fill(WHITE, oval(x, y, r), "mv") for x, y, r in ((100, 270, 11), (112, 266, 12), (120, 274, 10), (158, 274, 10), (166, 266, 12), (176, 270, 11))], dy=2.5, vite=2),
        fill(WHITE, oval(112, 214, 10, 5, -35), "v", 0.8), fill(WHITE, oval(236, 214, 10, 5, -35), "", 0.8), eclat(178, 212, 20, "v"), eclat(302, 212, 20),
    ]),
    ("Masque de nuit", [
        line("#b8447a", 11, "M 60 224 L 84 236", "m"), fill("#b8447a", NUITEE), fill("#ff9cc4", move(path(NUITEE), 0, (200, 246), size=0.94)), fill("#ffc4dc", "M 82 218 C 130 200 270 200 318 218 C 320 224 321 230 321 236 C 270 216 130 216 79 236 C 79 230 80 224 82 218 Z", "", 0.8),
        *vit((138, 246), line("#5a1a3a", 8, "M 106 244 C 116 264 160 264 170 244", "m"), *[line("#5a1a3a", 6, d, "m") for d in ("M 112 254 L 102 264", "M 128 260 L 122 273", "M 148 260 L 154 273", "M 164 254 L 174 264")], dy=2.4, vite=1.6),
        *vit((200, 214), fill("#e8407f", "M 200 214 C 188 198 172 198 170 206 C 168 218 172 230 180 230 C 190 229 196 222 200 214 C 204 222 210 229 220 230 C 228 230 232 218 230 206 C 228 198 212 198 200 214 Z"), fill("#a81f55", oval(200, 214, 7)), tourne=5, vite=2.4),
        *[fill(WHITE, star(x, y, r, 0.5), "lc") for x, y, r in ((94, 222, 7), (306, 222, 7), (232, 274, 6), (168, 276, 6))],
    ]),
    ("Séraphin", [
        *onde(*vit((88, 222), fill("#9fb0d8", PLUMES, "mv"), fill("#e6ecfa", move(path(PLUMES), 0, (88, 222), (0, -1), 0.93), "mv"), fill(WHITE, move(path(PLUMES), 0, (88, 222), (0, -2), 0.76), "mvl"), *[line("#b4c2e4", 3, d, "mv") for d in ("M 84 214 C 70 206 58 196 50 180", "M 80 224 C 64 218 50 210 42 200")], line("#ffd96b", 3.5, "M 92 236 C 62 238 36 222 26 196", "mvl"), tourne=12, vite=3.4), x=2, y=5, kx=0.06, vite=3.4, ancre=(96, 226), loin=70),
        bridge("#a86c10", 11), line("#ffe08a", 4.5, "M 184 235 Q 200 227 216 235", "l"), fill("#a86c10", oval(138, 246, 55), "mv"), fill("#ffc94a", oval(138, 246, 51.5), "mvl"), fill("#fff3c4", oval(138, 246, 46), "mvl"),
        # Un coin de ciel : des nuages y passent, et le soleil y tourne.
        fill("#8fd0ff", oval(138, 246, 41.5), "mvl"), fill("#c4e8ff", "M 96.5 250 C 110 240 124 256 138 248 C 152 240 166 256 179.5 250 C 178 272 160 287.5 138 287.5 C 116 287.5 98 272 96.5 250 Z", "mvl"),
        pluie(oval(138, 246, 41), [("#ffffff", 1, 1, 0.95)], 9, 9, ((84, 264), (138, 262), (192, 264)), (9, 15, 0.5, 9), "mvl", dedans=True, ecart=(13, 13, 0.9)),
        *vit((138, 246), *[fill("#fff0b0", move(path("M -3.4 -12 L 0 -38 L 3.4 -12 Z"), i * 45, (0, 0), (138, 246)), "mvl", 0.8) for i in range(8)], spin=0.4, gonfle=0.06, vite=2.2),
        *vit((138, 246), fill("#e9a92c", star(138, 246, 27, 0.3, points=4), "mvl"), fill(WHITE, star(138, 246, 19, 0.3, points=4), "mvl"), tourne=12, gonfle=0.16, vite=2.6),
        reflet(oval(138, 246, 42), WHITE, 18, 3.6, 0.3, 25, "mvl", alpha=0.85), lueur(oval(138, 246, 49), WHITE, 6, 3, 0.3, "mvlo"),
        *vit((200, 176), line("#e9a92c", 9, oval(200, 176, 42, 11), "lo"), line("#ffe79a", 5, oval(200, 176, 42, 11), "lo"), lueur(oval(200, 176, 42, 11), WHITE, 6, 1.9, 0.4, "lo"), dy=4, vite=2),
        poussiere(200, 196, 130, 46, 7, 13, 2.4, "l", (WHITE, "#ffe9a8", "#fff6d0"), 26),
    ]),
    ("Dragon", [
        # Les cornes de la monture crachent un vrai feu.
        brasier(70, 218, 13, 74, 15, 13, 0.75, "mvl", penche=-16), braises(64, 180, 12, 66, 4, 2.8, 1.3, "mvl", penche=-18),
        fill("#0d2c20", "M 96 236 C 74 236 56 222 48 200 C 62 208 74 208 92 204 Z", "mv"), fill("#3fae6e", "M 92 228 C 76 227 66 218 60 209 C 70 212 80 212 92 210 Z", "mv"),
        fill("#0d2c20", "M 70 220 C 102 186 168 192 202 236 C 190 276 160 304 126 298 C 92 292 70 260 70 220 Z", "mv"), fill("#1f7d4a", "M 78 223 C 106 196 166 200 193 238 C 181 271 156 294 128 289 C 98 283 78 254 78 223 Z", "mv"), fill("#3fbf74", "M 80 222 C 106 197 164 201 190 236 C 164 212 114 206 80 222 Z", "mvl"),
        *[l for x, y, r in ((98, 214, 8), (114, 207, 8.4), (131, 205, 8.4), (148, 207, 8), (164, 214, 7.4), (178, 224, 6.4), (98, 272, 7.4), (112, 281, 8), (128, 285, 8), (145, 282, 7.6), (160, 273, 7)) for l in (fill("#14583a", oval(x, y + 1.4, r, r * 0.82), "mv"), fill("#56d68a", oval(x, y, r * 0.86, r * 0.66), "mvl"), fill("#c4ffd6", oval(x - r * 0.25, y - r * 0.22, r * 0.34, r * 0.2), "mvlc"))],
        reflet("M 78 223 C 106 196 166 200 193 238 C 181 271 156 294 128 289 C 98 283 78 254 78 223 Z", "#d6ffe4", 14, 4.2, 0.3, 25, "mvl", alpha=0.55),
        # L'iris rougeoie, et sa fente s'ouvre et se resserre.
        fill("#3c0a04", oval(138, 248, 38, 30), "mv"), fill("#ff7a14", oval(138, 248, 34.5, 26.5), "mvyl"), fill("#ffb51f", oval(138, 248, 28, 24), "mvpyl"), *vit((138, 248), *[line("#ffe98a", 2.6, [*move([138, 262], a, (138, 248)), *move([138, 262, 138, 270, 138, 270], a, (138, 248))], "mvpyl") for a in range(0, 360, 30)], spin=0.35), fill("#fff0a0", oval(138, 248, 13, 17), "mvpylc"),
        *bat(138, fill("#12060a", "M 138 224 C 149 240 149 256 138 272 C 127 256 127 240 138 224 Z", "mvpy"), force=0.5, vite=1.7), fill(WHITE, oval(127, 237, 5.4), "vpyl"), fill(WHITE, oval(251, 237, 5.4), "pyl"),
        fill("#0d2c20", "M 182 214 L 200 170 L 218 214 L 209 254 L 191 254 Z"), fill("#3fbf74", "M 189 214 L 200 184 L 200 246 L 195 246 Z", "l"), fill("#1f7d4a", "M 211 214 L 200 184 L 200 246 L 205 246 Z"), fill("#ffcf4a", oval(200, 222, 7, 9)), fill("#fff3b0", oval(198, 219, 2.6, 3.6), "lc"),
    ]),
    ("Trou noir", [
        line("#b4480c", 8, "M 60 246 L 340 246"), line("#ffc27a", 3.4, "M 60 245 L 340 245", "l"), *vit((138, 246), fill("#ff6a1c", oval(138, 246, 64), "mvl", 0.4), gonfle=0.06, vite=2.4), fill("#ff9a3a", oval(138, 246, 60), "mvl"), fill("#14072e", oval(138, 246, 57), "mv"),
        # Deux spirales de gaz, à deux vitesses, tombent vers le centre.
        *vit((138, 246), *[fill(c, move(BRAS, a, (0, 0), (138, 246), 1.26), "mvl", 0.95) for c, a in (("#5a2ad8", 0), ("#e8401c", 72), ("#a83cff", 144), ("#ff9a2e", 216), ("#3a6cff", 288))], spin=1.9), *vit((138, 246), *[fill(c, move(BRAS, a, (0, 0), (138, 246), 0.98), "mvl", 0.9) for c, a in (("#ffcf6a", 30), ("#ff7ad9", 120), ("#ffe9b0", 210), ("#ff7a3a", 300))], spin=3.1),
        *vit((138, 246), *[fill(WHITE, oval(138 + math.cos(a) * r, 246 + math.sin(a) * r, q), "mvl") for a, r, q in ((0.2, 50, 2.2), (1.7, 42, 1.8), (2.9, 52, 2), (4.1, 39, 1.8), (5.2, 48, 2.2))], spin=2.5),
        fill("#ff9a3a", oval(138, 246, 32), "mvl"), fill("#fff6d6", oval(138, 246, 29), "mvl"), fill("#030206", oval(138, 246, 25.5), "mv"),
        *vit((138, 246), line("#ff7a1c", 12, oval(138, 246, 65, 14, -14), "mvlo"), line("#ffd58a", 6, oval(138, 246, 65, 13.4, -14), "mvlo"), line("#fffbe6", 2.4, oval(138, 246, 65, 13, -14), "mvlo"), lueur(oval(138, 246, 65, 13, -14), WHITE, 9, 1.5, 0.3, "mvlo"), tourne=4, vite=1.6), fill("#030206", demi(138, 245, 25.5, 24.5, -14), "mv"), lueur(oval(138, 246, 28), "#ffe9b0", 5, 1.1, 0.4, "mvlo"),
        poussiere(138, 246, 74, 62, 6, 10, 2, "ml", (WHITE, "#ffd9a8", "#d9b8ff"), 4),
    ]),
    *[(f"Rondes {nom}", verres(ROND, *MONTURES[cle])) for nom, cle in (("marron", "marron"), ("beiges", "beige"), ("noires", "noir"), ("argentées", "argenté"), ("dorées", "doré"))],
    *[(f"Rectangles {nom}", verres(RECTANGLE, *MONTURES[cle])) for nom, cle in (("marron", "marron"), ("beiges", "beige"), ("noirs", "noir"), ("argentés", "argenté"), ("dorés", "doré"))],
    *[(f"{famille} {nom}", monture(forme, *texture, brille="brillant" in nom or nom == "or rose")) for famille, forme in (("Rondes", ROND), ("Rectangles", RECTANGLE)) for nom, texture in TEXTURES.items()],
]

# --- Sur la tête : posé vers y = 170 ----------------------------------------------------------

def devant(*layers):
    """Ce qui est posé sur le devant : de dos, le corps le cache."""
    return [[f + "f", *reste] for f, *reste in layers]


def depasse(*layers):
    """Sur le devant, mais plus haut que le corps : de dos, on le voit dépasser."""
    return [[*l[:5], (l[5:] or [None])[0], [0, 0, 0.5, 0.5]] for l in devant(*layers)] + [[f + "bq3", *reste] for f, *reste in layers]


def ombre(y):
    """L'ombre que le bord d'un chapeau pose sur le front."""
    return fill("#1a0a10", f"M 88 {y-20} C 146 {y-8} 254 {y-8} 312 {y-20} C 304 {y+3} 256 {y+12} 200 {y+12} C 144 {y+12} 96 {y+3} 88 {y-20} Z", "fn", 0.26)


def rose(x, y, r, bord, coeur, clair, turn=0):
    """Une rose ouverte, vue de face."""
    put = lambda d: move(path(d), turn, (0, 0), (x, y), r)
    return [*[fill(bord, oval(x + 0.42 * r * math.cos(a), y + 0.42 * r * math.sin(a), r * 0.66)) for a in (math.radians(turn + i * 72) for i in range(5))], *[fill(coeur, oval(x + 0.4 * r * math.cos(a), y + 0.4 * r * math.sin(a), r * 0.54)) for a in (math.radians(turn + i * 72) for i in range(5))],
            line(bord, r * 0.12, put("M -0.62 0.1 C -0.6 -0.62 0.5 -0.7 0.6 -0.02 C 0.62 0.6 -0.3 0.66 -0.38 0.1 C -0.4 -0.34 0.3 -0.42 0.34 0 C 0.34 0.32 -0.1 0.34 -0.12 0.06")), fill(clair, move(oval(-0.36, -0.5, 0.2, 0.1, -36), 0, (0, 0), (x, y), r))]


# Le bocal du cosmonaute, du sommet jusqu'au col.
BOCAL = "M 200 30 C 306 30 370 112 370 212 C 370 282 346 326 314 352 L 86 352 C 54 326 30 282 30 212 C 30 112 94 30 200 30 Z"
# Une note de musique.
NOTE = "M 6 -2 L 6 -28 L 20 -21 L 20 -14 L 10 -18 L 10 2 C 9 11 -8 13 -9 5 C -9 -2 2 -5 6 -2 Z"

TETE = [
    ("Casquette", [
        ombre(208),
        fill("#3f5bb5", lisse("M 69 170 C 64 94 126 46 204 46 C 282 46 338 96 331 172 C 331 180 328 185 320 187 C 284 195 116 195 84 189 C 75 187 69 181 69 170 Z")),
        fill("#5f7bd6", lisse("M 69 170 C 64 94 126 46 204 46 C 164 72 142 118 141 192 C 118 192 98 191 84 189 C 75 187 69 181 69 170 Z")),
        fill("#33499a", lisse("M 331 172 C 338 96 282 46 204 46 C 252 68 276 114 279 192 C 296 191 310 189 320 187 C 328 185 331 180 331 172 Z")),
        fill("#8ba3f0", lisse("M 88 138 C 94 104 120 76 154 62 C 130 84 114 108 108 142 C 102 150 90 148 88 138 Z"), "", 0.55),
        line("#2b3f86", 4, lisse("M 141 191 C 142 118 164 72 204 47")), line("#2b3f86", 4, lisse("M 279 191 C 276 114 252 68 204 47")),
        *couture("M 150 184 C 152 122 170 80 202 57", "#8ba3f0", 9), *couture("M 270 184 C 267 118 246 78 208 57", "#8ba3f0", 9), *couture("M 132 183 C 133 118 154 76 188 54", "#a9bcf6", 9), *couture("M 288 183 C 285 116 262 74 222 54", "#5a74cc", 9),
        *[fill("#2b3f86", oval(x, y, 4.6)) for x, y in ((112, 116), (296, 116))],
        fill("#2b3f86", oval(204, 46, 16, 8)), fill("#5f7bd6", oval(202, 44, 10, 4)),
        # Derrière : l'ouverture, sa patte et son bouton.
        fill("#1c2a5c", lisse("M 162 190 C 160 150 178 134 200 134 C 222 134 240 150 238 190 Z"), "q"), *couture("M 153 188 C 150 142 174 124 200 124 C 226 124 250 142 247 188", "#8ba3f0", 11, "q"), line("#2b3f86", 13, "M 156 180 C 180 186 220 186 244 180", "q"), line("#5f7bd6", 8, "M 156 178 C 180 184 220 184 244 178", "q"), fill(GOLD, oval(214, 182, 4.4), "q"),
        line("#2b3f86", 6, lisse("M 74 183 C 84 192 140 194 200 194 C 260 194 316 192 326 183"), ""),
        fill(CREAM, oval(210, 116, 30), "f"), line("#2b3f86", 3, oval(210, 116, 30), "fo"),
        *vit((210, 138), fill(ORANGE, "M 210 139 C 191 139 189 121 199 109 C 202 116 205 116 206 109 C 206 102 211 96 217 92 C 216 104 231 109 231 123 C 231 132 222 139 210 139 Z", "f"), tourne=5, gonfle=0.09, vite=4),
        # La visière naît sur l'ourlet, en pointe, et pivote autour de ce point : le raccord ne bouge pas.
        *vit((82, 187), fill("#1c2a5c", lisse("M 77 186 C 118 180 196 166 262 168 C 324 171 374 187 397 207 C 405 215 398 223 385 221 C 328 206 236 205 168 213 C 126 217 94 204 77 186 Z"), "f"),
            fill("#4a68c8", lisse("M 77 185 C 118 172 196 158 262 160 C 324 163 374 179 397 199 C 405 207 398 215 385 213 C 328 198 236 197 168 205 C 128 209 96 200 77 185 Z"), "f"),
            fill("#6f8be4", lisse("M 112 187 C 150 173 208 165 262 167 C 308 170 348 179 374 192 C 320 179 212 176 138 190 C 126 192 116 191 112 187 Z"), "f"),
            line("#2b3f86", 3.4, lisse("M 80 185 C 118 172 196 157 262 159 C 290 160 312 164 332 170"), "f"),
            *couture("M 110 194 C 170 202 256 180 384 204", "#a9bcf6", 15, "f"), tourne=1.1, vite=2),
    ]),
    ("Bonnet", [
        ombre(198),
        *vit((200, 60), fill("#ddd6c8", oval(200, 36, 33)), fill(CREAM, oval(194, 31, 28)),
        *[line("#ddd6c8", 4, d) for d in ("M 178 24 L 188 34", "M 200 14 L 200 28", "M 214 30 L 204 40")], tourne=13, vite=2.6),
        fill("#2f8a78", "M 74 168 C 66 92 130 54 200 54 C 270 54 334 92 326 168 Z"),
        fill("#43a591", "M 74 168 C 66 92 130 54 200 54 C 158 74 134 112 132 160 Z"),
        fill(CREAM, "M 71 134 C 140 112 260 112 329 134 L 328 152 C 258 130 142 130 72 152 Z"),
        *[fill("#e0563a", d) for d in ("M 100 141 L 116 121 L 130 134 Z", "M 146 131 L 162 115 L 176 128 Z", "M 188 128 L 200 114 L 212 128 Z", "M 224 128 L 238 115 L 254 131 Z", "M 270 134 L 284 121 L 300 141 Z")],
        fill("#1f6d5e", "M 64 168 C 62 154 68 150 78 148 C 158 130 242 130 322 148 C 332 150 338 154 336 168 L 333 190 C 331 200 326 203 318 201 C 240 186 160 186 82 201 C 74 203 69 200 67 190 Z"),
        *[line("#2f8a78", 7, f"M {x} {144+abs(x-200)*0.07} L {x+(x-200)*-0.02} {182+abs(x-200)*0.085}") for x in (92, 119, 146, 173, 200, 227, 254, 281, 308)],
    ]),
    ("Couronne", [
        fill("#9c6413", "M 96 104 L 304 104 L 306 172 L 94 172 Z", "b"),
        fill("#e9a92c", "M 82 184 L 66 80 L 132 128 L 200 42 L 268 128 L 334 80 L 318 184 C 246 204 154 204 82 184 Z"),
        fill("#ffd977", "M 82 184 L 66 80 L 132 128 L 200 42 L 200 199 C 156 199 112 192 82 184 Z", "", 0.6),
        fill("#fff2c2", "M 74 92 L 131 134 L 200 50 L 200 62 L 133 146 L 78 106 Z", "", 0.7),
        fill("#b97a17", "M 79 160 C 154 180 246 180 321 160 L 318 184 C 246 204 154 204 82 184 Z"), line("#ffe08a", 4, "M 80 162 C 154 182 246 182 320 162"),
        fill(GOLD, oval(66, 78, 13)), fill(GOLD, oval(200, 40, 16)), fill(GOLD, oval(334, 78, 13)), *[fill(WHITE, oval(x, y, 4), "", 0.8) for x, y in ((62, 74), (195, 35), (330, 74))],
        fill("#8f1538", oval(200, 134, 19, 22), "f"), fill("#e0365a", oval(200, 132, 16, 19), "f"), fill(WHITE, oval(194, 125, 5, 7), "cf", 0.8),
        fill("#2f6fc0", oval(136, 150, 11, 12)), fill("#2f6fc0", oval(264, 150, 11, 12)), *[fill("#9ccbff", oval(x, 146, 4)) for x in (133, 261)],
        *[fill("#e0365a", oval(x, y, 5)) for x, y in ((106, 180), (168, 188), (232, 188), (294, 180))],
        eclat(200, 38, 26), eclat(66, 76, 20), eclat(334, 76, 20), eclat(268, 146, 14, "f"),
    ]),
    ("Gibus", [
        ombre(196),
        fill("#24262e", "M 112 168 L 100 26 C 104 12 296 12 300 26 L 288 168 Z"),
        fill("#454957", "M 112 168 L 100 26 C 102 20 122 17 142 16 L 152 170 Z"), fill("#383b47", "M 262 17 C 284 19 298 22 300 26 L 288 168 L 268 170 Z", "", 0.6),
        fill("#15161b", oval(200, 26, 99, 12)), line("#454957", 3, "M 104 28 C 130 40 270 40 296 28"),
        fill("#b52f1a", "M 107 118 C 160 132 240 132 293 118 L 288 166 C 240 178 160 178 112 166 Z"), fill(ORANGE, "M 107 118 C 160 132 240 132 293 118 L 292 132 C 240 146 160 146 108 132 Z"),
        fill("#1b1c22", "M 46 172 C 46 156 80 154 112 160 C 166 172 234 172 288 160 C 320 154 354 156 354 172 C 350 194 268 204 200 204 C 132 204 50 194 46 172 Z"),
        fill("#363945", "M 46 170 C 46 154 80 152 112 158 C 166 170 234 170 288 158 C 320 152 354 154 354 170 C 340 186 262 193 200 193 C 138 193 60 186 46 170 Z"),
        line("#5a5f70", 4, "M 62 172 C 120 190 280 190 338 172"),
        *vit((286, 140), fill("#1f8a78", "M 278 150 C 282 110 300 74 330 58 C 332 92 318 128 292 152 Z", "f"), fill("#5fd0c5", "M 284 146 C 290 112 306 84 326 68 C 312 98 302 124 290 148 Z", "f"), tourne=7, vite=2.2),
        eclat(132, 40, 22), eclat(262, 128, 14, "f"),
    ]),
    ("Fête", [
        ombre(196),
        fill("#7a5bd0", "M 96 184 L 192 8 C 196 0 206 0 210 8 L 304 184 C 240 202 160 202 96 184 Z"),
        fill("#ffd34f", "M 170 48 L 231 48 L 247 78 L 154 78 Z"), fill("#ff6f91", "M 140 104 L 261 104 L 279 138 L 121 138 Z"),
        *[fill(CREAM, oval(x, y, 9)) for x, y in ((130, 168), (177, 172), (224, 172), (271, 168), (201, 121))], fill("#5fd0c5", oval(160, 121, 8)), fill("#5fd0c5", oval(242, 121, 8)),
        fill("#2c1860", "M 210 8 L 304 184 C 284 190 262 194 240 196 L 203 2 C 206 3 208 5 210 8 Z", "", 0.22), fill(WHITE, "M 192 8 L 96 184 C 108 187 118 190 130 191 L 197 4 C 195 5 193 6 192 8 Z", "", 0.2),
        *[fill("#ffe9a8" if i % 2 else "#ffb52e", oval(104 + i * 16, 187 + 9 * math.sin(math.pi * i / 12), 10)) for i in range(13)],
        *vit((201, 10), *[fill(c, move(path("M -5 0 C -9 -14 -5 -26 0 -34 C 5 -26 9 -14 5 0 Z"), a, (0, 0), (201, 10))) for c, a in (("#ff6f91", -80), ("#ffd34f", -48), ("#5fd0c5", -16), ("#ff6f91", 16), ("#ffd34f", 48), ("#5fd0c5", 80))], tourne=16, gonfle=0.12, vite=3),
        fill(CREAM, oval(201, 10, 12)),
    ]),
    ("Cornes", vit((108, 180),
        fill("#8f1f2c", "M 78 202 C 48 158 38 104 62 48 C 64 42 72 42 74 49 C 82 96 110 128 152 142 Z", "mb"),
        fill("#c93546", "M 78 202 C 48 158 38 104 64 48 C 62 104 78 146 112 176 Z", "mb"),
        line("#6f1420", 5, "M 58 130 C 72 130 84 124 94 114", "mb"),
        line("#6f1420", 5, "M 52 96 C 62 98 72 94 80 86", "mb"), tourne=3, vite=1.7) + [
        fill("#ff7a34", "M 63 66 C 48 50 54 34 64 20 C 72 34 82 48 63 66 Z", "mblc"),
    ]),
    ("Oreilles", vit((116, 176),
        fill("F", "M 62 208 C 54 160 56 112 66 66 C 68 56 78 54 86 61 C 118 88 146 114 168 142 Z", "mb"),
        fill(PINK, "M 78 172 C 72 146 73 116 79 90 C 102 108 122 126 138 144 Z", "mbf"), tourne=5, vite=2.4)),
    ("Auréole", [
        line("#d99a2b", 13, "M 112 44 C 112 14 288 14 288 44", "bd"),
        line("#ffd96b", 15, "M 112 44 C 112 74 288 74 288 44", "ld"),
        *vit((200, 60), line("#fff2c2", 5, "M 134 56 C 154 66 190 68 216 66", "ld"), dx=22, vite=1.2),
        eclat(120, 40, 22, "d"), eclat(274, 58, 24, "d"),
    ]),
    ("Casque", [
        line("#4a4f60", 20, "M 60 240 C 36 74 364 74 340 240"),
        line("#7a8094", 6, "M 74 190 C 92 132 140 112 200 111"),
        fill("#4a4f60", box(40, 194, 44, 98, 20), "m"),
        fill("#2b2e38", box(68, 200, 18, 86, 9), "m"),
        fill(ORANGE, box(34, 206, 24, 74, 12), "m"),
        *vit((42, 243), fill("#ffd0a8", box(38, 218, 8, 50, 4), "ml"), gonfle=0.3, vite=6),
        *[fill(c, move(path(NOTE), a, (0, 0), (x, y), 1.1), "lr") for c, a, x, y in (("#ffb52e", -10, 22, 170), ("#8fe3ff", 12, 372, 160), ("#ff8fc7", 6, 336, 96))],
    ]),
    ("Sorcière", [
        ombre(200),
        fill("#4b3579", "M 100 172 C 122 118 146 58 196 18 C 220 0 270 -2 298 34 C 306 44 298 52 288 48 C 262 36 246 46 252 72 C 262 112 282 142 300 172 Z"),
        fill("#6a4fa3", "M 100 172 C 122 118 146 58 196 18 C 176 66 166 122 166 176 Z"),
        line("#38265e", 5, "M 252 72 C 240 78 226 80 212 78"), line("#38265e", 5, "M 262 104 C 250 112 234 114 222 112"),
        fill("#c23c1a", "M 112 144 C 160 160 240 160 288 144 L 300 174 C 240 190 160 190 100 174 Z"), fill(ORANGE, "M 112 144 C 160 160 240 160 288 144 L 293 156 C 240 172 160 172 107 156 Z"),
        fill("#38265e", "M 28 178 C 34 160 74 160 104 166 C 166 180 234 180 296 166 C 326 160 366 160 372 178 C 362 202 268 212 200 212 C 132 212 38 202 28 178 Z"),
        fill("#5b4390", "M 28 175 C 34 157 74 157 104 163 C 166 177 234 177 296 163 C 326 157 366 157 372 175 C 354 192 266 201 200 201 C 134 201 46 192 28 175 Z"),
        line("#8468c2", 4, "M 48 177 C 108 196 292 196 352 177"),
        line(GOLD, 9, box(178, 148, 44, 34, 6), "of"), fill("#ffe9a8", star(272, 60, 13, 0.4), "lc"), fill("#ffe9a8", star(140, 128, 9, 0.4), "lc"),
        eclat(216, 152, 16, "f"),
    ]),
    ("Chef", [
        ombre(196),
        *vit((120, 130), fill("#d9d2c4", oval(108, 88, 54, 50)), gonfle=0.05, vite=2), *vit((280, 130), fill("#d9d2c4", oval(292, 88, 54, 50)), gonfle=0.05, vite=2, phase=1), *vit((200, 120), fill("#e6dfd2", oval(200, 54, 74, 56)), gonfle=0.05, vite=2, phase=2),
        *vit((120, 130), fill("#fffaf0", oval(104, 82, 50, 44)), gonfle=0.05, vite=2), *vit((280, 130), fill("#fffaf0", oval(284, 80, 50, 44)), gonfle=0.05, vite=2, phase=1), *vit((200, 120), fill("#fffaf0", oval(194, 48, 70, 50)), gonfle=0.05, vite=2, phase=2),
        fill("#fffaf0", "M 96 84 L 304 84 L 312 150 L 88 150 Z"),
        line("#d0c8b8", 5, "M 142 92 C 146 106 148 118 148 132"), line("#d0c8b8", 5, "M 200 84 L 200 134"), line("#d0c8b8", 5, "M 258 92 C 254 106 252 118 252 132"),
        fill("#e6dfd2", "M 78 134 C 150 152 250 152 322 134 L 318 186 C 250 202 150 202 82 186 Z"), fill(CREAM, "M 78 134 C 150 152 250 152 322 134 L 319 176 C 250 192 150 192 81 176 Z"),
        line("#cfc6b4", 4, "M 80 146 C 150 164 250 164 320 146"),
    ]),
    ("Noël", [
        ombre(200),
        fill("#c62f36", "M 76 172 C 74 88 144 30 222 36 C 300 42 350 92 362 146 C 366 160 354 166 344 158 C 332 146 322 138 310 136 C 320 148 324 160 324 172 Z"),
        fill("#e24a4c", "M 76 172 C 74 88 144 30 222 36 C 168 54 136 110 134 172 Z"),
        line("#93202a", 6, "M 310 136 C 298 112 280 98 256 90"), line("#93202a", 5, "M 250 128 C 240 112 226 104 210 102"),
        fill("#ddd6c8", "M 66 176 C 60 152 76 146 92 146 C 160 132 240 132 308 146 C 324 146 340 152 334 176 C 332 200 318 206 304 202 C 240 190 160 190 96 202 C 82 206 68 200 66 176 Z"),
        *[fill("#fffaf0", oval(x, 168 + abs(x - 200) * 0.06, 25, 21)) for x in (92, 128, 164, 200, 236, 272, 308)],
        *vit((346, 136), fill("#ddd6c8", oval(358, 168, 27)), fill("#fffaf0", oval(354, 163, 23)), tourne=16, vite=2.4),
    ]),
    ("Fleurs", [
        line("#3f7d4c", 9, "M 82 186 C 116 140 284 140 318 186"),
        fill("#5da36a", oval(116, 150, 17, 8, -50)), fill("#5da36a", oval(284, 150, 17, 8, 50)),
        fill("#5da36a", oval(178, 134, 15, 8, 20)), fill("#5da36a", oval(222, 134, 15, 8, -20)),
        *vit((90, 178), *flower(90, 178, 24, "#ff8fae", turn=10), tourne=12, gonfle=0.05, vite=1.8, phase=1.5), *vit((310, 178), *flower(310, 178, 24, "#8fb4ff", turn=30), tourne=12, gonfle=0.05, vite=1.8, phase=5.2),
        *vit((143, 151), *flower(143, 151, 28, CREAM, turn=0), tourne=12, gonfle=0.05, vite=1.8, phase=2.4), *vit((257, 151), *flower(257, 151, 28, "#ffc85c", "#b5542a", turn=20), tourne=12, gonfle=0.05, vite=1.8, phase=4.3),
        *vit((200, 142), *flower(200, 142, 33, "#ff6f61", turn=-18), tourne=12, gonfle=0.05, vite=1.8, phase=3.3),
    ]),
    ("Nœud", [
        *vit((268, 150), fill("#c43f6b", "M 268 150 C 244 112 206 108 196 122 C 188 142 198 178 212 184 C 232 186 256 172 268 150 Z"),
        fill("#c43f6b", "M 268 150 C 292 112 330 108 340 122 C 348 142 338 178 324 184 C 304 186 280 172 268 150 Z"),
        fill("#ea6b94", "M 262 146 C 244 122 214 116 206 126 C 200 140 206 164 216 172 C 232 172 252 162 262 146 Z"),
        fill("#ea6b94", "M 274 146 C 292 122 322 116 330 126 C 336 140 330 164 320 172 C 304 172 284 162 274 146 Z"), tourne=4, gonfle=0.06, vite=3),
        fill("#a32e56", box(252, 130, 32, 40, 13)), fill("#d9557f", box(257, 134, 17, 26, 8)),
    ]),
    ("Cow-boy", [
        ombre(202),
        fill("#8a5a34", "M 104 172 C 98 104 112 44 146 38 C 174 34 184 56 200 56 C 216 56 226 34 254 38 C 288 44 302 104 296 172 Z"),
        fill("#b37e4d", "M 104 172 C 98 104 112 44 146 38 C 160 36 170 42 178 48 C 152 78 146 126 150 176 Z"),
        line("#6d4425", 6, "M 200 58 C 196 78 198 96 204 110"),
        fill("#3a2013", "M 101 136 C 160 152 240 152 299 136 L 297 170 C 240 184 160 184 103 170 Z"), *[fill(GOLD, oval(x, y, 5)) for x, y in ((122, 157), (150, 163), (250, 163), (278, 157))],
        fill("#6d4425", "M 14 134 C 36 148 70 160 104 166 C 166 178 234 178 296 166 C 330 160 364 148 386 134 C 396 130 402 142 396 152 C 370 196 274 212 200 212 C 126 212 30 196 4 152 C -2 142 4 130 14 134 Z"),
        fill("#a06d3f", "M 14 130 C 36 144 70 157 104 163 C 166 175 234 175 296 163 C 330 157 364 144 386 130 C 396 126 400 134 396 142 C 364 186 274 200 200 200 C 126 200 36 186 4 142 C 0 134 4 126 14 130 Z"),
        line("#c08f5e", 4, "M 24 146 C 74 192 326 192 376 146"),
        *vit((200, 162), fill("#b98a1e", star(200, 162, 24, 0.5), "f"), fill("#ffe08a", star(200, 161, 17, 0.5), "f"), tourne=12, vite=2), eclat(212, 150, 20, "f"),
    ]),
    ("Viking", [
        ombre(198),
        fill("#cbbd9f", "M 92 142 C 48 140 10 108 18 28 C 20 16 32 16 36 28 C 44 66 78 86 118 92 Z", "m"),
        fill("#f3ead6", "M 92 130 C 52 128 18 100 24 32 C 26 24 32 24 34 32 C 42 72 76 92 114 98 Z", "m"),
        *[line("#a8987a", 5, d, "m") for d in ("M 24 76 C 34 78 42 74 48 66", "M 42 108 C 54 106 62 98 66 88")],
        fill("#7a4a2b", box(74, 94, 36, 48, 10, -14), "m"), fill(GOLD, oval(92, 118, 7), "m"),
        fill("#8a92a5", "M 76 176 C 68 92 130 44 200 44 C 270 44 332 92 324 176 C 254 158 146 158 76 176 Z"),
        fill("#b9c1d0", "M 76 176 C 68 92 130 44 200 44 C 160 66 140 112 138 166 C 114 168 94 171 76 176 Z"),
        fill("#646b7d", box(183, 42, 34, 124, 9)), fill("#d9dee8", box(188, 46, 8, 116, 4), "", 0.7),
        fill("#5e3620", "M 68 162 C 146 140 254 140 332 162 L 330 196 C 254 174 146 174 70 196 Z"), fill("#9a6238", "M 68 162 C 146 140 254 140 332 162 L 331 172 C 254 150 146 150 69 172 Z"),
        *[fill(GOLD, oval(x, 168 + abs(x - 200) ** 2 * 0.00115, 7)) for x in (92, 128, 164, 236, 272, 308)],
        fill("#646b7d", "M 186 160 L 214 160 L 211 214 C 208 222 192 222 189 214 Z", "f"), fill("#b9c1d0", "M 186 160 L 198 160 L 198 220 C 194 220 190 218 189 214 Z", "f"), fill(GOLD, oval(200, 168, 8)),
        eclat(24, 34, 20), eclat(376, 34, 20), eclat(152, 76, 22), eclat(200, 208, 14, "f"),
    ]),
    # Un bocal posé au sol, autour de toute la flamme : il ne saute pas avec elle.
    ("Astronaute", [
        fill("#6b7488", "M 74 350 C 120 326 280 326 326 350 L 326 366 L 74 366 Z", "bs"), fill("#2f3646", "M 88 352 C 130 334 270 334 312 352 L 312 366 L 88 366 Z", "bs"),
        fill("#bfe6ff", BOCAL, "bsl", 0.14),
        *vit((302, 72), line("#8d97ab", 7, "M 302 72 L 330 20", "s"), fill("#8f2a12", oval(332, 16, 15), "s"), fill(ORANGE, oval(332, 16, 12), "sl"), fill("#ffd0b8", oval(328, 12, 4), "slc"), tourne=9, vite=2.6),
        fill("#9fd8ff", BOCAL, "s", 0.13),
        fill("#eaf7ff", "M 300 330 C 344 296 360 252 356 204 C 372 262 352 316 312 346 Z", "sl", 0.3),
        line("#8fa3bd", 11, BOCAL, "so"), line("#e8f3fb", 6, BOCAL, "so"),
        *vit((200, 200), fill(WHITE, "M 66 150 C 82 102 114 70 152 56 C 120 88 98 124 88 172 C 74 174 62 166 66 150 Z", "sfl", 0.55), fill(WHITE, oval(74, 204, 8, 14, 6), "sfl", 0.5), tourne=4, vite=1.1),
        *vit((200, 200), fill(WHITE, "M 176 48 C 190 46 204 46 218 48 C 192 74 172 106 162 140 C 154 140 148 138 144 134 C 150 100 162 70 176 48 Z", "sfl", 0.16), tourne=16, vite=0.8),
        fill("#8d97ab", box(8, 184, 42, 88, 18), "ms"), fill("#eef1f7", box(11, 184, 34, 82, 16), "ms"), fill("#c23c1a", box(18, 204, 18, 44, 9), "ms"), *vit((26, 226), fill("#ff9a6a", box(21, 208, 11, 34, 5.5), "msl"), gonfle=0.1, vite=3),
        fill("#7c859a", "M 72 348 C 122 372 278 372 328 348 L 336 374 C 282 402 118 402 64 374 Z", "s"), fill("#e4e9f3", "M 72 344 C 122 368 278 368 328 344 L 334 364 C 280 391 120 391 66 364 Z", "s"),
        fill(WHITE, "M 72 344 C 122 368 278 368 328 344 L 329 350 C 279 374 121 374 71 350 Z", "s"), line(ORANGE, 5, "M 68 361 C 120 386 280 386 332 361", "s"),
        *[one for i, (x, y) in enumerate(((112, 365), (156, 372), (244, 372), (288, 365))) for one in [fill("#5b6276", oval(x, y, 7.5), "s"), *vit((x, y), fill("#7dffb0" if i % 2 else "#8fe3ff", oval(x, y, 5), "sl"), gonfle=0.25, vite=3.4, phase=i * 1.6)]],
        eclat(300, 92, 28, "sf"), eclat(104, 300, 18, "sf"),
    ]),
    ("Licorne", [
        *[l for axe, phase, c, clair, d in (((124, 172), 0, "#ff8fc7", "#ffd0e8", "M 96 190 C 60 150 74 104 118 98 C 100 122 112 146 134 156 Z"), ((150, 152), 0.8, "#9f8bff", "#dcd4ff", "M 128 164 C 90 128 104 78 152 74 C 136 100 146 124 168 138 Z"), ((276, 172), 1.6, "#8fe3ff", "#e0f8ff", "M 304 190 C 340 150 326 104 282 98 C 300 122 288 146 266 156 Z"), ((250, 152), 2.4, "#ffd98a", "#fff4d0", "M 272 164 C 310 128 296 78 248 74 C 264 100 254 124 232 138 Z"))
          for l in onde(*vit(axe, fill(c, d), fill(clair, move(path(d), 0, axe, (0, -4), 0.62), "l", 0.75), reflet(d, WHITE, 12, 3.2, 0.4, 70, "l", phase / 8, 0.75), tourne=7, vite=2, phase=phase), x=7, y=3, ky=0.05, vite=3, ancre=axe, loin=90)],
        *depasse(fill("#f7d774", "M 170 166 L 196 -8 C 198 -16 204 -16 206 -8 L 230 166 C 212 174 188 174 170 166 Z", "l"),
        fill("#fff3bf", "M 170 166 L 196 -8 C 198 -14 201 -15 202 -12 L 192 171 C 184 170 176 169 170 166 Z", "l"),
        *[line("#d79a2b", 5, f"M {201-w} {y+9} Q 200 {y+10} {200+w} {y-7}") for y, w in ((140, 25), (106, 20), (72, 15), (40, 10), (12, 6))]),
        # Une magie qui monte le long de la corne, et s'échappe de sa pointe.
        pluie("M 168 160 L 190 -20 L 210 -20 L 232 160 Z", [("#ffc9e6", 1, 1, 1), ("#c9f3ff", 1, 1, 1), ("#fff2c2", 1, 1, 1), ("#d9ccff", 1, 1, 1)], 11, 2.4, ((200, 150), (200, 60), (200, -46)), (2, 11, 0.45, 1), "l", ecart=(44, 26, 0.1), voix=(0.15, 0.3), vague=10, forme=1, une=True),
        poussiere(200, 60, 110, 70, 5, 13, 2.2, "l", ("#ffc9e6", "#c9f3ff", "#fff2c2"), 12),
    ]),
    ("Samouraï", [
        ombre(200),
        *onde(fill("#5e0c18", "M 74 176 C 46 190 28 214 20 246 L 84 232 C 90 214 98 202 110 192 Z", "m"), fill("#9c1c2e", "M 78 182 C 54 194 38 212 30 236 L 80 225 C 86 210 94 200 104 192 Z", "m"), *[line("#e8ae3a", 4.5, d, "m") for d in ("M 34 222 C 48 208 68 198 92 194", "M 24 242 C 42 232 64 226 86 224")], x=2, y=6, kx=0.04, vite=2.4, ancre=(104, 190), loin=90),
        fill("#15171f", "M 72 176 C 66 90 132 46 200 46 C 268 46 334 90 328 176 C 254 156 146 156 72 176 Z"), fill("#2b2f3d", "M 79 168 C 78 96 138 54 200 54 C 262 54 322 96 321 168 C 250 149 150 149 79 168 Z"), fill("#434960", "M 79 168 C 78 96 138 54 200 54 C 160 72 138 114 136 156 C 114 159 94 163 79 168 Z"),
        *[line("#5b6279", 4, f"M {x} 162 Q {x+(200-x)*0.35} 92 200 50") for x in (106, 154, 246, 294)], *[fill(GOLD, oval(x, y, 3.4), "l") for x, y in ((112, 128), (160, 112), (240, 112), (288, 128))], reflet("M 79 168 C 78 96 138 54 200 54 C 262 54 322 96 321 168 C 250 149 150 149 79 168 Z", "#c9d6ff", 20, 5, 0.3, 20, "l", alpha=0.4), fill("#b47a18", oval(200, 47, 17, 10)), fill("#ffd15c", oval(200, 45, 13, 7), "l"),
        fill("#8c1524", "M 52 182 C 132 142 268 142 348 182 L 340 206 C 262 172 138 172 60 206 Z"), fill("#d8344a", "M 52 182 C 132 142 268 142 348 182 L 345 191 C 264 154 136 154 55 191 Z"), lueur("M 58 198 C 136 166 264 166 342 198", "#ffcf5a", 6, 3.6, 0.3),
        *depasse(fill("#b47a18", "M 190 146 C 122 128 80 74 76 -10 C 108 54 146 90 194 108 Z", "m"), fill("#ffc23e", "M 190 138 C 130 120 92 76 80 10 C 112 64 148 96 194 110 Z", "m"), fill("#ffe79a", "M 192 118 C 146 102 104 60 84 24 C 112 66 150 96 194 110 Z", "ml")),
        reflet("M 190 138 C 130 120 92 76 80 10 C 112 64 148 96 194 110 Z", WHITE, 20, 3.4, 0.4, 20, "l", 0, 0.9), reflet("M 210 138 C 270 120 308 76 320 10 C 288 64 252 96 206 110 Z", WHITE, 20, 3.4, 0.4, -20 + 180, "l", 0.35, 0.9),
        fill("#b47a18", oval(200, 126, 32), "f"), fill("#ffd15c", oval(200, 125, 27), "f"), *vit((200, 125), *[line("#b47a18", 3, [*move([200, 103], a, (200, 125)), *move([200, 97, 200, 97, 200, 97], a, (200, 125))], "f") for a in range(0, 360, 30)], spin=0.5), fill("#8c1020", oval(200, 125, 17), "f"), *vit((200, 125), fill("#ff3a4e", oval(200, 125, 13.5), "lf"), gonfle=0.1, vite=3), fill("#ffc4c4", oval(195, 119, 4.6, 3.4), "lf", 0.9),
        *[eclat(x, y, r) for x, y, r in ((82, 4, 26), (318, 4, 26), (150, 74, 20))],
        # Des pétales de cerisier, que le vent emporte.
        pluie("M 60 0 L 340 0 L 340 190 L 60 190 Z", [("#ffb0cc", 1, 1, 1), ("#ffd6e4", 1, 1, 1), ("#ff8fb4", 1, 1, 1)], 9, 4.2, ((90, -6), (220, 60), (300, 190)), (2, 7.5, 0.3, 4), "", ecart=(120, 70, 0.3), pointe=1.2, vague=20, une=True, fond=True),
    ]),
    ("Glacier", [
        fill("#2a62a8", "M 112 126 L 100 60 L 140 106 L 166 34 L 200 98 L 234 34 L 260 106 L 300 60 L 288 126 Z", "b"), fill("#4f9fe0", "M 116 126 L 104 72 L 142 114 L 166 46 L 196 106 L 186 126 Z", "b"),
        fill("#2f7cc4", "M 94 184 L 58 64 L 126 122 L 146 18 L 178 104 L 200 -24 L 222 104 L 254 18 L 274 122 L 342 64 L 306 184 C 240 199 160 199 94 184 Z"),
        # Chaque cristal a quatre faces, qui prennent la lumière à leur tour.
        *[l for x, y, a, b, c in ((66, 80, 98, 116, 120), (146, 34, 122, 150, 176), (200, -8, 170, 200, 230), (254, 34, 224, 250, 278), (334, 80, 280, 284, 302)) for l in (
            fill("#dff7ff", f"M {x} {y} L {a} 180 L {(a + b) / 2} 184 Z", "l"), fill("#9fdcff", f"M {x} {y} L {(a + b) / 2} 184 L {b} 186 Z", "l"), fill("#6cc0f8", f"M {x} {y} L {b} 186 L {(b + c) / 2} 184 Z", "l"), fill("#4a9ce8", f"M {x} {y} L {(b + c) / 2} 184 L {c} 180 Z", "l"),
            fill("#f4feff", f"M {x} {y} L {(a + b) / 2} 184 L {b} 186 Z", "lc", 0.8), fill("#c4d4ff", f"M {x} {y} L {(b + c) / 2} 184 L {c} 180 Z", "lc", 0.5), line(WHITE, 2.4, f"M {x} {y + 5} L {b} 184", "l"))],
        *[reflet(f"M {x} {y} L {a} 180 L {c} 180 Z", WHITE, 15, 3.8, 0.28, 65, "l", r, 0.85) for x, y, a, c, r in ((66, 80, 98, 120, 0), (146, 34, 122, 176, 0.12), (200, -8, 170, 230, 0.24), (254, 34, 224, 278, 0.36), (334, 80, 280, 302, 0.48))],
        fill("#2f7cc4", "M 92 176 C 160 192 240 192 308 176 L 304 198 C 240 212 160 212 96 198 Z"), fill("#e6f9ff", "M 98 181 C 160 195 240 195 302 181 L 300 190 C 240 203 160 203 100 190 Z", "l"), lueur("M 98 187 C 160 200 240 200 302 187", "#7fd0ff", 7, 2.8, 0.3),
        *[eclat(x, y, r) for x, y, r in ((146, 34, 26), (200, -6, 32), (254, 36, 24), (66, 80, 22), (334, 80, 22))],
        # Un souffle froid : des flocons qui tombent doucement tout autour.
        pluie("M 50 -20 L 350 -20 L 350 180 L 50 180 Z", [(WHITE, 1, 1, 1), ("#cfefff", 1, 1, 1)], 13, 3.6, ((200, -30), (206, 80), (194, 190)), (1, 5, 0.3, 2), "l", ecart=(150, 170, 0.15), vague=12, une=True, fond=True), poussiere(200, 70, 150, 80, 5, 14, 2.4, "l", (WHITE, "#d6f4ff"), -14),
    ]),
    ("Soleil", [
        # Une couronne solaire : trois rangs de flammes qui ondulent, du rouge à l'or.
        *[l for c, r, large, long, pas, v in (("#e8440c", 126, 17, 92, 15.6, 3.1), ("#ff8a1f", 126, 14, 72, 15.6, 3.7), ("#ffd34f", 124, 9, 50, 15.6, 4.3)) for i in range(-5, 6) for a in (i * pas,) for x, y in ((200 + r * math.sin(math.radians(a)), 186 - r * math.cos(math.radians(a))),)
          for l in onde(*vit((x, y), fill(c, move(path(f"M {-large} 8 C {-large} {-long * 0.4} {large * 0.5} {-long * 0.5} 0 {-long} C {large * 1.3} {-long * 0.6} {large} {-long * 0.3} {large} 8 Z"), a, (0, 0), (x, y), 1 if i % 2 else 0.84), "bl"), gonfle=0.06, vite=v, phase=i * 1.7), x=9, y=5, kx=0.05, ky=0.05, vite=v + 1, ancre=(200, 186), loin=230)],
        line("#e88a12", 19, "M 66 196 C 58 20 342 20 334 196", "bl"), line("#ffd34f", 12, "M 66 196 C 58 20 342 20 334 196", "bl"), line("#fff6d0", 4, "M 66 196 C 58 20 342 20 334 196", "bl"), lueur("M 66 196 C 58 20 342 20 334 196", "#fff6d0", 15, 2.6, 0.35, "bl"),
        fill("#a8620c", "M 104 182 L 96 124 L 142 150 L 200 92 L 258 150 L 304 124 L 296 182 C 240 196 160 196 104 182 Z"),
        fill("#ffc23a", "M 112 174 L 107 142 L 146 163 L 200 110 L 254 163 L 293 142 L 288 174 C 240 185 160 185 112 174 Z", "l"), fill("#ffe79a", "M 112 174 L 107 142 L 146 163 L 200 110 L 200 120 L 148 173 L 118 158 L 120 176 Z", "l"),
        reflet("M 112 174 L 107 142 L 146 163 L 200 110 L 254 163 L 293 142 L 288 174 C 240 185 160 185 112 174 Z", WHITE, 20, 3.4, 0.35, 20, "l", alpha=0.85), *[fill(c, oval(x, y, r), "l") for x, y in ((126, 168), (274, 168)) for c, r in (("#a8300c", 7), ("#ff7a2a", 5))],
        *[fill(c, oval(x, y, r), "l") for x, y in ((97, 124), (200, 92), (303, 124)) for c, r in (("#a8620c", 9), ("#fff2b0", 6.5))],
        *vit((200, 156), *[fill("#ff7a1f", move(path("M -4 -14 L 0 -25 L 4 -14 Z"), i * 45, (0, 0), (200, 156)), "lf") for i in range(8)], spin=0.8), fill("#fff6d8", oval(200, 156, 15), "lf"), *vit((200, 156), fill("#ff5a14", oval(200, 156, 10.5), "lf"), gonfle=0.14, vite=3), fill("#ffd9a0", oval(196.5, 152, 3.4), "lf"),
        braises(200, 90, 130, 130, 11, 4, 2.2, "l", ("#fff2c2", "#ffd34f", "#ff9a2e")),
    ]),
    ("Dragon", [
        # Les pointes des cornes brûlent.
        brasier(29, 48, 11, 78, 15, 13, 0.75, "mbl", penche=4), braises(29, 20, 14, 80, 5, 3.2, 1.5, "mbl"),
        fill("#2a1048", "M 86 196 C 40 170 6 112 22 36 C 26 26 34 28 36 38 C 46 88 92 104 146 128 Z", "mb"),
        fill("#6a32b8", "M 86 190 C 44 160 16 108 28 42 C 36 96 82 124 134 144 Z", "mb"), fill("#a468f0", "M 46 138 C 28 110 22 78 28 42 C 34 84 54 108 84 122 Z", "mbl", 0.8),
        *[line("#2a1048", 6, d, "mb") for d in ("M 25 104 C 40 106 54 100 62 92", "M 42 140 C 58 138 72 128 80 114", "M 66 170 C 82 164 96 152 104 132")], *[line("#d0a4ff", 2.2, d, "mbl") for d in ("M 26 99 C 40 101 52 96 59 89", "M 42 135 C 57 133 70 124 77 111", "M 66 165 C 81 159 94 148 101 129")],
        fill("#2a1048", "M 88 182 C 106 116 148 84 200 80 C 252 84 294 116 312 182 C 250 160 150 160 88 182 Z"), fill("#4d2380", "M 96 174 C 114 122 152 94 200 90 C 248 94 286 122 304 174 C 248 154 152 154 96 174 Z"),
        *[l for x, y in ((118, 150), (134, 158), (132, 134), (268, 134), (266, 158), (282, 150)) for l in (fill("#6a32b8", oval(x, y, 9, 7)), fill("#b98aff", oval(x - 1, y - 2, 5, 3), "lc", 0.8))],
        fill("#2a1048", "M 130 168 L 138 84 L 171 120 L 200 34 L 229 120 L 262 84 L 270 168 C 226 160 174 160 130 168 Z"), fill("#7e3fd0", "M 138 160 L 145 102 L 173 133 L 200 56 L 227 133 L 255 102 L 262 160 C 226 153 174 153 138 160 Z"),
        fill("#b27cff", "M 200 56 L 200 155 C 176 155 156 157 138 160 L 145 102 L 173 133 Z", "l", 0.7), reflet("M 138 160 L 145 102 L 173 133 L 200 56 L 227 133 L 255 102 L 262 160 C 226 153 174 153 138 160 Z", "#f0dcff", 18, 3.8, 0.35, 20, "l", alpha=0.75),
        # Un œil de feu veille au milieu du front.
        fill("#2a1048", oval(200, 130, 19, 31), "f"), fill("#ffb52e", oval(200, 130, 14.5, 26), "lf"), pluie(oval(200, 130, 14, 25.5), FEU, 9, 0.9, ((200, 156), (200, 138), (200, 106)), (4, 10, 0.35, 1), "lf", dedans=True, ecart=(9, 4, 0.1), pointe=1.2, vague=3), *bat(200, fill("#1a0608", "M 200 108 C 207 122 207 138 200 152 C 193 138 193 122 200 108 Z", "f"), force=0.55, vite=1.9), fill(WHITE, oval(194, 116, 3.4, 5, 20), "lf", 0.9),
        lueur("M 92 178 C 150 158 250 158 308 178", "#ff9ae6", 6, 3.2, 0.3),
    ]),
    ("Béret", [
        ombre(186),
        fill("#7c1220", "M 82 176 C 40 168 34 112 92 82 C 160 46 286 52 334 96 C 364 126 344 166 312 176 C 240 160 156 160 82 176 Z"),
        fill("#c62a3d", "M 82 170 C 44 158 42 112 96 84 C 160 52 272 54 322 92 C 260 78 160 92 118 164 Z"),
        *vit((208, 62), line("#7c1220", 10, "M 208 62 C 206 50 210 42 218 34"), tourne=20, vite=3),
        fill("#5a0c16", "M 80 168 C 156 148 244 148 316 168 L 314 186 C 244 168 156 168 82 186 Z"),
    ]),
    ("Canotier", [
        ombre(196),
        fill("#d9ab52", "M 106 164 L 112 84 C 116 70 284 70 288 84 L 294 164 Z"), fill("#f2d083", "M 106 164 L 112 84 C 114 76 140 73 162 72 L 158 168 Z"), fill("#e6bd66", oval(200, 82, 88, 13)),
        *[line("#c4933c", 3, f"M {114 - i * 1.6} {100 + i * 16} C 160 {112 + i * 16} 240 {112 + i * 16} {286 + i * 1.6} {100 + i * 16}") for i in range(2)],
        fill("#24407e", "M 110 126 C 160 140 240 140 290 126 L 294 164 C 240 178 160 178 106 164 Z"), fill("#3f66b8", "M 110 126 C 160 140 240 140 290 126 L 291 138 C 240 152 160 152 109 138 Z"),
        fill("#c4933c", "M 40 174 C 44 158 80 156 108 160 C 166 172 234 172 292 160 C 320 156 356 158 360 174 C 350 198 266 206 200 206 C 134 206 50 198 40 174 Z"),
        fill("#f2d083", "M 40 171 C 44 155 80 153 108 158 C 166 170 234 170 292 158 C 320 153 356 155 360 171 C 344 188 262 195 200 195 C 138 195 56 188 40 171 Z"), line("#d9ab52", 4, "M 58 174 C 118 190 282 190 342 174"),
        *vit((288, 150), fill("#24407e", "M 280 140 L 296 144 L 344 200 L 326 202 L 318 214 Z"), fill("#3f66b8", "M 282 134 L 298 136 L 362 176 L 348 184 L 346 196 Z"), tourne=8, vite=2.4),
    ]),
    ("Sombrero", [
        ombre(204),
        fill("#b8862e", "M 128 164 C 132 100 156 26 200 22 C 244 26 268 100 272 164 Z"), fill("#e8bc5a", "M 128 164 C 132 100 156 26 200 22 C 176 60 170 116 172 168 Z"),
        *[line(c, 9, f"M {a} {y} C {a + 26} {y + 10} {374 - a} {y + 10} {400 - a} {y}") for a, y, c in ((130, 142, "#c62a3d"), (133, 126, "#1f8a78"), (137, 110, "#c62a3d"))],
        fill("#8f6418", "M 2 142 C 14 112 34 128 62 146 C 124 180 276 180 338 146 C 366 128 386 112 398 142 C 390 192 290 216 200 216 C 110 216 10 192 2 142 Z"),
        fill("#e8bc5a", "M 6 138 C 16 114 36 128 62 142 C 124 174 276 174 338 142 C 364 128 384 114 394 138 C 376 182 284 203 200 203 C 116 203 24 182 6 138 Z"),
        line("#c62a3d", 6, "M 18 148 C 66 204 334 204 382 148"), *[one for a in (math.radians(v) for v in range(-75, 76, 25)) for one in vit((200 + 178 * math.sin(a), 138 + 58 * math.cos(a)), line("#f4f1ea", 2.5, f"M {200 + 178 * math.sin(a)} {144 + 58 * math.cos(a)} L {200 + 178 * math.sin(a)} {156 + 58 * math.cos(a)}"), fill(CREAM, oval(200 + 178 * math.sin(a), 158 + 58 * math.cos(a), 7.5)), tourne=22, vite=2.8, phase=a)],
    ]),
    ("Chantier", [
        ombre(196),
        fill("#e0a012", "M 80 172 C 78 92 134 52 200 52 C 266 52 322 92 320 172 Z"), fill("#ffd034", "M 80 172 C 78 92 134 52 200 52 C 160 72 134 112 132 172 Z"),
        fill("#c98a08", box(180, 40, 40, 126, 16)), fill("#ffe07a", box(185, 42, 12, 118, 6)), line("#c98a08", 6, "M 128 164 C 128 120 140 92 156 74"), line("#c98a08", 6, "M 272 164 C 272 120 260 92 244 74"),
        fill("#c98a08", "M 58 174 C 60 160 76 156 92 158 C 160 168 240 168 308 158 C 324 156 340 160 342 174 C 340 196 270 204 200 204 C 130 204 60 196 58 174 Z"), fill("#ffd034", "M 58 171 C 60 157 76 153 92 155 C 160 165 240 165 308 155 C 324 153 340 157 342 171 C 330 186 268 193 200 193 C 132 193 70 186 58 171 Z"),
        fill("#fff6d8", oval(200, 120, 24), "f"), fill("#ffe07a", oval(200, 120, 16), "lcf"),
    ]),
    ("Fez", [
        fill("#1a0a10", oval(200, 178, 92, 13), "fn", 0.26),
        fill("#8c1524", "M 118 172 L 138 56 C 142 44 258 44 262 56 L 282 172 C 240 186 160 186 118 172 Z"), fill("#d0364a", "M 118 172 L 138 56 C 140 50 164 47 184 47 L 174 181 C 152 180 132 177 118 172 Z"), fill("#a81f33", oval(200, 56, 62, 11)),
        line("#e9a92c", 5, "M 200 54 C 240 46 286 58 292 92"), *vit((292, 90), fill("#e9a92c", "M 284 90 L 300 90 L 306 132 L 280 132 Z"), line("#b47a18", 3, "M 288 104 L 287 130"), line("#b47a18", 3, "M 297 104 L 299 130"), fill("#ffd977", oval(292, 90, 9)), tourne=16, vite=2.6),
    ]),
    # Il flotte et bat de l'aile.
    ("Canard", vit((208, 176),
        fill("#d98a08", "M 128 158 C 126 184 162 194 206 192 C 254 190 292 172 296 128 C 280 138 262 134 250 128 C 214 120 134 122 128 158 Z"), fill("#ffcf33", "M 128 154 C 126 178 160 186 204 184 C 250 182 288 166 296 124 C 280 136 262 132 250 124 C 214 116 134 118 128 154 Z"),
        fill("#ffcf33", oval(158, 92, 44, 42)), fill("#ffe68a", oval(146, 78, 20, 15, -25)), fill("#ff7a1f", "M 120 92 C 100 88 86 96 82 106 C 98 114 116 112 128 106 Z"), line("#c9500a", 3, "M 86 105 C 100 106 112 104 124 100"),
        fill(INK, oval(144, 88, 7.5, 9)), fill(WHITE, oval(141, 84, 2.8)), line("#ffcf33", 6, "M 158 52 C 160 42 168 36 178 36"), tourne=3, dy=4, vite=2.2) + vit((192, 148),
        fill("#e8a818", "M 190 148 C 204 132 242 132 262 144 C 250 168 210 172 190 148 Z"), tourne=13, dy=4, vite=2.2)),
    ("Antennes", [
        *vit((138, 150), line("#2f8a78", 9, "M 138 150 C 128 110 112 74 86 50", "mb"), line("#2f8a78", 9, "M 138 150 C 128 110 112 74 86 50", "m"),
             fill("#1f6d5e", oval(82, 44, 21), "m"), fill("#7dffb0", oval(82, 44, 17), "ml"), fill(WHITE, oval(76, 37, 5), "mc", 0.8), tourne=9, vite=2.8),
        fill("#1f6d5e", "M 92 176 C 130 134 270 134 308 176 C 306 186 298 188 292 184 C 250 152 150 152 108 184 C 102 188 94 186 92 176 Z"),
    ]),
    ("Oreilles de lapin", [
        *vit((140, 160), fill("#d9d2c4", "M 118 168 C 82 116 74 24 104 -14 C 114 -26 130 -20 138 -4 C 154 34 162 104 164 150 Z", "b"), fill("#fffaf0", "M 124 164 C 92 112 86 30 108 -4 C 116 -14 126 -10 132 2 C 146 38 154 104 156 148 Z", "b"), fill(PINK, "M 126 140 C 106 98 104 42 114 16 C 122 8 128 24 132 40 C 142 78 146 110 146 134 Z", "bf"), tourne=5, vite=2),
        *vit((260, 156), fill("#d9d2c4", "M 282 168 C 306 124 318 84 312 58 C 326 74 344 92 362 92 C 380 88 376 66 366 50 C 342 14 300 -8 276 14 C 254 40 240 104 236 150 Z", "b"), fill("#fffaf0", "M 278 160 C 298 116 306 80 298 42 C 318 56 338 78 360 82 C 366 74 358 52 346 42 C 324 18 296 6 280 22 C 262 46 248 108 244 146 Z", "b"), fill(PINK, "M 264 140 C 278 104 286 70 282 40 C 270 60 256 104 252 138 Z", "bf"), tourne=7, vite=2, phase=1.3),
        line("#fffaf0", 13, "M 78 188 C 114 142 286 142 322 188"), line("#d9d2c4", 4, "M 84 192 C 120 150 280 150 316 192"),
    ]),
    ("Bois de cerf", [
        *vit((140, 160), *[line(c, w, d, "mb") for c, w in (("#5a3517", 19), ("#a0703c", 11)) for d in ("M 142 158 C 128 120 96 108 74 70 C 66 54 64 34 68 14", "M 102 106 C 78 108 56 98 42 78", "M 78 76 C 92 62 100 44 100 24", "M 126 128 C 132 108 134 92 130 76")], tourne=2.5, vite=1.5),
        *vit((194, 150), fill("#5da36a", oval(176, 148, 18, 9, -20)), tourne=14, vite=2.4), *vit((206, 150), fill("#3f7d4c", oval(224, 148, 18, 9, 20)), tourne=14, vite=2.4, phase=2), *[fill("#d8323a", oval(x, y, 9)) for x, y in ((192, 150), (208, 146), (202, 160))], fill(WHITE, oval(205, 143, 2.6)),
    ]),
    ("Champignon", [
        ombre(198),
        fill("#a81f2b", "M 44 170 C 38 88 116 26 200 26 C 284 26 362 88 356 170 C 352 190 280 200 200 200 C 120 200 48 190 44 170 Z"), fill("#e23a40", "M 44 166 C 40 88 116 28 200 28 C 280 28 352 84 356 160 C 320 178 90 184 44 166 Z"),
        *[one for x, y, rx, ry, a in ((202, 74, 34, 26, 0), (112, 106, 22, 25, 30), (292, 112, 22, 26, -30), (166, 142, 18, 15, 0), (244, 148, 15, 12, 0), (70, 154, 11, 15, 20), (332, 158, 9, 13, -20)) for one in vit((x, y), fill("#fff6e8", oval(x, y, rx, ry, a)), gonfle=0.1, vite=2, phase=x / 50)],
        *[fill("#ffe9b8", oval(x, y, q), "lr", 0.8) for x, y, q in ((70, 60, 5), (150, 20, 4), (262, 14, 5), (338, 66, 4), (206, 10, 3.5))],
        fill("#f0dfc4", "M 52 180 C 120 160 280 160 348 180 C 330 196 270 201 200 201 C 130 201 70 196 52 180 Z"), *[line("#d0b890", 3, f"M {x} {171 + abs(x - 200) * 0.03} L {200 + (x - 200) * 1.05} {198 - abs(x - 200) * 0.05}") for x in range(84, 330, 26)],
    ]),
    ("Mortier", [
        ombre(190),
        fill("#17181d", "M 96 118 L 304 118 L 308 178 C 250 196 150 196 92 178 Z"), fill("#363945", "M 96 118 L 150 118 L 148 188 C 128 186 108 183 92 178 Z"),
        fill("#17181d", "M 200 146 L 30 96 L 200 40 L 370 96 Z"), fill("#363945", "M 200 138 L 34 92 L 200 36 L 366 92 Z"), line("#5a5f70", 3, "M 48 92 L 200 42 L 352 92"),
        line(GOLD, 5, "M 200 86 C 250 84 300 92 330 108"), *vit((330, 108), line(GOLD, 5, "M 330 108 L 332 152"), fill(GOLD, "M 324 148 L 340 148 L 346 190 L 318 190 Z"), fill(GOLD, oval(332, 148, 9)), tourne=15, vite=2.4), fill(GOLD, oval(200, 86, 9, 5)),
    ]),
    ("Diadème", [
        line("#9fb6d8", 12, "M 74 190 C 104 132 296 132 326 190"), line("#eef4ff", 5, "M 78 186 C 108 130 292 130 322 186"),
        fill("#9fb6d8", "M 124 154 C 146 146 254 146 276 154 L 262 108 L 240 136 L 200 70 L 160 136 L 138 108 Z"), fill("#eef4ff", "M 134 146 L 144 124 L 164 142 L 200 86 L 200 144 C 176 143 152 144 134 146 Z", "", 0.8),
        fill("#e0365a", "M 200 96 L 214 116 L 200 138 L 186 116 Z", "l"), fill("#ff9ab5", "M 200 96 L 200 138 L 186 116 Z", "lc"), fill("#5ad0ff", oval(150, 138, 6), "lc"), fill("#5ad0ff", oval(250, 138, 6), "lc"), *[fill(WHITE, oval(x, y, 6)) for x, y in ((138, 106), (200, 68), (262, 106))],
        fill(WHITE, star(232, 72, 13, 0.3, points=4), "lcd"),
    ]),
    ("Orage", [
        # La pluie, puis de vrais éclairs, qui changent de chemin à chaque coup.
        pluie("M 80 120 L 320 120 L 320 250 L 80 250 Z", [("#6fc3f5", 1, 1, 1), ("#b8e6ff", 1, 1, 1)], 20, 0.75, ((206, 108), (202, 170), (196, 246)), (2.2, 3.4, 0.2, 2), "l", ecart=(104, 110, 0.1), pointe=-4.5, elan=1.3, une=True),
        foudre(150, 112, 122, 232, 2.3, 0.3, 17, 7, 7), foudre(140, 160, 168, 212, 2.3, 0.24, 10, 4, 3.4, 0.0), foudre(262, 112, 284, 226, 3.1, 0.26, 17, 7, 7, 0.45), foudre(272, 162, 246, 208, 3.1, 0.2, 10, 4, 3.4, 0.45), foudre(206, 112, 200, 178, 4.3, 0.16, 12, 5, 5, 0.7, couleur="#a8b8ff", coeur=WHITE),
        *onde(*[fill("#252b45", oval(x, y, rx, ry), "d") for x, y, rx, ry in ((112, 84, 59, 43), (184, 56, 69, 55), (266, 66, 63, 49), (314, 92, 47, 35), (210, 99, 113, 34))],
        *[fill("#4a5480", oval(x, y, rx, ry), "d") for x, y, rx, ry in ((112, 82, 54, 37), (184, 54, 64, 49), (266, 64, 58, 43), (314, 90, 42, 29), (210, 94, 108, 28))],
        *[fill("#6e7ab0", oval(x, y, rx, ry), "d") for x, y, rx, ry in ((106, 74, 44, 28), (178, 42, 52, 36), (262, 52, 46, 32), (312, 82, 30, 20))], *[fill("#98a4d6", oval(x, y, rx, ry), "d") for x, y, rx, ry in ((98, 66, 28, 16), (168, 32, 34, 21), (254, 42, 29, 18), (308, 76, 18, 11))], *[fill("#c8d2f4", oval(x, y, rx, ry), "d", 0.9) for x, y, rx, ry in ((92, 60, 14, 7), (158, 23, 18, 9), (246, 34, 15, 8))], x=3, y=3, kx=0.03, ky=0.02, vite=1.4),
        # Le nuage s'allume du dedans quand la foudre gronde.
        *[vive(oval(x, y, rx, ry), "reflet", [("#fff2b0", 0.5, 0, 4000)], [v, p, 0, r], "ld") for x, y, rx, ry, v, p, r in ((140, 76, 48, 32, 2.3, 0.1, 0.96), (268, 72, 46, 31, 3.1, 0.08, 0.42), (200, 60, 42, 32, 4.3, 0.06, 0.68))],
        foudre(104, 78, 178, 52, 3.7, 0.2, 9, 5, 4, 0.2, couleur="#a8c4ff", coeur=WHITE), foudre(226, 56, 300, 84, 2.9, 0.2, 9, 5, 4, 0.6, couleur="#a8c4ff", coeur=WHITE),
    ]),
    ("Planète", [
        line("#7a52d8", 17, demi(205, 80, 124, 34, -8), "bld"), line("#b58bff", 12, demi(205, 80, 124, 34, -8), "bld"), line("#ffe0a8", 5, demi(205, 80, 112, 27, -8), "bld"),
        fill("#a8471c", oval(204, 78, 66), "d"), fill("#ff9d4d", oval(200, 74, 60), "ld"), fill("#ffc98a", "M 144 58 C 176 48 224 50 254 62 C 250 50 244 40 236 32 C 210 18 170 18 152 40 Z", "ld", 0.8), fill("#d9662a", "M 142 84 C 174 74 228 78 260 90 C 256 100 252 106 246 112 C 216 100 172 98 148 104 Z", "ld", 0.85), fill("#fff2d8", oval(176, 44, 12, 7, -30), "ld", 0.8),
        line("#7a52d8", 17, demi(205, 80, 124, -34, -8), "ld"), line("#b58bff", 12, demi(205, 80, 124, -34, -8), "ld"), line("#ffe0a8", 5, demi(205, 80, 112, -27, -8), "ld"),
        # Une comète et sa poussière font le tour de l'anneau, devant puis derrière.
        *[lueur(souple([(205 + math.cos(a) * 124 * math.cos(math.radians(-8)) - math.sin(a) * 34 * math.sin(math.radians(-8)), 80 + math.cos(a) * 124 * math.sin(math.radians(-8)) + math.sin(a) * 34 * math.cos(math.radians(-8))) for a in (math.radians(g + i * 15) for i in range(13))]), c, 13, 3.4, 0.45, f + "ld3", retard=r, part=0.5) for g, f, r in ((0, "", 0), (180, "b", 0.5)) for c, r in (("#9fe8ff", r), ("#ffe08a", (r + 0.5) % 1))],
        *onde(fill("#8ff0c0", oval(98, 34, 12), "ld"), fill("#d9ffe8", oval(94, 30, 4.6), "ld"), x=14, y=9, vite=1.1), poussiere(200, 76, 150, 86, 9, 15, 2.6, "ld", (WHITE, "#ffe9a8", "#d9c8ff"), 6),
    ]),
    # Les quatre suivants ne se gagnent qu'en saison (voir SAISONS).
    ("Chapka", [
        ombre(200),
        *vit((70, 170),
            fill("#6b4a35", "M 40 150 C 22 190 24 262 46 300 C 58 318 86 316 94 298 C 106 260 104 200 98 160 Z"), fill("#8a634a", "M 48 158 C 34 196 36 252 54 288 C 62 300 76 298 80 286 C 90 250 88 200 84 162 Z"),
            *[line("#a87e62", 4, f"M {x} {y} L {x - 5} {y + 16}") for x, y in ((56, 196), (74, 214), (58, 238), (76, 256), (64, 272))], tourne=2.5, vite=1.6),
        *vit((330, 170),
            fill("#6b4a35", "M 360 150 C 378 190 376 262 354 300 C 342 318 314 316 306 298 C 294 260 296 200 302 160 Z"), fill("#8a634a", "M 352 158 C 366 196 364 252 346 288 C 338 300 324 298 320 286 C 310 250 312 200 316 162 Z"),
            *[line("#a87e62", 4, f"M {x} {y} L {x + 5} {y + 16}") for x, y in ((344, 196), (326, 214), (342, 238), (324, 256), (336, 272))], tourne=-2.5, vite=1.6),
        fill("#23467a", "M 72 150 C 66 70 130 22 200 22 C 270 22 334 70 328 150 Z"), fill("#33609f", "M 72 150 C 66 70 130 22 200 22 C 150 44 122 92 120 150 Z"), line("#1a3560", 4, "M 200 24 C 198 60 198 96 200 120"),
        *[fill("#6b4a35", oval(x, 150 + 9 * math.sin(math.pi * i / 10), 27, 40)) for i, x in enumerate(range(62, 339, 27))],
        *[fill("#8a634a", oval(x, 142 + 9 * math.sin(math.pi * i / 10), 21, 30)) for i, x in enumerate(range(62, 339, 27))],
        *[line("#a87e62", 4, f"M {x} {y} L {x + (x - 200) * 0.05} {y + 17}") for x, y in ((78, 130), (104, 146), (130, 128), (158, 148), (246, 146), (272, 130), (300, 146), (324, 128))],
        fill("#2a7fc0", oval(200, 140, 25), "f"), fill("#8fd0f7", oval(200, 137, 23), "f"), *[line(WHITE, 5, move(path("M -15 0 L 15 0"), a, (0, 0), (200, 137)), "f") for a in (30, 90, 150)],
        *[fill(WHITE, oval(x, y, q), "ld") for x, y, q in ((28, 96, 5), (374, 70, 6), (352, 118, 4), (46, 44, 4))], eclat(200, 134, 22, "f"),
    ]),
    ("Nid", [
        ombre(196),
        *vit((200, 120), fill("#e9b93a", oval(200, 86, 46, 52)), fill("#ffd75e", oval(196, 74, 42, 40)), fill("#ffd75e", "M 190 38 C 184 24 192 16 200 24 C 204 12 216 16 210 38 Z"),
             *[fill(INK, oval(x, 70, 5.5), "f") for x in (182, 214)], *[fill(WHITE, oval(x, 68, 2), "f") for x in (180, 212)], fill("#ff8a3a", "M 190 80 L 208 80 L 199 94 Z", "f"), *[fill("#ffa98a", oval(x, 84, 6, 4), "f", 0.8) for x in (172, 224)], dy=5, tourne=4, vite=2.6),
        fill("#7fc6d8", oval(122, 110, 27, 34, -16)), fill("#a8e0ec", oval(118, 104, 19, 25, -16)), *[fill("#4f93a8", oval(x, y, 3.4)) for x, y in ((112, 96), (128, 104), (118, 116))],
        fill("#f0b3c6", oval(278, 110, 27, 34, 16)), fill("#ffd0de", oval(274, 104, 19, 25, 16)), *[fill("#c97a94", oval(x, y, 3.4)) for x, y in ((268, 94), (284, 104), (272, 114))],
        fill("#6d4a2a", "M 62 138 C 110 120 290 120 338 138 C 346 172 306 204 200 204 C 94 204 54 172 62 138 Z"), fill("#8d6338", "M 66 138 C 112 124 288 124 334 138 C 326 164 280 182 200 182 C 120 182 74 164 66 138 Z"),
        *[line(c, 5, d) for c, d in (("#b98a52", "M 50 142 C 110 164 200 150 262 170"), ("#54381e", "M 80 172 C 140 160 240 184 326 160"), ("#b98a52", "M 116 190 C 180 172 260 176 350 140"), ("#d0a468", "M 70 156 C 130 140 210 168 300 142"), ("#54381e", "M 96 144 C 170 156 250 136 330 146"), ("#d0a468", "M 150 194 C 200 182 250 194 290 180"))],
        *flower(94, 160, 15, WHITE, GOLD, 12), *flower(300, 172, 13, "#ff9abc", "#fff2c2", 30), fill("#6fae4e", oval(116, 172, 13, 6, 24)), fill("#6fae4e", oval(322, 162, 12, 6, -30)),
    ]),
    ("Ananas", [
        ombre(198),
        *vit((200, 60), *[fill(c, move(path("M -13 0 C -18 -34 -10 -62 0 -84 C 10 -62 18 -34 13 0 Z"), a, (0, 0), (200 + a * 0.35, 58), z)) for c, a, z in (("#2f7d3a", -62, 0.9), ("#2f7d3a", 62, 0.9), ("#3f9a48", -38, 1), ("#3f9a48", 38, 1), ("#5cbc58", -15, 1.05), ("#5cbc58", 15, 1.05), ("#86d873", 0, 0.8))], tourne=4, vite=1.9),
        fill("#c9821a", "M 74 178 C 62 96 122 46 200 46 C 278 46 338 96 326 178 C 280 204 120 204 74 178 Z"), fill("#f2b63c", "M 78 172 C 70 98 126 52 200 52 C 268 52 322 92 318 160 C 270 186 130 192 78 172 Z"),
        *[line("#c9821a", 5, d) for d in ("M 92 116 C 140 130 200 160 232 194", "M 128 76 C 190 92 270 136 308 184", "M 196 52 C 250 66 300 96 322 128", "M 78 156 C 104 162 130 174 148 192", "M 308 116 C 260 130 200 160 168 194", "M 272 76 C 210 92 130 136 92 184", "M 204 52 C 150 66 100 96 78 128", "M 322 156 C 296 162 270 174 252 192")],
        *[fill("#ffe08a", oval(x, y, 6, 5)) for x, y in ((200, 78), (150, 100), (250, 100), (200, 126), (110, 138), (290, 138), (152, 154), (248, 154), (200, 172))],
        fill(WHITE, "M 96 128 C 104 98 128 76 158 66 C 134 86 118 108 112 136 Z", "", 0.4), eclat(136, 90, 20), eclat(286, 118, 16),
    ]),
    ("Citrouille", [
        ombre(200),
        *vit((204, 48), fill("#4d6b2a", "M 186 52 C 190 30 186 14 172 2 L 206 -8 C 218 10 222 32 220 52 Z"), fill("#6f943c", "M 186 52 C 190 30 186 14 172 2 L 188 -3 C 202 12 204 34 202 52 Z"), line("#6f943c", 6, "M 220 40 C 246 22 262 40 250 52 C 240 60 234 46 248 38 C 268 28 286 38 290 54"), tourne=3, vite=1.7),
        fill("#a8430f", "M 60 172 C 34 104 92 44 200 44 C 308 44 366 104 340 172 C 300 206 100 206 60 172 Z"),
        fill("#e8701c", oval(104, 122, 50, 66, 8)), fill("#e8701c", oval(296, 122, 50, 66, -8)), fill("#f5842b", oval(150, 118, 48, 72, 4)), fill("#f5842b", oval(250, 118, 48, 72, -4)), fill("#ff9a40", oval(200, 116, 42, 74)),
        *[fill("#ffc07a", oval(x, y, 7, 20, a), "", 0.7) for x, y, a in ((82, 96, 18), (132, 82, 10), (186, 74, 4))],
        fill("#3a1206", "M 140 108 L 164 84 L 178 114 Z", "f"), fill("#3a1206", "M 260 108 L 236 84 L 222 114 Z", "f"), fill("#3a1206", "M 134 138 L 156 148 L 168 138 L 184 152 L 200 140 L 216 152 L 232 138 L 244 148 L 266 138 C 252 172 148 172 134 138 Z", "f"),
        *vit((200, 126), fill("#ffd34f", "M 147 106 L 163 91 L 172 110 Z", "lcf"), fill("#ffd34f", "M 253 106 L 237 91 L 228 110 Z", "lcf"), fill("#ffd34f", "M 150 150 L 168 146 L 184 159 L 200 148 L 216 159 L 232 146 L 250 150 C 234 167 166 167 150 150 Z", "lcf"), gonfle=0.03, vite=5),
    ]),
    ("Capeline", [
        ombre(200),
        fill("#b8863a", "M 104 172 C 100 96 142 52 200 52 C 258 52 300 96 296 172 Z"), fill("#f0cf86", "M 110 170 C 106 100 146 58 200 58 C 252 58 290 98 288 170 Z"), fill("#ffe9b8", "M 118 160 C 118 110 146 74 184 66 C 160 92 148 124 148 164 Z", "", 0.8),
        *[line("#d9ae5c", 3.5, d) for d in ("M 112 142 C 160 156 240 156 288 142", "M 114 120 C 160 134 240 134 286 120", "M 122 98 C 164 110 236 110 278 98", "M 142 78 C 174 86 226 86 258 78")],
        fill("#c42a68", "M 104 142 C 160 158 240 158 296 142 L 298 176 C 240 190 160 190 102 176 Z"), fill("#ff7fb0", "M 104 142 C 160 158 240 158 296 142 L 297 160 C 240 175 160 175 103 160 Z"),
        *vit((200, 172), fill("#b8863a", "M -2 186 C 6 160 60 158 104 164 C 166 176 234 176 296 164 C 340 158 394 160 402 186 C 398 208 356 202 326 210 C 290 220 246 208 200 216 C 154 208 110 220 74 210 C 44 202 2 208 -2 186 Z"), fill("#f0cf86", "M 0 182 C 8 157 60 155 104 161 C 166 173 234 173 296 161 C 340 155 392 157 400 182 C 382 196 350 192 322 200 C 290 208 246 198 200 205 C 154 198 110 208 78 200 C 50 192 18 196 0 182 Z"),
             line("#ffe9b8", 4, "M 22 176 C 70 168 80 184 124 184 C 176 188 224 188 276 184 C 320 184 330 168 378 176"), tourne=1.4, gonfle=0.012, vite=1.7),
        *vit((104, 160), *flower(104, 158, 34, "#ff8fb4", "#ffe04a", 12, "f"), *flower(142, 174, 20, "#fff8ee", "#ffc02e", 30, "f"), fill("#4f9a4a", oval(72, 182, 18, 8, -30), "f"), tourne=6, gonfle=0.03, vite=2.2),
        *vit((300, 170), fill("#c42a68", "M 296 160 C 324 176 336 206 330 236 L 316 224 L 304 238 C 308 212 304 188 288 172 Z", "f"), tourne=8, vite=2.6),
    ]),
    ("Barrettes", devant(
        *vit((112, 176), fill("#a81f55", box(74, 168, 74, 15, 7, -22)), fill("#ff7fb0", box(77, 169, 68, 9, 4.5, -22)), fill("#c98a1a", star(92, 184, 23, 0.52, -10)), fill("#ffdc4a", star(92, 183, 17, 0.52, -10)), fill("#c42a68", heart(130, 168, 17, -12)), fill("#ff6fa8", heart(130, 167, 13, -12)), fill(WHITE, oval(124, 162, 4, 2.6, -30)), tourne=4, vite=2.4),
        *vit((290, 172), fill("#3f8fc8", box(256, 166, 70, 15, 7, 22)), fill("#8fdcff", box(259, 167, 64, 9, 4.5, 22)), *[fill(c, d) for c, z in (("#6a3fc0", 1), ("#c9a6ff", 0.74)) for d in (move(path("M 0 0 C -14 -18 -32 -18 -34 -6 C -36 10 -22 18 0 0 Z"), 20, (0, 0), (292, 172), z), move(path("M 0 0 C 14 -18 32 -18 34 -6 C 36 10 22 18 0 0 Z"), 20, (0, 0), (292, 172), z))], fill("#6a3fc0", oval(292, 172, 7)), tourne=4, vite=2.4, phase=1.5),
        eclat(100, 170, 18), eclat(312, 172, 16))),
    ("Couronne de roses", [
        line("#2f6a3a", 11, "M 78 190 C 112 140 288 140 322 190"),
        *[one for i, (x, y, a) in enumerate(((96, 200, 60), (76, 168, -30), (124, 138, -50), (166, 122, -10), (234, 122, 10), (276, 138, 50), (324, 168, 30), (304, 200, -60), (148, 178, 40), (252, 178, -40))) for one in vit((x, y), fill("#2f7a3a", move(path("M 0 -20 C 13 -10 13 8 0 20 C -13 8 -13 -10 0 -20 Z"), a, (0, 0), (x, y))), line("#7fd070", 3, move(path("M 0 -14 L 0 14"), a, (0, 0), (x, y))), tourne=7, vite=2, phase=i)],
        *[one for i, (x, y, r, c, m, h) in enumerate(((82, 184, 24, "#b8234e", "#f0527c", "#ff9ab4"), (318, 184, 24, "#b8234e", "#f0527c", "#ff9ab4"), (120, 160, 26, "#d9a0b0", "#fff0f2", "#ffd0da"), (280, 160, 26, "#d9a0b0", "#fff0f2", "#ffd0da"), (160, 144, 27, "#c44a86", "#ff8fc0", "#ffd0e6"), (240, 144, 27, "#c44a86", "#ff8fc0", "#ffd0e6"), (200, 138, 31, "#a8142e", "#f0304c", "#ff8f9c"))) for one in vit((x, y), *rose(x, y, r, c, m, h, i * 40), tourne=7, gonfle=0.04, vite=1.8, phase=i * 0.8)],
        eclat(200, 118, 20), eclat(120, 146, 16), eclat(288, 146, 16),
    ]),
    ("Bigoudis", [
        fill("F", "M 70 186 C 58 110 118 70 200 70 C 282 70 342 110 330 186 C 262 160 138 160 70 186 Z"), fill("#1a0a10", "M 70 186 C 58 110 118 70 200 70 C 282 70 342 110 330 186 C 262 160 138 160 70 186 Z", "", 0.22),
        *[one for i, (x, y, w, h, a, c, m, k) in enumerate(((68, 152, 62, 46, -64, "#c42a68", "#ff7fb0", "#ffc4dc"), (332, 152, 62, 46, 64, "#c42a68", "#ff7fb0", "#ffc4dc"), (112, 100, 74, 52, -34, "#1f8a9c", "#5fd0d8", "#c4f4f4"), (288, 100, 74, 52, 34, "#1f8a9c", "#5fd0d8", "#c4f4f4"), (200, 74, 100, 60, 0, "#c42a68", "#ff7fb0", "#ffc4dc"), (150, 148, 66, 42, -12, "#6a3fc0", "#b58bff", "#e4d4ff"), (250, 148, 66, 42, 12, "#6a3fc0", "#b58bff", "#e4d4ff"))) for one in vit((x, y), *[fill(e, move(d, a, (0, 0), (x, y))) for e, d in ((c, box(-w / 2, -h / 2, w, h, h * 0.36)), (m, box(-w / 2 + 5, -h / 2 + 4, w - 10, h - 11, h * 0.3)), (k, box(-w / 2 + 9, -h / 2 + 8, w - 18, 7, 3.5)), ("F", box(-w * 0.24, -h / 2 - 2, w * 0.48, h + 4, 5)))], *[line("#1a0a10", 2.5, move(path(f"M {q * w} {-h / 2} L {q * w} {h / 2}"), a, (0, 0), (x, y))) for q in (-0.12, 0.02, 0.14)], tourne=3.5, gonfle=0.02, vite=2.6, phase=i * 0.9)],
        *vit((200, 150), fill("#a8690f", star(200, 182, 13, 0.5), "f"), fill("#ffe08a", star(200, 181, 9, 0.5), "f"), tourne=12, vite=2),
    ]),
    ("Oreilles de panda", [
        *vit((116, 150), fill("#17181d", oval(98, 112, 48, 50, -20), "mb"), fill("#3a3d47", oval(98, 114, 33, 35, -20), "mbf"), fill("#ff9cb4", oval(102, 122, 20, 22, -20), "mbf"), fill("#5a5f70", oval(78, 84, 11, 7, -44), "mb"), tourne=5, gonfle=0.025, vite=2.8),
        *devant(line("#2f6a3a", 7, "M 214 176 C 236 160 262 150 292 146"), *vit((250, 158), *[fill(c, move(path(f"M 0 0 C {9 * z} {-13 * z} {11 * z} {-28 * z} 0 {-42 * z} C {-11 * z} {-28 * z} {-9 * z} {-13 * z} 0 0 Z"), a, (0, 0), (x, y))) for x, y, a in ((286, 147, 34), (262, 151, 4), (268, 150, 118), (238, 160, -26)) for c, z in (("#2f7a3a", 1), ("#7fd070", 0.72))], tourne=4, vite=2.2)),
    ]),
    ("Couronne de papillons", [
        line("#8a520a", 12, "M 78 186 C 116 144 284 144 322 186"), line("#ffd15c", 7, "M 79 184 C 116 142 284 142 321 184"), line("#fff2b8", 2.4, "M 80 182 C 117 140 283 140 320 182", "l"), lueur("M 79 184 C 116 142 284 142 321 184", "#fff6d0", 8, 2.8, 0.3),
        *onde(*[line("#ffd15c", 4, d) for d in ("M 110 164 C 98 142 104 124 120 118", "M 290 164 C 302 142 296 124 280 118", "M 156 152 C 146 130 154 108 170 100", "M 244 152 C 254 130 246 108 230 100", "M 200 150 L 200 104")], x=3, ky=0.05, vite=2.2, ancre=(200, 158), loin=-60),
        # Chaque papillon referme ses ailes et les rouvre, à son rythme.
        *[one for i, (x, y, z, a, c, m, clair) in enumerate(((96, 126, 0.46, -16, "#173f8a", "#4aa8ff", "#c9ecff"), (304, 126, 0.46, 16, "#173f8a", "#4aa8ff", "#c9ecff"), (146, 88, 0.56, -9, "#54208a", "#b06cff", "#ecd6ff"), (254, 88, 0.56, 9, "#54208a", "#b06cff", "#ecd6ff"), (200, 58, 0.76, 0, "#96184e", "#ff62b0", "#ffd6ea")))
          for one in vit((x, y), *bat(x, *[fill(e, move(d, a, (138, 246), (x - 138, y - 246), z * q), "l", o) for e, q, o in ((c, 1.1, 1), (m, 0.9, 1), (clair, 0.5, 0.85)) for one_ in (AILE_HAUT, AILE_BAS) for d in (one_, miroir(one_, 138))],
              *[line(c, 2.6 * z, move(path(d), a, (138, 246), (x - 138, y - 246), z)) for d in ("M 142 246 C 160 236 176 220 190 204", "M 134 246 C 116 236 100 220 86 204", "M 142 250 C 158 254 170 266 176 280", "M 134 250 C 118 254 106 266 100 280")], *[fill(WHITE, move(oval(px, py, 6, 4.4), a, (138, 246), (x - 138, y - 246), z), "lc") for px, py in ((186, 208), (90, 208), (174, 218), (102, 218))], force=0.72, vite=4.6 + (i % 3) * 0.7, phase=i * 1.3),
              line("#1c0a30", 9 * z, move(path("M 138 220 L 138 280"), a, (138, 246), (x - 138, y - 246), z)), *[line("#1c0a30", 3.4 * z, move(path(d), a, (138, 246), (x - 138, y - 246), z)) for d in ("M 138 222 C 134 206 126 198 118 194", "M 138 222 C 142 206 150 198 158 194")], tourne=5, dy=5, vite=2.3, phase=i * 1.3)],
        *[l for c, x, y in (("#ff9ad0", 200, 152), ("#7fd0ff", 158, 156), ("#7fd0ff", 242, 156), ("#d9a0ff", 118, 168), ("#d9a0ff", 282, 168)) for l in (fill("#8a520a", oval(x, y, 8.4)), fill(c, oval(x, y, 6.5), "l"), fill(WHITE, oval(x - 2, y - 2.4, 2), "l"))],
        pluie("M 60 0 L 340 0 L 340 150 L 60 150 Z", [("#ffe9a8", 1, 1, 1), ("#ffc4e4", 1, 1, 1), ("#c9ecff", 1, 1, 1)], 14, 2.8, ((200, 50), (200, 100), (200, 168)), (1, 4.2, 0.3, 1), "l", ecart=(120, 130, 0.3), vague=10, une=True), poussiere(200, 70, 140, 66, 6, 13, 2.2, "l", ("#fff6d0", WHITE), 8),
    ]),
    ("Voile", [
        *vit((200, 120), fill("#dfe6f5", "M 200 92 C 92 92 52 170 38 256 C 28 316 14 352 2 384 C 60 396 340 396 398 384 C 386 352 372 316 362 256 C 348 170 308 92 200 92 Z", "b", 0.55), fill(WHITE, "M 200 98 C 104 98 68 172 56 256 C 48 316 38 350 28 378 C 90 388 310 388 372 378 C 362 350 352 316 344 256 C 332 172 296 98 200 98 Z", "b", 0.4),
             *[line(WHITE, 3, d, "b") for d in ("M 90 150 C 60 220 52 300 30 378", "M 310 150 C 340 220 348 300 370 378")], tourne=1.4, gonfle=0.012, vite=1.5),
        *vit((200, 120), fill(WHITE, "M 200 92 C 92 92 52 170 38 256 C 28 316 14 352 2 384 C 60 396 340 396 398 384 C 386 352 372 316 362 256 C 348 170 308 92 200 92 Z", "q", 0.62), *[line("#c9d3ea", 3, d, "q") for d in ("M 150 104 C 100 190 100 300 86 390", "M 250 104 C 300 190 300 300 314 390", "M 200 98 L 200 392")], line("#f7f9ff", 7, "M 4 384 C 60 396 340 396 396 384", "q"), tourne=1.4, gonfle=0.012, vite=1.5),
        *vit((90, 170), fill(WHITE, "M 122 132 C 76 158 52 214 44 278 C 38 316 30 344 22 366 C 40 368 54 368 66 364 C 62 300 74 210 122 160 Z", "mf", 0.5), line(WHITE, 3, "M 112 148 C 76 184 62 260 58 364", "mf"), tourne=1.6, vite=1.7),
        line("#d9dfee", 13, "M 84 178 C 118 134 282 134 316 178"), line(WHITE, 7, "M 85 176 C 118 132 282 132 315 176"),
        *[one for i, (x, y, r) in enumerate(((90, 172, 19), (310, 172, 19), (124, 152, 22), (276, 152, 22), (162, 140, 23), (238, 140, 23), (200, 134, 27))) for one in vit((x, y), *flower(x, y, r, WHITE if i % 2 == 0 else "#ffe4ee", "#ffd98a", i * 21), tourne=8, gonfle=0.04, vite=1.8, phase=i)],
        *[fill("#fff8ee", oval(x, y, 4.5)) for x, y in ((106, 166), (142, 148), (181, 138), (219, 138), (258, 148), (294, 166))], eclat(200, 116, 20), eclat(130, 138, 16), eclat(278, 140, 16),
    ]),
]

def wings(*layers):
    """Des ailes. De face, elles dépassent derrière ; de dos, on les voit en entier,
    attachées au milieu du dos."""
    behind = [[f.replace("b", "") + "q", c, a, w * 1.1, [v if i % 2 else 54 + v * 1.1 for i, v in enumerate(d)], *largeur(reste, lambda x: 54 + x * 1.1)] for f, c, a, w, d, *reste in layers if "k" in f]
    return [[f + "f" * ("k" in f), *reste] for f, *reste in folded(*layers)] + behind


def largeur(reste, place):
    """La vie d'une couche, et ses grains, quand ses points changent de place en largeur."""
    vie, axe, vif = [*reste, None, None, None][:3]
    if vie:
        vie = [place(vie[0]), *vie[1:14], *([place(vie[14])] if len(vie) > 14 else []), *vie[15:]]
    if vif and vif[0] == "grains":
        d = list(vif[2])
        for i in (2, 5, 8):
            d[i] = round(place(d[i]), 2)
        vif = [*vif[:2], d, *vif[3:]]
    return [vie, axe, vif] if vif else [vie] if vie else []


def folded(*layers):
    """Des ailes repliées juste assez pour tenir dans une tuile."""
    serre = lambda x: x if x > 100 else 100 - (100 - x) * 0.8
    return [[f, c, a, w, [v if i % 2 else serre(v) for i, v in enumerate(d)], *largeur(reste, serre)] for f, c, a, w, d, *reste in layers]


def rond(x, y, r, n=8):
    """Un grand cercle en `n` arcs : ses points restent serrés."""
    q = r * 4 / 3 * math.tan(math.pi / 2 / n)
    d = [x + r, y]
    for i in range(n):
        a, b = i / n * math.tau, (i + 1) / n * math.tau
        d += [x + r * math.cos(a) - q * math.sin(a), y + r * math.sin(a) + q * math.cos(a), x + r * math.cos(b) + q * math.sin(b), y + r * math.sin(b) - q * math.cos(b), x + r * math.cos(b), y + r * math.sin(b)]
    return d


def tour(angle, haut=318, creux=48, large=128):
    """Un point du tour de cou, à `angle` degrés du milieu."""
    a = math.radians(angle)
    return 200 + large * math.sin(a), haut + creux * math.cos(a)


def gemme(x, y, r, flags, turn=0, bord="#4aa8ee", clair="#c9f3ff"):
    """Un diamant taillé, pointe en bas."""
    put = lambda d: move(path(d), turn, (0, 0), (x, y), r)
    return [fill(bord, put("M -0.62 -0.8 L 0.62 -0.8 L 1 -0.25 L 0 1 L -1 -0.25 Z"), flags), fill(clair, put("M -0.5 -0.64 L 0.5 -0.64 L 0.8 -0.24 L 0 0.78 L -0.8 -0.24 Z"), flags + "l"),
            fill(WHITE, put("M -0.5 -0.64 L 0 -0.64 L -0.3 -0.24 L -0.8 -0.24 Z"), flags + "l"), fill(bord, put("M -0.3 -0.24 L 0.3 -0.24 L 0 0.78 Z"), flags + "l", 0.6)]


PAN = [(188, 354), (212, 354), (231, 406), (200, 430), (169, 406)]


def dans_pan(points, bord=PAN):
    """Un motif, coupé aux bords du pan de la cravate."""
    for a, b in zip(bord, bord[1:] + bord[:1]):
        cote = lambda p: (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
        out = []
        for p, q in zip(points, points[1:] + points[:1]):
            u, v = cote(p), cote(q)
            if u >= 0:
                out.append(p)
            if (u >= 0) != (v >= 0):
                k = u / (u - v)
                out.append((p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k))
        points = out
        if not points:
            return None
    return "M " + " L ".join(f"{x:.1f} {y:.1f}" for x, y in points) + " Z"


def raie(y, h, pente=-0.34):
    """Une raie en travers du pan ; `y` : son milieu, `h` : son épaisseur."""
    return dans_pan([(160, y - h / 2 - 40 * pente), (240, y - h / 2 + 40 * pente), (240, y + h / 2 + 40 * pente), (160, y + h / 2 - 40 * pente)])


def cravate(fond, sombre, clair, *motif, noeud=(), brille=False):
    """Une cravate, sans col. `motif` va sur le pan, `noeud` sur le nœud."""
    pan = "M 188 354 L 212 354 L 231 406 L 200 430 L 169 406 Z"
    couches = [
        *vit((200, 346), fill(sombre, pan, "s"), fill(fond, "M 190 354 L 210 354 L 227 405 L 200 425 L 173 405 Z", "s"),
             *[["s" * ("s" not in one[0]) + one[0], *one[1:]] for one in motif],
             fill(clair, "M 190 354 L 195 354 L 181 406 L 173 404 Z", "s", 0.5), fill("#1a0a10", "M 188 354 L 212 354 L 214.5 361 C 206 365 194 365 185.5 361 Z", "s", 0.24),
             *([fill(WHITE, raie(377, 8), "slc", 0.75)] if brille else []), tourne=6, vite=2),
        fill(sombre, "M 179 333 C 190 329 210 329 221 333 L 213 357 C 206 360 194 360 187 357 Z", "s"), fill(fond, "M 182 335 C 192 331 208 331 218 335 L 211 354 C 205 357 195 357 189 354 Z", "s"), *[["s" + one[0], *one[1:]] for one in noeud],
        fill(clair, "M 185 336 L 191 334 L 194 354 L 190 353 Z", "s", 0.5)]
    # Elle pend sous le menton : le haut du nœud passe derrière la flamme, qui le tient.
    pose = lambda d: move(d, 0, (200, 333), (0, 17), 0.87)
    return [["bi" + f, c, a, w, pose(d), *([[*pose(reste[0][:2]), *reste[0][2:]] if reste[0] else None] if reste else []), *([reste[1], grains_poses(reste[2], pose, 0.87)] if len(reste) > 2 else [])] for f, c, a, w, d, *reste in couches]


def grains_poses(vif, pose, k):
    """Une couche vive, déplacée et agrandie de `k` avec le dessin qui la porte."""
    sorte, encres, d, *reste = vif
    d = list(d)
    if sorte == "grains":
        for i in (2, 5, 8):
            d[i:i + 2] = pose(d[i:i + 2])
        for i in (11, 12, 14, 15, 16, 24):
            d[i] *= k
    elif sorte == "filet":
        d[2] *= k
    elif sorte == "reflet":
        encres = [[c, a, decale * k, large * k] for c, a, decale, large in encres]
    return [sorte, encres, [round(v, 4) for v in d], *reste]


# Un costume, sous le menton : la veste et ses manches, vues de face et de dos.
VESTE = "M 200 330 L 128 336 C 100 340 86 356 81 384 L 72 440 C 72 446 76 449 82 450 C 120 455 280 455 318 450 C 324 449 328 446 328 440 L 319 384 C 314 356 300 340 272 336 Z"
TORSE = [(110, 344), (290, 344), (293, 451), (107, 451)]
MANCHE = [(84, 372), (106, 346), (106, 450), (76, 447)]
REVERS = "M 152 344 L 134 350 L 119 384 L 136 390 L 129 401 L 190 449 L 200 441 L 168 384 Z"
CHALE = "M 152 344 L 134 350 C 118 372 124 404 190 449 L 200 441 C 180 420 168 402 168 384 Z"
# La veste d'un trois pièces s'ouvre sur son gilet.
OUVERT = "M 150 344 L 130 350 L 111 384 L 128 391 L 120 402 L 156 451 L 173 451 L 154 384 Z"
OUVERT_POINTE = "M 150 344 L 131 350 L 122 384 L 104 379 L 116 403 L 156 451 L 173 451 L 154 384 Z"


def rayures(pan, pas, large, x0=200):
    """Des raies verticales, coupées aux bords d'un pan de tissu."""
    xs = [x for x, _ in pan]
    n = [i for i in range(-20, 21) if min(xs) < x0 + i * pas < max(xs)]
    return [d for i in n for d in [dans_pan([(x0 + i * pas - large / 2, 330), (x0 + i * pas + large / 2, 330), (x0 + i * pas + large / 2, 460), (x0 + i * pas - large / 2, 460)], pan)] if d]


def costume(tissu, sombre, clair, chemise, pli, *, revers=REVERS, bord=None, col=None, bouton=None, pochette=None, gilet=None, cou=(), raies=None, carreaux=None, plus=()):
    """Un costume. `gilet` : le tissu, l'ombre et le reflet d'un gilet, pour un trois pièces ;
    `cou` : ce qui se noue au col ; `bord` : un liseré sur les revers."""
    bouton = bouton or sombre
    motif = []
    if raies:
        motif += [fill(raies, d, "", 0.75) for pan in (TORSE, MANCHE, [(400 - x, y) for x, y in MANCHE[::-1]]) for d in rayures(pan, 15, 2.2)]
    if carreaux:
        a, b = carreaux
        for pan in (TORSE, MANCHE, [(400 - x, y) for x, y in MANCHE[::-1]]):
            motif += [fill(a, d, "", 0.5) for d in rayures(pan, 22, 7)] + [fill(b, d, "", 0.8) for d in rayures(pan, 22, 1.8, 211)]
            for y in (362, 384, 406, 428):
                motif += [fill(c, d, "", o) for c, h, o, z in ((a, 7, 0.5, 0), (b, 1.8, 0.8, 11)) for d in [dans_pan([(60, y + z - h / 2), (340, y + z - h / 2), (340, y + z + h / 2), (60, y + z + h / 2)], pan)] if d]
    veste = [line(sombre, 5, VESTE, "o"), fill(tissu, VESTE), *motif,
             fill(clair, "M 98 356 C 90 366 87 380 86 392 L 92 392 C 93 378 97 366 106 354 Z", "m", 0.6), line(sombre, 4, "M 109 392 C 107 412 106 430 106 451", "m")]
    # L'encolure, de face : la chemise, son col, ce qui s'y noue, le gilet, puis les revers.
    face = [fill(chemise, "M 150 340 L 250 340 L 238 392 L 200 446 L 162 392 Z"), fill(pli, "M 160 350 L 200 372 L 240 350 L 236 378 L 200 384 L 164 378 Z", "", 0.55)]
    if not cou:
        # Col ouvert : un peu d'ombre au cou, et la patte de boutonnage.
        face += [fill(pli, "M 184 360 L 216 360 L 200 392 Z"), line(pli, 2.6, "M 200 392 L 200 442"), *[fill(pli, oval(206, y, 2.4)) for y in (402, 418)]]
    face += [*cou]
    face += [fill(chemise, "M 164 352 L 200 373 L 181 393 L 160 370 Z", "m"), line(pli, 2.6, "M 200 373 L 181 393 L 162 371", "m")]
    if gilet:
        g, noir, lueur = gilet
        face += [fill(g, "M 146 372 L 160 380 L 200 414 L 200 452 L 160 452 Z", "m"), line(noir, 3, "M 156 376 L 200 414 L 244 376"), line(lueur, 2.2, "M 158 382 L 198 416.5", "m"),
                 line(noir, 2.6, "M 200 415 L 200 452"), *[fill(c, oval(206.5, y + o, r)) for y in (423, 434, 445) for c, r, o in ((noir, 4, 0.7), (bouton, 3, 0))]]
    face += [line(bord or sombre, 4, revers, "mo"), fill(col or tissu, revers, "m"), line(clair, 2.4, "M 151 349 L 156 385 L 173 446" if gilet else "M 153 349 L 169 385 L 196 438", "m")]
    if revers in (REVERS, OUVERT):
        face += [line(sombre, 2.6, "M 136 390 L 152 380", "m")]
    if not gilet:
        face += [fill(sombre, oval(200, 447.4, 4.6)), fill(bouton if bouton != sombre else clair, oval(199.4, 446.8, 3))]
    if pochette:
        face += [fill(sombre, "M 246 408 L 276 402 L 277 407 L 247 413 Z"), fill(pochette, "M 250 408 L 253 397 L 259 402 L 264 393 L 268 400 L 273 397 L 273 403 Z")]
    face += plus
    dos = [line(sombre, 3.4, "M 200 366 L 200 420"), line(sombre, 4.4, "M 200 418 L 200 452"), line(sombre, 3, "M 132 360 C 126 384 128 416 122 451", "m"),
           fill(col or tissu, "M 146 350 L 254 350 C 246 372 226 380 200 380 C 174 380 154 372 146 350 Z"), line(bord or sombre, 3, "M 146 352 C 154 372 174 380 200 380 C 226 380 246 372 254 352")]
    pose = lambda cote, couches: [["bsz" + cote + f, *reste] for f, *reste in couches]
    return pose("", veste) + pose("f", face) + pose("q", dos)


def cravatine(fond, sombre, clair, *motif):
    """La cravate d'un costume : plus fine, son pan va jusque sous la veste."""
    pan = [(194, 385), (206, 385), (215, 432), (200, 447), (185, 432)]
    return [fill(sombre, "M 193 384 L 207 384 L 217 432 L 200 449 L 183 432 Z"), fill(fond, "M 194.5 385 L 205.5 385 L 214 431 L 200 445 L 186 431 Z"),
            *[fill(c, d) for c, y, h in motif for d in [dans_pan([(170, y - h / 2 + 10), (230, y - h / 2 - 10), (230, y + h / 2 - 10), (170, y + h / 2 + 10)], pan)] if d],
            fill(clair, "M 195 386 L 198 386 L 192 434 L 187 430 Z", "", 0.55),
            fill(sombre, "M 187 368 L 213 368 L 207 388 L 193 388 Z"), fill(fond, "M 189.5 369 L 210.5 369 L 205 386 L 195 386 Z"), fill(clair, "M 191 370 L 195 370 L 198 385 L 195.5 385 Z", "", 0.55)]


# --- Parures : le reste du visage et le pied ---------------------------------------------------
PARURE = [
    ("Moustache", [
        fill("#3a2417", "M 200 290 C 186 278 160 282 148 298 C 140 308 126 306 118 296 C 114 316 134 328 156 324 C 176 321 192 314 200 304 Z", "m"),
        line("#5e3d28", 4, "M 190 294 C 174 290 162 296 152 308", "m"),
    ]),
    ("Barbe", [
        fill("#e9e4da", "M 74 262 C 70 330 106 392 200 398 C 294 392 330 330 326 262 C 312 290 286 296 262 292 C 240 286 216 288 200 294 C 184 288 160 286 138 292 C 114 296 88 290 74 262 Z", "u"),
        fill(WHITE, "M 74 262 C 72 312 90 358 134 382 C 116 350 112 322 118 292 C 100 290 84 280 74 262 Z", "u", 0.7),
        line("#cfc8ba", 5, "M 158 352 C 164 366 172 374 180 380", "u"), line("#cfc8ba", 5, "M 244 350 C 240 364 232 374 224 380", "u"),
        line("#cfc8ba", 5, "M 284 318 C 284 334 278 348 270 358", "u"),
    ]),
    ("Papillon", devant(
        *vit((200, 357), fill("#a81f33", "M 200 356 C 182 336 150 328 138 334 C 132 344 132 370 138 380 C 150 386 182 378 200 358 Z", "ms"),
        fill(RED, "M 196 354 C 180 340 156 334 145 339 C 141 346 141 364 145 371 C 158 374 182 368 196 356 Z", "ms"), tourne=4, gonfle=0.05, vite=2.6),
        fill("#7d1424", box(187, 341, 26, 32, 10), "s"), fill("#c9404c", box(191, 345, 11, 20, 5), "s"))),
    ("Écharpe", [
        *vit((286, 344), fill("#c9502f", "M 262 344 L 306 334 C 314 356 316 380 312 404 L 270 408 C 272 386 270 364 262 344 Z", "sf"),
        *[line("#c9502f", 6, f"M {x} 402 L {x+1} 415", "sf") for x in (276, 288, 300, 308)],
        fill(CREAM, "M 271 376 L 314 370 L 314 386 L 272 392 Z", "sf"), tourne=9, vite=2.1),
        fill("#e8683f", "M 58 316 C 110 346 290 346 342 314 C 350 328 346 346 332 354 C 270 384 130 384 70 354 C 54 346 50 330 58 316 Z", "s"),
        fill(CREAM, "M 120 336 L 142 340 L 140 373 L 116 369 Z", "s"), fill(CREAM, "M 190 343 L 212 343 L 212 377 L 189 377 Z", "s"),
        fill(CREAM, "M 262 339 L 284 334 L 290 366 L 266 371 Z", "s"),
        line("#b8431f", 4, "M 62 334 C 120 364 280 364 338 332", "s"),
    ]),
    ("Pansement", [
        fill("#e8b98f", box(268, 284, 62, 25, 12.5, -24)),
        fill("#f7dcc0", box(287, 285, 24, 23, 4, -24)),
        *[fill("#c98f63", oval(299 + a, 296.5 + b, 2.2)) for a, b in ((-5, -2), (3, -5), (-3, 5), (5, 2))],
    ]),
    ("Rousseur", [
        *[fill("#8a3c1c", oval(x, y, r), "m", 0.6) for x, y, r in ((82, 288, 5), (98, 296, 5.5), (114, 290, 4.5), (90, 306, 4.5), (108, 309, 5))],
    ]),
    ("Joues roses", [
        *vit((98, 300), fill("#ff3f66", oval(98, 300, 25, 15), "m", 0.42), gonfle=0.1, vite=2),
        line("#ff8ba2", 4, "M 90 304 L 95 294", "m"), line("#ff8ba2", 4, "M 102 304 L 107 294", "m"),
    ]),
    ("Peintures", [
        fill(INK, box(76, 284, 48, 10, 4, 14), "m"), fill(CREAM, box(80, 299, 42, 9, 4, 14), "m"),
    ]),
    ("Chaîne en or", [
        line("#b47a18", 13, "M 78 328 C 120 366 280 366 322 328", "s"),
        line("#ffd15c", 8, "M 78 327 C 120 365 280 365 322 327", "s"),
        *vit((200, 350), fill("#b47a18", oval(200, 370, 25), "sf"), fill("#ffd15c", oval(200, 369, 21), "sf"),
        fill("#b47a18", "M 189 359 L 212 359 L 212 364 L 198 375 L 212 375 L 212 380 L 188 380 L 188 375 L 202 364 L 189 364 Z", "sf"), tourne=11, vite=2.3), eclat(214, 356, 18, "sf"), eclat(118, 350, 14, "sf"),
    ]),
    ("Hawaï", [
        line("#3f7d4c", 8, "M 80 334 C 122 372 278 372 320 334", "s"),
        *vit((80, 334), *flower(80, 334, 20, "#ffc85c", "#b5542a", 5, "s"), tourne=12, gonfle=0.05, phase=1.3), *vit((320, 334), *flower(320, 334, 20, "#ff8fae", GOLD, 15, "s"), tourne=12, gonfle=0.05, phase=5.3),
        *vit((116, 353), *flower(116, 353, 22, "#ff6f91", GOLD, 25, "s"), tourne=12, gonfle=0.05, phase=1.9), *vit((284, 353), *flower(284, 353, 22, "#ffc85c", "#b5542a", 0, "s"), tourne=12, gonfle=0.05, phase=4.7),
        *vit((154, 364), *flower(154, 364, 23, CREAM, GOLD, 40, "s"), tourne=12, gonfle=0.05, phase=2.6), *vit((246, 364), *flower(246, 364, 23, CREAM, GOLD, 10, "s"), tourne=12, gonfle=0.05, phase=4.1),
        *vit((200, 368), *flower(200, 368, 24, "#ff6f91", GOLD, -18, "s"), tourne=12, gonfle=0.05, phase=3.3),
    ]),
    ("Cape", [
        # De dos, elle part des épaules et couvre tout, sous son col relevé.
        fill("#7c1220", "M 96 206 C 34 226 10 300 4 374 Q 28 396 54 380 Q 80 402 112 386 Q 156 404 200 390 Q 244 404 288 386 Q 320 402 346 380 Q 372 396 396 374 C 390 300 366 226 304 206 C 260 184 140 184 96 206 Z", "skaq"),
        fill("#b51f31", "M 100 208 C 52 230 34 300 30 380 Q 42 386 54 380 Q 80 402 112 386 Q 156 404 200 390 Q 244 404 288 386 Q 320 402 346 380 Q 358 386 370 380 C 366 300 348 230 300 208 C 258 188 142 188 100 208 Z", "skaq"),
        *[fill("#8f1826", f"M {200+(x-200)*0.42} 206 Q {200+(x-200)*0.8} 290 {x-8} {y} L {x+8} {y} Q {200+(x-200)*0.8+6} 290 {200+(x-200)*0.42} 206 Z", "skaq") for x, y in ((54, 380), (112, 386), (200, 390), (288, 386), (346, 380))],
        line("#ffd15c", 7, "M 4 374 Q 28 396 54 380 Q 80 402 112 386 Q 156 404 200 390 Q 244 404 288 386 Q 320 402 346 380 Q 372 396 396 374", "skaq"),
        fill("#d8323a", "M 84 240 C 60 210 48 176 44 134 C 84 160 140 172 200 172 C 260 172 316 160 356 134 C 352 176 340 210 316 240 C 262 212 138 212 84 240 Z", "skaq"),
        line("#ffd15c", 6, "M 84 240 C 60 210 48 176 44 134 C 84 160 140 172 200 172 C 260 172 316 160 356 134 C 352 176 340 210 316 240", "skaq"),
        # De face, elle s'ouvre : un pan de chaque côté, rien sous le menton, et son col.
        fill("#6a0f1b", "M 120 180 C 34 200 10 290 2 372 Q 22 392 48 378 Q 72 392 98 376 Q 122 380 152 366 L 190 300 Z", "bskamf"),
        fill("#b51f31", "M 100 184 C 34 204 10 290 2 372 Q 18 386 36 384 C 36 330 46 270 84 226 Z", "bskamf"),
        fill("#8f1826", "M 72 300 Q 62 346 48 378 Q 66 390 84 384 Q 84 350 94 320 Z", "bskamf"),
        line("#ffd15c", 7, "M 2 372 Q 22 392 48 378 Q 72 392 98 376 Q 122 380 152 366", "bskamf"),
        fill("#d8323a", "M 74 306 C 48 276 30 228 25 172 C 60 174 98 186 136 214 Z", "bskamf"), line("#ffd15c", 6, "M 66 298 C 46 270 30 228 25 172 C 60 174 98 186 136 214", "bskamf"),
        # Au cou, son bord et sa broche.
        line("#b51f31", 13, "M 60 262 C 78 314 126 350 200 356", "msf"), line("#ffd15c", 4, "M 61 257 C 80 308 128 343 200 349", "msf"),
        fill(GOLD, oval(200, 355, 16), "sf"), fill("#7c1220", oval(200, 355, 10), "sf"), fill("#ff5a6e", oval(196, 351, 4), "sf"),
    ]),
    ("Monarque", wings(
        fill("#1d2a55", "M 100 280 C 70 200 10 140 -26 158 C -48 176 -30 258 10 284 C -16 296 -14 356 24 370 C 66 380 100 336 108 300 Z", "mbska"),
        fill("#4f8dff", "M 92 270 C 66 206 14 158 -14 172 C -28 188 -14 246 24 272 C 50 284 76 282 92 270 Z", "mbska"),
        fill("#b07cff", "M 92 292 C 60 290 14 296 6 322 C 4 346 22 360 40 356 C 68 346 92 320 92 292 Z", "mbska"),
        fill("#9fe0ff", oval(18, 204, 17, 24, -38), "mbska"), fill("#ffe08a", oval(42, 326, 13, 11), "mbska"),
        fill(WHITE, oval(-16, 188, 4.5), "mbskac"), fill(WHITE, oval(-16, 232, 4.5), "mbskac"), fill(WHITE, oval(4, 352, 4), "mbskac"))),
    ("Ailes d'ange", wings(
        *onde(fill("#b3c0de", "M 112 318 C 70 344 20 336 2 312 C 8 312 14 310 18 308 C -8 298 -26 274 -30 250 C -24 252 -18 252 -12 250 C -34 222 -42 180 -32 142 C -22 128 -10 132 -4 142 C 24 188 80 206 122 236 Z", "mbska"),
            fill(WHITE, "M 110 304 C 72 324 36 318 22 300 C 28 300 34 298 40 294 C 14 284 -4 264 -12 240 C -4 242 4 240 10 236 C -14 212 -28 176 -22 146 C -18 138 -12 140 -8 146 C 18 196 80 212 118 244 Z", "mbska"),
            # Ses plumes, une par une.
            *[fill("#dfe6f6", d, "mbska") for d in ("M 112 262 C 74 262 34 246 10 222 C 4 214 0 204 0 196 C 22 226 66 240 114 246 Z", "M 110 284 C 84 290 52 286 34 272 C 28 268 24 262 22 256 C 44 270 78 272 112 266 Z", "M 108 302 C 90 312 62 312 46 304 C 64 302 86 296 110 284 Z")],
            *[line("#b3c0de", 4, d, "mbska") for d in ("M 40 294 C 62 294 84 286 100 272", "M 10 236 C 40 250 70 252 98 250", "M -14 176 C 0 198 20 212 44 222", "M 4 210 C 22 226 44 236 66 240", "M 30 264 C 46 274 64 276 82 272")],
            line("#ffe9a8", 6, "M -22 146 C 0 200 74 212 118 240", "mbskal"),
            lueur("M -28 142 C -18 132 -12 138 -8 146 C 18 196 80 212 118 244", "#ffd766", 11, 2.6, 0.5, "mbskal"), lueur("M 2 312 C 20 336 70 344 112 318", "#ffe9a8", 7, 2.6, 0.5, "mbskal", retard=0.45),
            x=5, y=9, kx=0.03, ky=0.02, vite=2.4, ancre=(114, 262), loin=150),
        poussiere(-4, 210, 46, 110, 8, 12, 2.6, "mbsla", (WHITE, "#ffe9a8", "#ffd766"), -16),
        # Des plumes qui s'en détachent.
        pluie(box(-50, 220, 130, 160, 4), [("#ffffff", 1, 1, 1), ("#dfe6f6", 1, 1, 1)], 4, 3.8, ((20, 250), (-8, 310), (-16, 390)), (3, 6, 0.3, 2), "mbsl", ecart=(24, 30, 0.3), pointe=1.4, vague=16, une=True))),
    ("Ailes de feu", wings(
        # Le feu court tout le long des doigts de l'aile, derrière sa membrane.
        *[brasier(x, y, large, haut, t, n, 0.85, "mbskal", penche=-14, encres=FEU[:1] + FEU[1::2]) for x, y, large, haut, t, n in ((-22, 128, 15, 62, 17, 13), (14, 168, 20, 54, 17, 13), (62, 210, 24, 44, 15, 12), (-24, 230, 13, 42, 13, 10))],
        *onde(fill("#2a1145", "M 104 318 C 88 300 70 298 52 312 C 46 286 24 274 -2 282 C 2 250 -14 228 -40 222 C -16 196 -14 150 -36 104 C 20 124 84 178 122 246 Z", "mbska"),
            fill("#a82438", "M 102 304 C 88 288 70 286 58 292 C 50 270 30 260 10 264 C 10 238 -4 220 -20 214 C -2 190 -2 156 -14 126 C 32 148 82 194 112 250 Z", "mbska"),
            fill("#ff6a2a", "M 104 286 C 84 252 44 196 -10 132 C 34 156 80 196 112 250 Z", "mbskal", 0.85), fill("#ffb03f", "M 108 270 C 88 236 50 190 8 152 C 46 172 86 206 114 252 Z", "mbskal", 0.8),
            *[line("#2a1145", 7, d, "mbska") for d in ("M -36 104 C 14 154 66 206 108 270", "M -40 222 C 6 224 56 240 104 276", "M -2 282 C 36 274 70 276 102 290")],
            *[lueur(d, "#ff8a2a", 9, 1.9, 0.5, "mbskal", "#fff2b0", r) for d, r in (("M 108 270 C 66 206 14 154 -36 104", 0), ("M 104 276 C 56 240 6 224 -40 222", 0.33), ("M 102 290 C 70 276 36 274 -2 282", 0.66))],
            x=5, y=8, kx=0.03, ky=0.02, vite=2.8, ancre=(112, 262), loin=150),
        *[brasier(x, y, 5, 34, 10, 7, 0.7, "mbskal", encres=FEU[1::2]) for x, y in ((-38, 108), (-40, 226), (-2, 286), (52, 314))],
        braises(6, 250, 50, 190, 9, 4, 2.0, "mbsl", penche=-16))),
    ("Anneau astral", [
        # L'anneau fait le tour du corps : sa moitié de derrière, puis celle de devant.
        *[line(c, w, souple(tournant(200, 312, rx, a, b, 13, ry)), f) for f, a, b in (("bsld", 180, 360), ("sld", 0, 180)) for c, w, rx, ry in (("#3a1f9a", 24, 180, 46), ("#7a4bff", 17, 180, 46), ("#6fe3ff", 4.6, 170, 41), ("#ff7ad9", 4.6, 189, 51))],
        # Deux comètes se poursuivent dessus, sans fin.
        *[lueur(souple(tournant(200, 312, 180, a, a + 180, 13, 46)), c, 17, 4.2, 0.55, f, retard=r, part=0.5) for f, a, k in (("sld", 0, 0), ("bsld", 180, 0.5)) for c, r in (("#ffe08a", k), ("#9fe8ff", (k + 0.5) % 1))],
        # Une planète et sa lune, sur l'anneau.
        *onde(line("#fff2dc", 4, souple(tournant(28, 322, 30, 180, 360, 7, 8)), "sld"), fill("#a8471c", oval(28, 320, 22), "sld"), fill("#ff9d4d", oval(26, 318, 19), "sld"), fill("#ffdca8", "M 9 314 C 18 308 34 308 44 314 L 45 320 C 34 314 18 314 8 320 Z", "sld", 0.9), fill("#d9662a", "M 9 326 C 20 320 34 321 44 326 L 41 331 C 32 327 22 327 12 331 Z", "sld", 0.9), line("#fff2dc", 4, souple(tournant(28, 322, 30, 0, 180, 7, 8)), "sld"),
            fill("#2c8a63", oval(354, 336, 14), "sld"), fill("#8ff0c0", oval(352, 334, 11.5), "sld"), fill("#e2fff0", oval(348, 330, 4), "sld"), x=3, y=6, kx=0.02, vite=1.6),
        poussiere(200, 362, 150, 16, 10, 15, 2.2, "sld", (WHITE, "#ffe9a8", "#9fe8ff"), 8), poussiere(200, 276, 196, 26, 9, 13, 2.8, "bsld", (WHITE, "#ffe9a8", "#ffb0ec"), 8),
    ]),
    ("Cravate", cravate("#3f66c8", "#1f3a78", "#8fb0ff", *[fill("#1f3a78", raie(y, 10)) for y in (374, 396, 418)], noeud=[fill("#1f3a78", "M 184 342 L 217 337 L 215 345 L 186 350 Z")])),
    ("Collier de perles", [
        *[fill(c, oval(200 + 128 * math.sin(a) + o, 318 + 48 * math.cos(a) + o, r), "s") for a in (math.radians(v) for v in range(-78, 79, 12)) for c, r, o in (("#c9bfae", 10.5, 0), ("#fff6ea", 8.5, -1), (WHITE, 2.8, -3.5))],
        eclat(104, 344, 15, "sf"), eclat(188, 362, 17, "sf"), eclat(286, 348, 15, "sf"),
    ]),
    ("Médaille", devant(
        fill("#1f4fa8", "M 150 336 L 176 340 L 206 386 L 188 394 Z", "s"), fill("#d8323a", "M 250 336 L 224 340 L 194 386 L 212 394 Z", "s"), fill(WHITE, "M 236 338 L 230 339 L 200 385 L 206 388 Z", "s"),
        *vit((200, 372), fill("#b47a18", oval(200, 402, 27), "s"), fill("#ffd15c", oval(200, 401, 23), "s"), fill("#e9a92c", oval(200, 401, 17), "s"), fill("#fff2c2", star(200, 401, 13, 0.5), "s"), tourne=10, vite=2.2), eclat(184, 386, 18, "s"))),
    ("Grelot", [
        line("#8c1524", 17, "M 74 326 C 118 366 282 366 326 326", "s"), line("#d0364a", 9, "M 74 324 C 118 363 282 363 326 324", "s"),
        *vit((200, 352), fill("#b47a18", oval(200, 374, 24), "sf"), fill("#ffd15c", oval(199, 372, 20), "sf"), line("#8a5a10", 5, "M 180 374 L 220 374", "sf"), fill("#5a3a08", oval(200, 384, 5), "sf"), line("#5a3a08", 4, "M 200 384 L 200 395", "sf"), fill(WHITE, oval(191, 362, 6, 4, -30), "sf", 0.8), tourne=17, vite=3.4),
    ]),
    ("Collier à pointes", [
        *[fill("#d9dee8", move(path("M -11 0 L 0 26 L 11 0 Z"), -v * 0.62, (0, 0), (200 + 128 * math.sin(math.radians(v)), 326 + 42 * math.cos(math.radians(v)))), "s") for v in (-66, -44, -22, 0, 22, 44, 66)],
        line("#17181d", 22, "M 74 322 C 118 366 282 366 326 322", "s"), line("#454957", 5, "M 78 316 C 120 357 280 357 322 316", "s"), *[fill("#a9b0c0", oval(200 + 128 * math.sin(math.radians(v)), 316 + 39 * math.cos(math.radians(v)), 6), "s") for v in (-55, -33, -11, 11, 33, 55)],
        eclat(200, 388, 16, "s"), eclat(116, 366, 14, "s"), eclat(284, 366, 14, "s"),
    ]),
    ("Cicatrice", [
        line("#8a1f24", 6, "M 304 262 C 306 282 298 300 284 318"), line("#ffd0c4", 2.5, "M 304 264 C 306 282 298 300 285 316"),
        *[line("#8a1f24", 5, f"M {x - 11} {y - 5} L {x + 10} {y + 4}") for x, y in ((305, 274), (302, 290), (294, 305))],
    ]),
    ("Joues étoilées", [
        *vit((92, 300), fill("#c4801a", star(92, 300, 19, 0.5, -10), "m"), fill("#ffd34f", star(92, 300, 14, 0.5, -10), "ml"), tourne=14, vite=2), fill("#ffe9a8", star(122, 318, 8, 0.5, 14), "m"), fill("#ffe9a8", star(72, 276, 7, 0.5, 20), "m"),
    ]),
    ("Joues en cœur", [
        *vit((94, 300), fill("#ff3f66", heart(94, 300, 18, -10), "m"), fill("#ff9ab0", oval(88, 294, 4.5, 3, -30), "m"), gonfle=0.13, vite=4.5), fill("#ff3f66", heart(122, 320, 8, 12), "m"),
    ]),
    ("Bouée", vit((200, 350),
        line("#c9500a", 42, demi(200, 334, 156, 42), "bs"), line("#ffcf33", 34, demi(200, 332, 156, 42), "bs"),
        line("#c9860a", 46, demi(200, 334, 160, -52), "s"), line("#ffcf33", 38, demi(200, 331, 160, -52), "s"), line("#fff0a8", 8, "M 44 330 C 56 352 100 370 160 374", "s"),
        fill("#c9860a", oval(346, 288, 35), "sf"), fill("#ffcf33", oval(345, 285, 31), "sf"), fill("#ff7a1f", "M 364 288 C 384 280 398 288 402 298 C 386 306 370 304 360 300 Z", "sf"), fill(INK, oval(354, 278, 6), "sf"), fill(WHITE, oval(352, 275, 2.2), "sf"),
        fill("#ff6f91", "M 122 372 L 156 380 L 154 404 L 116 394 Z", "s"), fill("#ff6f91", "M 232 382 L 268 377 L 274 399 L 234 406 Z", "s"), tourne=2.5, dy=3, vite=1.9)),
    ("Lucioles", [
        *[layer for x, y, r in ((46, 214, 8), (356, 190, 9), (30, 306, 6), (372, 300, 7), (92, 120, 6), (310, 104, 7), (200, 352, 6), (72, 356, 7), (330, 360, 6)) for layer in (
            fill("#d9ff5c", oval(x, y, r * 2.4), "slcd", 0.28), fill("#f6ffc2", oval(x, y, r), "slcd"))],
    ]),
    ("Jetpack", [
        *[one for x in (52, 348) for c, y, s in (("#ff6a1c", 330, 1), ("#ffd34f", 330, 0.66)) for one in vit((x, 330), fill(c, move(path("M 0 0 C -20 26 -12 50 0 76 C 12 50 20 26 0 0 Z"), 0, (0, 0), (x, y), s), "bskl"), gonfle=0.2, tourne=5, vite=11, phase=x / 90 + s)],
        fill("#5b6276", box(18, 200, 66, 126, 28), "mbsk"), fill("#c3cad9", box(22, 202, 34, 118, 17), "mbsk"), fill("#d8323a", "M 20 226 C 20 190 40 172 51 160 C 64 172 84 190 84 226 Z", "mbsk"), fill("#ff7b7b", "M 28 222 C 28 196 42 180 50 172 C 46 190 44 206 44 222 Z", "mbsk"),
        fill("#23262f", box(30, 318, 44, 18, 6), "mbsk"), fill(GOLD, box(20, 268, 64, 11, 4), "mbsk"),
        fill("#5b6276", box(84, 226, 232, 60, 18), "bskq"), fill("#8c95a8", box(150, 210, 100, 92, 20), "bskq"), fill("#7dffb0", oval(200, 256, 14), "bskqlc"),
        line("#4a2a16", 13, "M 84 330 C 128 364 272 364 316 330", "sf"), fill(GOLD, box(182, 344, 36, 26, 7), "sf"), fill("#4a2a16", box(191, 351, 18, 12, 3), "sf"),
    ]),
    ("Ailes de chauve-souris", wings(
        fill("#1d1426", "M 108 316 C 92 290 78 288 60 304 C 52 276 30 268 6 284 C 2 254 -16 242 -40 248 C -28 212 -32 158 -55 118 C 6 122 76 170 122 246 Z", "mbska"),
        fill("#5a3a80", "M 104 300 C 90 280 76 278 62 288 C 52 266 32 258 12 266 C 6 246 -8 234 -24 232 C -16 200 -20 164 -34 136 C 16 146 72 188 112 252 Z", "mbska"),
        *[line("#1d1426", 6, d, "mbska") for d in ("M -53 120 C 0 164 62 214 108 272", "M -38 246 C 6 236 60 250 106 280", "M 6 282 C 38 272 74 276 104 292")])),
    ("Ailes de fée", wings(
        *bat(108, *onde(
            fill("#35c9b8", "M 108 290 C 74 210 26 120 -20 128 C -52 142 -28 244 20 284 C 50 304 88 304 108 290 Z", "mbska", 0.9), fill("#c9fff2", "M 96 280 C 66 214 24 146 -10 146 C -30 160 -8 236 30 270 C 54 286 80 288 96 280 Z", "mbskal", 0.85),
            fill("#8fe8ff", "M 84 268 C 60 214 24 164 0 162 C -14 176 2 222 32 252 C 50 268 72 274 84 268 Z", "mbskal", 0.6), fill("#ffd6f4", "M 72 252 C 54 216 28 184 10 182 C 4 194 16 222 36 242 C 50 254 64 258 72 252 Z", "mbskal", 0.7),
            fill("#8a6cf0", "M 106 300 C 70 296 14 304 4 334 C 2 364 40 372 66 352 C 88 336 102 320 106 300 Z", "mbska", 0.9), fill("#e4d8ff", "M 92 306 C 64 304 26 312 18 334 C 20 352 42 354 60 342 C 76 330 88 320 92 306 Z", "mbskal", 0.85), fill("#ffc4f0", "M 78 314 C 58 314 36 320 32 334 C 36 344 48 344 58 336 C 68 330 76 322 78 314 Z", "mbskal", 0.75),
            *[line("#35c9b8", w, d, "mbska") for w, d in ((4, "M 98 284 C 66 234 30 184 -4 160"), (3, "M 60 236 C 40 236 20 228 4 214"), (3, "M 40 208 C 24 206 8 196 -8 182"), (3, "M 76 260 C 58 264 42 262 26 254"))], line("#8a6cf0", 3, "M 94 308 C 70 316 46 326 28 338", "mbska"),
            lueur("M 108 290 C 74 210 26 120 -20 128 C -52 142 -28 244 20 284", "#9ffff0", 10, 2.4, 0.4, "mbskal"), lueur("M 106 300 C 70 296 14 304 4 334 C 2 364 40 372 66 352", "#ffc4f0", 9, 2.4, 0.4, "mbskal", retard=0.4),
            *[vive(d, "reflet", [(c, 0.5, 0, 12), (WHITE, 0.55, 12, 4)], [3.2, 0.5, 0.5, r], "mbskal") for d, c, r in (("M 96 280 C 66 214 24 146 -10 146 C -30 160 -8 236 30 270 C 54 286 80 288 96 280 Z", "#fff0b8", 0), ("M 92 306 C 64 304 26 312 18 334 C 20 352 42 354 60 342 C 76 330 88 320 92 306 Z", "#b8fff0", 0.2))],
            x=4, y=6, kx=0.03, ky=0.03, vite=3.2, ancre=(108, 290), loin=170), force=0.16, vite=7),
        poussiere(20, 250, 62, 130, 10, 11, 2.0, "mbsl", ("#fff7c0", WHITE, "#b8fff0", "#ffc4f0"), -22))),
    ("Ailes cosmiques", wings(
        *onde(fill("#150b40", "M 112 318 C 80 350 24 356 -4 330 C 4 328 12 324 16 318 C -18 310 -44 282 -50 252 C -42 256 -34 256 -28 252 C -56 218 -64 160 -48 112 C -36 100 -24 106 -18 118 C 14 172 78 196 124 234 Z", "mbska"),
            fill("#3a1f9a", "M 108 306 C 80 330 38 334 14 320 C 26 316 34 312 38 304 C 4 296 -22 274 -32 250 C -22 252 -12 250 -6 246 C -34 214 -48 164 -38 122 C -32 114 -26 118 -22 126 C 8 184 76 206 118 244 Z", "mbskal"),
            x=5, y=9, kx=0.03, ky=0.02, vite=2.2, ancre=(114, 262), loin=150),
        # Une nébuleuse passe dedans.
        *onde(fill("#7a3cf0", "M 110 300 C 84 318 48 318 32 308 C 44 306 50 300 50 294 C 18 284 -8 262 -18 244 C -8 246 2 242 6 236 C -18 204 -32 168 -28 138 C 2 188 70 210 114 248 Z", "mbskal", 0.9), fill("#ff6ad0", "M 104 292 C 72 304 40 298 20 280 C 40 282 56 278 64 268 C 26 256 -14 216 -30 158 C 2 206 66 222 112 252 Z", "mbskal", 0.8), fill("#6fe3ff", "M 106 276 C 76 270 26 238 2 196 C 34 226 78 236 112 256 Z", "mbskal", 0.85), fill("#fff0ff", "M 106 268 C 82 262 48 244 26 222 C 54 238 84 244 112 256 Z", "mbskal", 0.7),
            x=6, y=9, kx=0.06, ky=0.05, vite=2.2, ancre=(114, 262), loin=150),
        *onde(lueur("M 124 234 C 78 196 14 172 -18 118 C -24 106 -36 100 -48 112 C -64 160 -56 218 -28 252", "#9fe8ff", 11, 3.0, 0.4, "mbskal"), lueur("M -50 252 C -44 282 -18 310 16 318 C 12 324 4 328 -4 330 C 24 356 80 350 112 318", "#ff8ae0", 10, 3.0, 0.4, "mbskal", retard=0.5),
            x=5, y=9, kx=0.03, ky=0.02, vite=2.2, ancre=(114, 262), loin=150),
        poussiere(20, 236, 46, 72, 9, 11, 2.0, "mbskal", (WHITE, "#ffe9a8", "#9fe8ff"), 4), poussiere(-20, 230, 42, 150, 7, 15, 2.8, "mbsl", ("#ffe9a8", WHITE, "#ffb0ec"), 12),
        pluie(box(-60, 120, 160, 220, 4), [("#8a5bff", 1, 1, 0.35), ("#ff6ad0", 0.6, 1, 0.35)], 7, 3.2, ((20, 300), (-20, 250), (-50, 170)), (3, 13, 0.5, 2), "mbsl", ecart=(30, 40, 0.3), vague=12))),
    ("Créoles", [
        *vit((62, 268), line("#a8690f", 10, oval(60, 294, 23, 25), "mo"), line("#ffd15c", 5.5, oval(59, 293, 23, 25), "mo"), line("#fff2c2", 3, "M 40 282 C 44 274 50 271 56 270", "m"), fill("#a8690f", oval(63, 268, 7.5), "m"), fill("#ffe08a", oval(62, 267, 5), "m"), tourne=11, vite=2.4),
        eclat(44, 310, 18, "m"),
    ]),
    ("Pendants", [
        *vit((60, 266), line("#d9dee8", 4, "M 60 268 L 58 290", "m"), *gemme(60, 268, 8.5, "m"), *gemme(57, 304, 17, "m"), fill("#d9dee8", oval(58, 290, 4.5), "m"), tourne=12, vite=2.2),
        *vit((46, 300), fill(WHITE, star(46, 296, 12, 0.24, points=4), "mlc"), tourne=20, gonfle=0.25, vite=2.6), eclat(62, 318, 17, "m"),
    ]),
    ("Pendentif cœur", [
        line("#b47a18", 7, "M 78 326 C 122 362 278 362 322 326", "s"), line("#ffd98a", 3.5, "M 78 325 C 122 361 278 361 322 325", "s"),
        *vit((200, 350), fill("#b47a18", oval(200, 354, 6.5), "sf"), fill("#b47a18", heart(200, 383, 27), "sf"), fill("#ffd15c", heart(200, 382, 24.5), "sf"), fill("#d81f5a", heart(200, 382, 19), "sf"), fill("#ff6f9a", heart(197, 379, 12), "sf"), fill(WHITE, oval(189, 372, 5, 3.2, -35), "sf", 0.9), tourne=11, gonfle=0.03, vite=2.4),
        eclat(212, 368, 17, "sf"), eclat(120, 350, 13, "sf"), eclat(284, 348, 13, "sf"),
    ]),
    ("Ras-de-cou", [
        *[fill("#23202b", oval(*tour(v, 326, 45), 9.5), "s") for v in range(-72, 73, 12)], *[fill("#4a4458", oval(*tour(v, 328, 45), 3.2), "s") for v in range(-72, 73, 12)],
        line("#23202b", 19, "M 74 320 C 118 362 282 362 326 320", "s"), line("#4a4458", 3, "M 78 313 C 122 353 278 353 322 313", "s"),
        *vit((200, 350), fill("#a8690f", oval(200, 366, 17, 21), "sf"), fill("#ffd98a", oval(200, 365, 14, 18), "sf"), fill("#a81f55", oval(200, 365, 10.5, 14), "sf"), fill("#ff7fae", oval(197, 360, 5, 7), "sf"), tourne=8, vite=2.4), eclat(208, 354, 15, "sf"),
    ]),
    ("Boa", [
        *vit((280, 340), *[fill(c, star(x + dx, y + dy, r, 0.78, i * 17, 11), "sf") for i, (x, y, r) in reversed(list(enumerate(((276, 354, 25), (283, 374, 24), (288, 394, 21), (290, 411, 16))))) for c, r, dx, dy in (("#d4387f", r, 0, 0), ("#ff7fb8", r * 0.78, -2, -3))], tourne=7, vite=2),
        *[one for i, v in enumerate(range(-80, 81, 16)) for x, y in [tour(v, 312, 46, 134)] for one in vit((x, y), fill("#d4387f", star(x, y, 29, 0.78, i * 13, 12), "s"), fill("#ff7fb8", star(x - 1, y - 3, 23, 0.76, i * 13 + 9, 11), "s"), fill("#ffbcd9", star(x - 3, y - 7, 12, 0.7, i * 13, 9), "s"), gonfle=0.05, tourne=9, vite=2.3, phase=i * 0.9)],
        *[one for x, y, a, q in ((72, 300, -40, 0), (150, 336, 10, 1), (226, 338, -12, 2), (318, 304, 40, 3)) for one in vit((x, y), line("#fff0f7", 3, move(path("M 0 0 C -4 -8 -3 -15 3 -21"), a, (0, 0), (x, y)), "s"), tourne=16, vite=3, phase=q)],
    ]),
    ("Nœud de satin", devant(*reduit(0.56, (200, 372), [
        *vit((200, 352), fill("#c42a68", "M 192 358 C 180 380 164 400 146 412 L 168 412 L 172 424 C 190 406 202 384 206 362 Z", "s"), fill("#c42a68", "M 208 358 C 220 380 236 400 254 412 L 232 412 L 228 424 C 210 406 198 384 194 362 Z", "s"), fill("#ff7fb0", "M 194 362 C 184 382 172 396 158 406 L 172 407 L 175 412 C 188 398 197 382 202 364 Z", "s"), fill("#ff7fb0", "M 206 362 C 216 382 228 396 242 406 L 228 407 L 225 412 C 212 398 203 382 198 364 Z", "s"), tourne=5, vite=2),
        *vit((200, 354), fill("#c42a68", "M 200 354 C 172 322 122 312 104 324 C 96 340 98 372 108 388 C 130 398 176 386 200 356 C 224 386 270 398 292 388 C 302 372 304 340 296 324 C 278 312 228 322 200 354 Z", "s"), fill("#ff7fb0", "M 192 352 C 168 330 128 320 112 329 C 106 342 107 366 114 380 C 134 387 172 376 192 356 Z", "s"), fill("#ff7fb0", "M 208 352 C 232 330 272 320 288 329 C 294 342 293 366 286 380 C 266 387 228 376 208 356 Z", "s"),
            fill("#ffc4dc", "M 114 334 C 130 328 156 336 172 346 C 152 342 130 340 113 346 Z", "s"), fill("#ffc4dc", "M 286 334 C 270 328 244 336 228 346 C 248 342 270 340 287 346 Z", "s"), *[line("#c42a68", 4, d, "s") for d in ("M 186 356 C 170 362 152 366 138 366", "M 214 356 C 230 362 248 366 262 366")], tourne=2.5, gonfle=0.045, vite=2.6),
        fill("#a81f55", box(183, 336, 34, 38, 12), "s"), fill("#ff9cc4", box(188, 340, 19, 27, 8), "s"), eclat(122, 336, 18, "s"), eclat(276, 342, 16, "s")]))),
    ("Tutu", [
        *[one for i, (c, a, haut, bas, large) in enumerate((("#d4559a", 1, 322, 392, 172), ("#ff8fc4", 0.96, 324, 382, 164), ("#ffc4e0", 0.92, 326, 370, 152))) for one in vit((200, 330), fill(c, "M 68 %d C 120 %d 280 %d 332 %d L %d %d " % (haut - 6, haut + 26, haut + 26, haut - 6, 200 + large, bas - 22) + " ".join(f"Q {200 + large - (k + 0.5) * large / 5} {bas + 14 + 10 * math.sin(math.pi * (k + 0.5) / 10)} {200 + large - (k + 1) * large / 5} {bas - 22 + 18 * math.sin(math.pi * (k + 1) / 10)}" for k in range(10)) + " Z", "s", a), tourne=1.8, gonfle=0.022, vite=2.4, phase=i * 1.1)],
        *[line("#ff8fc4", 3, f"M {200 + (x - 200) * 0.72} {338 + 8 * math.cos((x - 200) / 90)} L {x} {366 + 8 * math.cos((x - 200) / 90)}", "s") for x in (76, 108, 142, 178, 222, 258, 292, 324)],
        line("#c42a68", 13, "M 70 318 C 120 354 280 354 330 318", "s"), line("#ff7fb0", 6, "M 71 316 C 120 351 280 351 329 316", "s"),
        *[fill(WHITE, star(x, y, r, 0.28, points=4), "slc") for x, y, r in ((66, 366, 10), (120, 380, 8), (170, 372, 9), (232, 384, 8), (284, 372, 10), (340, 362, 8))],
    ]),
    ("Paillettes", [
        *[fill(c, star(x, y, r, 0.3, points=4), "mlc") for c, x, y, r in (("#fff2c2", 84, 292, 11), ("#ffb0dc", 104, 304, 9), ("#9fe8ff", 124, 312, 7), ("#ffe04a", 72, 274, 8), (WHITE, 96, 318, 6))],
        *vit((98, 300), *[fill(c, oval(x, y, r), "ml") for c, x, y, r in (("#ff7ad0", 74, 286, 3.4), ("#ffe58a", 94, 290, 3), ("#8fe3ff", 92, 306, 3.4), ("#ffe58a", 112, 300, 2.8), ("#ff9ae0", 114, 318, 3), ("#c9a6ff", 82, 304, 2.8), ("#8fe3ff", 104, 292, 2.4), (WHITE, 132, 302, 2.6))], tourne=5, gonfle=0.06, vite=2.2), eclat(88, 300, 17, "m"),
    ]),
    ("Papillon posé", [
        *vit((312, 286), *[fill(c, move(d, 24, (138, 246), (174, 40), 0.52 * z)) for c, z in (("#14306e", 1.08), ("#4f9bff", 0.88)) for one in (AILE_HAUT, AILE_BAS) for d in (one, miroir(one, 138))], *[fill(WHITE, move(oval(x, y, 9, 6), 24, (138, 246), (174, 40), 0.52), "c") for x, y in ((180, 214), (96, 214), (166, 284), (110, 284))], gonfle=0.13, tourne=6, vite=5),
        line("#0c1a3a", 5, move(path("M 138 218 L 138 282"), 24, (138, 246), (174, 40), 0.52)), *[line("#0c1a3a", 2.4, move(path(d), 24, (138, 246), (174, 40), 0.52)) for d in ("M 138 218 C 134 200 126 194 116 194", "M 138 218 C 142 200 150 194 160 194")],
        *vit((280, 320), *[fill("#bfe0ff", star(x, y, r, 0.3, points=4), "lc") for x, y, r in ((276, 318, 8), (258, 330, 6))], dy=5, vite=2),
    ]),
    ("Moustaches de chat", [
        fill("#c4506f", "M 184 282 C 188 276 212 276 216 282 C 216 290 206 297 200 299 C 194 297 184 290 184 282 Z"), fill("#ff9cb4", "M 188 282 C 192 278 208 278 212 282 C 211 288 205 293 200 295 C 195 293 189 288 188 282 Z"), fill(WHITE, oval(194, 282, 3.6, 2, -14), "", 0.9),
        *vit((112, 304), *[line("#17181d", 4.5, d, "m") for d in ("M 116 298 C 96 290 76 288 54 290", "M 114 307 C 94 305 74 307 52 313", "M 118 316 C 100 320 84 326 66 336")], tourne=6, vite=4.5),
        *[fill("#17181d", oval(x, y, 2.6), "m") for x, y in ((138, 302), (146, 310), (134, 312))],
    ]),
    ("Queue de renard", vit((250, 356),
        fill("#7a2c0c", "M 206 338 C 246 330 290 330 322 312 C 348 298 356 276 360 252 C 364 226 380 204 412 188 C 408 206 414 216 424 234 C 434 252 437 272 434 290 C 431 304 427 317 420 328 C 408 344 390 355 370 362 C 346 371 318 375 290 374 C 258 374 230 370 210 364 C 200 358 198 344 206 338 Z", "bsk"),
        fill("#e8742a", "M 212 345 C 250 338 296 338 328 320 C 356 304 364 280 368 254 C 371 234 382 216 402 203 C 402 216 408 224 416 240 C 425 257 428 275 425 292 C 422 304 418 314 412 323 C 401 337 385 347 366 354 C 344 362 318 367 290 366 C 258 366 232 363 214 357 C 207 353 206 348 212 345 Z", "bsk"),
        fill("#fff2dc", "M 402 203 C 402 216 408 224 416 240 C 422 252 426 266 426 280 C 418 272 412 282 404 269 C 396 280 389 263 381 270 C 377 261 372 267 366 264 C 369 238 380 216 402 203 Z", "bsk"), fill(WHITE, "M 398 214 C 399 224 404 231 411 243 C 415 252 418 260 419 268 C 412 264 408 270 402 260 C 395 268 389 254 382 260 C 379 253 376 257 372 255 C 376 238 384 224 398 214 Z", "bsk"),
        *[line("#b04a14", 4, d, "bsk") for d in ("M 288 353 C 322 351 350 341 370 323", "M 330 334 C 348 327 362 316 371 302", "M 236 353 C 252 354 266 353 280 350")], tourne=6, vite=1.9)),
    ("Queue de sirène", [
        *vit((250, 360), fill("#0d5a6a", "M 204 344 C 240 336 268 332 296 322 C 328 308 346 290 346 262 L 372 254 C 382 271 386 289 383 307 C 381 320 376 332 368 342 C 356 358 337 368 315 373 C 284 380 248 378 214 368 C 200 362 196 348 204 344 Z", "bsk"),
            fill("#1fb5a8", "M 212 350 C 246 343 274 339 300 329 C 336 314 353 294 354 266 L 368 262 C 375 276 378 291 375 306 C 373 317 368 328 361 337 C 350 351 332 360 312 365 C 282 372 250 370 218 361 C 208 357 206 352 212 350 Z", "bsk"),
            *[line("#7ff0d4", 3.5, demi(x, y, 9, -7, a), "bsk") for x, y, a in ((250, 356, -4), (274, 353, -8), (298, 346, -14), (320, 336, -26), (340, 320, -42), (355, 299, -62), (286, 365, -10), (312, 358, -18), (336, 346, -34), (356, 326, -50))],
            *[fill(c, move(path(d), 0, (0, 0), (17, 0)), "bsk") for c, d in (("#6a3fc0", "M 348 262 C 324 256 298 232 296 196 C 318 198 340 212 350 236 C 356 208 374 188 402 184 C 404 222 384 252 358 262 Z"), ("#c78bff", "M 346 252 C 328 246 310 228 306 206 C 324 210 340 224 349 246 Z"), ("#c78bff", "M 356 250 C 360 222 374 204 394 194 C 394 220 380 242 358 252 Z"))],
            *[line("#6a3fc0", 3, move(path(d), 0, (0, 0), (17, 0)), "bsk") for d in ("M 344 244 C 332 236 322 226 316 216", "M 360 244 C 366 230 374 218 384 208")], tourne=7, vite=1.8),
        *[fill("#d6fff4", star(x, y, r, 0.28, points=4), "bslcd") for x, y, r in ((410, 296, 11), (300, 176, 9), (394, 162, 10))],
    ]),
    ("Sac à dos", [
        *[line(c, w, "M 88 250 C 70 290 78 334 104 358", "msf") for c, w in (("#1f3f7a", 20), ("#4a7fe0", 13))], fill("#ffd34f", box(66, 296, 28, 15, 4, 8), "msf"), fill("#b47a18", box(73, 300, 14, 7, 2, 8), "msf"),
        *vit((92, 336), line("#c3cad9", 3, "M 92 336 L 92 348", "sf"), fill("#ff6f91", star(92, 360, 14, 0.52), "sf"), fill("#ffc0d0", star(91, 359, 8, 0.52), "sf"), tourne=16, vite=2.8),
        line("#1f3f7a", 13, "M 176 172 C 180 148 220 148 224 172", "skq"), fill("#1f3f7a", box(92, 166, 216, 192, 54), "skq"), fill("#4a7fe0", box(101, 174, 198, 176, 47), "skq"), fill("#7ba6ff", "M 112 216 C 114 186 140 180 170 180 L 236 180 C 200 188 140 192 124 240 C 116 240 111 230 112 216 Z", "skq", 0.7),
        fill("#1f3f7a", box(122, 256, 156, 82, 24), "skq"), fill("#5f90f0", box(129, 263, 142, 68, 19), "skq"), line("#ffd34f", 5, "M 142 280 L 258 280", "skq"), line("#ffd34f", 5, "M 124 226 C 160 218 240 218 276 226", "skq"),
        fill("#ffd34f", star(200, 306, 17, 0.52), "skq"), *vit((258, 280), line("#c3cad9", 3, "M 258 280 L 258 292", "skq"), fill("#ff6f91", heart(258, 303, 12), "skq"), tourne=18, vite=2.8),
    ]),
    ("Bandana", [
        *vit((318, 330), fill("#8c1524", "M 314 322 C 334 318 352 326 366 342 C 350 342 340 346 332 352 C 342 360 346 370 346 382 C 330 370 318 352 312 336 Z", "s"), fill("#e0384a", "M 318 326 C 334 324 346 330 356 338 C 342 338 334 342 326 348 C 332 354 336 360 338 368 C 328 358 320 346 316 334 Z", "s"), tourne=10, vite=3),
        *vit((200, 336), fill("#8c1524", "M 68 318 C 120 344 280 344 332 318 C 318 352 254 404 200 420 C 146 404 82 352 68 318 Z", "sf"), fill("#e0384a", "M 78 326 C 126 350 274 350 322 326 C 304 354 248 396 200 410 C 152 396 96 354 78 326 Z", "sf"),
            *[fill(WHITE, oval(x, y, 3.6), "sf") for x, y in ((112, 346), (142, 354), (258, 354), (288, 346), (158, 374), (242, 374), (200, 398))], *flower(200, 372, 14, WHITE, "#e0384a", 0, "sf"), line(WHITE, 3, "M 98 336 C 150 354 250 354 302 336", "sf"), tourne=1.8, gonfle=0.018, vite=2.4),
        line("#8c1524", 14, "M 67 320 C 122 345 278 345 333 320", "sq"), line("#e0384a", 7, "M 67 319 C 122 344 278 344 333 319", "sq"),
        line("#8c1524", 5, "M 67 319 C 122 344 278 344 333 319", "sf"),
    ]),
    ("Guirlande lumineuse", [
        line("#1f5a34", 5, "M 60 302 C 84 352 132 338 158 352 C 196 374 232 346 262 350 C 300 352 326 330 340 300", "s"), line("#1f5a34", 5, "M 62 332 C 96 384 150 372 200 390 C 252 374 306 384 338 330", "s"),
        *[one for i, (x, y) in enumerate(((68, 318), (96, 338), (132, 342), (166, 356), (204, 362), (238, 352), (274, 350), (310, 338), (332, 314), (78, 350), (116, 372), (160, 380), (200, 390), (242, 380), (286, 372), (322, 350))) for c in [("#ff4a5e", "#ffd34f", "#5affa0", "#5fc8ff", "#ff7ad9")[i % 5]] for one in (
            fill("#143d22", box(x - 3.5, y - 1, 7, 6, 2), "s"), *vit((x, y + 12), fill(c, oval(x, y + 12, 15), "slc", 0.28), fill(c, "M %g %g C %g %g %g %g %g %g C %g %g %g %g %g %g Z" % (x, y + 4, x + 9, y + 6, x + 7, y + 17, x, y + 21, x - 7, y + 17, x - 9, y + 6, x, y + 4), "sl"), fill(WHITE, oval(x - 2, y + 10, 2.2, 3.4), "sl", 0.9), gonfle=0.12, vite=3.6, phase=i * 1.7))],
    ]),
    ("Collier de diamants", [
        line("#8d97ab", 6, "M 74 320 C 118 360 282 360 326 320", "s"),
        *[one for v in range(-72, 73, 16) for x, y in [tour(v, 320, 42)] for one in gemme(x, y, 11.5, "s", -v * 0.5)], *vit((200, 362), *gemme(200, 390, 26, "sf"), *gemme(166, 380, 13, "sf", 14), *gemme(234, 380, 13, "sf", -14), tourne=6, vite=2.2),
        *[fill(WHITE, star(x, y, r, 0.24, points=4), "slc") for x, y, r in ((96, 336, 13), (222, 372, 14), (296, 342, 12))], eclat(188, 380, 24, "s"), eclat(140, 356, 18, "s"), eclat(262, 352, 18, "s"),
    ]),
    ("Ailes mécaniques", [
        # Quatre lames qui s'ouvrent l'une après l'autre.
        *wings(*[one for i, (d, rayon, rivet) in enumerate((("M 108 268 C 74 240 26 196 -24 108 C 10 118 74 158 118 238 Z", "M -8 124 C 30 148 70 184 100 236", (40, 176)), ("M 106 282 C 60 262 4 232 -46 172 C -10 170 60 196 112 256 Z", "M -28 178 C 14 190 60 214 98 254", (24, 210)), ("M 106 294 C 58 288 0 272 -48 232 C -12 224 56 236 110 270 Z", "M -30 234 C 10 238 56 248 98 272", (22, 248)), ("M 108 306 C 66 310 12 306 -28 284 C 4 270 60 268 110 284 Z", "M -12 284 C 24 282 62 280 98 288", (34, 288))))
                for one in vit((108, 272), *[fill(c, move(path(d), 0, (104, 262), size=z), "mbska") for c, z in (("#5a3410", 1), ("#c07f30", 0.92), ("#e9b45a", 0.8))], line("#fff0c0", 3.5, rayon, "mbska"), fill("#5a3410", oval(*rivet, 5.4), "mbska"), fill("#ffe2a0", oval(rivet[0] - 1.2, rivet[1] - 1.2, 2.4), "mbska"),
                    vive(move(path(d), 0, (104, 262), size=0.9), "reflet", [("#fff6d8", 0.75, 0, 14), (WHITE, 0.8, 13, 4)], [3.4, 0.45, 0.5, i * 0.1], "mbskal"), tourne=5.5 - i, vite=2.6, phase=-i * 0.55)]),
        *vit((52, 262), fill("#4a2a0c", star(52, 262, 31, 0.76, points=10), "mbskf"), fill("#c98a3a", star(52, 262, 26, 0.76, points=10), "mbskf"), *[fill("#7a4a1a", oval(52 + 16 * math.cos(a), 262 + 16 * math.sin(a), 3.6), "mbskf") for a in (0, 1.257, 2.513, 3.77, 5.027)], fill("#4a2a0c", oval(52, 262, 11), "mbskf"), spin=1.1), *vit((52, 262), fill("#7dffd0", oval(52, 262, 7), "mbsklf"), fill(WHITE, oval(50, 260, 2.6), "mbsklf"), gonfle=0.25, vite=5),
        *vit((34, 306), fill("#4a2a0c", star(34, 306, 19, 0.74, points=8), "mbskf"), fill("#e0b060", star(34, 306, 15, 0.74, points=8), "mbskf"), fill("#4a2a0c", oval(34, 306, 5.5), "mbskf"), spin=-1.7),
        *vit((74, 226), fill("#4a2a0c", star(74, 226, 15, 0.72, points=7), "mbskf"), fill("#f0cf86", star(74, 226, 11, 0.72, points=7), "mbskf"), fill("#4a2a0c", oval(74, 226, 4), "mbskf"), spin=-2.3),
        fill("#5a3410", box(150, 216, 100, 96, 24), "skq"), fill("#c98a3a", box(158, 224, 84, 80, 18), "skq"), *vit((200, 264), fill("#5a3410", star(200, 264, 30, 0.76, points=10), "skq"), fill("#ffd98a", star(200, 264, 25, 0.76, points=10), "skq"), spin=1.1), *vit((200, 264), fill("#7dffd0", oval(200, 264, 10), "skql"), fill(WHITE, oval(197, 261, 3.6), "skql"), gonfle=0.25, vite=5),
        # La vapeur s'échappe par bouffées, et quelques étincelles.
        pluie(box(-30, 250, 60, 90, 4), [("#c3c9d8", 1, 1, 0.4), (WHITE, 0.65, 0.9, 0.45)], 9, 1.9, ((16, 330), (-12, 312), (-26, 262)), (3, 15, 0.7, 6), "mbsl", ecart=(5, 22, 0.4), elan=0.8, vague=5, fond=True),
        pluie(box(0, 262, 80, 80, 4), [("#ffe08a", 1, 1, 1), (WHITE, 1, 1, 1)], 7, 0.7, ((44, 284), (20, 288), (2, 330)), (0.8, 3, 0.2, 0.4), "mbskl", ecart=(4, 26, 0.5), pointe=1.8, une=True),
    ]),
    ("Ailes arc-en-ciel", wings(
        # Chaque couleur ondule à son heure : l'arc-en-ciel coule du dos vers la pointe.
        *[one for i, (c, z) in enumerate((("#c42a62", 1.07), ("#ff4f7e", 1.0), ("#ff8a4a", 0.89), ("#ffdc5a", 0.78), ("#6fdc7a", 0.66), ("#5ab8ff", 0.53), ("#b48bff", 0.4))) for one in onde(fill(c, move(path("M 112 318 C 72 346 14 334 -8 308 C 0 306 8 304 12 300 C -18 288 -38 260 -42 232 C -34 236 -26 236 -20 234 C -42 200 -46 152 -30 112 C -18 104 -10 110 -4 122 C 22 180 78 200 122 238 Z"), 0, (116, 280), size=z), "mbska" + "l" * (i > 0)), x=6, y=10, kx=0.045, ky=0.03, vite=3, ancre=(114, 262), loin=150)],
        *onde(*[line(WHITE, 4, d, "mbskal") for d in ("M -26 126 C -4 182 60 206 108 246", "M -34 240 C 0 256 54 264 100 268", "M 0 308 C 34 312 72 304 102 288")],
            *[lueur(d, c, 11, 2.2, 0.5, "mbskal", retard=r) for d, c, r in (("M 108 246 C 60 206 -4 182 -26 126", "#ffe08a", 0), ("M 100 268 C 54 264 0 256 -34 240", "#9ffff0", 0.3), ("M 102 288 C 72 304 34 312 0 308", "#ffc4f0", 0.6))],
            reflet("M 112 318 C 72 346 14 334 -8 308 C 0 306 8 304 12 300 C -18 288 -38 260 -42 232 C -34 236 -26 236 -20 234 C -42 200 -46 152 -30 112 C -18 104 -10 110 -4 122 C 22 180 78 200 122 238 Z", WHITE, 18, 3.4, 0.45, -35, "mbskal", alpha=0.5), x=6, y=10, kx=0.045, ky=0.03, vite=3, ancre=(114, 262), loin=150),
        poussiere(-4, 220, 54, 130, 12, 13, 2.2, "mbsl", ("#ff8ab0", "#ffc98a", "#fff3a0", "#a8f0b0", "#9fdcff", "#d9c4ff"), 14))),
    ("Tourbillon de pétales", [
        *[one for flags, sens, r0, q0 in (("bs", 0.5, 172, 0), ("s", 0.44, 160, 0.5)) for one in vit((200, 214), *[layer for i in range(7) for a, r in [((i + q0) / 7 * math.tau, r0 + 16 * math.sin(i * 2.4))] for x, y in [(200 + r * math.cos(a), 214 + r * math.sin(a))] for layer in (
            fill("#e0608f", move(path("M 0 -14 C 4 -11 11 -8 11 2 C 10 11 4 15 0 16 C -4 15 -10 11 -11 2 C -11 -8 -4 -11 0 -14 Z"), i * 77, (0, 0), (x, y), 0.95 + 0.12 * (i % 3)), flags), fill("#ffc4d8", move(path("M 0 -10 C 3 -8 7 -5 7 2 C 6 8 3 11 0 12 C -3 11 -6 8 -7 2 C -7 -5 -3 -8 0 -10 Z"), i * 77, (0, 0), (x, y), 0.95 + 0.12 * (i % 3)), flags))], spin=sens, gonfle=0.05, vite=1.6)],
        *[fill("#fff0f6", star(x, y, r, 0.28, points=4), "slcd") for x, y, r in ((40, 128, 10), (362, 156, 11), (348, 330, 9), (54, 332, 9))],
    ]),
    ("Bulles de savon", [
        *[layer for x, y, r, c in ((44, 330, 15, "#8fe3ff"), (24, 250, 10, "#ffb0f0"), (70, 180, 12, "#b8c4ff"), (356, 320, 17, "#ffb0f0"), (378, 236, 11, "#8fe3ff"), (330, 160, 13, "#a8ffe0"), (20, 150, 7, "#a8ffe0"), (298, 104, 8, "#b8c4ff"), (112, 112, 8, "#8fe3ff"), (92, 366, 11, "#a8ffe0"), (308, 372, 10, "#b8c4ff"), (200, 384, 8, "#ffb0f0")) for layer in bulle(x, y, r, "s", c)],
    ]),
    ("Cœurs flottants", [
        *[layer for i, (x, y, r) in enumerate(((44, 320, 16), (26, 232, 11), (72, 166, 13), (356, 306, 18), (376, 222, 12), (326, 148, 14), (300, 92, 9), (112, 104, 9), (88, 364, 11), (318, 366, 12), (14, 168, 8))) for c, f in [(("#ff4f7f", "#ff9ab8"), ("#ff8fc4", "#ffd0e8"), ("#e0407f", "#ff8fb0"))[i % 3]] for layer in (
            fill(c, heart(x, y, r), "slr"), fill(f, oval(x + r * 0.5, y + r * 0.92 - r * 0.965 + r * 0.2, r * 0.24, r * 0.2), "slr"))],
        fill("#ff4f7f", heart(200, 374, 13), "slc"),
    ]),
    ("Tentacules", [
        # Chaque bras ondule d'un bout à l'autre, ses ventouses avec lui.
        *[one for d, q, x, y, ronds in (
                ("M 176 352 C 100 342 -4 296 2 224 C 6 188 44 178 54 206 C 60 226 38 234 32 222 C 28 214 34 206 40 210 C 34 200 22 210 22 230 C 20 272 66 292 176 300 Z", 0, 96, 310, ((12, 222, 4.6), (12, 238, 5), (16, 256, 5.4), (26, 272, 5.6), (42, 286, 5.8), (62, 298, 6))),
                ("M 176 352 C 112 378 8 384 -8 336 C -14 310 14 296 26 314 C 32 328 16 336 10 328 C 6 340 26 350 48 348 C 74 346 100 330 140 300 Z", 1.8, 104, 350, ((-1, 334, 4), (8, 349, 4.6), (24, 358, 5), (44, 362, 5.4), (66, 360, 5.6))))
            for one in onde(*vit((x, y), fill("#3a1466", d, "mbsk"), fill("#8a4bd6", move(path(d), 0, (x - 40, y - 30), (3, 1), 0.88), "mbsk"), fill("#b27cf0", move(path(d), 0, (x - 40, y - 30), (6, -1), 0.7), "mbsk", 0.55), *[fill(c, oval(a, b, r * k), "mbsk") for a, b, r in ronds for c, k in (("#ffb0dc", 1), ("#c9559a", 0.45))], tourne=6, vite=1.9, phase=q),
                x=10, y=12, kx=0.05, ky=0.045, vite=3.4, ancre=(120, 320), loin=110)],
        fill("#3a1466", "M 66 322 C 92 316 110 292 150 280 C 184 270 216 270 250 280 C 290 292 308 316 334 322 C 336 352 300 384 200 384 C 100 384 64 352 66 322 Z", "skq"), fill("#8a4bd6", "M 78 330 C 104 324 122 300 156 290 C 186 281 214 281 244 290 C 278 300 296 324 322 330 C 318 354 280 374 200 374 C 120 374 82 354 78 330 Z", "skq"), *[one for x, y, r in ((150, 326, 9), (200, 334, 11), (250, 326, 9), (172, 354, 6), (228, 354, 6)) for one in vit((x, y), fill("#ffb0dc", oval(x, y, r), "skq"), fill("#c9559a", oval(x, y, r * 0.45), "skq"), gonfle=0.14, vite=3, phase=x)],
        # Une lumière des abysses passe dans chaque bras, et des bulles remontent.
        *[lueur(d, "#7df0ff", 9, 2.8, 0.45, "mbskl", retard=r, alpha=0.9) for d, r in (("M 120 322 C 60 306 12 274 12 226 C 16 196 44 188 48 208", 0), ("M 112 346 C 70 364 10 364 2 334 C 0 316 16 306 22 318", 0.5))],
        pluie(box(-20, 150, 440, 240, 4), [("#3f9fd0", 1, 1, 0.9), ("#c9f6ff", 0.72, 1, 0.9), (WHITE, 0.24, 1, 1)], 12, 3.4, ((200, 380), (200, 290), (200, 160)), (2, 8, 0.4, 7), "bsl", ecart=(206, 210, 0.05), vague=12),
    ]),
    ("Constellation", [
        *onde(fill("#5a2fd0", rond(200, 216, 186), "bsl", 0.2), fill("#ff6ad0", oval(276, 110, 104, 66, 40), "bsl", 0.3), fill("#4ab8ff", oval(106, 306, 108, 64, 40), "bsl", 0.32), x=16, y=14, kx=0.02, ky=0.025, vite=1.3),
        *vit((200, 216), line("#6a5ad0", 3, rond(200, 216, 180), "bslo"),
            *[line(c, w, d, "bsl") for d in ("M 32 160 L 70 90 L 146 62 L 196 34 L 268 62 L 344 104 L 376 190 L 352 286 L 300 354", "M 268 62 L 300 26", "M 32 160 L 24 246 L 66 320 L 128 368") for c, w in (("#6a4be0", 6), ("#c9bcff", 2.6))],
            # La lumière saute d'étoile en étoile.
            *[lueur(d, c, 12, 3.6, 0.45, "bsl", retard=r) for d, c, r in (("M 32 160 L 70 90 L 146 62 L 196 34 L 268 62 L 344 104 L 376 190 L 352 286 L 300 354", "#9fe8ff", 0), ("M 128 368 L 66 320 L 24 246 L 32 160", "#ffb0ec", 0.5))],
            *[one for i, (x, y, r, c) in enumerate(((32, 160, 17, WHITE), (70, 90, 14, "#ffe9a8"), (146, 62, 13, WHITE), (196, 34, 19, "#bfe8ff"), (268, 62, 14, WHITE), (300, 26, 12, "#ffc4f0"), (344, 104, 17, "#ffe9a8"), (376, 190, 14, WHITE), (352, 286, 18, "#bfe8ff"), (300, 354, 14, WHITE), (24, 246, 13, "#ffc4f0"), (66, 320, 17, WHITE), (128, 368, 13, "#ffe9a8"))) for one in (fill("#8a6cff", oval(x, y, r * 0.8), "bsl", 0.45), fill(c, star(x, y, r, 0.32, points=4), "bslc"), fill(WHITE, oval(x, y, r * 0.24), "bsl"))], spin=0.16),
        # Une étoile filante en fait le tour, et une poussière brille devant.
        *vit((200, 216), lueur(souple(tournant(200, 216, 196, -90, 268, 24)), "#8fd8ff", 15, 3.2, 0.22, "bsl"), spin=0.3),
        poussiere(200, 372, 150, 14, 9, 14, 2.2, "sl", ("#ffe9a8", WHITE, "#bfe8ff"), 10), poussiere(200, 200, 210, 190, 14, 12, 2.6, "bsl", (WHITE, "#ffe9a8", "#ffc4f0"), 6),
    ]),
    ("Cravate rouge", cravate("#e0263c", "#8f1024", "#ff7a86", brille=True)),
    ("Cravate noire", cravate("#2b2d38", "#0f1015", "#5c6072", fill("#8a93a6", box(178, 384, 34, 7, 2.5)), fill("#f4f7fc", box(178, 383, 34, 4, 2)), fill("#bfe8ff", oval(206, 386.5, 3.4), "lc"))),
    ("Cravate à rayures", cravate("#1f7a5a", "#0d4434", "#6fd0a4", *[fill(c, raie(y, h)) for y in (366, 388, 410) for c, h in (("#ffd76a", 9), ("#b0264a", 4))], noeud=[fill("#ffd76a", "M 184 341 L 217 337 L 215.5 343 L 186 347 Z")])),
    ("Cravate à pois", cravate("#2f4fc0", "#182c7a", "#86a4ff", *[fill(WHITE, oval(x, y, 4)) for x, y in ((200, 366), (190, 378), (209, 379), (182, 392), (200, 392), (217, 393), (191, 406), (209, 406), (200, 418))], noeud=[fill(WHITE, oval(x, y, 3)) for x, y in ((193, 341), (206, 339), (200, 350))])),
    ("Cravate à damier", cravate("#fffaf0", "#17181d", WHITE, *[fill("#17181d", d) for i in range(-3, 4) for k in range(8) if (i + k) % 2 for d in [dans_pan([(195 + i * 10, 354 + k * 10), (205 + i * 10, 354 + k * 10), (205 + i * 10, 364 + k * 10), (195 + i * 10, 364 + k * 10)])] if d], noeud=[fill("#17181d", box(x, y, 10, 10, 0.5)) for x, y in ((190, 334), (200, 344))])),
    ("Cravate à fleurs", cravate("#ff9cc0", "#c2447c", "#ffd6e6", *[one for x, y, r, c, a in ((200, 370, 9, "#fffaf0", 0), (186, 388, 9, "#ff4f8f", 20), (212, 390, 10, "#fffaf0", 40), (197, 409, 10, "#ff4f8f", 10)) for one in flower(x, y, r, c, "#ffc02e", a)], *[fill("#4f9a4a", oval(x, y, 4.6, 2.2, a)) for x, y, a in ((208, 378, 40), (180, 402, -40), (212, 405, 30), (199, 384, -20))])),
    ("Cravate à cœurs", cravate("#fff0f4", "#d9859f", WHITE, *[fill(c, heart(x, y, r, a)) for x, y, r, a, c in ((200, 367, 6, 0, "#ff3f6c"), (190, 382, 6, -12, "#ff8fb0"), (209, 383, 6, 12, "#ff3f6c"), (182, 399, 6, -8, "#ff3f6c"), (200, 398, 7, 0, "#ff8fb0"), (218, 399, 6, 10, "#ff3f6c"), (200, 415, 6, 0, "#ff3f6c"))], noeud=[fill("#ff3f6c", heart(200, 344, 6))])),
    ("Cravate écossaise", cravate("#c4203a", "#6a0f20", "#f07a88", *[fill("#1f5a3c", raie(y, 8, 0), "", 0.8) for y in (370, 394, 416)], *[fill("#1f5a3c", dans_pan([(x - 4, 350), (x + 4, 350), (x + 4, 432), (x - 4, 432)]), "", 0.8) for x in (182, 200, 218)],
                                  *[fill("#ffd76a", raie(y, 1.8, 0)) for y in (380, 404)], *[fill("#ffd76a", dans_pan([(x - 0.9, 350), (x + 0.9, 350), (x + 0.9, 432), (x - 0.9, 432)])) for x in (191, 209)], noeud=[fill("#1f5a3c", box(196, 333, 8, 23, 1), "", 0.8), fill("#1f5a3c", box(185, 341, 30, 7, 1), "", 0.8)])),
    ("Cravate à canards", cravate("#4fb4e0", "#1f6a94", "#b0e4fa", *[one for x, y, z in ((201, 371, 0.8), (188, 391, 0.95), (212, 397, 0.95), (197, 412, 0.72)) for one in (fill("#c98a1a", oval(x, y + 1, 8.6 * z, 6 * z)), fill("#ffd83a", oval(x, y, 8 * z, 5.4 * z)), fill("#ffd83a", oval(x + 5 * z, y - 6 * z, 4.6 * z)), fill("#ff7a2e", oval(x + 10.4 * z, y - 5.4 * z, 3 * z, 1.7 * z)), fill(INK, oval(x + 6 * z, y - 7 * z, 1.1 * z)), fill("#f0b41e", oval(x - 2 * z, y - 0.4, 4 * z, 2.4 * z, -14)))])),
    ("Cravate arc-en-ciel", cravate("#ff4f5e", "#5a2a80", WHITE, *[fill(c, raie(y, 11.6)) for c, y in (("#ff4f5e", 359), ("#ff9a3a", 370), ("#ffe04a", 381), ("#5fd06a", 392), ("#4aa8ff", 403), ("#9a6bff", 415), ("#9a6bff", 426))], noeud=[fill("#9a6bff", "M 182 335 C 192 331 208 331 218 335 L 211 354 C 205 357 195 357 189 354 Z")], brille=True)),
    ("Cravate dorée", cravate("#ffc53a", "#9a5c08", "#fff2b8", *[fill("#e09a1c", raie(y, 3)) for y in (366, 378, 390, 402, 414)], *[fill("#fff6cf", star(x, y, 5.4, 0.3, points=4), "lc") for x, y in ((206, 372), (188, 392), (214, 396), (200, 410))], noeud=[fill("#e8266a", oval(201, 344, 5.6)), fill("#ffb0cc", oval(199, 342, 2))], brille=True)),
    ("Cravate galaxie", cravate("#2a1466", "#120830", "#8a5bff",
        # La Voie lactée y défile, une étoile filante la traverse.
        pluie("M 190 354 L 210 354 L 227 405 L 200 425 L 173 405 Z", [("#7a2fd0", 1, 1, 0.8), ("#e04fc0", 0.7, 1, 0.75), ("#3f9ff0", 0.42, 1, 0.8)], 12, 3.6, ((200, 352), (196, 388), (204, 430)), (8, 15, 0.5, 8), "l", dedans=True, ecart=(13, 18, 0.1), vague=4),
        fill("#ffd0f4", oval(200, 396, 9, 5, -24), "l", 0.5), *[fill(c, star(x, y, r, 0.3, points=4), "lc") for x, y, r, c in ((204, 366, 6, WHITE), (189, 381, 7, "#ffe9a8"), (211, 386, 8, WHITE), (181, 399, 6, "#9fe4ff"), (199, 402, 9, WHITE), (218, 402, 6, "#ffb0ec"), (201, 417, 6, "#ffe9a8"))],
        lueur("M 211 360 C 206 380 196 398 182 408", "#9fe8ff", 6, 2.6, 0.45, "l", part=0.5), reflet("M 190 354 L 210 354 L 227 405 L 200 425 L 173 405 Z", "#d9c4ff", 7, 4.2, 0.35, 25, "l", retard=0.5, alpha=0.6),
        noeud=[fill("#7a2fd0", oval(200, 345, 13, 7, -20), "l", 0.8), fill("#e04fc0", oval(204, 347, 8, 4, -20), "l", 0.7), fill(WHITE, star(204, 342, 6, 0.3, points=4), "lc"), reflet("M 182 335 C 192 331 208 331 218 335 L 211 354 C 205 357 195 357 189 354 Z", "#d9c4ff", 6, 4.2, 0.35, 25, "l", retard=0.4, alpha=0.6)])),
    # Les costumes : veste et chemise, puis les trois pièces, avec leur gilet.
    ("Costume marine", costume("#27407e", "#111d42", "#5f80cc", "#fbfcff", "#c3cce0", pochette="#fbfcff", cou=cravatine("#b3203c", "#5e0c1e", "#f07a8c"))),
    ("Costume gris", costume("#a3abba", "#596274", "#dde2ec", "#cfe4ff", "#8fb2dc")),
    ("Costume beige", costume("#dcc49c", "#8a6b40", "#fff2d6", "#ffffff", "#cfc8bc", pochette="#3f7fb8", bouton="#6b4a26")),
    ("Smoking", costume("#22242e", "#090a0e", "#555a6c", "#ffffff", "#c6cad6", revers=CHALE, col="#3b3f4e", pochette="#ffffff", cou=[
        *[line("#c6cad6", 2, f"M {x} 384 L {x} 440") for x in (190, 210)], *[fill("#15161c", oval(200, y, 2.8)) for y in (406, 420, 434)]], plus=[
        *vit((200, 383), fill("#08090c", move(path("M 200 379 C 188 368 172 366 164 370 C 161 376 161 384 164 390 C 172 394 188 390 200 379 Z"), 0, (200, 379), (0, 4), 1.1), "m"), fill("#343846", move(path("M 194 377 C 186 371 175 369 168 372 C 166 377 166 381 167 385 C 175 381 186 379 194 377 Z"), 0, (200, 379), (0, 4), 1.1), "m"), tourne=3, gonfle=0.03, vite=2.2),
        fill("#08090c", box(191.5, 373, 17, 20, 5)), fill("#4a4f60", box(194.5, 376, 6, 10, 2.5))])),
    ("3 pièces anthracite", costume("#474d5c", "#1c1f28", "#858da2", "#ffffff", "#c3cad8", revers=OUVERT, pochette="#8fb8e8", gilet=("#5b6375", "#1c1f28", "#99a2b8"), bouton="#d5dae6", cou=cravatine("#3f78b8", "#1c3f6c", "#a6d0ff"))),
    ("3 pièces à rayures", costume("#1d2338", "#080a14", "#4e587c", "#ffffff", "#c3cad8", raies="#a9b4d6", revers=OUVERT_POINTE, pochette="#d8323a", gilet=("#2b3352", "#080a14", "#66719c"), bouton="#ffd15c", cou=cravatine("#d8283c", "#7a0f1e", "#ff8c98"),
        plus=[line("#a8690f", 4, "M 203 434 Q 188 449 170 432"), line("#ffd15c", 2.4, "M 203 433 Q 188 448 170 431")])),
    ("3 pièces en tweed", costume("#a0724a", "#4a2e18", "#d8ae80", "#fff6e6", "#d8c4a4", carreaux=("#6e4a2c", "#f0cf98"), revers=OUVERT, pochette="#e8a33a", gilet=("#4f6b48", "#23331f", "#86a87c"), bouton="#e8c078", cou=cravatine("#e0a038", "#8a5a12", "#ffdf9a", ("#7a3a1c", 398, 4), ("#7a3a1c", 412, 4), ("#7a3a1c", 426, 4)))),
    ("3 pièces blanc et or", costume("#fbf8f1", "#b08a3c", "#ffffff", "#2b2d38", "#0f1015", revers=OUVERT_POINTE, bord="#e0a52c", pochette="#ffc94a", gilet=("#ffcf5a", "#a86c10", "#fff2b8"), bouton="#fff6d8", cou=cravatine("#fff6e0", "#c08a28", "#ffffff"),
        plus=[  # L'or brille pour de bon : une lumière court sur les revers, une autre balaie le gilet.
            lueur("M 150 344 L 131 350 L 122 384 L 104 379 L 116 403 L 156 451", "#ffd75a", 9, 2.8, 0.45, "ml"), *[vive(d, "reflet", [("#fffbe6", 0.85, 0, 9), (WHITE, 0.9, 9, 3)], [2.8, 0.45, 0.4, r], "l") for d, r in (("M 146 372 L 160 380 L 200 414 L 200 452 L 160 452 Z", 0.45), ("M 254 372 L 240 380 L 200 414 L 200 452 L 240 452 Z", 0.55))],
            poussiere(200, 396, 98, 46, 9, 13, 1.9, "l", (WHITE, "#ffe9a8", "#ffd75a"), 8), *[fill("#ffd75a", star(x, y, 12, 0.28, points=4), "lc") for x, y in ((254, 396), (148, 376))]])),
]


# --- Outils : tenus à droite, au pied de la flamme ---------------------------------------------

# La main qui tient un outil, au bord du corps.
MAIN = (334, 318)


# Ses couches : une ombre, la main, un reflet et un pli. « h » : elles la suivent sans pencher.
POING = [
    fill("#1a0a10", oval(335, 322, 24, 20), "sh", 0.22), fill("F", oval(334, 318, 23, 20), "sh"), fill(WHITE, oval(328, 311, 9, 5, -20), "sh", 0.25),
    ["sh", "#1a0a10", 0.25, 3, path("M 342 310 C 348 312 350 316 350 320")],
]
# Chacun est modélisé et animé dans `gen-outils.py`, dans le même ordre.
_NOMS = [
    "Guimauve", "Micro", "Tasse", "Manette", "Marteau", "Clé à molette", "Baguette", "Guitare", "Épée", "Ballon",
    "Trident", "Faux", "Sabre néon", "Sceptre", "Galaxie", "Dragonnet", "Parapluie", "Canne à pêche", "Livre",
    "Pizza", "Glace", "Lanterne", "Appareil photo", "Pinceau", "Drapeau", "Bouclier", "Potion", "Foudre", "Comète",
    "Bouquet", "Miroir", "Sac à main", "Rouge à lèvres", "Éventail", "Barbe à papa", "Bubble tea", "Nounours", "Rose éternelle", "Pop-corn",
    "Hache", "Arc", "Loupe", "Téléphone", "Radio", "Trophée", "Chaton", "Fée",
    "Trident des enfers",
    "Moulin à vent", "Cierge magique", "Sablier", "Boule de cristal", "Méduse", "Phénix",
]
# Ceux-là volent tout seuls ou cachent la main ; les autres sont tenus.
LIBRES = {"Galaxie", "Dragonnet", "Bouclier", "Comète", "Nounours", "Chaton", "Fée", "Méduse", "Phénix"}
OUTILS = [(name, [] if name in LIBRES else POING) for name in _NOMS]
# Passe derrière la flamme : sa lame la traverserait. Éclaire : le lieu ne l'assombrit pas.
DERRIERE, LUMINEUX = {"Faux"}, {"Sabre néon", "Galaxie", "Foudre", "Comète", "Fée", "Trident des enfers", "Cierge magique", "Boule de cristal", "Méduse", "Phénix"}


def spark(x, y, r, color=WHITE, flags="lc"):
    return fill(color, star(x, y, r, 0.28, points=4), flags)


# Le reflet peint d'une matière : à plat seulement, `flamme.glsl` a le sien.
# Tout le corps, pour un reflet qui le balaie.
BALAYE = "M 168 96 C 132 140 50 190 50 262 C 50 330 110 390 200 390 C 290 390 350 330 350 262 C 350 190 268 140 232 96 Z"
SHEEN = "M 92 262 C 84 210 106 164 146 146 C 122 178 110 214 112 262 C 112 284 96 284 92 262 Z"

# Le bord du corps au repos, large de 143 de chaque côté : `flameCurves` et `grow`.
CORPS = [(56, 236), (56, 312.6), (113, 368), (199, 368)]


def bord(y):
    """La demi-largeur du corps à cette hauteur."""
    if y <= 236:
        return 143
    lo, hi = 0, 1
    for _ in range(30):
        t = (lo + hi) / 2
        lo, hi = (t, hi) if sum(w * p[1] for w, p in zip(((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3), CORPS)) < y else (lo, t)
    return 199 - sum(w * p[0] for w, p in zip(((1 - lo) ** 3, 3 * lo * (1 - lo) ** 2, 3 * lo * lo * (1 - lo), lo ** 3), CORPS))


def brillant(nuit, grenat, rubis, vif, rose, pale, feux=()):
    """Une pierre taillée en brillant, vu de dessus : une table à huit côtés derrière le
    visage, puis des étoiles, des losanges et des demi-facettes jusqu'au bord du corps.
    Au-dessus, des éclats montent dans les mèches. Chaque facette a sa teinte ; deux voisines
    ne se ressemblent pas, c'est ce qui fait la pierre. La table reste calme : on y lit le
    visage. Tout dépasse un peu : la flamme coupe ses facettes à son bord.
    Six teintes, de la plus sombre à la plus claire. `feux` : les couleurs de l'arc-en-ciel
    qu'une pierre incolore renvoie, sur quelques facettes loin du visage."""
    cx, cy = 200, 250

    def rayon(i, rx, ry):
        a = math.radians(i * 22.5)
        return cx + math.sin(a) * rx, cy - math.cos(a) * ry

    def ceinture(i):
        """Le bord de la pierre dans cette direction, juste au-delà du corps."""
        a = math.radians(i * 22.5)
        dx, dy, r = math.sin(a), -math.cos(a), 60
        while True:
            x, y = abs(dx) * r, cy + dy * r
            large = bord(y) if y > 216 else 143 * math.sqrt(max(0, 1 - ((216 - y) / 94) ** 2))
            if y >= 368 or x > large or y < 128:
                return cx + dx * r * 1.1, cy + dy * r * (1.1 if dy > 0 else 1)
            r += 0.5

    # Seize directions : les sommets de la table sont aux impaires, les étoiles aux paires.
    table = {i: rayon(i, 98, 88) for i in range(1, 17, 2)}
    etoile = {i: rayon(i, 117, 101) for i in range(0, 16, 2)}
    bout = {i: ceinture(i) for i in range(16)}
    face = lambda c, *p, alpha=1: fill(c, "M " + " L ".join(f"{x:.1f} {y:.1f}" for x, y in p) + " Z", "x", alpha)
    out = []
    # Les éclats des mèches : des triangles entre des lignes brisées, de plus en plus clairs.
    lignes = [[bout[i % 16] for i in range(12, 21)],
              [(10, 96), (62, 74), (112, 100), (158, 62), (204, 96), (250, 60), (296, 98), (342, 70), (392, 98)],
              [(6, 6), (70, 22), (124, -4), (176, 24), (228, -6), (282, 20), (336, -4), (396, 16)],
              [(0, -90), (100, -70), (200, -90), (300, -70), (400, -90)]]
    teintes = [(vif, rubis, rose, grenat, rose, vif, rubis), (rose, vif, pale, rubis, rose, vif, grenat), (pale, vif, rose, pale, rose)]
    for bas, haut, tons in zip(lignes, lignes[1:], teintes):
        a = b = n = 0
        while a < len(bas) - 1 or b < len(haut) - 1:
            monte = a == len(bas) - 1 or b < len(haut) - 1 and haut[b + 1][0] - bas[a][0] < bas[a + 1][0] - haut[b][0]
            suite = haut[b + 1] if monte else bas[a + 1]
            out.append(face(tons[n % len(tons)], bas[a], haut[b], suite))
            a, b, n = a + (not monte), b + monte, n + 1
    # La lumière vient d'en haut à gauche ; à l'opposé, une pierre la renvoie aussi.
    losanges = {1: vif, 3: grenat, 5: rubis, 7: grenat, 9: rubis, 11: grenat, 13: vif, 15: pale}
    demies = {0: (rose, vif), 2: (grenat, rubis), 4: (nuit, vif), 6: (rubis, nuit), 8: (grenat, nuit), 10: (nuit, rubis), 12: (rubis, rose), 14: (rose, rubis)}
    etoiles = {0: rubis, 2: rose, 4: rubis, 6: rubis, 8: nuit, 10: rubis, 12: grenat, 14: vif}
    for i in range(0, 16, 2):
        avant, apres = (i - 1) % 16, i + 1
        out += [face(demies[i][0], etoile[i], bout[avant], bout[i]), face(demies[i][1], etoile[i], bout[i], bout[apres])]
    for i in range(1, 17, 2):
        out.append(face(losanges[i], table[i], etoile[i - 1], bout[i], etoile[(i + 1) % 16]))
    for i in range(0, 16, 2):
        out.append(face(etoiles[i], table[(i - 1) % 16], etoile[i], table[i + 1]))
    # La table, et le fond de la pierre qu'on devine au travers.
    out.append(face(rubis, *table.values()))
    fond = {0: vif, 2: rubis, 4: vif, 6: grenat, 8: rubis, 10: grenat, 12: vif, 14: rose}
    for i in range(0, 16, 2):
        out.append(face(fond[i], (cx, cy), table[(i - 1) % 16], table[i + 1], alpha=0.45))
    for i, feu in enumerate(feux):
        n = 4 + i * 7
        out[n] = [*out[n][:1], feu, *out[n][2:]]
    # Les arêtes accrochent la lumière.
    aretes = [line(pale, 2, [*table[i], *table[i], *table[(i + 2) % 16], *table[(i + 2) % 16]], "xl") for i in (13, 15)]
    return out + [[f, c, 0.8, w, d] for f, c, _, w, d in aretes] + [
        spark(*etoile[14], 17), spark(292, 176, 11), spark(*table[5], 9), spark(84, 312, 10), eclat(*etoile[2], 24), eclat(*etoile[12], 20), eclat(306, 306, 18)]


# Les teintes de chaque pierre, de la nuit au plus clair.
PIERRES = {
    "Rubis": ("#4a0218", "#7d0526", "#b30d35", "#e3204c", "#ff5c7e", "#ffb3c2"),
    "Diamant": ("#7387a8", "#9db1cd", "#c3d3e7", "#dfeaf7", "#f2f8ff", "#ffffff"),
    "Saphir": ("#050f4a", "#0a2088", "#1238b8", "#285cf0", "#6c98ff", "#bed3ff"),
    "Émeraude": ("#02321f", "#055c37", "#0a8a50", "#17b86b", "#5fe3a2", "#baf8d8"),
    "Topaze": ("#5e2503", "#a04c05", "#d97a0a", "#f9a51a", "#ffca58", "#ffecb6"),
    "Améthyste": ("#22063f", "#430f7c", "#6a20b4", "#9440e6", "#bf83ff", "#e6d0ff"),
}
MATIERES = [
    ("Dorée", [
        fill("#fff6cf", SHEEN, "", 0.75), fill("#fff6cf", "M 128 172 C 134 160 144 152 156 148 C 144 160 138 170 134 182 Z", "", 0.6),
        fill("#8a4a06", "M 118 336 C 160 366 240 366 288 330 C 250 352 170 354 118 336 Z", "", 0.4),
        fill("#fff6cf", "M 284 196 C 298 218 304 248 300 280 C 292 262 290 226 284 196 Z", "", 0.4),
        spark(278, 164, 17), spark(106, 316, 13), spark(200, 166, 11), spark(302, 306, 10),
    ]),
    ("Givrée", [
        fill(WHITE, "M 96 236 L 118 176 L 152 150 L 138 196 Z", "", 0.6), fill(WHITE, "M 152 150 L 206 140 L 186 178 L 138 196 Z", "", 0.34),
        fill("#5aa9e6", "M 206 140 L 262 156 L 236 188 L 186 178 Z", "", 0.4), fill(WHITE, "M 262 156 L 300 214 L 268 200 L 236 188 Z", "", 0.42),
        fill("#5aa9e6", "M 92 262 L 112 320 L 132 304 L 116 284 Z", "", 0.4), fill(WHITE, "M 308 250 L 296 316 L 270 306 L 288 280 Z", "", 0.36),
        fill(WHITE, "M 132 334 L 172 342 L 190 362 L 150 356 Z", "", 0.4), fill("#5aa9e6", "M 212 344 L 262 332 L 244 356 L 208 364 Z", "", 0.4),
        spark(120, 170, 15), spark(284, 176, 12), spark(296, 322, 13), spark(104, 300, 9),
    ]),
    ("Crépuscule", [
        fill("#ffe08a", oval(200, 172, 24), "l", 0.9), fill("#ffe08a", oval(200, 172, 34), "lc", 0.3),
        fill("#5a3cc4", "M 96 196 C 122 184 148 192 170 184 C 190 178 214 190 240 182 C 266 176 290 188 304 200 C 270 196 240 200 212 196 C 172 200 130 194 96 196 Z", "", 0.55),
        fill("#ffd0e0", "M 86 304 C 108 292 126 302 146 298 C 134 312 104 316 86 304 Z", "d", 0.55), fill("#ffd0e0", "M 256 330 C 276 318 292 326 306 318 C 300 338 272 344 256 330 Z", "d", 0.55),
        spark(136, 158, 9), spark(268, 156, 11), spark(236, 146, 7),
    ]),
    ("Toxique", [
        fill("#d9ff5c", SHEEN, "", 0.5),
        fill("#2c7a2f", "M 112 186 C 118 168 134 156 150 150 C 150 164 146 170 148 182 C 142 190 138 176 132 184 C 128 200 116 200 112 186 Z", "", 0.4),
        *[line("#e9ff9a", 4, oval(x, y, q), "or") for x, y, q in ((112, 330, 10), (152, 348, 7), (282, 336, 12), (246, 350, 8), (300, 284, 7), (98, 276, 6))],
        *[fill("#e9ff9a", oval(x, y, q), "rl") for x, y, q in ((200, 188, 7), (178, 172, 5), (232, 178, 6), (128, 346, 4), (264, 352, 5))],
    ]),
    ("Nocturne", [
        fill("#ffeeb0", "M 214 142 C 196 144 184 158 186 174 C 188 190 204 198 220 192 C 206 188 200 178 202 166 C 203 156 207 148 214 142 Z", "l"),
        fill("#7a80d8", "M 80 292 C 112 280 132 296 160 338 C 130 350 98 330 80 292 Z", "", 0.22),
        spark(130, 170, 12, "#fff6d8"), spark(272, 170, 14, "#fff6d8"), spark(104, 306, 10, "#fff6d8"), spark(294, 300, 9, "#fff6d8"), spark(240, 154, 7, "#fff6d8"),
        *[fill("#fff6d8", oval(x, y, q), "lc") for x, y, q in ((152, 152, 2.6), (112, 206, 2.6), (300, 220, 2.6), (128, 340, 3), (276, 342, 3), (252, 186, 2.4))],
    ]),
    ("Magma", [
        *[layer for width, color, flags in ((13, "#ff4a12", "l"), (6, "#ffc23a", "lc")) for layer in (
            line(color, width, "M 120 166 L 146 180 L 158 162 L 186 184 L 206 160 L 226 182 L 252 168 L 284 184", flags),
            line(color, width, "M 90 270 L 108 292 L 100 318 L 128 336 L 158 350", flags), line(color, width, "M 108 292 L 126 304", flags),
            line(color, width, "M 306 262 L 294 292 L 302 312 L 272 334 L 240 352", flags), line(color, width, "M 294 292 L 274 302", flags))],
        *[fill("#ffc23a", oval(x, y, q), "rl") for x, y, q in ((118, 330, 5), (288, 326, 6), (212, 190, 4), (96, 260, 4), (304, 250, 4))],
    ]),
    ("Néon", [
        *[line(color, 5, d, flags) for color, d, flags in (
            ("#25f0ff", "M 104 186 C 140 160 260 160 296 186", "l"), ("#25f0ff", "M 126 162 C 160 146 240 146 274 162", "lc"),
            ("#ff2fa8", "M 80 292 C 104 304 116 322 126 346", "l"), ("#ff2fa8", "M 320 292 C 296 304 284 322 274 346", "l"),
            ("#c04bff", "M 80 266 C 110 284 130 308 146 354", "lc"), ("#c04bff", "M 320 266 C 290 284 270 308 254 354", "lc"))],
        *[fill("#ffffff", oval(x, y, 4.5), "lc") for x, y in ((104, 186), (296, 186), (126, 346), (274, 346))],
    ]),
    ("Abysses", [
        fill("#0b4f78", "M 50 300 C 110 288 150 312 200 300 C 250 288 300 310 350 298 L 350 380 L 50 380 Z", "", 0.55),
        # La lumière de la surface danse, et descend en rayons.
        *onde(*[fill("#c9fff4", d, "l", 0.2) for d in ("M 150 128 L 124 300 L 78 300 Z", "M 200 112 L 206 320 L 166 320 Z", "M 250 128 L 314 290 L 278 290 Z")], x=18, kx=0.0, ky=0.01, vite=1.1),
        *onde(*[line(c, w, d, "l") for c, w, d in (("#8ff7ea", 5, "M 86 192 C 116 178 132 200 152 186 C 172 172 188 194 208 180 C 228 168 244 190 264 178 C 280 170 292 182 314 190"), ("#d6fffb", 3.5, "M 108 168 C 134 158 148 174 164 164 C 180 154 196 170 212 160 C 228 152 244 166 272 158"), ("#8ff7ea", 3, "M 78 218 C 100 208 116 224 136 214 C 156 204 172 222 192 212"))], x=7, y=6, kx=0.06, vite=2.2),
        # Des algues qui ondoient, ancrées au fond.
        *[one for d, c, x, y in (("M 104 372 C 84 336 108 316 92 276 C 124 302 108 330 126 372 Z", "#2ec7a6", 112, 372), ("M 122 372 C 114 340 132 328 124 300 C 146 322 134 344 146 372 Z", "#1f9a86", 132, 372), ("M 282 372 C 268 340 290 322 276 288 C 304 314 292 340 304 372 Z", "#2ec7a6", 292, 372), ("M 302 372 C 296 346 312 334 306 312 C 324 332 314 350 320 372 Z", "#1f9a86", 310, 372)) for one in onde(fill(c, d, "", 0.95), x=13, kx=0.02, ky=0.045, vite=2.1, ancre=(x, y), loin=90)],
        # Une méduse se gonfle et flotte.
        *onde(*vit((302, 214), fill("#ff9ae0", "M 284 216 C 284 192 320 192 320 216 C 313 211 308 219 302 214 C 296 219 291 211 284 216 Z", "l", 0.9), fill("#ffe0f6", oval(296, 205, 5.6, 3.2, -24), "l", 0.9), gonfle=0.1, vite=3), *[line("#ff9ae0", 2.6, f"M {x} 216 C {x - 5} 224 {x + 5} 232 {x} 242", "l") for x in (292, 298.5, 305, 311.5)], y=6, x=4, ky=0.07, vite=2.3),
        # Deux poissons traversent, se retournent et reviennent.
        *[one for x, y, k, c, clair, amp, v, q in ((210, 312, 1.0, "#ff8a2a", "#ffe08a", 84, 0.9, 0), (196, 206, 0.8, "#ffd23f", "#fff6c0", 78, 1.15, 2)) for one in bat(x, *vit((x, y), *[fill(e, move(path(d), 0, (0, 0), (x, y), k), "") for e, d in ((c, "M -22 0 C -12 -15 10 -15 20 -2 L 36 -14 L 34 14 L 20 3 C 10 15 -12 14 -22 0 Z"), (clair, "M -2 -11 C 4 -6 4 6 -2 11 L 5 10 C 11 5 11 -5 5 -10 Z"), (INK, oval(-13, -3, 2.8)))], dx=amp, vite=v, phase=q), force=2, vite=v, phase=q - math.pi / 2)],
        pluie(box(60, 150, 280, 220, 4), [("#2f9fd0", 1, 1, 0.8), ("#c9f6ff", 0.72, 1, 0.9), (WHITE, 0.26, 1, 1)], 13, 3.6, ((200, 374), (200, 280), (200, 160)), (1.5, 7.5, 0.5, 5), ecart=(126, 104, 0.04), vague=8),
    ]),
    ("Phénix", [
        # Des plumes de braise, qui frissonnent l'une après l'autre.
        *onde(*[l for y, n, large, c, clair in ((214, 7, 218, "#8f1a10", "#e8541c"), (178, 5, 176, "#b5300f", "#ff8a2a"), (146, 3, 110, "#d9541a", "#ffc23f")) for i in range(n) for x in [200 + (i - (n - 1) / 2) * large / (n - 1)] for l in (fill(c, move(path("M 0 -26 C 17 -12 18 14 0 34 C -18 14 -17 -12 0 -26 Z"), (x - 200) * -0.1, (0, 0), (x, y)), "", 0.85), fill(clair, move(path("M 0 -18 C 10 -8 11 10 0 24 C -11 10 -10 -8 0 -18 Z"), (x - 200) * -0.1, (0, 0), (x, y)), "l", 0.85), line("#fff0b0", 2.4, move(path("M 0 -16 L 0 22"), (x - 200) * -0.1, (0, 0), (x, y)), "l"))], x=3, y=4, kx=0.05, ky=0.05, vite=3),
        # Un vrai feu brûle à ses pieds et lui lèche les flancs.
        brasier(200, 378, 136, 104, 38, 30, 1.05, vague=7), *[brasier(x, 330, 14, 118, 20, 13, 1.0, penche=p, vague=6) for x, p in ((72, 20), (328, -20))],
        braises(200, 350, 110, 210, 15, 5, 2.1),
    ]),
    ("Cosmos", [
        *onde(fill("#7a3cf0", "M 50 236 C 104 140 184 130 226 150 C 272 170 300 150 350 200 L 350 250 C 290 200 250 226 204 206 C 150 184 110 210 50 270 Z", "l", 0.6), fill("#ff6ad0", "M 60 224 C 116 156 184 142 226 160 C 262 176 290 166 340 206 C 280 186 236 200 204 184 C 164 168 122 186 60 224 Z", "l", 0.7),
            fill("#3fb8ff", "M 50 268 C 104 306 140 308 168 380 L 70 380 L 50 340 Z", "l", 0.55), fill("#ff6ad0", "M 350 256 C 300 300 262 310 234 380 L 330 380 L 350 340 Z", "l", 0.55), fill("#ffd0f4", "M 92 210 C 130 176 176 166 214 176 C 184 176 130 190 92 210 Z", "l", 0.6), x=12, y=12, kx=0.03, ky=0.03, vite=1.5),
        # Une galaxie tourne au front.
        *vit((134, 176), *[fill(c, move(path(d), a, (0, 0), (134, 176)), "l", o) for a in (0, 180) for c, d, o in (("#9fe8ff", "M 0 0 C 8 -18 30 -16 36 4 C 28 -8 14 -6 0 0 Z", 0.9), ("#ffb0ec", "M 0 0 C 18 -6 26 10 18 24 C 18 10 10 4 0 0 Z", 0.9))], spin=0.9), *vit((134, 176), fill("#fffbe6", oval(134, 176, 7), "l"), gonfle=0.25, vite=3),
        # Une planète et sa lune ; l'anneau passe derrière puis devant.
        *vit((276, 172), line("#fff0d0", 4, souple(tournant(276, 172, 28, 180, 360, 7, 8)), "l"), fill("#c95f22", oval(276, 172, 18), "l"), fill("#ffc27a", oval(273, 169, 14), "l"), fill("#fff0d0", oval(268, 164, 4), "l"), line("#fff0d0", 4, souple(tournant(276, 172, 28, 0, 180, 7, 8)), "l"), tourne=8, dy=5, vite=1.5), *vit((276, 172), fill("#9fe8ff", oval(276, 138, 5.5), "l"), spin=1.4),
        lueur("M 60 150 C 140 190 250 290 350 330", "#9fe8ff", 14, 3.4, 0.35, part=0.45), lueur("M 340 210 C 280 260 180 320 90 350", "#ffb0ec", 11, 4.6, 0.35, retard=0.5, part=0.4),
        poussiere(200, 250, 128, 116, 22, 16, 2.4, "l", (WHITE, "#ffe9a8", "#9fe8ff", "#ffb0ec"), 0),
        *[fill(WHITE, oval(x, y, q), "lc") for x, y, q in ((172, 180, 2.8), (106, 226, 2.6), (300, 226, 2.6), (128, 344, 2.6), (270, 346, 3), (92, 262, 2.4), (226, 150, 2.4))],
    ]),
    ("Bonbon", [
        *[line(c, 9, move(path("M -9 0 L 9 0"), a, (0, 0), (x, y))) for x, y, a, c in (
            (112, 190, 30, "#5ad0ff"), (146, 160, -40, WHITE), (182, 172, 70, "#ffe04a"), (214, 150, 10, "#7de0a0"), (246, 172, -60, WHITE), (282, 172, 35, "#ffe04a"), (300, 204, 80, "#5ad0ff"),
            (76, 262, 60, "#ffe04a"), (92, 300, -20, WHITE), (118, 334, 40, "#7de0a0"), (158, 352, -30, "#5ad0ff"), (200, 356, 15, "#ffe04a"), (244, 350, 60, WHITE), (282, 332, -45, "#5ad0ff"), (308, 300, 25, "#7de0a0"), (324, 262, -70, WHITE))],
        fill(WHITE, SHEEN, "", 0.45), spark(268, 152, 12), spark(136, 312, 9),
    ]),
    ("Tigrée", [
        *[fill("#2a1408", d, "m") for d in ("M 64 214 C 86 214 104 220 116 230 C 100 230 82 232 60 238 Z", "M 60 258 C 78 262 90 270 96 282 C 84 278 72 278 60 282 Z", "M 70 306 C 90 304 108 312 118 326 C 102 322 90 324 78 330 Z", "M 96 344 C 116 338 134 344 146 358 C 130 354 118 356 106 356 Z", "M 144 146 C 154 156 160 170 160 184 C 150 174 140 166 128 158 Z")],
        fill("#2a1408", "M 190 134 L 210 134 C 210 154 206 170 200 184 C 194 170 190 154 190 134 Z"),
    ]),
    ("Léopard", [
        *[layer for x, y, r, a in ((104, 194, 13, 20), (146, 164, 12, -20), (200, 158, 13, 10), (254, 166, 12, 40), (296, 196, 13, 0), (84, 284, 12, 30), (112, 326, 14, -15), (158, 350, 11, 20), (242, 350, 12, -30), (288, 326, 14, 15), (318, 282, 12, -40), (72, 236, 10, 0), (328, 238, 10, 20)) for layer in (
            fill("#8a4a14", oval(x, y, r * 0.75, r * 0.6, a), "", 0.75), line("#3a1c08", 6, move(path(f"M {-r} 0 C {-r} {-r} {r * 0.4} {-r * 1.1} {r * 0.8} {-r * 0.4}"), a, (0, 0), (x, y))), line("#3a1c08", 6, move(path(f"M {r} {r * 0.3} C {r * 0.6} {r * 1.1} {-r * 0.4} {r} {-r * 0.6} {r * 0.7}"), a, (0, 0), (x, y))))],
    ]),
    ("Pastèque", [
        *[fill("#1a0c10", move(path("M 0 -10 C 7 -2 7 8 0 10 C -7 8 -7 -2 0 -10 Z"), a, (0, 0), (x, y))) for x, y, a in ((116, 188, 12), (156, 160, -14), (204, 172, 8), (248, 158, -10), (288, 192, 18), (92, 276, -12), (120, 300, 16), (282, 302, -14), (312, 270, 10), (160, 192, 20), (246, 190, -20))],
        fill("#f2ffd8", "M 76 312 C 130 340 270 340 324 312 L 318 326 C 268 350 132 350 82 326 Z", "", 0.9), fill(WHITE, SHEEN, "", 0.35),
    ]),
    ("Mousse", [
        *[fill(c, oval(x, y, rx, ry)) for x, y, rx, ry, c in ((104, 330, 34, 17, "#3f7d3a"), (160, 352, 36, 14, "#5a9a48"), (232, 352, 38, 15, "#3f7d3a"), (296, 332, 32, 18, "#5a9a48"), (134, 158, 32, 14, "#5a9a48"), (260, 160, 34, 15, "#3f7d3a"))],
        *[layer for x, y in ((96, 312), (300, 312), (268, 146)) for layer in (fill("#f0e2c8", box(x - 4, y - 4, 8, 16, 3)), fill("#d8323a", f"M {x - 14} {y} C {x - 14} {y - 20} {x + 14} {y - 20} {x + 14} {y} Z"), fill(WHITE, oval(x - 4, y - 8, 2.8)), fill(WHITE, oval(x + 5, y - 5, 2.2)))],
        *flower(140, 146, 11, WHITE, GOLD, 10), *flower(172, 340, 10, "#ffb0cc", GOLD, 30), fill("#a8e05f", oval(114, 200, 14, 6, -40), "", 0.8), fill("#a8e05f", oval(296, 214, 13, 6, 50), "", 0.8),
    ]),
    ("Sakura", [
        line("#6a3a34", 7, "M 330 190 C 300 186 276 176 256 152"), line("#6a3a34", 5, "M 292 182 C 286 194 284 202 286 214"), *flower(258, 156, 17, "#ffe4ee", "#e0507a", 10), *flower(288, 186, 19, "#ff9abc", "#fff2c2", 40), *flower(308, 214, 14, "#ffe4ee", "#e0507a", 0),
        *[fill(c, move(path("M 0 -11 C 9 -5 8 7 0 11 C -8 7 -9 -5 0 -11 Z"), a, (0, 0), (x, y)), "d") for x, y, a, c in ((110, 186, 40, "#ffe4ee"), (142, 160, -30, "#ff9abc"), (90, 288, 70, "#ff9abc"), (118, 332, 20, "#ffe4ee"), (166, 352, -50, "#ff9abc"), (248, 350, 60, "#ffe4ee"), (292, 318, -20, "#ff9abc"))],
    ]),
    ("Marbre", [
        *[line("#8a92a8", w, d) for w, d in ((6, "M 96 170 C 118 196 112 214 132 226 C 104 250 112 282 90 306"), (4, "M 112 210 C 96 220 88 234 72 238"), (5, "M 250 142 C 262 164 292 172 300 200 C 306 224 318 236 326 244"), (3.5, "M 300 200 C 290 208 286 214 284 222"), (5, "M 132 364 C 146 344 176 348 190 336"), (4, "M 318 292 C 296 306 290 330 262 352"), (3, "M 158 146 C 168 160 186 164 192 178"))],
        *[line(GOLD, 2.5, d) for d in ("M 100 168 C 122 194 116 212 136 226", "M 254 142 C 266 164 296 172 304 200", "M 314 296 C 292 310 286 332 258 354")], fill(WHITE, SHEEN, "", 0.6),
        eclat(124, 208, 16), eclat(288, 186, 14), eclat(270, 340, 14),
    ]),
    ("Arc-en-ciel", [
        *[line(c, 11, demi(200, 286, 128 - i * 9.5, 124 - i * 9.5)) for i, c in enumerate(("#ff4a5e", "#ff9a2e", "#ffe04a", "#5fd06a", "#3fa8f0", "#8a5cf0"))],
        *[fill(WHITE, oval(x, y, rx, ry), "", 0.92) for x, y, rx, ry in ((92, 312, 32, 19), (124, 328, 32, 17), (86, 334, 24, 14), (308, 312, 32, 19), (276, 328, 32, 17), (314, 334, 24, 14))],
    ]),
    ("Rubis", brillant(*PIERRES["Rubis"])),
    ("Circuit", [
        *[line("#5affb0", 5, d, "ml") for d in ("M 62 226 L 92 226 L 108 206 L 108 178", "M 70 292 L 92 292 L 108 310 L 108 338", "M 156 362 L 156 344 L 138 328", "M 164 140 L 164 164 L 148 180")],
        *[fill("#d8ffea", oval(x, y, 7.5), "mlc") for x, y in ((108, 176), (108, 340), (136, 326), (146, 182))], fill("#0a1f18", box(178, 142, 44, 34, 6)), line("#5affb0", 4, box(178, 142, 44, 34, 6), "ol"), fill("#5affb0", box(191, 152, 18, 14, 3), "lc"), line("#5affb0", 4, "M 200 344 L 200 366", "l"),
    ]),
    ("Fantôme", [
        fill(WHITE, SHEEN, "l", 0.6),
        # Une brume monte du sol et traîne.
        *onde(fill("#8aa8e8", "M 50 296 C 100 322 122 308 146 334 C 170 356 196 336 226 352 C 256 360 296 340 350 292 L 350 380 L 50 380 Z", "l", 0.5), fill("#d9e6ff", "M 50 326 C 90 342 130 332 160 350 C 200 362 250 344 280 352 C 310 352 330 336 350 326 L 350 380 L 50 380 Z", "l", 0.55), x=14, y=9, kx=0.035, vite=1.6),
        pluie(box(60, 260, 280, 110, 4), [("#c9dcff", 1, 1, 0.3), (WHITE, 0.6, 1, 0.3)], 10, 4.2, ((200, 362), (200, 330), (200, 280)), (8, 26, 0.5, 6), ecart=(120, 130, 0.1), vague=18, fond=True),
        # Des fantômes errent et leur drap flotte.
        *[one for x, y, s, amp, v, q in ((150, 176, 1.15, 30, 0.9, 0), (262, 190, 0.9, 30, 1.1, 2.2), (106, 318, 0.95, 26, 1.0, 4), (290, 322, 1.15, 28, 0.8, 1)) for one in bat(x, *onde(*vit((x, y), *[fill(c, move(path(d), 0, (0, 0), (x, y), s), f, a) for c, d, f, a in (("#8aa8e8", "M 0 -24 C 19 -24 20 -4 19 22 C 12 14 8 14 3 22 C -2 14 -8 14 -12 22 C -14 16 -18 16 -20 22 C -20 -4 -19 -24 0 -24 Z", "l", 0.7), (WHITE, "M 0 -20 C 15 -20 16 -4 15 16 C 10 10 7 10 3 16 C -2 10 -7 10 -10 16 C -12 12 -14 12 -16 16 C -16 -4 -15 -20 0 -20 Z", "l", 0.95),
                ("#33406e", oval(-7, -5, 2.8, 4), "", 1), ("#33406e", oval(3, -5, 2.8, 4), "", 1), ("#33406e", oval(-2, 4, 2.6, 3.4), "", 1))], dx=amp, dy=7, vite=v, phase=q), x=3.5, y=2, ky=0.13, kx=0.08, vite=4, ancre=(x, y - 16), loin=34), force=0.3, vite=v, phase=q - math.pi / 2)],
        # Des feux follets.
        pluie(box(60, 130, 280, 240, 4), [("#5a8aff", 1, 1, 0.6), ("#a8f0ff", 0.62, 1, 0.9), (WHITE, 0.3, 1, 1)], 7, 3.4, ((200, 320), (200, 250), (200, 170)), (1, 6.5, 0.4, 1), ecart=(110, 90, 0.35), pointe=0.9, vague=16),
    ]),
    ("Aurore", [
        # Des rideaux de lumière ondulent, et des colonnes y passent.
        *onde(*[fill(c, d, "l", a) for c, d, a in (("#1fc79a", "M 50 250 C 100 150 146 196 178 152 C 206 124 236 184 270 150 C 292 138 318 172 350 210 L 350 262 C 300 200 272 232 244 226 C 206 216 196 250 164 240 C 126 230 108 240 50 300 Z", 0.5), ("#4dffb8", "M 50 236 C 104 158 146 200 178 162 C 206 134 236 184 270 160 C 292 148 318 172 350 200 C 296 182 272 204 244 200 C 206 190 196 222 164 214 C 126 206 100 220 50 262 Z", 0.8), ("#d9fff0", "M 60 232 C 108 172 146 206 178 170 C 206 144 236 190 270 168 C 288 160 300 172 330 190 C 296 172 272 186 250 184 C 214 178 192 206 164 198 C 130 192 104 206 60 232 Z", 0.5),
                ("#ff7ae0", "M 80 200 C 124 146 156 166 184 140 C 214 120 246 152 300 140 C 256 172 226 160 202 172 C 170 190 136 176 80 200 Z", 0.7), ("#4dffb8", "M 50 286 C 108 322 134 306 170 346 C 138 366 80 350 50 320 Z", 0.65), ("#7a9aff", "M 350 276 C 300 310 262 308 228 348 C 284 366 328 340 350 310 Z", 0.75), ("#ff7ae0", "M 350 300 C 310 326 280 328 250 352 C 290 360 330 346 350 326 Z", 0.5))],
            *[line("#e0fff2", 3, f"M {x} {y} L {x + 2} {y + 34}", "lc") for x, y in ((98, 196), (128, 178), (164, 168), (208, 152), (248, 166), (286, 160), (312, 184))], x=10, y=15, kx=0.045, ky=0.01, vite=1.9),
        *[vive("M 50 250 C 104 150 146 190 178 152 C 206 124 236 174 270 150 C 292 138 318 162 350 190 L 350 262 C 296 210 272 232 244 226 C 206 216 196 250 164 240 C 126 230 100 240 50 290 Z", "reflet", [("#c9fff0", 0.45, 0, 26), ("#ffffff", 0.4, 30, 9), ("#ffb8f0", 0.5, 60, 16)], [5.2, 0.9, 0.12, 0]), vive("M 50 286 C 108 322 134 306 170 346 C 138 366 80 350 50 320 Z", "reflet", [("#e0fff2", 0.6, 0, 16)], [4.1, 0.6, 0.12, 0.4])],
        lueur("M 330 140 C 250 200 170 260 90 300", "#c9fff0", 10, 5.0, 0.3, retard=0.3, part=0.3), poussiere(200, 250, 126, 110, 16, 13, 2.8, "l", (WHITE, "#c9fff0", "#ffd0f6"), 4),
    ]),
    # Les quatre suivantes ne se gagnent qu'en saison (voir SAISONS).
    ("Boule à neige", [
        # La neige tombe derrière le décor, puis devant.
        pluie(box(60, 130, 280, 240, 4), [("#dcecff", 1, 1, 0.9)], 16, 5.2, ((200, 128), (206, 230), (200, 322)), (3, 3.6, 0.5, 3), "l", ecart=(120, 132, 0.05), vague=14),
        fill("#e9f4ff", "M 50 306 C 112 292 150 318 200 308 C 252 298 288 318 350 304 L 350 380 L 50 380 Z", "", 0.95), fill("#b9d6f2", "M 50 334 C 134 350 250 356 350 330 L 350 380 L 50 380 Z", "", 0.8),
        *[one for x, y, z, q in ((98, 316, 1, 0), (300, 314, 1.1, 1.5), (128, 330, 0.7, 3), (270, 332, 0.7, 4.4)) for one in (fill("#6d4a2a", move(path("M -4 0 L 4 0 L 4 12 L -4 12 Z"), 0, (0, 0), (x, y), z)), *vit((x, y), *[fill(c, move(path(f"M 0 {t - 22} L {w} {t} L {-w} {t} Z"), 0, (0, 0), (x, y), z)) for c, t, w in (("#1f6b58", 2, 20), ("#2a8a70", -12, 16), ("#3aa888", -26, 11))], fill(WHITE, move(path("M 0 -48 L 6 -36 L -6 -36 Z"), 0, (0, 0), (x, y), z)), tourne=3, vite=1.7, phase=q),
            # Une guirlande y clignote.
            *[one for i, (a, b, c) in enumerate(((-9, -2, "#ff5a6e"), (6, -5, "#ffd23f"), (-4, -16, "#6fe3ff"), (5, -28, "#ff8ae0"))) for one in vit((x + a * z, y + b * z), fill(c, oval(x + a * z, y + b * z, 3 * z), "l"), gonfle=0.45, vite=4, phase=i * 1.6 + q)])],
        fill(WHITE, SHEEN, "l", 0.45), fill(WHITE, "M 128 172 C 134 160 144 152 156 148 C 144 160 138 170 134 182 Z", "l", 0.5),
        *[one for x, y, r, v in ((140, 178, 13, 0.6), (274, 176, 15, -0.5), (200, 152, 10, 0.8)) for one in vit((x, y), *[line("#cfe8ff", 3, move(path(f"M {-r} 0 L {r} 0"), a, (0, 0), (x, y)), "l") for a in (0, 60, 120)], spin=v)],
        pluie(box(60, 130, 280, 240, 4), [(WHITE, 1, 1, 1)], 20, 4.0, ((200, 128), (192, 250), (200, 372)), (4, 5.4, 0.5, 4), "l", ecart=(124, 134, 0.05), vague=18),
    ]),
    ("Coquelicots", [
        fill("#8fc46a", "M 50 340 C 110 322 150 346 200 336 C 250 326 300 346 350 332 L 350 380 L 50 380 Z", "", 0.7), fill("#5a9a48", "M 50 358 C 120 344 170 364 230 354 C 280 346 310 360 350 352 L 350 380 L 50 380 Z", "", 0.8),
        # Le vent couche le champ : chaque tige plie depuis le sol.
        *[one for x, y, r, pied, q in ((98, 294, 23, 104, 0), (146, 320, 17, 146, 1), (258, 318, 18, 254, 2), (302, 288, 23, 298, 3), (200, 346, 15, 202, 4)) for one in onde(line("#3f7d3a", 5, f"M {pied} 366 C {pied - 4} {(y + 366) / 2 + 10} {x + 3} {(y + 366) / 2} {x} {y}"), fill("#5a9a48", oval((x + pied) / 2 + 12, (y + 400) / 2, 15, 5, -34)),
            *[fill(c, oval(x + dx * r, y + dy * r, r * 0.72, r * 0.62)) for c, dx, dy in (("#a8142a", -0.5, 0.1), ("#a8142a", 0.5, 0.1), ("#d81f34", 0, -0.42), ("#f5485a", 0, 0.42))], fill("#ff8f9c", oval(x - r * 0.1, y + r * 0.62, r * 0.4, r * 0.16), "", 0.7), fill("#231018", oval(x, y, r * 0.32)), *[fill("#ffd34f", oval(x + math.cos(a) * r * 0.24, y + math.sin(a) * r * 0.24, r * 0.06)) for a in (0, 1.05, 2.1, 3.14, 4.2, 5.24)],
            x=15, y=3, kx=0.012, vite=1.9, ancre=(x, 366), loin=-80)],
        *[one for x, y, r, v in ((262, 164, 16, 1), (134, 172, 15, 2)) for one in vit((x, y), *[fill(c, oval(x + dx * r, y + dy * r, r * 0.72, r * 0.62)) for c, dx, dy in (("#a8142a", -0.5, 0.1), ("#a8142a", 0.5, 0.1), ("#d81f34", 0, -0.42), ("#f5485a", 0, 0.42))], fill("#231018", oval(x, y, r * 0.32)), fill(GOLD, oval(x, y, r * 0.12)), tourne=14, dy=4, vite=1.7, phase=v)],
        # Un papillon volette, des pétales et du pollen passent.
        *[one for s in (-1, 1) for one in bat(200, *onde(fill("#3f5fd0", move(path("M 0 0 C 6 -20 26 -22 26 -8 C 26 2 14 6 0 2 Z"), 0, (0, 0), (200, 206)) if s > 0 else miroir(move(path("M 0 0 C 6 -20 26 -22 26 -8 C 26 2 14 6 0 2 Z"), 0, (0, 0), (200, 206)))), fill("#9fc4ff", (lambda d: d if s > 0 else miroir(d))(move(path("M 4 -3 C 9 -14 21 -16 21 -8 C 21 -1 13 2 4 -3 Z"), 0, (0, 0), (200, 206))), "l"), fill("#3f5fd0", (lambda d: d if s > 0 else miroir(d))(move(path("M 0 2 C 14 4 20 12 14 18 C 8 22 2 14 0 2 Z"), 0, (0, 0), (200, 206)))), x=0, y=9, vite=2.2), force=0.75, vite=13)], *onde(line(INK, 3.4, "M 200 200 L 200 220"), y=9, vite=2.2),
        pluie(box(60, 130, 280, 240, 4), [("#e02a3c", 1, 1, 1), ("#ff8f9c", 1, 1, 1)], 9, 4.6, ((150, 126), (190, 240), (260, 380)), (5, 7.5, 0.5, 5), "", ecart=(110, 110, 0.2), pointe=0.7, vague=22, une=True), pluie(box(60, 130, 280, 240, 4), [("#fff2a8", 1, 1, 1)], 10, 3.0, ((200, 350), (210, 260), (220, 180)), (0.5, 3, 0.5, 0.5), ecart=(120, 110, 0.3), vague=14),
        fill("#fff8d8", SHEEN, "", 0.4),
    ]),
    ("Lagon", [
        # Le soleil rayonne, la mer roule, les reflets courent.
        *vit((200, 168), *[fill("#ffe9a0", move(path("M -5 -32 L 5 -32 L 0 -54 Z"), a, (0, 0), (200, 168)), "l", 0.9) for a in range(0, 360, 36)], spin=0.35), *vit((200, 168), fill("#ffe08a", oval(200, 168, 32), "l", 0.4), gonfle=0.1, vite=2), fill("#ffe08a", oval(200, 168, 23), "l", 0.95), fill("#fff8d8", oval(195, 162, 11), "l", 0.8),
        *onde(fill("#0a7596", "M 20 264 C 60 250 100 278 140 264 C 180 250 220 278 260 264 C 300 250 340 278 380 264 L 380 390 L 20 390 Z", "", 0.75), x=10, y=5, kx=0.04, vite=2.2),
        *onde(fill("#14a8c9", "M 20 288 C 60 274 100 300 140 288 C 180 276 220 300 260 288 C 300 276 340 300 380 288 L 380 390 L 20 390 Z", "", 0.85), line("#e6fffb", 5, "M 20 288 C 60 274 100 300 140 288 C 180 276 220 300 260 288 C 300 276 340 300 380 288", "l"), x=14, y=6, kx=0.045, vite=-2.6),
        *onde(fill("#43d9dc", "M 20 314 C 60 302 100 326 140 314 C 180 302 220 326 260 314 C 300 302 340 326 380 314 L 380 390 L 20 390 Z", "", 0.9), line(WHITE, 4, "M 20 314 C 60 302 100 326 140 314 C 180 302 220 326 260 314 C 300 302 340 326 380 314", "l"), x=16, y=6, kx=0.05, vite=3),
        fill("#f3dca4", "M 50 346 C 130 326 176 350 214 344 C 256 338 290 346 350 334 L 350 390 L 50 390 Z"), *onde(line(WHITE, 5, "M 40 345 C 130 325 176 349 214 343 C 256 337 290 345 360 333", "l"), y=4, x=6, kx=0.05, vite=2.4),
        # Le palmier plie dans la brise.
        *onde(fill("#7a4a2b", "M 276 350 C 272 304 276 276 284 250 L 293 254 C 286 280 286 306 290 350 Z"), *[line("#5a3319", 2.4, f"M {278 + i * 0.6} {335 - i * 16} L {287 + i * 0.6} {331 - i * 16}") for i in range(5)], *[fill(c, move(path("M 0 0 C 12 -18 34 -18 48 -2 C 32 -5 14 2 0 0 Z"), a, (0, 0), (289, 252), 0.95)) for c, a in (("#1f7d4a", 200), ("#1f7d4a", -30), ("#2fa862", 160), ("#2fa862", 20), ("#3fc476", 235), ("#3fc476", 275))], *[fill("#8a5230", oval(x, y, 5)) for x, y in ((284, 258), (293, 260))], x=9, y=4, kx=0.05, vite=2.1, ancre=(284, 350), loin=-120),
        fill("#ff7a5c", star(130, 356, 13, 0.5, 12)), fill(WHITE, SHEEN, "", 0.4), poussiere(200, 300, 124, 34, 16, 11, 1.5, "l", (WHITE, "#fff6c0"), 0),
        *[one for x, y, k, v in ((126, 180, 1, 0), (152, 160, 0.7, 1.4)) for one in onde(*vit((x, y), line(WHITE, 3.6 * k, move(path("M -15 -5 C -10 -11 -4 -7 0 0 C 4 -7 10 -11 15 -5"), 0, (0, 0), (x, y), k)), dx=18, dy=5, vite=0.9, phase=v), y=6, vite=7, ancre=(x, y), loin=16)],
    ]),
    ("Érable", [
        # Chaque feuille frémit à son heure ; d'autres se détachent et tournoient.
        *[one for i, (x, y, r, a, c, d, clair) in enumerate(((108, 188, 26, -24, "#e23a1c", "#8f1c0c", "#ff7a4a"), (156, 158, 19, 18, "#ffc23a", "#b56a10", "#fff0a0"), (206, 170, 23, -8, "#ff7a1c", "#a8400c", "#ffc06a"), (262, 164, 21, 30, "#e23a1c", "#8f1c0c", "#ff7a4a"), (298, 200, 22, -14, "#ffc23a", "#b56a10", "#fff0a0"), (86, 290, 23, 34, "#ffc23a", "#b56a10", "#fff0a0"), (124, 330, 25, -18, "#ff7a1c", "#a8400c", "#ffc06a"), (172, 350, 17, 22, "#e23a1c", "#8f1c0c", "#ff7a4a"), (236, 348, 20, -30, "#ffc23a", "#b56a10", "#fff0a0"), (284, 326, 25, 14, "#e23a1c", "#8f1c0c", "#ff7a4a"), (316, 278, 20, -8, "#ff7a1c", "#a8400c", "#ffc06a")))
            for put in [lambda d_, x=x, y=y, r=r, a=a: move(path(d_), a, (0, 0), (x, y), r)] for one in bat(x, *vit((x, y + r), *[fill(e, put("M 0 -1 L 0.2 -0.55 L 0.5 -0.7 L 0.45 -0.2 L 0.95 -0.3 L 0.72 0.05 L 0.85 0.25 L 0.3 0.5 L 0.35 0.66 L 0 0.58 L -0.35 0.66 L -0.3 0.5 L -0.85 0.25 L -0.72 0.05 L -0.95 -0.3 L -0.45 -0.2 L -0.5 -0.7 L -0.2 -0.55 Z")) for e in (c,)],
                fill(clair, put("M 0 -1 L -0.2 -0.55 L -0.5 -0.7 L -0.45 -0.2 L -0.95 -0.3 L -0.72 0.05 L -0.85 0.25 L -0.3 0.5 L 0 0.5 Z"), "", 0.4), *[line(d, 2.2, put(v)) for v in ("M 0 -0.6 L 0 1", "M 0 0.35 L 0.5 -0.05", "M 0 0.35 L -0.5 -0.05")], tourne=13, dy=3, vite=1.9, phase=i * 1.1), force=0.28, vite=1.5, phase=i * 1.7)],
        *[one for i, (x, y, r, c, d) in enumerate(((150, 224, 15, "#ffb02e", "#a85a0c"), (246, 236, 17, "#e8481c", "#8f1c0c"), (206, 300, 14, "#ff8a2a", "#a8400c"))) for one in bat(x, *vit((x, y), *[fill(c, move(path("M 0 -1 L 0.2 -0.55 L 0.5 -0.7 L 0.45 -0.2 L 0.95 -0.3 L 0.72 0.05 L 0.85 0.25 L 0.3 0.5 L 0.35 0.66 L 0 0.58 L -0.35 0.66 L -0.3 0.5 L -0.85 0.25 L -0.72 0.05 L -0.95 -0.3 L -0.45 -0.2 L -0.5 -0.7 L -0.2 -0.55 Z"), 0, (0, 0), (x, y), r)), line(d, 2, move(path("M 0 -0.6 L 0 1"), 0, (0, 0), (x, y), r))], dx=34, dy=22, vite=1.1, phase=i * 2, tourne=70), force=1.6, vite=2.6, phase=i)],
        pluie(box(60, 130, 280, 240, 4), [("#ffc23a", 1, 1, 1), ("#ff7a1c", 1, 1, 1), ("#e23a1c", 1, 1, 1)], 11, 4.2, ((170, 124), (230, 240), (210, 384)), (4, 7, 0.5, 5), "", ecart=(120, 110, 0.2), pointe=0.9, vague=26, une=True),
        reflet(BALAYE, "#ffe9a8", 34, 6.0, 0.5, 28, alpha=0.3), fill("#fff0d0", SHEEN, "", 0.35),
    ]),
    ("Paillettes", [
        fill("#ffd6ec", SHEEN, "l", 0.6), *[fill(c, oval(x, y, r), "lc") for c, x, y, r in (("#ffe9a8", 124, 178, 4), ("#ffffff", 150, 160, 3.4), ("#ffb0e8", 178, 172, 4.4), ("#ffffff", 206, 154, 3.6), ("#ffe9a8", 236, 170, 4.2), ("#c9f0ff", 262, 162, 3.6), ("#ffffff", 288, 186, 4.4), ("#ffb0e8", 306, 216, 3.8), ("#ffe9a8", 86, 214, 3.8), ("#c9f0ff", 80, 252, 4.2), ("#ffffff", 84, 292, 3.8), ("#ffe9a8", 104, 324, 4.4), ("#ffb0e8", 130, 344, 3.8), ("#ffffff", 158, 354, 4.2), ("#c9f0ff", 190, 348, 3.6), ("#ffe9a8", 220, 356, 4.2), ("#ffffff", 250, 344, 3.8), ("#ffb0e8", 278, 334, 4.4), ("#ffe9a8", 304, 308, 4), ("#c9f0ff", 320, 276, 3.8), ("#ffffff", 316, 244, 3.4), ("#ffffff", 200, 186, 3.4), ("#ffe9a8", 160, 190, 3.2), ("#ffb0e8", 246, 194, 3.4))],
        *vit((200, 246), spark(112, 200, 15), spark(280, 168, 17), spark(196, 164, 11), spark(302, 326 - 14, 14), spark(114, 312, 13), spark(206, 340, 12), tourne=1.5, vite=1.6),
    ]),
    ("Licorne", [
        *[one for i, (c, y) in enumerate((("#ffb0dc", 178), ("#c9b0ff", 206), ("#a8e4ff", 304), ("#b8ffd9", 332))) for one in vit((200, y), line(c, 13, {178: "M 118 184 C 146 164 170 190 200 176 C 230 162 256 188 282 174", 206: "M 90 214 C 122 192 160 214 200 202 C 240 190 282 214 312 204", 304: "M 84 298 C 94 310 104 316 116 312", 332: "M 124 332 C 146 344 172 330 200 340 C 228 350 254 336 276 332"}[y], "l"), dx=4, dy=3, vite=1.6, phase=i * 0.9)],
        fill(WHITE, SHEEN, "l", 0.55), *vit((292, 292), fill("#ffffff", star(296, 296, 15, 0.5, 12), "lc"), tourne=14, vite=1.8), spark(138, 160, 13), spark(256, 150, 15), spark(306, 246, 11), spark(92, 268, 10),
    ]),
    ("Nacre", [
        fill(WHITE, SHEEN, "l", 0.8),
        # Ses couleurs coulent comme sur un coquillage.
        *onde(fill("#ffc4e0", "M 140 140 C 200 128 272 140 320 190 C 262 178 220 176 186 190 C 154 198 130 172 140 140 Z", "l", 0.7), fill("#b0e8ff", "M 50 270 C 92 312 122 326 160 330 C 200 334 244 344 300 326 C 252 372 160 380 108 350 C 72 328 54 306 50 270 Z", "l", 0.75), fill("#d9c4ff", "M 346 210 C 348 262 328 314 280 342 C 296 300 302 262 346 210 Z", "l", 0.75), fill("#c4ffe4", "M 204 132 C 244 140 280 154 308 184 C 262 168 236 168 212 168 C 194 160 196 142 204 132 Z", "l", 0.7), fill("#ffe6b8", "M 60 224 C 76 250 110 262 150 250 C 120 284 78 276 56 256 Z", "l", 0.6), fill("#ffd0ec", "M 170 346 C 210 330 260 340 300 300 C 290 350 230 376 170 346 Z", "l", 0.6), x=14, y=12, kx=0.03, ky=0.03, vite=1.7),
        # Un arc-en-ciel la balaie.
        vive(BALAYE, "reflet", [("#ffb0d8", 0.6, 0, 24), ("#ffe6a8", 0.6, 22, 20), ("#b8ffdc", 0.6, 42, 20), ("#a8dcff", 0.6, 62, 20), ("#d4baff", 0.6, 82, 24), (WHITE, 0.75, 104, 7)], [5.0, 0.62, 0.45, 0]),
        fill(WHITE, oval(134, 172, 13, 8, -38), "l", 0.95), fill(WHITE, oval(114, 196, 5, 4), "l", 0.9), poussiere(200, 250, 126, 112, 14, 19, 2.0, "l", (WHITE, "#fff6d8", "#ffe0f2"), 0),
    ]),
    ("Diamant", [*brillant(*PIERRES["Diamant"], feux=("#ffc9dc", "#bfe4ff", "#ffe9b0", "#c9f5dc", "#d9ccff", "#ffd3c2", "#bdf0f5")),
        # Ses feux : la lumière se brise en couleurs en le traversant, et chaque arête s'allume.
        vive(BALAYE, "reflet", [(WHITE, 0.7, 0, 20), ("#ff9ac0", 0.5, 17, 9), ("#ffe08a", 0.5, 26, 9), ("#9ff0c0", 0.5, 35, 9), ("#8fd0ff", 0.5, 44, 9), ("#c9a8ff", 0.5, 53, 9), (WHITE, 0.85, 66, 5)], [3.8, 0.5, 0.5, 0]),
        vive(BALAYE, "reflet", [(WHITE, 0.45, 0, 12), (WHITE, 0.6, 14, 4)], [5.1, 0.4, -0.6, 0.5]),
        poussiere(200, 250, 130, 116, 18, 24, 1.5, "l", (WHITE, WHITE, "#d9f2ff", "#fff0c8", "#ffd9ec"), 0),
    ]),
    ("Saphir", brillant(*PIERRES["Saphir"])),
    ("Émeraude", brillant(*PIERRES["Émeraude"])),
    ("Topaze", brillant(*PIERRES["Topaze"])),
    ("Améthyste", brillant(*PIERRES["Améthyste"])),
]

# --- Barbes : sous la bouche ---------------------------------------------------------------------
# Le visage se peint par-dessus : la bouche reste visible.

POIL, CLAIR, SOMBRE = "#5b3420", "#84502f", "#3c2013"
JOUES = "M 66 250 C 68 280 92 292 124 292 C 152 292 168 284 184 284 C 192 284 196 288 200 288 C 204 288 208 284 216 284 C 232 284 248 292 276 292 C 308 292 332 280 334 250"


def meches(color, width, *lines, flags="u"):
    return [line(color, width, d, flags) for d in lines]


def moustache(color, light):
    return [
        fill(color, "M 200 292 C 188 278 164 280 150 296 C 142 306 128 306 118 298 C 116 314 136 326 158 321 C 178 317 192 310 200 304 Z", "mu"),
        line(light, 4, "M 190 294 C 174 288 162 296 150 308", "mu"),
    ]


BARBES = [
    ("Barbe de 3 jours", [
        fill(SOMBRE, JOUES + " C 326 322 286 362 200 364 C 114 362 74 322 66 250 Z", "u", 0.2),
        *[line(SOMBRE, 3.2, f"M {x} {y} L {x + (x - 200) * 0.03:.1f} {y + 6}", "u")
          for row, y in enumerate(range(296, 360, 11)) for k in range(-9, 10)
          for x in [200 + k * 13 + (6 if row % 2 else 0)] if (x - 200) ** 2 / 108 ** 2 + (y - 262) ** 2 / 92 ** 2 < 1 and not (abs(x - 200) < 46 and y < 330)],
    ]),
    ("Moustache", moustache("#3a2417", "#6b452c")),
    ("Bouc", [
        fill(POIL, "M 168 336 C 184 330 216 330 232 336 C 236 358 222 384 200 398 C 178 384 164 358 168 336 Z", "u"),
        *meches(CLAIR, 4, "M 184 344 C 184 360 190 374 196 384", "M 214 344 C 216 356 212 368 208 376"),
    ]),
    ("Bouc et moustache", [
        fill(POIL, "M 200 288 C 170 276 138 292 142 322 C 144 352 166 384 200 396 C 234 384 256 352 258 322 C 262 292 230 276 200 288 Z", "u"),
        fill("F", "M 164 310 C 176 302 224 302 236 310 C 234 332 218 338 200 338 C 182 338 166 332 164 310 Z", "u"),
        *meches(CLAIR, 4, "M 152 318 C 154 334 162 350 172 362", "M 248 318 C 246 334 238 350 228 362", "M 190 350 C 190 366 194 378 198 386", "M 212 350 C 212 362 209 372 206 380"),
        *moustache(POIL, CLAIR),
    ]),
    ("Barbe courte", [
        fill(POIL, JOUES + " C 332 336 286 380 200 382 C 114 380 68 336 66 250 Z", "u"),
        fill(CLAIR, "M 66 250 C 70 318 106 362 158 376 C 118 346 98 316 96 288 C 80 280 70 268 66 250 Z", "u", 0.6),
        *meches(SOMBRE, 4, "M 150 350 C 156 360 164 366 172 370", "M 200 352 L 200 370", "M 250 350 C 244 360 236 366 228 370", "M 292 316 C 288 330 280 342 270 350"),
        *moustache("#6b3f27", "#96603c"),
    ]),
    ("Barbe mi-longue", [
        fill(POIL, JOUES + " C 336 336 308 384 262 398 C 246 390 236 410 218 414 C 210 408 206 418 200 420 C 192 418 188 408 180 414 C 164 410 152 390 138 398 C 92 384 64 336 66 250 Z", "u"),
        fill(CLAIR, "M 66 250 C 66 326 92 376 138 398 C 144 394 148 394 152 396 C 118 364 100 326 98 288 C 80 280 70 268 66 250 Z", "u", 0.6),
        *meches(SOMBRE, 5, "M 138 344 C 142 364 148 380 154 390", "M 176 354 C 178 374 182 390 186 402", "M 224 354 C 222 374 218 390 214 402", "M 262 344 C 258 364 252 380 246 390", "M 298 314 C 296 336 288 354 278 366"),
        *moustache("#6b3f27", "#96603c"),
    ]),
    ("Barbe longue", [
        fill("#a9adba", JOUES + " C 338 340 304 380 270 396 C 250 424 226 440 206 446 C 196 440 176 424 150 412 C 100 388 62 340 66 250 Z", "u"),
        fill("#d9dce4", "M 72 262 C 72 330 104 374 152 398 C 176 410 192 424 206 434 C 224 424 242 408 256 388 C 296 364 324 326 328 262 C 316 290 290 296 262 292 C 240 286 216 290 200 294 C 184 290 160 286 138 292 C 110 296 84 290 72 262 Z", "u"),
        *meches("#a9adba", 5, "M 138 336 C 144 366 160 386 176 400", "M 178 348 C 180 380 192 404 202 420", "M 224 348 C 226 374 220 396 212 412", "M 264 334 C 262 356 254 374 242 390"),
        *moustache("#eceef3", WHITE),
    ]),
    ("Moustache guidon", [
        fill("#2f1c12", "M 200 292 C 186 278 160 280 146 298 C 134 312 112 314 102 298 C 98 288 104 278 114 280 C 104 270 88 278 88 296 C 90 322 122 336 152 326 C 176 320 192 312 200 304 Z", "mu"),
        line("#6b452c", 4, "M 190 294 C 172 288 160 300 148 314 C 136 322 118 320 108 312", "mu"),
    ]),
    ("Barbe viking", [
        fill("#b5531c", JOUES + " C 338 338 300 380 252 392 C 238 398 230 406 224 414 L 176 414 C 170 406 162 398 148 392 C 100 380 62 338 66 250 Z", "u"),
        fill("#e07b34", "M 66 250 C 66 322 98 370 146 390 C 118 356 100 322 98 288 C 80 280 70 268 66 250 Z", "u", 0.7),
        *meches("#8a3a10", 5, "M 134 340 C 140 360 150 374 160 384", "M 266 340 C 260 360 250 374 240 384", "M 182 350 L 188 398", "M 218 350 L 212 398", "M 300 314 C 296 334 288 350 276 362"),
        fill("#b5531c", oval(200, 412, 20, 11), "u"), fill("#e07b34", oval(196, 410, 12, 5, -14), "u"), fill("#b5531c", oval(200, 428, 16, 9), "u"), fill("#e07b34", oval(197, 426, 9, 4, -14), "u"),
        fill("#b5531c", "M 188 440 C 194 437 206 437 212 440 L 200 456 Z", "u"), fill(GOLD, box(179, 394, 42, 11, 5), "u"), fill(GOLD, box(186, 434, 28, 8, 4), "u"),
        *[fill(GOLD, box(x, 372, 16, 12, 4), "u") for x in (120, 264)],
        *moustache("#cf6a28", "#f29a52"),
    ]),
    ("Favoris", [
        fill(POIL, "M 60 220 C 58 270 78 318 122 332 C 132 314 126 296 108 290 C 92 282 82 256 80 226 Z", "mu"),
        line(CLAIR, 4, "M 72 250 C 78 280 92 302 112 316", "mu"),
    ]),
    ("Barbe blanche", [
        fill("#d5d2c8", JOUES + " C 342 334 316 374 280 388 C 268 404 246 408 234 402 C 222 416 178 416 166 402 C 154 408 132 404 120 388 C 84 374 58 334 66 250 Z", "u"),
        *[fill(WHITE, oval(x, y, q), "u") for x, y, q in ((92, 302, 24), (112, 334, 27), (144, 362, 28), (182, 376, 28), (222, 376, 28), (258, 362, 28), (290, 334, 27), (308, 302, 24), (160, 338, 26), (240, 338, 26), (200, 352, 26))],
        *meches("#d5d2c8", 5, "M 104 344 C 110 336 122 334 130 340", "M 172 384 C 178 374 192 374 198 382", "M 270 344 C 276 336 290 336 296 344", "M 226 372 C 232 364 244 364 250 372"),
        *moustache(WHITE, "#d5d2c8"),
    ]),
    ("Mouche", [
        fill(POIL, "M 180 338 C 190 332 210 332 220 338 C 218 354 210 364 200 370 C 190 364 182 354 180 338 Z", "u"), *meches(CLAIR, 3.5, "M 193 342 C 193 350 196 356 198 361", "M 207 342 C 207 350 205 354 204 358"),
    ]),
    ("Moustache fine", [
        line("#17181d", 7, "M 192 294 C 168 298 140 310 114 303 C 97 298 85 286 86 266", "mu"), line("#4a4d58", 2.5, "M 184 293 C 164 297 142 305 120 301", "mu"),
    ]),
    ("Moustache brosse", [
        fill(POIL, "M 200 284 C 176 280 152 286 144 302 C 140 312 146 318 156 316 C 172 314 186 312 200 312 Z", "mu"), *meches(CLAIR, 4, *[f"M {200 + s * x} 290 L {200 + s * (x + 5)} 308" for s in (-1, 1) for x in (8, 22, 36)]), *meches(SOMBRE, 3, "M 200 288 L 200 308"),
    ]),
    ("Moustache morse", [
        fill("#6b452c", "M 200 284 C 168 272 126 284 112 314 C 104 336 108 356 118 366 C 124 352 132 346 140 348 C 142 340 152 334 162 336 C 174 326 190 318 200 312 Z", "mu"), *meches("#96683f", 4.5, "M 182 292 C 156 294 134 312 126 338", "M 190 300 C 172 306 156 318 148 332", "M 218 292 C 244 294 266 312 274 338", "M 210 300 C 228 306 244 318 252 332"),
    ]),
    ("Collier", [
        fill(POIL, "M 60 228 C 60 316 112 378 200 382 C 288 378 340 316 340 228 C 330 232 324 236 320 242 C 318 304 272 350 200 352 C 128 350 82 304 80 242 C 76 236 70 232 60 228 Z", "u"), *meches(CLAIR, 4, "M 74 270 C 84 316 116 350 158 362", "M 326 270 C 316 316 284 350 242 362"), *meches(SOMBRE, 4, "M 196 360 L 196 376", "M 172 358 L 168 372", "M 224 358 L 228 372"),
    ]),
    ("Barbe fourchue", [
        fill(POIL, JOUES + " C 336 332 300 366 264 384 C 266 408 254 430 234 444 C 232 420 222 400 200 388 C 178 400 168 420 166 444 C 146 430 134 408 136 384 C 100 366 64 332 66 250 Z", "u"),
        fill(CLAIR, "M 66 250 C 66 322 98 364 142 384 C 140 402 144 416 152 426 C 154 410 158 398 164 388 C 122 362 100 326 98 288 C 80 280 70 268 66 250 Z", "u", 0.6), *meches(SOMBRE, 5, "M 154 348 C 152 376 154 400 160 424", "M 246 348 C 248 376 246 400 240 424", "M 200 348 L 200 380", "M 296 316 C 292 334 284 350 274 362"), *moustache("#6b3f27", "#96603c"),
    ]),
    ("Barbe à tresses", [
        fill("#b98a3a", JOUES + " C 334 330 294 372 200 376 C 106 372 66 330 66 250 Z", "u"), fill("#e6bd6a", "M 66 250 C 68 314 100 350 146 366 C 116 342 98 316 98 288 C 80 280 70 268 66 250 Z", "u", 0.7), *meches("#8a6220", 5, "M 134 336 C 138 350 146 360 154 366", "M 266 336 C 262 350 254 360 246 366", "M 200 346 L 200 366"),
        *[layer for x in (152, 200, 248) for i in range(3) for layer in (fill("#b98a3a", oval(x, 382 + i * 17, 14 - i * 1.5, 11), "u"), fill("#e6bd6a", oval(x - 3, 379 + i * 17, 8 - i, 4.5, -18), "u"))], *[fill("#c62a3d", box(x - 11, 424, 22, 10, 4), "u") for x in (152, 200, 248)], *[fill("#b98a3a", f"M {x - 7} 434 L {x + 7} 434 L {x} 450 Z", "u") for x in (152, 200, 248)], *moustache("#cf9f4a", "#f0d08a"),
    ]),
    ("Barbe de nain", [
        fill("#7a2f12", JOUES + " C 346 330 330 400 268 424 C 246 438 222 448 200 450 C 178 448 154 438 132 424 C 70 400 54 330 66 250 Z", "u"), fill("#b0562a", "M 72 262 C 68 340 96 396 146 416 C 164 424 182 434 200 436 C 218 434 236 424 254 416 C 304 396 332 340 328 262 C 316 290 290 296 262 292 C 240 286 216 290 200 294 C 184 290 160 286 138 292 C 110 296 84 290 72 262 Z", "u"),
        *meches("#7a2f12", 5, "M 116 326 C 118 362 134 392 158 408", "M 156 350 C 158 382 170 408 186 424", "M 200 352 L 200 426", "M 244 350 C 242 382 230 408 214 424", "M 284 326 C 282 362 266 392 242 408"), fill(GOLD, box(168, 388, 64, 17, 6), "u"), fill("#2f6fc0", "M 200 386 L 210 396 L 200 407 L 190 396 Z", "u"), *[fill("#8a5a10", oval(x, 396, 3.5), "u") for x in (177, 223)], *moustache("#c8673a", "#e8915c"),
    ]),
    ("Barbe bouclée", [
        fill("#1f1512", JOUES + " C 322 326 280 366 200 370 C 120 366 78 326 66 250 Z", "u"),
        *[fill("#1f1512", oval(x, y, r), "u") for x, y, r in ((82, 288, 22), (100, 324, 25), (132, 352, 27), (168, 372, 27), (206, 378, 27), (244, 368, 27), (276, 346, 26), (302, 318, 24), (318, 284, 21), (150, 330, 24), (200, 350, 26), (250, 330, 24))],
        *[line("#5a4038", 4.5, move(path("M -11 2 C -11 -12 11 -12 11 1 C 11 11 -4 11 -4 2"), a, (0, 0), (x, y)), "u") for x, y, a in ((84, 290, 0), (102, 326, 40), (134, 354, 90), (170, 374, 10), (208, 380, 60), (246, 368, -20), (276, 346, 30), (302, 318, 80), (316, 286, 0), (200, 350, 0))], *moustache("#2f211c", "#5a4038"),
    ]),
    ("Barbe postiche", [
        line("#e9a92c", 6, "M 74 236 C 82 300 130 340 184 350", "mu"), fill("#1d3a7a", "M 178 338 C 190 334 210 334 222 338 L 214 432 C 214 446 224 450 230 446 C 226 462 192 464 186 440 Z", "u"), *[line("#e9a92c", 5.5, f"M {181 + i * 1.1} {356 + i * 17} C 194 {361 + i * 17} 206 {361 + i * 17} {219 - i * 1.1} {356 + i * 17}", "u") for i in range(5)],
    ]),
    ("Barbe à papa", [
        fill("#ff94c2", JOUES + " C 322 326 280 366 200 370 C 120 366 78 326 66 250 Z", "u"),
        *[fill("#e86aa4", oval(x, y, r), "u") for x, y, r in ((86, 296, 25), (112, 334, 30), (150, 366, 32), (200, 384, 36), (250, 366, 32), (288, 334, 30), (314, 296, 25), (200, 350, 34))], *[fill("#ffb0d2", oval(x, y, r), "u") for x, y, r in ((82, 290, 18), (108, 328, 22), (146, 360, 24), (196, 378, 27), (246, 360, 24), (284, 328, 22), (310, 290, 18), (196, 348, 24))],
        *[fill("#ffe0ee", oval(x, y, 9, 6, -25), "u") for x, y in ((102, 318), (140, 350), (190, 366), (240, 350), (278, 318))], *moustache("#ff94c2", "#ffd6e8"),
    ]),
    ("Barbe de feu", [
        *onde(fill("#c4260e", JOUES + " C 346 316 330 356 318 384 C 306 376 298 372 290 374 C 286 400 272 420 254 434 C 250 418 242 406 232 402 C 226 424 214 442 200 454 C 186 442 174 424 168 402 C 158 406 150 418 146 434 C 128 420 114 400 110 374 C 102 372 94 376 82 384 C 70 356 54 316 66 250 Z", "ul"),
            fill("#ff7a1f", "M 78 276 C 78 314 84 340 92 360 C 104 350 116 350 124 356 C 126 382 134 398 142 406 C 150 388 160 380 174 382 C 180 406 190 424 200 434 C 210 424 220 406 226 382 C 240 380 250 388 258 406 C 266 398 274 382 276 356 C 284 350 296 350 308 360 C 316 340 322 314 322 276 C 300 298 276 296 250 292 C 226 288 212 292 200 296 C 188 292 174 288 150 292 C 124 296 100 298 78 276 Z", "ul"),
            x=7, y=9, kx=0.06, ky=0.05, vite=6, ancre=(200, 290), loin=-130),
        # Un vrai feu, qui coule de la moustache vers la pointe, des braises avec lui.
        *[pluie(box(x - w, 300, 2 * w, h, 2), FEU, n, v, ((x, 306), (x, 306 + h * 0.5), (x + p, 306 + h)), (6, 19, 0.35, 1.5), "ul", ecart=(w, w * 0.4, 0.15), pointe=1.3, elan=0.9, voix=(0.1, 0.25), souffle=(0.25, 8), vague=5) for x, w, h, n, v, p in ((118, 32, 92, 14, 0.9, 8), (282, 32, 92, 14, 0.95, -8), (200, 44, 132, 20, 1.0, 0))],
        pluie(box(70, 290, 260, 160, 2), [("#ffd23f", 1, 1, 1), ("#ff9420", 1, 1, 1), ("#fff2b0", 1, 1, 1)], 11, 1.6, ((200, 410), (200, 360), (200, 290)), (0.6, 3.6, 0.3, 0.5), "ul", ecart=(90, 126, 0.15), pointe=0.6, vague=10, une=True),
        *moustache("#e8400f", "#ffb04a"),
    ]),
    ("Moustache gauloise", [
        fill("#c8862a", "M 200 288 C 176 274 136 280 122 306 C 114 330 116 366 126 396 C 134 376 144 356 150 334 C 156 320 178 314 200 306 Z", "mu"), fill("#f0b85a", "M 194 292 C 172 282 142 288 130 310 C 122 330 122 354 126 374 C 130 354 136 336 144 322 C 154 308 176 302 194 298 Z", "mu"),
        *meches("#a5691a", 3.5, "M 182 294 C 158 292 140 306 134 330", "M 216 294 C 242 292 260 306 266 330", "M 184 304 C 162 306 150 318 142 338", "M 216 304 C 238 306 250 318 258 338"),
    ]),
    ("Moustache en pointes", [
        fill("#2a1a14", "M 200 288 C 180 278 154 288 126 292 C 98 294 78 274 74 226 C 64 262 72 306 112 314 C 144 320 176 312 200 304 Z", "mu"), line("#6b452c", 4, "M 190 294 C 164 294 140 304 114 302 C 94 298 82 284 78 264", "mu"),
        *vit((74, 232), fill("#fff2c2", star(74, 222, 11, 0.26, points=4), "muc"), tourne=20, gonfle=0.3, vite=2.4),
    ]),
    ("Bouc pointu", [
        fill(POIL, "M 172 334 C 186 326 214 326 228 334 C 228 366 216 406 200 438 C 184 406 172 366 172 334 Z", "u"), fill(CLAIR, "M 178 338 C 186 334 194 333 199 333 C 196 366 196 396 199 424 C 188 398 178 368 178 338 Z", "u", 0.7),
        *meches(SOMBRE, 4, "M 206 344 C 208 368 205 392 201 412", "M 218 342 C 218 362 213 382 208 396"), fill(POIL, "M 200 290 C 184 282 158 288 136 302 C 124 308 112 306 104 298 C 108 316 128 322 148 314 C 168 306 184 304 200 303 Z", "mu"), line(CLAIR, 3.5, "M 190 294 C 170 294 150 304 134 310", "mu"),
    ]),
    ("Rouflaquettes", [
        fill("#4a2a1a", "M 58 212 C 48 288 74 344 126 344 C 160 342 176 320 200 314 L 200 290 C 174 278 150 288 130 302 C 104 304 88 268 86 220 Z", "mu"), fill("#7a4a2e", "M 64 224 C 58 286 80 332 124 334 C 152 332 170 314 196 306 L 196 298 C 172 290 154 298 134 312 C 100 316 82 276 78 226 Z", "mu"),
        *meches("#a8704a", 4, "M 68 250 C 72 290 88 318 116 324", "M 332 250 C 328 290 312 318 284 324", "M 78 252 C 82 286 98 312 126 318", "M 322 252 C 318 286 302 312 274 318", "M 186 298 C 168 300 156 308 146 318", "M 214 298 C 232 300 244 308 254 318"),
    ]),
    ("Barbe hipster", [
        fill("#6b2f14", JOUES + " C 336 336 326 398 274 420 C 250 428 224 432 200 432 C 176 432 150 428 126 420 C 74 398 64 336 66 250 Z", "u"), fill("#a8542a", "M 72 262 C 72 338 86 390 132 410 C 154 418 178 422 200 422 C 222 422 246 418 268 410 C 314 390 328 338 328 262 C 314 290 288 298 262 294 C 238 288 216 292 200 296 C 184 292 162 288 138 294 C 112 298 86 290 72 262 Z", "u"),
        *meches("#6b2f14", 4.5, "M 112 318 C 114 352 124 382 140 404", "M 144 338 C 146 366 154 392 164 412", "M 178 346 C 180 372 184 396 188 416", "M 222 346 C 220 372 216 396 212 416", "M 256 338 C 254 366 246 392 236 412", "M 288 318 C 286 352 276 382 260 404"), *meches("#d98a54", 3.5, "M 126 330 C 128 356 136 380 148 400", "M 200 350 L 200 414", "M 274 330 C 272 356 264 380 252 400"),
        fill("#6b2f14", "M 200 290 C 184 276 158 280 142 296 C 130 306 110 304 104 288 C 90 296 92 318 112 324 C 146 330 178 316 200 306 Z", "mu"), line("#d98a54", 4, "M 190 294 C 172 288 158 298 146 308 C 134 316 116 314 108 306", "mu"),
    ]),
    ("Barbe fleurie", [
        fill(POIL, JOUES + " C 336 334 306 382 262 398 C 240 410 216 416 200 418 C 184 416 160 410 138 398 C 94 382 64 334 66 250 Z", "u"), fill(CLAIR, "M 66 250 C 66 326 92 376 138 398 C 144 394 148 394 152 396 C 118 364 100 326 98 288 C 80 280 70 268 66 250 Z", "u", 0.6),
        *meches(SOMBRE, 5, "M 150 346 C 152 366 158 384 164 396", "M 250 346 C 248 366 242 384 236 396"), *moustache("#6b3f27", "#96603c"),
        *[fill("#4f9a4a", oval(x, y, 14, 6, a), "u") for x, y, a in ((112, 338, 40), (150, 372, 20), (200, 396, 0), (252, 372, -20), (290, 338, -40), (176, 352, -30), (226, 352, 30))],
        *[one for i, (x, y, r, c, h) in enumerate(((92, 306, 17, "#ff8fb4", "#ffe04a"), (124, 352, 19, "#fff8ee", "#ffc02e"), (166, 384, 17, "#b58bff", "#ffe04a"), (208, 372, 20, "#ff6f91", "#ffe04a"), (246, 388, 16, "#fff8ee", "#ffc02e"), (278, 354, 19, "#8fb8ff", "#ffe04a"), (310, 308, 17, "#ffc85c", "#b5542a"))) for one in vit((x, y), *flower(x, y, r, c, h, i * 23, "u"), tourne=11, gonfle=0.06, vite=2, phase=i * 1.1)],
    ]),
    ("Barbe de druide", [
        fill("#7f8a6a", JOUES + " C 340 340 312 388 278 408 C 262 432 232 448 206 458 C 190 452 158 436 128 410 C 90 390 60 340 66 250 Z", "u"), fill("#c9d2b0", "M 72 262 C 70 334 100 380 138 402 C 160 424 184 438 204 446 C 230 436 252 422 268 400 C 302 380 330 334 328 262 C 316 290 290 296 262 292 C 240 286 216 290 200 294 C 184 290 160 286 138 292 C 110 296 84 290 72 262 Z", "u"),
        *meches("#7f8a6a", 4.5, "M 124 330 C 128 366 146 396 170 416", "M 162 346 C 164 380 178 410 196 432", "M 204 350 L 204 436", "M 244 346 C 242 380 230 408 214 430", "M 280 328 C 276 364 260 394 240 414"), *moustache("#e3e9d0", "#ffffff"),
        *[one for i, (x, y, a) in enumerate(((104, 320, 30), (150, 392, -20), (262, 386, 24), (300, 326, -34), (206, 418, 6))) for one in vit((x, y), fill("#2f7a3a", move(path("M 0 -17 C 11 -9 12 6 0 17 C -12 6 -11 -9 0 -17 Z"), a, (0, 0), (x, y)), "u"), fill("#6fc85a", move(path("M 0 -13 C 6 -6 6 4 0 12 C -3 4 -3 -6 0 -13 Z"), a, (0, 0), (x, y)), "u"), tourne=12, vite=2, phase=i * 1.3)],
        *[one for x, y, s in ((174, 366, 1), (236, 372, 0.8)) for one in (fill("#efe6cf", box(x - 5 * s, y, 10 * s, 15 * s, 3), "u"), fill("#d8322a", move(path("M -15 3 C -14 -14 14 -14 15 3 C 8 7 -8 7 -15 3 Z"), 0, (0, 0), (x, y), s), "u"), *[fill("#efe6cf", oval(x + dx * s, y + dy * s, 2.4 * s), "u") for dx, dy in ((-7, -2), (1, -6), (8, -1))])],
    ]),
    ("Barbe de mousse", [
        fill("#b8d4ea", JOUES + " C 326 330 286 372 200 378 C 114 372 74 330 66 250 Z", "u"),
        *[one for i, (x, y, r) in enumerate(((82, 290, 23), (106, 330, 28), (142, 362, 31), (190, 382, 34), (240, 370, 32), (286, 338, 29), (318, 294, 23), (166, 342, 28), (222, 348, 30))) for one in vit((x, y), fill("#b8d4ea", oval(x, y, r), "u"), fill("#f6fbff", oval(x - 2, y - 3, r * 0.86), "u"), line("#d6e8f5", 3, demi(x + 2, y + 2, r * 0.5, -r * 0.42, -20), "u"), gonfle=0.045, vite=2.2, phase=i * 0.8)], *moustache("#f6fbff", "#cfe4f4"),
        *[layer for x, y, r in ((68, 330, 8), (330, 338, 9), (120, 396, 7), (270, 402, 8), (200, 418, 6)) for layer in bulle(x, y, r, "u", "#9fdcff")],
    ]),
    ("Barbe arc-en-ciel", [
        fill("#7a3fd0", JOUES + " C 340 334 312 372 280 384 L 120 384 C 88 372 60 334 66 250 Z", "u"),
        *[one for i, (c, x, bas, w) in enumerate((("#ff4a5e", 97, 374, 25), ("#ff9a2e", 126, 402, 25), ("#ffd934", 163, 424, 24), ("#4fcf6a", 200, 436, 24), ("#3fa8f0", 237, 424, 24), ("#6a6bf0", 274, 402, 25), ("#c06bff", 303, 374, 25))) for one in vit((x, 300), fill(c, f"M {x - w} {286 + 14 * math.sin(math.pi * i / 6)} C {x - w} {bas - 60} {x - w * 0.6} {bas - 22} {x} {bas} C {x + w * 0.6} {bas - 22} {x + w} {bas - 60} {x + w} {286 + 14 * math.sin(math.pi * i / 6)} C {x + w * 0.4} 292 {x - w * 0.4} 292 {x - w} {286 + 14 * math.sin(math.pi * i / 6)} Z", "u"),
            line(WHITE, 3.5, f"M {x - 9} {322 + 8 * math.sin(math.pi * i / 6)} C {x - 10} {bas - 60} {x - 6} {bas - 42} {x - 2} {bas - 26}", "u"), tourne=2.4, vite=2.2, phase=i * 0.7)], *moustache("#ff7ab8", "#ffd6ea"),
    ]),
    ("Barbe en pixels", [
        fill("#5b3420", "M 66 262 L 80 262 L 80 276 L 108 276 L 108 290 L 150 290 L 150 276 L 250 276 L 250 290 L 292 290 L 292 276 L 320 276 L 320 262 L 334 262 L 334 318 L 320 318 L 320 346 L 306 346 L 306 360 L 292 360 L 292 374 L 264 374 L 264 388 L 236 388 L 236 402 L 164 402 L 164 388 L 136 388 L 136 374 L 108 374 L 108 360 L 94 360 L 94 346 L 80 346 L 80 318 L 66 318 Z", "u"),
        *[fill(c, f"M {x} {y} L {x + 14} {y} L {x + 14} {y + 14} L {x} {y + 14} Z", "u") for c, spots in (("#8a5a38", ((66, 276), (80, 290), (80, 318), (94, 304), (94, 332), (108, 318), (108, 346), (122, 304), (122, 332), (136, 346), (136, 360), (150, 332), (164, 360), (164, 374), (178, 346), (178, 388), (192, 360))), ("#3c2013", ((206, 374), (206, 346), (220, 360), (220, 388), (234, 346), (234, 374), (248, 332), (248, 360), (262, 346), (276, 318), (276, 346), (290, 332), (290, 304), (304, 318), (304, 290), (318, 304), (318, 276)))) for x, y in spots],
        fill("#8a5a38", "M 136 290 L 192 290 L 192 304 L 164 304 L 164 318 L 122 318 L 122 304 L 136 304 Z", "mu"), fill("#b98558", "M 150 290 L 178 290 L 178 297 L 150 297 Z", "mu"),
        *[one for x, y, q in ((94, 388, 0), (276, 394, 1.6), (150, 416, 3), (234, 416, 4.4)) for one in vit((x + 7, y + 7), fill("#8a5a38", f"M {x} {y} L {x + 12} {y} L {x + 12} {y + 12} L {x} {y + 12} Z", "uc"), dy=7, vite=2.4, phase=q)],
    ]),
    ("Barbe de glace", [
        fill("#3f8fd0", JOUES + " C 338 312 334 334 326 366 L 308 340 L 294 394 L 272 358 L 250 424 L 228 372 L 200 436 L 172 372 L 150 424 L 128 358 L 106 394 L 92 340 L 74 366 C 66 334 62 312 66 250 Z", "ul"), fill("#a8e4ff", "M 74 272 C 74 300 74 318 77 338 L 94 318 L 107 368 L 128 336 L 150 398 L 172 350 L 200 412 L 228 350 L 250 398 L 272 336 L 293 368 L 306 318 L 323 338 C 326 318 326 300 326 272 C 304 296 282 298 262 294 C 240 288 216 292 200 296 C 184 292 160 288 138 294 C 118 298 96 296 74 272 Z", "ul"),
        *[fill(WHITE, d, "ul", 0.85) for d in ("M 96 300 L 108 302 L 107 350 Z", "M 140 316 L 152 320 L 150 382 Z", "M 190 330 L 202 332 L 200 406 Z", "M 240 320 L 252 316 L 250 382 Z", "M 288 302 L 300 300 L 294 350 Z")], *moustache("#e8f9ff", "#7fcdf5"),
        *[one for i, (x, y) in enumerate(((150, 422), (200, 437), (250, 422), (106, 394))) for one in vit((x, y), fill("#c9f3ff", oval(x, y, 3.4, 4.8), "ulc"), dy=6, vite=2.4, phase=i * 1.5)], *[fill("#fefeff", star(x, y, r, 0.26, points=4), "ulc") for x, y, r in ((88, 306, 13), (176, 356, 11), (232, 340, 12), (312, 312, 13), (270, 370, 9))], eclat(120, 330, 20, "u"), eclat(286, 340, 20, "u"),
    ]),
    ("Barbe d'abeilles", [
        fill("#9a5a0c", JOUES + " C 340 334 306 384 262 400 C 240 412 160 412 138 400 C 94 384 60 334 66 250 Z", "u"), fill("#e09a1c", "M 74 266 C 74 334 104 376 144 392 C 166 402 234 402 256 392 C 296 376 326 334 326 266 C 312 290 288 296 262 292 C 240 286 216 290 200 294 C 184 290 160 286 138 292 C 112 296 88 290 74 266 Z", "u"),
        *[line("#b8720f", 3.5, move(path("M 0 -11 L 9.5 -5.5 L 9.5 5.5 L 0 11 L -9.5 5.5 L -9.5 -5.5 Z"), 0, (0, 0), (x, y)), "u") for x, y in ((100, 320), (122, 356), (156, 340), (164, 380), (200, 356), (236, 380), (244, 340), (278, 356), (300, 320))],
        *[one for i, (x, y, a) in enumerate(((84, 302, 20), (116, 334, -30), (146, 366, 14), (182, 340, 40), (196, 388, -16), (226, 352, -40), (256, 372, 26), (284, 330, 10), (316, 300, -24), (92, 372, 30), (312, 378, -20), (200, 424, 8))) for one in vit((x, y), *[fill(c, move(d, a, (0, 0), (x, y)), "u" + f) for c, d, f in (
            ("#e6f6ff", oval(-4, -10, 6, 9, -24), "c"), ("#e6f6ff", oval(6, -10, 6, 9, 24), "c"), ("#2a1a0a", oval(0, 0, 13.5, 9.5), ""), ("#ffcf2e", oval(0.5, 0, 10.5, 7.2), ""), ("#2a1a0a", box(-4.5, -7, 4, 14, 1.5), ""), ("#2a1a0a", box(3, -7, 4, 14, 1.5), ""))], dx=3.5, dy=4, tourne=9, vite=5 + i % 3, phase=i * 1.7)], *moustache("#b8720f", "#f0b84a"),
    ]),
    ("Barbe de pieuvre", [
        fill("#1a5a5a", JOUES + " C 336 326 304 368 254 378 L 146 378 C 96 368 64 326 66 250 Z", "u"), fill("#2f9a8c", "M 74 268 C 78 326 112 360 154 368 L 246 368 C 288 360 322 326 326 268 C 312 290 288 296 262 292 C 240 286 216 290 200 294 C 184 290 160 286 138 292 C 112 296 88 290 74 268 Z", "u"),
        *[one for i, (x, s, bas, w) in enumerate(((94, -1, 384, 17), (310, 1, 384, 17), (128, -1, 414, 18), (274, 1, 414, 18), (164, -1, 436, 18), (238, 1, 436, 18), (201, 1, 446, 18))) for one in vit((x, 326), *[fill(c, f"M {x - w * z} 320 C {x - w * z} {bas - 50} {x + s * 6 - w * 0.6 * z} {bas - 24} {x + s * 14} {bas - 4 * (1 - z)} C {x + s * 24} {bas + 2} {x + s * 32} {bas - 10} {x + s * 25} {bas - 17} C {x + s * 22} {bas - 12} {x + s * 18} {bas - 12} {x + s * 16} {bas - 20} C {x + s * 10 + w * 0.5 * z} {bas - 44} {x + w * z} {bas - 60} {x + w * z} 320 Z", "u") for c, z in (("#1a5a5a", 1), ("#46c2ae", 0.7))],
            *[fill("#ffc4d0", oval(x + s * k * 1.6, 342 + k * (bas - 366) / 3.4, 4.4 - k * 0.6), "u") for k in range(4)], tourne=5, vite=2.2, phase=i * 1.2)], *moustache("#2f9a8c", "#8cf0dc"),
    ]),
    ("Barbe étoilée", [
        *onde(fill("#160c40", JOUES + " C 344 338 312 392 268 412 C 244 434 222 446 202 452 C 180 444 156 432 134 412 C 88 392 56 338 66 250 Z", "u"), fill("#4a26b0", "M 72 262 C 70 334 98 380 140 402 C 162 420 182 434 202 440 C 222 434 240 420 260 402 C 302 380 330 334 328 262 C 316 290 290 296 262 292 C 240 286 216 290 200 294 C 184 290 160 286 138 292 C 110 296 84 290 72 262 Z", "u"), x=5, y=5, kx=0.03, ky=0.04, vite=2.2, ancre=(200, 290), loin=-150),
        *onde(fill("#e050c8", "M 92 316 C 126 300 154 340 194 338 C 238 336 250 306 304 318 C 288 348 250 358 214 362 C 166 372 118 362 92 316 Z", "ul", 0.7), fill("#ffb0ec", "M 116 324 C 140 320 164 348 198 346 C 236 346 254 322 286 326 C 262 342 236 352 208 354 C 168 358 134 350 116 324 Z", "ul", 0.55), fill("#4ac8ff", "M 126 372 C 158 360 190 388 222 380 C 246 374 258 360 282 358 C 268 390 236 412 204 414 C 172 410 144 396 126 372 Z", "ul", 0.65), fill("#c9f4ff", "M 152 382 C 176 380 196 398 226 390 C 244 386 252 378 262 376 C 246 396 224 404 202 404 C 180 402 164 394 152 382 Z", "ul", 0.5), x=10, y=9, kx=0.05, ky=0.04, vite=2.2),
        # Une galaxie tourne dans sa pointe.
        *vit((200, 384), *[fill(c, move(path(d), a, (0, 0), (200, 384)), "ul", 0.9) for a in (0, 180) for c, d in (("#fff0ff", "M 0 0 C 8 -16 26 -14 30 4 C 24 -7 12 -5 0 0 Z"), ("#ffb0ec", "M 0 0 C 15 -5 21 8 15 20 C 15 8 8 3 0 0 Z"))], fill("#fefeff", oval(200, 384, 5), "ul"), spin=1.0),
        *moustache("#7a4be0", "#d6b8ff"),
        *[fill("#fefeff", star(x, y, r, 0.3, points=4), "ulc") for x, y, r in ((90, 302, 10), (120, 344, 13), (156, 384, 10), (250, 334, 9), (268, 384, 12), (304, 322, 13))], *[fill("#ffe9a9", oval(x, y, 2.4), "ulc") for x, y in ((108, 320), (140, 362), (236, 402), (286, 350), (160, 328))],
        poussiere(200, 364, 92, 46, 14, 13, 1.9, "ul", (WHITE, "#ffe9a9", "#9fe8ff"), 4), lueur("M 84 306 C 140 330 210 372 262 396", "#9fe8ff", 12, 2.8, 0.4, "ul", part=0.5), lueur("M 316 300 C 270 340 230 400 196 440", "#ffb0ec", 11, 3.6, 0.4, "ul", retard=0.5, part=0.45),
    ]),
]

# --- Bouches : la bouche de base, puis ce qu'on y ajoute ------------------------------------------
# Demi-largeur, sourire, travers, ouverture au repos ; le détail de `flame.rs` ; les
# couches, autour du milieu de la bouche. Drapeaux : r, seulement bouche fermée ; g,
# seulement ouverte ; j, descend avec la lèvre du bas ; h et i, la lèvre du haut et celle du
# bas, qui épousent les bords de la bouche (ce qui a une vie les suit d'un bloc) ; u, sous la bouche ; b, bat ; c, scintille ;
# t, posée sur les dents du haut : x de -45 à 45 d'un coin à l'autre, y de 0 (la gencive)
# à 10 (le bas des dents).

def levres(couleur, clair, w=38):
    """Des lèvres : chacune suit son bord de la bouche, qui s'ouvre entre les deux.
    `w` : la demi-largeur de la bouche au repos, plus 8 ; `flame.rs` compte dessus."""
    haut = f"M {-w} 0 C {-0.62 * w} -10 {-0.34 * w} -19 {-0.18 * w} -18 C {-0.08 * w} -17 -2 -12 0 -12 C 2 -12 {0.08 * w} -17 {0.18 * w} -18 C {0.34 * w} -19 {0.62 * w} -10 {w} 0 Z"
    bas = f"M {-w} -1 C {-0.62 * w} 17 {-0.3 * w} 23 0 23 C {0.3 * w} 23 {0.62 * w} 17 {w} -1 Z"
    return [line("#141518", 4.5, f"M {-0.86 * w} -1 Q 0 9 {0.86 * w} -1", "r"), fill(couleur, haut, "uh"), fill(couleur, bas, "ui"), fill(clair, oval(-0.26 * w, 14, 0.24 * w, 3.4, 8), "i", 0.85), fill(clair, oval(0.2 * w, -11, 0.12 * w, 2.4, 14), "h", 0.7)]


# Le milieu de chaque lèvre d'une bouche large de 42.
LEVRE_HAUT = "M -46 -2 C -28 -12 -16 -14 -9 -13 C -4 -12 0 -9 0 -9 C 0 -9 4 -12 9 -13 C 16 -14 28 -12 46 -2"
LEVRE_BAS = "M -46 3 C -30 15 -14 19 0 19 C 14 19 30 15 46 3"
ROSE = "#ff7fb0"


def reduit_d(k, d):
    """Un chemin, aplati de `k` en hauteur."""
    d = path(d) if isinstance(d, str) else d
    return [v * k if i % 2 else v for i, v in enumerate(d)]


def reduit_haut(k, layers):
    return [[*l[:4], reduit_d(k, l[4]), *l[5:]] for l in layers]


BOUCHES = [
    ("Rêveuse", [20, 0.8, 0, 0], "", []),
    # Sa bulle se gonfle et éclate : elle est dans `SOLIDES`, même à plat.
    ("Chewing-gum", [15, 0.2, 0, 0], "", []),
    ("Sucette", [30, 0.6, 0.6, 0], "", vit((0, 2), line(CREAM, 7, "M 14 6 L 58 26"), fill("#a81f33", oval(74, 32, 23)), fill("#ff5f7a", oval(73, 31, 19)), line(WHITE, 4.5, "M 73 31 C 78 24 86 30 82 38 C 76 48 60 42 61 29 C 62 18 76 14 86 19"), tourne=7, vite=2)),
    ("Dent en or", [45, 0.9, 0, 0.5], "grin", [fill("#ffc42e", "M 2 0 L 8 0 L 14 0 L 20.5 0 L 20.5 10 L 14 10 L 8 10 L 2 10 Z", "t"), fill(WHITE, star(14, 5, 4.9, 0.28, points=4), "tc")]),
    ("Bagues", [45, 0.9, 0, 0.5], "grin", [line("#8c95a8", 3, "M " + " L ".join(f"{x} 5" for x in range(-40, 41, 8)), "t"), *[fill("#5ad0ff", box(x - 4.5, 1, 9, 8, 2), "t") for x in (-31, -11, 11, 31)], *[fill(WHITE, box(x - 2.5, 2.5, 3, 3, 1), "t") for x in (-31, -11, 11, 31)]]),
    ("Vampire", [40, 0.5, 0, 0], "fangs", [fill("#d8102e", "M 22 22 C 28 32 29 40 22 42 C 15 40 16 32 22 22 Z", "r"), fill("#ff8a9a", oval(20, 35, 2.5), "r")]),
    ("Rose aux dents", [38, 0.7, 0, 0], "", vit((0, 8), line("#2f7a42", 6, "M -52 14 C -20 6 24 4 60 -6"), fill("#4fa35c", oval(-30, 20, 14, 7, 24)), fill("#4fa35c", oval(24, -6, 12, 6, -34)), fill("#8f1024", oval(70, -10, 21)), fill("#e02a44", oval(69, -12, 17)), line("#8f1024", 4, "M 60 -14 C 64 -24 78 -22 78 -12 C 78 -4 66 -4 66 -12"), tourne=4, vite=1.8)),
    ("Brin de blé", [30, 0.5, 0.8, 0], "", vit((8, 6), line("#c4933c", 5, "M 8 6 C 34 14 58 10 86 -10"), *[fill("#f2c44e", oval(x, y, 10, 5, a)) for x, y, a in ((64, -4, -70), (76, 6, 10), (76, -14, -72), (88, -4, 4), (94, -18, -38))], tourne=9, vite=2.2)),
    ("Piercing", [34, 0.6, 0, 0], "", [line("#6f788c", 7, oval(14, 18, 10, 11), "oj"), line("#eef1f7", 3, oval(14, 18, 10, 11), "oj")]),
    ("Moustache de lait", [36, 1, 0, 0], "", [fill("#d5dcea", "M -46 -14 C -38 -30 -14 -32 0 -16 C 14 -32 38 -30 46 -14 C 40 -2 20 -4 0 -1 C -20 -4 -40 -2 -46 -14 Z", "u"), fill(WHITE, "M -43 -15 C -36 -28 -14 -29 0 -14 C 14 -29 36 -28 43 -15 C 34 -8 18 -10 0 -5 C -18 -10 -34 -8 -43 -15 Z", "u")]),
    ("Zigzag", [36, 0, 0, 0], "blank", [line("#141518", 10, "M -40 4 L -27 -8 L -13 8 L 0 -8 L 13 8 L 27 -8 L 40 4", "r")]),
    ("Cousue", [40, 0.7, 0, 0], "", [line("#141518", 5.5, f"M {x - 3} {y - 11} L {x + 3} {y + 11}", "r") for x, y in ((-30, -2), (-15, 5), (0, 7), (15, 5), (30, -2))]),
    ("Bec", [30, 0.2, 0, 0], "blank", [fill("#c9600a", "M -34 7 C -16 34 16 34 34 7 L 0 0 Z", "j"), fill("#ff8f1f", "M -27 7 C -13 25 13 25 27 7 L 0 0 Z", "j"), fill("#c9600a", "M -46 8 C -38 -26 38 -26 46 8 C 24 19 -24 19 -46 8 Z"), fill("#ffb03a", "M -39 3 C -30 -19 30 -19 39 3 C 19 11 -19 11 -39 3 Z"), fill("#c9600a", oval(-7, -5, 2.6)), fill("#c9600a", oval(7, -5, 2.6))]),
    ("Tétine", [22, 0, 0, 0], "blank", vit((0, 3), fill("#1f7f92", box(-38, -18, 76, 42, 21)), fill("#5fd0d8", box(-34, -17, 68, 35, 17)), line("#ff8fae", 7, oval(0, 16, 15, 15), "o"), fill("#ffd34f", oval(0, 2, 12)), fill(WHITE, oval(-4, -2, 3.5)), gonfle=0.07, vite=3.4)),
    ("Gloss", [30, 0.4, 0, 0], "blank", [*levres("#ff4f9e", "#ffd6ea"), *vit((20, 12), fill(WHITE, star(20, 11, 11, 0.26, points=4), "ci"), tourne=20, gonfle=0.3, vite=2.6), *vit((-28, -12), fill(WHITE, star(-28, -12, 7, 0.28, points=4), "ch"), tourne=20, gonfle=0.3, vite=2.2, phase=2)]),
    ("Gothique", [32, 0.2, 0, 0], "blank", [*levres("#3a1650", "#a86bd0", 40), *vit((27, 22), fill("#8c95a8", oval(27, 22, 5), "i"), fill(WHITE, oval(25.5, 20.5, 1.8), "i"), line("#c3cad9", 2.5, "M 27 26 L 27 36", "i"), fill("#8a2fd0", "M 27 34 L 32 41 L 27 50 L 22 41 Z", "i"), tourne=12, vite=2.4)]),
    ("Bisou", [13, 0.2, 0, 0], "blank", [*levres("#f0304c", "#ffb0bc", 21), *vit((52, -14), fill("#f0304c", heart(50, -14, 13, 14), "h"), fill("#ff9aa8", oval(45, -20, 4, 2.6, -30), "h"), dy=6, tourne=10, gonfle=0.1, vite=2.4), *vit((74, -40), fill("#ff7f92", heart(74, -40, 8, -10), "ch"), dy=8, tourne=12, vite=2.4, phase=1.4)]),
    ("Cerises", [34, 0.7, 0, 0], "", vit((16, 6), line("#3f7d3a", 4, "M 16 6 C 24 14 30 22 32 32"), line("#3f7d3a", 4, "M 16 6 C 34 8 50 14 58 24"), fill("#5cbc58", "M 18 6 C 26 -6 42 -8 50 0 C 42 10 28 12 18 6 Z"), *[one for x, y in ((31, 44), (60, 36)) for one in (fill("#8c0f26", oval(x, y, 14)), fill("#e0203f", oval(x - 1, y - 1, 11.5)), fill("#ff9aa8", oval(x - 5, y - 5, 4, 2.6, -35)))], tourne=9, vite=2.3)),
    ("Fraise", [20, 0.2, 0, 0], "blank", vit((0, 4), fill("#a8142e", "M -25 6 C -27 -10 -12 -19 0 -19 C 12 -19 27 -10 25 6 C 23 22 12 32 0 35 C -12 32 -23 22 -25 6 Z"), fill("#f0304c", "M -21 5 C -23 -8 -10 -15 0 -15 C 10 -15 23 -8 21 5 C 19 18 10 27 0 30 C -10 27 -19 18 -21 5 Z"), *[fill("#ffe08a", oval(x, y, 1.8, 2.8)) for x, y in ((-12, -2), (0, -7), (12, -2), (-6, 8), (7, 8), (-13, 12), (0, 18))],
        fill("#2f7d3a", "M 0 26 C -10 22 -20 24 -26 32 C -18 32 -14 36 -12 42 C -6 36 -4 38 0 46 C 4 38 6 36 12 42 C 14 36 18 32 26 32 C 20 24 10 22 0 26 Z"), fill("#5cbc58", "M 0 29 C -8 26 -14 27 -18 31 C -12 32 -9 34 -8 37 C -4 33 -2 35 0 39 C 2 35 4 33 8 37 C 9 34 12 32 18 31 C 14 27 8 26 0 29 Z"), fill("#ffb0bc", oval(-12, -8, 5, 3, -30)), tourne=5, gonfle=0.04, vite=3)),
    ("Brosse à dents", [30, 0.5, 0, 0], "", [*vit((0, 4), line("#0f7f92", 9, "M 2 6 C 30 8 58 14 92 26"), line("#5fd0d8", 5, "M 2 5 C 30 7 58 13 92 25"), line(WHITE, 2.4, "M 58 11 C 70 14 80 17 88 20"), dx=8, vite=9), *vit((-6, 8), *[fill("#d5e6f2", oval(x, y + 1.5, r)) for x, y, r in ((-24, 6, 9), (-10, 12, 11), (6, 13, 10), (20, 9, 8))], *[fill(WHITE, oval(x, y, r - 1.5)) for x, y, r in ((-24, 6, 9), (-10, 12, 11), (6, 13, 10), (20, 9, 8))], gonfle=0.07, vite=6), *vit((-34, 26), fill(WHITE, oval(-34, 26, 4.5), "c"), fill("#bfe6ff", oval(-22, 34, 3), "c"), dy=4, vite=2)]),
    ("Pipe à bulles", [30, 0.6, 0.6, 0], "", [*vit((12, 6), line("#4a2412", 8, "M 12 6 C 32 14 40 34 58 32"), fill("#4a2412", "M 42 4 L 80 4 C 82 30 74 42 61 42 C 48 42 40 30 42 4 Z"), fill("#8a4a24", "M 47 8 L 68 8 C 70 26 66 36 60 36 C 52 36 46 26 47 8 Z"), fill("#e0a05a", oval(61, 4, 20, 5)), fill("#bfeaff", oval(61, 3, 15, 3.4)), tourne=4, vite=1.8),
        *[one for x, y, r, q in ((60, -18, 11, 0), (80, -40, 8, 1.3), (54, -52, 6, 2.6), (72, -70, 4.5, 3.9)) for one in vit((x, y), fill("#9fe4ff", oval(x, y, r), "", 0.45), line("#e6f8ff", 2, oval(x, y, r), "o"), fill(WHITE, oval(x - r * 0.35, y - r * 0.4, r * 0.28)), dx=4, dy=9, gonfle=0.1, vite=1.7, phase=q)]]),
    ("Sifflet", [14, 0, 0, 0], "blank", [*vit((0, 6), fill("#8c1524", "M -18 -10 L 40 -10 L 40 2 L 22 4 C 26 26 10 40 -6 38 C -24 36 -32 20 -28 4 C -26 -4 -24 -8 -18 -10 Z"), fill("#f0384f", "M -16 -6 L 36 -6 L 36 -1 L 16 1 C 20 22 8 34 -6 33 C -20 32 -26 18 -23 6 C -22 0 -20 -4 -16 -6 Z"), fill("#5a0a18", oval(-3, 15, 12)), fill("#ff9aa8", box(-14, -5, 30, 3, 1.5)), tourne=4, vite=11), *vit((-3, 15), fill("#ffd34f", oval(-3, 9, 5.5)), spin=9), *vit((60, -8), *[line(WHITE, 4, d, "c") for d in ("M 50 -14 L 62 -22", "M 52 -2 L 68 -2", "M 50 10 L 62 18")], gonfle=0.25, vite=9)]),
    ("Sourire de diamant", [45, 0.9, 0, 0.5], "grin", [*[fill(c, f"M {x} 0.6 L {x + 9} 0.6 L {x + 9} 9.4 L {x} 9.4 Z", "t") for x, c in zip(range(-44, 40, 11), ("#8fe3ff", "#d6f6ff", "#6fd0ff", "#b5efff", "#8fe3ff", "#d6f6ff", "#6fd0ff", "#b5efff"))], *[fill(WHITE, f"M {x} 0.6 L {x + 5} 0.6 L {x} 6 Z", "t") for x in range(-44, 40, 11)], *[fill(WHITE, star(x, 5, 6, 0.25, points=4), "tc") for x in (-28, 6, 32)], *vit((44, -14), fill(WHITE, star(44, -14, 13, 0.24, points=4), "c"), tourne=30, gonfle=0.3, vite=2.2), fill("#bff2ff", star(-48, -10, 9, 0.26, points=4), "c")]),
    ("Dent perdue", [45, 0.9, 0, 0.5], "grin", [fill("#141518", "M -19.5 -1.5 L -3.5 -1.5 L -3.5 10.6 L -19.5 10.6 Z", "t"), *vit((60, 6), fill("#d5dcea", "M 50 -8 C 56 -13 60 -8 62 -8 C 64 -8 70 -13 75 -7 C 79 0 73 8 72 17 C 70 22 66 20 65 12 C 64 7 61 7 60 12 C 59 20 55 22 53 17 C 52 8 46 0 50 -8 Z"), fill(WHITE, "M 52 -7 C 57 -10 60 -6 62 -6 C 65 -6 69 -9 72 -5 C 75 1 69 7 68 14 C 66 8 60 4 57 12 C 55 6 48 0 52 -7 Z"), fill(WHITE, star(76, -12, 8, 0.28, points=4), "c"), dy=5, tourne=12, vite=2.4)]),
    ("Langue fourchue", [36, 0.8, 0, 0], "fangs", vit((0, 8), fill("#8c0f26", "M -8 8 C -8 22 -14 30 -4 40 C 0 44 -2 52 -14 58 C -2 62 6 56 7 50 C 10 58 20 60 28 54 C 16 52 14 44 14 38 C 14 28 6 22 9 8 Z", "r"), fill("#f0405a", "M -4 8 C -4 21 -9 30 0 38 C 3 42 3 48 0 53 C 5 51 7 46 7 42 C 9 48 13 52 18 53 C 11 48 11 42 10 37 C 9 28 2 21 5 8 Z", "r"), tourne=11, gonfle=0.1, vite=7)),
    ("Égaliseur", [30, 0, 0, 0], "blank", [fill("#0c0d12", box(-52, -19, 104, 46, 15)), line("#3a3f52", 3.5, box(-52, -19, 104, 46, 15), "o"), *[one for i, (h, c) in enumerate(((9, "#5affa0"), (15, "#5affa0"), (22, "#c9ff5a"), (28, "#ffe04a"), (22, "#ff9a2e"), (29, "#ff5a7a"), (20, "#ff5ad0"), (13, "#b07cff"), (8, "#6fc3ff"))) for one in vit((-40 + i * 10, 4), line(c, 6, f"M {-40 + i * 10} {4 - h / 2.4} L {-40 + i * 10} {4 + h / 2.4}"), gonfle=0.42, vite=6.5 + (i * 5 % 4), phase=i * 1.9)]]),
    ("Masque kawaii", [20, 0, 0, 0], "blank", [line("#e6d3dc", 5, "M -66 -14 C -90 -20 -108 -28 -122 -40"), line("#e6d3dc", 5, "M 66 -14 C 90 -20 108 -28 122 -40"), line("#e6d3dc", 5, "M -58 28 C -84 22 -104 10 -120 -10"), line("#e6d3dc", 5, "M 58 28 C 84 22 104 10 120 -10"),
        *vit((0, 10), fill("#e8a0bc", "M -70 -20 C -34 -32 34 -32 70 -20 C 75 12 52 44 0 50 C -52 44 -75 12 -70 -20 Z"), fill("#ffd9e6", "M -66 -18 C -32 -28 32 -28 66 -18 C 70 10 48 39 0 45 C -48 39 -70 10 -66 -18 Z"), line("#f2b3c9", 3.5, "M -64 -6 C -30 -14 30 -14 64 -6"), line("#f2b3c9", 3.5, "M -54 26 C -26 34 26 34 54 26"),
            fill("#e0507f", "M -6 1 L 6 1 L 0 8 Z"), line("#7a2a48", 4.5, "M -15 11 C -12 18 -3 18 0 8 C 3 18 12 18 15 11"), *[fill("#ff8fb4", oval(s * 38, 11, 10, 6)) for s in (-1, 1)], *[line("#7a2a48", 3, d) for d in ("M -26 3 L -50 -2", "M -26 9 L -50 12", "M 26 3 L 50 -2", "M 26 9 L 50 12")], gonfle=0.03, vite=2)]),
    ("Os", [30, 0.4, 0, 0], "", vit((0, 10), *[fill(c, d) for c, z in (("#b9ad94", 0), ("#fff8e8", 2.8)) for d in (box(-46 + z, 1 + z, 92 - 2 * z, 19 - 2 * z, 8), *[oval(s * 48, y, 12 - z) for s in (-1, 1) for y in (1, 19)])], line("#d9cfb8", 3, "M -22 14 L 16 14"), fill(WHITE, oval(-50, -3, 4, 2.6, -30)), tourne=5, dy=2, vite=3.4)),
    ("Cookie", [30, 0.5, 0.4, 0], "", [*vit((30, 12), fill("#8a5426", "M 12 -10 C 24 -20 48 -18 57 0 C 66 18 56 40 35 43 C 18 45 4 36 2 22 C 11 25 17 19 13 13 C 21 12 21 1 12 -10 Z"), fill("#d99a52", "M 18 -9 C 28 -15 45 -13 53 2 C 60 17 52 35 35 38 C 22 40 10 34 7 26 C 16 26 20 20 18 16 C 26 12 25 0 18 -9 Z"), *[fill("#4a2412", oval(x, y, r, r * 0.85, x)) for x, y, r in ((32, -3, 4.6), (45, 8, 5), (30, 14, 4.4), (42, 25, 4.8), (24, 30, 4))], fill("#f2c78a", oval(36, -8, 6, 2.4, 14)), tourne=5, vite=2.2), *[one for x, y, r, q in ((2, 34, 3, 0), (-8, 24, 2.2, 1.5), (10, 48, 2.4, 3)) for one in vit((x, y), fill("#d99a52", oval(x, y, r), "c"), dy=7, dx=2, vite=3, phase=q)]]),
    ("Filet de bave", [18, 0.2, 0.3, 0], "", [*vit((12, 4), fill("#3f9fe0", "M 8 5 C 14 3 18 3 21 5 C 21 18 28 26 26 35 C 24 44 10 44 8 35 C 7 26 10 16 8 5 Z"), fill("#a8e0ff", "M 11 7 C 14 6 16 6 18 7 C 18 20 23 28 22 34 C 20 40 13 40 12 34 C 11 26 13 18 11 7 Z"), fill(WHITE, oval(14, 32, 2.6, 4)), gonfle=0.16, tourne=3, vite=2), *vit((16, 52), fill("#7fcdf7", oval(17, 52, 3.4, 4.4), "c"), dy=7, vite=2, phase=1.2)]),
    ("Défenses", [44, -0.35, 0, 0], "", [*[fill(c, d if s > 0 else miroir(d, 0), "j") for s in (-1, 1) for c, d in (("#b9a77c", path("M 21 9 C 16 -4 22 -20 36 -30 C 41 -16 42 -2 37 9 C 33 14 25 14 21 9 Z")), ("#fff3d2", path("M 24 8 C 20 -3 25 -16 34 -24 C 37 -14 37 -2 33 7 C 31 10 27 10 24 8 Z")))], *vit((29, 2), line("#e9a92c", 5, "M 20 -2 C 26 2 33 2 39 -2", "j"), line("#e9a92c", 4, oval(41, 6, 5.5), "oj"), tourne=5, vite=3), *vit((-28, -26), fill(WHITE, star(-31, -30, 10, 0.26, points=4), "cj"), gonfle=0.3, vite=2.4)]),
    # Ces deux-là coulent sans fin : voir `JETS`.
    ("Souffle de feu", [22, 0.2, 0, 0.5], "", []),
    ("Cascade arc-en-ciel", [33, 0.25, 0, 0.66], "", []),
    ("Bouche cosmique", [42, 0.55, 0, 0.44], "", [
        # Des lèvres de nébuleuse, une galaxie qui tourne au fond, et une poussière d'étoiles qui s'en échappe (voir `JETS`).
        pluie("M -31 11 L 31 11 C 25 27 12 34 0 34 C -12 34 -25 27 -31 11 Z", [("#6a2ae0", 1, 1, 1), ("#d94ad0", 0.8, 1, 0.9), ("#4ac8ff", 0.5, 0.9, 0.9)], 10, 2.6, ((0, 21), (0, 20), (0, 19)), (4, 15, 0.5, 3), "g", dedans=True, ecart=(26, 26, 0.3), vague=6),
        *vit((0, 20), fill("#ffb0ec", "M -14 17 C -8 10 9 10 14 18 C 8 16 1 17 -2 21 C -6 27 -13 24 -14 17 Z", "gl", 0.9), fill("#9fe8ff", "M 14 23 C 10 30 -4 31 -10 27 C -3 27 3 23 5 20 C 9 16 15 17 14 23 Z", "gl", 0.9), spin=1.5), *vit((0, 20), fill("#fffbe6", oval(0, 20, 4.2), "gl"), gonfle=0.3, vite=4),
        poussiere(0, 20, 22, 7, 4, 6, 1.6, "gl", (WHITE, "#ffe9a8"), 2),
        *reduit_haut(0.72, levres("#7a3cf0", "#ff9ae6", 50)), *[lueur(reduit_d(0.72, d), "#9fe8ff", 6, 2.8, 0.35, f + "l", retard=r) for d, f, r in ((LEVRE_HAUT, "h", 0), (LEVRE_BAS, "i", 0.4))]]),
]

# --- Yeux : un œil autour de son centre -----------------------------------------------------------
# Celui de droite ; « m » le retourne à gauche. Drapeaux : p, suit le regard ; g, grandit
# avec la voix ; c, scintille ; t, tourne ; b, bat ; y, une larme qui coule. Le noir
# `NOIR` prend un reflet en volume.

NOIR, NUIT = "#141518", "#17181d"
YEUX = [
    ("Nébuleux", [fill(NOIR, oval(0, 0, 46)), fill("#4a26b0", oval(0, 0, 39)), fill("#ff6ad0", "M -31 8 C -22 -28 18 -32 31 -8 C 14 -16 0 -8 -6 8 C -12 24 -28 22 -31 8 Z", "", 0.8), fill("#5ad9ff", "M 32 2 C 28 26 2 36 -16 26 C 2 22 10 12 14 2 C 18 -6 30 -6 32 2 Z", "", 0.75), fill(WHITE, star(4, -6, 17, 0.28, points=4), "pc"), fill(WHITE, oval(-16, 14, 4), "pc"), fill(WHITE, oval(18, 14, 3), "pc")]),
    ("Ardents", [fill(NOIR, oval(0, 0, 46)), fill("#4a0e08", oval(0, 2, 39), "l"),
        # Un vrai feu, au fond de l'œil : il suit le regard.
        pluie(oval(0, 1, 41), FEU, 15, 0.8, ((0, 36), (0, 12), (0, -32)), (6, 15, 0.35, 1), "pgl", dedans=True, ecart=(24, 7, 0.1), pointe=1.3, elan=0.9, voix=(0.1, 0.25), souffle=(0.25, 8), vague=4),
        pluie(oval(0, 1, 41), [("#ffd23f", 1, 1, 1), ("#fff2b0", 1, 1, 1)], 5, 1.3, ((0, 20), (0, -8), (0, -36)), (0.6, 2.6, 0.3, 0.5), "pl", dedans=True, ecart=(22, 24, 0.2), vague=5, une=True),
        fill(WHITE, oval(-16, -19, 7.5, 5, -35), "l", 0.95), fill(WHITE, oval(17, 20, 3.4), "l", 0.6)]),
    ("Diamants", [fill(NOIR, "M -28 -36 L 28 -36 L 50 -8 L 0 46 L -50 -8 Z"), fill("#4ab8f5", "M -23 -28 L 23 -28 L 39 -8 L 0 34 L -39 -8 Z"), fill(WHITE, "M -23 -28 L -4 -28 L -14 -8 L -39 -8 Z"), fill("#c9f0ff", "M -4 -28 L 14 -8 L -14 -8 Z"), fill("#1f86d0", "M -14 -8 L 14 -8 L 0 34 Z"), fill(WHITE, star(24, -24, 13, 0.28, points=4), "c")]),
    ("Lunes", [fill(NOIR, oval(0, 0, 46)), fill("#ffe08a", "M 8 -30 C -14 -30 -30 -14 -28 6 C -26 26 -4 34 16 26 C 2 20 -8 10 -6 -6 C -5 -18 0 -26 8 -30 Z", "pm"), fill(WHITE, star(17, -6, 11, 0.28, points=4), "pc"), fill(WHITE, oval(22, 14, 2.8), "p")]),
    ("K.O.", vit((0, 0), line(NOIR, 17, "M -28 -28 L 28 28"), line(NOIR, 17, "M 28 -28 L -28 28"), tourne=8, vite=3)),
    ("Pièces", [fill(NOIR, oval(0, 0, 47)), fill("#d98f0e", oval(0, 0, 41)), fill("#ffd34f", oval(0, 0, 34)), fill("#d98f0e", star(0, 1, 23, 0.5), "p"), fill(WHITE, oval(-19, -20, 8, 5, -40)), fill(WHITE, star(26, -26, 13, 0.28, points=4), "c")]),
    ("Reptile", [fill(NOIR, oval(0, 0, 46)), fill("#c9500a", oval(0, 0, 40)), fill("#ffb52e", oval(0, 0, 32)), fill("#ffe68a", oval(0, 0, 20, 30), "p"), fill(NUIT, "M 0 -32 C 9 -12 9 12 0 32 C -9 12 -9 -12 0 -32 Z", "pg"), fill(WHITE, oval(-15, -17, 7, 6))]),
    ("Boutons", [fill(NOIR, oval(0, 0, 46)), fill("#3f66c8", oval(0, 0, 39)), fill("#7d9cf0", oval(-2, -3, 33)), fill("#3f66c8", oval(0, 0, 27)), *vit((0, 0), *[fill(NUIT, oval(x, y, 6)) for x in (-10, 10) for y in (-10, 10)], line(CREAM, 4.5, "M -10 -10 L 10 10"), line(CREAM, 4.5, "M 10 -10 L -10 10"), tourne=16, vite=1.5)]),
    ("Arc-en-ciel", [fill(NOIR, oval(0, 0, 47)), *[one for c, r in (("#ff4a5e", 41), ("#ff9a2e", 35), ("#ffe04a", 29), ("#5fd06a", 23)) for one in vit((0, 0), fill(c, oval(0, 0, r)), gonfle=0.05, vite=3, phase=r / 6)], fill("#3fa8f0", oval(0, 0, 18), "p"), fill(NUIT, oval(0, 0, 13), "pg"), fill(WHITE, oval(-14, -16, 8, 7))]),
    ("Manga", [fill(NOIR, oval(0, 0, 40, 52)), fill("#1f4fc0", oval(0, 6, 32, 42), "p"), fill("#5ad0ff", "M -28 18 C -20 4 20 4 28 18 C 24 38 12 48 0 48 C -12 48 -24 38 -28 18 Z", "p"), fill(NUIT, oval(0, 0, 15, 20), "pg"), fill(WHITE, oval(-12, -22, 12, 14), "p"), fill(WHITE, oval(13, 20, 6, 7), "p"), line(NOIR, 10, "M 22 -46 C 36 -40 44 -30 50 -20", "m")]),
    ("Larmoyants", [fill(NOIR, oval(0, 0, 47)), fill("#5aa9e6", "M -40 12 C -20 4 20 4 40 12 C 32 34 16 42 0 42 C -16 42 -32 34 -40 12 Z", "", 0.85), fill(WHITE, oval(-13, -14, 15, 16), "p"), fill(WHITE, oval(16, 8, 7), "p"), fill("#3f8fd8", "M 34 30 C 46 46 48 58 36 60 C 24 58 24 46 34 30 Z", "my"), fill("#a8dcff", "M 34 38 C 41 48 42 55 36 56 C 29 55 29 48 34 38 Z", "my")]),
    ("Pixels", [fill(NUIT, "M -24 -44 L 24 -44 L 24 -34 L 34 -34 L 34 -24 L 44 -24 L 44 24 L 34 24 L 34 34 L 24 34 L 24 44 L -24 44 L -24 34 L -34 34 L -34 24 L -44 24 L -44 -24 L -34 -24 L -34 -34 L -24 -34 Z"), fill(WHITE, "M -24 -24 L 0 -24 L 0 0 L -24 0 Z", "p"), fill(WHITE, "M 8 8 L 20 8 L 20 20 L 8 20 Z", "p")]),
    ("Robot", [fill(NUIT, box(-44, -38, 88, 76, 20)), line("#5ad9ff", 5, box(-36, -30, 72, 60, 14), "o"), fill("#5ad9ff", oval(0, 0, 18), "pg"), fill("#e0faff", oval(0, 0, 9), "pc"), line("#5ad9ff", 3, "M -28 16 L 28 16", "c")]),
    ("Fleuris", [*vit((0, 0), *[fill(NOIR, move(oval(0, -28, 22, 25), i * 72, (0, 0))) for i in range(5)], *[fill("#ff8fae", move(oval(0, -28, 16, 19), i * 72, (0, 0))) for i in range(5)], spin=0.4), fill(NOIR, oval(0, 0, 19), "p"), fill("#ffd34f", oval(0, 0, 14), "p"), fill(WHITE, oval(-5, -5, 4), "p")]),
    ("Biche", [fill(NOIR, oval(0, 1, 45, 49)), fill("#5a2a14", oval(0, 5, 37, 41), "p"), fill("#a85a2a", "M -30 16 C -18 6 18 6 30 16 C 26 36 12 46 0 46 C -12 46 -26 36 -30 16 Z", "p"), fill("#e8a86a", "M -18 30 C -8 24 8 24 18 30 C 12 40 6 43 0 43 C -6 43 -12 40 -18 30 Z", "p"), fill(NUIT, oval(0, 2, 19, 23), "pg"), fill(WHITE, oval(-12, -16, 13, 15), "p"), fill(WHITE, oval(14, 14, 6), "p"), fill(WHITE, oval(16, -12, 3.4), "pc"), *vit((30, -30), *[line(NOIR, 7.5, d, "m") for d in ("M 14 -44 C 18 -52 22 -57 28 -61", "M 28 -36 C 34 -43 40 -47 47 -50", "M 38 -24 C 45 -29 52 -31 60 -32")], tourne=4, vite=2.4)]),
    ("Smoky", [fill("#5a2a80", "M -46 6 C -50 -36 -22 -60 6 -58 C 34 -56 52 -38 66 -26 C 56 -18 50 -6 44 6 Z", "m", 0.9), fill("#b06be0", "M -42 -6 C -40 -36 -18 -50 6 -49 C 28 -48 42 -36 54 -26 C 46 -20 44 -12 40 -6 Z", "m", 0.75), fill(NOIR, oval(0, 2, 44)), fill("#7a3fd0", oval(0, 4, 32), "p"), fill("#c79bff", "M -26 16 C -14 8 14 8 26 16 C 20 30 10 36 0 36 C -10 36 -20 30 -26 16 Z", "p"), fill(NUIT, oval(0, 3, 15), "pg"), fill(WHITE, oval(-10, -8, 9, 10), "p"), fill(WHITE, oval(12, 14, 4), "p"),
        fill("#5a2a80", "M -45 0 C -46 -30 -24 -45 0 -45 C 24 -45 46 -30 45 0 C 28 -20 -28 -20 -45 0 Z"), fill(NOIR, "M -46 2 C -34 -22 24 -28 44 -10 C 54 -16 62 -22 72 -34 C 70 -12 58 4 44 8 C 28 -14 -28 -14 -46 2 Z", "m"), fill("#ffe0ff", star(16, -38, 8, 0.3, points=4), "mc"), fill("#ffe0ff", star(-14, -36, 6, 0.3, points=4), "mc")]),
    ("Sirène", [fill("#0f5a6a", oval(0, 0, 48)), fill(NOIR, oval(0, 0, 43)), fill("#12a89a", oval(0, 2, 36), "p"), *[line("#8ff5dc", 3, demi(x, y, 8, -7), "p") for x, y in ((-20, -10), (-4, -14), (12, -14), (-24, 6), (22, 2), (-16, 22), (0, 26), (16, 20))], fill("#ff9ad8", "M -28 14 C -18 24 18 24 28 14 C 22 32 10 38 0 38 C -10 38 -22 32 -28 14 Z", "p", 0.65), fill(NUIT, oval(0, 0, 15), "pg"), fill(WHITE, oval(-12, -14, 10, 11), "p"), fill(WHITE, star(17, 10, 11, 0.28, points=4), "pc"), *vit((38, -36), *[fill(c, oval(x, y, r), "m") for c, x, y, r in (("#cfc3b4", 40, -34, 8), ("#fff8ee", 39, -35, 6.4), ("#cfc3b4", 52, -20, 6), ("#fff8ee", 51, -21, 4.6), ("#cfc3b4", 26, -47, 6), ("#fff8ee", 25, -48, 4.6))], gonfle=0.08, vite=3)]),
    ("Pop star", [fill(NOIR, oval(0, 0, 47)), fill("#ff4fa8", oval(0, 0, 40)), fill("#ff9ad0", oval(0, 6, 33, 30)), fill("#ffd0ea", oval(0, 14, 24, 19)), *vit((0, 0), fill("#c42a78", star(0, 1, 28, 0.5), "pg"), fill(WHITE, star(0, 0, 22, 0.5), "pg"), tourne=14, gonfle=0.06, vite=2.6), fill(WHITE, oval(-20, -22, 9, 7, -35)), fill(WHITE, star(28, -24, 13, 0.28, points=4), "c"), *vit((34, -28), *[line(NOIR, 7, d, "m") for d in ("M 28 -38 C 32 -46 38 -51 44 -54", "M 39 -26 C 46 -32 53 -34 60 -35")], tourne=4, vite=2.4)]),
]

# --- Coupes : de nouvelles mèches ------------------------------------------------------------------
# Largeur du corps ; mèches [x, y du bout, angle, demi-ouverture, rayon], cinq au plus ;
# creux entre deux mèches [x, y]. Une coupe remplace la silhouette, qui reste gratuite.

COUPES = [
    ("Pointe", 0.98, [[200, -26, 2, 15, 8]], []),
    ("Cornue", 1.02, [[92, 26, -26, 18, 9], [306, 26, 26, 18, 9]], [[199, 128]]),
    ("Tulipe", 1.0, [[118, 52, -8, 24, 11], [199, 10, 0, 22, 13], [280, 52, 8, 24, 11]], [[156, 104], [242, 104]]),
    ("Huppe", 0.96, [[150, 44, -14, 16, 9], [199, -20, 0, 14, 9], [248, 44, 14, 16, 9]], [[174, 78], [224, 78]]),
    ("Hérisson", 1.04, [[70, 96, -52, 17, 7], [130, 32, -26, 15, 7], [199, 4, 0, 15, 7], [268, 32, 26, 15, 7], [328, 96, 52, 17, 7]], [[100, 116], [164, 90], [234, 90], [298, 116]]),
    ("Bourrasque", 1.0, [[150, 88, 52, 22, 10], [236, 44, 60, 20, 11], [330, 52, 66, 20, 12]], [[150, 118], [246, 108]]),
    ("Volute", 1.0, [[262, 8, 78, 20, 15]], []),
    ("Fontaine", 1.03, [[82, 84, -70, 22, 12], [154, 28, -44, 20, 12], [244, 28, 44, 20, 12], [316, 84, 70, 22, 12]], [[116, 112], [199, 92], [282, 112]]),
    ("Torche", 0.92, [[162, 20, -12, 18, 11], [232, -16, 14, 17, 11]], [[194, 84]]),
    ("Couettes", 1.05, [[62, 84, -62, 22, 15], [336, 84, 62, 22, 15]], [[199, 126]]),
    ("Mohican", 0.98, [[128, 66, -44, 18, 9], [168, 10, -30, 16, 10], [216, -14, -14, 15, 10], [262, 26, 6, 17, 9]], [[142, 96], [188, 72], [240, 76]]),
    ("Flammette", 0.9, [[206, 62, 20, 27, 14]], []),
]

# --- La peau : tatouages et maquillage --------------------------------------------------------------
# Peints sous le visage. Ceux-ci sont immobiles ; les animés sont plus bas. Un œil couvre un disque de rayon 46 ; il
# reste le front, de y = 130 à 195, les joues, vers (110, 316), les tempes et le menton.
# Rien ne dépasse du corps : voir `dedans`.

def dedans(x, y, marge=8):
    """Ce point est-il sur le corps, quelle que soit la silhouette ? En haut, le crâne."""
    k = abs(x - 200) / 143
    return k < 1 and y < 368 - marge and abs(x - 200) < bord(y) - marge and y > 130 + 100 * (1 - math.sqrt(1 - k * k)) + marge


def pointe(cx, cy, angle, loin, marge=8):
    """Le point le plus loin de (cx, cy) dans cette direction, sans quitter le corps."""
    c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
    r = loin
    while r > 0 and not dedans(cx + c * r, cy + s * r, marge):
        r -= 1
    return cx + c * r, cy + s * r


def fuseau(points, large):
    """Un corps souple le long de `points`, de demi-largeur `large(k)`, `k` de 0 à 1."""
    n, cote = len(points), ([], [])
    for i, (x, y) in enumerate(points):
        (a, b), (c, d) = points[max(i - 1, 0)], points[min(i + 1, n - 1)]
        q, w = math.hypot(c - a, d - b) or 1, large(i / (n - 1))
        for s, bout in zip((1, -1), cote):
            bout.append((x - s * (d - b) / q * w, y + s * (c - a) / q * w))
    return souple(cote[0] + cote[1][::-1], True)


def pose(layers, x=0, y=0, size=1, turn=0, flags="", flip=False):
    """Un motif dessiné autour de (0, 0), posé en (x, y)."""
    out = []
    for f, color, alpha, width, d in layers:
        d = miroir(d, 0) if flip else d
        out.append([f + flags, color, alpha, round(width * size, 2), move(d, turn, (0, 0), (x, y), size)])
    return out


ENCRE, VOILE = "#1b1822", "#fff3e0"


def encre(width, *lines, flags="", color=ENCRE):
    """Des traits d'encre, sur un voile clair : ils se lisent aussi sur une flamme sombre."""
    lines = [d if isinstance(d, list) else path(d) for d in lines]
    return [[flags, VOILE, 0.3, width + 4, d] for d in lines] + [[flags, color, 1, width, d] for d in lines]


def plein(color, d, width=4, flags=""):
    """Un aplat de couleur, cerné d'encre. Un détail au trait fin n'a pas de voile."""
    d = d if isinstance(d, list) else path(d)
    return [[flags + "o", VOILE, 0.3, width + 4, d]] * (width >= 3) + [[flags + "o", ENCRE, 1, width, d], [flags, color, 1, 0, d]]


def cerne(color, width, *lines, flags=""):
    """Un trait de couleur, cerné d'encre."""
    lines = [d if isinstance(d, list) else path(d) for d in lines]
    return [[flags, VOILE, 0.3, width + 9, d] for d in lines] + [[flags, ENCRE, 1, width + 5.5, d] for d in lines] + [[flags, color, 1, width, d] for d in lines]


def partout(motif, *places, dos=(200, 232, 1.75)):
    """Un motif sur le visage, aux `places`, et le même en grand dans le dos."""
    x, y, size, *turn = dos
    return [l for place in places for l in pose(motif, *place)] + pose(motif, x, y, size, *turn, flags="q")


ANCRE = [
    *cerne("#4f7fb8", 6, oval(0, -39, 8), flags="o"), *cerne("#4f7fb8", 7, "M -19 -20 L 19 -20", "M 0 -28 L 0 40"),
    *plein("#4f7fb8", "M -44 8 L -26 12 L -30 18 C -24 30 -12 35 0 36 C 12 35 24 30 30 18 L 26 12 L 44 8 L 43 28 L 37 25 C 28 42 12 49 0 52 C -12 49 -28 42 -37 25 L -43 28 Z"),
    line("#a9cdf0", 2.4, "M -2 -14 L -2 34"), line("#a9cdf0", 2.4, "M -32 25 C -24 38 -12 42 -2 44"),
    *cerne(GOLD, 4, "M 14 -34 C 30 -26 20 -8 2 -8 C -18 -6 -18 10 0 11 C 16 12 18 24 4 28"),
]
COEUR = [
    *plein(RED, heart(0, 0, 44)), fill("#8e1626", "M 0 40 C 24 24 46 4 44 -16 C 38 6 18 22 0 40 Z", "", 0.7), line("#ff9a94", 5, "M -32 -14 C -33 -24 -26 -31 -18 -30"),
    *plein("#d9c49a", "M -46 -2 L -60 -10 L -52 2 L -60 14 L -40 14 Z"), *plein("#d9c49a", "M 46 6 L 60 -4 L 53 8 L 60 20 L 40 18 Z"),
    *plein("#fff3d6", "M -47 -8 C -24 -2 20 -14 47 -4 L 47 18 C 20 8 -24 20 -47 12 Z"),
    *[line(ENCRE, 3.4, d) for d in ("M -24 -2 L -11 -3 L -23 10 L -10 9", oval(1, 2, 6.5), "M 24 -3 C 16 -8 11 -3 11 2 C 11 9 20 11 25 5 L 25 1 L 19 1")],
]


def nautique(r=46):
    p = [(math.cos(math.radians(-90 + i * 36)) * r * (0.42 if i % 2 else 1), math.sin(math.radians(-90 + i * 36)) * r * (0.42 if i % 2 else 1)) for i in range(10)]
    return [*plein("#fff3d6", trace(p), 5), *[fill("#c9283a" if i % 2 else ENCRE, trace([(0, 0), p[i], p[i + 1]])) for i in range(0, 10, 2)],
            *[fill("#c9283a", trace([(0, 0), p[i], p[(i + 1) % 10]])) for i in range(1, 10, 2)], *[fill(ENCRE, trace([(0, 0), p[i], p[i + 1]])) for i in range(0, 10, 2)], line("#ff8a86", 2, trace([p[9], p[0]], False))]


HIRONDELLE = [
    *plein("#2f5fae", "M 6 -2 C 10 -26 26 -44 50 -52 C 44 -40 46 -32 40 -26 C 40 -18 32 -14 30 -8 C 26 0 18 4 10 6 Z"),
    *plein("#2f5fae", "M 34 14 C 30 2 18 -4 4 0 C -12 6 -26 20 -52 26 L -36 31 L -50 50 C -30 42 -12 34 8 30 C 22 28 30 22 34 14 L 46 12 L 35 8 Z"),
    fill("#fff3d6", "M 32 16 C 24 14 8 18 -10 30 C 6 30 26 28 32 16 Z"), fill("#d8323a", "M 34 13 C 28 9 20 12 18 18 C 24 24 32 20 34 13 Z"),
    *plein("#3f78cc", "M 8 4 C 0 -18 -20 -36 -50 -38 C -40 -31 -38 -25 -34 -21 C -34 -14 -25 -10 -22 -5 C -14 4 -4 8 8 8 Z"),
    line("#a9cdf0", 2.6, "M -34 -31 C -20 -26 -8 -16 -2 -4"), line("#a9cdf0", 2.6, "M 38 -38 C 28 -30 20 -20 16 -8"), fill(WHITE, oval(29, 7, 2.6)),
]


def pique(kind, color):
    if kind == "coeur":
        return plein(color, heart(0, 0, 34), 5)
    if kind == "carreau":
        return plein(color, "M 0 -38 C 8 -20 16 -10 28 0 C 16 10 8 20 0 38 C -8 20 -16 10 -28 0 C -16 -10 -8 -20 0 -38 Z", 5)
    if kind == "trefle":
        d = [oval(0, -17, 15), oval(-17, 7, 15), oval(17, 7, 15), path("M -3 0 L 3 0 C 4 20 8 30 15 36 L -15 36 C -8 30 -4 20 -3 0 Z")]
        return [["o", VOILE, 0.3, 9, o] for o in d] + [["o", ENCRE, 1, 5, o] for o in d] + [fill(color, o) for o in d]
    return plein(color, "M 0 -42 C 12 -22 38 -12 37 9 C 36 25 16 27 6 14 C 7 26 10 32 17 38 L -17 38 C -10 32 -7 26 -6 14 C -16 27 -36 25 -37 9 C -38 -12 -12 -22 0 -42 Z", 5)


PAS = [fill(ENCRE, "M 0 0 C 12 0 24 14 20 24 C 16 33 7 28 0 28 C -7 28 -16 33 -20 24 C -24 14 -12 0 0 0 Z"), *[fill(ENCRE, oval(x, y, 7.5, 10, a)) for x, y, a in ((-24, -2, -24), (-9, -15, -8), (9, -15, 8), (24, -2, 24))],
       fill("#ff9db8", "M 0 7 C 7 7 14 15 12 21 C 9 25 5 21 0 21 C -5 21 -9 25 -12 21 C -14 15 -7 7 0 7 Z")]
PAS = [["o", VOILE, 0.35, 5, l[4]] for l in PAS[:5]] + PAS

ROSE_ENCRE = [
    *[l for s in (-1, 1) for l in (*plein("#3f8a56", [v * (s if i % 2 == 0 else 1) for i, v in enumerate(path("M 14 18 C 26 6 46 10 58 26 C 44 38 24 38 14 18 Z"))]), line("#1d4a2e", 2.4, [v * (s if i % 2 == 0 else 1) for i, v in enumerate(path("M 20 21 C 32 22 42 23 52 26"))]))],
    *plein("#3f8a56", "M -8 30 C -14 44 -8 54 2 60 C 10 50 10 40 6 30 Z"),
    *plein("#b51f35", "M 0 -44 C 18 -50 36 -38 38 -20 C 50 -6 42 18 26 26 C 14 40 -14 40 -26 26 C -42 18 -50 -6 -38 -20 C -36 -38 -18 -50 0 -44 Z"),
    fill("#e0394e", "M 0 -38 C 16 -44 32 -32 32 -18 C 38 -4 32 8 24 12 C 8 26 -10 24 -22 12 C -36 4 -36 -10 -30 -20 C -28 -34 -14 -42 0 -38 Z"),
    fill("#ff7480", "M -26 -14 C -22 -30 -8 -36 2 -32 C -10 -28 -18 -20 -18 -8 C -22 -8 -25 -10 -26 -14 Z"),
    *[line(ENCRE, 3, d) for d in ("M -2 -8 C -8 -8 -8 -18 0 -19 C 10 -20 14 -10 8 -3 C 1 5 -14 3 -17 -8 C -20 -24 -4 -34 10 -30 C 26 -26 28 -8 20 4", "M -17 -6 C -22 10 -4 22 14 14", "M -34 -14 C -36 6 -22 24 -2 28", "M 34 -12 C 36 6 28 18 14 26")],
]


def grue():
    """Une grue en papier plié : des facettes, du clair au sombre."""
    f = lambda c, *p: plein(c, trace(p), 2.6)
    return [*f("#e06a7c", (-6, 12), (-54, -4), (-22, 24)), *f("#fff3e0", (-6, 12), (-16, -52), (10, 0)), *f("#f2b8c0", (-6, 12), (-16, -52), (-30, 8)), *f("#ffd9d9", (10, 0), (24, -46), (22, 14)), *f("#f2b8c0", (22, 14), (24, -46), (38, 2)),
            *f("#c9465c", (-22, 24), (-6, 12), (22, 14), (4, 34)), *f("#ffe9e2", (-6, 12), (10, 0), (22, 14)), *f("#fff3e0", (18, 20), (46, -20), (28, 16)), *f("#e06a7c", (46, -20), (60, -12), (42, -11))]


def montagnes():
    sapin = lambda x, y, s: [fill(ENCRE, trace([(x, y - 22 * s), (x + 7 * s, y - 10 * s), (x + 4 * s, y - 10 * s), (x + 10 * s, y), (x - 10 * s, y), (x - 4 * s, y - 10 * s), (x - 7 * s, y - 10 * s)]))]
    return [*plein("#f6c98a", oval(0, 0, 46), 6), fill("#e8604a", oval(14, -14, 13)), fill("#4d6fa3", "M -43 10 L -18 -26 L 2 4 L 16 -10 L 42 16 C 38 32 20 44 0 44 C -20 44 -38 30 -43 10 Z"),
            fill(WHITE, "M -18 -26 L -8 -11 L -14 -14 L -18 -8 L -23 -14 L -28 -11 Z"), fill(WHITE, "M 16 -10 L 24 -2 L 18 -3 L 14 2 L 9 -3 Z"), fill("#2f4a73", "M -45 14 C -24 6 -8 20 10 14 C 24 10 36 14 44 16 C 38 34 20 45 0 45 C -20 45 -40 34 -45 14 Z"),
            *[l for a in ((-30, 26, 1), (-14, 34, 1.15), (6, 36, 1), (24, 30, 1.2)) for l in sapin(*a)], line(ENCRE, 6, oval(0, 0, 46), "o")]


def boussole():
    def branches(r, q, a0, sombre, clair):
        out = []
        for i in range(4):
            a = math.radians(a0 + i * 90)
            t, g, d = (math.cos(a) * r, math.sin(a) * r), (math.cos(a - math.pi / 4) * q, math.sin(a - math.pi / 4) * q), (math.cos(a + math.pi / 4) * q, math.sin(a + math.pi / 4) * q)
            out += [*plein(clair, trace([(0, 0), g, t, d]), 3), fill(sombre, trace([(0, 0), t, d]))]
        return out
    return [*encre(3.4, oval(0, 0, 40), oval(0, 0, 33), flags="o"), *[line(ENCRE, 2.4, trace([(math.cos(a) * 33, math.sin(a) * 33), (math.cos(a) * 40, math.sin(a) * 40)], False)) for a in (math.radians(i * 15) for i in range(24))],
            *branches(34, 11, 45, "#8a5a10", GOLD), *branches(56, 13, 0, "#a81e30", "#fff3d6"), *plein(GOLD, oval(0, 0, 6), 3)]


CRANE = [
    *[l for s in (0, 1) for l in pose(ROSE_ENCRE, (-1, 1)[s] * 42, 26, 0.42, flip=bool(s))],
    *plein("#f7eeda", "M 0 -48 C 30 -48 44 -28 42 -4 C 41 8 34 14 30 18 C 30 28 28 36 22 42 L -22 42 C -28 36 -30 28 -30 18 C -34 14 -41 8 -42 -4 C -44 -28 -30 -48 0 -48 Z", 5),
    fill("#d8c6a0", "M 42 -8 C 42 8 34 14 30 18 C 30 28 28 36 22 42 L 8 42 C 20 34 20 20 26 8 C 34 -4 36 -20 32 -36 C 40 -28 43 -18 42 -8 Z", "", 0.8),
    *[fill(ENCRE, "M -8 -2 C -10 -14 -28 -16 -32 -4 C -34 8 -26 16 -17 14 C -10 12 -7 6 -8 -2 Z" if s else "M 8 -2 C 10 -14 28 -16 32 -4 C 34 8 26 16 17 14 C 10 12 7 6 8 -2 Z") for s in (0, 1)],
    fill(ENCRE, "M 0 8 C 4 14 7 20 5 22 C 2 22 1 19 0 19 C -1 19 -2 22 -5 22 C -7 20 -4 14 0 8 Z"), *[line(ENCRE, 2.8, f"M {x} 29 L {x} 41") for x in (-15, -7.5, 0, 7.5, 15)], line(ENCRE, 2.8, "M -22 29 C -8 26 8 26 22 29"),
    fill("#d8323a", oval(-19, 1, 4)), fill("#d8323a", oval(19, 1, 4)), line(ENCRE, 2.6, "M 6 -46 L 0 -36 L 7 -30 L 2 -22"),
]

SOLEIL_LUNE = [
    *[l for i in range(-3, 4) for l in plein(GOLD if i % 2 else "#e8603a", pose([fill(GOLD, "M 28 -7 C 40 -6 48 -4 56 0 C 48 4 40 6 28 7 Z")], turn=180 + i * 26)[0][4], 3)],
    *plein(GOLD, oval(0, 0, 33), 4), fill("#26345e", "M 0 -33 C 44 -33 44 33 0 33 C 14 20 -12 12 2 0 C 12 -10 -8 -20 0 -33 Z"), line(ENCRE, 3, "M 0 -33 C -8 -20 12 -10 2 0 C -12 12 14 20 0 33"),
    fill("#fff3d6", "M 40 -34 C 60 -16 60 18 38 35 C 48 16 50 -12 40 -34 Z"), line(ENCRE, 3, "M 40 -34 C 60 -16 60 18 38 35 C 48 16 50 -12 40 -34 Z", "o"),
    line(ENCRE, 3.2, "M -20 -6 C -16 -11 -10 -11 -7 -6"), line("#cfe0ff", 3.2, "M 10 -4 C 13 0 19 0 22 -4"), line(ENCRE, 3, "M -14 11 C -10 16 -5 17 -1 16"), line("#cfe0ff", 3, "M 2 16 C 7 17 12 15 14 11"), *[fill("#cfe0ff", star(x, y, r, 0.35, points=4)) for x, y, r in ((13, -20, 5), (24, 10, 4))],
]


def phalene():
    haut = "M 4 -10 C 14 -34 40 -44 62 -38 C 62 -22 54 -4 40 4 C 26 8 12 6 4 2 Z"
    bas_ = "M 4 2 C 18 4 36 8 40 18 C 40 32 28 42 18 40 C 10 32 5 20 4 8 Z"
    cote = [*plein("#8a6a9c", bas_), fill("#d8b8d0", "M 10 10 C 20 10 30 14 32 20 C 32 28 26 34 20 33 C 14 28 11 20 10 10 Z"), *plein("#5b4470", haut), fill("#a98abf", "M 14 -10 C 22 -26 38 -34 54 -32 C 52 -20 46 -8 36 -2 C 28 0 20 -2 14 -10 Z"),
            *plein(GOLD, oval(36, -18, 8), 3), fill(ENCRE, oval(36, -18, 4)), fill(ENCRE, oval(22, 23, 4.5)), line("#fff3e0", 2, "M 48 -34 C 50 -22 44 -10 38 -2")]
    return [*cote, *pose(cote, flip=True), *encre(2.6, "M 2 -18 C 6 -30 12 -34 20 -34", "M -2 -18 C -6 -30 -12 -34 -20 -34"), *plein("#d8b8d0", "M 0 -22 C 9 -20 9 -8 6 4 C 5 18 3 28 0 34 C -3 28 -5 18 -6 4 C -9 -8 -9 -20 0 -22 Z"),
            *[line(ENCRE, 2.4, f"M {-w} {y} L {w} {y}") for y, w in ((2, 5), (10, 4.5), (18, 3.5))], fill(ENCRE, oval(-3, -14, 1.8)), fill(ENCRE, oval(3, -14, 1.8))]


FLEUR = lambda r=1, turn=0: [l for i in range(5) for l in pose(plein("#ffc9da", "M 0 -2 C -13 -8 -13 -24 -5 -28 L 0 -23 L 5 -28 C 13 -24 13 -8 0 -2 Z", 2.9), turn=turn + i * 72, size=r)] + [l for i in range(5) for l in pose([line("#e0567f", 1.8, "M 0 -4 L 0 -14")], turn=turn + i * 72, size=r)] + [fill("#d8323a", oval(0, 0, 4 * r))]


def koi(clair="#fff6ea", tache="#e8452c"):
    """Une carpe qui se retourne, vue de dessus."""
    p = tournant(-6, 24, 44, -168, 6, 15)
    corps = fuseau(p, lambda k: 4 + 13 * math.sin(min(1, k * 1.12 + 0.02) * math.pi) ** 0.7 * (0.55 + 0.6 * k))
    (x, y) = p[0]
    return [*plein("#f7c9b0", f"M {x} {y} C {x-22} {y+2} {x-20} {y+22} {x-10} {y+34} C {x-4} {y+26} {x} {y+24} {x+4} {y+30} C {x+14} {y+26} {x+12} {y+8} {x} {y} Z", 3.4),
            *plein("#f7c9b0", "M 20 -10 C 28 -24 44 -28 54 -22 C 50 -10 40 -4 30 -2 Z", 3.4), *plein("#f7c9b0", "M 8 6 C 0 14 0 26 8 32 C 16 26 20 18 18 10 Z", 3.4),
            *plein(clair, corps, 4), *[fill(tache, fuseau(p[a:b], lambda k, w=w: w * math.sin(0.15 + k * 2.8) + 1)) for a, b, w in ((2, 6, 7), (7, 11, 11))], fill(tache, oval(p[13][0], p[13][1] - 1, 6, 7)),
            *[line("#c98a78", 1.8, [*tournant(px, py, 6, a - 60, a + 60, 3)[0], *path("M {} {} Q {} {} {} {}".format(*[v for q in tournant(px, py, 6, a - 60, a + 60, 3) for v in q]))[2:]]) for (px, py), a in ((p[i], -168 + 174 * i / 14 - 90) for i in (4, 6, 8, 10))],
            fill(ENCRE, oval(p[13][0] - 9, p[13][1] + 1, 2.6)), fill(ENCRE, oval(p[13][0] + 9, p[13][1] + 1, 2.6)), *encre(2, f"M {p[14][0]-5} {p[14][1]+5} C {p[14][0]-10} {p[14][1]+10} {p[14][0]-9} {p[14][1]+15} {p[14][0]-12} {p[14][1]+18}", f"M {p[14][0]+4} {p[14][1]+5} C {p[14][0]+8} {p[14][1]+10} {p[14][0]+7} {p[14][1]+15} {p[14][0]+11} {p[14][1]+17}")]


def rosace(r, n, *anneaux):
    """Un anneau de `n` pétales par (de, à, demi-largeur, couleur)."""
    out = []
    for de, a, w, color in anneaux:
        petale = path(f"M {de} 0 C {de + (a-de)*0.3} {-w} {de + (a-de)*0.75} {-w} {a} 0 C {de + (a-de)*0.75} {w} {de + (a-de)*0.3} {w} {de} 0 Z")
        out += [l for i in range(n) for l in pose(plein(color, petale, 2.6), turn=i * 360 / n + (180 / n if color == GOLD else 0), size=r)]
    return out


MANDALA = [*encre(2.4, oval(0, 0, 57), flags="o"), *rosace(1, 12, (30, 56, 8, "#2f7f8f"), (24, 44, 7, GOLD)), *plein("#fff3d6", oval(0, 0, 27), 3), *rosace(1, 8, (8, 26, 7, "#c9465c")), *plein(GOLD, oval(0, 0, 8), 3), fill(ENCRE, oval(0, 0, 3))]


def dentelle(cx, cy, r, n, colors, flags="m"):
    """Des pétales et des points autour d'un œil."""
    out = []
    for i in range(n):
        a = i * 360 / n
        x, y = cx + math.cos(math.radians(a)) * (r + 6), cy + math.sin(math.radians(a)) * (r + 6)
        if dedans(x, y, 5) and x < 194 and not (x > 158 and y > 290):
            out += pose(plein(colors[i % 2], "M 0 -7 C 5 -5 8 -2 9 0 C 8 2 5 5 0 7 Z", 2.2), x - math.cos(math.radians(a)) * 5, y - math.sin(math.radians(a)) * 5, 1, a, flags)
    return out


def loup():
    """Une tête de loup en facettes, moitié par moitié."""
    f = lambda c, *p: plein(c, trace(p), 2.2)
    cote = [*f("#5d6b8c", (0, -22), (12, -26), (38, -56), (42, -20), (30, -8)), *f("#e0a0a8", (20, -28), (35, -46), (36, -22)), *f("#8494b8", (0, -22), (30, -8), (10, 0)), *f("#b9c6e0", (30, -8), (42, -20), (50, 14), (34, 10)), *f("#e9eef9", (34, 10), (50, 14), (30, 32), (20, 18)),
            *f("#aab8d6", (0, -22), (10, 0), (8, 24), (0, 24)), *f("#dbe3f4", (10, 0), (34, 10), (20, 18), (8, 24)), *f("#f7f9ff", (8, 24), (20, 18), (30, 32), (10, 48), (0, 40), (0, 34)), *f(GOLD, (13, 2), (27, 5), (18, 11)), fill(ENCRE, oval(19, 6, 2.6))]
    return [*cote, *pose(cote, flip=True), *plein(ENCRE, "M -8 24 L 8 24 L 4 33 L 0 36 L -4 33 Z", 2)]


def dragon(p, large, corps="#2f9a6a", ventre="#f6d98a", tete=1.0, retourne=False, flags=""):
    """Un dragon le long de `p`, de la queue à la tête."""
    n = len(p)
    w = lambda k: large * (0.12 + 0.88 * min(1, k * 1.9) ** 0.8) * (1 - 0.25 * max(0, k - 0.8) * 5)
    cote = 1 if retourne else -1
    out, creux = [], []
    for i in range(1, n - 1):
        (a, b), (x, y), (c, d) = p[i - 1], p[i], p[i + 1]
        q, k = math.hypot(c - a, d - b), i / (n - 1)
        ux, uy = (c - a) / q, (d - b) / q
        nx, ny = uy * cote * -1, -ux * cote * -1
        h = w(k)
        creux.append((x, y, ux, uy, nx, ny, h))
        out += plein("#f2703a", trace([(x + nx * h * 0.7 - ux * h * 0.6, y + ny * h * 0.7 - uy * h * 0.6), (x + nx * h * 1.95 - ux * h * 0.7, y + ny * h * 1.95 - uy * h * 0.7), (x + nx * h * 0.7 + ux * h * 0.6, y + ny * h * 0.7 + uy * h * 0.6)]), 2.4)
    out += plein(corps, fuseau(p, w), 4)
    for x, y, ux, uy, nx, ny, h in creux:
        out += [line(ventre, h * 0.5, trace([(x - nx * h * 0.55 - ux * h * 0.12, y - ny * h * 0.55 - uy * h * 0.12), (x - nx * h * 0.6 + ux * h * 0.3, y - ny * h * 0.6 + uy * h * 0.3)], False)),
                line("#1c5f44", max(1.6, h * 0.16), [*path("M {} {} Q {} {} {} {}".format(x + nx * h * 0.6 - ux * h * 0.3, y + ny * h * 0.6 - uy * h * 0.3, x + nx * h * 0.15 + ux * h * 0.7, y + ny * h * 0.15 + uy * h * 0.7, x - nx * h * 0.15 - ux * h * 0.3, y - ny * h * 0.15 - uy * h * 0.3))])]
    (a, b), (x, y) = p[-2], p[-1]
    turn = math.degrees(math.atan2(y - b, x - a))
    gueule = [
        *cerne(GOLD, 4, "M -4 -13 C -14 -22 -24 -24 -34 -20", "M 4 -13 C 0 -26 -10 -34 -22 -36"), *plein("#f2703a", "M -8 10 C -20 12 -26 20 -30 28 C -22 26 -18 26 -14 30 C -12 22 -4 18 4 16 Z", 2.6),
        *plein("#c9283a", "M 10 6 L 40 8 L 34 16 L 8 16 Z", 2.6), *plein(corps, "M -12 -12 C -2 -20 14 -18 20 -10 C 28 -12 40 -12 46 -4 C 48 2 46 6 42 7 C 32 5 22 7 14 9 C 18 13 28 14 36 14 C 32 22 18 24 6 20 C -8 18 -18 4 -12 -12 Z", 3.4),
        *[fill(WHITE, trace([(x, 7), (x + 5, 6.5), (x + 3, 12)])) for x in (22, 31, 38)], *plein(GOLD, oval(12, -7, 5.5, 4.5, 14), 2.2), fill(ENCRE, oval(13.5, -7, 1.8, 3.6)), fill(ENCRE, oval(41, -3, 2)), *encre(2.4, "M 42 2 C 54 0 56 -12 66 -12", "M 38 9 C 50 14 54 24 64 22"),
    ]
    if retourne:
        gueule = [[*l[:4], [v if i % 2 == 0 else -v for i, v in enumerate(l[4])]] for l in gueule]
    out += pose(gueule, x, y, tete, turn)
    return [[l[0] + flags, *l[1:]] for l in out]


def plumes(cx, cy, r, angles, longs, w, colors, marge=6, flags="m"):
    """Des plumes autour d'un œil, de la plus loin à la plus proche."""
    out = []
    for a, long in zip(angles, longs):
        x, y = cx + math.cos(math.radians(a)) * r, cy + math.sin(math.radians(a)) * r
        q = long
        while q > 6 and not dedans(x + math.cos(math.radians(a)) * q, y + math.sin(math.radians(a)) * q, marge):
            q -= 1
        for color, k, z in zip(colors, (1, 0.74, 0.46), (1, 0.66, 0.36)):
            d = path(f"M {-r*0.12} 0 C {q*k*0.3} {-w*z} {q*k*0.8} {-w*z*0.9} {q*k} 0 C {q*k*0.8} {w*z*0.55} {q*k*0.3} {w*z} {-r*0.12} 0 Z")
            out += pose(plein(color, d, 2.6) if k == 1 else [fill(color, d)], x, y, 1, a, flags)
    return out


def pied(y0, marge=5):
    """Le bas du corps, du bord droit au bord gauche, à partir de `y0`."""
    hauteurs = [y0 + (363 - y0) * math.sin(i / 7 * math.pi / 2) for i in range(8)]
    droite = [(200 + bord(y) - marge, y) for y in hauteurs]
    return droite + [(400 - x, y) for x, y in droite[::-1]]


def nappe(crete, marge=5):
    """Ce qui remplit le bas du corps sous une crête qui va de gauche à droite."""
    d = path(crete)
    y = d[-1]
    return d + trace([tuple(d[-2:]), *pied(max(y, 300), marge), tuple(d[:2])], False)[2:]


def toile(cx, cy, angles, loin, rayons, creux, flags=""):
    bouts = [pointe(cx, cy, a, loin, 7) for a in angles]
    out = encre(2.8, *[trace([(cx + math.cos(math.radians(a)) * creux, cy + math.sin(math.radians(a)) * creux), b], False) for a, b in zip(angles, bouts)], flags=flags)
    for r in rayons:
        for (a, p), (b, q) in zip(zip(angles, bouts), zip(angles[1:], bouts[1:])):
            r1, r2 = min(r, math.dist((cx, cy), p)), min(r, math.dist((cx, cy), q))
            if min(r1, r2) < r - 9:
                continue
            m = (r1 + r2) / 2 * 0.88
            at = lambda t, k: (cx + math.cos(math.radians(t)) * k, cy + math.sin(math.radians(t)) * k)
            out += encre(2.4, "M {} {} Q {} {} {} {}".format(*at(a, r1), *at((a + b) / 2, m), *at(b, r2)), flags=flags)
    return out


ARAIGNEE = [*encre(2.6, *[d for s in (-1, 1) for d in (f"M {s*4} -2 L {s*13} -10 L {s*18} -3", f"M {s*5} 1 L {s*15} -3 L {s*20} 6", f"M {s*5} 4 L {s*14} 6 L {s*17} 15", f"M {s*4} 7 L {s*10} 13 L {s*11} 22")]), *plein(ENCRE, oval(0, 8, 8, 9.5), 2), fill(ENCRE, oval(0, -4, 5.5)), fill("#d8323a", "M -4 5 L 4 5 L -4 13 L 4 13 Z")]


def barbele(y, flags="", ampl=17, large=112):
    out, n = [], 40
    ligne = lambda x: y - ampl * (1 - ((x - 200) / large) ** 2)
    xs = [200 - large + 2 * large * i / n for i in range(n + 1)]
    for s in (1, -1):
        out += encre(3.2, souple([(x, ligne(x) + s * 3.4 * math.sin(i * math.pi / 4)) for i, x in enumerate(xs)]), flags=flags, color="#2a2834" if s > 0 else "#565468")
    for x in (200 + k * large * 0.36 for k in (-2.3, -1.15, 0, 1.15, 2.3)):
        b = ligne(x)
        out += encre(3, f"M {x-9} {b-11} L {x+7} {b+11}", f"M {x+9} {b-11} L {x-7} {b+11}", flags=flags) + [line("#565468", 5, f"M {x-3} {b-3} L {x+3} {b+3}", flags)]
    return out


def signes(place, color, width=4, flags="l"):
    """Une écriture inventée, qui luit."""
    formes = ["M 0 -13 L 0 13 M 0 -5 L 9 -12", "M -7 -12 L 7 0 L -7 12", "M -7 12 L -7 -12 L 7 12 L 7 -12", "M 0 13 L 0 -4 M -9 -13 L 0 -4 L 9 -13", "M -8 0 L 0 -12 L 8 0 L 0 12 Z", "M -6 -13 L -6 13 M 6 -13 L 6 13 M -6 0 L 6 0", "M -8 -12 L 8 -12 M 0 -12 L 0 13"]
    out = []
    for i, (x, y, a, size) in enumerate(place):
        for d in formes[i % len(formes)].split(" M "):
            d = move(path(d if d.startswith("M") else "M " + d), a, (0, 0), (x, y), size)
            out += [line("#0d3a44", width + 4, d, flags.replace("l", "")), line(color, width, d, flags), line("#e8fffb", width * 0.34, d, flags)]
    return out


def ciel(points, liens, flags="", size=1):
    out = [line("#fff0b8", 2.2 * size, trace([points[a], points[b]], False), "l" + flags) for a, b in liens]
    return [["" + flags, "#141a3c", 0.55, 6 * size, l[4]] for l in out] + out + [l for i, (x, y) in enumerate(points) for l in (fill("#141a3c", star(x, y, (13 if i % 3 == 0 else 9.5) * size, 0.42, points=4), flags, 0.75), fill("#fff6d0", star(x, y, (10 if i % 3 == 0 else 7) * size, 0.34, points=4), "l" + flags))]


def circuit(flags=""):
    """Des pistes et leurs pastilles, sur la moitié gauche."""
    pistes = [[(74, 214), (88, 200), (88, 178), (104, 162)], [(126, 190), (126, 172), (142, 156), (170, 156), (182, 144)], [(152, 192), (152, 176), (160, 168), (190, 168)], [(178, 200), (190, 188), (208, 188), (220, 176), (220, 156)],
              [(72, 268), (84, 280), (84, 296), (98, 310), (98, 324)], [(108, 288), (108, 300), (122, 314), (122, 338)], [(134, 294), (134, 306), (146, 318), (146, 346), (158, 356)]]
    out = [line("#0c2430", 8, trace(p, False), flags) for p in pistes] + [line("#28e0f0", 3.4, trace(p, False), "l" + flags) for p in pistes]
    for x, y in [e for p in pistes for e in (p[0], p[-1])]:
        out += [fill("#0c2430", oval(x, y, 7.5), flags), fill("#28e0f0", oval(x, y, 5), "l" + flags), fill("#eaffff", oval(x, y, 2.2), "l" + flags)]
    return out


PUCE = [*[l for a in range(4) for k in (-24, 0, 24) for p in ([(k, 34), (k, 50), (k * 1.7, 66 if k else 78), (k * 1.7, 76 if k else 78)],) for d in (move(trace(p, False), a * 90, (0, 0), (200, 244)),) for q in (d[-2:],) for l in (line("#0c2430", 9, d, "q"), line("#28e0f0", 4, d, "lq"), fill("#0c2430", oval(*q, 9), "q"), fill("#28e0f0", oval(*q, 6), "lq"), fill("#eaffff", oval(*q, 2.6), "lq"))],
        fill("#0c2430", box(160, 204, 80, 80, 12), "q"), line("#28e0f0", 4, box(167, 211, 66, 66, 8), "lqo"), line("#28e0f0", 5, "M 182 230 L 218 230 L 182 260 L 218 260", "lq"), line("#eaffff", 1.8, "M 182 230 L 218 230 L 182 260 L 218 260", "lq")]


def tribal(flags="m"):
    lames = ["M 194 196 C 176 160 130 146 92 172 C 122 160 152 168 168 184 C 144 174 108 176 78 204 C 112 186 158 188 194 196 Z", "M 70 214 C 60 240 62 278 84 312 C 78 284 78 262 86 236 C 78 232 73 224 70 214 Z", "M 88 284 C 92 318 122 344 160 350 C 140 338 126 326 118 306 C 126 312 140 316 156 314 C 128 308 104 300 88 284 Z",
             "M 200 134 C 194 148 184 156 172 160 C 184 162 194 172 200 186 Z", "M 170 354 C 180 344 190 342 200 344 L 200 360 C 188 360 178 358 170 354 Z"]
    return [[flags + "o", VOILE, 0.3, 4, path(d)] for d in lames] + [fill(ENCRE, d, flags) for d in lames]


def phenix(flags="m"):
    return [*plumes(138, 246, 44, (-196, -176, -156, -136, -116, -96, -76), (30, 36, 44, 52, 50, 42, 30), 10, ("#c9283a", "#f2703a", "#ffd25a"), flags=flags), *plumes(138, 246, 44, (128, 146, 164), (32, 26, 22), 9, ("#c9283a", "#f2703a", "#ffd25a"), flags=flags)]


PHENIX_TETE = [*[l for a in (-24, 0, 24) for l in pose([*plein("#f2703a", "M 0 -20 C -5 -30 -4 -42 0 -50 C 4 -42 5 -30 0 -20 Z", 2.6), fill("#ffd25a", oval(0, -42, 2.6, 4))], turn=a)],
               *plein("#c9283a", "M 0 -26 C 14 -26 20 -14 18 -2 C 16 14 8 26 0 44 C -8 26 -16 14 -18 -2 C -20 -14 -14 -26 0 -26 Z", 3.4), fill("#f2703a", "M 0 -20 C 10 -20 14 -10 12 0 C 10 12 5 20 0 32 C -5 20 -10 12 -12 0 C -14 -10 -10 -20 0 -20 Z"),
               *plein(GOLD, "M 0 -4 C 6 -2 6 6 0 16 C -6 6 -6 -2 0 -4 Z", 2.4), *[fill("#fff3d6", oval(s * 8, -8, 4.2, 3.2, s * 20)) for s in (-1, 1)], *[fill(ENCRE, oval(s * 7.4, -8, 1.9)) for s in (-1, 1)]]


def sceau(flags=""):
    """Un œil au milieu du front, et l'or qui en coule."""
    or_ = lambda w, *d, f="": [line("#6a3d06", w + 4, x, f + flags) for x in d] + [line("#ffcf4d", w, x, "l" + f + flags) for x in d] + [line("#fffbe0", w * 0.36, x, "l" + f + flags) for x in d]
    rayons = [trace([(200 + math.cos(a) * 34, 164 + math.sin(a) * 25), pointe(200, 164, math.degrees(a), 50 if i % 2 else 42, 6)], False) for i, a in ((i, math.radians(-90 + i * 20)) for i in range(-4, 5))]
    return [*or_(3.4, *rayons), *or_(3.6, "M 166 164 C 180 142 220 142 234 164 C 220 186 180 186 166 164 Z", f="o"), fill("#3a1c5e", "M 170 164 C 182 146 218 146 230 164 C 218 182 182 182 170 164 Z", flags), fill("#b45cff", oval(200, 164, 13.5), "l" + flags), fill("#ff9af0", oval(200, 164, 9), "l" + flags), fill("#1b0b30", oval(200, 164, 3.4, 10.5), flags), fill(WHITE, oval(195, 158, 3), "l" + flags),
            *or_(3.6, "M 160 170 C 134 166 104 172 84 200 C 68 224 68 262 82 290", "M 200 192 L 200 222", "M 188 200 C 192 206 196 212 200 222", "M 84 296 C 96 322 120 344 152 352", "M 176 352 L 200 360", "M 84 200 C 78 190 82 180 92 176", "M 84 296 C 98 294 108 300 110 312 C 111 322 100 326 96 318", f="m"),
            *[l for x, y, r in ((74, 246, 7), (122, 338, 7), (120, 172, 7), (200, 236, 6), (166, 354, 5)) for l in (fill("#6a3d06", star(x, y, r + 4, 0.5, points=4), "m" + flags), fill("#ffcf4d", star(x, y, r + 1, 0.42, points=4), "lm" + flags), fill("#fffbe0", star(x, y, r * 0.55, 0.42, points=4), "lm" + flags))]]


def serpent():
    p = [(158, 340), (134, 336), (110, 322), *tournant(138, 246, 57, 128, 292, 12), (178, 180), (196, 168), (216, 164)]
    large = lambda k: 8.6 * min(1, k * 4 + 0.15) * (1 if k < 0.9 else 0.82)
    ys = lisse(souple(p), 2)[1::6]
    taches = [(x, ys[i]) for i, x in enumerate(lisse(souple(p), 2)[0::6]) if i % 2 and 3 < i < 32]
    tete = [*encre(2.6, "M 26 0 L 38 0 L 45 -5 M 38 0 L 45 5".split(" M ")[0], "M 38 0 L 45 5", color="#d8323a"), *plein("#5fae4e", "M -10 -7 C 0 -16 18 -12 28 -3 L 28 3 C 18 12 0 16 -10 7 Z", 3.4), *[fill("#ffe04a", oval(12, s * 6, 3.6, 2.6, s * 14)) for s in (-1, 1)], *[fill(ENCRE, oval(12.6, s * 6, 1.3, 2.4)) for s in (-1, 1)]]
    grand = [(200 + 62 * math.sin(k * 7.2) * (1 - 0.35 * k), 348 - 150 * k) for k in (i / 20 for i in range(21))]
    return [*plein("#5fae4e", fuseau(p, large), 4), *[l for x, y in taches for l in (fill("#2a6a3a", oval(x, y, 5.6)), fill("#d9f08a", oval(x, y, 2.8)))], *pose(tete, 218, 164, 0.95, -4),
            *plein("#5fae4e", fuseau(grand, lambda k: 14 * min(1, k * 4 + 0.12)), 5, "q"), *[l for x, y in grand[3:20] for l in (fill("#2a6a3a", oval(x, y, 9), "q"), fill("#d9f08a", oval(x, y, 4.4), "q"))], *pose(tete, *grand[-1], 1.35, -62, "q")]


def vague(flags=""):
    griffe = lambda x, y, s, f=1: [l for l in pose([*plein("#f4fbff", "M -20 8 C -24 -8 -8 -22 8 -18 C 18 -15 22 -6 18 0 C 14 -6 8 -7 4 -4 C 8 0 8 6 3 8 C 0 3 -5 2 -8 6 C -8 12 -14 14 -20 8 Z", 2.8)], x, y, s, 0, flags, f < 0)]
    return [*[[f + flags, c, a, w, d] for f, c, a, w, d in (*plein("#2f6fb0", nappe("M 74 296 C 92 282 112 286 122 304 C 134 322 156 336 182 336 C 214 336 232 324 250 326 C 280 330 300 312 324 300")), fill("#17407a", nappe("M 92 326 C 116 338 142 352 180 350 C 222 348 240 336 262 340 C 284 342 296 334 308 324", 7)),
                                                       line("#bfe4ff", 3, "M 86 306 C 104 304 116 326 146 338"), line("#bfe4ff", 3, "M 220 344 C 246 332 266 340 294 328"), line("#7fc0ee", 2.6, "M 112 338 C 134 352 160 358 190 358"), line("#7fc0ee", 2.6, "M 224 358 C 250 350 268 350 284 344"))],
            *griffe(94, 298, 0.95), *griffe(120, 312, 0.7), *griffe(304, 306, 0.85, -1), *griffe(278, 326, 0.62, -1), *[fill("#f4fbff", oval(x, y, r), flags) for x, y, r in ((74, 276, 3.4), (326, 282, 3), (146, 318, 3), (252, 314, 2.8))]]


FUJI = [*plein("#e8604a", oval(20, -16, 16), 3.4), *plein("#4d6fa3", "M -50 26 C -28 16 -18 -14 -8 -20 L 8 -20 C 18 -14 28 16 50 26 Z", 3.6), fill(WHITE, "M -8 -20 L 8 -20 C 13 -17 17 -8 20 -2 L 12 -6 L 7 2 L 0 -6 L -7 2 L -12 -6 L -20 -2 C -17 -8 -13 -17 -8 -20 Z"), line("#fff3e0", 3, "M 30 0 L 48 0"), line("#fff3e0", 3, "M -46 -2 L -30 -2")]


def flammeches(flags=""):
    """Des langues de feu en rang, posées sur le bas du corps."""
    langue = "M 0 6 C -17 5 -19 -14 -11 -26 C -5 -36 -9 -46 -3 -60 C 1 -46 17 -36 17 -14 C 17 0 10 7 0 6 Z"
    feu = [*plein("#c9283a", langue, 4.4), fill("#f2803a", move(path(langue), 0, (0, 2), size=0.72)), fill("#ffd25a", move(path(langue), 0, (0, 1), size=0.42))]
    out = []
    for dx, y, s, a in ((104, 306, 0.62, -6), (86, 328, 0.8, -4), (62, 344, 0.72, 0), (38, 353, 0.62, 2), (13, 356, 0.42, 0)):
        for cote in (-1, 1):
            out += pose(feu, 200 + cote * dx, y, s, a * -cote, flags, cote > 0)
    return out


CERISIER = [*encre(9, "M 322 226 C 312 196 288 178 256 170 C 226 164 196 172 168 160", color="#5e3326"), *encre(5, "M 288 184 C 284 172 276 164 268 160", "M 226 166 C 214 156 206 150 200 142", "M 168 160 C 152 156 136 160 122 170", color="#5e3326"), line("#a8694e", 2.4, "M 316 214 C 306 194 286 182 256 174 C 230 169 206 174 184 168"),
            *[l for x, y, r, a in ((258, 164, 0.72, 0), (298, 188, 0.7, 20), (200, 146, 0.78, 40), (228, 176, 0.56, 10), (160, 160, 0.74, 30), (120, 172, 0.66, 0)) for l in pose(FLEUR(r, a), x, y)], *[l for x, y in ((276, 158), (180, 172), (140, 162), (318, 210)) for l in plein("#e0567f", oval(x, y, 4.6, 6, 30), 2.4)],
            *[l for x, y, a in ((112, 312, 20), (92, 296, -40), (290, 318, 50), (134, 334, 80), (268, 338, -20)) for l in pose(plein("#ffc9da", "M 0 -10 C 8 -6 8 6 0 10 C -7 5 -7 -5 0 -10 Z", 2.4), x, y, 0.95, a)]]

DOS_DRAGON = [(200 + 74 * math.sin(k * 8.4 + 0.5) * (1 - 0.25 * k), 346 - 166 * k) for k in (i / 24 for i in range(25))]
CIEL = [(96, 184), (120, 166), (148, 172), (176, 150), (204, 164), (236, 148), (262, 172), (292, 168), (314, 200), (76, 228), (92, 304), (116, 326), (146, 344), (300, 306), (276, 330), (246, 350), (324, 232)]

TATOUAGES = [
    ("Ancre marine", partout(ANCRE, (118, 314, 0.47, -12), (292, 172, 0.42, 12), dos=(200, 236, 1.7))),
    ("Cœur Zog", partout(COEUR, (200, 164, 0.72))),
    ("Étoile nautique", partout(nautique(), (200, 162, 0.72), (108, 318, 0.36, -10), (292, 318, 0.36, 10))),
    ("Hirondelles", [*pose(HIRONDELLE, 236, 160, 0.68, -8), *pose(HIRONDELLE, 158, 164, 0.68, 8, "", True), *pose(HIRONDELLE, 246, 222, 1.05, 0, "q"), *pose(HIRONDELLE, 146, 272, 1.15, 0, "q", True)]),
    ("Griffes", [l for x, f in ((0, ""), (-52, "q")) for i, (a, b) in enumerate(((236, 146), (264, 140), (290, 152))) for l in ([[f + "o", VOILE, 0.3, 4, path(d)] for d in (f"M {a+x} {b} C {a+x+18} {b+60} {a+x+11} {b+120} {a+x-10} {326-i*4} C {a+x-7} {b+120} {a+x-5} {b+60} {a+x} {b} Z",)] + [fill(ENCRE, d, f) for d in (f"M {a+x} {b} C {a+x+18} {b+60} {a+x+11} {b+120} {a+x-10} {326-i*4} C {a+x-7} {b+120} {a+x-5} {b+60} {a+x} {b} Z",)] + [line("#c9283a", 2.6, f"M {a+x+3} {b+22} C {a+x+8} {b+70} {a+x+5} {b+116} {a+x-3} {b+146}", f)])]),
    ("Code-barres", partout([fill(CREAM, box(-56, -30, 112, 60, 7), "", 0.92), *[line(ENCRE, w, f"M {x} -22 L {x} {12 if x not in (-46, 0, 46) else 20}") for x, w in ((-46, 3), (-40, 5), (-31, 2.4), (-25, 4), (-18, 2.4), (-11, 6), (-4, 2.4), (0, 2.4), (7, 4), (14, 2.4), (20, 6.4), (28, 2.4), (34, 4), (41, 2.4), (46, 3))], *[line(ENCRE, 2, d) for x in (-34, -23, -12, 12, 23, 34) for d in (box(x - 3, 16, 6, 8, 2) if x in (-34, 12, 23) else path(f"M {x-3} 16 L {x+3} 16 L {x-1} 24"),)]], (200, 164, 0.8), dos=(200, 230, 1.6))),
    ("Rose rouge", partout(ROSE_ENCRE, (112, 314, 0.5, -10), (292, 172, 0.42, 16))),
    ("Toile d'araignée", [*toile(262, 246, range(-172, 73, 24), 96, (57, 70, 84), 40), *encre(2.2, "M 118 292 L 118 304"), *pose(ARAIGNEE, 118, 314), *toile(200, 240, range(0, 361, 30), 118, (24, 48, 74, 100), 0, "q"), *pose(ARAIGNEE, 226, 272, 1.7, 24, "q")]),
    ("Tribal", [*tribal(), *tribal("mq")]),
    ("Flammes hot rod", [*flammeches(), *flammeches("q")]),
    ("As de pique", [*pose(pique("pique", ENCRE), 200, 162, 0.78), *pose(pique("coeur", RED), 108, 316, 0.46, -12), *pose(pique("carreau", RED), 292, 316, 0.48, 12), *pose(pique("trefle", ENCRE), 114, 176, 0.42, -20), *pose(pique("trefle", ENCRE), 286, 176, 0.42, 20), *pose(pique("pique", ENCRE), 200, 236, 2, flags="q"), *pose(pique("coeur", RED), 200, 232, 0.6, flags="q")]),
    ("Fil barbelé", [*barbele(182), *barbele(196, "q"), *barbele(252, "q", 0, 124), *barbele(296, "q", -12, 104)]),
    ("Pattes de chat", [*[l for x, y, a in ((108, 312, 24), (100, 182, 40), (146, 160, 62), (194, 172, 80), (240, 152, 66), (288, 178, 100)) for l in pose(PAS, x, y, 0.46, a)], *[l for x, y, a in ((130, 326, 20), (186, 296, 10), (150, 252, 20), (212, 222, 12), (184, 178, 20), (246, 152, 30)) for l in pose(PAS, x, y, 0.8, a, "q")]]),
    ("Grue en papier", partout(grue(), (200, 166, 0.74), dos=(196, 240, 1.7))),
    ("Montagnes", partout(montagnes(), (200, 162, 0.74), dos=(200, 236, 1.8))),
    ("Boussole", partout(boussole(), (200, 162, 0.68), dos=(200, 236, 1.7))),
    ("Crâne aux roses", partout(CRANE, (200, 163, 0.72), dos=(200, 236, 1.65))),
    ("Serpent", serpent()),
    ("Grande vague", [*vague(), *pose(FUJI, 200, 164, 0.82), *vague("q"), *pose(FUJI, 200, 224, 1.7, 0, "q")]),
    ("Glyphes", [*signes([(x, 182 - 24 * (1 - ((x - 200) / 112) ** 2), (x - 200) * 0.22, 0.92) for x in range(98, 303, 34)], "#3fe0d0"), *signes([(74, 226, -8, 0.7), (73, 260, 0, 0.7), (84, 292, 14, 0.7), (326, 226, 8, 0.7), (327, 260, 0, 0.7), (316, 292, -14, 0.7)], "#3fe0d0", 3.4),
                 *signes([(200 + math.cos(a) * 74, 240 + math.sin(a) * 74, math.degrees(a) + 90, 1.15) for a in (math.radians(i * 360 / 11) for i in range(11))], "#3fe0d0", 4.6, "lq"), *signes([(200, 240, 0, 2.6)], "#3fe0d0", 7, "lq")]),
    ("Soleil et lune", partout(SOLEIL_LUNE, (204, 163, 0.7), dos=(204, 236, 1.7))),
    ("Phalène", partout(phalene(), (200, 164, 0.8), dos=(200, 240, 1.6))),
    ("Cerisier", [*CERISIER, *[[l[0] + "q", *l[1:3], l[3], l[4]] for l in CERISIER], *[l for x, y, r, a in ((150, 232, 1.2, 10), (236, 262, 1.4, 40), (170, 310, 1, 0)) for l in pose(FLEUR(r, a), x, y, flags="q")]]),
    ("Carpe koï", [*pose(koi(), 112, 306, 0.5, -20), *pose(koi(), 214, 160, 0.68, 8), *pose(koi(), 172, 200, 1.35, 0, "q"), *pose(koi("#2a2834", "#f2b63c"), 228, 278, 1.35, 180, "q")]),
    ("Mandala", [*dentelle(138, 246, 52, 20, ("#2f7f8f", GOLD)), *pose(MANDALA, 200, 160, 0.6), *pose(MANDALA, 200, 238, 1.8, 0, "q")]),
    ("Cyborg", [*circuit(), *PUCE, *[l for f in ("",) for l in (fill("#0c2430", box(236, 146, 44, 32, 7, 8), f), line("#28e0f0", 2.6, box(240, 150, 36, 24, 5, 8), "lo" + f), *[line("#28e0f0", 3, d, "l" + f) for d in ("M 248 156 L 268 159", "M 247 163 L 260 165")], line("#0c2430", 7, "M 304 298 L 288 322 L 262 336", f), line("#28e0f0", 3, "M 304 298 L 288 322 L 262 336", "l" + f), *[l for x, y in ((304, 298), (262, 336)) for l in (fill("#0c2430", oval(x, y, 7.5), f), fill("#28e0f0", oval(x, y, 5), "l" + f), fill("#eaffff", oval(x, y, 2.2), "l" + f))])]]),
    ("Loup polaire", partout(loup(), (200, 166, 0.76), dos=(200, 246, 1.55))),
    ("Carte du ciel", [*ciel(CIEL, [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8), (8, 16), (0, 9), (10, 11), (11, 12), (13, 14), (14, 15)]), *ciel([(200 + (x - 200) * 0.95, 156 + (y - 150) * 0.95) for x, y in CIEL] + [(150, 240), (196, 214), (240, 250), (214, 290), (166, 284)], [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8), (17, 18), (18, 19), (19, 20), (20, 21), (21, 17), (4, 18), (10, 11), (11, 12), (13, 14), (14, 15)], "q", 1.35)]),
    # Il ondule d'un bout à l'autre, une lumière lui court sur l'échine, et il crache son feu.
    ("Dragon d'Orient", [*onde(*[one for p, large, k, f in (([(150, 350), (124, 340), (102, 322), *tournant(138, 246, 60, 134, 284, 12), (172, 178), (196, 172), (218, 160), (240, 156)], 9, 0.72, ""), (DOS_DRAGON, 17, 1.15, "q")) for one in (*dragon(p, large, tete=k, flags=f), lueur(souple(p), "#7dffc4", large * 1.0, 3.0, 0.35, "l" + f, "#f0fff6"), lueur(souple(p), "#ffe08a", large * 0.7, 3.0, 0.2, "l" + f, retard=0.5))], x=4, y=5, kx=0.06, ky=0.06, vite=3, ancre=(200, 250), loin=0),
        *[pluie(box(x, y - 20, 60, 40, 2), FEU, 14, 0.75, ((x, y), (x + 20 * k, y + b * 0.3), (x + 44 * k, y + b)), (2 * k, 8 * k, 0.45, 1), "l" + f, ecart=(1, 12 * k, 0.5), pointe=1.5, elan=0.85, voix=(0.25, 0.3), souffle=(0.35, 5), vague=3) for x, y, b, k, f in ((270, 158, -12, 0.95, ""),)]]),
    # Ses plumes s'ouvrent et frissonnent, des flammes leur courent dessus.
    ("Phénix ardent", [brasier(138, 226, 40, 62, 13, 12, 0.95, "ml", vague=4), *onde(*vit((138, 246), *phenix(), gonfle=0.05, vite=2.6), x=3, y=4, kx=0.07, ky=0.07, vite=4, ancre=(138, 246), loin=90), brasier(200, 156, 13, 40, 9, 10, 0.8, vague=3), *vit((200, 200), *pose(PHENIX_TETE, 200, 178, 0.92), gonfle=0.04, tourne=3, vite=2.6),
        *onde(*plumes(172, 268, 8, (-214, -198, -182, -166, -150, -134), (74, 92, 104, 108, 98, 80), 13, ("#c9283a", "#f2703a", "#ffd25a"), flags="mq"), *[l for a, q in ((122, 70), (106, 82), (90, 88)) for l in plumes(200, 270, 8, (a,), (q,), 10, ("#c9283a", "#f2703a", "#ffd25a"), flags="q" + "m" * (a != 90))], x=6, y=7, kx=0.05, ky=0.05, vite=3.4, ancre=(200, 262), loin=100), brasier(200, 196, 22, 62, 15, 13, 0.85, "ql"), *vit((200, 260), *pose(PHENIX_TETE, 200, 232, 1.5, 0, "q"), gonfle=0.04, tourne=3, vite=2.6),
        *[pluie(box(70, 140, 260, 220, 2), [("#ffd23f", 1, 1, 1), ("#ff9420", 1, 1, 1), ("#fff2b0", 1, 1, 1)], 12, 2.0, ((200, 330), (200, 250), (200, 160)), (0.6, 4, 0.3, 0.5), "l" + f, ecart=(112, 104, 0.3), pointe=0.6, vague=10, une=True) for f in ("", "q")]]),
    # L'iris palpite, ses rayons respirent, l'or s'écoule jusqu'aux joues.
    ("Troisième œil", [one for f in ("", "q") for one in (*sceau(f),
        *vit((200, 164), fill("#ffb8f6", oval(200, 164, 11), "l" + f, 0.9), fill("#b45cff", oval(200, 164, 7), "l" + f), fill("#1b0b30", oval(200, 164, 3.2, 9), f), fill(WHITE, oval(195, 158, 3), "l" + f), gonfle=0.22, vite=3),
        *vit((200, 164), *[fill("#ffe08a", trace([(200 + math.cos(a + e) * r, 164 + math.sin(a + e) * r * 0.74) for e, r in ((-0.07, 37), (0, 62), (0.07, 37))]), "l" + f) for a in (math.radians(-90 + i * 20) for i in range(-4, 5))], gonfle=0.12, vite=3),
        *[lueur(d, c, 9, v, 0.4, "l" + e + f, "#fffef0", r) for d, c, v, r, e in (("M 166 164 C 180 142 220 142 234 164 C 220 186 180 186 166 164", "#ff9af0", 2.0, 0, ""), ("M 160 170 C 134 166 104 172 84 200 C 68 224 68 262 82 290 C 96 322 120 344 152 352", "#ffe9a0", 3.0, 0, "m"), ("M 200 192 L 200 222", "#ffe9a0", 3.0, 0.1, ""))],
        *[one for x, y, r, k in ((74, 246, 10, 1), (122, 338, 10, 2), (120, 172, 10, 0), (200, 236, 9, 1)) for one in vit((x, y), fill("#fffbe0", star(x, y, r, 0.34, points=4), "l" + "m" * (x != 200) + f), gonfle=0.5, vite=3, phase=-k * 1.2)],
        poussiere(200, 250, 118, 100, 9, 10, 2.4, "l" + f, ("#ffe08a", "#fffbe0", "#ff9af0"), 10))]),
]


# --- Maquillage : autour des yeux, sur les joues et le front -----------------------------------------
# v, ce qui entoure un œil : le Cyclope le porte une seule fois, au milieu.


def paupiere(e, a=-6, b=-198, aile=0.0, dedans_=38, bas=0.0):
    """Un fard au-dessus de l'œil gauche, épais de `e`, qui s'étire vers la tempe."""
    haut = []
    for i in range(13):
        t = i / 12
        q = 43 + (e + 3) * math.sin(math.pi * t * 0.95) ** 0.7 * (0.62 + 0.55 * t) + aile * max(0, 1 - abs(t - 0.86) / 0.16)
        g = math.radians(a + (b - a) * t)
        haut.append((138 + math.cos(g) * q, 246 + math.sin(g) * q))
    creux = tournant(138, 246, dedans_, b, a, 7)
    d = souple(haut) + trace([haut[-1], *creux, haut[0]], False)[2:]
    return d


def fard(*tons, aile=0.0, flags="mv", alpha=0.62):
    """Un dégradé de la peau vers l'œil : (épaisseur, couleur), du plus large au plus fin."""
    return [fill(color, paupiere(e, aile=aile * e / tons[0][0]), flags, alpha if i == 0 else 0.86) for i, (e, color) in enumerate(tons)]


def cils(angles, long=13, width=4.4, color=ENCRE, flags="mv", courbe=9):
    """Des cils, qui se courbent vers la tempe."""
    out = []
    for g in angles:
        a, b = math.radians(g), math.radians(g - courbe)
        m = math.radians(g - courbe * 0.2)
        out.append(line(color, width, "M {} {} Q {} {} {} {}".format(*[v for k, t in ((44, a), (46 + long * 0.6, m), (46 + long, b)) for v in (138 + math.cos(t) * k, 246 + math.sin(t) * k)]), flags))
    return out


LINER = "M 184 240 C 176 190 116 182 96 214 C 88 210 80 204 68 202 C 72 216 80 230 90 238 L 100 246 L 184 246 Z"
BASE = souple([(200, 158), (252, 164), (296, 192), (316, 240), (308, 296), (272, 336), (200, 354), (128, 336), (92, 296), (84, 240), (104, 192), (148, 164)], True)


def fond(color, clair, alpha=0.96):
    """Le visage entier sous une couleur, un peu plus claire au front et aux joues."""
    return [fill(color, move(BASE, 0, (200, 256), size=1.035), "", alpha * 0.5), fill(color, BASE, "", alpha), fill(clair, oval(200, 178, 60, 13), "", 0.7)]


def gemmes(*places, flags="mv"):
    """Des pierres taillées : (x, y, rayon, couleur, sombre)."""
    out = []
    for x, y, r, color, sombre in places:
        p = tournant(x, y, r, 0, 315, 8)
        out += [fill("#2a1a3a", oval(x, y + 1, r + 1.6), flags, 0.45), fill(sombre, trace(p), flags), fill(color, trace([*p[3:7], (x, y)]), flags), fill(WHITE, trace([(x, y), p[4], p[5]]), flags, 0.75), fill(color, oval(x, y, r * 0.5), flags), fill(WHITE, oval(x - r * 0.25, y - r * 0.3, r * 0.24), "l" + flags)]
    return out


def autour(motif, angles, r, size=1, turn=90, flags="mv", grossit=0.0):
    """Le même motif en ronde autour de l'œil, la pointe vers l'extérieur."""
    out = []
    for i, a in enumerate(angles):
        x, y = 138 + math.cos(math.radians(a)) * r, 246 + math.sin(math.radians(a)) * r
        out += pose(motif, x, y, size * (1 + grossit * i / max(1, len(angles) - 1)), a + turn, flags)
    return out


def coup(color, x0, y0, x1, y1, w, flags="m", alpha=1):
    """Un coup de pinceau, un peu sec au bout."""
    q = math.hypot(x1 - x0, y1 - y0)
    d = f"M 0 {-w*0.42} C {q*0.3} {-w*0.62} {q*0.7} {-w*0.5} {q} {-w*0.36} L {q-5} {-w*0.1} L {q+3} {w*0.1} L {q-4} {w*0.4} C {q*0.6} {w*0.52} {q*0.3} {w*0.6} 0 {w*0.44} C {-w*0.3} {w*0.2} {-w*0.3} {-w*0.2} 0 {-w*0.42} Z"
    return pose([fill(color, d, "", alpha)], x0, y0, 1, math.degrees(math.atan2(y1 - y0, x1 - x0)), flags)


PETIT = lambda color, r=1: [fill(color, heart(0, 0, 9 * r)), fill(WHITE, oval(-3.4 * r, -3.4 * r, 2 * r, 1.4 * r, -30), "", 0.8)]
RAYURE = lambda color, x, y, turn, long=40, w=9, flags="m": pose([fill(color, f"M 0 {-w/2} C {long*0.35} {-w*0.75} {long*0.7} {-w*0.4} {long} 0 C {long*0.7} {w*0.35} {long*0.35} {w*0.7} 0 {w/2} C {-w*0.3} {w*0.2} {-w*0.3} {-w*0.2} 0 {-w/2} Z")], x, y, 1, turn, flags)
NEZ = lambda color, clair: [fill(color, "M 184 276 C 190 270 210 270 216 276 C 214 286 206 291 200 292 C 194 291 186 286 184 276 Z"), fill(clair, oval(193, 277, 4.4, 2.2, -10), "", 0.8)]
MUSEAU = "M 200 278 C 178 276 150 292 148 316 C 148 342 176 352 200 352 C 224 352 252 342 252 316 C 250 292 222 276 200 278 Z"


def aile_peinte(bord_, corps, clair, tache):
    """Une aile de papillon autour de l'œil gauche."""
    haut = "M 190 236 C 186 196 156 158 108 162 C 84 166 68 190 66 220 C 66 238 74 250 92 256 L 184 256 Z"
    bas_ = "M 186 252 C 180 286 160 312 128 320 C 104 322 88 306 90 286 C 82 276 82 262 92 250 Z"
    return [fill(bord_, bas_, "mv"), fill(corps, move(path(bas_), 0, (138, 276), size=0.84), "mv"), fill(bord_, haut, "mv"), fill(corps, move(path(haut), 0, (130, 214), size=0.86), "mv"), fill(clair, paupiere(15), "mv", 0.9),
            *[line(bord_, 3.6, d, "mv") for d in ("M 120 206 L 106 170", "M 104 216 L 78 190", "M 96 236 L 70 226", "M 150 204 L 148 172", "M 112 282 L 100 308", "M 132 290 L 130 314", "M 152 286 L 160 300")],
            *[fill(tache, oval(x, y, q), "mv") for x, y, q in ((90, 180, 5), (74, 206, 4.4), (112, 168, 3.6), (100, 312, 3.6), (118, 315, 3.2))]]


def losanges():
    """Un demi-visage d'Arlequin, en losanges."""
    out, tons = [], ("#7a2f9a", "#f2b63c", "#1fa08a", "#e0394e")
    for i in range(-1, 6):
        for j in range(-1, 12):
            x, y = 84 + i * 29 + (14.5 if j % 2 else 0), 150 + j * 20
            p = [(x, y - 20), (x + 14.5, y), (x, y + 20), (x - 14.5, y)]
            if all(dedans(a, b, 9) and a < 201 for a, b in p):
                out += [fill(tons[(i * 2 + j) % 4], trace(p)), line("#fff3d6", 1.8, trace(p), "o")]
    return out


def ecailles():
    """Des écailles nacrées, des tempes aux joues et au front."""
    tons, out = ("#2fc4b8", "#5a9af0", "#9a7af0", "#46dca0"), []
    for j in range(16):
        for i in range(12):
            x, y = 70 + i * 17 + (8.5 if j % 2 else 0), 152 + j * 12.5
            loin = math.hypot(x - 138, y - 246)
            if x < 190 and loin > 45 and dedans(x, y, 12) and (x < 104 - (abs(y - 250) - 60) * -0.2 or y < 178 + (x - 150) * -0.25) and not (y > 300 and x > 128):
                d = f"M {x-8.5} {y-5} C {x-8.5} {y+6} {x-3} {y+9} {x} {y+10} C {x+3} {y+9} {x+8.5} {y+6} {x+8.5} {y-5} Z"
                out += [fill(tons[(i + j * 3) % 4], d, "m", 0.92), line("#e6fffb", 1.6, f"M {x-8.5} {y-3} C {x-8} {y+6} {x-3} {y+9} {x} {y+10} C {x+3} {y+9} {x+8} {y+6} {x+8.5} {y-3}", "m"), fill(WHITE, oval(x - 3, y - 0.5, 2, 3, 20), "lm", 0.6)]
    return out


def givre(x, y, r, turn=0, flags="m", color="#f2fbff"):
    """Un cristal de glace à six branches."""
    bras = ["M 0 0 L 0 -1", "M 0 -0.45 L -0.24 -0.68", "M 0 -0.45 L 0.24 -0.68", "M 0 -0.7 L -0.16 -0.88", "M 0 -0.7 L 0.16 -0.88"]
    return [l for w, c, a in ((5.4, "#3f8fd8", 0.7), (2.4, color, 1)) for i in range(6) for b in bras for l in ([flags + ("l" if c == color else ""), c, a, w, move(path(b), i * 60 + turn, (0, 0), (x, y), r)],)]


def fissure(*points, flags=""):
    """Une fêlure réparée à l'or."""
    d = trace(points, False)
    return [line("#7a4a08", 7.4, d, flags), line("#f2b63c", 4.8, d, flags), line("#fff2b0", 1.7, move(d, 0, (0, 0), (-0.8, -0.9)), "l" + flags)]


def rayon(r0, r1, w, color, clair):
    return [fill("#8a4a06", f"M {r0-2} {-w-1.6} L {r1+3} 0 L {r0-2} {w+1.6} Z"), fill(color, f"M {r0} {-w} L {r1} 0 L {r0} {w} Z"), fill(clair, f"M {r0} {-w} L {r1} 0 L {r0} 0 Z", "l")]


def soleil():
    out = []
    for i, a in enumerate(range(-206, 27, 16)):
        g = math.radians(a)
        x, y = pointe(138, 246, a, 86 if i % 2 == 0 else 72, 8)
        q = math.dist((138, 246), (x, y))
        if x > 194 or q < 56:
            continue
        out += pose(rayon(48, q, 6.6 if i % 2 == 0 else 5, "#ffc22e" if i % 2 == 0 else "#ff8a2e", "#ffe88a"), 138, 246, 1, a, "mv")
    return out


GALAXIE = souple([(200, 190), (166, 160), (118, 162), (80, 190), (68, 236), (80, 280), (112, 304), (150, 300), (182, 282), (200, 266), (218, 282), (250, 300), (288, 304), (320, 280), (332, 236), (320, 190), (282, 162), (234, 160)], True)

MAQUILLAGES = [
    ("Fard rose", [*fard((21, "#ff8fc0"), (14, "#f0569c"), (7, "#c42a74")), *cils((-150, -168, -186)), fill("#ffe0f0", oval(124, 191, 11, 3.4, -14), "mvl", 0.8)]),
    ("Fard bleu", [*fard((24, "#8fd0ff"), (15, "#3f8ff0"), (7, "#2450b8"), aile=6), *cils((-140, -158, -176, -194)), fill("#eaf8ff", oval(122, 189, 12, 3.6, -14), "mvl", 0.85)]),
    ("Trait de chat", [fill(VOILE, move(path(LINER), 0, (138, 230), size=1.05), "mv", 0.3), fill(ENCRE, LINER, "mv"), *cils((-60, -84, -108), 10, 4)]),
    ("Blush pêche", [*[fill(c, oval(108, 306, rx, ry, 24), "m", a) for c, a, rx, ry in (("#ff9aa8", 0.4, 29, 19), ("#ff8aa0", 0.55, 22, 14), ("#ff7a98", 0.7, 14, 8.5))], fill("#ff8aa0", oval(200, 272, 13, 7), "", 0.65), fill("#fff0e4", oval(98, 295, 8, 3.2, -30), "m", 0.85), fill("#fff0e4", oval(200, 267, 5, 2.2), "", 0.8), *fard((13, "#ffd0c0"), (6, "#f08a90"))]),
    ("Supporter", [l for i, c in enumerate(("#2456c8", "#ffffff", "#e0283a")) for l in coup(c, 82 + i * 7, 296 + i * 14, 132 + i * 5, 306 + i * 13, 13)]),
    ("Points fluo", [*[l for i, a in enumerate((168, 150, 132, 114, 96)) for r, q, c in ((57, 4.6 - abs(i - 2) * 0.5, "#eaff3a"), (69, 3.4 - abs(i - 2) * 0.4, "#3affc8")) if dedans(138 + math.cos(math.radians(a)) * r, 246 + math.sin(math.radians(a)) * r, 6) for x, y in ((138 + math.cos(math.radians(a)) * r, 246 + math.sin(math.radians(a)) * r),) for l in (fill(ENCRE, oval(x, y, q + 1.8), "mv", 0.5), fill(c, oval(x, y, q), "mvl"))], *[l for y, q in ((150, 3), (162, 4), (176, 5)) for l in (fill(ENCRE, oval(200, y, q + 1.8), "", 0.5), fill("#ff4fc0", oval(200, y, q), "l"))]]),

    ("Smoky charbon", [fill("#3a3444", oval(136, 247, 61, 59, -8), "mv", 0.35), fill("#2a2532", oval(138, 247, 57, 54, -8), "mv", 0.6), *fard((23, "#4a4456"), (15, "#2a2532"), (7, "#121016"), aile=6), *cils((-120, -138, -156, -174, -192), 14), fill("#d8d4e8", oval(122, 193, 10, 2.8, -16), "mvl", 0.7)]),
    ("Coucher de soleil", [*fard((29, "#8a4fd0"), (22, "#f0509a"), (15, "#ff8a3a"), (8, "#ffd84a"), aile=7), *cils((-146, -164, -182)), *[fill("#fff2c0", star(x, y, r, 0.36, points=4), "mvl") for x, y, r in ((94, 186, 6), (112, 176, 4))]]),
    ("Mascara qui coule", [*fard((15, "#4a4456"), (8, "#121016")), *cils((-126, -146, -166, -186), 13), *[l for x, y0, y1, w in ((112, 280, 326, 6), (128, 288, 344, 7), (146, 290, 318, 5), (160, 284, 304, 4.4)) for l in (fill("#1f1a28", f"M {x-w*0.7} {y0} C {x-w*0.4} {y0+14} {x-w*0.3} {y1-14} {x-w*0.6} {y1-5} C {x-w*0.6} {y1+3} {x+w*0.6} {y1+3} {x+w*0.6} {y1-5} C {x+w*0.3} {y1-14} {x+w*0.4} {y0+14} {x+w*0.7} {y0} Z", "mv", 0.92), fill("#8a84a0", oval(x - 0.8, y1 - 6, 1, 2.6), "mv", 0.8))]]),
    ("Cœurs peints", [*fard((13, "#ff9ac4"), (6, "#e0407c")), *[l for x, y, r, a, c in ((78, 262, 1.0, -14, "#ff5a8a"), (90, 288, 1.25, -8, "#e0284a"), (112, 308, 1.0, 10, "#ff5a8a"), (132, 316, 0.7, 16, "#ffa0c0"), (76, 238, 0.7, -16, "#ffa0c0")) for l in pose(PETIT(c, r), x, y, 1, a, "m")]]),
    ("Clown", [*[fill(WHITE, oval(138, 246, 60, 68), "mv", 0.96)], *[l for y0, y1 in ((172, 200), (320, 296)) for l in (fill("#2f7ae0", f"M 138 {y1 + (y0-y1)*1.5} C 143 {y0} 148 {y1} 152 {y1 - (y0-y1)*0.4} L 124 {y1 - (y0-y1)*0.4} C 128 {y1} 133 {y0} 138 {y1 + (y0-y1)*1.5} Z", "mv"),)], fill(WHITE, "M 200 294 C 164 284 140 300 144 322 C 150 346 180 352 200 352 C 220 352 250 346 256 322 C 260 300 236 284 200 294 Z"),
                *[fill("#ff6a7a", oval(96, 304, 15, 13), "m", 0.8)], fill("#a81428", oval(200, 275, 18)), fill("#f0283e", oval(199, 273, 16)), fill("#ffc4c4", oval(193, 266, 5.4, 3.6, -30), "l")]),
    ("Mime", [*fond("#f6f4f0", "#ffffff"), *[fill(ENCRE, f"M 138 {a} C 142 {(a*2+b)/3} 144 {b} 146 {b+4} L 130 {b+4} C 132 {b} 134 {(a*2+b)/3} 138 {a} Z", "mv") for a, b in ((158, 200), (330, 292))], fill("#d8283a", heart(108, 310, 11)), fill("#ffb0b4", oval(103, 306, 2.6, 1.8, -30))]),
    ("Panda", [*fond("#fbfaf6", "#ffffff"), fill("#1d1a22", "M 172 206 C 190 226 190 262 172 282 C 150 304 108 314 92 298 C 78 280 90 222 118 200 C 138 186 160 192 172 206 Z", "mv"), fill("#3a3544", "M 98 288 C 90 268 100 232 118 214 C 104 238 98 262 104 290 Z", "mv"), *NEZ("#1d1a22", "#8a8498"), *[fill("#ffb0c0", oval(112, 318, 13, 8, 24), "m", 0.8)]]),
    ("Chaton peint", [fill("#fff6ee", MUSEAU, "", 0.94), *NEZ("#ff7a9c", "#ffe0ea"), line(ENCRE, 3.4, "M 200 291 L 200 304"), *[l for y, t, q in ((292, 188, 54), (306, 180, 56), (320, 171, 52)) for l in RAYURE(ENCRE, 142, y, t, q, 5.4)], *[fill(ENCRE, oval(x, y, 2.4), "m") for x, y in ((170, 304), (162, 316), (176, 320))], *[l for x, t, q in ((200, -90, 34),) for l in RAYURE(ENCRE, x, 186, t, q, 11, "")], *RAYURE(ENCRE, 178, 184, -104, 28, 9), *fard((9, "#ffb8cc"), (4, ENCRE))]),
    ("Vampire de minuit", [fill("#5c0a24", oval(137, 248, 60, 57), "mv", 0.5), *fard((25, "#8a1034"), (16, "#4a0a28"), (8, "#160810"), aile=9), *cils((-150, -168, -186), 14), fill("#c8102c", "M 178 318 C 179 330 180 342 179 349 C 177 355 171 355 170 349 C 171 340 171 328 169 314 Z"), fill("#c8102c", "M 231 312 C 230 322 231 330 230 336 C 228 341 223 341 222 336 C 223 330 222 324 222 318 Z"), fill("#ff9aa4", oval(173, 347, 1.2, 2.8)), fill("#1b1822", "M 200 176 C 194 168 184 164 172 168 C 178 172 178 178 176 182 C 182 180 188 182 190 188 C 194 186 197 188 200 194 C 203 188 206 186 210 188 C 212 182 218 180 224 182 C 222 178 222 172 228 168 C 216 164 206 168 200 176 Z"), *[fill("#ff3a4c", oval(x, 178, 1.6), "l") for x in (196.6, 203.4)]]),

    ("Tigre", [fill("#ff9a2e", move(BASE, 0, (200, 256), size=1.03), "", 0.94), fill("#fff3dc", MUSEAU), fill("#fff3dc", paupiere(17), "mv"), fill("#fff3dc", oval(104, 306, 16, 13, 30), "m"), *NEZ("#e8607c", "#ffd4dc"), line(ENCRE, 3.4, "M 200 291 L 200 304"),
               *[l for x, y, t, q, w in ((84, 226, 14, 24, 10), (82, 262, -8, 24, 10), (90, 292, -24, 32, 9), (106, 322, -34, 26, 8), (108, 186, 30, 32, 10), (152, 164, 62, 26, 9)) for l in RAYURE(ENCRE, x, y, t, q, w)], *RAYURE(ENCRE, 200, 160, 90, 36, 12, ""), *RAYURE(ENCRE, 178, 168, 68, 30, 9), *[fill(ENCRE, oval(x, y, 2.4), "m") for x, y in ((170, 306), (162, 318), (177, 321))]]),
    ("Renard", [fill("#e8622a", move(BASE, 0, (200, 256), size=1.03), "", 0.95), fill("#c4481a", "M 200 158 C 188 178 184 214 190 258 L 200 276 L 210 258 C 216 214 212 178 200 158 Z", "", 0.75), fill("#fff6ea", "M 200 292 C 184 270 160 294 128 288 C 106 284 94 272 88 258 C 86 296 112 330 150 344 C 176 353 224 353 250 344 C 288 330 314 296 312 258 C 306 272 294 284 272 288 C 240 294 216 270 200 292 Z"), fill("#fff6ea", paupiere(13, -30, -170), "mv"), fill(ENCRE, "M 176 214 C 160 194 112 190 96 216 C 92 222 90 230 84 238 C 92 240 96 246 100 250 L 176 246 Z", "mv"), *NEZ(ENCRE, "#a8a0b8"),
                *[line("#c4481a", 3.4, d, "m") for d in ("M 108 306 L 122 312", "M 118 322 L 132 325")]]),
    ("Papillon peint", [*aile_peinte("#1d1a30", "#3f7ff0", "#9fe4ff", WHITE), fill("#1d1a30", "M 200 206 C 206 214 206 262 200 282 C 194 262 194 214 200 206 Z"), *[line("#1d1a30", 3.4, d, "m") for d in ("M 199 208 C 196 190 188 180 178 176",)], fill("#1d1a30", oval(177, 176, 3.6), "m")]),
    ("Arlequin", [*losanges(), *fard((8, "#fff3d6"), (4, ENCRE), flags="v"), fill(ENCRE, "M 262 178 C 266 188 268 196 270 202 L 254 202 C 256 196 258 188 262 178 Z"), fill(ENCRE, "M 262 322 C 266 310 268 300 270 290 L 254 290 C 256 300 258 310 262 322 Z"), *pose(gemmes((0, 0, 7, "#ff6a80", "#b01c38"), flags=""), 288, 312)]),
    ("Cléopâtre", [*fard((27, "#f2b63c"), (19, "#17a2a8"), (10, "#0d5f7a")), fill(ENCRE, oval(138, 246, 51.5), "mv"), fill(ENCRE, "M 100 214 C 90 216 76 212 66 207 C 68 220 78 232 92 240 Z", "mv"), fill(ENCRE, "M 116 286 C 114 300 106 314 90 318 C 102 324 116 316 124 290 Z", "mv"), *[l for x, y, r in ((200, 176, 9), (180, 170, 5), (220, 170, 5)) for l in gemmes((x, y, r, "#3fe0d8", "#0d7f8a"), flags="")], fill(GOLD, "M 184 160 C 194 150 206 150 216 160 C 206 156 194 156 184 160 Z")]),
    ("Strass", [*fard((12, "#e8d4ff"), (6, "#a07ae0")), *gemmes((76, 226, 5, "#f7c4ff", "#b05ad0"), (82, 206, 6, "#c4e4ff", "#5a8ad8"), (96, 190, 7.4, "#f7c4ff", "#b05ad0"), (116, 180, 6, "#c4e4ff", "#5a8ad8"), (136, 177, 4.6, "#f7c4ff", "#b05ad0"), (80, 276, 4.4, "#c4e4ff", "#5a8ad8"), (92, 294, 6, "#f7c4ff", "#b05ad0"), (108, 306, 4.6, "#c4e4ff", "#5a8ad8")), *gemmes((200, 172, 9, "#ffe4a0", "#d8902a"), (200, 154, 5, "#f7c4ff", "#b05ad0"), flags="")]),
    ("Arc-en-ciel peint", [*[line(c, 7.6, f"M {80 + i*2.2} {252 + i*3} C {84 + i*3} {170 + i*7} {140} {150 + i*7} 200 {150 + i*7} C 260 {150 + i*7} {316 - i*3} {170 + i*7} {320 - i*2.2} {252 + i*3}") for i, c in enumerate(("#e8344a", "#ff8a2e", "#ffd83a", "#3fbf6a", "#3f8ff0", "#8a5ae0"))], *[fill(WHITE, oval(x, y, r), "m", 0.96) for x, y, r in ((82, 272, 12), (98, 284, 13), (114, 298, 11), (96, 298, 11))], *[fill("#fff6c0", star(x, y, r, 0.36, points=4), "lm") for x, y, r in ((134, 330, 6), (118, 322, 4))]]),
    ("Éclair glam", [fill("#1b2a5e", "M 300 134 L 226 212 L 258 222 L 208 296 L 246 288 L 232 346 L 322 246 L 288 240 L 322 186 L 288 190 Z"), fill("#e8283e", "M 292 146 L 236 208 L 268 217 L 224 285 L 256 279 L 243 328 L 310 251 L 276 245 L 311 193 L 278 197 Z"), fill("#ff8a7a", "M 292 146 L 236 208 L 246 211 L 288 162 Z"), fill("#4fa8f0", "M 278 197 L 311 193 L 276 245 L 268 243 L 296 202 Z"), *fard((11, "#4fa8f0"), (5, "#1b2a5e"), flags="v"), fill("#f2b63c", oval(200, 166, 10)), fill("#fff2b0", oval(197, 162, 3.6, 2.4, -30), "l")]),

    ("Kabuki", [*fond("#fbf8f2", "#ffffff"), *[fill("#d01c34", d, "mv") for d in ("M 178 216 C 164 184 118 172 84 196 C 96 194 104 198 108 204 C 98 212 90 226 88 240 L 104 246 C 108 216 150 196 178 216 Z", "M 92 262 C 90 290 112 312 142 312 C 126 304 116 296 114 284 Z")], *[fill("#d01c34", d, "m") for d in ("M 196 170 C 186 178 180 190 182 206 C 188 200 194 192 196 170 Z", "M 152 330 C 138 332 126 328 118 320 C 122 334 136 344 156 342 Z")], fill("#d01c34", "M 200 150 C 206 154 208 160 200 168 C 192 160 194 154 200 150 Z"), *fard((6, ENCRE), (3, ENCRE)), fill(ENCRE, "M 116 176 C 126 162 150 160 164 172 C 148 170 130 172 116 176 Z", "mv")]),
    ("Calavera", [*fond("#fbf6ea", "#ffffff"), *autour([fill("#c42a74", "M -10 6 C -12 -8 -5 -15 0 -16 C 5 -15 12 -8 10 6 Z"), fill("#ff8ac0", "M -5 4 C -6 -5 -3 -10 0 -11 C 3 -10 6 -5 5 4 Z")], range(0, 360, 30), 50, 0.98), fill(ENCRE, oval(138, 246, 49), "mv"), fill(ENCRE, "M 200 262 C 208 272 212 282 206 286 C 203 287 201 283 200 281 C 199 283 197 287 194 286 C 188 282 192 272 200 262 Z"),
                  line(ENCRE, 3.4, "M 156 313 C 140 306 124 304 110 310", "m"), *[line(ENCRE, 3, f"M {x} {y-6} L {x-1} {y+6}", "m") for x, y in ((146, 309), (134, 306), (122, 306))], *pose(FLEUR(0.72, 0), 200, 178), *[l for s in (1, -1) for l in pose([fill("#1fa08a", "M 0 0 C 10 -12 24 -12 32 -4 C 24 4 10 8 0 0 Z")], 200 + s * 20, 178, 1, 0, "", s < 0)], *[fill(c, oval(x, y, r), "m") for x, y, r, c in ((170, 344, 3, "#c42a74"), (184, 347, 3, "#1fa08a"), (116, 326, 3.4, "#f2b63c"), (150, 172, 3, "#c42a74"))], fill("#f2b63c", heart(200, 345, 5.4))]),
    ("Écailles de sirène", [*ecailles(), *fard((14, "#9af0e4"), (7, "#2a8ad0")), *cils((-150, -168, -186)), *gemmes((200, 172, 7.4, "#ffffff", "#b8c8f0"), flags="")]),
    ("Cygne noir", [*plumes(138, 246, 44, (-206, -190, -174, -158, -142, -126, -110, -94, -78), (26, 32, 38, 44, 46, 44, 38, 30, 22), 8.4, ("#17141f", "#3a3550", "#6a6490"), flags="mv"), *fard((9, "#d8d4f0"), (5, "#17141f")), *cils((-140, -158, -176), 11, 3.6, "#d8d4f0"), *gemmes((200, 178, 7, "#e8e4ff", "#6a5ab0"), (200, 162, 4.4, "#e8e4ff", "#6a5ab0"), (200, 193, 4.4, "#e8e4ff", "#6a5ab0"), flags="")]),
    ("Reine des glaces", [*fard((27, "#dff4ff"), (18, "#8fd0ff"), (9, "#3f8fd8"), aile=8), *cils((-138, -156, -174, -192), 14, 4, "#f2fbff"), *givre(200, 164, 25, flags=""), *givre(104, 310, 17, 12), *givre(132, 332, 9, 30), *givre(84, 280, 8, 0), *[fill("#f2fbff", oval(x, y, r), "ml") for x, y, r in ((156, 168, 2.8), (172, 184, 2.4), (76, 250, 2.6), (122, 316, 2), (146, 344, 2.2))]]),
    ("Jardin secret", [*fard((12, "#c8f0a8"), (6, "#4f9a4a")), *[line("#3f7a3a", 3.6, d) for d in ("M 78 292 C 68 250 74 206 108 180 C 128 166 150 162 176 168", "M 298 298 C 310 304 306 320 288 330")], *[l for x, y, a in ((72, 256, 200), (86, 206, 230), (120, 172, 20), (162, 164, 10), (80, 290, 150), (302, 318, 40), (282, 334, 160)) for l in pose([fill("#4f9a4a", "M 0 0 C 6 -10 18 -10 24 -2 C 18 6 6 8 0 0 Z"), line("#a8d88a", 1.6, "M 3 -1 L 18 -2")], x, y, 0.8, a)],
                       *[l for x, y, r, c, e in ((78, 232, 13, "#ff8ab0", "#ffe04a"), (98, 190, 17, "#ffffff", "#ffb02e"), (140, 166, 14, "#b48aff", "#ffe04a"), (176, 170, 10, "#ff8ab0", "#ffe04a"), (84, 276, 11, "#7ab8ff", "#ffe04a"), (296, 308, 15, "#ffffff", "#ffb02e"), (272, 332, 9, "#ff8ab0", "#ffe04a")) for l in ([fill("#2a1a3a", oval(x, y + 1.4, r * 1.02), "", 0.2)] + flower(x, y, r, c, e, 14))], *pose([fill("#e0283a", oval(0, 0, 7, 6)), fill(ENCRE, oval(6, 0, 3.6, 4)), line(ENCRE, 1.6, "M -7 0 L 4 0"), *[fill(ENCRE, oval(a, b, 1.5)) for a, b in ((-2, -3), (-2, 3), (2.4, -3), (2.4, 3))]], 112, 316, 1, -30)]),

    ("Voie lactée", [fill("#1a1250", move(GALAXIE, 0, (200, 236), size=1.03), "", 0.6), fill("#1a1250", GALAXIE), *onde(*[fill(c, d, "", a) for c, a, d in (("#5a2ab8", 0.85, "M 74 226 C 90 178 136 166 172 176 C 190 186 196 196 200 206 C 208 190 240 170 280 178 C 312 188 326 214 326 244 C 306 214 268 196 226 206 C 204 214 190 214 170 204 C 134 192 100 204 74 226 Z"), ("#c83fc0", 0.75, "M 84 204 C 110 176 146 176 176 190 C 194 200 210 200 232 188 C 262 178 296 184 316 212 C 290 196 260 192 236 200 C 212 210 188 210 168 200 C 138 188 110 190 84 204 Z"), ("#ff9ad8", 0.7, "M 108 186 C 134 178 156 184 176 194 C 194 202 212 200 234 191 C 256 184 276 184 292 192 C 270 188 250 192 234 198 C 212 206 188 206 170 198 C 150 188 130 184 108 186 Z"), ("#2a8ae0", 0.6, "M 78 262 C 92 292 124 302 152 292 C 172 284 186 270 200 262 C 214 270 228 284 248 292 C 276 302 308 292 322 262 C 316 288 296 300 276 300 C 244 300 222 280 200 270 C 178 280 156 300 124 300 C 104 300 84 288 78 262 Z"))], x=4, y=4.5, kx=0.05, ky=0.03, vite=2),
                     *[fill("#fffbe8", oval(x, y, r), "lc") for x, y, r in ((92, 196, 1.8), (82, 222, 2.2), (78, 250, 1.6), (90, 280, 2), (118, 296, 1.7), (150, 172, 2), (124, 170, 1.6), (190, 200, 1.8), (200, 232, 2.2), (196, 252, 1.6), (212, 214, 1.6), (246, 168, 1.9), (276, 172, 1.6), (306, 192, 2.2), (322, 226, 1.7), (324, 256, 2), (304, 286, 1.7), (270, 298, 2), (234, 284, 1.6), (166, 286, 1.8))], *[one for i, (x, y, r) in enumerate(((108, 182, 11), (292, 180, 13), (200, 218, 10), (96, 292, 8), (312, 272, 10), (74, 236, 8), (326, 236, 7))) for one in vit((x, y), fill(WHITE, star(x, y, r, 0.26, points=4), "l"), gonfle=0.45, vite=2.6, phase=i * 1.3)],
                     # Une planète se balance, et des étoiles filantes suivent le loup.
                     *vit((262, 176), fill("#ffb04a", oval(262, 176, 7)), fill("#ffe0a0", oval(260, 174, 3.4, 2.4, -30)), line("#fff0c8", 2.2, oval(262, 176, 13, 3.6, -18), "o"), tourne=10, dy=3, vite=1.8),
                     lueur("M 70 250 C 74 196 104 166 142 168 C 170 172 188 190 200 200 C 212 190 232 170 262 168 C 300 168 326 200 330 250", "#9fe8ff", 9, 3.0, 0.3), lueur("M 330 250 C 324 290 292 306 256 294 C 232 286 214 272 200 264 C 186 272 168 286 144 294 C 108 306 76 290 70 250", "#ffb0ec", 9, 3.0, 0.3, retard=0.5)]),
    ("Porcelaine dorée", [*fond("#fbf9f6", "#ffffff"),
                          # La lumière glisse sur l'émail, avant l'or.
                          reflet(oval(200, 250, 112, 92), "#ffe9c0", 20, 4.6, 0.45, 24, alpha=0.55),
                          *fissure((252, 160), (242, 178), (252, 190), (236, 214), (240, 232)), *fissure((242, 178), (222, 184), (214, 200), (200, 206)), *fissure((92, 232), (104, 222)), *fissure((104, 286), (118, 304), (108, 318), (128, 334), (126, 344)), *fissure((118, 304), (138, 308), (146, 322)), *fissure((300, 276), (288, 296), (296, 312)), *fissure((288, 296), (268, 306), (262, 326), (244, 340)), *fissure((150, 168), (156, 184), (146, 198)),
                          *[l for d in ("M 242 178 L 252 190 L 262 176 Z", "M 118 304 L 108 318 L 122 322 Z", "M 288 296 L 276 303 L 280 312 L 292 306 Z") for l in (fill("#f2b63c", d), fill("#fff2b0", d, "l", 0.45))],
                          # L'or fondu coule dans chaque fêlure.
                          *[lueur(trace(p, False), "#ffe27a", 11, 2.8, 0.55, "l", "#fffdf0", r) for r, p in ((0, ((252, 160), (242, 178), (252, 190), (236, 214), (240, 232))), (0.1, ((242, 178), (222, 184), (214, 200), (200, 206))), (0.3, ((104, 286), (118, 304), (108, 318), (128, 334), (126, 344))), (0.4, ((118, 304), (138, 308), (146, 322))), (0.6, ((300, 276), (288, 296), (268, 306), (262, 326), (244, 340))), (0.8, ((150, 168), (156, 184), (146, 198))))],
                          *fard((9, "#f2b63c"), (4, "#8a5a10")), *vit((192, 178), *pose([line("#3f6fc0", 5, "M -26 10 C -10 -4 10 -4 26 6"), *[fill("#3f6fc0", oval(a, b, 8, 4, c)) for a, b, c in ((-14, -8, 40), (0, -12, 90), (14, -8, -40), (-8, 10, -50), (10, 9, 50))]], 192, 178, 0.62), tourne=7, gonfle=0.06, vite=2),
                          poussiere(200, 250, 100, 84, 9, 13, 1.9, "l", ("#ffe08a", WHITE, "#fff2b0"), 4)]),
    ("Déesse solaire", [*vit((138, 246), *soleil(), gonfle=0.05, tourne=2.5, vite=2.4), *fard((12, "#ffe88a"), (6, "#c8641a"), alpha=1), *cils((-140, -158, -176, -194), 9, 3.8, "#6a2a06"),
                        # Le soleil du front tourne et palpite ; sa lumière descend par vagues.
                        *vit((200, 174), *[l for a in range(0, 360, 30) for l in pose(rayon(16, 33 if a % 60 == 0 else 26, 4, "#ffc22e", "#ffe88a"), 200, 174, 1, a)], spin=0.45), fill("#8a4a06", oval(200, 174, 17)), fill("#ffc22e", oval(200, 174, 14.6), "l"), *vit((200, 174), fill("#fff2b0", oval(200, 174, 9), "l"), fill("#ff8a2e", oval(200, 174, 4.6), "l"), gonfle=0.2, vite=2.4),
                        *[l for i, (x, y, r) in enumerate(((84, 282, 3.8), (96, 300, 5), (110, 316, 6.4), (128, 330, 5), (148, 342, 3.8))) for l in vit((x, y), fill("#8a4a06", oval(x, y, r + 1.8), "m"), fill("#ffc22e", oval(x, y, r), "ml"), fill("#fff6cc", oval(x - r * 0.25, y - r * 0.3, r * 0.4), "ml"), gonfle=0.25, vite=3, phase=-i * 0.9)], *[line(c, w, "M 200 200 L 200 270", "l" * (w < 5)) for c, w in (("#8a4a06", 7.4), ("#ffc22e", 4))], *vit((200, 272), fill("#ffc22e", star(200, 272, 11, 0.42, points=4), "l"), gonfle=0.3, vite=2.4, phase=-1.5),
                        lueur("M 200 194 L 200 272", "#fff2b0", 10, 2.4, 0.6, "l"), lueur(souple(tournant(138, 246, 56, -40, -210, 14)), "#fff2b0", 11, 2.4, 0.4, "mvl", retard=0.2),
                        poussiere(200, 240, 112, 92, 11, 13, 1.9, "l", ("#ffe88a", WHITE, "#ffc22e"), 12)]),
]

# --- Objets en volume --------------------------------------------------------------------------
# De vraies formes, que la flamme fait tourner avec elle. Une pièce : [forme, drapeaux,
# couleur, brillance, nombres, vie]. Repère : x vers la droite, y vers le bas, z vers nous ;
# une bouche part de la sienne, un chapeau et une parure du milieu de la flamme (y en entier).
# Formes : tube (x, y, z, rayon...), tour (départ, axe, puis hauteur et rayon...), boule
# (centre, trois rayons, angle), plaque (fond, devant, contour), trait (épaisseur, centre de la
# boule qu'il suit, points) et bulle (centre, rayon). Drapeaux : ceux des bouches (r, g, j), l pour
# une lumière, o pour un tube ouvert, p pour une pièce vue un peu d'en haut.

def tube(color, *points, gloss=0.3, flags=""):
    return ["tube", flags, color, gloss, [v for p in points for v in p]]


def courbe(color, a, b, c, r0, r1, gloss=0.3, flags="", n=9):
    """Un tube en arc, de `a` à `c` en passant vers `b`."""
    q = lambda t: [(1 - t) ** 2 * p + 2 * t * (1 - t) * m + t * t * e for p, m, e in zip(a, b, c)]
    return tube(color, *[(*q(i / n), r0 + (r1 - r0) * i / n) for i in range(n + 1)], gloss=gloss, flags=flags)


def tour_de(color, depart, axe, *profil, gloss=0.3, flags=""):
    return ["tour", flags, color, gloss, [*depart, *axe, *[v for p in profil for v in p]]]


def boule(color, x, y, z, a, b=None, c=None, turn=0, gloss=0.5, flags=""):
    return ["boule", flags, color, gloss, [x, y, z, a, b or a, c or a, turn]]


def plaque(color, fond, devant_, d, gloss=0.2, flags=""):
    p = lisse(d, 4)
    p = list(zip(p[0::6], p[1::6]))
    p = p[:-1] if math.dist(p[0], p[-1]) < 0.5 else p
    return ["plaque", flags, color, gloss, [fond, devant_, *[v for q in p for v in q]]]


def trait(color, width, centre, *points, flags=""):
    return ["trait", flags, color, 0, [width, *centre, *[v for p in points for v in p]]]


def bille(x, y, z, r, color="#9fe4ff"):
    return ["bulle", "l", color, 0, [x, y, z, r]]


def gomme(levres, milieu, r):
    """Une bulle de chewing-gum : où elle tient aux lèvres, son milieu une fois gonflée, et son
    rayon. Le code la peint, la gonfle et la fait éclater (`gumShapes` dans `skin.js`)."""
    return ["gomme", "", ROSE, 0, [*levres, *milieu, r]]


def anneau(color, x, y, z, r, gros, gloss=0.6, flags="", couche=False):
    """Un anneau : debout face à nous, ou couché."""
    p = [(math.cos(i / 16 * math.tau) * r, math.sin(i / 16 * math.tau) * r) for i in range(17)]
    return tube(color, *[(x + a, y, z + b, gros) if couche else (x + a, y + b, z, gros) for a, b in p], gloss=gloss, flags="o" + flags)


def sur(x, y, z, r, *angles):
    """Des points sur une boule : tour et hauteur, en degrés."""
    return [(x + r * math.sin(math.radians(a)) * math.cos(math.radians(h)), y - r * math.sin(math.radians(h)), z + r * math.cos(math.radians(a)) * math.cos(math.radians(h))) for a, h in angles]


def plongee(pieces):
    """Des pièces vues un peu d'en haut : un anneau couché y montre son rond."""
    return [[f, flags + "p", *reste] for f, flags, *reste in pieces]


def spirale(x, y, z, r, tours, large=78, n=34):
    return sur(x, y, z, r, *[(large * i / n * math.cos(i / n * tours * math.tau), large * i / n * math.sin(i / n * tours * math.tau)) for i in range(n + 1)])


def solide(pieces):
    num = lambda v: int(v) if v == int(v) else v
    return [[f, flags, color, gloss, [num(round(v, 1 if f != "tour" else 2)) for v in d], *vie] for f, flags, color, gloss, d, *vie in pieces]


# --- Nouveautés --------------------------------------------------------------------------------
# Six de plus par famille, tous animés. Un chapeau ou un objet tenu en bouche est d'abord un
# volume : `a_plat` en tire le dessin des vignettes, qui a ainsi la même allure.

def teint(c, k):
    """La couleur `c`, plus sombre (`k` sous 1) ou plus claire (au-dessus)."""
    v = [int(c[i:i + 2], 16) for i in (1, 3, 5)]
    return "#" + "".join(f"{round(max(0, min(255, x * k if k < 1 else x + (255 - x) * (k - 1)))):02x}" for x in v)


def a_plat(pieces, flags=""):
    """Le dessin à plat d'un objet en volume, vu de face : chaque pièce, cernée et éclairée, de
    la plus loin à la plus proche."""
    out = []
    for forme, own, color, _, d, *vie in pieces:
        f = flags + "l" * ("l" in own) + "".join(c for c in own if c in "rgj")
        bas = 0.3 if "p" in own else 0
        nuit, clair, cerne_ = teint(color, 0.58), teint(color, 1.45), 0 if "l" in own else 2.6
        if forme == "tube":
            p = [tuple(d[i:i + 4]) for i in range(0, len(d), 4)]
            q, z = [(x, y + w * bas) for x, y, w, _ in p], sum(w for _, _, w, _ in p) / len(p)
            r = [v[3] for v in p]
            if "o" in own:
                c = souple(q[:-1], True)
                couches = [line(nuit, 2 * r[0] + 2 * cerne_, c, f + "o"), line(color, 2 * r[0], c, f + "o")]
            else:
                def corps(plus):
                    large = lambda k: r[min(int(k * (len(r) - 1)), len(r) - 1)] + plus
                    return trace(q[:1]) if len(q) < 2 else fuseau(q, large)
                couches = [fill(nuit, corps(cerne_), f)] * (cerne_ > 0) + [fill(color, corps(0), f)]
                if max(r) > 3.5 and cerne_:
                    couches.append(line(clair, max(1.2, max(r) * 0.3), souple([(x - s * 0.35, y - s * 0.2) for (x, y), s in zip(q, r)][: max(2, len(q) * 2 // 3)]), f))
        elif forme == "tour":
            x, y, z, wx, wy, wz, *pr = d
            n = math.hypot(wx, wy, wz)
            wx, wy, wz = wx / n, wy / n, wz / n
            vu = [(x + wx * h, y + wy * h + (z + wz * h) * bas, r) for h, r in zip(pr[0::2], pr[1::2])]
            z += wz * sum(pr[0::2]) / len(pr[0::2])
            ax, ay = wx, wy + wz * bas
            long = math.hypot(ax, ay)
            if long < 0.35:
                big = max(vu, key=lambda v: v[2])
                couches = [fill(nuit, oval(*big), f), fill(color, oval(big[0], big[1], max(0.5, big[2] - cerne_)), f)]
            else:
                ax, ay = ax / long, ay / long
                def profil(plus):
                    return trace([(a - ay * (r + plus), b + ax * (r + plus)) for a, b, r in vu] + [(a + ay * (r + plus), b - ax * (r + plus)) for a, b, r in vu[::-1]])
                couches = [line(nuit, 2 * cerne_, profil(0), f + "o")] * (cerne_ > 0) + [fill(color, profil(0), f)]
                penche = math.degrees(math.atan2(ay, ax)) + 90
                for a, b, r in (vu[0], vu[-1]):
                    if r > 1 and bas:
                        couches.append(fill(color, oval(a, b, r, max(0.6, r * bas), penche), f))
                haut = vu[-1]
                if haut[2] > 8 and bas and cerne_:
                    couches.append(fill(clair, oval(haut[0], haut[1], haut[2] * 0.94, haut[2] * bas * 0.9, penche), f, 0.5))
                elif cerne_ and max(v[2] for v in vu) > 7:
                    couches.append(line(clair, max(1.5, max(v[2] for v in vu) * 0.12), trace([(a + ay * r * 0.55, b - ax * r * 0.55) for a, b, r in vu if r > 3][:6] or [(x, y)] * 2, False), f))
        elif forme == "boule":
            x, y, z, a, b, c, turn = d
            y += z * bas
            couches = [fill(nuit, oval(x, y, a + cerne_, b + cerne_, turn), f)] * (cerne_ > 0) + [fill(color, oval(x, y, a, b, turn), f)]
            if min(a, b) > 5 and cerne_:
                couches.append(fill(clair, move(oval(x - a * 0.35, y - b * 0.42, a * 0.3, b * 0.2, -20), turn, (x, y)), f, 0.9))
        elif forme == "plaque":
            z, p = d[1], list(zip(d[2::2], d[3::2]))
            couches = [line(nuit, 2 * cerne_, trace(p), f + "o")] * (cerne_ > 0) + [fill(color, trace(p), f)]
        elif forme == "trait":
            w, cx, cy, cz, *p = d
            q = [(a, b) for a, b, c in zip(p[0::3], p[1::3], p[2::3]) if c >= cz]
            z = max(p[2::3]) + 4
            couches = [line(color, w, souple(q), f)] if len(q) > 1 else []
        else:  # une bulle
            x, y, z, r = d
            couches = [fill(color, oval(x, y, r), f + "l", 0.4), line("#e6f8ff", 2, oval(x, y, r), f + "lo"), fill(WHITE, oval(x - r * 0.35, y - r * 0.4, r * 0.24), f + "l")]
        out.append((z, [[*c, *vie] for c in couches]))
    return [c for _, couches in sorted(out, key=lambda v: v[0]) for c in couches]


def rang(n, r, y, debut=0):
    """`n` places régulières sur un cercle couché : x, y, z et l'angle."""
    return [(r * math.sin(a), y, r * math.cos(a), a) for i in range(n) for a in [math.tau * i / n + debut]]


def cercle(color, y, r, gros, gloss=1):
    """Un filet qui fait le tour d'une pièce ronde, sans jamais s'y enfoncer."""
    return tour_de(color, (0, y + gros, 0), (0, -1, 0), (0, r), (gros * 0.5, r + gros), (gros * 1.5, r + gros), (gros * 2, r), gloss=gloss)


def bougie(x, y, z, haut, color, phase):
    """Une bougie allumée, sa flamme qui danse."""
    return [tour_de(color, (x, y, z), (0, -1, 0), (0, 4.6), (haut, 4.6), (haut, 0), gloss=0.6, flags="p"),
            *vit((x, y + z * 0 - haut), *[tour_de(c, (x, y - haut - 2, z), (0, -1, 0), (0, 0), (3 * k, 4.6 * k), (9 * k, 5 * k), (18 * k, 2 * k), (24 * k, 0.3), flags="lp") for c, k in (("#ff8a24", 1), ("#fff0a0", 0.58))], gonfle=0.16, tourne=9, vite=8.5, phase=phase)]


def grossi(k, sol, pieces):
    """Les mêmes pièces, `k` fois plus grandes, posées au même `sol`."""
    def un(forme, d):
        at = lambda x, y, z: [x * k, sol + (y - sol) * k, z * k]
        if forme == "tube":
            return [v for i in range(0, len(d), 4) for v in (*at(*d[i:i + 3]), d[i + 3] * k)]
        if forme == "tour":
            return [*at(*d[:3]), *d[3:6], *[v * k for v in d[6:]]]
        return [*at(*d[:3]), *[v * k for v in d[3:6]], d[6]]
    return [[forme, f, c, g, un(forme, d), *[[v[0] * k, sol + (v[1] - sol) * k, *v[2:7], v[7] * k, v[8] * k] for v in vie]] for forme, f, c, g, d, *vie in pieces]


def gateau():
    """Un gâteau d'anniversaire à deux étages, glaçage coulant et cinq bougies."""
    out = [tour_de("#f6efe2", (0, 184, 0), (0, -1, 0), (0, 60), (2, 118), (7, 121), (9, 117), (9, 60), gloss=0.9), tour_de("#ff9cc2", (0, 176, 0), (0, -1, 0), (0, 98), (4, 101), (38, 101), (44, 96), (45, 0), gloss=0.35),
           tour_de("#fff4e0", (0, 131, 0), (0, -1, 0), (0, 64), (3, 67), (28, 67), (33, 63), (34, 0), gloss=0.35)]
    out += [boule("#fffaf2", x, y, z, 11, 8, 11, gloss=0.3) for x, y, z, _ in rang(20, 99, 131)] + [boule("#ff7fae", x, y, z, 8.5, 6.5, 8.5, gloss=0.4) for x, y, z, _ in rang(15, 65, 98, 0.1)]
    for i, (x, y, z, a) in enumerate(rang(20, 102.5, 138)):
        out.append(tube("#fffaf2", (x, y - 5, z, 6), (x * 1.01, y + (4, 14, 7, 18, 10)[i % 5], z * 1.01, 4.6), (x * 1.01, y + (7, 18, 10, 23, 13)[i % 5], z * 1.01, 1.5), gloss=0.3))
    bonbons = ("#4fc8e8", "#ffd34f", "#8f6bff", "#6fdc7a", "#ff5a7a")
    out += [boule(bonbons[i % 5], x, y + (i % 3) * 6, z, 3.6, gloss=0.8) for i, (x, y, z, _) in enumerate(rang(17, 68.5, 108, 0.2))]
    out += [boule("#e0203f", x, y, z, 8.5, gloss=1) for x, y, z, _ in rang(5, 82, 122, 0.6)]
    out = plongee(out)
    return out + [p for i, (x, y, z, _) in enumerate(rang(5, 40, 98, 0.35)) for p in bougie(x, y, z, 26 + 5 * (i % 2), bonbons[i], i * 1.4)]


def chat_dormeur():
    """Un chat roux roulé en boule, qui respire ; sa queue bat doucement."""
    poil, sombre, creme = "#f09a3e", "#c4661a", "#fff0d6"
    dos = [boule(poil, 8, 146, -4, 92, 36, 70, gloss=0.2), boule(creme, 30, 164, 26, 58, 18, 44, gloss=0.15),
           *[tube(sombre, *[(8 + x, 146 - math.sin(math.radians(a)) * 36.2 * k, -4 + math.cos(math.radians(a)) * 70.6 * k, 4.4 * math.sin(math.radians((a - 20) / 1.4)) + 0.6) for a in range(20, 161, 10)], gloss=0.1) for x in (4, 30, 56) for k in [math.sqrt(1 - (x / 92) ** 2)]]]
    tx, ty, tz = -56, 140, 42
    tete = [boule(poil, tx, ty, tz, 42, 34, 36, gloss=0.2), *[p for s in (-1, 1) for p in (tour_de(poil, (tx + s * 24, ty - 20, tz - 2), (s * 0.35, -1, 0), (0, 15), (12, 10), (26, 1.5)), tour_de("#ffb0b8", (tx + s * 24, ty - 20, tz + 5), (s * 0.35, -1, 0.05), (0, 9), (10, 6), (19, 1)))],
            boule(creme, tx - 8, ty + 11, tz + 27, 11, 8, 10, gloss=0.1), boule(creme, tx + 8, ty + 11, tz + 27, 11, 8, 10, gloss=0.1), boule("#ff7f92", tx, ty + 5, tz + 37, 4.4, 3, 3, gloss=0.8),
            *[tube("#4a2210", *[(tx + s * 17 + 9 * math.cos(math.radians(a)), ty - 4 + 5 * math.sin(math.radians(a)), tz + 33 - abs(a - 90) * 0.02, 2) for a in range(10, 171, 20)], gloss=0) for s in (-1, 1)],
            *[tube(sombre, (tx + x, ty - 33 + abs(x) * 0.3, tz + 9, 1), (tx + x, ty - 26 + abs(x) * 0.2, tz + 22, 3), (tx + x * 0.9, ty - 17, tz + 32, 1), gloss=0) for x in (-10, 0, 10)],
            *[tube("#fff8ea", (tx + s * 14, ty + 10 + k * 3, tz + 33, 1), (tx + s * 38, ty + 6 + k * 8, tz + 30, 0.6), gloss=0) for s in (-1, 1) for k in (0, 1)]]
    pattes = [boule(poil, tx - 4 + x, 168, 66, 17, 10, 17, gloss=0.2) for x in (0, 34)] + [boule(creme, tx - 4 + x, 171, 76, 11, 7, 9, gloss=0.1) for x in (0, 34)]
    queue = tube(poil, *[(96 - 104 * k + 8 * math.sin(k * 3), 158 + 14 * math.sin(k * math.pi) - 8 * k, 30 + 62 * math.sin(k * 2.2), 12.5 * min(1, 0.55 + k) * (1 - 0.35 * k ** 4)) for k in (i / 12 for i in range(13))], gloss=0.2)
    bout = boule(creme, -4, 157, 82, 12, 11, 11, gloss=0.1)
    tout = [*vit((0, 180), *dos, gonfle=0.028, vite=1.7), *vit((tx, 176), *tete, gonfle=0.018, tourne=1.6, vite=1.7, phase=0.5), *pattes, *vit((92, 160), queue, bout, tourne=6, dy=2, vite=1.3)]
    return grossi(1.14, 180, tout)


def volcan():
    """Un volcan : la lave bout dans son cratère, coule sur ses flancs et saute."""
    roche = [tour_de("#5a3a34", (0, 184, 0), (0, -1, 0), (0, 118), (6, 120), (26, 101), (52, 78), (78, 61), (100, 50), (108, 45), (106, 38), (96, 34), gloss=0.15)]
    roche += [boule(c, x, y, z, r, r * 0.7, r, gloss=0.1) for i, (x, y, z, a) in enumerate(rang(11, 111, 178, 0.25)) for c, r in [(("#6d4a42", "#4a2e2a", "#3f7a3c")[i % 3], (17, 21, 15)[i % 3])]]
    lave = [tour_de("#ff5a14", (0, 90, 0), (0, -1, 0), (0, 36), (6, 34), (7, 0), flags="l"), tour_de("#ffc93a", (0, 84, 0), (0, -1, 0), (0, 24), (2, 20), (3, 0), flags="l")]
    flanc = lambda h: next(r0 + (r1 - r0) * (h - a) / (b - a) for (a, r0), (b, r1) in zip(((0, 118), (6, 120), (26, 101), (52, 78), (78, 61), (100, 50), (108, 45)), ((6, 120), (26, 101), (52, 78), (78, 61), (100, 50), (108, 45), (120, 45))) if h <= b)
    coulees = []
    for i, (a, bas) in enumerate(((0.15, 22), (1.15, 46), (2.2, 30), (3.3, 16), (4.3, 44), (5.35, 32))):
        for c, w, plus, clair in (("#e03408", 9.5, 1, 0), ("#ff8a1c", 6, 3.4, 4), ("#ffe06a", 2.6, 5.6, 14)):
            p = []
            for k in range(11):
                h = 109 - (109 - bas - clair) * k / 10
                t, r = a + 0.13 * math.sin(k * 0.9 + i), flanc(h) + plus
                p.append((r * math.sin(t), 184 - h, r * math.cos(t), w * (0.8 + 0.35 * (k / 10) ** 2) * (1 if k < 10 else 0.55)))
            coulees += vit((0, 76), tube(c, *p, flags="l"), gonfle=0.012, vite=2.4, phase=i * 1.1)
    bombes = [one for i, (x, y, z, r, dy) in enumerate(((-30, 46, 10, 8, 20), (24, 34, -12, 10, 26), (4, 22, 18, 6.5, 30), (46, 58, 14, 6, 16), (-50, 66, -8, 5.5, 14))) for one in vit((x, y), boule("#ff4a10", x, y, z, r, flags="l"), boule("#ffd34f", x - r * 0.2, y - r * 0.2, z + r * 0.5, r * 0.55, flags="l"), dy=dy, dx=3 * (-1) ** i, vite=2.6 + 0.35 * i, phase=i * 1.7)]
    fumee = [one for i, (x, y, z, r, c) in enumerate(((-16, 26, -14, 25, "#8f8492"), (18, 6, -18, 30, "#a79cab"), (-10, -26, -14, 25, "#bdb4c2"), (20, -50, -10, 18, "#d3ccd8"))) for one in vit((x, y + 20), boule(c, x, y, z, r, r * 0.84, r, gloss=0.1), gonfle=0.1, dx=6, dy=5, vite=1.2, phase=i * 1.5)]
    return plongee([*roche, *lave, *coulees, *fumee, *bombes])


def cheval(x, y, z, a, robe, selle):
    """Un cheval de manège, qui file le long du cercle."""
    c, s = math.cos(a), math.sin(a)
    at = lambda u, v, w=0: (x + c * u + s * w, y + v, z - s * u + c * w)
    b = lambda color, u, v, w, r, ry=None, **k: boule(color, *at(u, v, w), r, ry or r, r, **k)
    return [tube("#ffd15c", at(0, -46) + (2.6,), at(0, 38) + (2.6,), gloss=1),
            tube(robe, *[at(u, v) + (r,) for u, v, r in ((-17, 0, 3), (-14, -1, 9), (-4, 1, 10), (7, 0, 10.5), (15, -3, 8))], gloss=0.5),
            tube(robe, *[at(u, v) + (r,) for u, v, r in ((11, -3, 8), (18, -13, 6.5), (21, -21, 5.5))], gloss=0.5), tube(robe, *[at(u, v) + (r,) for u, v, r in ((19, -23, 5.5), (27, -19, 4.4), (33, -15, 3.2))], gloss=0.5),
            tube(selle, *[at(u, v) + (r,) for u, v, r in ((20, -30, 1.5), (13, -22, 4), (7, -11, 3))], gloss=0.3), tube(selle, *[at(u, v) + (r,) for u, v, r in ((-16, -3, 2.4), (-25, 2, 4), (-27, 13, 1))], gloss=0.3),
            tube(selle, *[at(1, 1 - 10.9 * math.cos(t), 10.9 * math.sin(t)) + (3.2,) for t in (i * 0.5 - 2 for i in range(9))], gloss=0.8),
            *[tube(robe, *[at(u, v, w) + (r,) for u, v, r in ((u0, 6, 4), (u0 + du, 14, 2.8), (u0 + du * 0.4, 22, 2.4))], gloss=0.4) for u0, du, w in ((11, 8, 4), (9, 4, -4), (-12, -7, 4), (-10, -3, -4))], *[b(INK, 24, -22, w, 1.5) for w in (-4.6, 4.6)]]


def carrousel():
    """Un manège : ses chevaux montent et descendent sous un toit rayé."""
    out = [tour_de("#c8324a", (0, 184, 0), (0, -1, 0), (0, 108), (3, 112), (12, 112), (15, 106), gloss=0.5), tour_de("#ffe9c4", (0, 169, 0), (0, -1, 0), (0, 107), (2, 104), (3, 0), gloss=0.4), cercle(GOLD, 177, 112, 3),
           tour_de("#fff4dc", (0, 167, 0), (0, -1, 0), (0, 24), (82, 24), gloss=0.5)]
    out += [boule("#fff0a8", x, y, z, 4.4, flags="l") for x, y, z, _ in rang(16, 117, 177)]
    out += [tube(GOLD, (x * 0.24, 166, z * 0.24, 2), (x * 0.24, 90, z * 0.24, 2), gloss=1) for x, y, z, _ in rang(6, 104, 0)]
    for i, (x, y, z, a) in enumerate(rang(5, 70, 126, 0.3)):
        out += vit((x, y), *cheval(x, y, z, a, ("#fffaf2", "#ffd6e6", "#d6ecff", "#fff0c4", "#e6dcff")[i], ("#ff5a7a", "#8f5bff", "#2f9ac8", "#ff8a3a", "#3fb884")[i]), dy=7, vite=2.4, phase=i * math.tau / 5)
    toit = [(0, 118), (5, 120), (10, 116), (28, 80), (46, 42), (60, 14), (66, 5)]
    bande = lambda h: next(a[1] + (b[1] - a[1]) * (h - a[0]) / (b[0] - a[0]) for a, b in zip(toit, toit[1:]) if h <= b[0])
    out += [tour_de("#ffeccc", (0, 88, 0), (0, -1, 0), (-4, 0), *[(h, bande(h)) for h in (0, 5, 10, 16, 22, 28, 34, 40, 46, 53, 60, 66)], gloss=0.35)]
    out += [tube("#e0405c", *[(x * bande(h) * 1.05, 88 - h - bande(h) * 0.055, z * bande(h) * 1.05, max(0.8, bande(h) * 0.115)) for h in (7, 13, 19, 25, 31, 37, 43, 50, 57, 65)], gloss=0.35) for x, _, z, _ in rang(10, 1, 0)]
    out += [boule(("#e0405c", "#ffd15c")[i % 2], x, y, z, 11, 9, 11, gloss=0.5) for i, (x, y, z, _) in enumerate(rang(20, 113, 90))]
    out += [p for i, (x, y, z, _) in enumerate(rang(10, 119, 79, 0.16)) for p in vit((x, y), boule("#fff2b0", x, y, z, 4, flags="l"), gonfle=0.3, vite=4, phase=i * 1.9)]
    out += [boule("#ffd15c", 0, 18, 0, 7, gloss=1), tube("#ffd15c", (0, 16, 0, 2), (0, -14, 0, 2), gloss=1), *vit((0, -6), plaque("#ff5a7a", -1, 1, "M 1 -14 C 14 -20 22 -8 36 -13 L 28 -4 L 36 4 C 22 8 14 -2 1 3 Z", gloss=0.3), tourne=5, gonfle=0.06, vite=3.4)]
    return plongee(out)


def poisson(x, y, z, corps, nageoire, k=1.0):
    """Un poisson rouge aux longues nageoires, tourné vers la gauche."""
    return [boule(corps, x, y, z, 20 * k, 14 * k, 11 * k, gloss=0.8), boule("#fff0d8", x - 2 * k, y + 5 * k, z, 15 * k, 9 * k, 9.5 * k, gloss=0.5),
            plaque(nageoire, z - 1.6, z + 1.6, move(path("M 16 0 C 26 -18 40 -20 46 -14 C 40 -8 38 -2 42 2 C 46 10 42 20 34 18 C 26 14 20 8 16 0 Z"), 0, (0, 0), (x, y), k), gloss=0.4), plaque(nageoire, z - 1.2, z + 1.2, move(path("M -8 -12 C -2 -26 12 -26 16 -18 C 12 -14 12 -10 12 -8 Z"), 0, (0, 0), (x, y), k), gloss=0.4),
            *[boule(c, x - 11 * k, y - 3 * k, z + s * 8.5 * k, r * k, r * k, 2.4 * k, gloss=1) for s in (-1, 1) for c, r in (("#ffffff", 4.2),)], *[boule(INK, x - 12 * k, y - 3 * k, z + s * 10.4 * k, 2.3 * k, gloss=1) for s in (-1, 1)], boule("#c83a10", x - 20 * k, y + 2 * k, z, 2.4 * k, gloss=0.3)]


def aquarium():
    """Un bocal posé sur la tête : deux poissons y flottent entre les algues."""
    fond = plongee([tour_de("#8a5a34", (0, 186, 0), (0, -1, 0), (0, 84), (4, 88), (14, 86), (18, 78), (18, 0), gloss=0.5), cercle(GOLD, 176, 87.5, 2.6), tour_de("#2f9fd8", (0, 166, 0), (0, -1, 0), (0, 52), (10, 68), (18, 74), gloss=0.9),
                    tour_de("#f0d49a", (0, 160, 0), (0, -1, 0), (0, 50), (9, 66), (14, 60), (18, 30), (19, 0), gloss=0.1), *[boule(c, x, 143, z, r, r * 0.7, r, gloss=0.5) for c, x, z, r in (("#ff8fae", -34, 30, 9), ("#8fd0ff", 20, 44, 8), ("#ffe08a", 42, 12, 7), ("#c9a0ff", -6, 50, 6), ("#8ff0c4", -46, -10, 8), ("#ffffff", 30, -30, 8))]])
    algues = [p for i, (x, z, h, c) in enumerate(((-44, -14, 62, "#2fa860"), (-32, -26, 84, "#46c878"), (44, -20, 74, "#2fa860"), (34, -34, 52, "#46c878"), (52, 4, 44, "#63dc8c"))) for p in vit((x, 146), tube(c, *[(x + 6 * math.sin(k * 0.9 + i), 148 - h * k / 7, z, 5.4 * (1 - k / 8.5)) for k in range(8)], gloss=0.4), tourne=7, vite=1.5, phase=i)]
    corail = [tube("#ff6f7f", *[(x0 + dx * k, 146 - h * k, 24, r * (1 - 0.5 * k)) for k in (0, 0.5, 1)], gloss=0.3) for x0, dx, h, r in ((8, 0, 30, 5), (8, 13, 22, 4), (8, -12, 20, 4))]
    vif = [*vit((-12, 92), *poisson(-12, 92, 20, "#ff6a1c", "#ffa84a"), dx=17, dy=5, tourne=4, vite=1.25), *vit((20, 66), *poisson(20, 66, -24, "#ffd34f", "#fff0a8", 0.68), dx=-20, dy=6, tourne=5, vite=1.05, phase=1.3)]
    bulles = [p for i, (x, y, z, r) in enumerate(((-34, 70, 26, 5), (-28, 48, 30, 3.6), (32, 100, 34, 4.4), (38, 78, 30, 3), (2, 44, 12, 4))) for p in vit((x, y), bille(x, y, z, r), dy=11, dx=2, vite=1.6, phase=i * 1.4)]
    bord_ = plongee([anneau("#d9f4ff", 0, 22, 0, 46, 4.4, gloss=1, couche=True), tour_de("#5fc8f0", (0, 46, 0), (0, -1, 0), (0, 62), (1, 58), (1, 0), gloss=1)][:1])
    return [*fond, *algues, *corail, *vif, *bulles, *bord_]


def cristaux():
    """Une couronne d'or d'où s'élèvent des cristaux qui flottent."""
    out = [tour_de("#e8a82c", (0, 182, 0), (0, -1, 0), (0, 98), (3, 103), (9, 101), (20, 99), (26, 103), (30, 99), (30, 92), (4, 92), gloss=1), cercle("#fff0b4", 156, 102.5, 2.2), cercle("#fff0b4", 176, 102.5, 2.2)]
    for i, (x, y, z, a) in enumerate(rang(10, 102, 166)):
        out.append(boule(("#ff5ac8", "#5fd8ff")[i % 2], x, y, z, 6.5, 7.5, 6.5, gloss=1))
    tons = (("#7a5bff", "#c9b8ff"), ("#3fb8ff", "#c4efff"), ("#ff6ad0", "#ffd0f2"), ("#4fe0d0", "#d0fff6"))
    for i, (x, y, z, a) in enumerate(rang(10, 90, 0)):
        grand = i % 2 == 0
        haut, gros, bas = (78, 15, 140) if grand else (50, 11, 140)
        if i == 0:
            haut, gros = 104, 19
        sombre, clair = tons[i % 4]
        penche = (x * 0.0022, -1, z * 0.0022)
        out += vit((x, 120), tour_de(sombre, (x, bas, z), penche, (0, 0), (haut * 0.3, gros), (haut * 0.62, gros * 0.86), (haut, 0), gloss=1), tour_de(clair, (x * 1.03, bas - haut * 0.2, z * 1.03), penche, (0, 0), (haut * 0.18, gros * 0.72), (haut * 0.42, gros * 0.6), (haut * 0.66, 0), gloss=1, flags="l"), dy=4.5, vite=1.7, phase=i * math.tau / 5)
    return plongee(out)


CHAPEAUX = {"Gâteau": gateau(), "Chat dormeur": chat_dormeur(), "Volcan": volcan(), "Carrousel": carrousel(), "Aquarium": aquarium(), "Couronne de cristal": cristaux()}
ETINCELLES = {
    "Gâteau": [], "Chat dormeur": [], "Volcan": [spark(158, 96, 9, "#ffd34f", "lcd"), spark(252, 76, 10, "#ffb03a", "lcd"), spark(214, 30, 8, "#ffd34f", "lcd")],
    "Carrousel": [eclat(128, 74, 20), eclat(280, 92, 18), eclat(200, 168, 16)], "Aquarium": [eclat(150, 52, 20), eclat(258, 110, 16)],
    "Couronne de cristal": [eclat(200, 62, 30), eclat(122, 96, 22), eclat(282, 100, 22), spark(160, 40, 10, "#e6dcff", "lcd"), spark(246, 36, 11, "#c9f4ff", "lcd"), spark(96, 70, 9, "#ffd6f4", "lcd"), spark(306, 66, 9, WHITE, "lcd")],
}
# Un volume se mesure depuis le milieu de la flamme ; un dessin, depuis le bord du cadre.
def decale(layers, x=200):
    return [[f, c, a, w, [v + x * (i % 2 == 0) for i, v in enumerate(d)], *([[vie[0][0] + x, *vie[0][1:]]] if vie else [])] for f, c, a, w, d, *vie in layers]


# Le verre du bocal reste un dessin : rond, il ne change pas quand on tourne autour.
VERRE = [fill("#1f7fc0", oval(200, 90, 80, 79), "l", 0.62), fill("#8fe0ff", demi(200, 64, 74, 60), "l", 0.3), line("#d9f6ff", 4, lisse(oval(200, 90, 80, 79)), "lo")]
TETE += [(nom, [*(VERRE if nom == "Aquarium" else []), *decale(a_plat(pieces)), *ETINCELLES[nom]]) for nom, pieces in CHAPEAUX.items()]


# Une grappe de ballons, accrochée dans le dos.
def ballons():
    out = []
    for i, (x, y, z, r, c) in enumerate(((-128, 62, -140, 36, "#ff4f6d"), (126, 48, -146, 38, "#3fa8f0"), (-172, 138, -120, 30, "#ffc93a"), (172, 130, -126, 31, "#8f5bff"), (-66, 6, -160, 33, "#4fd08a"), (70, -6, -156, 35, "#ff8fc4"))):
        pied = (x * 0.12, 268, -150)
        p = [tuple(pied[j] + ((x, y + r + 6, z)[j] - pied[j]) * k + (8 * math.sin(k * 3.1) * (1 if x > 0 else -1) if j == 0 else 0) for j in range(3)) for k in (q / 8 for q in range(9))]
        out += vit((pied[0], pied[1]), tube("#f4efe6", *[(*q, 1.3) for q in p], gloss=0), boule(c, x, y, z, r, r * 1.16, r, gloss=1), tour_de(teint(c, 0.8), (x, y + r * 1.13, z), (0, 1, 0), (0, 1.5), (7, 5.5), (8, 0), gloss=0.5),
                   boule(teint(c, 1.55), x - r * 0.36, y - r * 0.5, z + r * 0.68, r * 0.17, r * 0.26, r * 0.1, 24, gloss=1, flags="l"), tourne=3.4, vite=1.5, phase=i * 1.15)
    return out + [boule("#ff5a7a", 0, 268, -152, 9, 7, 6, gloss=0.5), *[boule("#ff8fa8", s * 14, 266, -152, 13, 8, 5, s * 16, gloss=0.5) for s in (-1, 1)]]


def coquille(x, y, r, corps, clair, turn=0, flags="s"):
    """Une coquille Saint-Jacques, pointe en haut."""
    put = lambda d: move(path(d), turn, (0, 0), (x, y), r)
    sombre = teint(corps, 0.55)
    return [fill(sombre, put("M -0.34 -0.98 L 0.34 -0.98 L 0.3 -0.6 C 0.86 -0.42 1.14 0.1 0.98 0.5 C 0.9 0.66 0.74 0.66 0.66 0.74 C 0.54 0.9 0.36 0.84 0.26 0.94 C 0.12 1.04 -0.12 1.04 -0.26 0.94 C -0.36 0.84 -0.54 0.9 -0.66 0.74 C -0.74 0.66 -0.9 0.66 -0.98 0.5 C -1.14 0.1 -0.86 -0.42 -0.3 -0.6 Z"), flags),
            fill(corps, put("M -0.24 -0.86 L 0.24 -0.86 L 0.2 -0.52 C 0.72 -0.34 0.98 0.1 0.85 0.43 C 0.78 0.54 0.64 0.54 0.56 0.62 C 0.46 0.74 0.32 0.7 0.22 0.8 C 0.1 0.88 -0.1 0.88 -0.22 0.8 C -0.32 0.7 -0.46 0.74 -0.56 0.62 C -0.64 0.54 -0.78 0.54 -0.85 0.43 C -0.98 0.1 -0.72 -0.34 -0.2 -0.52 Z"), flags),
            *[line(clair, r * 0.13, put(f"M {0.08 * k} -0.42 C {0.2 * k} -0.1 {0.34 * k} 0.2 {0.39 * k} {0.62 - 0.05 * abs(k)}"), flags) for k in (-2, -1, 0, 1, 2)], line(sombre, r * 0.1, put("M -0.26 -0.58 L 0.26 -0.58"), flags)]


def comete_ronde(cx, cy, r, angle, long, tete, clair, flags):
    """Une étoile filante sur un cercle : sa traîne en suit l'arc."""
    arc = lambda k: (cx + r * math.cos(math.radians(angle - long * k)), cy + r * math.sin(math.radians(angle - long * k)))
    p = [arc(i / 12) for i in range(13)]
    return [fill(tete, fuseau(p, lambda k: 9 * (1 - k) ** 0.8 + 0.3), flags + "l", 0.55), fill(clair, fuseau(p[:9], lambda k: 4.6 * (1 - k) + 0.3), flags + "l", 0.9), fill(tete, star(*p[0], 19, 0.48, angle), flags + "l"), fill(WHITE, star(*p[0], 11, 0.5, angle), flags + "l")]


def plume_paon(angle, long, large):
    """Une plume de paon, droite, qui part du bas : sa barbe, sa tige et son œil."""
    bx, by = 200, 338
    put = lambda d: move(d if isinstance(d, list) else path(d), angle, (bx, by))
    h = by - long
    out = [fill("#0c4a44", put(f"M {bx - 3} {by} C {bx - large * 0.5} {by - long * 0.4} {bx - large * 1.15} {h + large * 1.5} {bx - large} {h + large * 0.4} C {bx - large * 0.8} {h - large * 0.6} {bx + large * 0.8} {h - large * 0.6} {bx + large} {h + large * 0.4} C {bx + large * 1.15} {h + large * 1.5} {bx + large * 0.5} {by - long * 0.4} {bx + 3} {by} Z"), "bsk"),
           fill("#17946e", put(f"M {bx - 2} {by - 20} C {bx - large * 0.4} {by - long * 0.45} {bx - large * 0.95} {h + large * 1.4} {bx - large * 0.84} {h + large * 0.42} C {bx - large * 0.66} {h - large * 0.4} {bx + large * 0.66} {h - large * 0.4} {bx + large * 0.84} {h + large * 0.42} C {bx + large * 0.95} {h + large * 1.4} {bx + large * 0.4} {by - long * 0.45} {bx + 2} {by - 20} Z"), "bsk")]
    out += [line("#5fe0a0", 2.2, put(f"M {bx + s * 2} {y + 12} Q {bx + s * large * 0.4} {y + 4} {bx + s * large * 0.66 * q} {y - 8}"), "bsk") for s in (-1, 1) for y, q in ((h + large * 2.5, 0.8), (h + large * 1.95, 0.95))]
    out += [line("#ffe08a", 3, put(f"M {bx} {by} L {bx} {h + large}"), "bsk")]
    y = h + large * 0.5
    out += [fill(c, put(oval(bx, y + dy * large, large * rx, large * ry)), "bsk" + f) for c, dy, rx, ry, f in (("#ffc93a", 0, 0.66, 0.74, ""), ("#e0761c", 0.03, 0.54, 0.6, ""), ("#27c8d8", 0.07, 0.43, 0.48, "l"), ("#1c2fa0", 0.12, 0.28, 0.32, ""))]
    return out + [fill(WHITE, put(oval(bx - large * 0.14, y - large * 0.04, large * 0.09, large * 0.07)), "bskl")]


def lame(x0, y0, angle, long, large, sombre, corps, clair):
    """Une aiguille de cristal taillée : trois pans et une arête de lumière."""
    put = lambda *p: move(trace([(x0 + u, y0 + v) for u, v in p]), angle, (x0, y0))
    a, b = long * 0.68, large
    return [fill(sombre, put((0, -b * 0.5), (a, -b - 3), (long + 8, 0), (a, b + 3), (0, b * 0.5)), "mbska"), fill(corps, put((2, -b * 0.3), (a, -b), (long, 0), (a, b), (2, b * 0.3)), "mbskal"),
            fill(clair, put((4, -b * 0.25), (a, -b), (long, 0), (a * 0.96, -b * 0.1)), "mbskal", 0.95), fill(WHITE, put((long * 0.3, -b * 0.34), (a, -b), (a * 0.97, -b * 0.5), (long * 0.3, -b * 0.16)), "mbskal", 0.85), line(WHITE, 1.8, put((4, 0), (a * 0.96, -b * 0.1), (long, 0))[:14], "mbska")]


DOS_BALLONS = ballons()
PARURE += [
    ("Ballons", decale(a_plat(DOS_BALLONS, "bsk"))),
    ("Collier de coquillages", [
        line("#8a5a34", 5, "M 74 322 C 118 362 282 362 326 322", "s"), line("#e0b078", 2.4, "M 74 321 C 118 361 282 361 326 321", "s"),
        *[one for i, v in enumerate(range(-76, 77, 19)) for x, y in [tour(v, 322, 42)] if v for one in (vit((x, y - 6), *coquille(x, y + 9, 14, *(("#ff9a8a", "#ffe0d4"), ("#ffd08a", "#fff4d8"), ("#b8a0f0", "#ece0ff"))[i % 3], -v * 0.4), tourne=9, vite=2.2, phase=i * 0.9))],
        *[fill(c, oval(x + dx, y + dx, r), "s") for v in range(-66, 67, 19) for x, y in [tour(v, 322, 42)] for c, dx, r in (("#a89c98", 0, 6.4), ("#fffaf4", -0.6, 5.2), (WHITE, -2, 1.7))],
        *vit((200, 362), *coquille(200, 388, 25, "#ff7f92", "#ffd8dc", 0, "sf"), *[fill(c, oval(200 + a, 374 + a, r), "sf") for c, a, r in (("#a89c98", 0, 8), ("#fffaf4", -0.7, 6.6), (WHITE, -2.6, 2.2))], tourne=9, vite=2.1), eclat(212, 380, 18, "sf"), eclat(126, 356, 15, "s"), eclat(276, 354, 15, "s"),
    ]),
    ("Collier lunaire", [
        line("#5f6c94", 6.5, "M 76 322 C 120 362 280 362 324 322", "s"), line("#dfe8ff", 3.2, "M 76 321 C 120 361 280 361 324 321", "s"),
        *[one for i, v in enumerate((-62, -40, 40, 62)) for x, y in [tour(v, 322, 42)] for one in vit((x, y), line("#dfe8ff", 2, f"M {x} {y} L {x} {y + 13}", "s"), fill("#7a6a2c", star(x, y + 21, 11.5, 0.5), "s"), fill("#ffe48a", star(x, y + 21, 9, 0.5), "sl"), tourne=14, vite=2.3, phase=i * 1.2)],
        *vit((200, 358), fill("#8fb4ff", oval(200, 392, 37), "sflc", 0.24), line("#dfe8ff", 2.4, "M 200 352 L 200 364", "sf"), fill("#5f6c94", "M 216 363 C 188 356 166 372 167 394 C 168 417 192 430 216 420 C 198 414 190 404 190 391 C 190 378 200 368 216 363 Z", "sf"), fill("#f4f8ff", "M 207 366 C 187 364 171 377 171 394 C 172 411 188 422 205 420 C 192 413 186 403 186 391 C 186 380 194 371 207 366 Z", "sfl"),
             *[fill("#b4c4ec", oval(x, y, r), "sf") for x, y, r in ((178, 386, 3.4), (182, 404, 2.6), (186, 374, 2.2))], tourne=9, vite=1.9),
        *vit((200, 358), line("#dfe8ff", 1.6, "M 209 368 L 209 382", "sf"), fill("#6fa8ff", star(210, 392, 12, 0.34, points=4), "sfl"), fill(WHITE, star(210, 392, 7.5, 0.34, points=4), "sfl"), tourne=13, vite=2.5, phase=0.8),
        *[fill("#e6f0ff", star(x, y, r, 0.26, points=4), "slc") for x, y, r in ((98, 346, 9), (302, 346, 9), (238, 372, 10), (160, 374, 8))], eclat(184, 378, 20, "sf"),
    ]),
    ("Étoiles filantes", [
        *vit((200, 214), *[c for a, t, k in ((20, "#ffcf4a", "#fff2b8"), (140, "#7fb8ff", "#e0f0ff"), (260, "#ff8fd8", "#ffe0f6")) for c in comete_ronde(200, 214, 176, a, 62, t, k, "bs")], spin=0.75),
        *vit((200, 214), *[c for a, t, k in ((80, "#ff8fd8", "#ffe0f6"), (200, "#ffcf4a", "#fff2b8"), (320, "#7fe8d0", "#e0fff6")) for c in comete_ronde(200, 214, 160, a, 48, t, k, "s")], spin=0.58),
        *[fill(c, star(x, y, r, 0.28, points=4), "slcd") for x, y, r, c in ((34, 138, 10, "#fff2b8"), (366, 150, 11, "#e0f0ff"), (352, 332, 9, "#ffe0f6"), (48, 326, 10, WHITE), (118, 76, 8, "#e0fff6"), (288, 70, 8, "#fff2b8"))],
    ]),
    ("Queue de paon", [
        *[one for a, l, w in [(s * v, 246 - 0.16 * v, 25) for v in (78, 52, 26) for s in (-1, 1)] + [(0, 250, 25)] + [(s * v, 200 - 0.1 * v, 23) for v in (91, 65, 39, 13) for s in (-1, 1)] for one in vit((200, 338), *plume_paon(a, l, w), tourne=2.6, gonfle=0.012, vite=1.7, phase=a * 0.035)],
        fill("#0c3f6a", "M 128 352 C 122 310 160 282 200 282 C 240 282 278 310 272 352 C 252 372 148 372 128 352 Z", "skq"), fill("#1f86c0", "M 138 348 C 134 314 166 292 200 292 C 234 292 266 314 262 348 C 244 362 156 362 138 348 Z", "skq"), *[line("#8fe0ff", 3, demi(x, y, 11, -8), "skq") for x, y in ((166, 322), (200, 314), (234, 322), (183, 340), (217, 340))],
        *[fill("#fff2b8", star(x, y, r, 0.28, points=4), "bslcd") for x, y, r in ((-2, 180, 11), (402, 184, 11), (70, 84, 10), (330, 80, 10))],
    ]),
    ("Ailes de cristal", wings(
        *[one for a, l, w, s, c, k in ((118, 150, 17, "#3a1a7a", "#a86bff", "#e6d4ff"), (146, 176, 18, "#2a2a8f", "#6f8bff", "#d4deff"), (170, 172, 19, "#124a8f", "#3fa8f5", "#c9ecff"), (193, 188, 20, "#0e5f7f", "#3fd0e8", "#d0fbff"), (216, 202, 19, "#5a1f86", "#c77bff", "#f2dcff"), (238, 200, 16, "#8a1f6a", "#ff7fd0", "#ffe0f4")) for one in lame(108, 284, a, l, w, s, c, k)],
        *[fill("#2a1a5a", d, "mbska") for d in ("M 118 262 L 90 272 L 88 298 L 116 308 Z",)], fill("#c9a8ff", "M 114 268 L 95 275 L 94 295 L 113 302 Z", "mbskal"), fill(WHITE, "M 114 268 L 95 275 L 108 283 Z", "mbskal"),
        *[fill(WHITE, star(x, y, r, 0.24, points=4), "mbslcd") for x, y, r in ((-70, 214, 15), (-66, 130, 14), (4, 90, 12), (-60, 348, 13), (20, 410, 11))], *[fill(WHITE, star(x, y, r, 0.24, points=4), "mbskale") for x, y, r in ((-40, 232, 26), (6, 178, 22), (-10, 316, 22))])),
]

# Une tranche de citron, un disque, une boussole, un hublot, un vitrail : le verre de gauche.
def quartier(cx, cy, r0, r1, a, large):
    """Un quartier d'agrume, aux coins ronds."""
    at = lambda r, v: (cx + r * math.cos(math.radians(a + v)), cy + r * math.sin(math.radians(a + v)))
    return souple([at(r0, 0), at(r1 * 0.72, -large), at(r1 * 0.95, -large * 0.9), at(r1, 0), at(r1 * 0.95, large * 0.9), at(r1 * 0.72, large)], True)


NUIT_BOREALE = "M 78 206 C 118 190 168 190 200 200 C 232 190 282 190 322 206 C 334 224 332 262 316 284 C 292 302 244 300 222 282 C 212 272 206 268 200 268 C 194 268 188 272 178 282 C 156 300 108 302 84 284 C 68 262 66 224 78 206 Z"


def rideau(points, haut, flags="l"):
    """Un rideau d'aurore : une ligne souple, et la lumière qui en monte."""
    return souple(points + [(x, y - haut * (0.8 + 0.3 * math.sin(i * 1.7))) for i, (x, y) in enumerate(points)][::-1], True)


LUNETTES += [
    ("Citrons", [
        arm("#3f8f3a", 9, 232), line("#3f8f3a", 9, "M 186 244 Q 200 230 214 244"), fill("#c98a06", oval(138, 246, 57), "mv"), fill("#ffcf1f", oval(138, 246, 53.5), "mv"), fill("#fff6cf", oval(138, 246, 46), "mv"),
        *vit((138, 246), *[one for i in range(8) for one in (fill("#f5b60a", quartier(138, 246, 6, 41, i * 45, 17.5), "mv"), fill("#ffe04a", quartier(137.4, 245.2, 8.5, 38, i * 45, 14.5), "mv"))], *[line("#fff8d0", 2.2, f"M {138 + 20 * math.cos(a):.1f} {246 + 20 * math.sin(a):.1f} L {138 + 30 * math.cos(a):.1f} {246 + 30 * math.sin(a):.1f}", "mv") for a in (math.radians(i * 45 + 6) for i in range(8))], spin=0.45), fill("#fff6cf", oval(138, 246, 5.5), "mv"),
        *vit((200, 234), *[fill(c, move(path(d), t, (0, 0), (200, 236), z), "") for t, z in ((-152, 1), (-28, 1)) for c, d in (("#1f5a26", "M 0 0 C 8 -15 28 -17 40 -5 C 30 8 10 10 0 0 Z"), ("#5fc850", "M 4 -1 C 10 -11 26 -13 35 -5 C 26 3 12 5 4 -1 Z"))], tourne=5, vite=2.2),
        *vit((100, 292), *[fill(c, move(path("M 0 -9 C 5 -1 7 4 0 8 C -7 4 -5 -1 0 -9 Z"), 0, (0, 0), (100, 306), z), "m" + f) for c, z, f in (("#d99a06", 1, ""), ("#ffe86a", 0.68, "l"))], gonfle=0.14, dy=3, vite=2.6), fill(WHITE, oval(114, 214, 11, 6, -38), "mv", 0.85), eclat(172, 210, 20, "v"), eclat(296, 210, 20),
    ]),
    ("Vinyles", [
        arm("#15151c", 9, 232), line("#c3cad9", 9, "M 186 242 Q 200 232 214 242"), line("#ffffff", 3, "M 188 240 Q 200 231 212 240"), fill("#08080c", oval(138, 246, 58), "mv"), fill("#1d1e28", oval(138, 246, 55), "mv"), *[line(c, 1.6, lisse(oval(138, 246, r), 2), "mvo") for r, c in ((50, "#3a3d4e"), (45, "#2c2e3c"), (40, "#3a3d4e"), (35, "#2c2e3c"), (30, "#3a3d4e"))],
        *vit((138, 246), *[fill("#aab6ff", trace([(138, 246)] + tournant(138, 246, 54, a - 10, a + 10, 7)), "mvl", 0.3) for a in (-52, 128)], tourne=6, vite=1.1),
        *vit((138, 246), fill("#a81f4a", oval(138, 246, 24), "mv"), fill("#ff4f7f", oval(138, 246, 21.5), "mv"), fill("#ffd34f", trace([(138, 246)] + tournant(138, 246, 21.5, -30, 90, 9)), "mv"), fill("#5fd8ff", trace([(138, 246)] + tournant(138, 246, 21.5, 90, 210, 9)), "mv"), *[line("#2a0a18", 1.8, tr, "mv") for tr in (trace(tournant(138, 246, 15, -160, -110, 6), False), trace(tournant(138, 246, 15, 20, 70, 6), False))], spin=2.4), fill("#15151c", oval(138, 246, 4), "mv"),
        *[one for x, y, z, c, q in ((66, 176, 1, "#ff6f9a", 0), (332, 180, 1.1, "#5fd8ff", 1.7), (306, 150, 0.8, "#ffd34f", 3.1), (96, 146, 0.8, "#b48bff", 4.5)) for one in vit((x, y), fill(teint(c, 0.5), move(path(NOTE), 0, (0, 0), (x + 1.5, y + 1.5), z), "l"), fill(c, move(path(NOTE), 0, (0, 0), (x, y), z), "l"), dy=8, tourne=14, vite=2.6, phase=q)], eclat(176, 210, 20, "v"), eclat(300, 210, 20),
    ]),
    ("Boussoles", [
        arm("#8a5a12", 10, 230), bridge("#8a5a12", 11, 240), line("#ffdc84", 4, "M 184 238 Q 200 226 216 238"), fill("#7a4a0c", oval(138, 246, 60), "mv"), fill("#f0b43c", oval(138, 246, 56.5), "mv"), fill("#fff0b4", oval(136, 243, 50), "mv"), fill("#8a5a12", oval(138, 246, 48), "mv"), fill("#fff8e4", oval(138, 246, 45), "mv"), fill("#f0dfb8", oval(138, 246, 30), "mv"),
        *[line("#7a5a34", 4 if i % 3 == 0 else 2, f"M {138 + math.cos(a) * 43:.1f} {246 + math.sin(a) * 43:.1f} L {138 + math.cos(a) * r:.1f} {246 + math.sin(a) * r:.1f}", "mv") for i in range(12) for a, r in [(math.radians(i * 30), 33 if i % 3 == 0 else 38)]],
        *[fill(c, trace([(138, 246), (138 + 9 * math.cos(math.radians(a - 45)), 246 + 9 * math.sin(math.radians(a - 45))), (138 + 30 * math.cos(math.radians(a)), 246 + 30 * math.sin(math.radians(a)))] if c == "#c9a468" else [(138, 246), (138 + 9 * math.cos(math.radians(a + 45)), 246 + 9 * math.sin(math.radians(a + 45))), (138 + 30 * math.cos(math.radians(a)), 246 + 30 * math.sin(math.radians(a)))]), "mv") for a in (0, 90, 180, 270) for c in ("#c9a468", "#a67c3e")],
        *vit((138, 246), *vit((138, 246), fill("#5a0c14", "M 138 205 L 147.5 246 L 128.5 246 Z", "mv"), fill("#f0303c", "M 138 210 L 145 246 L 138 246 Z", "mv"), fill("#ff7a80", "M 138 210 L 138 246 L 131 246 Z", "mv"), fill("#1c2c4a", "M 138 287 L 147.5 246 L 128.5 246 Z", "mv"), fill("#e4ecfa", "M 138 282 L 145 246 L 138 246 Z", "mv"), fill("#aebfdc", "M 138 282 L 138 246 L 131 246 Z", "mv")), tourne=42, vite=1.5), fill("#7a4a0c", oval(138, 246, 7), "mv"), fill("#ffdc84", oval(137, 245, 4.6), "mv"),
        fill(WHITE, "M 106 222 C 114 208 126 203 140 203 C 128 211 116 222 110 236 C 105 232 104 228 106 222 Z", "v", 0.75), fill(WHITE, "M 230 222 C 238 208 250 203 264 203 C 252 211 240 222 234 236 C 229 232 228 228 230 222 Z", "", 0.75), eclat(180, 208, 22, "v"), eclat(304, 208, 22),
    ]),
    ("Hublots", [
        arm("#8a4a16", 11, 230), bridge("#8a4a16", 12, 242), fill("#6a3208", oval(138, 246, 62), "mv"), fill("#d9843a", oval(138, 246, 58.5), "mv"), fill("#ffc48a", oval(136, 243, 54), "mv"), fill("#b0601e", oval(138, 246, 53), "mv"), fill("#0c3f78", oval(138, 246, 46), "mv"), fill("#1f86c8", oval(138, 240, 42, 38), "mv"), fill("#5cc8f0", oval(138, 226, 32, 20), "mv", 0.8),
        *vit((138, 246), *[fill("#d8f8ff", d, "mvl", 0.28) for d in ("M 118 204 L 132 202 L 112 284 L 98 268 Z", "M 146 202 L 156 204 L 156 290 L 138 292 Z")], dx=5, tourne=3, vite=1.1),
        fill("#f0cf8a", "M 98 270 C 116 260 134 272 150 264 C 162 260 172 264 178 270 C 170 284 154 292 138 292 C 122 292 106 284 98 270 Z", "mv"),
        *[one for x, h, c, q in ((112, 30, "#1f8f5a", 0), (122, 20, "#46c878", 1.2), (164, 26, "#1f8f5a", 2.2)) for one in vit((x, 274), line(c, 5, f"M {x} 274 C {x - 7} {274 - h * 0.35} {x + 7} {274 - h * 0.7} {x} {274 - h}", "mv"), tourne=10, vite=1.9, phase=q)],
        *vit((138, 242), fill("#a8380a", "M 120 243 C 126 230 146 229 153 240 C 158 234 166 232 168 234 C 164 240 164 246 168 252 C 164 254 158 251 153 246 C 146 257 126 256 120 243 Z", "mv"), fill("#ff8a2a", "M 123 243 C 129 233 144 232 151 241 C 157 237 161 236 164 236 C 161 241 161 245 164 250 C 160 250 156 248 151 244 C 144 254 129 253 123 243 Z", "mv"), fill("#fff4e0", "M 136 234 L 142 234 C 144 240 144 246 142 252 L 136 252 C 138 246 138 240 136 234 Z", "mv"), fill(INK, oval(129, 240, 2.6), "mv"), fill(WHITE, oval(128.2, 239, 1), "mv"), dx=13, dy=4, tourne=5, vite=1.3),
        *[one for x, y, r, q in ((112, 232, 4, 0), (118, 220, 2.8, 1.1), (160, 226, 3.6, 2.3)) for one in vit((x, y), line("#e6fbff", 1.8, oval(x, y, r), "mvol"), fill(WHITE, oval(x - r * 0.3, y - r * 0.3, r * 0.3), "mvl"), dy=9, dx=1.5, vite=1.9, phase=q)],
        *[fill(c, oval(138 + d + 49.5 * math.cos(i * math.pi / 4 + 0.39), 246 + d + 49.5 * math.sin(i * math.pi / 4 + 0.39), r), "mv") for i in range(8) for c, d, r in (("#6a3208", 0, 5), ("#ffe0b8", -0.8, 3))],
        fill(WHITE, oval(116, 218, 11, 5.5, -40), "v", 0.8), fill(WHITE, oval(240, 218, 11, 5.5, -40), "", 0.8), eclat(182, 206, 22, "v"), eclat(306, 206, 22),
    ]),
    ("Vitrail", [
        arm("#15131f", 10, 228), line("#15131f", 12, "M 184 244 Q 200 232 216 244"),
        *[fill("#15131f", d, "mv") for d in ("M 192 246 C 196 206 150 176 98 184 C 70 188 58 206 66 226 C 72 244 88 250 98 252 C 78 262 74 286 92 300 C 116 318 178 312 192 246 Z",)],
        *[one for i, (c, k, d) in enumerate((("#ff4f6d", "#ffb0bc", "M 182 232 C 176 212 160 200 140 194 L 148 232 Z"), ("#ff9a2e", "#ffdca0", "M 133 192 C 118 189 106 189 97 191 L 112 226 L 142 232 Z"), ("#ffd934", "#fff4b0", "M 90 192 C 76 196 70 206 73 219 L 104 226 Z"), ("#4fd08a", "#c4f6d8", "M 76 226 C 82 238 92 243 104 246 L 140 240 L 104 232 Z"), ("#3fb8f0", "#c4ecff", "M 184 241 L 150 240 L 112 249 L 130 266 Z"), ("#7a6bff", "#d4ceff", "M 182 250 L 136 268 L 152 300 C 168 290 178 272 182 250 Z"), ("#e05fe0", "#f8ccf8", "M 130 271 L 145 303 C 128 309 110 306 98 297 Z"), ("#ff7fb0", "#ffd6e6", "M 107 254 L 125 269 L 94 290 C 84 278 88 262 107 254 Z")))
          for one in [fill(c, d, "mvl"), *vit((138, 246), fill(k, move(path(d), 0, (sum(path(d)[0::2]) / len(path(d)[0::2]), sum(path(d)[1::2]) / len(path(d)[1::2])), size=0.56), "mvlc", 0.85), dx=2.4, dy=1.6, vite=1.6, phase=i * 0.8)]],
        *vit((200, 238), fill("#15131f", "M 200 222 L 213 241 L 200 262 L 187 241 Z"), fill("#ffcf4a", "M 200 229 L 208 241 L 200 255 L 192 241 Z", "l"), fill("#fff6d0", "M 200 229 L 200 241 L 192 241 Z", "l"), gonfle=0.06, vite=2.4),
        *[line("#15131f", 4.5, "M 196 224 C 194 206 186 196 176 192", "m"), fill("#ffcf4a", oval(175, 191, 5), "m")], eclat(150, 206, 22, "v"), eclat(274, 206, 22), eclat(110, 288, 18, "v"), eclat(292, 288, 18),
    ]),
    ("Aurore boréale", [
        arm("#2a2f52", 13, 228), fill("#0a0d24", NUIT_BOREALE), fill("#10204f", move(path(NUIT_BOREALE), 0, (200, 245), size=0.95)), fill("#1d3f7a", "M 84 262 C 130 246 270 246 316 262 C 306 284 290 291 268 290 C 240 290 226 276 212 264 C 204 258 196 258 188 264 C 174 276 160 290 132 290 C 110 291 94 284 84 262 Z", "", 0.9),
        *[fill(c, star(x, y, r, 0.3, points=4), "lc") for x, y, r, c in ((96, 212, 6, WHITE), (126, 204, 4.4, "#c9e8ff"), (158, 212, 5, WHITE), (238, 206, 5, "#ffe4f6"), (270, 212, 4.4, WHITE), (304, 214, 6, "#c9e8ff"), (200, 212, 4.4, WHITE))],
        *[one for p, h, c, a, q, d in (([(88, 258), (112, 244), (140, 256), (172, 240), (204, 250), (236, 238), (270, 254), (312, 242)], 34, "#1fd88a", 0.5, 0, 6), ([(92, 252), (118, 238), (146, 249), (176, 233), (206, 243), (238, 231), (272, 246), (308, 236)], 22, "#6dffb8", 0.62, 0.9, 7), ([(98, 240), (128, 226), (158, 236), (190, 222), (222, 232), (252, 220), (284, 232), (304, 226)], 15, "#b06bff", 0.6, 2, -6), ([(104, 234), (134, 220), (164, 229), (196, 216), (226, 225), (256, 214), (290, 226)], 9, "#ff7ad8", 0.7, 3, -7)) for one in vit((200, 246), fill(c, rideau(p, h), "l", a), dx=d, gonfle=0.014, tourne=1.4, vite=1.3, phase=q)],
        *[line("#d8fff0", 2.6, f"M {x} {y} L {x + 1} {y - h}", "lc") for x, y, h in ((116, 240, 22), (150, 248, 24), (176, 238, 22), (236, 236, 22), (262, 246, 24), (292, 244, 20))],
        fill("#0a1030", "M 86 272 L 104 256 L 116 266 L 136 246 L 156 268 L 168 260 L 184 268 C 170 282 156 291 132 291 C 110 292 94 286 86 272 Z"), fill("#0a1030", "M 314 272 L 300 258 L 286 268 L 264 248 L 244 268 L 230 260 L 216 268 C 230 282 244 291 268 291 C 290 292 306 286 314 272 Z"), *[fill("#dff0ff", d) for d in ("M 136 246 L 143 254 L 137 253 L 132 257 L 129 253 Z", "M 264 248 L 271 255 L 265 254 L 260 258 L 257 254 Z")],
        line("#7f8fd8", 5, NUIT_BOREALE, "o"), line("#e6ecff", 2, "M 84 206 C 122 194 166 194 200 203 C 234 194 278 194 316 206"),
        *vit((200, 246), fill(WHITE, "M 112 202 L 128 199 L 104 286 L 92 280 Z", "", 0.16), fill(WHITE, "M 136 198 L 142 198 L 120 289 L 113 288 Z", "", 0.13), dx=16, vite=0.9), eclat(300, 206, 24), eclat(98, 276, 18),
    ]),
]

# Un flocon, une roue dentée : dessinés autour de (0, 0).
def flocon(r, color, width):
    return [line(color, width, move(path(d), i * 60), "") for i in range(6) for d in (f"M 0 0 L 0 {-r}", f"M 0 {-r * 0.56} L {r * 0.26} {-r * 0.84}", f"M 0 {-r * 0.56} L {-r * 0.26} {-r * 0.84}")]


def roue(x, y, r, dents, creux=0.8, turn=0):
    """Une roue dentée, aux dents carrées."""
    p = []
    for i in range(dents):
        for q, v in ((r * creux, 0.02), (r, 0.16), (r, 0.44), (r * creux, 0.58)):
            a = math.radians(turn) + (i + v) / dents * math.tau
            p.append((x + q * math.cos(a), y + q * math.sin(a)))
    return trace(p)


def spire(r0, r1, tours, large, turn=0, n=20, cx=0, cy=0):
    """Un bras de galaxie, qui s'affine."""
    return fuseau([(cx + (r0 + (r1 - r0) * k) * math.cos(k * tours * math.tau + turn), cy + (r0 + (r1 - r0) * k) * math.sin(k * tours * math.tau + turn)) for k in (i / n for i in range(n + 1))], lambda k: large * (1 - 0.85 * k) + 0.4)


YEUX += [
    ("Flocons", [fill(NOIR, oval(0, 0, 47)), fill("#1f5fc0", oval(0, 0, 41)), fill("#5fb4f5", oval(0, 6, 35, 33)), fill("#bfe8ff", oval(0, 15, 25, 21)), *vit((0, 0), *flocon(32, "#1c4fa8", 9), *flocon(31, WHITE, 5), spin=0.55), fill("#1c4fa8", oval(0, 0, 10), "pg"), fill(WHITE, oval(-3, -3, 4), "pg"), fill(WHITE, oval(-20, -22, 8, 6, -35)), *[one for x, y, q in ((20, -24, 0), (-26, 14, 2), (24, 20, 4)) for one in vit((x, y), fill(WHITE, oval(x, y, 3)), dy=5, dx=2, vite=1.9, phase=q)]]),
    ("Soleils", [*vit((0, 0), *[fill(c, move(path(f"M {-w} -36 L 0 {-h} L {w} -36 Z"), i * 30)) for c, w, hh in ((NOIR, 14, 66), ("#ff8a1c", 8, 56)) for i in range(12) for h in [hh - 7 * (i % 2)]], spin=0.5), fill(NOIR, oval(0, 0, 43)), fill("#ff9a1c", oval(0, 0, 37)), *vit((0, 0), fill("#ffc93a", oval(0, 0, 31)), gonfle=0.06, vite=3), fill("#fff2b0", oval(0, 0, 21), "p"), fill("#7a2a08", oval(0, 0, 13), "pg"), fill(WHITE, oval(-5, -5, 4.6), "p"), fill(WHITE, oval(-19, -19, 7, 5, -35))]),
    ("Engrenages", [fill(NOIR, oval(0, 0, 48)), fill("#4a2c14", oval(0, 0, 42)), *vit((-12, 8), fill("#2a1608", roue(-12, 8, 29, 10, 0.78)), fill("#d9963c", roue(-12, 8, 25.5, 10, 0.78)), fill("#8a5420", oval(-12, 8, 13.5)), *[line("#d9963c", 5, f"M {-12 + 13 * math.cos(a):.1f} {8 + 13 * math.sin(a):.1f} L {-12 - 13 * math.cos(a):.1f} {8 - 13 * math.sin(a):.1f}") for a in (0, math.pi / 3, math.pi * 2 / 3)], spin=0.9),
        *vit((21, -18), fill("#2a1608", roue(21, -18, 19, 7, 0.74, 12)), fill("#c3cad9", roue(21, -18, 16, 7, 0.74, 12)), fill("#6b7388", oval(21, -18, 7.5)), spin=-1.2857), *vit((23, 20), fill("#2a1608", roue(23, 20, 13.5, 6, 0.72)), fill("#ffdc84", roue(23, 20, 11, 6, 0.72)), fill("#8a5420", oval(23, 20, 4.4)), spin=-1.5), fill(NOIR, oval(0, 0, 15), "pg"), fill("#ff5a3a", oval(0, 0, 10.5), "pg"), fill("#ffd0b0", oval(-3.5, -3.5, 3.6), "pgc"), fill(WHITE, oval(-22, -24, 8, 5, -38))]),
    ("Saturnes", [fill(NOIR, oval(0, 0, 47)), fill("#1c1450", oval(0, 0, 41)), *[fill(WHITE, oval(x, y, r), "c") for x, y, r in ((-28, -12, 1.8), (26, 18, 1.8), (-14, 29, 1.5), (12, -32, 1.8), (-20, -26, 1.4), (30, -10, 1.4))],
        *vit((0, 0), *[line(c, w, demi(0, 0, 33, 10, -18), "p") for c, w in (("#7a5adf", 7), ("#d8c4ff", 3.4))], fill("#c9641c", oval(0, 0, 21), "p"), fill("#ffb04a", oval(-1, -1.5, 18.6), "p"), line("#e0822c", 4.6, "M -18 -3 C -8 3 8 3 18 -8", "p"), line("#ffe0a4", 3.6, "M -16 -10 C -6 -4 8 -5 15 -13", "p"), fill(WHITE, oval(-8, -10, 4.6, 3.2, -30), "p"), *[line(c, w, demi(0, 0, 33, -10, -18), "p") for c, w in (("#7a5adf", 8), ("#d8c4ff", 4))], tourne=9, vite=1.5),
        *vit((0, 0), fill("#8fe8ff", oval(0, -35, 4.4)), fill(WHITE, oval(-1, -36, 1.6)), spin=1.1)]),
    ("Océans", [fill(NOIR, oval(0, 0, 47)), fill("#8fdcff", oval(0, 0, 41)), fill("#fff0a8", oval(13, -19, 9)), fill(WHITE, "M -30 -14 C -29 -21 -22 -22 -19 -18 C -16 -23 -8 -21 -8 -15 Z", "", 0.95),
        fill("#0f5fa8", "M -41 2 C -30 -4 30 -4 41 2 C 40 24 24 41 0 41 C -24 41 -40 24 -41 2 Z"), *vit((0, 8), fill("#1f8fd8", "M -35 11 C -28 1 -20 1 -13 8 C -6 1 4 1 10 8 C 17 1 28 2 35 11 C 30 26 16 35 0 35 C -16 35 -30 26 -35 11 Z"), line(WHITE, 3.4, "M -34 10 C -28 1 -20 1 -13 8 C -6 1 4 1 10 8 C 17 1 28 2 34 10"), dx=4, dy=2, vite=2.1), *vit((0, 20), fill("#4fc8f0", "M -28 24 C -20 15 -12 16 -6 22 C 2 15 12 16 17 22 C 21 17 25 18 27 22 C 20 32 10 36 0 36 C -10 36 -22 32 -28 24 Z"), line("#e0fbff", 3, "M -26 24 C -20 15 -12 16 -6 22 C 2 15 12 16 17 22 C 21 17 25 18 26 22"), dx=-4, dy=2, vite=2.1, phase=1.3),
        fill(NUIT, oval(0, 0, 14), "pg"), fill(WHITE, oval(-5, -5, 5), "p"), fill(WHITE, oval(-22, -24, 7, 5, -38)), fill(WHITE, star(24, -28, 11, 0.28, points=4), "c")]),
    ("Galaxies", [fill(NOIR, oval(0, 0, 48)), fill("#140a3c", oval(0, 0, 43)), fill("#3a1c8f", oval(0, 0, 36)), *vit((0, 0), *[fill(c, spire(5, r, 0.82, w, a + d)) for c, r, w, d in (("#8a3fe0", 40, 11, 0), ("#ff6ad8", 38, 7, 0.16), ("#ffd6f6", 34, 3, 0.24)) for a in (0, math.pi)], *[fill(c, oval(r * math.cos(a), r * math.sin(a), q)) for r, a, q, c in ((27, 1.2, 2, WHITE), (33, 2.5, 1.7, "#9fe8ff"), (24, 4.4, 2.2, "#ffe9a8"), (35, 5.6, 1.8, WHITE), (30, 3.6, 1.5, "#9fe8ff"), (18, 0.1, 1.6, WHITE))], spin=1.15),
        *vit((0, 0), fill("#ffb0f0", oval(0, 0, 14), "pg", 0.7), fill("#fff6e0", oval(0, 0, 9.5), "pg"), gonfle=0.14, vite=3), fill(WHITE, star(0, 0, 17, 0.2, points=4), "pgc"), fill(WHITE, star(25, -25, 12, 0.26, points=4), "c"), fill("#9fe8ff", star(-27, 23, 8, 0.28, points=4), "c")]),
]

# Ce que les nouvelles bouches tiennent, en volume.
GLACE = vit((0, 4), tube("#e8c48a", (-2, 4, -6, 5), (14, 8, 12, 5.4), (26, 12, 20, 5.4), gloss=0.2), tube("#ff5a86", (22, 11, 19, 12), (26, 12.5, 21, 15.5), (44, 19, 30, 16)), tube("#ffb52e", (44, 19, 30, 16.1), (62, 26, 39, 16)), tube("#4fd0c8", (62, 26, 39, 16.1), (78, 32, 47, 15), (86, 35, 51, 11), (90, 36.5, 53, 4), gloss=0.8), tube("#fff0f4", (34, 4, 38, 2.6), (54, 11, 47, 2.6), flags="l"), tourne=5, vite=2)
GLACE += [*vit((68, 54), boule("#4fd0c8", 68, 52, 44, 4, 5.6, 4, gloss=1), dy=8, gonfle=0.12, vite=2.3), *vit((46, 42), boule("#ffb52e", 46, 42, 36, 3.2, 4.4, 3.2, gloss=1), dy=6, gonfle=0.12, vite=1.9, phase=2)]
HARMONICA = [*vit((0, 4), plaque("#b0283c", 4, 34, box(-58, -5, 116, 18, 5), gloss=0.5), *[plaque(c, 2, 37, box(-60, y, 120, h, 5), gloss=1) for c, y, h in (("#dfe5f0", -16, 13), ("#c9d1e0", 12, 13))], *[plaque("#3a0c16", 33, 35, box(-52 + i * 11.8, -0.5, 8, 9, 1.5), gloss=0) for i in range(9)], *[boule("#8d97ab", s * 53, y, 37, 2.6, gloss=1) for s in (-1, 1) for y in (-9.5, 18.5)], plaque("#8d97ab", 36, 38, box(-26, -11.6, 52, 4.4, 2), gloss=1), dx=11, tourne=2, vite=4.2),
             *[p for x, y, z, c, q in ((104, -14, 30, "#ffd34f", 0), (-108, -18, 26, "#5fd8ff", 1.8), (126, -48, 22, "#ff7fb0", 3.4)) for p in vit((x, y), plaque(c, z - 2, z + 2, move(path(NOTE), 0, (0, 0), (x, y), 0.95), gloss=0.7), dy=9, tourne=14, vite=2.7, phase=q)]]


def biais(pieces, tour_=40):
    """Un objet tenu droit devant la bouche, tourné sur le côté : de face, on voit sa longueur."""
    c, q = math.cos(math.radians(tour_)), math.sin(math.radians(tour_))
    un = lambda x, y, z: (x * c + z * q, y, z * c - x * q)
    out = []
    for forme, f, color, g, d, *vie in pieces:
        d = [v for i in range(0, len(d), 4) for v in (*un(*d[i:i + 3]), d[i + 3])] if forme == "tube" else [*un(*d[:3]), *(un(*d[3:6]) if forme == "tour" else d[3:6]), *d[6:]]
        out.append([forme, f, color, g, d, *vie])
    return out


CONFETTIS = ((58, -26, 64, "#ffd34f", 0), (14, -34, 60, "#ff7fb0", 1.5), (88, 40, 60, "#5fd8ff", 2.6), (24, 40, 62, "#8cf07a", 4), (100, -20, 66, "#b48bff", 5))
SERPENTIN = [*vit((0, 4), *biais([tour_de("#fff4dc", (0, 5, 0), (0, 0.05, 1), (0, 4), (14, 6.5), (18, 6.5), (18, 0), gloss=0.5), *[tour_de(("#ff4f7f", "#ffd34f", "#3fb8f0")[i % 3], (0, 5 + 1.1 * i, 16 + 10 * i), (0, 0.11, 1), (0, 8 + 0.3 * i), (10.2, 8.3 + 0.3 * i), gloss=0.5) for i in range(7)],
    tube("#8f5bff", *[(0, 11 - 15 * (1 - k * 0.8) * math.cos(k * 11), 92 + 19 * (1 - k * 0.8) * math.sin(k * 11), 7.5) for k in (i / 22 for i in range(23))], gloss=0.5)], 52), gonfle=0.11, vite=5.5),
    *[p for x, y, z, c, q in CONFETTIS for p in vit((x, y), boule(c, x, y, z, 4.4, 2.8, 4.4, q * 40, gloss=0.6), dy=8, dx=3, tourne=60, vite=3, phase=q)]]
TENUS = {"Glace à l'eau": GLACE, "Harmonica": HARMONICA, "Langue de fête": SERPENTIN}


def neon(haut, bas, coeur, w=38):
    """Des lèvres en tubes de néon : un halo, le tube, et son cœur blanc."""
    h = f"M {-w} 0 C {-0.62 * w} -9 {-0.34 * w} -19 {-0.18 * w} -18 C {-0.08 * w} -17 -2 -11 0 -11 C 2 -11 {0.08 * w} -17 {0.18 * w} -18 C {0.34 * w} -19 {0.62 * w} -9 {w} 0"
    b = f"M {-w} 0 C {-0.62 * w} 16 {-0.3 * w} 23 0 23 C {0.3 * w} 23 {0.62 * w} 16 {w} 0"
    f = lambda c, l, d, fl, a: [fl, c, a, l, path(d)]
    return [f(haut, 20, h, "ulh", 0.22), f(bas, 20, b, "uli", 0.22), f(haut, 20, h, "ulhc", 0.2), f(bas, 20, b, "ulic", 0.2), line("#17141f", 4, f"M {-0.8 * w} 0 Q 0 7 {0.8 * w} 0", "r"), f(haut, 8, h, "lh", 1), f(bas, 8, b, "li", 1), f(coeur, 3, h, "lh", 1), f(coeur, 3, b, "li", 1)]


BOUCHES += [
    ("Glace à l'eau", [30, 0.6, 0.6, 0], "", a_plat(GLACE)),
    ("Harmonica", [24, 0, 0, 0], "blank", a_plat(HARMONICA)),
    ("Langue de fête", [16, 0, 0, 0], "blank", a_plat(SERPENTIN)),
    ("Sourire néon", [30, 0.5, 0, 0], "blank", [*neon("#ff3fa8", "#25d8ff", WHITE), *vit((46, -16), fill("#ff9ad8", star(46, -18, 12, 0.24, points=4), "lc"), tourne=20, gonfle=0.25, vite=2.6), *vit((-48, 16), fill("#a8f2ff", star(-48, 18, 9, 0.26, points=4), "lc"), tourne=20, gonfle=0.25, vite=2.2, phase=2)]),
    # Ils coulent sans fin : voir `JETS`.
    ("Souffle de glace", [22, 0.2, 0, 0.5], "", []),
    ("Souffle d'étoiles", [22, 0.2, 0, 0.5], "", []),
]

# --- Nouvelles matières -----------------------------------------------------------------------
def large_a(y):
    """La demi-largeur du corps à cette hauteur, crâne compris."""
    return bord(y) if y > 236 else 143 * (1 - 0.27 * ((236 - y) / 86) ** 1.6)


def enroule(d, x, y):
    """Un motif dessiné autour de (0, 0), posé à `x` degrés du milieu et collé au corps : il
    s'amincit vers le bord, et garde sa largeur quand la flamme tourne."""
    d = lisse(d, 2)
    return [v for i in range(0, len(d), 2) for v in (200 + large_a(y + d[i + 1]) * 1.13 * math.sin(math.radians(max(-90, min(90, x + d[i] * 0.4)))), y + d[i + 1])]


def alveoles():
    """Les alvéoles d'une ruche : certaines pleines d'un miel qui luit."""
    out = []
    hexa = lambda q: trace([(q * 1.18 * math.sin(math.radians(60 * i)), -q * math.cos(math.radians(60 * i))) for i in range(6)])
    for r, y in enumerate(range(150, 362, 21)):
        for k in range(-7, 8):
            a = k * 11.25 * 1.0 + (5.625 if r % 2 else 0)
            if abs(a) > 86:
                continue
            plein_ = (r * 5 + k * 3) % 4 == 0
            X = enroule([0, 0, 0, 0, 0, 0, 0, 0], a, y)[0]
            out += [fill("#a8620c" if plein_ else "#b87410", enroule(hexa(13.2), a, y)), fill("#ffb61e" if plein_ else "#e0940f", enroule(hexa(10.8), a, y))]
            if plein_:
                out += vit((X, y), fill("#ffdc6a", enroule(hexa(6.8), a, y), "lc"), gonfle=0.1, vite=2, phase=r + k)
    return out


def abeille(x, y, z=1.0, flip=False):
    """Une petite abeille, autour de son milieu."""
    return pose([fill("#e6f6ff", oval(-3, -11, 6, 9, -24), "", 0.9), fill("#e6f6ff", oval(7, -11, 6, 9, 24), "", 0.9), fill("#2a1a0a", oval(0, 0, 14.5, 10.5)), fill("#ffcf2e", oval(0.4, 0, 12, 8.4)), fill("#2a1a0a", box(-4.5, -8, 4, 16, 1.5)), fill("#2a1a0a", box(3, -7.6, 4, 15.2, 1.5)), fill("#2a1a0a", oval(-9.5, -2, 1.9)), line("#2a1a0a", 1.8, "M -11 -6 C -14 -10 -16 -11 -19 -10")], x, y, z, flip=flip)


def fente(points, large=3.4, q=0):
    """Une fêlure réparée à l'or : son ombre, l'or, et une lueur qui passe."""
    d = trace(points, False)
    return [line("#0a1430", large + 4, d), line("#d98f16", large + 1.2, d), line("#ffe08a", large * 0.55, d), *vit(points[len(points) // 2], line("#fff8d8", large * 0.8, d, "lc"), vite=2, phase=q, gonfle=0.0)]


def ecailles_dragon():
    """Des rangs d'écailles, du vert profond à l'or, où passe un reflet."""
    out = []
    tons = [("#0a4038", "#168a6a", "#5fe0a8"), ("#0a4a44", "#1a9c84", "#7ff0cc"), ("#0c4450", "#1c90a0", "#8ae8f4")]
    for r, y in list(enumerate(range(150, 364, 18)))[::-1]:
        for k in range(-7, 8):
            a = k * 12 + (6 if r % 2 else 0)
            if abs(a) > 88:
                continue
            nuit, corps, clair = tons[(r + k) % 3]
            if (r * 3 + k) % 7 == 0:
                nuit, corps, clair = "#7a4a08", "#e8a82c", "#fff0b0"
            ec = lambda q: enroule([v * q for v in path("M -16 -11 C -17 2 -10 11 0 17 C 10 11 17 2 16 -11 C 9 -15 -9 -15 -16 -11 Z")], a, y)
            out += [fill(nuit, ec(1)), fill(corps, ec(0.84)), *vit((enroule([0] * 8, a, y)[0], y), fill(clair, enroule(path("M -10 -8 C -10 0 -7 5 -1 9 C -3 2 -2 -5 2 -9 C -2 -11 -8 -10 -10 -8 Z"), a, y), "lc"), gonfle=0.06, vite=2.2, phase=(r * 0.55 + k * 0.5) % 6.28)]
    return out


def arc_electrique(points, large, color, coeur, q, vite=5):
    """Un arc électrique qui tremble et s'éteint par instants."""
    d = trace(points, False)
    m = points[len(points) // 2]
    return vit(m, ["lc", color, 0.3, large * 3.4, d], line(color, large, d, "lc"), line(coeur, large * 0.42, d, "lc"), dx=2.4, dy=2, gonfle=0.03, tourne=2.5, vite=vite, phase=q)


def tourbillon(cx, cy, r, tons, sens=1, tours=1.5):
    """Un tourbillon de coups de pinceau."""
    return vit((cx, cy), *[line(c, w, souple([(cx + r * (1 - 0.86 * k) * math.cos(a + sens * k * tours * math.tau), cy + r * (1 - 0.86 * k) * math.sin(a + sens * k * tours * math.tau)) for k in (i / 14 for i in range(15))])) for i, (c, w) in enumerate(tons) for a in [i * math.tau / len(tons)]], spin=-0.5 * sens)


MATIERES += [
    ("Miel", [
        *alveoles(),
        *[one for x, h, w, q in ((112, 40, 13, 0), (148, 26, 11, 1.2), (186, 34, 13, 2.3), (226, 22, 11, 3.5), (258, 42, 13, 4.4), (292, 28, 11, 5.5)) for y in [132 + 100 * (1 - math.sqrt(1 - ((x - 200) / 143) ** 2)) + 12] for one in vit((x, y), fill("#d9820a", f"M {x - w} {y} C {x - w * 0.9} {y + h * 0.5} {x - w * 0.8} {y + h} {x} {y + h + 4} C {x + w * 0.8} {y + h} {x + w * 0.9} {y + h * 0.5} {x + w} {y} Z"), fill("#ffc43a", f"M {x - w * 0.7} {y} C {x - w * 0.62} {y + h * 0.5} {x - w * 0.52} {y + h * 0.92} {x} {y + h - 1} C {x + w * 0.52} {y + h * 0.92} {x + w * 0.62} {y + h * 0.5} {x + w * 0.7} {y} Z"), fill("#fff2b8", oval(x - w * 0.24, y + h * 0.66, w * 0.18, h * 0.16)), gonfle=0.1, dy=3, vite=1.6, phase=q)],
        *vit((92, 318), *abeille(98, 316, 1.05), dx=8, dy=7, tourne=10, vite=2.3), *vit((300, 306), *abeille(298, 306, 0.95, True), dx=-8, dy=8, tourne=10, vite=2, phase=1.8), *vit((246, 184), *abeille(200, 168, 0.8), dx=11, dy=4, tourne=8, vite=1.7, phase=3),
        fill("#fff6d0", SHEEN, "l", 0.35), spark(128, 196, 11), spark(282, 340, 12),
    ]),
    ("Kintsugi", [
        fill("#2c4f96", SHEEN, "", 0.6), fill("#122450", "M 74 300 C 110 344 290 344 326 300 C 312 346 272 367 200 367 C 128 367 88 346 74 300 Z", "", 0.6),
        *[one for p, w, q in (([(150, 140), (162, 164), (150, 182), (166, 200)], 4.2, 0), ([(162, 164), (184, 176), (200, 172), (214, 190)], 2.8, 0.8), ([(252, 142), (244, 160), (262, 174), (256, 192)], 3.6, 1.5), ([(262, 174), (288, 176), (304, 190), (322, 220)], 3.2, 2.1), ([(66, 240), (84, 262), (74, 288), (96, 306), (92, 330)], 4.2, 2.8), ([(96, 306), (122, 304), (136, 322), (160, 318)], 3, 3.4), ([(136, 322), (134, 344), (152, 360)], 3.2, 3.9), ([(332, 262), (312, 276), (320, 298), (296, 312), (302, 334)], 4.2, 4.4), ([(296, 312), (272, 306), (260, 326), (238, 322)], 3, 5), ([(260, 326), (264, 346), (244, 362)], 3.2, 5.6), ([(88, 196), (106, 182), (118, 160)], 3, 0.5)) for one in fente(p, w, q)],
        *[line("#8fb4f0", 2.4, d) for d in ("M 128 331 C 138 328 144 334 154 331", "M 272 331 C 262 328 256 334 246 331", "M 188 158 C 172 156 164 166 150 162", "M 212 158 C 228 156 236 168 250 164")], *[one for x, y, r in ((116, 332, 12), (286, 330, 13), (200, 158, 12), (300, 200, 9), (100, 204, 9)) for one in flower(x, y, r, "#8fb4f0", "#e6f0ff", x)],
        eclat(162, 164, 24), eclat(296, 312, 26), eclat(96, 306, 24), eclat(262, 174, 20), spark(136, 322, 10, "#fff2b8"), spark(260, 326, 10, "#fff2b8"), spark(304, 190, 9, "#fff2b8"),
    ]),
    ("Écailles de dragon", [*ecailles_dragon(), eclat(122, 186, 22), eclat(290, 318, 22)]),
    ("Plasma", [
        *vit((200, 250), fill("#7a2fff", oval(200, 250, 128, 104), "l", 0.3), fill("#c95bff", oval(200, 256, 92, 76), "lc", 0.26), gonfle=0.04, vite=2.4),
        *[one for p, w, c, k, q in (([(200, 250), (178, 222), (186, 198), (160, 182), (156, 150)], 4.2, "#c97bff", "#fff0ff", 0), ([(160, 182), (134, 186), (118, 170)], 3, "#c97bff", "#fff0ff", 0.4), ([(200, 250), (226, 214), (218, 190), (250, 172), (252, 148)], 4.2, "#5fd0ff", "#f0fdff", 1.3), ([(250, 172), (278, 182), (294, 168)], 3, "#5fd0ff", "#f0fdff", 1.8), ([(200, 250), (158, 262), (132, 250), (104, 272), (68, 264)], 4.2, "#5fd0ff", "#f0fdff", 2.4), ([(104, 272), (98, 298), (76, 306)], 3, "#5fd0ff", "#f0fdff", 2.9), ([(200, 250), (244, 264), (268, 250), (296, 274), (332, 262)], 4.2, "#ff7ae0", "#fff0fb", 3.4), ([(296, 274), (304, 300), (322, 302)], 3, "#ff7ae0", "#fff0fb", 3.9),
            ([(200, 250), (184, 292), (160, 302), (154, 334), (126, 344)], 4.2, "#ff7ae0", "#fff0fb", 4.5), ([(154, 334), (168, 356)], 3, "#ff7ae0", "#fff0fb", 5), ([(200, 250), (218, 292), (244, 304), (246, 336), (276, 342)], 4.2, "#c97bff", "#fff0ff", 5.5), ([(246, 336), (232, 358)], 3, "#c97bff", "#fff0ff", 6)) for one in arc_electrique(p, w, c, k, q)],
        *vit((200, 250), fill("#ffffff", oval(200, 250, 15), "lc", 0.5), gonfle=0.25, vite=6), *[fill(c, oval(x, y, r), "ld") for x, y, r, c in ((112, 210, 4, "#9fe8ff"), (290, 220, 4, "#ffb0f0"), (96, 334, 3.6, "#e0b0ff"), (306, 330, 4, "#9fe8ff"), (200, 156, 3.6, WHITE), (206, 348, 4, "#ffb0f0"))], spark(156, 150, 13), spark(252, 148, 13), spark(74, 272, 11), spark(326, 268, 11), fill(WHITE, SHEEN, "l", 0.25),
    ]),
    ("Nuit étoilée", [
        *[line(c, w, d) for c, w, d in (("#3f74c8", 7, "M 70 232 C 110 206 150 232 196 214 C 240 196 288 222 330 204"), ("#6fa4e8", 4.5, "M 72 246 C 112 220 152 246 198 228 C 244 210 290 236 332 220"), ("#3f74c8", 6, "M 74 280 C 116 262 160 286 204 270 C 246 256 290 276 328 258"), ("#9cc6f4", 3.4, "M 88 192 C 110 186 120 192 134 186"), ("#9cc6f4", 3.4, "M 268 186 C 284 190 296 190 310 200"))],
        *tourbillon(166, 176, 30, (("#8fc0f4", 5), ("#e8f2ff", 3.6), ("#4f84d8", 6), ("#c4def8", 3.6))), *tourbillon(238, 172, 22, (("#8fc0f4", 4.4), ("#e8f2ff", 3.2), ("#4f84d8", 5)), -1),
        *[one for x, y, r, q in ((294, 186, 17, 0), (108, 206, 12, 1), (80, 246, 9, 2), (312, 244, 11, 3), (207, 132, 7, 4)) for one in (*vit((x, y), fill("#ffd34f", oval(x, y, r * 1.35), "l", 0.35), fill("#ffe48a", star(x, y, r * 1.35, 0.6, points=8), "l", 0.75), spin=0.5), *vit((x, y), fill("#ffc22e", oval(x, y, r * 0.72), "l"), fill("#fff8d8", oval(x, y, r * 0.42), "l"), gonfle=0.12, vite=2.6, phase=q))],
        fill("#16305f", "M 70 306 C 104 286 140 306 176 296 C 216 284 256 306 292 292 C 308 286 320 290 328 294 C 320 342 282 367 200 367 C 118 367 78 342 70 306 Z"), fill("#1f4a78", "M 78 322 C 116 306 160 322 204 314 C 250 306 290 320 322 312 C 310 348 268 367 200 367 C 132 367 90 350 78 322 Z"),
        *[one for x, y, w, h in ((150, 334, 18, 14), (178, 340, 20, 16), (214, 336, 18, 16), (244, 342, 20, 14), (274, 332, 17, 13)) for one in (fill("#0c1c40", trace([(x - w / 2 - 2, y), (x, y - 12), (x + w / 2 + 2, y)])), fill("#2a5a94", box(x - w / 2, y - 1, w, h, 1.5)), fill("#ffd34f", box(x - 5, y + 3, 4.6, 5.4, 1), "lc"), fill("#ffd34f", box(x + 1.6, y + 3, 4.6, 5.4, 1), "lc"))], fill("#0c1c40", trace([(209, 326), (213, 300), (217, 326)])),
        *vit((112, 356), fill("#0a2a1c", "M 92 352 C 84 318 92 288 104 262 C 108 274 116 282 118 298 C 126 320 124 342 116 360 C 106 360 98 358 92 352 Z"), fill("#155034", "M 97 346 C 91 320 97 294 105 274 C 108 284 113 290 114 302 C 120 320 118 338 112 354 C 106 354 101 351 97 346 Z"), *[line("#3f9a5c", 2.6, d) for d in ("M 104 276 C 98 300 98 326 104 352", "M 110 290 C 112 312 112 334 110 354")], tourne=2.4, vite=1.5),
    ]),
    ("Hologramme", [
        *[one for i, (c, d) in enumerate((("#ff8fe8", "M 78 212 C 112 168 160 190 204 160 C 240 138 276 152 300 178 C 262 176 232 196 196 204 C 152 214 112 214 78 212 Z"), ("#7fe8ff", "M 62 246 C 104 218 160 234 206 212 C 252 190 296 196 322 212 C 330 226 332 240 330 250 C 284 232 240 248 196 256 C 146 266 104 262 62 246 Z"), ("#fff08f", "M 68 286 C 112 266 160 284 206 264 C 250 246 300 256 334 270 C 330 290 326 302 320 312 C 276 292 238 304 196 310 C 150 318 104 312 74 306 Z"), ("#a8ffc4", "M 88 330 C 130 318 164 334 206 318 C 246 304 284 314 308 328 C 290 350 258 364 220 367 C 168 368 120 360 88 330 Z"))) for one in vit((200, 246), fill(c, d, "l", 0.62), dx=9, dy=5, tourne=2, vite=1.25, phase=i * 1.3)],
        *[one for i, (c, d) in enumerate((("#b48bff", "M 92 200 C 130 196 166 210 210 186 C 246 168 280 172 306 192 C 268 190 236 212 200 222 C 156 232 118 224 92 200 Z"), ("#ffb08f", "M 66 268 C 110 252 156 272 204 246 C 248 226 296 236 332 252 C 288 256 244 274 200 282 C 152 290 104 290 66 268 Z"))) for one in vit((200, 246), fill(c, d, "l", 0.5), dx=-10, dy=-4, tourne=2, vite=1.05, phase=i * 2)],
        *[["l", WHITE, 0.55, 1.5, trace([(200 - w * math.cos(i * math.pi / 12), y) for i in range(13)], False)] for y in range(152, 364, 14) for w in [large_a(y) - 1]],
        *vit((200, 246), fill(WHITE, "M 132 150 L 158 142 L 118 358 L 98 342 Z", "l", 0.42), fill(WHITE, "M 176 138 L 184 137 L 144 364 L 136 362 Z", "l", 0.36), dx=34, vite=0.9),
        *[spark(x, y, r) for x, y, r in ((116, 190, 15), (286, 172, 13), (306, 300, 14), (104, 320, 12), (204, 346, 11), (200, 154, 10), (78, 250, 10))], eclat(150, 164, 26), eclat(262, 330, 26),
    ]),
]

# --- Nouvelles barbes -------------------------------------------------------------------------
def plumette(x, y, angle, long, large, sombre, corps, clair):
    """Une plume souple, attachée en haut."""
    put = lambda d: move(path(d), angle, (0, 0), (x, y))
    return [fill(sombre, put(f"M -3 -6 C {-large * 1.1} {long * 0.15} {-large} {long * 0.72} 0 {long} C {large} {long * 0.72} {large * 1.1} {long * 0.15} 3 -6 Z"), "u"), fill(corps, put(f"M -2 -3 C {-large * 0.86} {long * 0.18} {-large * 0.74} {long * 0.68} 0 {long - 5} C {large * 0.74} {long * 0.68} {large * 0.86} {long * 0.18} 2 -3 Z"), "u"),
            line(clair, 2, put(f"M 0 0 L 0 {long - 9}"), "u"), *[line(sombre, 1.6, put(f"M 0 {long * k} L {s * large * 0.5} {long * (k + 0.14)}"), "u") for k in (0.34, 0.56) for s in (-1, 1)]]


def barbe_plumes():
    out = [fill("#14505c", JOUES + " C 336 330 306 384 258 400 C 240 412 160 412 142 400 C 94 384 64 330 66 250 Z", "u")]
    tons = (("#14505c", "#23899a", "#a8ecf2"), ("#1a3f7a", "#3a78d0", "#bcd8ff"), ("#145a4a", "#26a084", "#b4f4e0"))
    places = [(x, y, a) for y, xs in ((384, (-62, -38, -13, 13, 38, 62)), (364, (-86, -58, -28, 0, 28, 58, 86)), (344, (-104, -78, -46, -16, 16, 46, 78, 104)), (322, (-114, -90, -64, 64, 90, 114)), (298, (-122, -100, -78, 78, 100, 122))) for x in xs for a in [-x * 0.2]]
    for i, (x, y, a) in enumerate(places):
        out += vit((200 + x, y), *plumette(200 + x, y - 6, a, 46 if y > 340 else 40, 17, *tons[i % 3]), tourne=6, vite=1.9, phase=x * 0.02 + y * 0.03)
    return out + moustache("#2f9aac", "#c4f4f8")


def barbe_lumieres():
    out = [fill(POIL, JOUES + " C 336 336 310 388 262 404 C 240 416 216 422 200 424 C 184 422 160 416 138 404 C 90 388 64 336 66 250 Z", "u"), fill(CLAIR, "M 66 250 C 66 326 92 380 138 402 C 144 398 148 398 152 400 C 118 368 100 326 98 288 C 80 280 70 268 66 250 Z", "u", 0.6),
           *meches(SOMBRE, 5, "M 140 346 C 144 368 150 386 158 400", "M 178 356 C 180 378 184 396 188 412", "M 222 356 C 220 378 216 396 212 412", "M 260 346 C 256 368 250 386 242 400"), *moustache("#6b3f27", "#96603c")]
    fils = [souple([(72, 290), (100, 322), (140, 342), (200, 352), (260, 342), (300, 322), (328, 290)]), souple([(88, 342), (124, 366), (164, 380), (200, 384), (236, 380), (276, 366), (312, 342)]), souple([(132, 394), (166, 406), (200, 410), (234, 406), (268, 394)])]
    out += [line("#1c5a34", 3.2, d, "u") for d in fils]
    couleurs = (("#ff4058", "#ffc0c8"), ("#ffd23c", "#fff6cc"), ("#3cf08c", "#ccffe2"), ("#48bcff", "#d2efff"), ("#ff70dc", "#ffd8f6"))
    for i, (x, y) in enumerate(((76, 300), (98, 322), (128, 339), (272, 339), (302, 322), (324, 300), (96, 348), (124, 366), (154, 378), (185, 384), (215, 384), (246, 378), (276, 366), (304, 348), (140, 398), (170, 407), (200, 411), (230, 407), (260, 398))):
        c, k = couleurs[i % 5]
        out += [fill("#1c5a34", box(x - 3.4, y - 2, 6.8, 6, 2), "u"), *vit((x, y + 10), fill(c, oval(x, y + 11, 15), "ulc", 0.34), fill(c, oval(x, y + 11, 6.4, 8.4), "ul"), fill(k, oval(x - 1.6, y + 8.4, 2.4, 3.4), "ul"), gonfle=0.15, tourne=7, vite=3.2, phase=i * 1.9)]
    return out


def barbe_orage():
    boules = ((84, 292, 24), (106, 326, 28), (142, 350, 31), (186, 362, 33), (232, 360, 32), (274, 340, 30), (308, 308, 25), (322, 280, 17), (78, 276, 15), (164, 332, 24), (240, 330, 24))
    eclair_ = "M 4 0 L 22 0 L 11 21 L 25 21 L -7 58 L 3 30 L -11 30 Z"
    out = [one for i, (x, y, q) in enumerate(((118, 372, 0), (200, 392, 2.1), (276, 368, 4))) for one in vit((x, y), *[fill(c, move(path(eclair_), 0, (0, 0), (x + d, y + d * 0.6), z), "ulc") for c, z, d in (("#d9820e", 1.16, -2), ("#ffe23e", 1, 0), ("#fffbe2", 0.52, 3))], gonfle=0.08, vite=7, phase=q)]
    out += [one for i, (x, y) in enumerate(((88, 352), (146, 388), (164, 408), (226, 402), (248, 384), (302, 350), (180, 420), (104, 380), (292, 380))) for one in vit((x, y), fill("#58b4f4", move(path("M 0 -11 C 5 -2 6 3 0 7 C -6 3 -5 -2 0 -11 Z"), 8, (0, 0), (x, y)), "uc"), fill("#dcf2fe", oval(x - 1.4, y + 1, 1.4, 2.4), "uc"), dy=13, dx=-2, vite=2.8, phase=i * 1.37)]
    out += [fill("#3d4256", JOUES + " C 326 322 286 356 200 362 C 114 356 74 322 66 250 Z", "u")]
    out += [one for i, (x, y, r) in enumerate(boules) for one in vit((x, y), fill("#3d4256", oval(x, y, r), "u"), gonfle=0.035, vite=1.6, phase=i * 0.9)]
    out += [one for i, (x, y, r) in enumerate(boules) for one in vit((x, y), fill("#6d7590", oval(x - 1, y - 4, r * 0.9), "u"), fill("#969fb8", oval(x - r * 0.2, y - r * 0.34, r * 0.56, r * 0.44), "u"), gonfle=0.035, vite=1.6, phase=i * 0.9)]
    return out + moustache("#aab2c8", "#e4e8f2")


def barbe_vagues():
    out = [fill("#0c3f78", JOUES + " C 338 334 310 388 262 406 C 240 420 216 428 200 430 C 184 428 160 420 138 406 C 90 388 62 334 66 250 Z", "u")]
    for i, (y, l, c, k) in enumerate(((306, 122, "#1a5fa8", "#5fb4f0"), (334, 112, "#1f7cc4", "#6cc4f6"), (362, 92, "#2a98da", "#84d6fa"), (388, 64, "#3cb4e8", "#a0e6fc"))):
        n = (6, 5, 4, 3)[i]
        pas = 2 * l / n
        crete = f"M {200 - l} {y + 8} " + " ".join(f"C {200 - l + pas * (j + 0.1)} {y - 14} {200 - l + pas * (j + 0.66)} {y - 21} {200 - l + pas * (j + 0.84)} {y - 4} C {200 - l + pas * (j + 0.66)} {y - 9} {200 - l + pas * (j + 0.6)} {y + 2} {200 - l + pas * (j + 1)} {y + 8}" for j in range(n))
        bas = f" C {200 + l * 0.9} {y + 30} {200 + l * 0.5} {y + 42} 200 {y + 42} C {200 - l * 0.5} {y + 42} {200 - l * 0.9} {y + 30} {200 - l} {y + 8} Z"
        out += vit((200, y), fill(c, crete + bas, "u"), line("#f2fcfe", 3.8, crete, "u"), *[line(k, 3, f"M {200 - l + pas * (j + 0.3)} {y + 14} C {200 - l + pas * (j + 0.5)} {y + 8} {200 - l + pas * (j + 0.7)} {y + 10} {200 - l + pas * (j + 0.9)} {y + 16}", "u") for j in range(n)], dx=7 * (-1) ** i, dy=2.4, vite=1.7, phase=i * 0.8)
    bateau = vit((286, 352), fill("#8a4a1c", "M 262 350 L 312 350 L 302 366 L 272 366 Z", "u"), fill("#c9803c", "M 266 352 L 308 352 L 304 357 L 270 357 Z", "u"), line("#8a4a1c", 3, "M 287 350 L 287 318", "u"), fill("#fdf6ea", "M 290 320 C 306 328 308 340 304 346 L 290 346 Z", "u"), fill("#ff6450", "M 284 324 L 284 346 L 270 346 Z", "u"), tourne=9, dy=4, dx=3, vite=1.7)
    baleine = vit((126, 356), fill("#3a62a0", "M 104 364 C 104 344 124 336 142 344 C 150 348 154 340 158 334 C 160 342 166 344 172 344 C 168 352 160 356 156 358 C 150 370 112 374 104 364 Z", "u"), fill("#e2eefc", "M 106 364 C 118 360 134 362 148 364 C 138 370 112 372 106 364 Z", "u"), fill("#101828", oval(116, 354, 2.6), "u"), line("#dcf6fe", 3.4, "M 126 338 C 126 328 120 322 114 324", "uc"), line("#dcf6fe", 3.4, "M 126 338 C 126 326 132 322 138 324", "uc"), tourne=7, dy=5, vite=1.5, phase=1.5)
    out += [[f, c, a, w, move(d, 0, (0, 0), (-14, 12)), [v[0] - 14, v[1] + 12, *v[2:]]] for f, c, a, w, d, v in bateau] + [[f, c, a, w, move(d, 0, (0, 0), (14, 14)), [v[0] + 14, v[1] + 14, *v[2:]]] for f, c, a, w, d, v in baleine]
    return out + [one for i, (x, y) in enumerate(((92, 320), (212, 372), (314, 318), (236, 396), (160, 402))) for one in vit((x, y), fill("#f2fcfe", oval(x, y, 3.4), "uc"), dy=6, vite=2.2, phase=i * 1.3)] + moustache("#4cc0ee", "#f2fcfe")


def barbe_lave():
    out = [fill("#ff5a10", JOUES + " C 340 336 314 390 264 410 C 242 424 218 434 200 436 C 182 434 158 424 136 410 C 86 390 60 336 66 250 Z", "ul"), *vit((200, 350), fill("#ffae24", "M 82 292 C 104 346 142 396 200 408 C 258 396 296 346 318 292 C 288 320 240 334 200 334 C 160 334 112 320 82 292 Z", "ulc", 0.85), fill("#fff08a", "M 116 330 C 146 372 176 384 200 388 C 224 384 254 372 284 330 C 254 350 226 356 200 356 C 174 356 146 350 116 330 Z", "ulc", 0.8), gonfle=0.03, vite=2.6)]
    plaques = ([(70, 268), (92, 288), (88, 312), (78, 318), (70, 296)], [(97, 294), (124, 300), (130, 318), (110, 330), (94, 314)], [(84, 324), (106, 336), (110, 356), (98, 362), (84, 344)], [(116, 334), (138, 324), (152, 342), (140, 360), (118, 352)], [(104, 366), (118, 360), (138, 368), (140, 390), (120, 384)], [(146, 366), (160, 348), (182, 352), (184, 372), (162, 382)], [(146, 392), (160, 388), (180, 380), (186, 404), (166, 410)], [(189, 352), (211, 352), (214, 370), (200, 378), (187, 370)], [(190, 382), (200, 384), (211, 382), (214, 412), (200, 422), (187, 412)])
    for i, p in enumerate(plaques):
        for s in (-1, 1) if i not in (7, 8) else (1,):
            q = [(200 + (x - 200) * s, y) for x, y in p]
            cx, cy = sum(x for x, _ in q) / len(q), sum(y for _, y in q) / len(q)
            rond_ = lambda k: souple([(cx + (x - cx) * k, cy + (y - cy) * k) for x, y in q], True)
            out += vit((cx, cy), fill("#2a1418", rond_(1.02), "u"), fill("#5a343a", rond_(0.78), "u"), fill("#8a5a5e", move(rond_(0.34), 0, (cx, cy), (-3, -4)), "u"), dy=1.6, gonfle=0.02, vite=1.8, phase=i * 0.8 + s)
    out += [one for i, (x, y, h) in enumerate(((112, 392, 20), (154, 416, 26), (200, 430, 24), (246, 416, 24), (288, 392, 20))) for one in vit((x, y), *[fill(c, f"M {x - w} {y - 8} C {x - w} {y + h * 0.5} {x - w * 1.1} {y + h} {x} {y + h + d} C {x + w * 1.1} {y + h} {x + w} {y + h * 0.5} {x + w} {y - 8} Z", "ul") for c, w, d in (("#ff5a10", 7.5, 2), ("#ffae24", 4.6, -2), ("#fff08a", 2, -6))], gonfle=0.13, dy=4, vite=2, phase=i * 1.2)]
    out += [one for x, y, r in ((78, 352, 3.6), (128, 420, 3), (270, 416, 3.4), (324, 348, 3.6), (176, 438, 3), (226, 440, 3)) for one in (fill("#ffae24", oval(x, y, r), "ulr"), fill("#fff08a", oval(x, y - r + r * 0.5 + r * 0.5, r * 0.5), "ulr"))]
    return out + moustache("#2a1418", "#ff8a3a")


def barbe_dragon():
    out = [one for s in (-1, 1) for one in vit((200 + s * 96, 330), *[line(c, w, souple([(200 + s * x, y) for x, y in ((88, 318), (118, 352), (142, 378), (166, 380), (172, 360), (160, 352))]), "u") for c, w in (("#8a4c06", 9.5), ("#f4b234", 5.6), ("#fff0b6", 1.8))], tourne=8, vite=1.7, phase=s)]
    out += [fill("#0c3a34", JOUES + " C 340 336 312 384 268 404 C 244 419 222 431 200 436 C 178 431 156 419 132 404 C 88 388 60 336 66 250 Z", "u")]
    rangs = ((412, (-20, 0, 20)), (397, (-44, -22, 0, 22, 44)), (384, (-66, -44, -22, 0, 22, 44, 66)), (364, (-88, -66, -44, -22, 0, 22, 44, 66, 88)), (344, (-104, -82, -60, -36, 36, 60, 82, 104)), (324, (-113, -92, -70, 70, 92, 113)), (304, (-119, -99, -78, 78, 99, 119)), (285, (-122, -102, 102, 122)))
    for r, (y, xs) in enumerate(rangs):
        for x in xs:
            X, or_ = 200 + x, x == 0
            ec = lambda q: move(path("M -13 -11 C -14 3 -8 13 0 20 C 8 13 14 3 13 -11 C 7 -15 -7 -15 -13 -11 Z"), -x * 0.1, (0, 0), (X, y), q)
            nuit, corps, clair = ("#8a4c06", "#f4b234", "#fff0b6") if or_ else (("#0c3a34", "#178a68", "#7cf0bc"), ("#0c3a34", "#1ea088", "#96f6dc"))[(r + (x > 0)) % 2]
            out += [fill(nuit, ec(1.02), "u"), fill(corps, ec(0.84), "u"), *vit((X, y), fill(clair, move(path("M -8 -8 C -8 0 -5 6 0 10 C -2 3 -1 -5 3 -9 C -1 -11 -6 -10 -8 -8 Z"), 0, (0, 0), (X, y)), "ulc"), gonfle=0.08, vite=2.3, phase=(y * 0.06 + abs(x) * 0.02) % 6.28)]
    out += [one for i, (x, y, h) in enumerate(((180, 424, 17), (200, 429, 20), (220, 424, 17))) for one in vit((x, y - 6), *[fill(c, f"M {x - h * 0.3 * k} {y - 8} C {x - h * 0.42 * k} {y + h * 0.4 * k} {x - 3} {y + h * 0.6 * k} {x} {y + h * k} C {x + 3} {y + h * 0.6 * k} {x + h * 0.42 * k} {y + h * 0.4 * k} {x + h * 0.3 * k} {y - 8} Z", "ul") for c, k in (("#ff641e", 1), ("#ffc040", 0.66), ("#fff4b4", 0.36))], gonfle=0.16, tourne=6, vite=7, phase=i * 1.3)]
    out += moustache("#178a68", "#96f6dc") + vit((200, 340), fill("#8a4c06", oval(200, 346, 13, 15), "u"), fill("#f4b234", oval(200, 346, 10.6, 12.6), "u"), fill("#e6284c", oval(200, 346, 7.4, 9.2), "ul"), fill("#ffb2c0", oval(197.6, 342.6, 2.6, 3), "ul"), gonfle=0.05, vite=2.4)
    return out + [eclat(128, 346, 20, "u"), eclat(276, 366, 20, "u"), *[fill("#fefeff", star(x, y, r, 0.26, points=4), "ulc") for x, y, r in ((96, 318, 9), (306, 326, 9), (232, 408, 9))]]


BARBES += [("Barbe de plumes", barbe_plumes()), ("Barbe de lumières", barbe_lumieres()), ("Barbe d'orage", barbe_orage()), ("Barbe de vagues", barbe_vagues()), ("Barbe de lave", barbe_lave()), ("Barbe de dragon", barbe_dragon())]

# --- Nouvelles coupes ---------------------------------------------------------------------------
COUPES += [
    ("Diablotin", 1.0, [[128, 34, -34, 15, 7], [200, 58, 0, 24, 13], [272, 34, 34, 15, 7]], [[166, 104], [234, 104]]),
    ("Chantilly", 1.0, [[118, 76, 30, 24, 15], [184, 12, 46, 20, 13], [266, 60, 58, 22, 14]], [[150, 108], [232, 92]]),
    ("Palmier", 0.96, [[84, 62, -62, 17, 9], [146, 4, -28, 15, 9], [206, -20, 2, 14, 9], [264, 8, 30, 15, 9], [322, 66, 62, 17, 9]], [[118, 92], [178, 66], [234, 66], [290, 94]]),
    ("Lutin", 0.97, [[308, 44, 66, 17, 8], [176, 58, -12, 23, 13]], [[232, 102]]),
    ("Virgule", 0.99, [[156, 0, -52, 19, 12], [256, 72, 22, 22, 11]], [[216, 106]]),
    ("Bouton de rose", 0.94, [[154, 34, 16, 22, 12], [204, -8, 0, 20, 13], [252, 34, -16, 22, 12]], [[176, 66], [230, 66]]),
]

# --- Nouveaux tatouages et maquillages, animés ----------------------------------------------------
# Ils restent sous le visage, et ne quittent jamais le corps : leurs gestes sont petits.
def anime(motif, x, y, size=1, turn=0, flags="", flip=False):
    """Un motif vivant, dessiné autour de (0, 0) et posé en (x, y) : une couche qui a une vie la
    garde, à sa taille et dans son sens."""
    out = []
    for f, color, alpha, width, d, *vie in motif:
        d, v = miroir(d, 0) if flip else d, [*vie[0]] if vie else None
        if v:
            s = -1 if flip else 1
            v[0], v[1] = move([v[0] * s, v[1]], turn, (0, 0), (x, y), size)
            v[2], v[6], (v[7], v[8]) = v[2] * s, v[6] * s, move([v[7] * s, v[8]], turn, (0, 0), (0, 0), size)
        out.append([f + flags, color, alpha, round(width * size, 2), move(d, turn, (0, 0), (x, y), size), *([v] if v else [])])
    return out


def partout_vif(motif, *places, dos=(200, 232, 1.75)):
    """Comme `partout`, pour un motif vivant."""
    return [l for place in places for l in anime(motif, *place)] + anime(motif, *dos, flags="q")


def petale_(large, haut):
    return path(f"M 0 4 C {-large} {-haut * 0.2} {-large * 0.8} {-haut * 0.7} 0 {-haut} C {large * 0.8} {-haut * 0.7} {large} {-haut * 0.2} 0 4 Z")


def lotus():
    out = [*vit((0, 20), *[one for a in (-1, 1) for one in (*encre(3, f"M {a * 8} 24 C {a * 22} 34 {a * 40} 32 {a * 52} 22"), *plein("#2f8f6a", move(path("M 0 0 C 10 -9 24 -9 32 0 C 24 8 10 8 0 0 Z"), 0 if a > 0 else 180, (0, 0), (a * 18, 27)), 2.6))], tourne=1.5, vite=1.4)]
    for i, (a, w, h, c, k) in enumerate(((-72, 12, 46, "#a83f8f", "#e88ad0"), (72, 12, 46, "#a83f8f", "#e88ad0"), (-48, 14, 50, "#cf4f9f", "#ff9ad6"), (48, 14, 50, "#cf4f9f", "#ff9ad6"), (-24, 15, 54, "#ec6fb0", "#ffc0e2"), (24, 15, 54, "#ec6fb0", "#ffc0e2"), (0, 16, 56, "#ff9acb", "#ffe4f2"))):
        out += vit((0, 20), *plein(c, move(petale_(w, h), a, (0, 0), (0, 20)), 3.2), fill(k, move(petale_(w * 0.5, h * 0.76), a, (0, 0), (0, 18)), "", 0.9), tourne=(a > 0) * 2 * abs(a) / 18 - (a < 0) * 2 * abs(a) / 18, gonfle=0.035, vite=1.5)
    return out + vit((0, 14), fill("#ffd34f", oval(0, 15, 7.5, 5), "l"), fill("#fff6cf", star(0, -44, 8, 0.26, points=4), "lc"), fill("#fff6cf", star(-44, -14, 6, 0.26, points=4), "lc"), fill("#fff6cf", star(44, -14, 6, 0.26, points=4), "lc"), gonfle=0.05, vite=1.5)


def rouage(x, y, r, dents, sombre, corps, clair, spin, turn=0):
    return vit((x, y), line(VOILE, 7, roue(x, y, r, dents, 0.8, turn), "o")[:2] + [0.3, 7, roue(x, y, r, dents, 0.8, turn)], fill(sombre, roue(x, y, r + 2, dents, 0.8, turn)), fill(corps, roue(x, y, r - 1, dents, 0.8, turn)), fill(sombre, oval(x, y, r * 0.5)), fill(clair, oval(x, y, r * 0.36)),
               *[fill(sombre, oval(x + r * 0.62 * math.cos(a), y + r * 0.62 * math.sin(a), r * 0.08)) for a in (math.radians(turn + i * 60) for i in range(6))], fill(sombre, oval(x, y, r * 0.15)), spin=spin)


MECANIQUE = [*rouage(-16, 8, 31, 12, ENCRE, "#d9963c", "#ffdc94", 0.6), *rouage(26, -19, 20, 8, ENCRE, "#aab2c4", "#eef2fa", -0.9, 9), *rouage(28, 29, 16, 6, ENCRE, "#c9643c", "#ffb890", -1.2, 20)]


def colibri():
    aile = "M -2 -4 C -8 -26 -26 -44 -50 -52 C -48 -32 -38 -12 -16 2 Z"
    return [*vit((-4, -4), *plein("#1f7f8f", move(path(aile), 24, (-2, -2)), 3), line("#8ff0e8", 2, move(path("M -8 -8 C -16 -22 -28 -34 -42 -42"), 24, (-2, -2))), tourne=17, vite=13, phase=0.5),
            *plein("#15705e", "M -14 12 C -26 22 -40 32 -56 36 L -46 42 L -54 52 C -36 48 -20 36 -6 20 Z", 3.2), *plein("#1fa884", "M 22 -16 C 30 -14 32 -6 26 0 C 18 16 4 24 -14 20 C -22 16 -20 6 -10 0 C 0 -4 8 -18 22 -16 Z", 3.4), fill("#e8365c", "M 28 -6 C 26 4 16 12 6 12 C 4 4 12 -4 22 -8 Z"), fill("#f4fff0", "M 6 12 C -2 20 -10 20 -14 18 C -12 12 -4 8 6 12 Z"), line("#8ff0c0", 2.6, "M 20 -12 C 10 -10 4 2 -8 5"),
            *encre(3.4, "M 29 -8 C 38 -12 46 -15 55 -16"), fill(ENCRE, oval(22.5, -9, 2.6)), fill(WHITE, oval(21.8, -9.8, 0.9)),
            *vit((-2, -2), *plein("#35c9b0", aile, 3), *[line("#d4fff4", 2, d) for d in ("M -8 -8 C -18 -22 -30 -34 -44 -44", "M -12 -4 C -22 -14 -32 -22 -42 -28")], tourne=19, vite=13)]


def meduse_():
    out = []
    for i, (x, l, c) in enumerate(((-24, 46, "#7f9bff"), (-13, 58, "#ff9ae0"), (0, 64, "#a98bff"), (13, 58, "#ff9ae0"), (24, 46, "#7f9bff"))):
        d = f"M {x} 2 C {x - 8} {l * 0.3} {x + 9} {l * 0.6} {x - 2} {l}"
        out += vit((x, 0), line(ENCRE, 7.5, d), line(c, 4.4, d), tourne=7, vite=1.8, phase=i * 0.8)
    return [*vit((0, 0), *out, dy=2, vite=1.8)] + vit((0, 0), *plein("#5a5fe0", "M -38 4 C -40 -30 -22 -48 0 -48 C 22 -48 40 -30 38 4 C 32 10 27 2 20 6 C 13 11 8 3 0 7 C -8 3 -13 11 -20 6 C -27 2 -32 10 -38 4 Z", 3.6), fill("#9aa4ff", "M -30 -4 C -30 -28 -16 -41 0 -41 C 16 -41 30 -28 30 -4 C 18 -10 -18 -10 -30 -4 Z"), *[fill("#ffc4f0", oval(x, y, r), "l") for x, y, r in ((0, -23, 7), (-15, -19, 5), (15, -19, 5))], line(WHITE, 4, "M -22 -22 C -19 -30 -14 -35 -7 -37"), gonfle=0.06, dy=2, vite=1.8) + [
        one for i, (x, y, r) in enumerate(((-46, -26, 4), (46, -34, 5), (44, 26, 3.4))) for one in vit((x, y), line(ENCRE, 3.4, oval(x, y, r), "o"), fill("#c4f0ff", oval(x, y, r), "l"), dy=6, vite=1.7, phase=i * 1.8)]


def feu_follet(x, y, h, phase):
    return [one for c, k in ((ENCRE, 1.2), ("#2f6fff", 1), ("#6fd8ff", 0.68), ("#f0feff", 0.36)) for one in vit((x, y + h * 0.5), fill(c, move(path("M 0 -30 C 4 -18 16 -12 15 3 C 14 14 7 19 0 19 C -8 19 -15 13 -15 3 C -15 -4 -10 -7 -8 -14 C -5 -11 -2 -12 0 -30 Z"), 0, (0, 0), (x, y + (1 - k) * h * 0.22), h / 49 * k), "l" * (c != ENCRE)), gonfle=0.1, tourne=5, vite=6, phase=phase)]


def renard():
    return [*[one for s in (-1, 1) for one in (*plein("#f4f0ea", f"M {s * 9} -20 C {s * 16} -38 {s * 30} -52 {s * 38} -54 C {s * 42} -38 {s * 42} -18 {s * 34} -4 Z", 3.6), fill("#d8323a", f"M {s * 21} -24 C {s * 25} -34 {s * 31} -42 {s * 34.5} -44 C {s * 36} -32 {s * 35} -20 {s * 31} -13 Z"))],
            *plein("#fffaf2", "M 0 44 C -10 42 -18 32 -27 20 C -38 6 -40 -12 -30 -22 C -20 -30 -8 -28 0 -28 C 8 -28 20 -30 30 -22 C 40 -12 38 6 27 20 C 18 32 10 42 0 44 Z", 3.6), fill("#d8323a", "M 0 -24 C 6 -16 6 -6 0 2 C -6 -6 -6 -16 0 -24 Z"), fill(ENCRE, oval(0, 37, 5, 3.6)),
            *[one for s in (-1, 1) for one in (line(ENCRE, 4, f"M {s * 9} 6 C {s * 14} -4 {s * 22} -7 {s * 31} -10"), line("#d8323a", 3, f"M {s * 11} 12 C {s * 17} 4 {s * 24} 0 {s * 31} -2"), line("#d8323a", 3, f"M {s * 32} 8 L {s * 20} 15"), line("#d8323a", 3, f"M {s * 27} 18 L {s * 17} 22"))]]


def kitsune():
    queues = []
    for i, a in enumerate((-80, 80, -60, 60, -40, 40, -20, 20, 0)):
        put = lambda d: move(path(d), a, (0, 330))
        queues += vit((200, 330), *[[f + "q", c, al, w, [v + 200 * (j % 2 == 0) for j, v in enumerate(d)]] for f, c, al, w, d in (*plein("#fff6ea", put("M -4 330 C -26 290 -30 244 -14 204 C -8 190 -2 182 2 174 C 20 200 30 244 18 288 C 14 306 8 320 4 330 Z"), 4), fill("#e0453c", put("M -13 214 C -8 196 -2 184 2 174 C 12 190 19 206 21 224 C 14 216 11 226 4 217 C -1 228 -7 215 -13 214 Z")), line("#e0c8b4", 3, put("M 2 310 C -8 284 -10 262 -4 240")))], tourne=2.6, vite=1.5, phase=a * 0.03)
    dos = [*queues, *anime(renard(), 200, 300, 0.98, flags="q"), *[l for i, (x, y, h) in enumerate(((98, 192, 40), (302, 192, 40), (200, 152, 34))) for l in anime(feu_follet(0, 0, h, i * 1.5), x, y, flags="q")]]
    return [*anime(renard(), 200, 170, 0.5), *[l for i, (x, y, h) in enumerate(((98, 306, 44), (302, 306, 44), (126, 172, 32), (274, 172, 32), (120, 340, 26), (280, 340, 26))) for l in feu_follet(x, y, h, i * 1.3)], *dos]


def arbre(feuilles=1.0):
    """L'arbre de vie, dans son cercle d'or : ses feuilles scintillent, la sève monte."""
    or_ = lambda w, *ds: [l for d in ds for l in (line(ENCRE, w + 4, d), line("#c98a1c", w, d), line("#ffe08a", w * 0.4, d))]
    out = [line(VOILE, 15, lisse(oval(0, 0, 68)), "o")[:2] + [0.3, 15, lisse(oval(0, 0, 68))], fill("#123a44", oval(0, 0, 66)), *vit((0, 0), fill("#1f6f6a", oval(0, -12, 50, 44), "l", 0.8), fill("#4fc8a0", oval(0, -18, 32, 27), "lc", 0.35), gonfle=0.05, vite=1.6), line(ENCRE, 9, lisse(oval(0, 0, 66)), "o"), line("#e0a52c", 5.5, lisse(oval(0, 0, 66)), "o"), line("#fff0b4", 1.8, lisse(oval(0, 0, 67)), "o")]
    out += or_(4, "M -5 30 C -12 42 -28 44 -44 46", "M 5 30 C 12 42 28 44 44 46", "M -2 32 C -6 46 -14 54 -22 60", "M 2 32 C 6 46 14 54 22 60", "M 0 32 L 0 63")
    out += or_(4, "M -3 0 C -12 -14 -28 -14 -46 -12", "M 3 0 C 12 -14 28 -14 46 -12", "M -3 -4 C -8 -24 -20 -34 -36 -40", "M 3 -4 C 8 -24 20 -34 36 -40", "M 0 -4 C 1 -22 -3 -36 0 -54", "M -18 -12 C -24 -22 -34 -24 -46 -28", "M 18 -12 C 24 -22 34 -24 46 -28", "M -8 -20 C -10 -34 -16 -42 -18 -52", "M 8 -20 C 10 -34 16 -42 18 -52")
    out += [*plein("#a86c18", "M -9 36 C -5 22 -8 8 -5 -6 L 5 -6 C 8 8 5 22 9 36 C 3 32 -3 32 -9 36 Z", 3), line("#ffe08a", 2.2, "M -2 30 C 1 18 -3 8 0 -4")]
    places = ((-46, -12), (-34, -18), (-50, -28), (-38, -42), (-26, -32), (-18, -52), (-8, -38), (0, -56), (8, -38), (18, -52), (26, -32), (38, -42), (50, -28), (34, -18), (46, -12), (-22, -12), (22, -12), (-12, -24), (12, -24), (0, -28), (-46, 2), (46, 2))
    for i, (x, y) in enumerate(places):
        s, k = (("#2f9a5a", "#a8f4b4"), ("#3fb88a", "#c4ffe2"), ("#e0a52c", "#fff2b8"))[i % 3]
        a = math.degrees(math.atan2(y + 6, x)) + 90
        f = move(path("M 0 -9 C 6 -4 6 4 0 8 C -6 4 -6 -4 0 -9 Z"), a, (0, 0), (x, y))
        out += vit((x, y), line(ENCRE, 2.6, f, "o"), fill(s, f), fill(k, move(f, 0, (x, y), size=0.52), "lc"), tourne=12, gonfle=0.08, vite=2, phase=i * 1.1)
    return out + [one for i, (x, h) in enumerate(((-2, 0), (2, 2.1), (0, 4.2))) for one in vit((x, 2), fill("#fff8d8", oval(x, 8, 2.4), "lc"), dy=26, vite=1.4, phase=h)]


def arbre_visage():
    """Sur le visage : l'arbre au front, et ses racines qui descendent aux tempes."""
    out = []
    for s in (-1, 1):
        q = lambda *p: souple([(200 + s * x, y) for x, y in p])
        for w, d in ((5, q((20, 170), (52, 166), (84, 178), (106, 200), (120, 232), (124, 264))), (3.6, q((124, 262), (114, 290), (96, 308), (82, 326))), (3.4, q((122, 256), (120, 288), (112, 314))), (3.2, q((60, 166), (76, 158)))):
            out += [line(ENCRE, w + 4, d), line("#c98a1c", w, d), line("#ffe08a", w * 0.4, d)]
        for i, (x, y, a) in enumerate(((44, 156, 20), (64, 182, 150), (82, 166, 40), (100, 184, 50), (102, 214, 200), (126, 216, 70), (110, 246, 230), (112, 300, 160), (84, 306, 260), (98, 330, 190))):
            t, k = (("#2f9a5a", "#a8f4b4"), ("#3fb88a", "#c4ffe2"), ("#e0a52c", "#fff2b8"))[i % 3]
            X = 200 + s * x
            f = move(path("M 0 -11 C 7 -5 7 4 0 9 C -7 4 -7 -5 0 -11 Z"), s * a, (0, 0), (X, y))
            out += vit((X, y), line(ENCRE, 2.8, f, "o"), fill(t, f), fill(k, move(f, 0, (X, y), size=0.52), "lc"), tourne=11, gonfle=0.08, vite=2, phase=i * 1.1 + s)
    return out


TATOUAGES += [
    ("Lotus", partout_vif(lotus(), (200, 168, 0.62), (102, 316, 0.56, 10), (298, 316, 0.56, -10), dos=(200, 250, 1.75))),
    ("Rouages", partout_vif(MECANIQUE, (114, 314, 0.68), (286, 314, 0.68, 0, "", True), (200, 166, 0.5, 90), dos=(200, 246, 1.55))),
    ("Colibris", [*anime(colibri(), 106, 320, 0.72, -8), *anime(colibri(), 288, 312, 0.72, 8, "", True), *pose([*[l for i in range(5) for l in plein("#ff7fa8", move(path("M 0 -2 C -9 -6 -9 -18 0 -22 C 9 -18 9 -6 0 -2 Z"), i * 72), 2.6)], *plein(GOLD, oval(0, 0, 5), 2)], 200, 164, 0.95), *encre(3, "M 176 168 C 160 172 148 166 138 172", "M 224 168 C 240 172 252 166 262 172"), *[l for x, y, a in ((156, 168, -60), (244, 168, 60)) for l in pose(plein("#4fa86a", "M 0 0 C 8 -8 10 -18 0 -24 C -10 -18 -8 -8 0 0 Z", 2.4), x, y, 0.8, a)],
        *anime(colibri(), 138, 236, 1.1, -6, "q"), *anime(colibri(), 262, 236, 1.1, 6, "q", True), *pose([*encre(4, "M 0 20 C -4 44 2 62 0 88"), *plein("#4fa86a", "M -2 56 C -14 44 -30 44 -38 54 C -28 64 -12 64 -2 56 Z", 3), *plein("#4fa86a", "M 2 68 C 14 56 30 56 38 66 C 28 76 12 76 2 68 Z", 3), *[l for i in range(6) for l in plein("#ff7fa8", move(path("M 0 -4 C -14 -10 -14 -28 0 -34 C 14 -28 14 -10 0 -4 Z"), i * 60), 3)], *plein(GOLD, oval(0, 0, 9), 3)], 200, 250, 1, 0, "q")]),
    ("Méduses", partout_vif(meduse_(), (200, 158, 0.4), (104, 318, 0.54, 6), (296, 318, 0.54, -6), dos=(200, 236, 1.5))),
    ("Kitsune", kitsune()),
    ("Arbre de vie", [*arbre_visage(), *anime(arbre(), 200, 168, 0.43), *anime(arbre(), 200, 246, 1.5, flags="q")]),
]


# --- Maquillages -------------------------------------------------------------------------------
def larmes_dor():
    """Des larmes d'or qui perlent sous les yeux et descendent les joues."""
    out = [fill("#ffe9a8", oval(138, 246, 53, 50), "mv", 0.4), fill("#e8b030", "M 88 262 C 96 292 118 300 140 300 C 164 300 182 288 188 262 C 176 282 160 289 138 289 C 116 289 100 280 88 262 Z", "mv")]
    for i, (x, y, h, w) in enumerate(((104, 282, 34, 6), (121, 291, 52, 7.5), (139, 294, 36, 6.5))):
        out += [fill("#a86c10", f"M {x - w * 0.5 - 1.6} {y} C {x - w * 0.5} {y + h * 0.5} {x - w - 1.6} {y + h * 0.7} {x - w - 1.6} {y + h} C {x - w - 1.6} {y + h + w * 1.5} {x + w + 1.6} {y + h + w * 1.5} {x + w + 1.6} {y + h} C {x + w + 1.6} {y + h * 0.7} {x + w * 0.5} {y + h * 0.5} {x + w * 0.5 + 1.6} {y} Z", "mv"),
                fill("#f4bc3c", f"M {x - w * 0.5} {y} C {x - w * 0.4} {y + h * 0.5} {x - w} {y + h * 0.7} {x - w} {y + h} C {x - w} {y + h + w * 1.2} {x + w} {y + h + w * 1.2} {x + w} {y + h} C {x + w} {y + h * 0.7} {x + w * 0.4} {y + h * 0.5} {x + w * 0.5} {y} Z", "mv"),
                *vit((x, y + h * 0.5), fill("#fffadc", oval(x - w * 0.25, y + h * 0.55, w * 0.34, w * 0.95), "mvl"), dy=h * 0.34, vite=1.8, phase=i * 1.4)]
    return out + [*vit((138, 212), *[fill("#f4bc3c", star(x, y, r, 0.3, points=4), "mvlc") for x, y, r in ((92, 204, 9), (116, 190, 7), (160, 190, 7), (184, 204, 8))], gonfle=0.05, vite=2), *[fill("#fff6cf", star(x, y, 7, 0.28, points=4), "mlc") for x, y in ((86, 320), (156, 346))]]


def flammes_peintes():
    """Des flammes qui lèchent le tour des yeux."""
    out = [fill("#7a1408", oval(138, 246, 55, 52), "mv", 0.75)]
    langues = ((-178, 20), (-158, 30), (-138, 36), (-118, 40), (-98, 38), (-78, 32), (-58, 26), (-38, 20), (150, 22), (128, 24), (106, 22), (84, 20))
    for c, k in (("#d8280c", 1), ("#ff8a1c", 0.72), ("#ffe06a", 0.44)):
        for i, (a, h) in enumerate(langues):
            x, y = 138 + 47 * math.cos(math.radians(a)), 246 + 45 * math.sin(math.radians(a))
            out += vit((x, y), fill(c, move(path(f"M {-13 * k} 6 C {-14 * k} {-h * 0.3 * k} {-3 * k} {-h * 0.5 * k} {4 * k} {-h * k} C {6 * k} {-h * 0.55 * k} {15 * k} {-h * 0.3 * k} {13 * k} 6 Z"), a + 90, (0, 0), (x, y)), "mv" + "l" * (k < 1)), gonfle=0.1, tourne=5, vite=6, phase=i * 1.3)
    return out + [fill("#3a0a06", oval(138, 246, 49), "mv"), *[fill("#ffc040", oval(x, y, r), "mlcd") for x, y, r in ((82, 306, 3.4), (110, 322, 3), (164, 176, 3), (72, 282, 2.6))]]


def hanami():
    """Une branche de cerisier sur les tempes, dont les pétales s'envolent."""
    fleur = lambda r, a, c, k: [*[fill(c, move(path("M 0 -2 C -12 -7 -13 -21 -5 -26 L 0 -21 L 5 -26 C 13 -21 12 -7 0 -2 Z"), a + i * 72, (0, 0), (0, 0), r)) for i in range(5)], *[fill(k, move(path("M 0 -2 C -5 -6 -5 -12 0 -15 C 5 -12 5 -6 0 -2 Z"), a + i * 72, (0, 0), (0, 0), r)) for i in range(5)], fill("#ffe08a", oval(0, 0, 3.6 * r))]
    out = [fill("#ffc4d8", oval(138, 250, 57, 54), "mv", 0.55), fill("#ff8fb4", "M 86 252 C 84 206 116 190 144 191 C 172 193 190 214 192 244 C 178 214 160 205 138 205 C 114 205 96 222 86 252 Z", "mv", 0.8), fill("#ff9abb", oval(98, 314, 24, 14), "mv", 0.5)]
    out += [l for s in (-1, 1) for l in (*encre(6, souple([(200 + s * x, y) for x, y in ((126, 256), (122, 222), (102, 192), (72, 172), (38, 164))]), color="#6a3a34"), *encre(3.4, souple([(200 + s * x, y) for x, y in ((112, 206), (92, 208), (78, 200))]), souple([(200 + s * x, y) for x, y in ((84, 178), (78, 162), (66, 154))]), color="#6a3a34"))]
    for i, (x, y, r) in enumerate(((120, 232, 0.72), (108, 200, 0.86), (82, 178, 0.72), (54, 166, 0.6), (66, 154, 0.44), (124, 264, 0.5))):
        for s in (-1, 1):
            out += vit((200 + s * x, y), *pose(fleur(1, i * 31, *(("#ffe4ee", "#ff8fb4"), ("#ffb0cc", "#fff0f5"))[i % 2]), 200 + s * x, y, r), tourne=9, gonfle=0.05, vite=1.8, phase=i * 1.1 + s)
    return out + [one for i, (x, y, a) in enumerate(((92, 318, 30), (122, 338, -40), (74, 290, 70), (166, 346, 10))) for s in (-1, 1) for X in [200 + s * (200 - x)] for one in vit((X, y), fill("#ff9abb", move(path("M 0 -8 C 7 -4 6 5 0 8 C -6 5 -7 -4 0 -8 Z"), a * s, (0, 0), (X, y))), dx=5, dy=3, tourne=26, vite=1.5, phase=i * 1.6 + s)]


def circuit_neon():
    """Des pistes de néon qui partent des yeux ; une impulsion les parcourt."""
    out = [fill("#0c1030", oval(138, 246, 55), "mv", 0.9), ["mvlo", "#25e8ff", 0.35, 11, lisse(oval(138, 246, 51))], line("#25e8ff", 4, lisse(oval(138, 246, 51)), "mvlo"), *vit((138, 246), *[line("#ff4fd8", 6, trace(tournant(138, 246, 51, a, a + 44, 8), False), "mvl") for a in (0, 120, 240)], spin=1.3)]
    for i, (p, c, k) in enumerate((([(92, 224), (80, 212), (80, 190), (98, 176)], "#25e8ff", "#e4fdff"), ([(122, 196), (122, 176), (138, 162), (164, 162)], "#ff4fd8", "#ffe4fa"), ([(156, 197), (170, 184), (184, 184)], "#25e8ff", "#e4fdff"), ([(96, 276), (80, 292), (80, 306)], "#ff4fd8", "#ffe4fa"), ([(118, 294), (106, 308), (106, 330), (122, 342)], "#25e8ff", "#e4fdff"), ([(146, 298), (146, 322), (158, 336)], "#ff4fd8", "#ffe4fa"))):
        d = trace(p, False)
        out += [["ml", c, 0.3, 10, d], line(c, 3.6, d, "ml"), fill(c, oval(*p[-1], 6), "ml"), fill(k, oval(*p[-1], 2.8), "mlc")]
        # L'impulsion va et vient du début à la fin de la piste.
        (x0, y0), (x1, y1) = p[1], p[2]
        out += vit(((x0 + x1) / 2, (y0 + y1) / 2), fill(k, oval((x0 + x1) / 2, (y0 + y1) / 2, 4.2), "ml"), dx=(x1 - x0) / 2, dy=(y1 - y0) / 2, vite=3, phase=i * 1.1)
    return out


def voile_(points, haut):
    """Un voile d'aurore effilé à ses deux bouts."""
    n = len(points) - 1
    return souple(points + [(x, y - haut * (0.85 + 0.25 * math.sin(i * 1.7)) * math.sin(math.pi * i / n) ** 0.7) for i, (x, y) in enumerate(points)][-2:0:-1], True)


def voile_boreal():
    """Des voiles d'aurore qui ondulent autour des yeux, sous un ciel d'étoiles."""
    out = [fill("#14205a", "M 62 246 C 60 190 104 158 150 164 C 182 168 198 196 198 226 C 202 196 218 168 250 164 C 296 158 340 190 338 246 C 336 290 300 306 262 304 C 226 302 206 282 200 262 C 194 282 174 302 138 304 C 100 306 64 290 62 246 Z", "", 0.88)]
    for i, (c, y, h, a, x0) in enumerate((("#1fd88a", 212, 42, 0.65, 78), ("#8affd8", 202, 22, 0.75, 92), ("#b06bff", 186, 20, 0.8, 104), ("#4ab8ff", 294, 30, 0.6, 84), ("#ff7ad8", 300, 15, 0.7, 104))):
        for s in (-1, 1):
            p = [(200 + s * (200 - x), y + 9 * math.sin(k * 1.5 + i)) for k, x in enumerate(range(x0, 191, 16))]
            out += vit((200 + s * 66, y), fill(c, voile_(p, h), "l", a), dx=6, dy=2, gonfle=0.03, tourne=2, vite=1.3, phase=i * 1.1)
    out += [fill("#0c1440", oval(138, 246, 50), "mv"), line("#a8ffe0", 3, lisse(oval(138, 246, 50)), "mvlo")]
    return out + [fill(c, star(x, y, r, 0.28, points=4), "mlc") for x, y, r, c in ((78, 232, 8, WHITE), (100, 182, 9, "#e0fff4"), (150, 176, 7, WHITE), (182, 200, 6, "#ffe0f8"), (92, 290, 7, "#ffe0f8"), (160, 300, 6, "#e0fff4"), (110, 322, 7, WHITE), (78, 308, 5, WHITE))] + [fill("#a8ffe0", oval(x, y, 2.2), "mlcd") for x, y in ((126, 314), (96, 334), (140, 334))]


def eclipse():
    """Un œil en éclipse, l'autre en lune ; entre les deux, les phases passent au front."""
    sol, lune = (138, 246), (262, 246)
    out = [*vit(sol, *[fill(c, move(path(f"M {-w} -46 L 0 {-46 - h * (1 if i % 2 else 0.62)} L {w} -46 Z"), i * 22.5, (0, 0), sol), "l") for c, w, h in (("#d8480c", 11, 36), ("#ffb52e", 7.5, 29), ("#fff2b0", 3.6, 18)) for i in range(16)], spin=0.22), *vit(sol, fill("#ff7a1c", oval(*sol, 56), "l"), fill("#ffe08a", oval(*sol, 52.5), "l"), gonfle=0.035, vite=2.6), fill("#14081c", oval(*sol, 48.5))]
    out += [fill("#7f9be8", oval(*lune, 62), "lc", 0.3), *vit(lune, fill("#aebfee", oval(*lune, 55.5), "l"), fill("#e9f0ff", oval(260, 244, 51.5), "l"), gonfle=0.02, vite=1.6), fill("#1a2458", oval(266, 248, 48.5)), *vit(lune, *[fill(c, star(262 + 66 * math.cos(a), 246 + 64 * math.sin(a), r, 0.3, points=4), "l") for a, r, c in ((0.5, 7, WHITE), (1.75, 6, "#bcd0ff"), (2.7, 7, WHITE), (4.0, 6, "#bcd0ff"), (5.2, 8, WHITE))], spin=-0.3)]
    for i, (x, y) in enumerate(((146, 168), (172, 158), (200, 154), (228, 158), (254, 168))):
        r = (7.5, 9, 11.5, 9, 7.5)[i]
        out += vit((x, y), fill("#ffd98a" if i != 2 else "#fff2b0", oval(x, y, r), "l"), *([fill("#3a1f5c", oval(x + (i - 2) * -r * 0.42, y, r * 0.84))] if i != 2 else [fill("#ffb52e", star(x, y, 7, 0.4), "l")]), gonfle=0.1, vite=2, phase=i * 0.8)
    return out + [line("#ffd98a", 2, souple([(112, 190), (128, 176)]), "ml"), *[fill(c, star(x, y, r, 0.28, points=4), "lc") for x, y, r, c in ((84, 316, 9, "#ffd98a"), (108, 336, 7, "#ffb52e"), (318, 314, 9, "#bcd0ff"), (292, 336, 7, WHITE), (140, 346, 6, "#ffd98a"), (262, 346, 6, "#bcd0ff"))]]


MAQUILLAGES += [("Larmes d'or", larmes_dor()), ("Flammes peintes", flammes_peintes()), ("Hanami", hanami()), ("Circuit néon", circuit_neon()), ("Voile boréal", voile_boreal()), ("Éclipse", eclipse())]

# --- Le catalogue -----------------------------------------------------------------------------
# Les chapeaux qui couvrent la tête : les mèches se rangent dessous.
COUVRE = ["Casquette", "Bonnet", "Gibus", "Fête", "Sorcière", "Chef", "Noël", "Cow-boy", "Viking", "Astronaute", "Samouraï",
          "Béret", "Canotier", "Sombrero", "Chantier", "Fez", "Champignon", "Mortier", "Canard", "Orage", "Planète", "Chapka", "Nid", "Ananas", "Citrouille", "Capeline", "Bigoudis"]

# Les lunettes derrière lesquelles on ne voit pas les yeux : tous les deux, ou le gauche.
CACHE = ["Noires", "Aviateur", "Cœurs", "Étoiles", "Pixel", "3D", "Ski", "Visière", "Flammèches", "Nébuleuse", "Œil de chat", "Stores", "Natation",
         "Steampunk", "Loup", "Casque VR", "Marguerites", "Bandeau ninja", "Cristal", "Éclipse",
         "Papillons", "Fraises", "Diva", "Rétro", "Hypnose", "Éclairs", "Œufs au plat", "Disco", "Matrice", "Arcs-en-ciel", "Masque de nuit", "Séraphin", "Dragon", "Trou noir"]
CACHE_GAUCHE = ["Pirate"]

# Les matières dont le motif ondule doucement.
ONDULE = {"Tigrée", "Léopard", "Pastèque", "Mousse", "Arc-en-ciel"}

# Au cou : ils laissent la place à une bouche qui crie.
COU = {"Papillon", "Écharpe", "Chaîne en or", "Hawaï", "Collier de perles", "Médaille", "Grelot", "Collier à pointes",
       "Pendentif cœur", "Ras-de-cou", "Boa", "Nœud de satin", "Bandana", "Guirlande lumineuse", "Collier de diamants"}

# Comment chaque outil vit, tenu par sa main : balancement et sa vitesse, geste vif et
# sa vitesse, trajet en x et en y et sa vitesse, puis rayon de son orbite autour de la
# flamme (zéro : il reste à sa place).
TENU = [0.05, 2.1, 0, 1, 0, 0, 1, 0]
GESTES = {
    "Guimauve": [0.10, 1.3, 0, 1, 3, 5, 1.6, 0],
    "Micro": [0.06, 2.4, -0.16, 1.7, 5, 4, 2.4, 0],
    "Tasse": [0.03, 1.7, -0.32, 0.9, 0, 3, 1.8, 0],
    "Manette": [0.07, 7.0, 0, 1, 2, 3, 9.0, 0],
    "Marteau": [0.03, 2.0, 0.70, 2.6, 0, 3, 2.6, 0],
    "Clé à molette": [0.28, 2.6, 0, 1, 0, 3, 2.6, 0],
    "Baguette": [0.12, 3.0, 0.30, 1.5, 7, 7, 3.0, 0],
    "Guitare": [0.05, 5.6, 0, 1, 2, 4, 5.6, 0],
    "Épée": [0.04, 2.0, 0.62, 1.6, 0, 3, 2.0, 0],
    "Ballon": [0.10, 1.1, 0, 1, 0, 7, 1.7, 0],
    "Trident": [0.03, 1.8, 0, 1, 0, 12, 2.2, 0],
    "Faux": [0.04, 1.6, -0.50, 1.2, 0, 3, 1.6, 0],
    "Sabre néon": [0.05, 2.2, 0.55, 1.9, 0, 4, 2.2, 0],
    "Sceptre": [0.05, 1.4, 0, 1, 0, 8, 1.8, 0],
    "Galaxie": [0, 1, 0, 1, 0, 5, 2.4, 196],
    "Dragonnet": [0.08, 1.9, 0, 1, 7, 16, 1.7, 0],
    "Parapluie": [0.05, 1.5, 0, 1, 0, 6, 1.9, 0],
    "Canne à pêche": [0.05, 1.4, -0.35, 0.8, 0, 3, 1.4, 0],
    "Livre": [0.03, 1.4, 0, 1, 0, 4, 1.6, 0],
    "Pizza": [0.06, 1.8, -0.25, 0.9, 0, 4, 1.8, 0],
    "Glace": [0.05, 1.6, -0.28, 0.8, 0, 3, 1.8, 0],
    "Lanterne": [0.14, 1.7, 0, 1, 0, 4, 1.4, 0],
    "Appareil photo": [0.03, 1.5, -0.18, 1.1, 0, 4, 1.5, 0],
    "Pinceau": [0.10, 2.6, 0.30, 1.3, 6, 6, 2.6, 0],
    "Drapeau": [0.14, 2.8, 0, 1, 5, 4, 2.8, 0],
    "Bouclier": [0.03, 1.4, 0, 1, 3, 4, 1.8, 0],
    "Potion": [0.09, 2.2, 0, 1, 0, 5, 2.2, 0],
    "Foudre": [0.04, 2.6, 0.55, 1.4, 0, 8, 2.0, 0],
    "Comète": [0, 1, 0, 1, 0, 7, 1.9, 200],
    "Bouquet": [0.07, 1.7, -0.20, 0.9, 0, 5, 1.8, 0],
    "Miroir": [0.06, 1.6, -0.24, 0.9, 0, 4, 1.6, 0],
    "Sac à main": [0.16, 1.9, 0, 1, 0, 4, 1.9, 0],
    "Rouge à lèvres": [0.06, 1.8, -0.30, 1.1, 0, 4, 1.8, 0],
    "Éventail": [0.13, 3.2, 0, 1, 4, 3, 3.2, 0],
    "Barbe à papa": [0.07, 1.6, -0.24, 0.8, 0, 5, 1.8, 0],
    "Bubble tea": [0.06, 1.8, -0.28, 0.8, 0, 4, 1.8, 0],
    "Nounours": [0.08, 2.0, 0, 1, 3, 9, 2.0, 0],
    "Rose éternelle": [0.04, 1.4, 0, 1, 0, 7, 1.6, 0],
    "Pop-corn": [0.07, 2.2, -0.22, 0.9, 0, 5, 2.2, 0],
    "Hache": [0.04, 1.9, 0.72, 1.9, 0, 3, 1.9, 0],
    "Arc": [0.03, 1.5, 0, 1, -3, 3, 1.5, 0],
    "Loupe": [0.05, 1.5, 0, 1, 12, 6, 1.5, 0],
    "Téléphone": [0.05, 1.7, -0.16, 1.2, 0, 4, 1.7, 0],
    "Radio": [0.10, 4.0, 0, 1, 0, 5, 4.0, 0],
    "Trophée": [0.06, 1.8, 0, 1, 0, 13, 2.2, 0],
    "Chaton": [0.05, 1.8, 0, 1, 3, 8, 1.8, 0],
    "Fée": [0, 1, 0, 1, 0, 12, 2.3, 192],
    "Trident des enfers": [0.04, 1.8, 0.14, 1.1, 0, 11, 2.2, 0],
}

# La teinte de chaque matière : le corps, les pointes et le pied, avec leur force.
TEINTES = {
    "Dorée": ["#eda71f", 0.94, "#ffe98f", 0.95, "#a55c0b", 0.75],
    "Givrée": ["#8fd0f7", 0.9, "#f4fcff", 0.95, "#3f86d0", 0.8],
    "Crépuscule": ["#f0699a", 0.85, "#5a3cc4", 0.95, "#ffb24d", 0.9],
    "Toxique": ["#6fcb2e", 0.92, "#e2ff6b", 0.9, "#1f6b34", 0.85],
    "Nocturne": ["#2c3468", 0.95, "#0f1330", 0.9, "#5a55b0", 0.8],
    "Magma": ["#4a1c1a", 0.95, "#ff8a26", 0.9, "#1d0c10", 0.9],
    "Néon": ["#231a52", 0.95, "#25f0ff", 0.9, "#ff2fa8", 0.9],
    "Abysses": ["#0e6a9c", 0.92, "#5cf5d6", 0.9, "#07184a", 0.95],
    "Phénix": ["#ff6a1c", 0.92, "#fff0a0", 0.95, "#b80d38", 0.9],
    "Cosmos": ["#4423a0", 0.95, "#ff86dc", 0.85, "#130b46", 0.95],
    "Bonbon": ["#ff7fae", 0.92, "#ffc4dc", 0.9, "#e2427f", 0.85],
    "Tigrée": ["#f08a24", 0.94, "#ffc25a", 0.9, "#fff0d8", 0.7],
    "Léopard": ["#e8b45a", 0.94, "#ffd98c", 0.9, "#c98a34", 0.7],
    "Pastèque": ["#f2455c", 0.94, "#ff8a8f", 0.85, "#1f8a48", 0.98],
    "Mousse": ["#8a6a48", 0.92, "#6fae4e", 0.95, "#3a5a2c", 0.9],
    "Sakura": ["#f7b6cc", 0.92, "#fff2f6", 0.95, "#d9688c", 0.8],
    "Marbre": ["#e4e7ee", 0.95, "#ffffff", 0.9, "#a9b0c0", 0.7],
    "Arc-en-ciel": ["#7fb8f0", 0.92, "#d4ecff", 0.95, "#4a86d8", 0.75],
    "Rubis": ["#c8103a", 0.95, "#ee2f56", 0.9, "#6e0628", 0.8],
    "Circuit": ["#12402f", 0.95, "#2f9a6a", 0.9, "#071c14", 0.9],
    "Fantôme": ["#c9d8ff", 0.92, "#ffffff", 0.95, "#6a7fd0", 0.85],
    "Aurore": ["#123a5c", 0.95, "#2fd8a0", 0.9, "#4a1f7a", 0.92],
    "Boule à neige": ["#2f6fb8", 0.94, "#a8d8ff", 0.92, "#17407a", 0.9],
    "Coquelicots": ["#a8d86a", 0.92, "#e8f7a8", 0.9, "#4f8f3c", 0.92],
    "Lagon": ["#2cc4d0", 0.94, "#a8f5e6", 0.92, "#0c7a9c", 0.9],
    "Érable": ["#7a2e18", 0.94, "#ff9a3a", 0.92, "#4a1810", 0.92],
    "Paillettes": ["#f0509c", 0.94, "#ffb0dc", 0.92, "#b01f78", 0.88],
    "Licorne": ["#f7a8e0", 0.93, "#a8d4ff", 0.95, "#c79bff", 0.92],
    "Nacre": ["#f2e6ee", 0.95, "#ffffff", 0.95, "#c4cdea", 0.88],
    "Diamant": ["#cfddec", 0.95, "#f0f8ff", 0.9, "#7f94b4", 0.8],
    "Saphir": ["#1440c8", 0.95, "#3470f4", 0.9, "#06186e", 0.8],
    "Émeraude": ["#0a9450", 0.95, "#20c474", 0.9, "#034a2a", 0.8],
    "Topaze": ["#ee8c0c", 0.95, "#ffbc30", 0.9, "#8c4e06", 0.8],
    "Améthyste": ["#7a26c8", 0.95, "#a855f4", 0.9, "#34086a", 0.8],
}

# Les packs : une tenue entière, vendue moins cher que ses objets un par un. Le
# numéro d'un pack ne change jamais non plus.
PACKS = [
    ("Copain", dict(lunettes="Rondes", tete="Casquette", outil="Tasse")),
    ("Pirate", dict(lunettes="Pirate", barbe="Bouc et moustache", parure="Chaîne en or", outil="Épée")),
    ("Viking", dict(tete="Viking", barbe="Barbe viking", parure="Cape", outil="Marteau")),
    ("Samouraï", dict(tete="Samouraï", barbe="Bouc", parure="Peintures", outil="Sabre néon")),
    ("Cosmonaute", dict(tete="Astronaute", outil="Galaxie", matiere="Nocturne")),
    ("Sorcier", dict(tete="Sorcière", barbe="Barbe longue", outil="Baguette", matiere="Crépuscule")),
    ("Royal", dict(tete="Couronne", barbe="Barbe courte", parure="Cape", outil="Sceptre", matiere="Dorée")),
    ("Ange", dict(tete="Auréole", parure="Ailes d'ange", matiere="Givrée")),
    ("Dragon", dict(tete="Dragon", parure="Ailes de feu", outil="Dragonnet", matiere="Magma")),
    ("Astral", dict(lunettes="Nébuleuse", parure="Anneau astral", outil="Galaxie", matiere="Cosmos")),
    ("Banquise", dict(tete="Glacier", parure="Écharpe", outil="Trident", matiere="Abysses")),
    ("Noël", dict(tete="Noël", barbe="Barbe blanche", parure="Écharpe", outil="Guimauve")),
    ("Cuistot", dict(tete="Chef", barbe="Moustache guidon", parure="Papillon", outil="Clé à molette")),
    ("Shérif", dict(tete="Cow-boy", barbe="Barbe de 3 jours", parure="Écharpe", outil="Guitare")),
    ("Gamer", dict(lunettes="Pixel", tete="Casque", outil="Manette", matiere="Néon")),
    ("Féerique", dict(tete="Licorne", parure="Monarque", outil="Baguette", matiere="Crépuscule")),
    ("Phénix", dict(lunettes="Flammèches", tete="Soleil", parure="Ailes de feu", matiere="Phénix")),
    ("Étudiant", dict(lunettes="Carrées", tete="Mortier", parure="Cravate", outil="Livre")),
    ("Pêcheur", dict(tete="Canotier", bouche="Brin de blé", barbe="Barbe courte", outil="Canne à pêche")),
    ("Peintre", dict(tete="Béret", barbe="Moustache fine", outil="Pinceau", matiere="Arc-en-ciel")),
    ("Plage", dict(lunettes="Natation", parure="Bouée", outil="Glace", matiere="Pastèque")),
    ("Bricoleur", dict(tete="Chantier", barbe="Moustache brosse", outil="Clé à molette")),
    ("Mariachi", dict(tete="Sombrero", barbe="Moustache morse", outil="Guitare")),
    ("Inventeur", dict(lunettes="Steampunk", barbe="Barbe bouclée", parure="Jetpack", outil="Lanterne")),
    ("Alchimiste", dict(lunettes="Demi-lune", barbe="Barbe fourchue", outil="Potion", matiere="Mousse")),
    ("Vampire", dict(yeux="Reptile", bouche="Vampire", parure="Ailes de chauve-souris", matiere="Nocturne")),
    ("Ninja", dict(lunettes="Bandeau ninja", outil="Épée", matiere="Nocturne")),
    ("Pharaon", dict(tete="Diadème", barbe="Barbe postiche", parure="Collier de perles", outil="Sceptre", matiere="Dorée")),
    ("Sylvestre", dict(tete="Bois de cerf", parure="Lucioles", outil="Lanterne", matiere="Mousse")),
    ("Tempête", dict(tete="Orage", outil="Foudre", matiere="Aurore")),
    ("Céleste", dict(lunettes="Éclipse", tete="Planète", parure="Ailes cosmiques", outil="Comète", matiere="Cosmos")),
    ("Princesse", dict(yeux="Biche", tete="Couronne de papillons", parure="Collier de diamants", outil="Miroir", matiere="Paillettes")),
    ("Diva", dict(lunettes="Diva", bouche="Gloss", parure="Boa", outil="Rouge à lèvres")),
    ("Sirène", dict(yeux="Sirène", parure="Queue de sirène", outil="Trident", matiere="Nacre")),
    ("Licorne", dict(tete="Licorne", bouche="Cascade arc-en-ciel", parure="Ailes arc-en-ciel", matiere="Licorne")),
    ("Kawaii", dict(tete="Oreilles de panda", bouche="Masque kawaii", parure="Cœurs flottants", outil="Bubble tea")),
    ("Mariée", dict(tete="Voile", bouche="Bisou", parure="Collier de perles", outil="Bouquet")),
    ("Fée des fleurs", dict(yeux="Fleuris", tete="Couronne de roses", parure="Ailes de fée", outil="Fée")),
    ("Soirée pyjama", dict(lunettes="Masque de nuit", tete="Bigoudis", bouche="Brosse à dents", outil="Nounours")),
    ("Shopping", dict(lunettes="Perles", tete="Capeline", parure="Créoles", outil="Sac à main")),
    ("Pop star", dict(yeux="Pop star", parure="Paillettes", outil="Micro")),
    ("Bal", dict(yeux="Smoky", tete="Diadème", parure="Tutu", outil="Rose éternelle")),
    ("Cupidon", dict(lunettes="Petits cœurs", bouche="Cerises", parure="Ailes d'ange", outil="Arc")),
    ("Minou", dict(tete="Oreilles", parure="Moustaches de chat", outil="Chaton")),
    ("Disco", dict(lunettes="Disco", barbe="Rouflaquettes", outil="Radio", matiere="Néon")),
    ("Hacker", dict(lunettes="Matrice", bouche="Égaliseur", parure="Sac à dos", outil="Téléphone")),
    ("Bûcheron", dict(tete="Bonnet", barbe="Barbe hipster", outil="Hache")),
    ("Kraken", dict(barbe="Barbe de pieuvre", parure="Tentacules", outil="Trident", matiere="Abysses")),
    ("Détective", dict(lunettes="Monocle", tete="Gibus", barbe="Moustache en pointes", outil="Loupe")),
    ("Cinéma", dict(lunettes="3D", parure="Papillon", outil="Pop-corn")),
    ("Singularité", dict(lunettes="Trou noir", bouche="Bouche cosmique", parure="Constellation", matiere="Cosmos")),
]
SLOTS = ["yeux", "bouche", "lunettes", "tete", "parure", "outil", "meches", "matiere", "barbe", "coupe", None, None, None, "tatouage", "maquillage"]

# Les premiers yeux et les premières bouches, dessinés par `flame.rs` et `lobby.js` ;
# ceux d'ici se numérotent à la suite.
ANCIENS = {
    "yeux": ["Billes", "Rieurs", "Malicieux", "Doux", "Écarquillés", "Blasés", "Rêveurs", "Grognons", "Clin d'œil", "Perles", "Cœurs", "Étoiles",
             "Pétillants", "Spirales", "Félins", "Cils", "Cyclope", "Gourmands"],
    "bouche": ["Sourire", "Grand rire", "En coin", "Petite", "Oh !", "Blasée", "Langue tirée", "Crocs", "Boudeuse", "Minou", "Lapin", "Toutes dents", "Rouge à lèvres"],
}
# Un visage d'avant, en éléments séparés : ses yeux, sa bouche et sa parure. L'atelier
# ne propose plus de visage entier ; ceux qui en portent un gardent le même air.
VISAGES = [
    ("Billes", "Sourire", None), ("Rieurs", "Grand rire", None), ("Malicieux", "En coin", None), ("Doux", "Petite", "Joues roses"),
    ("Écarquillés", "Oh !", None), ("Blasés", "Blasée", None), ("Clin d'œil", "Langue tirée", None), ("Cyclope", "Sourire", None),
    ("Gourmands", "Crocs", None), ("Rêveurs", "Rêveuse", None), ("Grognons", "Boudeuse", None),
]
# Couleurs proposées pour une barbe. Toutes sont gratuites, comme la couleur libre.
POILS = [
    ("Noir", "#1f1b1e"), ("Brun", "#5b3420"), ("Châtain", "#96603c"), ("Roux", "#c8602a"), ("Blond", "#e0b45c"), ("Gris", "#a0a5b4"), ("Blanc", "#f4f1ea"),
    ("Rouge", "#d8323a"), ("Rose", "#ff7fb0"), ("Violet", "#8a5cf0"), ("Bleu", "#3f86e0"), ("Vert", "#3fae6a"),
]
# Ce qui, dans une barbe, n'est pas du poil et garde sa couleur : anneaux, gemmes, menton,
# puis fleurs, feuilles, champignons, bulles, abeilles, ventouses et étoiles.
PAS_POIL = {"F", GOLD, "#c62a3d", "#2f6fc0", "#8a5a10", "#e9a92c",
            "#ff8fb4", "#ffe04a", "#fff8ee", "#ffc02e", "#b58bff", "#ff6f91", "#8fb8ff", "#ffc85c", "#b5542a", "#4f9a4a", "#2f7a3a", "#6fc85a", "#efe6cf", "#d8322a",
            "#9fdcff", "#e6f8ff", "#e6f6ff", "#2a1a0a", "#ffcf2e", "#ffc4d0", "#fefeff", "#ffe9a9", "#fff2c2"}

# Rareté de chaque objet. Les familles sont dans l'ordre où elles voyagent. Ce
# qui existait avant la garde-robe reste commun.
RARETES = [
    ("Commun", "#a5a7b0"),
    ("Peu commun", "#6cc070"),
    ("Rare", "#5b9dff"),
    ("Épique", "#b07cff"),
    ("Légendaire", "#ffb52e"),
    ("Mythique", "#ff4f6d"),
]
# Rareté la plus haute que l'atelier propose. À 0, seuls les communs se choisissent ;
# les autres restent visibles sur ceux qui les portent.
NIVEAU_MAX = 5
NIVEAUX = {
    "yeux": [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 2, 1, 3, 1, 1, 0, 0, 3, 4, 2, 1, 0, 2, 2, 1, 2, 1, 0, 1, 3, 1, 1, 2, 3, 2],
    "bouche": [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 1, 0, 1, 1, 3, 1, 2, 3, 0, 1, 0, 0, 1, 2, 2, 1, 1, 1, 1, 0, 0, 2, 1, 3, 0, 2, 3, 1, 0, 0, 0, 2, 4, 4, 5],
    "lunettes": [0, 1, 1, 0, 1, 2, 3, 1, 2, 2, 2, 3, 4, 5, 1, 0, 1, 0, 1, 3, 2, 3, 1, 2, 3, 4, 5, 2, 1, 1, 2, 0, 1, 0, 2, 2, 2, 2, 1, 2, 3, 3, 2, 1, 4, 4, 5, 0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 2, 2, 2, 1, 1, 2, 2, 3, 2, 2, 2, 1, 1, 2, 2, 3],
    "tete": [0, 0, 3, 2, 1, 2, 1, 3, 1, 2, 1, 1, 1, 1, 2, 2, 3, 4, 4, 4, 5, 5, 0, 1, 2, 0, 1, 2, 1, 1, 2, 2, 1, 3, 4, 5, 3, 3, 3, 3, 1, 0, 2, 1, 1, 4, 3],
    "parure": [0, 1, 1, 1, 0, 0, 0, 1, 3, 2, 3, 3, 4, 5, 5, 0, 1, 2, 0, 1, 0, 0, 0, 2, 3, 3, 3, 4, 5, 1, 2, 1, 0, 2, 1, 2, 0, 1, 0, 2, 3, 1, 0, 2, 3, 4, 4, 3, 1, 2, 4, 5, 0, 0, 1, 1, 1, 1, 1, 2, 2, 2, 3, 4, 1, 0, 1, 2, 2, 3, 2, 4],
    "outil": [0, 1, 0, 1, 1, 1, 2, 2, 3, 1, 3, 3, 4, 4, 5, 5, 1, 1, 0, 0, 1, 1, 2, 1, 0, 2, 3, 4, 5, 1, 1, 1, 1, 2, 1, 1, 2, 4, 0, 1, 2, 0, 1, 2, 3, 4, 5, 4],
    "meches": [0, 0, 0, 0, 0],
    "matiere": [0, 1, 2, 2, 2, 3, 3, 4, 4, 5, 1, 1, 1, 0, 2, 2, 2, 3, 3, 3, 4, 4, 4, 4, 4, 4, 2, 3, 4, 4, 3, 3, 3, 3],
    "barbe": [0, 0, 1, 1, 1, 1, 2, 2, 3, 0, 1, 0, 0, 0, 1, 0, 1, 2, 2, 1, 3, 3, 4, 0, 1, 0, 0, 1, 2, 2, 1, 2, 2, 3, 3, 3, 5],
    "coupe": [0] * len(COUPES),
    "tatouage": [0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 4, 4, 5],
    "maquillage": [0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 4, 4, 5],
}
# Retirés de l'atelier : la moustache et la barbe ont leur famille. Ceux qui les
# portent encore les gardent.
RETIRES = {"parure": [1, 2]}
# Deux parures ou deux outils à la fois. Un outil va avec tout autre outil, un par main.
# Deux parures vont ensemble si elles ne sont pas au même endroit ; dans cet ordre, elles
# se peignent de la plus loin à la plus proche. Chaque objet doit être rangé ici, dans un
# endroit ou dans « Seul » : `paires` le vérifie.
ENDROITS = {
    "parure": {
        "Dos": ["Monarque", "Ailes d'ange", "Ailes de feu", "Jetpack", "Ailes de chauve-souris", "Ailes de fée", "Ailes cosmiques", "Sac à dos",
                "Ailes mécaniques", "Ailes arc-en-ciel", "Tentacules"],
        "Queue": ["Queue de renard", "Queue de sirène"],
        "Visage": ["Moustache", "Barbe", "Pansement", "Rousseur", "Joues roses", "Peintures", "Cicatrice", "Joues étoilées", "Joues en cœur",
                   "Paillettes", "Papillon posé", "Moustaches de chat"],
        "Oreilles": ["Créoles", "Pendants"],
        "Cou et costumes": ["Papillon", "Écharpe", "Chaîne en or", "Hawaï", "Cravate", "Collier de perles", "Médaille", "Grelot", "Collier à pointes",
                "Pendentif cœur", "Ras-de-cou", "Boa", "Nœud de satin", "Bandana", "Guirlande lumineuse", "Collier de diamants",
                "Cravate rouge", "Cravate noire", "Cravate à rayures", "Cravate à pois", "Cravate à damier", "Cravate à fleurs", "Cravate à cœurs",
                "Cravate écossaise", "Cravate à canards", "Cravate arc-en-ciel", "Cravate dorée", "Cravate galaxie",
                "Costume marine", "Costume gris", "Costume beige", "Smoking", "3 pièces anthracite", "3 pièces à rayures", "3 pièces en tweed",
                "3 pièces blanc et or"],
        "Autour": ["Lucioles", "Tourbillon de pétales", "Bulles de savon", "Cœurs flottants"],
        # Ils prennent le devant et le dos, ou font le tour de la flamme.
        "Seul": ["Cape", "Anneau astral", "Bouée", "Tutu", "Constellation"],
    },
    "outil": {
        "À porter par deux": ["Guimauve", "Micro", "Tasse", "Marteau", "Clé à molette", "Baguette", "Épée", "Ballon", "Trident", "Sabre néon", "Sceptre",
                 "Galaxie", "Dragonnet", "Parapluie", "Livre", "Pizza", "Glace", "Lanterne", "Appareil photo", "Pinceau", "Drapeau", "Bouclier",
                 "Potion", "Foudre", "Comète", "Bouquet", "Miroir", "Sac à main", "Rouge à lèvres", "Éventail", "Barbe à papa", "Bubble tea",
                 "Nounours", "Rose éternelle", "Pop-corn", "Hache", "Loupe", "Téléphone", "Radio", "Trophée", "Chaton", "Fée", "Trident des enfers"],
        # Ils se tiennent à deux mains.
        "Seul": ["Manette", "Guitare", "Faux", "Canne à pêche", "Arc"],
    },
}

# Les réglages des nouveautés.
COUVRE += ["Gâteau", "Chat dormeur", "Volcan", "Carrousel", "Aquarium", "Couronne de cristal"]
COU |= {"Collier de coquillages", "Collier lunaire"}
NIVEAUX["tete"] += [1, 2, 3, 4, 4, 5]
NIVEAUX["parure"] += [1, 2, 3, 3, 4, 5]
NIVEAUX["outil"] += [0, 1, 2, 3, 4, 5]
for _ou, _noms in (("Dos", ["Ballons", "Ailes de cristal"]), ("Queue", ["Queue de paon"]), ("Cou et costumes", ["Collier de coquillages", "Collier lunaire"]), ("Autour", ["Étoiles filantes"])):
    ENDROITS["parure"][_ou] += _noms
ENDROITS["outil"]["À porter par deux"] += _NOMS[-6:]
GESTES.update({
    "Moulin à vent": [0.07, 1.7, 0, 1, 0, 5, 1.9, 0],
    "Cierge magique": [0.16, 2.3, 0, 1, 5, 6, 2.3, 0],
    "Sablier": [0.03, 1.5, 0, 1, 0, 6, 1.7, 0],
    "Boule de cristal": [0.03, 1.4, 0, 1, 0, 7, 1.6, 0],
    "Méduse": [0.05, 1.3, 0, 1, 5, 15, 1.5, 0],
    "Phénix": [0.04, 1.6, 0, 1, 6, 12, 1.9, 0],
})
CACHE += ["Citrons", "Vinyles", "Boussoles", "Hublots", "Vitrail", "Aurore boréale"]
NIVEAUX["lunettes"] += [1, 2, 3, 3, 4, 5]
NIVEAUX["yeux"] += [1, 2, 2, 3, 3, 5]
NIVEAUX["bouche"] += [1, 2, 2, 3, 4, 5]
NIVEAUX["matiere"] += [1, 3, 3, 4, 4, 5]
NIVEAUX["barbe"] += [1, 2, 3, 3, 4, 5]
NIVEAUX["coupe"] = [0] * len(COUPES)
TEINTES.update({
    "Miel": ["#f0a418", 0.94, "#ffe08a", 0.92, "#b8660a", 0.88],
    "Kintsugi": ["#1c3470", 0.95, "#4a78c8", 0.9, "#0c1838", 0.9],
    "Écailles de dragon": ["#12705c", 0.95, "#4fe0a8", 0.9, "#06302c", 0.9],
    "Plasma": ["#2c1272", 0.95, "#b46bff", 0.92, "#0e0838", 0.95],
    "Nuit étoilée": ["#234f9c", 0.95, "#7fb4f0", 0.92, "#0c1c44", 0.9],
    "Hologramme": ["#c9b4f4", 0.95, "#b0fff0", 0.95, "#8fa8f4", 0.9],
})
# Dans les barbes : les ampoules, la foudre et la pluie, l'écume, le bateau et la baleine,
# la lave, l'or, la gemme et les flammes du dragon.
PAS_POIL |= {"#1c5a34", "#ff4058", "#ffc0c8", "#ffd23c", "#fff6cc", "#3cf08c", "#ccffe2", "#48bcff", "#d2efff", "#ff70dc", "#ffd8f6",
             "#d9820e", "#ffe23e", "#fffbe2", "#58b4f4", "#dcf2fe", "#f2fcfe", "#8a4a1c", "#c9803c", "#fdf6ea", "#ff6450", "#3a62a0", "#e2eefc", "#101828", "#dcf6fe",
             "#ff5a10", "#ffae24", "#fff08a", "#8a4c06", "#f4b234", "#fff0b6", "#ff641e", "#ffc040", "#fff4b4", "#e6284c", "#ffb2c0"}
NIVEAUX["tatouage"] += [1, 2, 2, 3, 4, 5]
NIVEAUX["maquillage"] += [1, 2, 2, 3, 4, 5]


def paires(slot, names):
    """Pour chaque objet, le numéro de son endroit : zéro s'il se porte seul."""
    ou = {nom: n for n, nom in enumerate([e for e in ENDROITS[slot] if e != "Seul"], 1)}
    place = {name: ou.get(nom, 0) for nom, only in ENDROITS[slot].items() for name in only}
    assert sorted(place) == sorted(names) and sum(map(len, ENDROITS[slot].values())) == len(names), set(place) ^ set(names)
    return [place[name] for name in names]


# Ils ne se vendent pas : chacun se gagne pendant sa saison, dans l'ordre hiver,
# printemps, été, automne. `rules.rs`, dans le registre, dit à quel palier.
SAISONS = {
    "tete": ["Chapka", "Nid", "Ananas", "Citrouille"],
    "matiere": ["Boule à neige", "Coquelicots", "Lagon", "Érable"],
}


def etendue(layers, cote):
    """Jusqu'où va une barbe de ce côté (-1 ou 1), à chaque hauteur."""
    loin = {}
    for flags, _, _, width, d, *_ in layers:
        for d in (d, miroir(d)) if "m" in flags else (d,):
            p = lisse(d, 10)
            p = list(zip(p[0::6], p[1::6]))
            for (x, y), (z, w) in zip(p, p[1:] + ([] if width else p[:1])):
                n = max(1, math.ceil(abs(w - y)))
                for k in range(n + 1):
                    b = round(y + (w - y) * k / n)
                    loin[b] = max(loin.get(b, 0), (x + (z - x) * k / n - 200) * cote + width / 2)
    return loin


# Celles-là vont jusqu'aux tempes sans suivre le bord du corps.
LOIN_DU_BORD = {"Barbe postiche", "Moustache en pointes"}


def epouse(nom, layers):
    """Une barbe qui va jusqu'aux tempes suit le bord du corps : à ras en haut, un peu
    plus épaisse ensuite. `skin.js` et `skin.rs` l'élargissent avec lui."""
    loin = {c: etendue(layers, c) for c in (-1, 1)}
    if nom in LOIN_DU_BORD or max((v for y, v in loin[-1].items() if y < 280), default=0) < 118:
        return layers
    peau, haut = nom == "Barbe de 3 jours", min(loin[-1])
    doux = lambda v: max(0, min(1, v)) ** 2 * (3 - 2 * max(0, min(1, v)))

    def large(x, y):
        # Tout en haut, la pointe d'une joue : on suit ce qui est juste dessous.
        h, own = min(max(y, haut + 2), 370), loin[-1 if x < 200 else 1]
        r = own.get(round(h), 0)
        if r < 60:
            return x
        k = (bord(h) + (-1 if peau else 3 * doux((h - 250) / 35))) / r
        if h > 275 and not peau:
            k = max(1, k)
        return 200 + (x - 200) * (1 + (k - 1) * (1 - doux((y - 310) / 50)))
    return [[flags, color, alpha, width, [v for x, y in zip(d[0::2], d[1::2]) for v in (large(x, y), y)], *vie]
            for flags, color, alpha, width, d, *vie in ([f, c, a, w, lisse(d) if max(abs(x - 200) for x in d[0::2]) > 100 and len(d) < 80 else d, *v] for f, c, a, w, d, *v in layers)]


def corne():
    """La corne torsadée d'une licorne, plantée au milieu du front."""
    y0, y1, z0, z1 = 170, -14, 96, 60
    axe = lambda k: (0, y0 + (y1 - y0) * k, z0 + (z1 - z0) * k)
    out = [tube("#f7d774", *[(*axe(i / 14), 27 * (1 - i / 14) + 2.5) for i in range(15)], gloss=0.8)]
    fil = []
    for i in range(75):
        k = i / 78
        x, y, z = axe(k)
        a, q = k * 5.2 * math.tau, 27 * (1 - k) + 2.5
        fil.append((x + math.sin(a) * q, y, z + math.cos(a) * q))
    return out + [tube("#fff0b4", *[(*p, 3.4 * (1 - i / 90)) for i, p in enumerate(fil)], gloss=0.6)]


def reacteur(s):
    """Un réservoir du jetpack, son nez, sa bague et sa tuyère."""
    x, z = s * 62, -152
    return [tour_de("#aab2c4", (x, 322, z), (0, -1, 0), (0, 27), (4, 33), (96, 33), gloss=0.9), tour_de("#d8323a", (x, 226, z), (0, -1, 0), (0, 33.5), (20, 32), (40, 25), (56, 13), (66, 1), gloss=0.7),
            anneau(GOLD, x, 274, z, 33, 5, couche=True), tour_de("#3a3f4d", (x, 320, z), (0, 1, 0), (0, 16), (18, 25), (18, 21), (4, 10), gloss=0.4),
            *vit((x, 336), *[tour_de(c, (x, 336, z), (0, 1, 0), (0, 12 * k), (16 * k, 17 * k), (40 * k, 11 * k), (74 * k, 1), flags="l") for c, k in (("#ff6a1c", 1), ("#ffd34f", 0.62))], gonfle=0.12, tourne=2, vite=11, phase=s)]


SOLIDES = {
    "bouche": {
        "Chewing-gum": [gomme((2, 3, 2), (9, 19, 31), 34)],
        "Sucette": vit((0, 2), tube(CREAM, (8, 3, -4, 3.4), (58, 24, 40, 3.4)), boule("#f0425e", 72, 30, 52, 22, gloss=0.9), trait(WHITE, 4.6, (72, 30, 52), *spirale(72, 30, 52, 22.4, 2)), tourne=5, vite=2),
        "Rose aux dents": vit((0, 8), courbe("#2f7a42", (-54, 16, -8), (0, 2, 26), (62, -6, 14), 3.2, 3.2), boule("#4fa35c", -30, 21, 13, 15, 7, 3, 24), boule("#4fa35c", 26, -7, 18, 13, 6, 3, -34),
            tour_de("#8f1024", (62, -6, 14), (0.8, -0.2, 0.55), (0, 4), (4, 14), (12, 21), (24, 22), (24, 19), (12, 14)), tour_de("#d61f3c", (62, -6, 14), (0.8, -0.2, 0.55), (4, 12), (14, 18), (27, 17), (27, 13), (14, 10)), tour_de("#f0465c", (62, -6, 14), (0.8, -0.2, 0.55), (10, 11), (20, 12), (30, 9), (30, 5), (22, 3)), tourne=3, vite=1.8),
        "Brin de blé": vit((8, 6), courbe("#c4933c", (4, 4, -4), (36, 16, 26), (88, -12, 40), 2.6, 2), *[boule("#f2c44e", x, y, z, 11, 5.5, 5.5, a) for x, y, z, a in ((64, -5, 38, -60), (74, 5, 42, 10), (78, -15, 40, -62), (88, -5, 45, 4), (97, -20, 43, -38))], tourne=7, vite=2.2),
        "Bec": [boule("#e5760f", 0, 14, 6, 27, 9, 27, flags="j", gloss=0.4), boule("#ffa22e", 0, 1, 8, 42, 14, 38, gloss=0.5), boule("#a84c06", -8, -8, 32, 3, 2, 3, gloss=0), boule("#a84c06", 8, -8, 32, 3, 2, 3, gloss=0)],
        "Tétine": vit((0, 3), boule("#4cc3cc", 0, 3, 5, 38, 21, 8, gloss=0.8), boule("#ffd34f", 0, 3, 12, 13, 13, 8, gloss=0.7), anneau("#ff8fae", 0, 18, 22, 16, 4), gonfle=0.05, vite=3.4),
        "Cerises": vit((16, 6), courbe("#3f7d3a", (14, 4, -2), (26, 16, 24), (32, 34, 26), 2, 2), courbe("#3f7d3a", (14, 4, -2), (44, 6, 24), (60, 26, 26), 2, 2), boule("#5cbc58", 34, 1, 18, 17, 7, 2.5, -10), *[boule("#d81a38", x, y, 27, 14.5, gloss=1) for x, y in ((32, 45), (61, 37))], tourne=8, vite=2.3),
        "Fraise": vit((0, 4), tour_de("#ee2c48", (0, -14, 22), (0, 1, 0), (0, 0), (2, 14), (8, 22), (18, 24), (30, 19), (42, 8), (46, 0), gloss=0.7), *[boule("#ffe08a", *p, 1.7, 2.6, 1.7, gloss=0) for h, r, k in ((0, 24, 0), (10, 23, 1), (19, 17.5, 0)) for a in range(k * 26, 360, 52) for p in [(math.sin(math.radians(a)) * r, h, 22 + math.cos(math.radians(a)) * r)]],
            *[boule("#4aa84a", math.sin(math.radians(a)) * 11, -14, 22 + math.cos(math.radians(a)) * 11, 9, 2.6, 5, 0) for a in range(0, 360, 60)], tube("#2f7d3a", (0, -13, 22, 2.4), (3, -24, 24, 2)), tourne=5, gonfle=0.04, vite=3),
        "Brosse à dents": [*vit((0, 4), courbe("#2fa9b8", (-6, 6, 6), (40, 8, 34), (98, 26, 30), 4.4, 5, gloss=0.8), plaque(WHITE, 4, 14, box(-26, -4, 32, 12, 4)), dx=8, vite=9), *vit((-6, 8), *[boule("#f4fbff", x, y, z, r, gloss=0.3) for x, y, z, r in ((-26, 6, 8, 10), (-10, 13, 11, 12), (7, 14, 11, 11), (22, 9, 9, 8), (-34, 24, 3, 5), (-20, 31, 3, 4))], gonfle=0.06, vite=6)],
        "Pipe à bulles": [*vit((12, 6), courbe("#2b1a14", (4, 4, -8), (16, 10, 8), (26, 17, 17), 4.6, 4.2, gloss=0.9), anneau(GOLD, 27, 18, 18, 1, 5), courbe("#8a4a24", (26, 17, 17), (42, 34, 32), (60, 32, 42), 5, 9, gloss=0.7),
                tour_de("#8a4a24", (62, 44, 43), (0.06, -1, 0.04), (0, 0), (2, 9), (7, 16), (16, 20.5), (28, 21), (38, 19), (44, 19.5), (45, 18), (45, 15), (39, 14.5), gloss=0.8), tour_de("#c98a4c", (62, 44, 43), (0.06, -1, 0.04), (41.5, 20.3), (45.6, 20.3), (46, 18), (46, 14.8), gloss=0.7), tour_de("#a9def5", (62, 44, 43), (0.06, -1, 0.04), (41, 15), (42, 0), gloss=0.9), tourne=3, vite=1.8),
            *[one for x, y, z, r, q in ((66, -15, 45, 11, 0), (86, -38, 52, 8, 1.3), (58, -54, 40, 6, 2.6), (78, -72, 46, 4.5, 3.9)) for one in vit((x, y), bille(x, y, z, r), dx=4, dy=9, vite=1.7, phase=q)]],
        "Sifflet": [*vit((0, 6), tour_de("#f0384f", (-15, 16, 34), (1, 0, 0), (0, 0), (0, 21), (3, 23), (27, 23), (30, 21), (30, 0), gloss=0.9), plaque("#c81f38", -4, 40, box(-12, -10, 24, 13, 4)), boule("#4a0814", 0, -5.5, 22, 9, 2.4, 6, gloss=0), anneau(GOLD, 0, 41, 40, 6, 2), tourne=3, vite=11), *vit((40, -8), *[tube(WHITE, (a, b, 34, 1.8), (c, d, 38, 1.8), flags="l") for a, b, c, d in ((26, -8, 38, -18), (28, 2, 44, 0), (-26, -8, -38, -18), (-28, 2, -44, 0))], gonfle=0.2, vite=9)],
        "Os": vit((0, 10), tube("#fff3dc", (-42, 9, 12, 8), (0, 9, 20, 7), (42, 9, 12, 8)), *[boule("#fff8e8", s * 47, y, 10, 11.5, gloss=0.4) for s in (-1, 1) for y in (0, 18)], tourne=5, dy=2, vite=3.4),
        "Cookie": vit((30, 12), plaque("#d99a52", 8, 19, "M 16 -9 C 27 -18 47 -16 55 1 C 64 18 54 38 35 41 C 20 43 7 35 4 24 C 13 25 18 19 14 14 C 22 12 22 1 16 -9 Z"), *[boule("#4a2412", x, y, 19, r, r * 0.85, 2.6, gloss=0.6) for x, y, r in ((32, -4, 5), (45, 8, 5.4), (30, 14, 4.8), (43, 25, 5), (24, 31, 4.4))], tourne=5, vite=2.2),
        "Défenses": [*[courbe("#fff0cc", (s * 27, 7, -4), (s * 30, -4, 30), (s * 37, -30, 16), 8.5, 1.2, gloss=0.7, flags="j") for s in (-1, 1)], tour_de("#e9a92c", (28, 0, 12), (0.1, -1, 0.35), (-3, 9), (3, 9), (3, 7), gloss=0.9, flags="j")],
    },
    "tete": {
        "Licorne": corne(),
        "Cornes": [p for s in (-1, 1) for p in vit((s * 92, 180), tube("#d23a4c", *[(s * ((1 - k) ** 2 * 80 + 2 * k * (1 - k) * 172 + k * k * 134), (1 - k) ** 2 * 186 + 2 * k * (1 - k) * 158 + k * k * 50, -30 + 22 * k, 31 * min(1, k / 0.14) ** 0.5 * (1 - 0.9 * k)) for k in (0, 0.008, 0.03, 0.07, 0.11, *[i / 14 for i in range(2, 15)])], gloss=0.7),
            *[tube("#8f1f2c", *[(x + math.cos(a * math.tau / 14) * q, y + math.cos(a * math.tau / 14) * q * s * -0.25, z + math.sin(a * math.tau / 14) * q, 2.6) for a in range(15)], flags="o") for x, y, z, q in ((s * 135, 128, -18, 17), (s * 142, 100, -13, 11.6))], tourne=3, vite=1.7)]
            + [p for s in (-1, 1) for p in vit((s * 134, 50), *[tour_de(c, (s * 134, 60, -8), (0, -1, 0), (0, 0), (4, 11 * k), (14 * k, 12 * k), (30 * k, 5 * k), (42 * k, 0.6), flags="l") for c, k in (("#ff7a34", 1), ("#ffd34f", 0.6))], gonfle=0.12, tourne=4, vite=8, phase=s)],
        # Sa visière, en volume : plate, elle se coupait de profil.
        "Casquette": vit((0, 190), *plongee([boule("#1c2a5c", 0, 187, 84, 109, 4, 82, gloss=0.2), boule("#4a68c8", 0, 180, 84, 112, 7, 84, gloss=0.35),
            tube("#a9bcf6", *[(103 * math.sin(math.radians(a)), 177, 84 + 75 * math.cos(math.radians(a)), 1.6) for a in range(-80, 81, 10)])]), dy=1.5, vite=2),
        "Auréole": vit((0, 44), *plongee([anneau("#ffd34f", 0, 44, 0, 84, 8.5, gloss=1, couche=True)]), dy=5, vite=1.6),
        "Casque": [tube("#565c70", *[(math.sin(math.radians(a)) * 146, 214 - math.cos(math.radians(a)) * 128, 0, 10) for a in range(-90, 91, 9)], gloss=0.7)]
            + [p for s in (-1, 1) for p in (tour_de("#2b2e38", (s * 126, 243, 0), (s, 0, 0), (0, 0), (0, 40), (12, 44), (18, 40), gloss=0.3), tour_de("#565c70", (s * 144, 243, 0), (s, 0, 0), (0, 40), (13, 38), (17, 33), gloss=0.7),
                tour_de("#ff502b", (s * 160, 243, 0), (s, 0, 0), (0, 32), (6, 30), (9, 24), (9, 0), gloss=0.6), *vit((s * 169, 243), tour_de("#ffd0a8", (s * 168, 243, 0), (s, 0, 0), (0, 13), (3, 11), (3, 0), flags="l"), gonfle=0.2, vite=6))],
        "Sorcière": plongee([tour_de("#38205c", (0, 178, 0), (0, -1, 0), (0, 0), (0, 146), (5, 152), (9, 146), (13, 90), gloss=0.2), tour_de("#5b3591", (0, 178, 0), (0, -1, 0), (9.2, 146), (14, 88), gloss=0.2),
            *vit((0, 168), tube("#5b3591", (0, 172, 0, 91), (-2, 148, 0, 83), (-3, 118, 0, 71), (0, 88, 0, 57), (8, 60, 0, 43), (22, 36, 0, 31), (42, 20, 2, 21), (62, 16, 4, 13), (78, 24, 5, 7), (86, 36, 5, 2), gloss=0.25), boule("#ffd34f", 86, 42, 5, 7, gloss=1), tourne=1.6, vite=1.5),
            tour_de("#ff7a34", (0, 169, 0), (-0.03, -1, 0), (0, 92), (24, 85.5), (24, 80), gloss=0.4),
            plaque(GOLD, 86, 98, "M -22 138 L 22 138 L 22 174 L -22 174 Z", gloss=0.9), plaque("#38205c", 96, 99, "M -11 147 L 11 147 L 11 165 L -11 165 Z")]),
        "Canard": vit((8, 176), boule("#ffcf33", 14, 158, 0, 84, 34, 58, gloss=0.4), courbe("#ffcf33", (64, 156, 0), (92, 150, 0), (104, 122, 0), 26, 5, gloss=0.4), boule("#ffcf33", -42, 94, 0, 43, 42, 41, gloss=0.5), *[boule("#efb21e", 30, 154, s * 52, 40, 18, 12, -10, gloss=0.3) for s in (-1, 1)],
            boule("#ff7a1f", -88, 101, 0, 22, 8, 19, -6, gloss=0.6), boule("#c9500a", -84, 107, 0, 17, 5, 15, -4), *[boule(INK, -66, 86, s * 32, 7.5, 8.5, 6, gloss=1) for s in (-1, 1)], *[boule(WHITE, -71, 82, s * 36, 2.4, gloss=0) for s in (-1, 1)], courbe("#ffcf33", (-42, 56, 0), (-38, 34, 0), (-20, 38, 0), 5, 2), tourne=3, vite=2.2, dy=4),
        # Le globe tourne, ses tempêtes avec lui ; deux lunes font le tour de l'anneau.
        "Planète": [*vit((0, 78), *plongee([*[tour_de(c, (0, 78, 0), (0.16, -1, 0.1), *[(64 * math.sin(math.radians(a)), 64 * math.cos(math.radians(a))) for a in (b + (e - b) * i / 3 for i in range(4))], gloss=0.5) for c, b, e in (("#c95f22", -90, -58), ("#f08a3c", -58, -42), ("#ffc98a", -42, -30), ("#f08a3c", -30, -14), ("#d9662a", -14, 2), ("#f08a3c", 2, 18), ("#ffc98a", 18, 34), ("#f08a3c", 34, 52), ("#ffb066", 52, 90))],
            *[tour_de(c, (0, 78, 0), (0.16, -1, 0.1), (-0.5, a), (1.5, a + 1), (1.5, b - 1), (-0.5, b), (-0.5, a), gloss=0.3) for c, a, b in (("#b58bff", 90, 108), ("#ffe0a8", 110, 117), ("#8b6fe0", 119, 126))]]), dy=5, vite=1.5),
            *vit((0, 78), *plongee([trait(encre, large, (0, 78, 0), *[(math.sin(c) * r, y, math.cos(c) * r) for i in range(13) for h in [i / 12 * math.tau] for y in [haut + math.sin(h) * ry] for r in [math.sqrt(max(0, 65 ** 2 - (y - 78) ** 2))] for c in [math.radians(cap + math.cos(h) * rx)]])
                for cap, haut, k in ((20, 92, 1), (150, 62, 0.8), (265, 96, 0.7)) for encre, large, rx, ry in (("#fff0c8", 5 * k, 15 * k, 7.5 * k), ("#e0502a", 7 * k, 7 * k, 2.6 * k))]), dy=5, vite=1.5, spin=0.9),
            *vit((0, 78), *plongee([boule("#9fe8ff", 138, 74, 0, 11, gloss=1), boule("#ffe08a", -136, 86, 0, 8, gloss=1)]), dy=5, vite=1.5, spin=1.7)],
        "Antennes": [tube("#1f6d5e", *[(math.sin(math.radians(a)) * 112, 180 - math.cos(math.radians(a)) * 44, math.cos(math.radians(a)) * 92 - 4, 7) for a in range(-84, 85, 12)], gloss=0.5)]
            + [p for s in (-1, 1) for p in vit((s * 58, 146), courbe("#2f8a78", (s * 58, 144, 56), (s * 78, 100, 24), (s * 116, 50, 14), 5, 4), boule("#7dffb0", s * 118, 44, 14, 20, gloss=1), tourne=9, vite=2.8, phase=s)],
    },
    "parure": {
        "Jetpack": [*reacteur(-1), *reacteur(1), plaque("#6b7388", -158, -128, box(-34, 222, 68, 74, 18), gloss=0.6), boule("#7dffb0", 0, 258, -158, 13, 13, 5, flags="l")],
        "Sac à dos": [plaque("#3a68c4", -196, -118, box(-76, 172, 152, 178, 44), gloss=0.35), plaque("#5f90f0", -218, -192, box(-56, 258, 112, 72, 20), gloss=0.35), tube("#ffd34f", (-46, 282, -219, 2.6), (46, 282, -219, 2.6)), tube("#ffd34f", (-62, 222, -197, 2.6), (62, 222, -197, 2.6)),
            plaque("#ffd34f", -223, -217, star(0, 306, 15, 0.52), gloss=0.7), tube("#1f3f7a", (-22, 174, -156, 6), (-20, 154, -156, 6), (0, 146, -156, 6), (20, 154, -156, 6), (22, 174, -156, 6)), *vit((40, 282), tube("#c3cad9", (40, 283, -220, 1.6), (40, 294, -222, 1.6)), boule("#ff6f91", 40, 301, -222, 9, 9, 5), tourne=18, vite=2.8)],
    },
}


# --- Ce qui jaillit d'une bouche ---------------------------------------------------------------
# Du feu ou de l'eau qui coule pour de bon : chaque image se calcule, à plat comme en volume,
# et la voix la pousse (`jets` dans `skin.js`, `jets.rs`). Même repère que les objets en volume.

def nappe(encres, bord, chemin, large, vague, rapide, bombe, voix, filets, long, duree):
    """Une nappe d'eau, en bandes côte à côte le long de `chemin`. `encres` : [couleur, reflet].
    `bord` : la couleur de son liseré. `large` : sa demi-largeur, en haut et en bas. `vague` : de
    combien ses bords ondulent, et `rapide`, à quelle vitesse. `bombe` : elle s'avance au milieu.
    `voix` : ce qu'elle ajoute à sa largeur. Des `filets` clairs, longs de `long`, dévalent
    chaque bande en `duree` secondes."""
    a, b, c = chemin
    return ["nappe", [[bord, bord], *[list(e) for e in encres]], [*a, *b, *c, *large, vague, rapide, bombe, voix, filets, long, duree]]


SOUFFLE = ((2, 9, 0), (62, 14, 62), (150, -16, 92))
CHUTE = ((0, 5, -4), (0, -2, 34), (0, 57, 30))
JETS = {
    "Bouche cosmique": [
        # Un souffle de nébuleuse, puis des étoiles qui s'en vont en tournoyant.
        grains([["#8a4bff", 1, 1, 0.3], ["#ff6ad0", 0.72, 1, 0.3], ["#6fe3ff", 0.42, 0.9, 0.35]], 9, 2.4, ((0, 16, 20), (26, 6, 66), (88, -44, 84)), (5, 17, 0.5, 3), (12, 24, 0.5), voix=(0.35, 0.3), vague=12),
        grains([["#ffffff", 1, 1, 1], ["#ffe9a8", 1, 1, 1], ["#9fe8ff", 1, 1, 1], ["#ffb0ec", 1, 1, 1]], 13, 2.1, ((0, 16, 24), (34, 8, 70), (112, -58, 88)), (1.5, 8.5, 0.45, 1), (14, 34, 0.7), voix=(0.35, 0.3), vague=14, forme=1, une=True),
    ],
    "Souffle de feu": [
        # Une fumée qui s'en va et des braises, derrière le feu.
        grains([["#8d7c88", 1, 1, 0.34]], 7, 1.5, ((96, 0, 84), (150, -14, 96), (172, -74, 96)), (3, 13, 0.55, 2), (5, 16, 0.5), voix=(0.25, 0.3), vague=5, fond=True),
        grains([["#ffd23f", 1, 1, 1], ["#ff9420", 1, 1, 1], ["#ff6a1c", 1, 1, 1]], 11, 1.1, ((40, 10, 40), (130, 14, 90), (178, -62, 100)), (1, 3.8, 0.3, 0.4), (6, 46, 0.5), pointe=0.8, elan=0.75, voix=(0.3, 0.4), vague=9, une=True),
        grains([["#a81c0a", 1.2, 1, 1], ["#ff4d12", 1, 1, 1], ["#ff9420", 0.72, 0.9, 1], ["#ffd23f", 0.47, 0.74, 1], ["#fff7cf", 0.26, 0.55, 1]], 34, 0.7, SOUFFLE, (8, 21, 0.45, 2), (1, 30, 0.6), pointe=1.9, elan=0.85, voix=(0.3, 0.25), souffle=(0.3, 9), vague=8),
    ],
    "Cascade arc-en-ciel": [
        # Les gouttes et les éclats sautent de derrière l'eau ; l'écume couvre son pied.
        grains([["#ff6a80", 1, 1, 1], ["#ffb35a", 1, 1, 1], ["#ffe45e", 1, 1, 1], ["#7be08c", 1, 1, 1], ["#6cc4ff", 1, 1, 1], ["#c98bff", 1, 1, 1]], 16, 0.95, ((0, 50, 40), (0, -12, 54), (0, 58, 54)), (2, 4.6, 0.35, 2.4), (34, 92, 0.15), pointe=-0.9, voix=(0.35, 0.3), une=True),
        grains([["#ffffff", 1, 1, 1], ["#fff3b0", 1, 1, 1]], 7, 1.9, ((0, 34, 40), (0, 10, 48), (0, -8, 48)), (0.5, 10, 0.5, 0.5), (50, 84, 0.3), voix=(0.1, 0.3), forme=1, une=True),
        nappe([["#ff3d5a", "#ff9aa8"], ["#ff8a24", "#ffc98a"], ["#ffdb3d", "#fff6bf"], ["#4fd06a", "#b6f5bf"], ["#35a6f5", "#b0e2ff"], ["#5f6bf2", "#b9c0ff"], ["#b25cff", "#e6c4ff"]], "#5a2a9a", CHUTE, (23, 42), 2.6, 7, 9, 0.16, 2, 0.34, 0.62),
        grains([["#8ea6e6", 1.16, 1, 1], ["#d3e4ff", 1, 1, 1], ["#ffffff", 0.84, 1, 1]], 22, 1.5, ((0, 54, 36), (0, 47, 42), (0, 52, 42)), (4, 10.5, 0.45, 1), (30, 62, 0.13), elan=0.8, voix=(0.1, 0.3)),
    ],
}
# Le dessin à plat de ces objets s'efface devant eux.
TOUT = lambda flags, d: True
REMPLACES = {**{("bouche", nom): TOUT for nom in SOLIDES["bouche"]}, ("parure", "Jetpack"): lambda f, d: "k" in f, ("parure", "Sac à dos"): lambda f, d: "k" in f, ("tete", "Licorne"): lambda f, d: "f" in f, ("tete", "Auréole"): lambda f, d: "e" not in f, ("tete", "Casquette"): lambda f, d: "f" in f and min(d[1::2]) > 150, ("tete", "Planète"): lambda f, d: "c" not in f and max(d[0::2]) - min(d[0::2]) > 24,
             ("tete", "Casque"): lambda f, d: "r" not in f, **{("tete", nom): TOUT for nom in ("Cornes", "Sorcière", "Canard", "Antennes")}}


# Comment une partie d'un objet tourne avec une flamme en volume. Une zone du dessin
# (gauche, haut, droite, bas ; rien : tout l'objet), puis :
#   0, milieu, profondeur, largeur de profil : un objet à part entière, tenu par un point. Puis,
#      s'il y a lieu : 1 s'il se peint toujours, et de combien il descend en venant vers nous ;
#   1, recul, pente, dessin : des ailes ou une queue, qui partent en arrière. Dessin : 0, le
#      même partout ; 1, des ailes vues de dos ; 2, de face, où le corps en cache la racine ;
#   2 : une cape, qui tombe autour du corps ;
#   5 : posé sur la peau ;
#   6 : comme une barbe.
# Le milieu et la profondeur sont en rayons de 150, depuis le milieu de la flamme.
PENDU = lambda x=0.0, z=0.8, moins=0.7: [0, x, z, moins]
PEAU = [5]
AILES = ["Monarque", "Ailes d'ange", "Ailes de feu", "Ailes de chauve-souris", "Ailes de fée", "Ailes cosmiques", "Ailes mécaniques", "Ailes arc-en-ciel"]
CRAVATES = ["Cravate", "Cravate rouge", "Cravate noire", "Cravate à rayures", "Cravate à pois", "Cravate à damier", "Cravate à fleurs", "Cravate à cœurs", "Cravate écossaise", "Cravate à canards", "Cravate arc-en-ciel", "Cravate dorée", "Cravate galaxie"]
TENUES = {
    "lunettes": {nom: [(None, PEAU)] for nom in ("Pirate", "Loup", "Bandeau ninja", "Masque de nuit")},
    "tete": {
        "Gibus": [((230, 40, 345, 170), PENDU(0.42, 0.25))],
        "Noël": [((285, 100, 390, 230), PENDU(0.75, 0.1, 0.9))],
        "Fez": [((210, 30, 330, 190), PENDU(0.4, 0.2, 0.8))],
        "Mortier": [((262, 60, 370, 240), PENDU(0.72, 0.2, 0.8))],
        "Nœud": [(None, PENDU(0.45, 0.55, 0.7))],
        "Barrettes": [(None, PEAU)],
        "Nid": [("f", PENDU(0, 0.22, 0.1))],
    },
    "parure": {
        "Écharpe": [((255, 330, 320, 420), PENDU(0.58, 0.66))], "Boa": [((240, 325, 320, 440), PENDU(0.56, 0.7, 0.9))],
        "Papillon": [(None, PENDU())], "Nœud de satin": [(None, PENDU())], "Médaille": [(None, PENDU())],
        "Chaîne en or": [((160, 335, 240, 410), PENDU(0, 0.86, 0.8))], "Grelot": [((160, 338, 240, 410), PENDU(0, 0.86, 1))], "Pendentif cœur": [((160, 340, 240, 420), PENDU(0, 0.86, 0.8))],
        "Ras-de-cou": [((170, 335, 230, 400), PENDU(0, 0.86, 0.8))], "Collier de diamants": [((140, 350, 260, 430), PENDU(0, 0.86, 0.7))],
        "Créoles": [(None, PENDU(-0.93, 0.12, 0.8))], "Pendants": [(None, PENDU(-0.93, 0.12, 0.9))],
        "Bouée": [((300, 230, 410, 330), [*PENDU(0.95, 0.35, 0.8), 0, 45])], "Bandana": [((300, 310, 380, 390), PENDU(0.8, -0.1, 0.8))],
        "Joues roses": [(None, PEAU)],
        **{nom: [(None, [*PENDU(0, 0.72, 0.6), 1])] for nom in CRAVATES}, "Moustache": [(None, [6])], "Barbe": [(None, [6])],
        **{nom: [("bk", [1, 0.6, 0.42, 2]), ("k", [1, 0.6, 0.42, 1])] for nom in AILES},
        "Queue de renard": [("k", [1, 0.62, 0.5, 0])], "Queue de sirène": [("k", [1, 0.62, 0.5, 0])], "Tentacules": [("k", [1, 0.45, 0.5, 0])],
        "Cape": [("k", [2]), ((50, 240, 350, 380), PEAU)],
        "Jetpack": [("k", None), ((70, 320, 330, 380), PEAU)], "Sac à dos": [("k", None), (None, PEAU)],
    },
    "barbe": {nom: [((155, 320, 245, 440), PENDU(0, 0.7, 0.75))] for nom in ("Bouc", "Mouche", "Bouc pointu")},
}


def tenue(slot, nom, flags, d):
    """La façon dont cette couche tourne, s'il y en a une."""
    xs, ys = d[0::2], d[1::2]
    for ou, comment in TENUES.get(slot, {}).get(nom, []):
        if ou is None or (isinstance(ou, str) and all(f in flags for f in ou)) or (isinstance(ou, tuple) and ou[0] <= min(xs) and max(xs) <= ou[2] and ou[1] <= min(ys) and max(ys) <= ou[3]):
            return comment
    return None


def milieu(nom, layers):
    """Le milieu d'un chapeau qui penche, à chaque hauteur, tous les dix points. Vide s'il est droit."""
    if nom not in ("Noël", "Béret"):
        return []
    traits = [l for l in layers if not set(l[0]) & set("fqbn3") and len(l) < 7]
    g, d = etendue(traits, -1), etendue(traits, 1)
    haut, bas = min(d), max(d)
    m = [(d.get(y, 0) - g.get(y, 0)) / 2 for y in range(haut, bas + 1)]
    m = [sum(m[max(0, i - 9):i + 10]) / len(m[max(0, i - 9):i + 10]) for i in range(0, len(m), 10)]
    return [haut, 10, *[round(v, 1) for v in m]]


# Les volumes des nouveautés. Seuls leurs éclats restent dessinés.
SOLIDES["tete"].update(CHAPEAUX)
SOLIDES["parure"]["Ballons"] = DOS_BALLONS
REMPLACES.update({("tete", nom): lambda f, d: not set(f) & set("ec") for nom in CHAPEAUX})
REMPLACES["tete", "Aquarium"] = lambda f, d: not set(f) & set("ec") and max(d[0::2]) - min(d[0::2]) < 140 or "l" not in f
REMPLACES["parure", "Ballons"] = TOUT
AILES.append("Ailes de cristal")
TENUES["parure"].update({
    "Ailes de cristal": TENUES["parure"]["Ailes de fée"],
    "Queue de paon": [("k", [1, 0.62, 0.2, 0])],
    "Collier de coquillages": [((170, 363, 230, 430), PENDU(0, 0.86, 0.8))],
    "Collier lunaire": [((150, 345, 250, 432), PENDU(0, 0.86, 0.8))],
})
SOLIDES["bouche"].update(TENUS)
REMPLACES.update({("bouche", nom): TOUT for nom in TENUS})
TENUES["lunettes"]["Aurore boréale"] = [(None, PEAU)]
JETS["Souffle de glace"] = [
    # Une brume froide, des flocons qui tourbillonnent, puis le souffle et ses éclats.
    grains([["#bfe0f5", 1, 1, 0.34]], 8, 1.7, ((84, -2, 76), (150, -6, 96), (158, 20, 84)), (4, 17, 0.55, 3), (8, 26, 0.5), voix=(0.25, 0.3), vague=5, fond=True),
    grains([["#0f5fb0", 1.2, 1, 1], ["#2f9cf0", 1, 1, 1], ["#7fd4ff", 0.72, 0.92, 1], ["#c9f2ff", 0.48, 0.78, 1], ["#ffffff", 0.26, 0.6, 1]], 32, 0.8, ((2, 9, 0), (66, 10, 62), (138, 2, 82)), (7, 19, 0.5, 2.5), (1, 30, 0.6), pointe=1.7, elan=0.9, voix=(0.3, 0.25), souffle=(0.22, 7), vague=7),
    grains([["#ffffff", 1, 1, 1], ["#c9f2ff", 1, 1, 1], ["#7fd4ff", 1, 1, 1]], 15, 1.25, ((26, 8, 30), (110, 4, 84), (160, 12, 84)), (2, 9, 0.4, 2), (6, 62, 0.55), elan=0.85, voix=(0.3, 0.35), vague=10, forme=1, une=True),
]
JETS["Souffle d'étoiles"] = [
    grains([["#ff8fe8", 1, 1, 0.3], ["#8fd8ff", 1, 1, 0.3], ["#ffe08a", 1, 1, 0.3]], 9, 1.7, ((70, 2, 66), (146, -14, 96), (138, -44, 78)), (4, 16, 0.5, 3), (8, 34, 0.5), voix=(0.25, 0.3), vague=7, une=True, fond=True),
    grains([["#3a1290", 1.2, 1, 1], ["#7a35e8", 1, 1, 1], ["#e04fd8", 0.72, 0.9, 1], ["#ff9ae0", 0.47, 0.76, 1], ["#fff0ff", 0.25, 0.56, 1]], 32, 0.85, ((2, 9, 0), (62, 14, 62), (138, -18, 86)), (7, 20, 0.45, 2), (1, 30, 0.6), pointe=1.6, elan=0.88, voix=(0.3, 0.25), souffle=(0.22, 6), vague=10),
    grains([["#fff2b0", 1, 1, 1], ["#ffffff", 1, 1, 1], ["#9fe8ff", 1, 1, 1], ["#ffc4f4", 1, 1, 1], ["#ffd34f", 1, 1, 1]], 24, 1.5, ((20, 9, 26), (116, 12, 88), (138, -46, 78)), (2, 12, 0.45, 2), (6, 66, 0.55), elan=0.82, voix=(0.3, 0.4), vague=14, forme=1, une=True),
]

# Ce que `flamme.glsl` fait lui-même : une pierre taillée, de la glace, de la nacre, de l'or.
# Il tire les reflets d'une pierre de ses `TEINTES` ; incolore, elle lance des feux.
ECLATS = {**{nom: 1 for nom in PIERRES}, "Givrée": 2, "Nacre": 3, "Dorée": 4}


# Un petit motif tourne d'un bloc : au plus large, au plus haut.
MOTIF = (90, 120)
# Ceux-là couvrent tout le corps : leurs premières couches, des alvéoles ou des fêlures, suivent la peau.
ENROULES = {"Miel": len(alveoles()), "Écailles de dragon": len(ecailles_dragon()), "Kintsugi": 50, "Plasma": 2 + 12 * len(arc_electrique([(0, 0), (1, 1)], 1, WHITE, WHITE, 0))}


def cadre(d, width):
    """Le rectangle qu'occupe une couche."""
    p = lisse(d, 10)
    xs, ys = p[0::6], p[1::6]
    return min(xs) - width / 2, min(ys) - width / 2, max(xs) + width / 2, max(ys) + width / 2


def motifs(slot, nom, layers):
    """Les petits motifs, une fleur ou un sapin : des couches qui se touchent, et le point par
    lequel la peau les tient. Ils tournent sans s'étirer sur les côtés. Rend le point de chaque
    couche, ou rien."""
    groupes, d = [], None
    peau = ENROULES.get(nom, 0)
    if peau:
        return [None] * peau + motifs(slot, "", layers[peau:])
    for i, (flags, _, _, width, own, *reste) in enumerate(layers):
        d = own or d
        x, y, z, w = cadre(d, width)
        axe = reste[1] if len(reste) > 1 else None
        if "3" in flags or "x" in flags or axe not in (None, PEAU) or z - x > MOTIF[0] or w - y > MOTIF[1]:
            continue
        if slot == "tete" and axe != PEAU or slot == "parure" and "s" in flags:
            continue
        if slot == "lunettes":
            # Une branche ou une sangle file le long de la tête ; un rayon, une aile, non.
            loin, pres = max(abs(x - 199), abs(z - 199)), min(abs(x - 199), abs(z - 199))
            aile = nom in ("Séraphin", "Dragon") and pres > 95
            petit = "l" in flags and "v" not in flags and max(z - x, w - y) <= 46 and z - x < 2 * (w - y) and (loin + pres) / 2 > 105
            if axe or not (aile or petit):
                continue
        groupes.append(((x, y, z, w), [i], "m" in flags, "e" in flags))

    def force(a, b):
        """De combien deux motifs se recouvrent. Zéro : ils restent séparés."""
        (p, _, m, e), (q, _, n, f) = a, b
        u = min(p[0], q[0]), min(p[1], q[1]), max(p[2], q[2]), max(p[3], q[3])
        wide, high = min(p[2], q[2]) - max(p[0], q[0]), min(p[3], q[3]) - max(p[1], q[1])
        if m != n or e or f or min(wide, high) <= 0 or u[2] - u[0] > MOTIF[0] or u[3] - u[1] > MOTIF[1]:
            return 0
        return wide * high / min((r[2] - r[0]) * (r[3] - r[1]) for r in (p, q))

    while True:
        fort, a, b = max(((force(a, b), i, j) for i, a in enumerate(groupes) for j, b in enumerate(groupes[:i])), default=(0, 0, 0))
        if not fort:
            break
        (p, ps, m, _), (q, qs, _, _) = groupes.pop(a), groupes.pop(b)
        groupes.append(((min(p[0], q[0]), min(p[1], q[1]), max(p[2], q[2]), max(p[3], q[3])), ps + qs, m, False))
    out = [None] * len(layers)
    for (x, y, z, w), its, *_ in groupes:
        # Une longue rayure ou un circuit suivent la peau.
        pleins, libre = sum(layers[i][3] == 0 for i in its), set(layers[its[0]][0]) & set("ecrd")
        seul = 60 if slot == "parure" else 56 if libre or not pleins or not layers[its[0]][0].count("m") else 30
        if slot == "lunettes" or max(z - x, w - y) < seul or pleins > 1:
            for i in its:
                out[i] = [round((x + z) / 2), round((y + w) / 2)]
    return out


def sur_la_bouche(layers):
    """Ses poils couvrent-ils la bouche ? Ils s'ouvrent alors autour d'elle, et elle les suit
    quand la tête tourne : voir `flameFace`."""
    x, y = 200, 328
    for flags, _, alpha, width, d, *_ in layers:
        p = lisse(d, 10)
        p, dedans = list(zip(p[0::6], p[1::6])), False
        for (a, b), (c, e) in zip(p, p[1:] + p[:1]):
            if (b > y) != (e > y) and x < a + (c - a) * (y - b) / (e - b):
                dedans = not dedans
        if dedans and not width and alpha > 0.5:
            return True
    return False


def tidy(slot, items):
    out = []
    for name, layers in items:
        done, avant, vifs = [], None, {}
        if slot == "barbe":
            layers = epouse(name, layers)
        # Cette barbe cacherait-elle le haut d'une cravate ?
        longue = (slot == "barbe" or (slot, name) == ("parure", "Barbe")) and any(y > 375 and 150 < x < 250 for one in layers for x, y in zip(one[4][0::2], one[4][1::2]))
        for flags, color, alpha, width, d, *vie in layers:
            vie, axe, vif = [v for v in vie[:1] if v], (vie[1:] or [None])[0], (vie[2:] or [None])[0]
            axe = axe or tenue(slot, name, flags, d)
            if slot == "matiere" and not vif and (d == path(SHEEN) or "x" in flags or (name in ECLATS and "e" not in flags and "c" not in flags)):
                flags += "3"
            if (slot, name) in REMPLACES and not vif and "3" not in flags and REMPLACES[slot, name](flags, d):
                flags += "3"
            # De dos, on ne voit ni lunettes ni moustache ; une écharpe, si.
            if slot not in ("tete", "matiere", "yeux", "bouche") and "s" not in flags and "f" not in flags and not (slot == "tatouage" and "q" in flags):
                flags += "f"
            if slot == "barbe" and color not in PAS_POIL:
                flags += "w"
            if longue:  # Sans b : ce n'est pas une cravate.
                flags += "i"
            if slot == "parure" and name in COU and "s" in flags:
                flags += "j"
            if name in ONDULE and slot == "matiere" and not vie:
                vie = [[200, 246, 0, 1.5, round(len(done) * 0.6 % 6.3, 1), 0.012, 0, 2.5, 0]]
            assert len(d) % 6 == 2, name
            num = lambda v: int(v) if v == int(v) else v
            d = [num(round(v, 1)) for v in d]
            # Un cerne et son aplat suivent le même chemin : il ne s'écrit qu'une fois.
            meme, avant = slot in ("tatouage", "maquillage") and d == avant, d
            done.append([flags, color, alpha, width, [] if meme else d, *([num(v) for v in one] for one in vie), *([None] if axe and not vie else []), *([axe] if axe else [])])
            if vif:
                vifs[len(done) - 1] = vif
        if slot in ("matiere", "lunettes", "parure", "tete"):
            for i, (one, motif) in enumerate(zip(done, motifs(slot, name, done))):
                # Une couche vive suit la peau : ses formes naissent partout.
                if motif and i not in vifs:
                    one += [None, []][len(one) - 5:] + [motif]
        for i, vif in vifs.items():
            done[i] += [None, [], []][len(done[i]) - 5:] + [vif]
        out.append([name, done])
    return out


def main():
    all_ = {"lunettes": tidy("lunettes", LUNETTES), "tete": tidy("tete", TETE), "parure": tidy("parure", PARURE), "outil": tidy("outil", OUTILS), "matiere": tidy("matiere", MATIERES), "barbe": tidy("barbe", BARBES),
            "tatouage": tidy("tatouage", TATOUAGES), "maquillage": tidy("maquillage", MAQUILLAGES), "yeux": tidy("yeux", YEUX), "bouche": tidy("bouche", [(name, layers) for name, _, _, layers in BOUCHES])}
    assert all(n < len(RARETES) for items in NIVEAUX.values() for n in items)
    for slot, items in all_.items():
        assert len(ANCIENS.get(slot, [])) + len(items) == len(NIVEAUX[slot]), slot
    names = {slot: ANCIENS.get(slot, []) + [name for name, _ in items] for slot, items in all_.items()}
    for (_, base, detail, _), item in zip(BOUCHES, all_["bouche"]):
        item[1:1] = [base, detail]
    number = lambda slot, name: names[slot].index(name) + 1
    packs = []
    for name, worn in PACKS:
        skin = [number(slot, worn[slot]) if slot in worn else 0 for slot in SLOTS]
        while not skin[-1]:
            skin.pop()
        packs.append([name, skin])
    plan = json.loads((ROOT / "assets/outils/plan.json").read_text(encoding="utf-8"))
    images = []
    for name, case in zip(names["outil"], plan["repos"]["cases"]):
        o = plan["outils"][name]
        images.append(["b" * (name in DERRIERE) + "l" * (name in LUMINEUX), o["place"], [o["colonnes"], o["images"], o["cadence"]], case])
    dump = lambda v: json.dumps(v, ensure_ascii=False, separators=(",", ":"))
    lines = [f'"niveau_max":{NIVEAU_MAX}', f'"raretes":{json.dumps(RARETES, ensure_ascii=False, separators=(",", ":"))}', f'"niveaux":{json.dumps(NIVEAUX, separators=(",", ":"))}']
    lines += [
        f'"retires":{dump(RETIRES)}',
        f'"saisons":{dump({slot: [number(slot, name) for name in only] for slot, only in SAISONS.items()})}',
        f'"endroits":{dump({slot: [nom for nom in where if nom != "Seul"] for slot, where in ENDROITS.items()})}',
        f'"paires":{dump({slot: paires(slot, names[slot]) for slot in ENDROITS})}',
        f'"couvre":{dump([number("tete", name) for name in COUVRE])}',
        f'"cache":{dump([number("lunettes", name) for name in CACHE])}',
        f'"cache_gauche":{dump([number("lunettes", name) for name in CACHE_GAUCHE])}',
        f'"cache_bouche":{dump([n for n, (_, layers) in enumerate(BARBES, 1) if sur_la_bouche(layers)])}',
        f'"images":{dump(images)}',
        f'"repos":{dump(plan["repos"]["taille"])}',
        f'"gestes":{dump([GESTES.get(name, TENU) for name in names["outil"]])}',
        f'"teintes":{dump([TEINTES[name] for name in names["matiere"]])}',
        f'"packs":{dump(packs)}',
        f'"visages":{dump([[number(slot, name) if name else 0 for slot, name in zip(("yeux", "bouche", "parure"), face)] for face in VISAGES])}',
        f'"poils":{dump(POILS)}',
        f'"coupe":{dump(COUPES)}',
        f'"eclats":{dump([ECLATS.get(name, 0) for name in names["matiere"]])}',
        f'"milieux":{dump([milieu(item[0], item[-1]) for item in all_["tete"]])}',
        f'"solides":{dump({slot: {str([item[0] for item in all_[slot]].index(name) + 1): solide(pieces) for name, pieces in objets.items()} for slot, objets in SOLIDES.items()})}',
        f'"jets":{dump({str([item[0] for item in all_["bouche"]].index(name) + 1): jets for name, jets in JETS.items()})}',
    ]
    for slot, items in all_.items():
        rows = ",\n".join(json.dumps(i, ensure_ascii=False, separators=(",", ":")) for i in items)
        lines.append(f"{json.dumps(slot)}:[\n{rows}\n]")
    to = ROOT / "assets/accessoires.json"
    to.write_text("{" + ",\n".join(lines) + "}\n", encoding="utf-8")
    print(to, to.stat().st_size, {k: len(v) for k, v in all_.items()})


if __name__ == "__main__":
    main()

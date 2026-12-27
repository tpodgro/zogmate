#!/usr/bin/env python3
"""Dessine les accessoires des flammes, pour l'application et le client web.

Un seul dessin, lu par les deux : `assets/accessoires.json`.

    python3 tools/gen-accessoires.py

Repère : celui de `flame.rs`. Les yeux sont en (138, 246) et (262, 246), la
bouche vers y = 313, le haut du crâne à y = 128, le pied à y = 368.

Un accessoire est une liste de couches, dans l'ordre où on les peint :
[drapeaux, couleur, opacité, épaisseur, points]. Une épaisseur nulle remplit la
forme. Les points sont un départ puis des courbes de Bézier : x, y, puis
six nombres par courbe. La couleur « F » est celle de la flamme.

Drapeaux : m, la couche a sa jumelle en miroir ; v, un verre (le Cyclope n'en
porte qu'un, au milieu) ; b, derrière la flamme ; f, invisible de dos ; u, sous
le visage ; s, posé au pied, sans suivre le visage ; o, trait fermé ; k, dans le
dos, donc devant la flamme quand on la voit de dos ; l, une lumière, que le lieu
n'assombrit pas. Trois font vivre un objet : c, il scintille ; d, il flotte ; a,
il bat comme une aile ; r, il monte et s'efface, comme une bulle ; t, il tourne
sur lui-même ; q, il ne se voit que de dos ; h, il suit la main. Le générateur ajoute w aux poils
d'une barbe : ils prennent la couleur choisie. Yeux et bouches ont les leurs.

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
    """Un chemin SVG (M, L, C, Q, Z) en départ et courbes."""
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


# --- Lunettes : le verre de gauche, son jumeau, puis le pont ----------------------------------

def bridge(color, width=9, y=236):
    return line(color, width, f"M 184 {y} Q 200 {y-12} 216 {y}")


def arm(color, width=9, y=232):
    return line(color, width, f"M 90 {y} L 63 {y-8}", "m")


SUN = "M 82 214 C 82 208 86 206 92 206 L 178 208 C 188 208 192 212 191 220 C 189 266 172 292 138 292 C 102 292 84 262 82 214 Z"
PILOT = "M 88 218 C 96 206 172 204 186 216 C 194 240 182 296 142 296 C 104 296 80 254 88 218 Z"
SQUARE = box(86, 202, 102, 86, 20)

LUNETTES = [
    ("Rondes", [
        fill(WHITE, oval(138, 246, 50), "mv", 0.2),
        line(GOLD, 9, oval(138, 246, 50), "mvo"),
        bridge(GOLD), arm(GOLD),
    ]),
    ("Noires", [
        arm(INK, 13, 222), line(INK, 13, "M 184 218 Q 200 212 216 218"),
        fill(INK, SUN, "mv"),
        fill(WHITE, "M 104 218 L 130 218 L 108 262 C 100 250 97 236 97 224 Z", "v", 0.26),
        fill(WHITE, "M 142 218 L 154 218 L 126 280 C 122 278 118 275 115 272 Z", "v", 0.16),
        fill(WHITE, "M 226 218 L 252 218 L 230 262 C 222 250 219 236 219 224 Z", "", 0.26),
        fill(WHITE, "M 264 218 L 276 218 L 248 280 C 244 278 240 275 237 272 Z", "", 0.16),
    ]),
    ("Aviateur", [
        arm(GOLD, 7, 226), line(GOLD, 7, "M 180 222 L 220 222"), line(GOLD, 7, "M 184 238 Q 200 230 216 238"),
        fill("#1f4a4a", PILOT, "mv"),
        fill("#5fa79b", "M 92 224 C 100 212 170 211 183 221 C 186 232 185 243 181 254 C 150 240 116 240 92 250 C 89 240 89 232 92 224 Z", "mv", 0.75),
        line(GOLD, 7, PILOT, "mvo"),
    ]),
    ("Carrées", [
        fill(WHITE, SQUARE, "mv", 0.2),
        line(INK, 14, SQUARE, "mvo"),
        line(INK, 14, "M 190 232 L 210 232"), arm(INK, 14, 222),
        fill(CREAM, box(190, 220, 20, 26, 4)),
        line("#cfc8b8", 3, "M 194 229 L 206 227"), line("#cfc8b8", 3, "M 194 239 L 206 237"),
    ]),
    ("Cœurs", [
        arm("#b3203f", 9, 224), bridge("#b3203f", 10, 232),
        fill("#b3203f", heart(138, 246, 62), "mv"),
        fill("#ff4f73", heart(138, 245, 51), "mv"),
        fill(WHITE, oval(112, 224, 13, 8, -35), "v", 0.6),
        fill(WHITE, oval(236, 224, 13, 8, -35), "", 0.6),
    ]),
    ("Étoiles", [
        arm("#c4801a", 9, 224), bridge("#c4801a", 10, 234),
        fill("#c4801a", star(138, 250, 68, 0.56), "mv"),
        fill("#ffd34f", star(138, 250, 55, 0.56), "mv"),
        fill(WHITE, oval(124, 232, 11, 7, -35), "v", 0.7),
        fill(WHITE, oval(248, 232, 11, 7, -35), "", 0.7),
    ]),
    ("Pixel", [
        fill("#101114", "M 60 212 L 340 212 L 340 230 L 326 230 L 326 248 L 312 248 L 312 266 L 298 266 L 298 280 L 240 280 L 240 266 "
             "L 226 266 L 226 248 L 212 248 L 212 230 L 188 230 L 188 248 L 174 248 L 174 266 L 160 266 L 160 280 L 102 280 L 102 266 "
             "L 88 266 L 88 248 L 74 248 L 74 230 L 60 230 Z"),
        *[fill(WHITE, f"M {x} {y} L {x+14} {y} L {x+14} {y+14} L {x} {y+14} Z")
          for a in (102, 240) for x, y in ((a, 230), (a + 14, 244), (a + 28, 230), (a + 28, 258))],
    ]),
    ("3D", [
        arm(CREAM, 14, 222),
        fill(CREAM, "M 78 200 L 322 200 C 330 200 334 204 333 212 L 326 280 C 325 288 320 292 312 292 L 236 292 C 224 292 214 268 200 268 "
             "C 186 268 176 292 164 292 L 88 292 C 80 292 75 288 74 280 L 67 212 C 66 204 70 200 78 200 Z"),
        fill("#e8374a", box(92, 214, 88, 62, 10)),
        fill("#23a6d8", box(220, 214, 88, 62, 10)),
        fill(WHITE, "M 104 220 L 124 220 L 104 254 Z", "", 0.35),
        fill(WHITE, "M 232 220 L 252 220 L 232 254 Z", "", 0.35),
    ]),
    ("Ski", [
        fill(INK, "M 58 224 C 62 214 70 210 78 210 L 78 272 C 68 272 60 264 57 254 Z", "m"),
        fill(CREAM, "M 104 190 C 150 180 250 180 296 190 C 324 196 334 216 332 244 C 330 280 312 300 280 300 C 248 300 226 282 200 282 "
             "C 174 282 152 300 120 300 C 88 300 70 280 68 244 C 66 216 76 196 104 190 Z"),
        fill("#ff7a34", "M 108 202 C 152 193 248 193 292 202 C 314 207 322 222 320 244 C 318 272 304 288 280 288 C 250 288 228 270 200 270 "
             "C 172 270 150 288 120 288 C 96 288 82 272 80 244 C 78 222 86 207 108 202 Z"),
        fill("#ffb45a", "M 108 202 C 152 193 248 193 292 202 C 306 205 314 212 317 222 C 270 210 130 210 83 222 C 86 212 94 205 108 202 Z"),
        fill("#c93a5a", "M 82 254 C 130 244 270 244 318 254 C 313 276 300 288 280 288 C 250 288 228 270 200 270 C 172 270 150 288 120 288 C 100 288 87 276 82 254 Z", "", 0.6),
        fill(WHITE, "M 116 208 L 148 204 L 108 268 C 98 262 92 252 91 240 Z", "", 0.4),
        fill(WHITE, "M 160 204 L 172 203 L 128 276 L 118 274 Z", "", 0.3),
    ]),
    ("Monocle", [
        line("#c4963a", 4, "M 100 288 C 70 300 74 330 92 352"),
        fill(WHITE, oval(138, 246, 52), "v", 0.24),
        line(GOLD, 11, oval(138, 246, 52), "vo"),
        fill(WHITE, "M 112 214 L 128 208 L 106 262 C 98 250 98 230 112 214 Z", "v", 0.4),
        fill(GOLD, oval(99, 286, 8)),
    ]),
    ("Pirate", [
        line(INK, 10, "M 64 264 C 120 214 250 172 320 178"),
        fill(INK, "M 92 212 C 118 196 164 196 186 212 C 194 262 172 296 140 298 C 106 296 84 262 92 212 Z", "v"),
        line("#3a3d47", 5, "M 104 222 C 124 212 156 212 175 222", "v"),
        fill(CREAM, oval(139, 246, 17, 15), "v"),
        fill(CREAM, box(130, 254, 18, 14, 4), "v"),
        fill(INK, oval(132, 247, 4.5, 5), "v"), fill(INK, oval(146, 247, 4.5, 5), "v"),
    ]),
    ("Visière", [
        fill("#2b2e38", box(46, 214, 34, 62, 12), "m"),
        fill("#14161f", "M 70 208 C 140 192 260 192 330 208 C 338 212 338 262 328 274 C 290 292 240 288 222 276 C 210 268 190 268 178 276 C 160 288 110 292 72 274 C 62 262 62 212 70 208 Z"),
        fill("#20e0e6", "M 80 222 C 144 208 256 208 320 222 C 324 230 323 246 318 254 C 256 242 144 242 82 254 C 77 246 76 230 80 222 Z", "l"),
        fill("#b9fbff", "M 88 228 C 148 216 252 216 312 228 L 312 234 C 252 222 148 222 88 234 Z", "lc"),
        line("#ff3fa4", 5, "M 88 270 C 120 278 150 276 172 266", "ml"),
    ]),
    ("Flammèches", [
        arm("#8f1f12", 10, 226), bridge("#8f1f12", 11, 238),
        fill("#8f1f12", "M 138 306 C 96 306 74 276 80 240 C 82 222 78 206 70 192 C 92 196 104 206 108 216 C 112 198 110 182 100 166 C 128 176 142 194 146 212 C 154 202 156 188 152 174 C 178 192 196 222 194 252 C 192 286 170 306 138 306 Z", "mv"),
        fill("#ff7a1f", "M 138 297 C 104 297 84 272 89 242 C 91 228 90 216 86 206 C 100 212 108 222 112 234 C 120 216 122 200 118 186 C 134 198 140 214 142 230 C 154 220 162 208 164 196 C 180 212 187 232 185 252 C 183 280 164 297 138 297 Z", "mvl"),
        fill("#ffd34f", "M 138 290 C 114 290 102 274 106 256 C 110 262 116 264 120 262 C 126 250 132 240 142 236 C 144 246 150 250 156 246 C 166 254 172 262 169 272 C 166 284 154 290 138 290 Z", "mvlc"),
    ]),
    ("Nébuleuse", [
        line("#ffe9a8", 7, "M 66 246 L 334 246", "l"),
        fill("#3a1f86", star(138, 246, 72, 0.62, points=8), "mv"),
        fill("#7a4bff", star(138, 246, 58, 0.66, points=8), "mvl"),
        fill("#1a1147", oval(138, 246, 35), "mv"),
        fill("#ff7ad9", "M 110 252 C 118 226 154 222 166 240 C 150 236 136 242 132 254 C 128 266 116 264 110 252 Z", "mvl", 0.8),
        fill("#6fe3ff", "M 166 244 C 164 268 134 276 116 266 C 134 264 144 258 146 248 C 150 240 162 238 166 244 Z", "mvl", 0.8),
        fill(WHITE, star(138, 248, 15, 0.3, points=4), "mvlc"),
        fill("#ffe9a8", star(74, 190, 13, 0.3, points=4), "mlc"), fill("#ffe9a8", star(196, 204, 10, 0.3, points=4), "lc"),
    ]),
    ("Œil de chat", [
        arm("#8c1540", 10, 220), bridge("#8c1540", 10, 234),
        fill("#8c1540", "M 62 192 C 98 200 150 200 186 214 C 198 236 182 288 142 290 C 100 292 78 262 76 232 C 74 216 68 204 62 192 Z", "mv"),
        fill("#ffd9e6", "M 88 216 C 116 212 150 214 176 224 C 182 244 168 276 142 278 C 112 280 92 256 90 232 Z", "mv", 0.9),
        fill("#5a2136", "M 88 216 C 116 212 150 214 176 224 C 178 234 176 244 172 252 C 146 236 116 230 91 240 Z", "mv", 0.55),
        *[fill("#ffe08a", oval(x, y, 4), "mv") for x, y in ((74, 200), (86, 204))],
    ]),
    ("Hippie", [
        arm(GOLD, 7, 236), bridge(GOLD, 7, 240),
        fill("#ff8a3d", oval(138, 248, 46), "mv", 0.9), fill("#ffc65c", "M 94 238 C 100 212 122 202 140 202 C 160 203 178 216 182 238 C 154 226 122 226 94 238 Z", "mv", 0.9),
        fill(WHITE, oval(118, 228, 12, 7, -35), "v", 0.6), fill(WHITE, oval(242, 228, 12, 7, -35), "", 0.6),
        line(GOLD, 7, oval(138, 248, 46), "mvo"),
    ]),
    ("Stores", [
        arm("#0f7f8f", 13, 222),
        fill("#12b5c9", box(84, 200, 106, 92, 22), "mv"), line("#12b5c9", 14, "M 186 222 L 214 222"),
        *[fill(INK, box(96, y, 82, 9, 4), "mv") for y in (213, 230, 247, 264)], fill(WHITE, box(94, 204, 60, 5, 2.5), "mv", 0.5),
    ]),
    ("Demi-lune", [
        arm("#8d97ab", 6, 252), line("#8d97ab", 6, "M 186 254 Q 200 244 214 254"),
        fill(WHITE, "M 92 252 L 184 252 C 184 280 164 298 138 298 C 112 298 92 280 92 252 Z", "mv", 0.22),
        line("#8d97ab", 7, "M 92 252 L 184 252 C 184 280 164 298 138 298 C 112 298 92 280 92 252 Z", "mvo"),
        line(WHITE, 4, "M 108 264 L 122 264", "mv"),
    ]),
    ("Natation", [
        line("#e8374a", 14, "M 60 236 L 92 242", "m"), line("#e8374a", 9, "M 180 240 Q 200 232 220 240"),
        fill("#0d2f5e", oval(138, 246, 54, 44, 8), "mv"), fill("#2a8be0", oval(138, 246, 44, 34, 8), "mv"),
        fill("#8fdcff", "M 98 236 C 108 216 150 212 172 226 C 150 226 118 232 100 250 Z", "mv", 0.85), fill(WHITE, oval(160, 264, 7, 5), "mv", 0.6),
    ]),
    ("Steampunk", [
        line("#4a2a16", 18, "M 60 226 L 92 238", "m"), fill("#8a5a2a", box(184, 232, 32, 22, 5)),
        fill("#6d3f12", oval(138, 246, 58), "mv"), fill("#c98a3a", oval(138, 246, 51), "mv"), fill("#2a1a10", oval(138, 246, 41), "mv"), fill("#3f8f7a", oval(138, 246, 36), "mv"),
        fill("#a8f0d4", "M 108 236 C 114 218 134 210 152 214 C 134 222 122 236 116 254 C 110 250 107 244 108 236 Z", "mv", 0.8),
        *[fill("#6d3f12", oval(138 + 46 * math.cos(a), 246 + 46 * math.sin(a), 4), "mv") for a in (math.radians(i * 60 + 30) for i in range(6))],
        line("#f0c070", 4, "M 98 224 C 108 206 128 198 146 200", "mv"),
    ]),
    ("Loup", [
        line("#3a1050", 8, "M 62 226 L 84 230", "m"),
        fill("#5b1a80", "M 200 226 C 168 196 104 188 58 204 C 62 244 82 290 130 296 C 164 298 184 278 200 270 C 216 278 236 298 270 296 C 318 290 338 244 342 204 C 296 188 232 196 200 226 Z"),
        fill("#8a35b8", "M 200 226 C 168 196 104 188 58 204 C 60 214 62 224 66 234 C 104 210 162 214 200 244 C 238 214 296 210 334 234 C 338 224 340 214 342 204 C 296 188 232 196 200 226 Z"),
        fill(WHITE, oval(138, 248, 34, 26), "m"), fill(INK, oval(140, 248, 15), "m"), fill(WHITE, oval(134, 242, 5), ""), fill(WHITE, oval(254, 242, 5), ""),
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
        *[fill(WHITE, move(oval(0, -42, 14, 22), i * 45, (0, 0), (138, 246)), "mv") for i in range(8)],
        fill("#ffc02e", oval(138, 246, 31), "mv"), fill("#e08a12", "M 108 254 C 118 272 158 272 168 254 C 166 270 154 277 138 277 C 122 277 110 270 108 254 Z", "mv", 0.8), fill(WHITE, oval(128, 234, 8, 5, -35), "mv", 0.7),
    ]),
    ("Bandeau ninja", [
        fill("#8f1622", "M 326 214 C 356 206 378 222 392 244 C 374 238 358 240 346 246 C 360 254 368 268 370 286 C 352 266 336 250 322 240 Z"),
        fill("#23262f", "M 60 202 C 140 186 260 186 340 202 C 344 240 338 280 326 296 C 250 306 150 306 74 296 C 62 280 56 240 60 202 Z"),
        fill("#c62a3d", "M 60 202 C 140 186 260 186 340 202 L 341 218 C 260 203 140 203 59 218 Z"),
        fill(WHITE, "M 96 238 C 122 222 160 232 178 256 C 158 274 112 272 96 238 Z", "m"), fill(INK, oval(142, 252, 13), "m"), fill(WHITE, oval(137, 247, 4), "m"),
    ]),
    ("Scanner", [
        fill("#2b2e38", box(46, 208, 36, 66, 12)), fill("#4b5060", box(52, 214, 14, 54, 6)), line("#2b2e38", 12, "M 76 222 L 104 210"),
        fill("#ff2e4d", box(88, 198, 104, 96, 22), "vl", 0.28), line("#ff6a7f", 6, box(88, 198, 104, 96, 22), "vol"),
        line("#ff6a7f", 3, "M 98 246 L 182 246", "vlc"), line("#ff6a7f", 3, "M 140 206 L 140 286", "vlc"), line("#ffd0d8", 4, oval(140, 246, 24), "volc"),
        fill("#7dffb0", oval(59, 226, 4.5), "lc"),
    ]),
    ("Cristal", [
        arm("#2b6fb0", 9, 226), bridge("#2b6fb0", 10, 236),
        fill("#2b6fb0", move(path("M 112 194 L 166 194 L 196 232 L 140 304 L 80 232 Z"), 0, (138, 246), (0, 4), 1.24), "mv"), fill("#7fdcff", move(path("M 116 203 L 162 203 L 185 232 L 140 290 L 92 232 Z"), 0, (138, 246), (0, 4), 1.24), "mvl"),
        fill(WHITE, move(path("M 116 203 L 138 203 L 122 232 L 92 232 Z"), 0, (138, 246), (0, 4), 1.24), "mvl", 0.85), fill("#4aa8ee", move(path("M 122 232 L 158 232 L 140 290 Z"), 0, (138, 246), (0, 4), 1.24), "mvl"), fill("#c9f3ff", move(path("M 138 203 L 158 232 L 122 232 Z"), 0, (138, 246), (0, 4), 1.24), "mvl"),
        fill(WHITE, star(92, 196, 14, 0.3, points=4), "lcd"), fill(WHITE, star(306, 286, 12, 0.3, points=4), "lcd"),
    ]),
    ("Éclipse", [
        line("#ffb52e", 6, "M 60 246 L 340 246", "l"),
        *[fill("#ff7a1f" if i % 2 else "#ffd34f", move(path("M -9 -44 L 0 -74 L 9 -44 Z"), i * 30, (0, 0), (138, 246)), "mvlc") for i in range(12)],
        fill("#ff9a2e", oval(138, 246, 52), "mvl"), fill("#fff2c2", oval(138, 246, 47), "mvl"), fill("#120a1c", oval(141, 247, 42), "mv"),
        fill("#5a2a80", "M 108 262 C 122 284 158 284 174 260 C 168 282 154 289 140 289 C 124 288 112 278 108 262 Z", "mv", 0.7),
        fill(WHITE, star(108, 214, 17, 0.25, points=4), "vlc"), fill(WHITE, star(232, 214, 17, 0.25, points=4), "lc"),
    ]),
]

# --- Sur la tête : posé vers y = 170 ----------------------------------------------------------

def devant(*layers):
    """Ce qui est posé sur le devant : de dos, le corps le cache."""
    return [[f + "f", c, a, w, d] for f, c, a, w, d in layers]


def depasse(*layers):
    """Sur le devant, mais plus haut que le corps : de dos, on le voit dépasser."""
    return devant(*layers) + [[f + "bq", c, a, w, d] for f, c, a, w, d in layers]


def ombre(y):
    """L'ombre que le bord d'un chapeau pose sur le front."""
    return fill("#1a0a10", f"M 74 {y-22} C 140 {y-8} 260 {y-8} 326 {y-22} C 318 {y+4} 262 {y+13} 200 {y+13} C 138 {y+13} 82 {y+4} 74 {y-22} Z", "f", 0.26)


TETE = [
    ("Casquette", [
        ombre(192),
        fill("#3f5bb5", "M 70 182 C 60 96 128 46 204 46 C 280 46 342 98 330 182 C 262 160 138 160 70 182 Z"),
        fill("#5f7bd6", "M 70 182 C 60 96 128 46 204 46 C 160 70 142 116 142 167 C 112 170 88 175 70 182 Z"),
        fill("#33499a", "M 330 182 C 342 98 280 46 204 46 C 256 66 280 112 280 169 C 298 172 316 176 330 182 Z"),
        line("#2f4690", 4, "M 142 167 C 142 116 160 70 204 47"), line("#2f4690", 4, "M 280 168 C 280 112 256 66 206 47"),
        fill("#2f4690", oval(204, 47, 15, 8)),
        fill(CREAM, oval(212, 112, 29), "f"),
        fill(ORANGE, "M 212 135 C 193 135 191 117 201 105 C 204 112 207 112 208 105 C 208 98 213 92 219 88 C 218 100 233 105 233 119 C 233 128 224 135 212 135 Z", "f"),
        fill("#1c2a5c", "M 142 184 C 220 160 332 164 392 198 C 404 206 398 220 382 217 C 306 200 220 202 154 212 C 134 210 128 192 142 184 Z", "f"),
        fill("#4a68c8", "M 142 176 C 220 152 332 158 392 193 C 402 200 396 210 382 207 C 306 190 220 192 154 202 C 134 200 128 184 142 176 Z", "f"),
        line("#7d97e8", 4, "M 152 182 C 226 164 318 168 376 194", "f"),
    ]),
    ("Bonnet", [
        ombre(198),
        fill("#ddd6c8", oval(200, 36, 33)), fill(CREAM, oval(194, 31, 28)),
        *[line("#ddd6c8", 4, d) for d in ("M 178 24 L 188 34", "M 200 14 L 200 28", "M 214 30 L 204 40")],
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
    ]),
    ("Fête", [
        ombre(196),
        fill("#7a5bd0", "M 96 184 L 192 8 C 196 0 206 0 210 8 L 304 184 C 240 202 160 202 96 184 Z"),
        fill("#ffd34f", "M 170 48 L 231 48 L 247 78 L 154 78 Z"), fill("#ff6f91", "M 140 104 L 261 104 L 279 138 L 121 138 Z"),
        *[fill(CREAM, oval(x, y, 9)) for x, y in ((130, 168), (177, 172), (224, 172), (271, 168), (201, 121))], fill("#5fd0c5", oval(160, 121, 8)), fill("#5fd0c5", oval(242, 121, 8)),
        fill("#2c1860", "M 210 8 L 304 184 C 284 190 262 194 240 196 L 203 2 C 206 3 208 5 210 8 Z", "", 0.22), fill(WHITE, "M 192 8 L 96 184 C 108 187 118 190 130 191 L 197 4 C 195 5 193 6 192 8 Z", "", 0.2),
        *[fill("#ffe9a8" if i % 2 else "#ffb52e", oval(104 + i * 16, 187 + 9 * math.sin(math.pi * i / 12), 10)) for i in range(13)],
        *[fill(c, move(path("M -5 0 C -9 -14 -5 -26 0 -34 C 5 -26 9 -14 5 0 Z"), a, (0, 0), (201, 10)), "d") for c, a in (("#ff6f91", -80), ("#ffd34f", -48), ("#5fd0c5", -16), ("#ff6f91", 16), ("#ffd34f", 48), ("#5fd0c5", 80))],
        fill(CREAM, oval(201, 10, 12)),
    ]),
    ("Cornes", [
        fill("#8f1f2c", "M 78 202 C 48 158 38 104 62 48 C 64 42 72 42 74 49 C 82 96 110 128 152 142 Z", "mb"),
        fill("#c93546", "M 78 202 C 48 158 38 104 64 48 C 62 104 78 146 112 176 Z", "mb"),
        line("#6f1420", 5, "M 58 130 C 72 130 84 124 94 114", "mb"),
        line("#6f1420", 5, "M 52 96 C 62 98 72 94 80 86", "mb"),
    ]),
    ("Oreilles", [
        fill("F", "M 62 208 C 54 160 56 112 66 66 C 68 56 78 54 86 61 C 118 88 146 114 168 142 Z", "mb"),
        fill(PINK, "M 78 172 C 72 146 73 116 79 90 C 102 108 122 126 138 144 Z", "mbf"),
    ]),
    ("Auréole", [
        line("#d99a2b", 13, "M 112 44 C 112 14 288 14 288 44", "b"),
        line("#ffd96b", 15, "M 112 44 C 112 74 288 74 288 44"),
        line("#fff2c2", 5, "M 124 52 C 144 66 200 68 236 63"),
    ]),
    ("Casque", [
        line("#4a4f60", 20, "M 60 240 C 36 74 364 74 340 240"),
        line("#7a8094", 6, "M 74 190 C 92 132 140 112 200 111"),
        fill("#4a4f60", box(40, 194, 44, 98, 20), "m"),
        fill("#2b2e38", box(68, 200, 18, 86, 9), "m"),
        fill(ORANGE, box(34, 206, 24, 74, 12), "m"),
        fill("#ff8a5f", box(38, 216, 7, 40, 3.5), "m"),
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
    ]),
    ("Chef", [
        ombre(196),
        fill("#d9d2c4", oval(108, 88, 54, 50)), fill("#d9d2c4", oval(292, 88, 54, 50)), fill("#e6dfd2", oval(200, 54, 74, 56)),
        fill("#fffaf0", oval(104, 82, 50, 44)), fill("#fffaf0", oval(284, 80, 50, 44)), fill("#fffaf0", oval(194, 48, 70, 50)),
        fill("#fffaf0", "M 84 104 L 316 104 L 312 150 L 88 150 Z"),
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
        fill("#ddd6c8", oval(358, 168, 27)), fill("#fffaf0", oval(354, 163, 23)),
    ]),
    ("Fleurs", [
        line("#3f7d4c", 9, "M 82 186 C 116 140 284 140 318 186"),
        fill("#5da36a", oval(116, 150, 17, 8, -50)), fill("#5da36a", oval(284, 150, 17, 8, 50)),
        fill("#5da36a", oval(178, 134, 15, 8, 20)), fill("#5da36a", oval(222, 134, 15, 8, -20)),
        *flower(90, 178, 24, "#ff8fae", turn=10), *flower(310, 178, 24, "#8fb4ff", turn=30),
        *flower(143, 151, 28, CREAM, turn=0), *flower(257, 151, 28, "#ffc85c", "#b5542a", turn=20),
        *flower(200, 142, 33, "#ff6f61", turn=-18),
    ]),
    ("Nœud", [
        fill("#c43f6b", "M 268 150 C 244 112 206 108 196 122 C 188 142 198 178 212 184 C 232 186 256 172 268 150 Z"),
        fill("#c43f6b", "M 268 150 C 292 112 330 108 340 122 C 348 142 338 178 324 184 C 304 186 280 172 268 150 Z"),
        fill("#ea6b94", "M 262 146 C 244 122 214 116 206 126 C 200 140 206 164 216 172 C 232 172 252 162 262 146 Z"),
        fill("#ea6b94", "M 274 146 C 292 122 322 116 330 126 C 336 140 330 164 320 172 C 304 172 284 162 274 146 Z"),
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
        fill("#b98a1e", star(200, 162, 24, 0.5), "f"), fill("#ffe08a", star(200, 161, 17, 0.5), "f"),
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
    ]),
    ("Astronaute", [
        fill("#d5d9e4", box(30, 206, 38, 76, 16), "m"), fill(ORANGE, box(36, 226, 14, 36, 7), "m"),
        fill("#9fd8ff", "M 200 40 C 306 40 352 122 350 214 C 348 306 290 352 200 352 C 110 352 52 306 50 214 C 48 122 94 40 200 40 Z", "", 0.17),
        line(CREAM, 15, "M 200 40 C 306 40 352 122 350 214 C 348 306 290 352 200 352 C 110 352 52 306 50 214 C 48 122 94 40 200 40 Z", "o"),
        line("#b9bfce", 5, "M 60 214 C 62 306 116 342 200 342 C 284 342 338 306 340 214"),
        fill(WHITE, "M 92 118 C 108 84 136 66 164 60 C 134 86 114 118 104 158 C 92 154 86 134 92 118 Z", "f", 0.5),
        fill(WHITE, oval(98, 184, 7, 12, 10), "f", 0.45),
        line("#d5d9e4", 6, "M 292 66 L 316 24"), fill(ORANGE, oval(318, 20, 11), "lc"),
    ]),
    ("Licorne", [
        fill("#ff8fc7", "M 96 190 C 60 150 74 104 118 98 C 100 122 112 146 134 156 Z"), fill("#9f8bff", "M 128 164 C 90 128 104 78 152 74 C 136 100 146 124 168 138 Z"),
        fill("#8fe3ff", "M 304 190 C 340 150 326 104 282 98 C 300 122 288 146 266 156 Z"), fill("#ffd98a", "M 272 164 C 310 128 296 78 248 74 C 264 100 254 124 232 138 Z"),
        *depasse(fill("#f7d774", "M 170 166 L 196 -8 C 198 -16 204 -16 206 -8 L 230 166 C 212 174 188 174 170 166 Z", "l"),
        fill("#fff3bf", "M 170 166 L 196 -8 C 198 -14 201 -15 202 -12 L 192 171 C 184 170 176 169 170 166 Z", "l"),
        *[line("#d79a2b", 5, f"M {201-w} {y+9} Q 200 {y+10} {200+w} {y-7}") for y, w in ((140, 25), (106, 20), (72, 15), (40, 10), (12, 6))]),
        fill("#ffc9e6", star(150, 28, 13, 0.3, points=4), "lcd"), fill("#c9f3ff", star(258, 44, 16, 0.3, points=4), "lcd"), fill("#fff2c2", star(240, -6, 9, 0.3, points=4), "lcd"),
    ]),
    ("Samouraï", [
        ombre(200),
        fill("#7c1220", "M 74 176 C 46 190 28 214 20 246 L 84 232 C 90 214 98 202 110 192 Z", "m"), *[line("#d99a2b", 5, d, "m") for d in ("M 34 222 C 48 208 68 198 92 194", "M 24 242 C 42 232 64 226 86 224")],
        fill("#1f222c", "M 72 176 C 66 90 132 46 200 46 C 268 46 334 90 328 176 C 254 156 146 156 72 176 Z"), fill("#343947", "M 72 176 C 66 90 132 46 200 46 C 158 66 136 112 134 164 C 112 167 90 171 72 176 Z"),
        *[line("#4c5265", 4, f"M {x} 162 Q {x+(200-x)*0.35} 92 200 50") for x in (106, 154, 246, 294)], fill(GOLD, oval(200, 47, 14, 8)),
        fill("#8c1524", "M 52 182 C 132 142 268 142 348 182 L 340 206 C 262 172 138 172 60 206 Z"), fill("#c62a3d", "M 52 182 C 132 142 268 142 348 182 L 345 191 C 264 154 136 154 55 191 Z"),
        *depasse(fill("#b47a18", "M 190 146 C 122 128 80 74 76 -10 C 108 54 146 90 194 108 Z", "m"), fill("#ffd15c", "M 190 138 C 130 120 92 76 80 10 C 112 64 148 96 194 110 Z", "m")),
        fill("#b47a18", oval(200, 126, 32), "f"), fill("#ffd15c", oval(200, 125, 27), "f"), fill("#c62a3d", oval(200, 125, 15), "cf"), fill("#ff8a8a", oval(195, 120, 4), "f", 0.8),
    ]),
    ("Glacier", [
        fill("#3f86c9", "M 112 126 L 100 60 L 140 106 L 166 34 L 200 98 L 234 34 L 260 106 L 300 60 L 288 126 Z", "b"),
        fill("#6fc3f5", "M 98 180 L 66 76 L 128 132 L 146 32 L 178 118 L 200 -8 L 222 118 L 254 32 L 272 132 L 334 76 L 302 180 C 240 194 160 194 98 180 Z", "l"),
        fill("#d6f4ff", "M 98 180 L 66 76 L 116 150 L 118 184 Z", "l"), fill("#d6f4ff", "M 146 32 L 178 118 L 170 170 L 150 168 Z", "l", 0.85),
        fill("#d6f4ff", "M 200 -8 L 200 188 L 184 176 L 178 118 Z", "l"), fill("#d6f4ff", "M 254 32 L 250 174 L 230 172 L 222 118 Z", "l", 0.7), fill("#d6f4ff", "M 334 76 L 290 166 L 272 132 Z", "l", 0.6),
        line(WHITE, 5, "M 98 180 C 160 194 240 194 302 180"),
        fill(WHITE, star(104, 34, 14, 0.3, points=4), "lcd"), fill(WHITE, star(300, 28, 17, 0.3, points=4), "lcd"), fill(WHITE, star(246, -8, 10, 0.3, points=4), "lcd"),
    ]),
    ("Soleil", [
        *[fill("#ff8a1f" if i % 2 else "#ffd34f", move(path("M -13 0 C -10 -34 -2 -50 0 -64 C 2 -50 10 -34 13 0 Z" if i % 2 else "M -16 0 C -14 -44 -3 -70 0 -88 C 3 -70 14 -44 16 0 Z"),
               -78 + i * 19.5, (0, 0), (200 + 132 * math.sin(math.radians(-78 + i * 19.5)), 186 - 132 * math.cos(math.radians(-78 + i * 19.5)))), "blc" if i % 2 else "bl") for i in range(9)],
        line("#ffb52e", 15, "M 66 196 C 58 20 342 20 334 196", "bl"), line("#fff2c2", 5, "M 66 196 C 58 20 342 20 334 196", "bl"),
        fill("#c4801a", "M 104 182 L 98 130 L 142 152 L 200 100 L 258 152 L 302 130 L 296 182 C 240 194 160 194 104 182 Z"),
        fill("#ffd34f", "M 112 174 L 108 144 L 146 164 L 200 114 L 254 164 L 292 144 L 288 174 C 240 185 160 185 112 174 Z", "l"),
        fill("#fff6d8", oval(200, 158, 15), "lf"), fill("#ff6a1f", oval(200, 158, 9), "lcf"),
    ]),
    ("Dragon", [
        fill("#3b1a5e", "M 86 196 C 40 170 6 112 22 36 C 26 26 34 28 36 38 C 46 88 92 104 146 128 Z", "mb"),
        fill("#7e3fd0", "M 86 196 C 44 164 14 108 28 38 C 34 96 78 130 128 154 Z", "mb"),
        *[line("#2a1145", 6, d, "mb") for d in ("M 28 104 C 42 106 54 100 62 92", "M 44 138 C 58 136 72 128 80 116", "M 68 168 C 82 162 94 152 102 138")],
        fill("#ff5a2a", "M 28 60 C 22 50 24 38 30 32 C 38 40 38 54 28 60 Z", "mblc"),
        fill("#4d2380", "M 92 178 C 112 120 150 92 200 88 C 250 92 288 120 308 178 C 250 158 150 158 92 178 Z"),
        fill("#7e3fd0", "M 134 164 L 142 94 L 172 130 L 200 48 L 228 130 L 258 94 L 266 164 C 226 156 174 156 134 164 Z"),
        fill("#a56bf0", "M 200 48 L 200 158 C 176 158 154 160 134 164 L 142 94 L 172 130 Z", "", 0.55),
        fill("#ffb52e", "M 200 104 C 216 122 216 142 200 156 C 184 142 184 122 200 104 Z", "lf"), fill("#fff2c2", "M 200 116 C 207 126 207 138 200 146 C 193 138 193 126 200 116 Z", "lcf"),
    ]),
    ("Béret", [
        ombre(186),
        fill("#7c1220", "M 82 176 C 40 168 34 112 92 82 C 160 46 286 52 334 96 C 364 126 344 166 312 176 C 240 160 156 160 82 176 Z"),
        fill("#c62a3d", "M 82 170 C 44 158 42 112 96 84 C 160 52 272 54 322 92 C 260 78 160 92 118 164 Z"),
        line("#7c1220", 10, "M 208 62 C 206 50 210 42 218 34"),
        fill("#5a0c16", "M 80 168 C 156 148 244 148 316 168 L 314 186 C 244 168 156 168 82 186 Z"),
    ]),
    ("Canotier", [
        ombre(196),
        fill("#d9ab52", "M 106 164 L 112 84 C 116 70 284 70 288 84 L 294 164 Z"), fill("#f2d083", "M 106 164 L 112 84 C 114 76 140 73 162 72 L 158 168 Z"), fill("#e6bd66", oval(200, 82, 88, 13)),
        *[line("#c4933c", 3, f"M {114 - i * 1.6} {100 + i * 16} C 160 {112 + i * 16} 240 {112 + i * 16} {286 + i * 1.6} {100 + i * 16}") for i in range(2)],
        fill("#24407e", "M 110 126 C 160 140 240 140 290 126 L 294 164 C 240 178 160 178 106 164 Z"), fill("#3f66b8", "M 110 126 C 160 140 240 140 290 126 L 291 138 C 240 152 160 152 109 138 Z"),
        fill("#c4933c", "M 40 174 C 44 158 80 156 108 160 C 166 172 234 172 292 160 C 320 156 356 158 360 174 C 350 198 266 206 200 206 C 134 206 50 198 40 174 Z"),
        fill("#f2d083", "M 40 171 C 44 155 80 153 108 158 C 166 170 234 170 292 158 C 320 153 356 155 360 171 C 344 188 262 195 200 195 C 138 195 56 188 40 171 Z"), line("#d9ab52", 4, "M 58 174 C 118 190 282 190 342 174"),
    ]),
    ("Sombrero", [
        ombre(204),
        fill("#b8862e", "M 128 164 C 132 100 156 26 200 22 C 244 26 268 100 272 164 Z"), fill("#e8bc5a", "M 128 164 C 132 100 156 26 200 22 C 176 60 170 116 172 168 Z"),
        *[line(c, 9, f"M {a} {y} C {a + 26} {y + 10} {374 - a} {y + 10} {400 - a} {y}") for a, y, c in ((130, 142, "#c62a3d"), (133, 126, "#1f8a78"), (137, 110, "#c62a3d"))],
        fill("#8f6418", "M 2 142 C 14 112 34 128 62 146 C 124 180 276 180 338 146 C 366 128 386 112 398 142 C 390 192 290 216 200 216 C 110 216 10 192 2 142 Z"),
        fill("#e8bc5a", "M 6 138 C 16 114 36 128 62 142 C 124 174 276 174 338 142 C 364 128 384 114 394 138 C 376 182 284 203 200 203 C 116 203 24 182 6 138 Z"),
        line("#c62a3d", 6, "M 18 148 C 66 204 334 204 382 148"), *[fill(CREAM, oval(200 + 178 * math.sin(a), 146 + 58 * math.cos(a), 7)) for a in (math.radians(v) for v in range(-75, 76, 25))],
    ]),
    ("Chantier", [
        ombre(196),
        fill("#e0a012", "M 80 172 C 78 92 134 52 200 52 C 266 52 322 92 320 172 Z"), fill("#ffd034", "M 80 172 C 78 92 134 52 200 52 C 160 72 134 112 132 172 Z"),
        fill("#c98a08", box(180, 40, 40, 126, 16)), fill("#ffe07a", box(185, 42, 12, 118, 6)), line("#c98a08", 6, "M 128 164 C 128 120 140 92 156 74"), line("#c98a08", 6, "M 272 164 C 272 120 260 92 244 74"),
        fill("#c98a08", "M 58 174 C 60 160 76 156 92 158 C 160 168 240 168 308 158 C 324 156 340 160 342 174 C 340 196 270 204 200 204 C 130 204 60 196 58 174 Z"), fill("#ffd034", "M 58 171 C 60 157 76 153 92 155 C 160 165 240 165 308 155 C 324 153 340 157 342 171 C 330 186 268 193 200 193 C 132 193 70 186 58 171 Z"),
        fill("#fff6d8", oval(200, 120, 24), "f"), fill("#ffe07a", oval(200, 120, 16), "lcf"),
    ]),
    ("Fez", [
        fill("#1a0a10", oval(200, 178, 92, 13), "f", 0.26),
        fill("#8c1524", "M 118 172 L 138 56 C 142 44 258 44 262 56 L 282 172 C 240 186 160 186 118 172 Z"), fill("#d0364a", "M 118 172 L 138 56 C 140 50 164 47 184 47 L 174 181 C 152 180 132 177 118 172 Z"), fill("#a81f33", oval(200, 56, 62, 11)),
        line("#e9a92c", 5, "M 200 54 C 240 46 286 58 292 92"), fill("#e9a92c", "M 284 90 L 300 90 L 306 132 L 280 132 Z"), line("#b47a18", 3, "M 288 104 L 287 130"), line("#b47a18", 3, "M 297 104 L 299 130"), fill("#ffd977", oval(292, 90, 9)),
    ]),
    ("Canard", [
        fill("#d98a08", "M 128 158 C 126 184 162 194 206 192 C 254 190 292 172 296 128 C 280 138 262 134 250 128 C 214 120 134 122 128 158 Z"), fill("#ffcf33", "M 128 154 C 126 178 160 186 204 184 C 250 182 288 166 296 124 C 280 136 262 132 250 124 C 214 116 134 118 128 154 Z"),
        fill("#ffcf33", oval(158, 92, 44, 42)), fill("#ffe68a", oval(146, 78, 20, 15, -25)), fill("#ff7a1f", "M 120 92 C 100 88 86 96 82 106 C 98 114 116 112 128 106 Z"), line("#c9500a", 3, "M 86 105 C 100 106 112 104 124 100"),
        fill(INK, oval(144, 88, 7.5, 9)), fill(WHITE, oval(141, 84, 2.8)), fill("#e8a818", "M 190 148 C 204 132 242 132 262 144 C 250 168 210 172 190 148 Z"), line("#ffcf33", 6, "M 158 52 C 160 42 168 36 178 36"),
    ]),
    ("Antennes", [
        line("#2f8a78", 9, "M 138 150 C 128 110 112 74 86 50", "mb"), line("#2f8a78", 9, "M 138 150 C 128 110 112 74 86 50", "m"),
        fill("#1f6d5e", oval(82, 44, 21), "md"), fill("#7dffb0", oval(82, 44, 17), "mldc"), fill(WHITE, oval(76, 37, 5), "md", 0.8),
        fill("#1f6d5e", "M 92 176 C 130 134 270 134 308 176 C 306 186 298 188 292 184 C 250 152 150 152 108 184 C 102 188 94 186 92 176 Z"),
    ]),
    ("Oreilles de lapin", [
        fill("#d9d2c4", "M 118 168 C 82 116 74 24 104 -14 C 114 -26 130 -20 138 -4 C 154 34 162 104 164 150 Z", "b"), fill("#fffaf0", "M 124 164 C 92 112 86 30 108 -4 C 116 -14 126 -10 132 2 C 146 38 154 104 156 148 Z", "b"), fill(PINK, "M 126 140 C 106 98 104 42 114 16 C 122 8 128 24 132 40 C 142 78 146 110 146 134 Z", "bf"),
        fill("#d9d2c4", "M 282 168 C 306 124 318 84 312 58 C 326 74 344 92 362 92 C 380 88 376 66 366 50 C 342 14 300 -8 276 14 C 254 40 240 104 236 150 Z", "b"), fill("#fffaf0", "M 278 160 C 298 116 306 80 298 42 C 318 56 338 78 360 82 C 366 74 358 52 346 42 C 324 18 296 6 280 22 C 262 46 248 108 244 146 Z", "b"), fill(PINK, "M 264 140 C 278 104 286 70 282 40 C 270 60 256 104 252 138 Z", "bf"),
        line("#fffaf0", 13, "M 78 188 C 114 142 286 142 322 188"), line("#d9d2c4", 4, "M 84 192 C 120 150 280 150 316 192"),
    ]),
    ("Bois de cerf", [
        *[line(c, w, d, "mb") for c, w in (("#5a3517", 19), ("#a0703c", 11)) for d in ("M 142 158 C 128 120 96 108 74 70 C 66 54 64 34 68 14", "M 102 106 C 78 108 56 98 42 78", "M 78 76 C 92 62 100 44 100 24", "M 126 128 C 132 108 134 92 130 76")],
        fill("#5da36a", oval(176, 148, 18, 9, -20)), fill("#3f7d4c", oval(224, 148, 18, 9, 20)), *[fill("#d8323a", oval(x, y, 9)) for x, y in ((192, 150), (208, 146), (202, 160))], fill(WHITE, oval(205, 143, 2.6)),
    ]),
    ("Champignon", [
        ombre(198),
        fill("#a81f2b", "M 44 170 C 38 88 116 26 200 26 C 284 26 362 88 356 170 C 352 190 280 200 200 200 C 120 200 48 190 44 170 Z"), fill("#e23a40", "M 44 166 C 40 88 116 28 200 28 C 280 28 352 84 356 160 C 320 178 90 184 44 166 Z"),
        *[fill("#fff6e8", oval(x, y, rx, ry, a)) for x, y, rx, ry, a in ((202, 74, 34, 26, 0), (112, 106, 22, 25, 30), (292, 112, 22, 26, -30), (166, 142, 18, 15, 0), (244, 148, 15, 12, 0), (70, 154, 11, 15, 20), (332, 158, 9, 13, -20))],
        fill("#f0dfc4", "M 52 180 C 120 160 280 160 348 180 C 330 196 270 201 200 201 C 130 201 70 196 52 180 Z"), *[line("#d0b890", 3, f"M {x} {171 + abs(x - 200) * 0.03} L {200 + (x - 200) * 1.05} {198 - abs(x - 200) * 0.05}") for x in range(84, 330, 26)],
    ]),
    ("Mortier", [
        ombre(190),
        fill("#17181d", "M 96 118 L 304 118 L 308 178 C 250 196 150 196 92 178 Z"), fill("#363945", "M 96 118 L 150 118 L 148 188 C 128 186 108 183 92 178 Z"),
        fill("#17181d", "M 200 146 L 30 96 L 200 40 L 370 96 Z"), fill("#363945", "M 200 138 L 34 92 L 200 36 L 366 92 Z"), line("#5a5f70", 3, "M 48 92 L 200 42 L 352 92"),
        line(GOLD, 5, "M 200 86 C 250 84 300 92 330 108 L 332 152"), fill(GOLD, "M 324 148 L 340 148 L 346 190 L 318 190 Z"), fill(GOLD, oval(332, 148, 9)), fill(GOLD, oval(200, 86, 9, 5)),
    ]),
    ("Diadème", [
        line("#9fb6d8", 12, "M 74 190 C 104 132 296 132 326 190"), line("#eef4ff", 5, "M 78 186 C 108 130 292 130 322 186"),
        fill("#9fb6d8", "M 124 154 C 146 146 254 146 276 154 L 262 108 L 240 136 L 200 70 L 160 136 L 138 108 Z"), fill("#eef4ff", "M 134 146 L 144 124 L 164 142 L 200 86 L 200 144 C 176 143 152 144 134 146 Z", "", 0.8),
        fill("#e0365a", "M 200 96 L 214 116 L 200 138 L 186 116 Z", "l"), fill("#ff9ab5", "M 200 96 L 200 138 L 186 116 Z", "lc"), fill("#5ad0ff", oval(150, 138, 6), "lc"), fill("#5ad0ff", oval(250, 138, 6), "lc"), *[fill(WHITE, oval(x, y, 6)) for x, y in ((138, 106), (200, 68), (262, 106))],
        fill(WHITE, star(232, 72, 13, 0.3, points=4), "lcd"),
    ]),
    ("Orage", [
        fill("#ffd034", "M 162 112 L 126 164 L 152 162 L 134 204 L 188 148 L 160 150 L 184 112 Z", "lc"), fill("#ffd034", "M 256 112 L 232 150 L 254 148 L 244 182 L 290 134 L 264 136 L 280 112 Z", "lc"),
        *[fill("#3a4263", oval(x, y, rx, ry), "d") for x, y, rx, ry in ((112, 84, 56, 40), (184, 56, 66, 52), (266, 66, 60, 46), (314, 92, 44, 32), (210, 98, 110, 32))],
        *[fill("#7580ad", oval(x, y, rx, ry), "d") for x, y, rx, ry in ((106, 74, 44, 28), (178, 44, 52, 36), (262, 54, 46, 32), (312, 84, 30, 20))], *[fill("#aeb8dd", oval(x, y, rx, ry), "d", 0.8) for x, y, rx, ry in ((94, 66, 20, 11), (164, 32, 25, 14), (252, 42, 21, 12))],
        *[line("#6fc3f5", 6, f"M {x} {y} L {x - 5} {y + 16}", "l") for x, y in ((92, 138), (110, 164), (208, 140), (318, 136), (302, 164))],
    ]),
    ("Planète", [
        line("#b58bff", 13, demi(205, 80, 124, 34, -8), "bld"), line("#ffe0a8", 5, demi(205, 80, 112, 27, -8), "bld"),
        fill("#a8471c", oval(204, 78, 66), "d"), fill("#ff9d4d", oval(200, 74, 60), "ld"), fill("#ffc98a", "M 144 58 C 176 48 224 50 254 62 C 250 50 244 40 236 32 C 210 18 170 18 152 40 Z", "ld", 0.8), fill("#d9662a", "M 142 84 C 174 74 228 78 260 90 C 256 100 252 106 246 112 C 216 100 172 98 148 104 Z", "ld", 0.85), fill("#fff2d8", oval(176, 44, 12, 7, -30), "ld", 0.8),
        line("#b58bff", 13, demi(205, 80, 124, -34, -8), "ld"), line("#ffe0a8", 5, demi(205, 80, 112, -27, -8), "ld"),
        fill("#8ff0c0", oval(98, 34, 11), "ld"), fill(WHITE, star(300, 22, 17, 0.28, points=4), "lcd"), fill(WHITE, star(82, 144, 13, 0.28, points=4), "lcd"), fill("#ffe9a8", star(316, 138, 12, 0.28, points=4), "lcd"), fill(WHITE, star(140, 2, 10, 0.28, points=4), "lcd"),
    ]),
]

def wings(*layers):
    """Des ailes. De face, elles dépassent derrière ; de dos, on les voit en entier,
    attachées au milieu du dos."""
    behind = [[f.replace("b", "") + "q", c, a, w * 1.1, [v if i % 2 else 54 + v * 1.1 for i, v in enumerate(d)]] for f, c, a, w, d in layers if "k" in f]
    return [[f + "f" * ("k" in f), c, a, w, d] for f, c, a, w, d in folded(*layers)] + behind


def folded(*layers):
    """Des ailes repliées juste assez pour tenir dans une tuile."""
    return [[f, c, a, w, [v if i % 2 or v > 100 else 100 - (100 - v) * 0.8 for i, v in enumerate(d)]] for f, c, a, w, d in layers]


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
        fill("#a81f33", "M 200 356 C 182 336 150 328 138 334 C 132 344 132 370 138 380 C 150 386 182 378 200 358 Z", "ms"),
        fill(RED, "M 196 354 C 180 340 156 334 145 339 C 141 346 141 364 145 371 C 158 374 182 368 196 356 Z", "ms"),
        fill("#7d1424", box(187, 341, 26, 32, 10), "s"), fill("#c9404c", box(191, 345, 11, 20, 5), "s"))),
    ("Écharpe", [
        fill("#c9502f", "M 262 344 L 306 334 C 314 356 316 380 312 404 L 270 408 C 272 386 270 364 262 344 Z", "sf"),
        *[line("#c9502f", 6, f"M {x} 402 L {x+1} 415", "sf") for x in (276, 288, 300, 308)],
        fill(CREAM, "M 271 376 L 314 370 L 314 386 L 272 392 Z", "sf"),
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
        fill("#ff3f66", oval(98, 300, 25, 15), "m", 0.42),
        line("#ff8ba2", 4, "M 90 304 L 95 294", "m"), line("#ff8ba2", 4, "M 102 304 L 107 294", "m"),
    ]),
    ("Peintures", [
        fill(INK, box(76, 284, 48, 10, 4, 14), "m"), fill(CREAM, box(80, 299, 42, 9, 4, 14), "m"),
    ]),
    ("Chaîne en or", [
        line("#b47a18", 13, "M 78 328 C 120 366 280 366 322 328", "s"),
        line("#ffd15c", 8, "M 78 327 C 120 365 280 365 322 327", "s"),
        fill("#b47a18", oval(200, 370, 25), "sf"), fill("#ffd15c", oval(200, 369, 21), "sf"),
        fill("#b47a18", "M 189 359 L 212 359 L 212 364 L 198 375 L 212 375 L 212 380 L 188 380 L 188 375 L 202 364 L 189 364 Z", "sf"),
    ]),
    ("Hawaï", [
        line("#3f7d4c", 8, "M 80 334 C 122 372 278 372 320 334", "s"),
        *flower(80, 334, 20, "#ffc85c", "#b5542a", 5, "s"), *flower(320, 334, 20, "#ff8fae", GOLD, 15, "s"),
        *flower(116, 353, 22, "#ff6f91", GOLD, 25, "s"), *flower(284, 353, 22, "#ffc85c", "#b5542a", 0, "s"),
        *flower(154, 364, 23, CREAM, GOLD, 40, "s"), *flower(246, 364, 23, CREAM, GOLD, 10, "s"),
        *flower(200, 368, 24, "#ff6f91", GOLD, -18, "s"),
    ]),
    ("Cape", [
        # De dos, elle part des épaules et couvre tout.
        fill("#7c1220", "M 96 206 C 140 184 260 184 304 206 C 352 256 382 330 392 392 C 340 412 60 412 8 392 C 18 330 48 256 96 206 Z", "skaq"),
        fill("#b51f31", "M 100 208 C 142 188 258 188 300 208 C 338 256 360 330 368 393 C 300 406 100 406 32 393 C 40 330 62 256 100 208 Z", "skaq"),
        *[fill("#8f1826", f"M {200+(x-200)*0.42} 206 Q {200+(x-200)*0.7} 300 {x-9} 397 L {x+13} 397 Q {200+(x-200)*0.7+6} 300 {200+(x-200)*0.42} 206 Z", "skaq") for x in (74, 140, 200, 260, 326)],
        line("#ffd15c", 8, "M 10 391 C 60 411 340 411 390 391", "skaq"), fill("#7c1220", "M 88 212 C 136 178 264 178 312 212 C 306 226 300 230 294 230 C 256 204 144 204 106 230 C 100 230 94 226 88 212 Z", "skaq"), line("#ffd15c", 5, "M 106 229 C 144 203 256 203 294 229", "skaq"),
        fill("#ffd15c", "M 200 262 C 182 276 178 296 186 308 C 188 300 192 298 194 292 C 200 300 196 310 200 318 C 214 312 222 296 212 284 C 210 290 206 290 205 286 C 208 278 206 268 200 262 Z", "skaq"),
        fill("#7c1220", "M 84 268 C 40 300 14 346 8 392 C 60 410 340 410 392 392 C 386 346 360 300 316 268 C 260 300 140 300 84 268 Z", "bskaf"),
        fill("#b51f31", "M 84 268 C 50 300 34 346 30 390 C 100 402 300 402 370 390 C 366 346 350 300 316 268 C 260 300 140 300 84 268 Z", "bskaf"),
        *[line("#7c1220", 5, f"M {200+(x-200)*0.6} 296 Q {200+(x-200)*0.85} 340 {x} 392", "bskaf") for x in (90, 160, 240, 310)],
        line("#ffd15c", 7, "M 10 391 C 60 410 340 410 390 391", "bskaf"),
        fill(GOLD, oval(82, 322, 14), "msf"), fill("#b51f31", oval(82, 322, 7), "msf"),
        line(GOLD, 6, "M 82 324 C 124 366 276 366 318 324", "sf"),
    ]),
    ("Monarque", wings(
        fill("#1d2a55", "M 100 280 C 70 200 10 140 -26 158 C -48 176 -30 258 10 284 C -16 296 -14 356 24 370 C 66 380 100 336 108 300 Z", "mbska"),
        fill("#4f8dff", "M 92 270 C 66 206 14 158 -14 172 C -28 188 -14 246 24 272 C 50 284 76 282 92 270 Z", "mbska"),
        fill("#b07cff", "M 92 292 C 60 290 14 296 6 322 C 4 346 22 360 40 356 C 68 346 92 320 92 292 Z", "mbska"),
        fill("#9fe0ff", oval(18, 204, 17, 24, -38), "mbska"), fill("#ffe08a", oval(42, 326, 13, 11), "mbska"),
        fill(WHITE, oval(-16, 188, 4.5), "mbskac"), fill(WHITE, oval(-16, 232, 4.5), "mbskac"), fill(WHITE, oval(4, 352, 4), "mbskac"))),
    ("Ailes d'ange", wings(
        fill("#c9d3ea", "M 112 318 C 70 344 20 336 2 312 C 8 312 14 310 18 308 C -8 298 -26 274 -30 250 C -24 252 -18 252 -12 250 C -34 222 -42 180 -32 142 C -22 128 -10 132 -4 142 C 24 188 80 206 122 236 Z", "mbska"),
        fill(WHITE, "M 110 304 C 72 324 36 318 22 300 C 28 300 34 298 40 294 C 14 284 -4 264 -12 240 C -4 242 4 240 10 236 C -14 212 -28 176 -22 146 C -18 138 -12 140 -8 146 C 18 196 80 212 118 244 Z", "mbska"),
        line("#c9d3ea", 5, "M 40 294 C 62 294 84 286 100 272", "mbska"), line("#c9d3ea", 5, "M 10 236 C 40 250 70 252 98 250", "mbska"),
        line("#ffe9a8", 6, "M -22 146 C 0 200 74 212 118 240", "mbskalc"),
        fill("#ffe9a8", star(-24, 112, 12, 0.3, points=4), "mbslcd"), fill("#ffe9a8", star(-22, 306, 10, 0.3, points=4), "mbslcd"))),
    ("Ailes de feu", wings(
        fill("#2a1145", "M 104 318 C 88 300 70 298 52 312 C 46 286 24 274 -2 282 C 2 250 -14 228 -40 222 C -16 196 -14 150 -36 104 C 20 124 84 178 122 246 Z", "mbska"),
        fill("#a82438", "M 102 304 C 88 288 70 286 58 292 C 50 270 30 260 10 264 C 10 238 -4 220 -20 214 C -2 190 -2 156 -14 126 C 32 148 82 194 112 250 Z", "mbska"),
        fill("#ff6a2a", "M 104 286 C 84 252 44 196 -10 132 C 34 156 80 196 112 250 Z", "mbskal", 0.75),
        *[line("#2a1145", 7, d, "mbska") for d in ("M -36 104 C 14 154 66 206 108 270", "M -40 222 C 6 224 56 240 104 276", "M -2 282 C 36 274 70 276 102 290")],
        fill("#ffd34f", "M -36 104 C -46 92 -46 76 -38 64 C -26 76 -24 92 -36 104 Z", "mbskalc"),
        fill("#ff8a3f", oval(-12, 330, 5), "mbslcd"), fill("#ffd34f", oval(18, 346, 4), "mbslcd"), fill("#ff8a3f", oval(-26, 292, 4), "mbslcd"))),
    ("Anneau astral", [
        line("#7a4bff", 17, "M 22 306 C 10 262 390 262 378 306", "bsld"), line("#6fe3ff", 5, "M 36 298 C 40 266 360 266 364 298", "bsld"),
        line("#7a4bff", 17, "M 22 306 C 34 372 366 372 378 306", "sld"), line("#6fe3ff", 5, "M 38 318 C 66 364 334 364 362 318", "sld"),
        line("#ff7ad9", 4, "M 16 312 C 34 388 366 388 384 312", "sldc"),
        fill("#ffb86b", oval(28, 318, 21), "sld"), fill("#ffdca8", oval(22, 311, 8, 6, -30), "sld"), line("#fff2dc", 4, "M 0 326 C 16 334 44 326 56 310", "sld"),
        fill("#8ff0c0", oval(352, 338, 12), "sld"),
        fill(WHITE, star(124, 366, 13, 0.3, points=4), "slcd"), fill(WHITE, star(268, 364, 10, 0.3, points=4), "slcd"),
        fill("#ffe9a8", star(384, 268, 11, 0.3, points=4), "slcd"), fill("#ffe9a8", star(8, 262, 9, 0.3, points=4), "slcd"),
    ]),
    ("Cravate", devant(
        fill("#1f3a78", "M 184 338 L 216 338 L 210 358 L 190 358 Z", "s"), fill("#3f66c8", "M 190 356 L 210 356 L 224 404 L 200 424 L 176 404 Z", "s"), fill("#1f3a78", "M 182 382 L 219 370 L 222 382 L 179 396 Z", "s"), fill("#1f3a78", "M 178 402 L 224 389 L 224 404 L 186 412 Z", "s"),
        fill("#6f92ea", "M 190 356 L 197 356 L 188 412 L 176 404 Z", "s", 0.7), fill("#fffaf0", "M 200 346 L 152 330 L 164 362 Z", "ms"))),
    ("Collier de perles", [
        *[fill(c, oval(200 + 128 * math.sin(a) + o, 318 + 48 * math.cos(a) + o, r), "s") for a in (math.radians(v) for v in range(-78, 79, 12)) for c, r, o in (("#c9bfae", 10.5, 0), ("#fff6ea", 8.5, -1), (WHITE, 2.8, -3.5))],
    ]),
    ("Médaille", devant(
        fill("#1f4fa8", "M 150 336 L 176 340 L 206 386 L 188 394 Z", "s"), fill("#d8323a", "M 250 336 L 224 340 L 194 386 L 212 394 Z", "s"), fill(WHITE, "M 236 338 L 230 339 L 200 385 L 206 388 Z", "s"),
        fill("#b47a18", oval(200, 402, 27), "s"), fill("#ffd15c", oval(200, 401, 23), "s"), fill("#e9a92c", oval(200, 401, 17), "s"), fill("#fff2c2", star(200, 401, 13, 0.5), "s"), fill(WHITE, star(184, 386, 10, 0.3, points=4), "slc"))),
    ("Grelot", [
        line("#8c1524", 17, "M 74 326 C 118 366 282 366 326 326", "s"), line("#d0364a", 9, "M 74 324 C 118 363 282 363 326 324", "s"),
        fill("#b47a18", oval(200, 374, 24), "sf"), fill("#ffd15c", oval(199, 372, 20), "sf"), line("#8a5a10", 5, "M 180 374 L 220 374", "sf"), fill("#5a3a08", oval(200, 384, 5), "sf"), line("#5a3a08", 4, "M 200 384 L 200 395", "sf"), fill(WHITE, oval(191, 362, 6, 4, -30), "sf", 0.8),
    ]),
    ("Collier à pointes", [
        *[fill("#d9dee8", move(path("M -11 0 L 0 26 L 11 0 Z"), -v * 0.62, (0, 0), (200 + 128 * math.sin(math.radians(v)), 326 + 42 * math.cos(math.radians(v)))), "s") for v in (-66, -44, -22, 0, 22, 44, 66)],
        line("#17181d", 22, "M 74 322 C 118 366 282 366 326 322", "s"), line("#454957", 5, "M 78 316 C 120 357 280 357 322 316", "s"), *[fill("#a9b0c0", oval(200 + 128 * math.sin(math.radians(v)), 316 + 39 * math.cos(math.radians(v)), 6), "s") for v in (-55, -33, -11, 11, 33, 55)],
    ]),
    ("Cicatrice", [
        line("#8a1f24", 6, "M 318 204 C 314 232 320 262 312 296"), line("#ffd0c4", 2.5, "M 318 206 C 314 232 320 262 312 294"),
        *[line("#8a1f24", 5, f"M {x - 11} {y - 3} L {x + 11} {y + 3}") for x, y in ((317, 218), (317, 239), (317, 260), (315, 280))],
    ]),
    ("Joues étoilées", [
        fill("#c4801a", star(92, 300, 19, 0.5, -10), "m"), fill("#ffd34f", star(92, 300, 14, 0.5, -10), "mlc"), fill("#ffe9a8", star(122, 318, 8, 0.5, 14), "m"), fill("#ffe9a8", star(72, 276, 7, 0.5, 20), "m"),
    ]),
    ("Joues en cœur", [
        fill("#ff3f66", heart(94, 300, 18, -10), "m"), fill("#ff9ab0", oval(88, 294, 4.5, 3, -30), "m"), fill("#ff3f66", heart(122, 320, 8, 12), "m"),
    ]),
    ("Bouée", [
        line("#c9500a", 42, demi(200, 334, 156, 42), "bs"), line("#ffcf33", 34, demi(200, 332, 156, 42), "bs"),
        line("#c9860a", 46, demi(200, 334, 160, -52), "s"), line("#ffcf33", 38, demi(200, 331, 160, -52), "s"), line("#fff0a8", 8, "M 44 330 C 56 352 100 370 160 374", "s"),
        fill("#c9860a", oval(346, 288, 35), "sf"), fill("#ffcf33", oval(345, 285, 31), "sf"), fill("#ff7a1f", "M 364 288 C 384 280 398 288 402 298 C 386 306 370 304 360 300 Z", "sf"), fill(INK, oval(354, 278, 6), "sf"), fill(WHITE, oval(352, 275, 2.2), "sf"),
        fill("#ff6f91", "M 122 372 L 156 380 L 154 404 L 116 394 Z", "s"), fill("#ff6f91", "M 232 382 L 268 377 L 274 399 L 234 406 Z", "s"),
    ]),
    ("Lucioles", [
        *[layer for x, y, r in ((46, 214, 8), (356, 190, 9), (30, 306, 6), (372, 300, 7), (92, 120, 6), (310, 104, 7), (200, 352, 6), (72, 356, 7), (330, 360, 6)) for layer in (
            fill("#d9ff5c", oval(x, y, r * 2.4), "slcd", 0.28), fill("#f6ffc2", oval(x, y, r), "slcd"))],
    ]),
    ("Jetpack", [
        *[fill(c, move(path("M 0 0 C -20 26 -12 50 0 76 C 12 50 20 26 0 0 Z"), 0, (0, 0), (x, y), s), "bsk" + f) for x in (52, 348) for c, y, s, f in (("#ff6a1c", 330, 1, "lc"), ("#ffd34f", 330, 0.66, "l"))],
        fill("#5b6276", box(18, 200, 66, 126, 28), "mbsk"), fill("#c3cad9", box(22, 202, 34, 118, 17), "mbsk"), fill("#d8323a", "M 20 226 C 20 190 40 172 51 160 C 64 172 84 190 84 226 Z", "mbsk"), fill("#ff7b7b", "M 28 222 C 28 196 42 180 50 172 C 46 190 44 206 44 222 Z", "mbsk"),
        fill("#23262f", box(30, 318, 44, 18, 6), "mbsk"), fill(GOLD, box(20, 268, 64, 11, 4), "mbsk"),
        fill("#5b6276", box(84, 226, 232, 60, 18), "bskq"), fill("#8c95a8", box(150, 210, 100, 92, 20), "bskq"), fill("#7dffb0", oval(200, 256, 14), "bskqlc"),
        line("#4a2a16", 13, "M 84 330 C 128 364 272 364 316 330", "sf"), fill(GOLD, box(182, 344, 36, 26, 7), "sf"), fill("#4a2a16", box(191, 351, 18, 12, 3), "sf"),
    ]),
    ("Ailes de chauve-souris", wings(
        fill("#1d1426", "M 108 316 C 92 290 78 288 60 304 C 52 276 30 268 6 284 C 2 254 -16 242 -40 248 C -28 212 -32 158 -58 118 C 6 122 76 170 122 246 Z", "mbska"),
        fill("#5a3a80", "M 104 300 C 90 280 76 278 62 288 C 52 266 32 258 12 266 C 6 246 -8 234 -24 232 C -16 200 -20 164 -34 136 C 16 146 72 188 112 252 Z", "mbska"),
        *[line("#1d1426", 6, d, "mbska") for d in ("M -56 120 C 0 164 62 214 108 272", "M -38 246 C 6 236 60 250 106 280", "M 6 282 C 38 272 74 276 104 292")])),
    ("Ailes de fée", wings(
        fill("#35c9b8", "M 108 290 C 74 210 26 120 -20 128 C -52 142 -28 244 20 284 C 50 304 88 304 108 290 Z", "mbska", 0.9), fill("#c9fff2", "M 96 280 C 66 214 24 146 -10 146 C -30 160 -8 236 30 270 C 54 286 80 288 96 280 Z", "mbskal", 0.85),
        fill("#8a6cf0", "M 106 300 C 70 296 14 304 4 334 C 2 364 40 372 66 352 C 88 336 102 320 106 300 Z", "mbska", 0.9), fill("#e4d8ff", "M 92 306 C 64 304 26 312 18 334 C 20 352 42 354 60 342 C 76 330 88 320 92 306 Z", "mbskal", 0.85),
        line("#35c9b8", 4, "M 98 284 C 66 234 30 184 -4 160", "mbska"), line("#35c9b8", 3, "M 60 236 C 40 236 20 228 4 214", "mbska"), line("#8a6cf0", 3, "M 94 308 C 70 316 46 326 28 338", "mbska"),
        *[fill(WHITE, star(x, y, r, 0.28, points=4), "mbslcd") for x, y, r in ((-34, 116, 14), (-28, 288, 11), (-6, 372, 9))])),
    ("Ailes cosmiques", wings(
        fill("#150b40", "M 112 318 C 80 350 24 356 -4 330 C 4 328 12 324 16 318 C -18 310 -44 282 -50 252 C -42 256 -34 256 -28 252 C -56 218 -64 160 -48 112 C -36 100 -24 106 -18 118 C 14 172 78 196 124 234 Z", "mbska"),
        fill("#5a2fd0", "M 108 306 C 80 330 38 334 14 320 C 26 316 34 312 38 304 C 4 296 -22 274 -32 250 C -22 252 -12 250 -6 246 C -34 214 -48 164 -38 122 C -32 114 -26 118 -22 126 C 8 184 76 206 118 244 Z", "mbskal"),
        fill("#ff6ad0", "M 104 292 C 72 304 40 298 20 280 C 40 282 56 278 64 268 C 26 256 -14 216 -30 158 C 2 206 66 222 112 252 Z", "mbskal", 0.75), fill("#6fe3ff", "M 106 276 C 76 270 26 238 2 196 C 34 226 78 236 112 256 Z", "mbskal", 0.8),
        *[fill(WHITE, star(x, y, r, 0.28, points=4), "mbskalc") for x, y, r in ((-22, 160, 11), (-8, 262, 9), (40, 318, 9), (30, 238, 8))], *[fill("#ffe9a8", star(x, y, r, 0.28, points=4), "mbslcd") for x, y, r in ((-46, 88, 15), (-56, 296, 12), (8, 374, 10))])),
]


# --- Outils : tenus à droite, au pied de la flamme ---------------------------------------------

def turned(turn, about, *layers):
    return [[f, c, a, w, move(d, turn, about)] for f, c, a, w, d in layers]


# La main qui tient un outil, au bord du corps.
MAIN = (334, 318)


def tenu(turn, grip, size, *layers, main=True):
    """Un outil dessiné droit, dont le point `grip` vient dans la main, penché et
    à la bonne taille. Les couches « h » suivent la main sans pencher."""
    by = (MAIN[0] - grip[0], MAIN[1] - grip[1])
    out = [["s" + f, c, a, w * size, move(d, turn, grip, by, size)] for f, c, a, w, d in layers]
    if main:
        out += [fill("#1a0a10", oval(335, 322, 24, 20), "sh", 0.22), fill("F", oval(334, 318, 23, 20), "sh"),
                fill(WHITE, oval(328, 311, 9, 5, -20), "sh", 0.25), line("#1a0a10", 3, "M 342 310 C 348 312 350 316 350 320", "sh")]
        out[-1][2] = 0.25
    return out


def vapeur(x, y, color="#e6e9f2"):
    return [line(color, 6, f"M {x + dx} {y} C {x + dx - 10} {y - 12} {x + dx + 10} {y - 20} {x + dx} {y - 34}", "r") for dx in (-14, 14)]


def bras(turn, color, alpha=1):
    """Un bras de galaxie, en spirale, qui tourne à plat."""
    d = path("M 334 318 C 342 276 392 272 416 316 C 426 342 414 372 388 388 C 408 354 400 312 372 306 C 354 302 344 312 334 318 Z")
    return fill(color, move(d, turn, MAIN), "lt", alpha)


OUTILS = [
    ("Guimauve", tenu(
        16, (300, 344), 0.98,
        line("#6d4425", 11, "M 300 392 L 300 206"), line("#a97345", 5, "M 298 388 L 298 214"),
        fill("#e6dccb", box(268, 170, 64, 76, 20)), fill(CREAM, box(270, 170, 52, 72, 18)),
        fill("#c98a4e", "M 268 208 L 268 190 C 268 176 278 170 290 170 L 312 170 C 324 170 332 178 332 192 L 332 214 C 318 202 312 222 296 212 C 284 204 280 218 268 208 Z"),
        fill("#8a5530", "M 274 184 C 280 172 320 172 326 186 C 312 194 288 192 274 184 Z", "", 0.7), fill("#ffb52e", "M 300 172 C 284 160 292 146 300 132 C 308 146 318 158 300 172 Z", "lcd"), fill("#fff2c2", "M 300 170 C 293 162 297 154 300 148 C 304 154 308 162 300 170 Z", "lcd"))),
    ("Micro", tenu(
        -8, (322, 344), 0.84,
        fill("#23262f", "M 305 296 L 339 296 L 332 392 C 330 402 314 402 312 392 Z"), fill("#4a4e5c", "M 305 296 L 316 296 L 319 399 C 315 398 313 396 312 392 Z"),
        fill("#7d8292", oval(322, 258, 38, 40)), fill("#a9aebc", oval(319, 255, 34, 36)), fill("#e2e5ee", oval(310, 242, 17, 16), "", 0.8),
        *[line("#7d8292", 3.5, d) for d in ("M 287 246 Q 322 262 357 246", "M 285 268 Q 322 284 359 268", "M 306 222 Q 296 258 308 294", "M 338 222 Q 348 258 336 294")],
        fill("#c23c1a", box(292, 288, 60, 18, 8)), fill(ORANGE, box(292, 288, 60, 11, 5.5)), fill("#7dffb0", oval(322, 322, 4.5), "lc"))),
    ("Tasse", tenu(
        0, (276, 336), 0.92,
        *vapeur(326, 280), line("#1f6d5e", 13, "M 292 310 C 258 306 258 362 296 360"),
        fill("#2f8a78", "M 284 292 L 370 292 L 366 370 C 364 386 354 392 342 392 L 312 392 C 300 392 290 386 288 370 Z"), fill("#58b8a5", "M 284 292 L 308 292 L 312 391 C 300 391 290 385 288 370 Z"),
        fill("#e6dccb", oval(327, 292, 45, 12)), fill("#5a3220", oval(327, 293, 37, 8)), fill("#a9703f", oval(318, 292, 14, 3.5)), fill(CREAM, heart(334, 342, 18)))),
    ("Manette", tenu(
        -8, (268, 372), 0.92,
        fill("#23262f", "M 262 316 C 284 306 352 306 374 316 C 396 324 408 388 394 408 C 380 420 364 386 350 380 L 286 380 C 272 386 256 420 242 408 C 228 388 240 324 262 316 Z"),
        fill("#454b5e", "M 262 312 C 284 302 352 302 374 312 C 396 320 408 380 394 398 C 380 410 364 378 350 372 L 286 372 C 272 378 256 410 242 398 C 228 380 240 320 262 312 Z"),
        fill("#646c84", "M 262 312 C 284 302 352 302 374 312 C 382 316 388 326 392 338 C 352 320 284 320 244 338 C 248 326 254 316 262 312 Z"),
        fill(CREAM, box(262, 337, 34, 11, 3)), fill(CREAM, box(273.5, 325.5, 11, 34, 3)),
        fill(ORANGE, oval(373, 342, 7.5), "c"), fill(TEAL, oval(343, 342, 7.5), "c"), fill(GOLD, oval(358, 328, 7.5), "c"), fill(BLUE, oval(358, 356, 7.5), "c"), fill("#7dffb0", oval(318, 326, 4), "lc"))),
    ("Marteau", tenu(
        12, (318, 366), 0.98,
        fill("#6d4425", box(306, 232, 24, 176, 10)), fill("#a9703f", box(308, 236, 12, 168, 6)), *[line("#3a2013", 5, f"M 307 {y} L 329 {y - 8}") for y in (384, 396)],
        fill("#646a7a", "M 262 196 L 358 196 C 384 198 394 216 396 240 C 380 228 370 246 352 248 L 262 248 Z"), fill("#a9b0c0", "M 262 196 L 358 196 C 374 198 384 204 389 214 L 262 214 Z"),
        fill("#4b5060", box(244, 188, 32, 68, 9)), fill("#8c95a8", box(246, 190, 12, 64, 6)), fill(GOLD, box(304, 192, 28, 60, 5)), fill("#ffe9a8", box(307, 196, 7, 52, 3)))),
    ("Clé à molette", tenu(
        20, (318, 350), 0.98,
        fill("#6f788c", box(302, 244, 32, 138, 8)), fill("#a9b1c2", box(305, 248, 10, 130, 5)), fill("#c23c1a", box(301, 300, 34, 76, 9)), fill(ORANGE, box(303, 302, 14, 72, 6)),
        fill("#6f788c", "M 278 222 C 274 196 286 176 302 170 L 302 212 L 318 222 L 334 212 L 334 170 C 352 176 362 196 358 222 C 354 248 340 262 318 262 C 296 262 282 248 278 222 Z"),
        fill("#c4cbd8", "M 278 222 C 274 196 286 176 302 170 L 302 184 C 290 196 288 230 302 256 C 288 250 280 238 278 222 Z"), fill(GOLD, oval(318, 238, 9)), fill("#6f788c", oval(318, 392, 21)), fill("#23262f", oval(318, 393, 9)))),
    ("Baguette", tenu(
        16, (312, 352), 0.96,
        line("#38265e", 14, "M 312 394 L 312 236"), line("#8468c2", 5, "M 309 390 L 309 240"), line(CREAM, 14, "M 312 394 L 312 380"),
        fill("#ffd96b", oval(312, 196, 60), "lc", 0.22), fill("#c4801a", star(312, 200, 54, 0.52)), fill("#ffd96b", star(312, 199, 44, 0.52), "l"), fill("#fff6d8", star(306, 193, 18, 0.52), "l"),
        *[fill("#fff2c2", star(x, y, r, 0.3, points=4), f"lc{f}") for x, y, r, f in ((374, 168, 15, "d"), (256, 160, 12, "d"), (372, 232, 10, "r"), (254, 232, 9, "r"), (318, 126, 11, "r"))])),
    ("Guitare", tenu(
        22, (322, 340), 0.8,
        fill("#3a2016", box(302, 172, 20, 140, 4)), fill("#23120b", "M 294 130 C 304 122 320 122 330 130 L 326 176 L 298 176 Z"), *[fill(GOLD, oval(x, y, 5)) for x in (290, 334) for y in (140, 158)], *[line("#c9a66b", 2.5, f"M 303 {y} L 321 {y}") for y in (194, 214, 236)],
        fill("#8f3517", "M 312 288 C 344 282 358 304 350 322 C 346 336 372 350 372 382 C 372 416 344 434 312 434 C 280 434 252 416 252 382 C 252 350 278 336 274 322 C 266 304 280 282 312 288 Z"),
        fill("#d9622f", "M 312 294 C 340 288 350 306 343 322 C 338 340 364 352 364 382 C 364 410 340 426 312 426 C 284 426 260 410 260 382 C 260 352 286 340 281 322 C 274 306 284 288 312 294 Z"),
        fill("#f0925a", "M 304 294 C 284 292 276 306 282 322 C 286 340 260 352 260 382 C 260 398 268 410 280 418 C 272 380 298 360 294 330 C 292 312 296 300 304 294 Z"),
        fill("#23120b", oval(312, 356, 19)), line("#ffd15c", 3, oval(312, 356, 23), "o"), fill("#23120b", box(290, 396, 44, 11, 4)), *[line("#fff2df", 2, f"M {x} 134 L {x} 398") for x in (307, 312, 317)],
        fill("#8fe3ff", "M 378 300 C 382 280 384 268 384 252 C 394 258 402 264 402 276 C 398 270 394 270 391 270 L 388 300 C 386 308 374 308 378 300 Z", "lr"))),
    ("Épée", tenu(
        16, (314, 362), 0.98,
        fill("#8d97ab", "M 292 336 L 296 178 L 314 142 L 332 178 L 336 336 Z"), fill("#eef1f7", "M 292 336 L 296 178 L 314 142 L 314 336 Z"), fill("#c4cbd8", box(309, 180, 10, 150, 5)),
        fill("#4a1420", box(304, 344, 20, 48, 6)), *[line(GOLD, 4, f"M 305 {y} L 323 {y - 7}") for y in (362, 374, 386)],
        fill("#b47a18", "M 262 326 C 276 340 300 334 314 334 C 328 334 352 340 366 326 C 370 344 352 354 314 354 C 276 354 258 344 262 326 Z"), fill("#ffd15c", "M 262 326 C 276 340 300 334 314 334 C 328 334 352 340 366 326 C 364 338 346 344 314 344 C 282 344 264 338 262 326 Z"),
        fill("#b47a18", oval(314, 400, 14)), fill("#e0365a", oval(314, 400, 8)), fill("#e0365a", oval(314, 344, 9)), fill(WHITE, star(304, 190, 13, 0.25, points=4), "lc"))),
    ("Ballon", tenu(
        4, (318, 350), 0.92,
        line("#e6e9f2", 3.5, "M 318 386 C 340 320 306 270 332 196"), fill("#a3212e", "M 332 178 L 344 202 L 319 201 Z"),
        fill("#d8323f", "M 332 184 C 280 162 262 112 272 72 C 284 34 314 20 340 22 C 374 24 398 54 396 98 C 392 140 368 174 332 184 Z"), fill("#a3212e", "M 332 184 C 368 174 392 140 396 98 C 398 76 392 56 382 42 C 388 92 372 144 332 184 Z", "", 0.55),
        fill("#ffb0b0", oval(302, 68, 13, 25, 26), "", 0.85), fill(WHITE, oval(291, 104, 5, 8, 10), "", 0.7))),
    ("Trident", tenu(
        10, (320, 344), 0.94,
        line("#1d4a70", 14, "M 320 408 L 320 186"), line("#5fa8d8", 5, "M 316 404 L 316 194"), fill("#ffd15c", oval(320, 410, 11)),
        fill("#1f7f92", "M 266 112 L 284 140 L 282 178 C 286 196 300 202 310 202 L 310 124 L 298 124 L 320 76 L 342 124 L 330 124 L 330 202 C 340 202 354 196 358 178 L 356 140 L 374 112 L 386 184 C 382 218 352 230 320 230 C 288 230 258 218 254 184 Z"),
        fill("#9ff0ee", "M 266 112 L 275 142 L 268 186 C 274 208 294 218 314 220 C 286 226 258 216 254 184 Z"), fill("#9ff0ee", "M 320 76 L 320 214 L 310 202 L 310 124 L 298 124 Z"), fill("#5fd0d8", "M 374 112 L 366 142 L 372 186 C 366 208 346 218 326 220 C 354 226 382 216 386 184 Z"),
        fill("#ffd15c", oval(320, 228, 17)), fill("#ff6f61", oval(320, 228, 10), "lc"), *[line("#c9f8ff", 4, oval(x, y, r), "olr") for x, y, r in ((392, 150, 8), (250, 122, 6), (384, 230, 5))])),
    ("Faux", tenu(
        22, (322, 344), 0.94,
        line("#2a1c38", 15, "M 322 408 L 322 120", "b"), line("#6a5080", 5, "M 318 404 L 318 126", "b"), *[line("#a9ffcf", 4, f"M 315 {y} L 329 {y - 6}", "lb") for y in (252, 266, 280)],
        line("#59ffa8", 16, "M 160 160 C 214 116 284 104 336 126", "lcb"), fill("#3d4459", "M 336 88 C 272 62 186 82 142 168 C 200 122 272 116 338 140 Z", "b"), fill("#c3cce0", "M 334 108 C 270 88 194 104 142 168 C 200 122 272 116 338 134 Z", "b"),
        line("#eafff4", 4, "M 146 165 C 202 122 272 116 334 134", "lcb"), fill("#2a1c38", box(304, 80, 36, 66, 10), "b"), fill("#59ffa8", oval(322, 113, 10), "lcb"), fill("#eafff4", oval(319, 110, 4), "lb"))),
    ("Sabre néon", tenu(
        18, (316, 362), 0.98,
        line("#1fd17a", 46, "M 316 316 L 316 116", "lc"), line("#1fd17a", 34, "M 316 316 L 316 116", "l"), line("#8dffc4", 22, "M 316 316 L 316 116", "lc"), line(WHITE, 11, "M 316 316 L 316 116", "l"),
        fill("#6f788c", box(300, 318, 32, 88, 7)), fill("#d9dee8", box(303, 321, 9, 82, 4)), fill("#23262f", box(295, 312, 42, 16, 6)), *[fill("#23262f", box(300, y, 32, 7, 2)) for y in (380, 391)], fill("#e0365a", oval(322, 338, 6), "lc"))),
    ("Sceptre", tenu(
        8, (318, 344), 0.94,
        line("#7a4d0d", 17, "M 318 408 L 318 214"), line("#ffd15c", 7, "M 314 404 L 314 220"), fill(GOLD, oval(318, 410, 14)), fill(GOLD, box(296, 282, 44, 14, 7)), fill("#7a1fd0", oval(318, 289, 6), "l"),
        fill("#c98bff", oval(318, 142, 66), "lc", 0.2),
        fill("#b47a18", "M 318 226 C 262 216 246 160 266 106 C 272 144 294 172 318 180 C 342 172 364 144 370 106 C 390 160 374 216 318 226 Z"), fill("#ffd15c", "M 318 216 C 276 206 258 168 267 126 C 280 164 298 182 318 190 C 338 182 356 164 369 126 C 378 168 360 206 318 216 Z"),
        fill("#5a12a8", "M 318 66 L 356 118 L 318 188 L 280 118 Z", "l"), fill("#9b4bf0", "M 318 66 L 318 188 L 280 118 Z", "l"), fill("#e4c4ff", "M 318 66 L 338 118 L 318 126 L 298 118 Z", "lc"), fill("#c98bff", "M 298 118 L 318 126 L 318 188 L 280 118 Z", "l"),
        *[fill("#fff2c2", star(x, y, r, 0.3, points=4), "lcd") for x, y, r in ((376, 84, 16), (258, 78, 13), (386, 156, 10))])),
    ("Galaxie", tenu(
        0, MAIN, 1.0,
        fill("#7a4bff", oval(334, 318, 104, 58), "l", 0.18), fill("#4a2bb8", oval(334, 318, 84, 45), "l", 0.35),
        *[bras(a, "#8a5bff", 0.75) for a in (60, 180, 300)], *[bras(a, "#ff7ad9", 0.8) for a in (0, 180)], *[bras(a, "#6fe3ff", 0.75) for a in (90, 270)],
        fill("#ffd9a0", oval(334, 318, 34, 22), "l", 0.6), fill("#fff6d8", oval(334, 317, 21, 16), "l"), fill(WHITE, oval(332, 315, 11, 9), "lc"),
        *[fill("#ffffff", oval(334 + r * math.cos(a), 318 + r * math.sin(a), 5.5), "ltc") for r, a in ((62, 0.4), (80, 1.5), (54, 2.6), (88, 3.3), (70, 4.3), (92, 5.4))],
        *[fill("#ffe9a8", star(x, y, r, 0.28, points=4), "lcd") for x, y, r in ((400, 262, 17), (270, 272, 12), (356, 384, 13))], main=False)),
    ("Dragonnet", tenu(
        0, (296, 312), 0.84,
        fill("#0b5446", "M 320 312 C 340 252 392 222 432 232 C 420 246 420 262 428 274 C 410 274 402 286 404 300 C 386 294 364 306 350 332 Z", "a"), fill("#2ac9a3", "M 334 312 C 352 268 390 244 418 242 C 408 254 408 264 412 270 C 398 272 392 282 392 290 C 376 288 360 300 350 322 Z", "a"),
        line("#1fa88a", 16, "M 346 372 C 392 394 418 356 396 330", ""), fill("#ffb52e", "M 378 338 L 392 302 L 414 330 Z"),
        fill("#168a70", "M 288 350 C 286 312 314 300 336 306 C 364 312 374 350 356 380 C 344 398 302 398 292 378 Z"), fill("#2ac9a3", "M 288 350 C 286 318 306 302 328 305 C 306 322 304 360 318 392 C 304 390 296 386 292 378 Z"),
        fill("#ffe2a0", "M 296 352 C 298 330 318 326 326 342 C 334 362 326 384 312 386 C 300 382 294 368 296 352 Z"), *[line("#e0b768", 3, f"M {a} {y} Q 312 {y + 5} {b} {y}") for a, b, y in ((299, 327, 350), (299, 328, 362), (303, 325, 374))],
        fill("#0b5446", "M 292 248 C 280 232 280 212 288 200 C 302 210 312 226 314 242 Z"), fill("#0b5446", "M 338 240 C 342 222 352 210 368 204 C 372 222 366 240 356 254 Z"), *[fill("#ffb52e", move(path("M -9 0 L 0 -20 L 9 0 Z"), a, (0, 0), (x, y))) for x, y, a in ((324, 234, 4), (352, 256, 50), (362, 282, 76))],
        fill("#168a70", "M 266 288 C 262 252 292 232 324 232 C 356 232 374 256 370 288 C 366 318 342 332 314 332 C 284 332 268 316 266 288 Z"), fill("#2ac9a3", "M 266 288 C 262 252 292 232 324 232 C 340 232 352 238 360 248 C 330 242 300 256 296 290 C 294 308 300 322 308 332 C 284 330 268 316 266 288 Z"),
        fill(WHITE, oval(296, 276, 17, 20)), fill(WHITE, oval(338, 276, 17, 20)), fill(INK, oval(294, 280, 10, 13)), fill(INK, oval(335, 280, 10, 13)), fill(WHITE, oval(290, 273, 4)), fill(WHITE, oval(331, 273, 4)),
        line("#0b5446", 4, "M 302 312 Q 312 320 324 312"), fill("#ff9a8a", oval(280, 302, 7, 4), "", 0.6), fill("#ff9a8a", oval(352, 302, 7, 4), "", 0.6),
        fill("#ff6a1f", "M 286 330 C 260 332 240 318 230 292 C 244 300 252 296 254 286 C 272 294 288 308 296 320 Z", "lc"), fill("#ffd34f", "M 288 326 C 268 326 254 316 248 302 C 264 304 280 312 290 320 Z", "lc"),
        main=False)),
    ("Parapluie", tenu(
        10, (318, 344), 0.86,
        line("#4a2a16", 10, "M 318 130 L 318 396 C 318 420 290 420 290 398"), fill("#23262f", "M 312 60 L 324 60 L 321 90 L 315 90 Z"),
        fill("#a81f33", "M 200 176 C 206 118 256 78 318 78 C 380 78 430 118 436 176 C 418 160 396 160 378 176 C 360 160 338 160 318 176 C 298 160 276 160 258 176 C 240 160 218 160 200 176 Z"),
        fill("#e8505f", "M 258 176 C 262 130 284 92 318 78 C 352 92 374 130 378 176 C 360 160 338 160 318 176 C 298 160 276 160 258 176 Z"), fill("#ff8a92", "M 258 176 C 262 130 284 92 318 78 C 298 106 290 140 290 166 C 278 164 268 168 258 176 Z", "", 0.7))),
    ("Canne à pêche", tenu(
        24, (316, 372), 0.92,
        line("#6d4425", 9, "M 316 408 L 314 250"), line("#a97345", 5, "M 314 260 C 312 200 306 150 296 104"), fill("#c98a4e", box(306, 352, 20, 58, 7)), fill("#5b6276", oval(330, 338, 15)), fill("#c3cad9", oval(330, 338, 8)), line("#23262f", 4, "M 330 338 L 346 346"),
        line("#e6e9f2", 2.5, "M 296 104 C 348 92 390 130 398 196"), fill("#d8323a", oval(399, 200, 11, 12)), fill(WHITE, "M 388 200 L 410 200 C 410 208 405 212 399 212 C 393 212 388 208 388 200 Z"),
        fill("#3f86c9", "M 380 240 C 388 224 414 224 424 240 L 440 228 L 438 256 L 424 246 C 414 260 388 258 380 240 Z"), fill(INK, oval(392, 238, 3)), line("#e6e9f2", 2.5, "M 399 212 L 384 236"))),
    ("Livre", tenu(
        -6, (320, 372), 0.9,
        fill("#5a2a80", "M 232 262 L 318 278 L 404 262 L 404 376 L 318 394 L 232 376 Z"), fill("#e6dccb", "M 240 254 C 268 250 298 256 318 270 C 338 256 368 250 396 254 L 396 366 C 368 362 338 368 318 382 C 298 368 268 362 240 366 Z"), fill("#fffaf0", "M 240 250 C 268 246 298 252 318 266 L 318 376 C 298 362 268 356 240 360 Z"),
        *[line("#b8a888", 3.5, f"M 254 {y} C 272 {y - 2} 290 {y + 2} 304 {y + 9}") for y in (274, 292, 310, 328)], *[line("#b8a888", 3.5, f"M 382 {y} C 364 {y - 2} 346 {y + 2} 332 {y + 9}") for y in (274, 292)], fill("#ffb52e", star(358, 324, 17, 0.45), "lc"),
        fill("#d8323a", "M 312 268 L 324 268 L 324 408 L 318 398 L 312 408 Z"))),
    ("Pizza", tenu(
        14, (316, 376), 0.94,
        fill("#b8762e", "M 228 206 C 284 176 352 176 408 206 C 414 218 410 230 400 232 C 346 208 290 208 236 232 C 226 230 222 218 228 206 Z"), fill("#e0a050", "M 230 204 C 284 178 352 178 406 204 C 406 212 402 216 398 216 C 346 194 290 194 238 216 C 232 214 230 210 230 204 Z"),
        fill("#ffcf4a", "M 240 230 C 292 208 344 208 396 230 L 320 394 C 317 400 313 400 311 394 Z"), fill("#ffe48a", "M 240 230 C 262 220 284 215 304 213 L 312 390 Z", "", 0.6),
        *[fill(c, oval(x, y, r - o)) for x, y, r in ((286, 252, 18), (342, 256, 17), (316, 306, 16)) for c, o in (("#a8261c", 0), ("#e04a35", 3.5))], *[fill("#3f8a3a", oval(x, y, 9, 4.5, a)) for x, y, a in ((316, 238, 20), (298, 284, -40), (342, 292, 50), (316, 344, -10))], line("#ffcf4a", 9, "M 288 336 C 290 346 288 354 290 362"))),
    ("Glace", tenu(
        8, (318, 372), 0.94,
        fill("#c98a3a", "M 274 268 L 362 268 L 322 410 C 320 416 316 416 314 410 Z"), *[line("#8f5a1c", 3, d) for d in ("M 284 304 L 342 270", "M 296 344 L 354 304", "M 306 380 L 342 354", "M 352 304 L 296 270", "M 340 344 L 282 304", "M 330 380 L 296 354")],
        fill("#d9688c", oval(290, 240, 38, 36)), fill("#ff9ab8", oval(286, 235, 33, 30)), fill("#5fb8a0", oval(348, 240, 38, 36)), fill("#9fe8d0", oval(344, 235, 33, 30)), fill("#e6d2a0", oval(318, 194, 40, 38)), fill("#fff2cc", oval(313, 188, 34, 31)),
        fill("#d8323a", oval(320, 150, 14)), fill(WHITE, oval(315, 145, 4)), line("#3f7d4c", 4, "M 322 138 C 326 126 334 120 344 118"), *[line(c, 5, f"M {x} {y} l".replace(" l", f" L {x + dx} {y + 7}")) for x, y, dx, c in ((296, 182, 5, "#ff6f91"), (322, 206, -5, "#5ad0ff"), (338, 188, 4, "#ffb52e"), (300, 206, 4, "#8a6cf0"))])),
    ("Lanterne", tenu(
        0, (320, 262), 0.8,
        line("#454957", 8, "M 286 292 C 286 244 354 244 354 292"), fill("#ffb52e", oval(320, 344, 74), "lc", 0.22), fill("#23262f", "M 284 290 L 356 290 L 366 308 L 274 308 Z"), fill("#ffdf8a", box(280, 308, 80, 76, 10), "l"),
        fill("#ff8a1f", "M 320 378 C 298 378 296 354 308 338 C 312 346 316 344 316 334 C 316 326 322 320 328 316 C 326 330 346 336 344 356 C 343 370 334 378 320 378 Z", "l"), fill("#fff6d8", "M 320 378 C 310 376 310 364 318 354 C 326 360 332 374 320 378 Z", "lc"),
        *[fill("#23262f", box(x, 306, 7, 80, 2)) for x in (278, 355)], fill("#23262f", box(270, 382, 100, 16, 6)), fill("#6f788c", box(274, 384, 60, 5, 2)))),
    ("Appareil photo", tenu(
        -6, (276, 366), 0.92,
        fill("#23262f", box(252, 288, 142, 98, 16)), fill("#c98a4e", box(252, 312, 142, 50, 4)), fill("#a3683a", box(252, 344, 142, 18, 4)), fill("#5b6276", box(296, 272, 54, 24, 7)), fill("#d8323a", box(264, 278, 22, 12, 5)), fill("#fff6d8", box(362, 294, 22, 13, 4), "lc"),
        fill("#17181d", oval(323, 338, 38)), fill("#8c95a8", oval(323, 338, 32)), fill("#17181d", oval(323, 338, 25)), fill("#3f66c8", oval(323, 338, 17)), fill("#a8c8ff", oval(316, 330, 7, 5, -30)), fill(WHITE, star(372, 300, 26, 0.25, points=4), "lc"))),
    ("Pinceau", tenu(
        22, (316, 350), 0.98,
        fill("#c23c1a", "M 308 400 L 304 252 L 328 252 L 324 400 C 322 412 310 412 308 400 Z"), fill("#ff8a5f", "M 310 398 L 307 254 L 314 254 L 315 402 Z"), fill("#a9b0c0", box(301, 214, 30, 42, 5)), fill("#e2e5ee", box(304, 216, 8, 38, 3)), line("#6f788c", 3, "M 302 242 L 330 242"),
        fill("#6d4425", "M 302 216 C 288 190 300 158 320 132 C 334 158 346 190 330 216 Z"), fill("#2fb8e0", "M 298 190 C 298 168 308 148 320 132 C 332 152 340 172 338 192 C 330 184 324 202 316 192 C 310 184 304 198 298 190 Z"), fill("#a8ecff", "M 306 178 C 308 166 312 156 318 148 C 316 160 316 170 312 180 Z"),
        *[fill(c, oval(x, y, r), "dl") for x, y, r, c in ((360, 150, 10, "#ff6f91"), (376, 184, 7, "#ffd34f"), (274, 146, 8, "#7dd06a"))])),
    ("Drapeau", tenu(
        6, (300, 356), 0.92,
        line("#5a3517", 12, "M 300 412 L 300 122"), line("#a0703c", 4, "M 297 408 L 297 126"), fill(GOLD, oval(300, 116, 12)),
        fill(ORANGE, "M 306 134 C 336 116 366 154 416 132 L 416 224 C 366 246 336 208 306 226 Z"), fill("#ff8a5f", "M 306 134 C 336 116 366 154 416 132 L 416 152 C 366 174 336 136 306 154 Z"),
        fill(CREAM, "M 362 214 C 338 214 334 192 346 176 C 350 186 354 186 355 176 C 355 168 361 160 369 154 C 368 170 388 176 386 194 C 386 206 376 214 362 214 Z"))),
    ("Bouclier", tenu(
        0, (322, 330), 1.0,
        fill("#5b6276", "M 322 236 C 348 252 376 256 402 252 C 408 326 384 384 322 414 C 260 384 236 326 242 252 C 268 256 296 252 322 236 Z"), fill("#2a5fb0", "M 322 250 C 346 264 368 268 390 266 C 392 324 372 372 322 398 C 272 372 252 324 254 266 C 276 268 298 264 322 250 Z"), fill("#5a92e0", "M 322 250 L 322 398 C 272 372 252 324 254 266 C 276 268 298 264 322 250 Z"),
        fill("#ffd15c", "M 312 256 L 332 256 L 332 392 L 322 398 L 312 392 Z"), fill("#ffd15c", "M 256 306 L 388 306 L 385 326 L 259 326 Z"), fill("#b47a18", oval(322, 316, 24)), fill("#ffe9a8", oval(320, 314, 18)), *[fill("#d9dee8", oval(x, y, 5)) for x, y in ((254, 262), (390, 262), (322, 404), (262, 344), (382, 344))], main=False)),
    ("Potion", tenu(
        8, (318, 300), 0.94,
        fill("#c98a4e", box(302, 214, 32, 28, 6)), fill("#8f5a2c", box(302, 230, 32, 10, 3)), fill("#c9e8f2", "M 300 238 L 336 238 L 336 282 C 372 296 388 334 376 368 C 368 392 346 402 318 402 C 290 402 268 392 260 368 C 248 334 264 296 300 282 Z", "", 0.9),
        fill("#b32fe0", "M 266 328 C 288 318 348 338 372 326 C 376 344 374 358 368 370 C 360 386 342 394 318 394 C 294 394 276 386 268 370 C 263 356 262 342 266 328 Z", "l"), fill("#e48aff", "M 266 328 C 288 318 348 338 372 326 L 373 338 C 348 350 288 330 264 342 Z", "l"),
        *[fill("#f6d0ff", oval(x, y, r), "lr") for x, y, r in ((296, 366, 7), (330, 376, 5), (346, 354, 6), (314, 348, 4))], fill(WHITE, "M 276 326 C 278 310 288 298 300 292 C 294 306 288 318 286 330 Z", "", 0.8), fill("#8a95a8", box(294, 236, 48, 10, 5)))),
    ("Foudre", tenu(
        14, (318, 340), 0.96,
        fill("#1f6fd0", "M 350 92 L 258 266 L 308 262 L 276 410 L 396 214 L 338 220 L 388 92 Z", "l"), fill("#ffe34f", "M 354 104 L 274 256 L 322 252 L 298 370 L 378 226 L 324 232 L 372 104 Z", "l"), fill("#fffbe0", "M 354 104 L 274 256 L 292 254 L 366 108 Z", "lc"),
        line("#9fe0ff", 5, "M 238 180 L 256 196 L 246 212 L 264 230", "lc"), line("#9fe0ff", 5, "M 408 290 L 392 302 L 404 318 L 388 334", "lc"), fill(WHITE, star(398, 150, 14, 0.28, points=4), "lcd"), fill(WHITE, star(250, 318, 11, 0.28, points=4), "lcd"))),
    ("Comète", tenu(
        0, MAIN, 1.15,
        fill("#3f7dff", "M 346 292 C 300 254 250 244 196 250 C 232 262 240 270 252 280 C 222 282 204 290 188 304 C 224 302 240 310 254 320 C 236 330 228 338 220 354 C 262 336 310 352 346 346 Z", "l", 0.55), fill("#8fe3ff", "M 346 298 C 310 272 274 266 238 270 C 262 280 268 288 276 296 C 256 300 244 306 234 316 C 262 314 270 320 280 328 C 306 330 326 340 346 340 Z", "lc", 0.8),
        fill("#1f3fb0", oval(346, 318, 35), "l"), fill("#e4faff", oval(346, 318, 29), "l"), fill("#8fd0ff", oval(356, 328, 10, 8), "l"), fill("#8fd0ff", oval(336, 308, 6, 5), "l"), fill("#8fd0ff", oval(340, 332, 4), "l"), fill(WHITE, star(364, 296, 18, 0.28, points=4), "lc"),
        *[fill("#ffe9a8", star(x, y, r, 0.28, points=4), "lcd") for x, y, r in ((210, 276, 11), (264, 246, 9), (236, 336, 10))], main=False)),
]

# --- Matières : ce qui vit sur le corps, entre le front et le menton -----------------------------

def spark(x, y, r, color=WHITE, flags="lc"):
    return fill(color, star(x, y, r, 0.28, points=4), flags)


SHEEN = "M 92 262 C 84 210 106 164 146 146 C 122 178 110 214 112 262 C 112 284 96 284 92 262 Z"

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
        line("#8ff7ea", 5, "M 96 192 C 116 178 132 200 152 186 C 172 172 188 194 208 180 C 228 168 244 190 264 178 C 280 170 292 182 304 190", "dl"),
        line("#8ff7ea", 3.5, "M 118 168 C 134 158 148 174 164 164 C 180 154 196 170 212 160 C 228 152 244 166 262 158", "dl"),
        fill("#ffb25c", "M 262 330 C 272 318 290 318 298 328 L 312 318 L 310 342 L 298 334 C 290 344 272 342 262 330 Z", "dl"), fill(INK, oval(273, 328, 2.6), "d"),
        fill("#2ec7a6", "M 104 348 C 92 326 112 316 100 292 C 122 308 108 326 122 350 Z", "", 0.85), fill("#1f9a86", "M 124 356 C 116 338 130 330 124 314 C 142 328 132 342 142 360 Z", "", 0.85),
        *[line("#d6fffb", 3.5, oval(x, y, q), "orl") for x, y, q in ((252, 312, 6), (242, 340, 4), (150, 340, 7), (94, 280, 5), (304, 290, 5))],
    ]),
    ("Phénix", [
        *[fill(color, move(path("M 0 -26 C 13 -10 13 12 0 26 C -13 12 -13 -10 0 -26 Z"), turn, (0, 0), (x, y)), flags, alpha)
          for x, y, turn, color, flags, alpha in (
              (200, 166, 0, "#fff3b0", "l", 0.9), (166, 172, -16, "#ffd04a", "l", 0.85), (234, 172, 16, "#ffd04a", "l", 0.85), (134, 186, -32, "#ff9a2e", "l", 0.8), (266, 186, 32, "#ff9a2e", "l", 0.8),
              (100, 304, 24, "#ffd04a", "l", 0.6), (300, 304, -24, "#ffd04a", "l", 0.6), (122, 334, 40, "#ff9a2e", "l", 0.7), (278, 334, -40, "#ff9a2e", "l", 0.7))],
        *[fill("#fff3b0", oval(x, y, q), "rl") for x, y, q in ((110, 340, 5), (292, 338, 6), (150, 354, 4), (250, 354, 4), (86, 270, 4), (314, 262, 4), (200, 196, 4))],
    ]),
    ("Cosmos", [
        fill("#ff6ad0", "M 92 210 C 116 156 184 142 226 160 C 262 176 290 166 302 206 C 268 186 236 200 204 184 C 164 168 128 182 92 210 Z", "l", 0.6),
        fill("#5ad9ff", "M 84 288 C 104 316 140 318 158 350 C 122 352 90 330 84 288 Z", "l", 0.5), fill("#ff6ad0", "M 316 276 C 300 306 262 316 244 354 C 288 350 318 320 316 276 Z", "l", 0.5),
        fill("#ffc27a", oval(272, 168, 14), "ld"), line("#fff0d0", 4, "M 250 174 C 262 184 286 170 294 160", "ld"),
        spark(140, 164, 14), spark(206, 158, 10), spark(104, 320, 13), spark(298, 328, 12), spark(232, 190, 8),
        *[fill(WHITE, oval(x, y, q), "lc") for x, y, q in ((172, 180, 2.8), (116, 196, 2.6), (300, 226, 2.6), (128, 344, 2.6), (270, 346, 3), (92, 262, 2.4), (246, 150, 2.4))],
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
    ]),
    ("Arc-en-ciel", [
        *[line(c, 11, demi(200, 286, 128 - i * 9.5, 124 - i * 9.5)) for i, c in enumerate(("#ff4a5e", "#ff9a2e", "#ffe04a", "#5fd06a", "#3fa8f0", "#8a5cf0"))],
        *[fill(WHITE, oval(x, y, rx, ry), "", 0.92) for x, y, rx, ry in ((92, 312, 32, 19), (124, 328, 32, 17), (86, 334, 24, 14), (308, 312, 32, 19), (276, 328, 32, 17), (314, 334, 24, 14))],
    ]),
    ("Rubis", [
        fill("#ff9ab0", "M 96 236 L 118 176 L 152 150 L 138 196 Z", "l", 0.7), fill("#ff5a7a", "M 152 150 L 206 140 L 186 178 L 138 196 Z", "l", 0.8), fill("#8f0a2e", "M 206 140 L 262 156 L 236 188 L 186 178 Z", "", 0.7), fill("#ff5a7a", "M 262 156 L 300 214 L 268 200 L 236 188 Z", "l", 0.7),
        fill("#8f0a2e", "M 76 262 L 108 322 L 130 300 L 108 274 Z", "", 0.7), fill("#ff9ab0", "M 324 256 L 296 318 L 272 302 L 294 274 Z", "l", 0.6), fill("#ff5a7a", "M 108 322 L 160 360 L 172 342 L 130 300 Z", "l", 0.6), fill("#8f0a2e", "M 172 342 L 160 360 L 246 360 L 232 342 Z", "", 0.6), fill("#ff9ab0", "M 296 318 L 246 360 L 232 342 L 272 302 Z", "l", 0.5),
        spark(126, 168, 18), spark(292, 184, 13), spark(112, 306, 12), spark(286, 334, 11),
    ]),
    ("Circuit", [
        *[line("#5affb0", 5, d, "ml") for d in ("M 62 226 L 92 226 L 108 206 L 108 178", "M 70 292 L 92 292 L 108 310 L 108 338", "M 156 362 L 156 344 L 138 328", "M 164 140 L 164 164 L 148 180")],
        *[fill("#d8ffea", oval(x, y, 7.5), "mlc") for x, y in ((108, 176), (108, 340), (136, 326), (146, 182))], fill("#0a1f18", box(178, 142, 44, 34, 6)), line("#5affb0", 4, box(178, 142, 44, 34, 6), "ol"), fill("#5affb0", box(191, 152, 18, 14, 3), "lc"), line("#5affb0", 4, "M 200 344 L 200 366", "l"),
    ]),
    ("Fantôme", [
        fill(WHITE, SHEEN, "l", 0.6), fill("#8aa8e8", "M 74 296 C 100 322 122 308 146 334 C 170 356 196 336 226 352 C 256 360 296 340 324 292 C 316 336 276 366 200 367 C 124 366 84 338 74 296 Z", "l", 0.45),
        *[fill(WHITE, move(path("M 0 -20 C 14 -20 15 -4 14 14 C 8 8 5 8 0 14 C -5 8 -8 8 -14 14 C -15 -4 -14 -20 0 -20 Z"), a, (0, 0), (x, y), s), "ld", 0.85) for x, y, a, s in ((148, 170, -14, 1), (262, 174, 14, 0.85), (98, 320, 12, 0.8), (290, 326, -12, 1))], *[fill("#33406e", oval(x, y, 2.6), "d") for x, y in ((143, 166), (152, 164), (258, 169), (266, 171), (285, 322), (294, 324))],
    ]),
    ("Aurore", [
        *[fill(c, d, "l" + f, a) for c, d, f, a in (("#4dffb8", "M 80 236 C 104 168 146 200 178 162 C 206 134 236 184 270 160 C 292 148 308 172 316 200 C 286 182 272 204 244 200 C 206 190 196 222 164 214 C 126 206 108 220 80 236 Z", "", 0.75), ("#ff7ae0", "M 100 200 C 124 152 156 170 184 146 C 214 128 246 158 282 150 C 256 172 226 160 202 172 C 170 190 136 176 100 200 Z", "c", 0.6),
                                                ("#4dffb8", "M 74 292 C 108 322 134 306 160 336 C 138 350 90 330 74 292 Z", "", 0.6), ("#7a9aff", "M 326 286 C 300 310 262 308 238 342 C 284 352 318 324 326 286 Z", "c", 0.7))],
        *[line("#e0fff2", 3, f"M {x} {y} L {x + 2} {y + 26}", "lc") for x, y in ((128, 178), (164, 168), (208, 158), (248, 170), (286, 164))], spark(108, 330, 11), spark(300, 236, 9), spark(292, 340, 10),
    ]),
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
          for x in [200 + k * 13 + (6 if row % 2 else 0)] if (x - 200) ** 2 / 118 ** 2 + (y - 262) ** 2 / 98 ** 2 < 1 and not (abs(x - 200) < 46 and y < 330)],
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
        fill("#c4260e", JOUES + " C 346 316 330 356 318 384 C 306 376 298 372 290 374 C 286 400 272 420 254 434 C 250 418 242 406 232 402 C 226 424 214 442 200 454 C 186 442 174 424 168 402 C 158 406 150 418 146 434 C 128 420 114 400 110 374 C 102 372 94 376 82 384 C 70 356 54 316 66 250 Z", "ul"),
        fill("#ff7a1f", "M 78 276 C 78 314 84 340 92 360 C 104 350 116 350 124 356 C 126 382 134 398 142 406 C 150 388 160 380 174 382 C 180 406 190 424 200 434 C 210 424 220 406 226 382 C 240 380 250 388 258 406 C 266 398 274 382 276 356 C 284 350 296 350 308 360 C 316 340 322 314 322 276 C 300 298 276 296 250 292 C 226 288 212 292 200 296 C 188 292 174 288 150 292 C 124 296 100 298 78 276 Z", "ul"),
        fill("#ffd34f", "M 104 304 C 108 324 124 334 142 336 C 146 356 152 366 158 370 C 164 356 176 350 186 354 C 190 376 196 390 200 398 C 204 390 210 376 214 354 C 224 350 236 356 242 370 C 248 366 254 356 258 336 C 276 334 292 324 296 304 C 270 306 240 300 200 306 C 160 300 130 306 104 304 Z", "ulc"), *moustache("#e8400f", "#ffb04a"),
    ]),
]

# --- Bouches : la bouche de base, puis ce qu'on y ajoute ------------------------------------------
# Demi-largeur, sourire, travers, ouverture au repos ; le détail de `flame.rs` ; les
# couches, autour du milieu de la bouche. Drapeaux : r, seulement bouche fermée ; g,
# seulement ouverte ; j, suit la lèvre du bas ; u, sous la bouche ; b, bat ; c, scintille ;
# t, posée sur les dents du haut : x de -45 à 45 d'un coin à l'autre, y de 0 (la gencive)
# à 10 (le bas des dents).

ROSE = "#ff7fb0"
BOUCHES = [
    ("Rêveuse", [20, 0.8, 0, 0], "", []),
    ("Chewing-gum", [15, 0.2, 0, 0], "", [fill("#d9487f", oval(6, 12, 34), "rb"), fill(ROSE, oval(5, 11, 30), "rb"), fill(WHITE, oval(-7, -2, 8, 5, -35), "rb", 0.85)]),
    ("Sucette", [30, 0.6, 0.6, 0], "", [line(CREAM, 7, "M 14 6 L 58 26"), fill("#a81f33", oval(74, 32, 23)), fill("#ff5f7a", oval(73, 31, 19)), line(WHITE, 4.5, "M 73 31 C 78 24 86 30 82 38 C 76 48 60 42 61 29 C 62 18 76 14 86 19")]),
    ("Dent en or", [45, 0.9, 0, 0.5], "grin", [fill("#ffc42e", "M 2 0 L 8 0 L 14 0 L 20.5 0 L 20.5 10 L 14 10 L 8 10 L 2 10 Z", "t"), fill(WHITE, star(14, 5, 4.9, 0.28, points=4), "tc")]),
    ("Bagues", [45, 0.9, 0, 0.5], "grin", [line("#8c95a8", 3, "M " + " L ".join(f"{x} 5" for x in range(-40, 41, 8)), "t"), *[fill("#5ad0ff", box(x - 4.5, 1, 9, 8, 2), "t") for x in (-31, -11, 11, 31)], *[fill(WHITE, box(x - 2.5, 2.5, 3, 3, 1), "t") for x in (-31, -11, 11, 31)]]),
    ("Vampire", [40, 0.5, 0, 0], "fangs", [fill("#d8102e", "M 22 22 C 28 32 29 40 22 42 C 15 40 16 32 22 22 Z", "r"), fill("#ff8a9a", oval(20, 35, 2.5), "r")]),
    ("Rose aux dents", [38, 0.7, 0, 0], "", [line("#2f7a42", 6, "M -52 14 C -20 6 24 4 60 -6"), fill("#4fa35c", oval(-30, 20, 14, 7, 24)), fill("#4fa35c", oval(24, -6, 12, 6, -34)), fill("#8f1024", oval(70, -10, 21)), fill("#e02a44", oval(69, -12, 17)), line("#8f1024", 4, "M 60 -14 C 64 -24 78 -22 78 -12 C 78 -4 66 -4 66 -12")]),
    ("Brin de blé", [30, 0.5, 0.8, 0], "", [line("#c4933c", 5, "M 8 6 C 34 14 58 10 86 -10"), *[fill("#f2c44e", oval(x, y, 10, 5, a)) for x, y, a in ((64, -4, -70), (76, 6, 10), (76, -14, -72), (88, -4, 4), (94, -18, -38))]]),
    ("Piercing", [34, 0.6, 0, 0], "", [line("#6f788c", 7, oval(14, 18, 10, 11), "oj"), line("#eef1f7", 3, oval(14, 18, 10, 11), "oj")]),
    ("Moustache de lait", [36, 1, 0, 0], "", [fill("#d5dcea", "M -46 -14 C -38 -30 -14 -32 0 -16 C 14 -32 38 -30 46 -14 C 40 -2 20 -4 0 -1 C -20 -4 -40 -2 -46 -14 Z", "u"), fill(WHITE, "M -43 -15 C -36 -28 -14 -29 0 -14 C 14 -29 36 -28 43 -15 C 34 -8 18 -10 0 -5 C -18 -10 -34 -8 -43 -15 Z", "u")]),
    ("Zigzag", [36, 0, 0, 0], "blank", [line("#141518", 10, "M -40 4 L -27 -8 L -13 8 L 0 -8 L 13 8 L 27 -8 L 40 4", "r")]),
    ("Cousue", [40, 0.7, 0, 0], "", [line("#141518", 5.5, f"M {x - 3} {y - 11} L {x + 3} {y + 11}", "r") for x, y in ((-30, -2), (-15, 5), (0, 7), (15, 5), (30, -2))]),
    ("Bec", [30, 0.2, 0, 0], "blank", [fill("#c9600a", "M -34 7 C -16 34 16 34 34 7 L 0 0 Z", "j"), fill("#ff8f1f", "M -27 7 C -13 25 13 25 27 7 L 0 0 Z", "j"), fill("#c9600a", "M -46 8 C -38 -26 38 -26 46 8 C 24 19 -24 19 -46 8 Z"), fill("#ffb03a", "M -39 3 C -30 -19 30 -19 39 3 C 19 11 -19 11 -39 3 Z"), fill("#c9600a", oval(-7, -5, 2.6)), fill("#c9600a", oval(7, -5, 2.6))]),
    ("Tétine", [22, 0, 0, 0], "blank", [fill("#1f7f92", box(-38, -18, 76, 42, 21)), fill("#5fd0d8", box(-34, -17, 68, 35, 17)), line("#ff8fae", 7, oval(0, 16, 15, 15), "o"), fill("#ffd34f", oval(0, 2, 12)), fill(WHITE, oval(-4, -2, 3.5))]),
]

# --- Yeux : un œil autour de son centre -----------------------------------------------------------
# Celui de droite ; « m » le retourne à gauche. Drapeaux : p, suit le regard ; g, grandit
# avec la voix ; c, scintille ; t, tourne ; b, bat ; y, une larme qui coule. Le noir
# `NOIR` prend un reflet en volume.

NOIR, NUIT = "#141518", "#17181d"
YEUX = [
    ("Nébuleux", [fill(NOIR, oval(0, 0, 46)), fill("#4a26b0", oval(0, 0, 39)), fill("#ff6ad0", "M -31 8 C -22 -28 18 -32 31 -8 C 14 -16 0 -8 -6 8 C -12 24 -28 22 -31 8 Z", "", 0.8), fill("#5ad9ff", "M 32 2 C 28 26 2 36 -16 26 C 2 22 10 12 14 2 C 18 -6 30 -6 32 2 Z", "", 0.75), fill(WHITE, star(4, -6, 17, 0.28, points=4), "pc"), fill(WHITE, oval(-16, 14, 4), "pc"), fill(WHITE, oval(18, 14, 3), "pc")]),
    ("Ardents", [fill(NOIR, oval(0, 0, 46)), fill("#ff4a12", "M 0 36 C -24 36 -32 16 -24 0 C -20 8 -14 8 -14 -2 C -14 -14 -4 -22 4 -34 C 6 -20 28 -10 27 12 C 26 28 16 36 0 36 Z", "pg"), fill("#ffc23a", "M 0 33 C -14 33 -18 18 -10 8 C -6 14 -2 10 0 0 C 8 8 16 14 14 22 C 12 30 8 33 0 33 Z", "pgc")]),
    ("Diamants", [fill(NOIR, "M -28 -36 L 28 -36 L 50 -8 L 0 46 L -50 -8 Z"), fill("#4ab8f5", "M -23 -28 L 23 -28 L 39 -8 L 0 34 L -39 -8 Z"), fill(WHITE, "M -23 -28 L -4 -28 L -14 -8 L -39 -8 Z"), fill("#c9f0ff", "M -4 -28 L 14 -8 L -14 -8 Z"), fill("#1f86d0", "M -14 -8 L 14 -8 L 0 34 Z"), fill(WHITE, star(24, -24, 13, 0.28, points=4), "c")]),
    ("Lunes", [fill(NOIR, oval(0, 0, 46)), fill("#ffe08a", "M 8 -30 C -14 -30 -30 -14 -28 6 C -26 26 -4 34 16 26 C 2 20 -8 10 -6 -6 C -5 -18 0 -26 8 -30 Z", "pm"), fill(WHITE, star(17, -6, 11, 0.28, points=4), "pc"), fill(WHITE, oval(22, 14, 2.8), "p")]),
    ("K.O.", [line(NOIR, 17, "M -28 -28 L 28 28"), line(NOIR, 17, "M 28 -28 L -28 28")]),
    ("Pièces", [fill(NOIR, oval(0, 0, 47)), fill("#d98f0e", oval(0, 0, 41)), fill("#ffd34f", oval(0, 0, 34)), fill("#d98f0e", star(0, 1, 23, 0.5), "p"), fill(WHITE, oval(-19, -20, 8, 5, -40)), fill(WHITE, star(26, -26, 13, 0.28, points=4), "c")]),
    ("Reptile", [fill(NOIR, oval(0, 0, 46)), fill("#c9500a", oval(0, 0, 40)), fill("#ffb52e", oval(0, 0, 32)), fill("#ffe68a", oval(0, 0, 20, 30), "p"), fill(NUIT, "M 0 -32 C 9 -12 9 12 0 32 C -9 12 -9 -12 0 -32 Z", "pg"), fill(WHITE, oval(-15, -17, 7, 6))]),
    ("Boutons", [fill(NOIR, oval(0, 0, 46)), fill("#3f66c8", oval(0, 0, 39)), fill("#7d9cf0", oval(-2, -3, 33)), fill("#3f66c8", oval(0, 0, 27)), *[fill(NUIT, oval(x, y, 6)) for x in (-10, 10) for y in (-10, 10)], line(CREAM, 4.5, "M -10 -10 L 10 10"), line(CREAM, 4.5, "M 10 -10 L -10 10")]),
    ("Arc-en-ciel", [fill(NOIR, oval(0, 0, 47)), *[fill(c, oval(0, 0, r)) for c, r in (("#ff4a5e", 41), ("#ff9a2e", 35), ("#ffe04a", 29), ("#5fd06a", 23))], fill("#3fa8f0", oval(0, 0, 18), "p"), fill(NUIT, oval(0, 0, 13), "pg"), fill(WHITE, oval(-14, -16, 8, 7))]),
    ("Manga", [fill(NOIR, oval(0, 0, 40, 52)), fill("#1f4fc0", oval(0, 6, 32, 42), "p"), fill("#5ad0ff", "M -28 18 C -20 4 20 4 28 18 C 24 38 12 48 0 48 C -12 48 -24 38 -28 18 Z", "p"), fill(NUIT, oval(0, 0, 15, 20), "pg"), fill(WHITE, oval(-12, -22, 12, 14), "p"), fill(WHITE, oval(13, 20, 6, 7), "p"), line(NOIR, 10, "M 22 -46 C 36 -40 44 -30 50 -20", "m")]),
    ("Larmoyants", [fill(NOIR, oval(0, 0, 47)), fill("#5aa9e6", "M -40 12 C -20 4 20 4 40 12 C 32 34 16 42 0 42 C -16 42 -32 34 -40 12 Z", "", 0.85), fill(WHITE, oval(-13, -14, 15, 16), "p"), fill(WHITE, oval(16, 8, 7), "p"), fill("#3f8fd8", "M 34 30 C 46 46 48 58 36 60 C 24 58 24 46 34 30 Z", "my"), fill("#a8dcff", "M 34 38 C 41 48 42 55 36 56 C 29 55 29 48 34 38 Z", "my")]),
    ("Pixels", [fill(NUIT, "M -24 -44 L 24 -44 L 24 -34 L 34 -34 L 34 -24 L 44 -24 L 44 24 L 34 24 L 34 34 L 24 34 L 24 44 L -24 44 L -24 34 L -34 34 L -34 24 L -44 24 L -44 -24 L -34 -24 L -34 -34 L -24 -34 Z"), fill(WHITE, "M -24 -24 L 0 -24 L 0 0 L -24 0 Z", "p"), fill(WHITE, "M 8 8 L 20 8 L 20 20 L 8 20 Z", "p")]),
    ("Robot", [fill(NUIT, box(-44, -38, 88, 76, 20)), line("#5ad9ff", 5, box(-36, -30, 72, 60, 14), "o"), fill("#5ad9ff", oval(0, 0, 18), "pg"), fill("#e0faff", oval(0, 0, 9), "pc"), line("#5ad9ff", 3, "M -28 16 L 28 16", "c")]),
    ("Fleuris", [*[fill(NOIR, move(oval(0, -28, 22, 25), i * 72, (0, 0))) for i in range(5)], *[fill("#ff8fae", move(oval(0, -28, 16, 19), i * 72, (0, 0))) for i in range(5)], fill(NOIR, oval(0, 0, 19), "p"), fill("#ffd34f", oval(0, 0, 14), "p"), fill(WHITE, oval(-5, -5, 4), "p")]),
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

# --- Le catalogue -----------------------------------------------------------------------------
# Les chapeaux qui couvrent la tête : les mèches se rangent dessous.
COUVRE = ["Casquette", "Bonnet", "Gibus", "Fête", "Sorcière", "Chef", "Noël", "Cow-boy", "Viking", "Astronaute", "Samouraï",
          "Béret", "Canotier", "Sombrero", "Chantier", "Fez", "Champignon", "Mortier", "Canard", "Orage", "Planète"]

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
    "Sabre néon": [0.05, 2.2, 0.80, 1.9, 0, 4, 2.2, 0],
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
    "Rubis": ["#d0143c", 0.95, "#ff6a86", 0.9, "#5c0420", 0.9],
    "Circuit": ["#12402f", 0.95, "#2f9a6a", 0.9, "#071c14", 0.9],
    "Fantôme": ["#c9d8ff", 0.92, "#ffffff", 0.95, "#6a7fd0", 0.85],
    "Aurore": ["#123a5c", 0.95, "#2fd8a0", 0.9, "#4a1f7a", 0.92],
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
]
SLOTS = ["yeux", "bouche", "lunettes", "tete", "parure", "outil", "meches", "matiere", "barbe", "coupe"]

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
# Ce qui, dans une barbe, n'est pas du poil et garde sa couleur : anneaux, gemmes, menton.
PAS_POIL = {"F", GOLD, "#c62a3d", "#2f6fc0", "#8a5a10", "#e9a92c"}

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
    "yeux": [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 2, 1, 3, 1, 1, 0, 0, 3, 4, 2, 1, 0, 2, 2, 1, 2, 1, 0, 1, 3, 1],
    "bouche": [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 1, 0, 1, 1, 3, 1, 2, 3, 0, 1, 0, 0, 1, 2, 2],
    "lunettes": [0, 1, 1, 0, 1, 2, 3, 1, 2, 2, 2, 3, 4, 5, 1, 0, 1, 0, 1, 3, 2, 3, 1, 2, 3, 4, 5],
    "tete": [0, 0, 3, 2, 1, 2, 1, 3, 1, 2, 1, 1, 1, 1, 2, 2, 3, 4, 4, 4, 5, 5, 0, 1, 2, 0, 1, 2, 1, 1, 2, 2, 1, 3, 4, 5],
    "parure": [0, 1, 1, 1, 0, 0, 0, 1, 3, 2, 3, 3, 4, 5, 5, 0, 1, 2, 0, 1, 0, 0, 0, 2, 3, 3, 3, 4, 5],
    "outil": [0, 1, 0, 1, 1, 1, 2, 2, 3, 1, 3, 3, 4, 4, 5, 5, 1, 1, 0, 0, 1, 1, 2, 1, 0, 2, 3, 4, 5],
    "meches": [0, 0, 0, 0, 0],
    "matiere": [0, 1, 2, 2, 2, 3, 3, 4, 4, 5, 1, 1, 1, 0, 2, 2, 2, 3, 3, 3, 4, 4],
    "barbe": [0, 0, 1, 1, 1, 1, 2, 2, 3, 0, 1, 0, 0, 0, 1, 0, 1, 2, 2, 1, 3, 3, 4],
    "coupe": [0] * len(COUPES),
}
# Retirés de l'atelier : la moustache et la barbe ont leur famille. Ceux qui les
# portent encore les gardent.
RETIRES = {"parure": [1, 2]}


def tidy(slot, items):
    out = []
    for name, layers in items:
        done = []
        for flags, color, alpha, width, d in layers:
            # De dos, on ne voit ni lunettes ni moustache ; une écharpe, si.
            if slot not in ("tete", "matiere", "yeux", "bouche") and "s" not in flags and "f" not in flags:
                flags += "f"
            if slot == "barbe" and color not in PAS_POIL:
                flags += "w"
            assert len(d) % 6 == 2, name
            num = lambda v: int(v) if v == int(v) else v
            done.append([flags, color, alpha, width, [num(round(v, 1)) for v in d]])
        out.append([name, done])
    return out


def main():
    all_ = {"lunettes": tidy("lunettes", LUNETTES), "tete": tidy("tete", TETE), "parure": tidy("parure", PARURE), "outil": tidy("outil", OUTILS), "matiere": tidy("matiere", MATIERES), "barbe": tidy("barbe", BARBES),
            "yeux": tidy("yeux", YEUX), "bouche": tidy("bouche", [(name, layers) for name, _, _, layers in BOUCHES])}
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
    dump = lambda v: json.dumps(v, ensure_ascii=False, separators=(",", ":"))
    lines = [f'"niveau_max":{NIVEAU_MAX}', f'"raretes":{json.dumps(RARETES, ensure_ascii=False, separators=(",", ":"))}', f'"niveaux":{json.dumps(NIVEAUX, separators=(",", ":"))}']
    lines += [
        f'"retires":{dump(RETIRES)}',
        f'"couvre":{dump([number("tete", name) for name in COUVRE])}',
        f'"gestes":{dump([GESTES.get(name, TENU) for name in names["outil"]])}',
        f'"teintes":{dump([TEINTES[name] for name in names["matiere"]])}',
        f'"packs":{dump(packs)}',
        f'"visages":{dump([[number(slot, name) if name else 0 for slot, name in zip(("yeux", "bouche", "parure"), face)] for face in VISAGES])}',
        f'"poils":{dump(POILS)}',
        f'"coupe":{dump(COUPES)}',
    ]
    for slot, items in all_.items():
        rows = ",\n".join(json.dumps(i, ensure_ascii=False, separators=(",", ":")) for i in items)
        lines.append(f"{json.dumps(slot)}:[\n{rows}\n]")
    to = ROOT / "assets/accessoires.json"
    to.write_text("{" + ",\n".join(lines) + "}\n", encoding="utf-8")
    print(to, to.stat().st_size, {k: len(v) for k, v in all_.items()})


if __name__ == "__main__":
    main()

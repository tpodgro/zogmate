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
le visage ; s, posé au pied, sans suivre le visage ; o, trait fermé.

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
]

# --- Sur la tête : posé vers y = 170 ----------------------------------------------------------

TETE = [
    ("Casquette", [
        fill("#3f5bb5", "M 92 178 C 88 104 138 62 202 62 C 268 62 312 106 308 178 C 250 160 150 160 92 178 Z"),
        fill("#5f7bd6", "M 92 178 C 88 104 138 62 202 62 C 176 84 162 120 160 165 C 134 167 112 171 92 178 Z"),
        line("#2f4690", 4, "M 202 64 C 236 88 250 124 250 164"),
        fill("#2f4690", oval(202, 62, 13, 8)),
        fill("#22336c", "M 158 176 C 220 158 330 168 388 206 C 394 214 386 220 376 217 C 310 194 226 190 160 196 C 150 192 150 180 158 176 Z", "f"),
        fill("#3f5bb5", "M 158 172 C 220 154 330 162 388 202 C 392 208 386 212 378 209 C 310 186 226 182 160 188 C 150 186 150 175 158 172 Z", "f"),
        fill(CREAM, oval(212, 122, 25), "f"),
        fill(ORANGE, "M 212 142 C 196 142 194 126 203 116 C 205 122 208 122 209 116 C 209 110 213 105 218 102 C 217 112 230 116 230 128 C 230 136 222 142 212 142 Z", "f"),
    ]),
    ("Bonnet", [
        fill(CREAM, oval(200, 50, 30)),
        fill("#ddd6c8", oval(210, 60, 14, 11), "", 0.7),
        fill("#2f8a78", "M 98 162 C 92 98 140 66 200 66 C 260 66 308 98 302 162 Z"),
        fill(CREAM, "M 97 132 C 150 120 250 120 303 132 L 303 148 C 250 136 150 136 97 148 Z"),
        fill("#246d5f", "M 88 154 C 86 144 92 140 100 139 C 160 130 240 130 300 139 C 308 140 314 144 312 154 L 310 176 C 309 184 304 187 297 186 C 240 176 160 176 103 186 C 96 187 91 184 90 176 Z"),
        *[line("#1b574b", 4, f"M {x} {138+abs(x-200)*0.05} L {x+(x-200)*-0.02} {172+abs(x-200)*0.07}") for x in (118, 145, 172, 200, 228, 255, 282)],
    ]),
    ("Couronne", [
        fill("#b97a17", "M 112 118 L 288 118 L 286 160 L 114 160 Z", "b"),
        fill(GOLD, "M 106 178 L 92 92 L 146 134 L 200 66 L 254 134 L 308 92 L 294 178 C 240 190 160 190 106 178 Z"),
        fill("#ffd977", "M 106 178 L 92 92 L 146 134 L 200 66 L 200 187 C 164 187 134 184 106 178 Z", "", 0.55),
        fill("#c98a1f", "M 103 160 C 160 172 240 172 297 160 L 294 178 C 240 190 160 190 106 178 Z"),
        fill(GOLD, oval(92, 90, 11)), fill(GOLD, oval(200, 64, 13)), fill(GOLD, oval(308, 90, 11)),
        fill("#e0365a", oval(200, 146, 13, 15)), fill(WHITE, oval(196, 140, 4, 5), "", 0.7),
        fill("#3f86d8", oval(148, 150, 9, 10)), fill("#3f86d8", oval(252, 150, 9, 10)),
    ]),
    ("Gibus", [
        fill("#24262e", "M 128 166 L 116 40 C 116 30 284 30 284 40 L 272 166 Z"),
        fill("#3b3e4a", "M 128 166 L 116 40 C 117 34 142 32 160 32 L 164 166 Z"),
        fill("#15161b", oval(200, 40, 84, 11)),
        fill(ORANGE, "M 125 130 C 160 140 240 140 275 130 L 272 162 C 240 172 160 172 128 162 Z"),
        fill("#24262e", "M 70 166 C 72 152 96 154 124 158 C 170 168 230 168 276 158 C 304 154 328 152 330 166 C 326 184 262 192 200 192 C 138 192 74 184 70 166 Z"),
        line("#3b3e4a", 4, "M 80 166 C 120 182 280 182 320 166"),
    ]),
    ("Fête", [
        fill("#7a5bd0", "M 136 178 L 198 26 C 200 20 208 20 210 26 L 266 176 C 226 188 172 188 136 178 Z"),
        fill("#ffd34f", "M 185 58 L 222 58 L 231 82 L 175 82 Z"),
        fill("#ff6f91", "M 165 107 L 240 107 L 250 133 L 154 133 Z"),
        fill("#5b3fb0", "M 210 26 L 266 176 C 254 180 242 183 230 184 L 204 21 C 206 21 209 23 210 26 Z", "", 0.35),
        fill(CREAM, oval(164, 158, 8)), fill(CREAM, oval(202, 162, 8)), fill(CREAM, oval(240, 157, 8)),
        *[fill(c, oval(204 + 15 * math.cos(a), 24 + 15 * math.sin(a), 11))
          for c, a in (("#ff6f91", 0.3), ("#ffd34f", 1.6), ("#ff6f91", 2.8), ("#ffd34f", 4.0), ("#ff6f91", 5.3))],
        fill(CREAM, oval(204, 24, 11)),
    ]),
    ("Cornes", [
        fill("#8f1f2c", "M 78 202 C 48 158 38 104 62 48 C 64 42 72 42 74 49 C 82 96 110 128 152 142 Z", "mb"),
        fill("#c93546", "M 78 202 C 48 158 38 104 64 48 C 62 104 78 146 112 176 Z", "mb"),
        line("#6f1420", 5, "M 58 130 C 72 130 84 124 94 114", "mb"),
        line("#6f1420", 5, "M 52 96 C 62 98 72 94 80 86", "mb"),
    ]),
    ("Oreilles", [
        fill("F", "M 62 208 C 54 160 56 112 66 66 C 68 56 78 54 86 61 C 118 88 146 114 168 142 Z", "mb"),
        fill(PINK, "M 78 172 C 72 146 73 116 79 90 C 102 108 122 126 138 144 Z", "mb"),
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
        fill("#4b3579", "M 126 168 C 142 118 156 70 196 34 C 216 16 262 14 286 44 C 292 52 286 58 278 55 C 254 46 240 56 244 78 C 250 112 264 142 276 168 Z"),
        fill("#6a4fa3", "M 126 168 C 142 118 156 70 196 34 C 184 76 180 122 182 168 Z"),
        fill(ORANGE, "M 134 142 C 170 154 232 154 265 142 L 276 170 C 240 182 160 182 126 170 Z"),
        fill("#4b3579", "M 54 176 C 58 160 92 160 124 164 C 170 176 230 176 276 164 C 308 160 342 160 346 176 C 338 194 262 202 200 202 C 138 202 62 194 54 176 Z"),
        line("#6a4fa3", 4, "M 66 176 C 110 192 290 192 334 176"),
        line(GOLD, 8, box(182, 146, 36, 29, 5), "of"),
    ]),
    ("Chef", [
        fill(CREAM, oval(136, 90, 42)), fill(CREAM, oval(264, 90, 42)), fill(CREAM, oval(200, 66, 52)),
        fill(CREAM, "M 116 96 L 284 96 L 278 172 C 230 182 170 182 122 172 Z"),
        fill("#d9d2c4", "M 118 132 C 160 142 240 142 282 132 L 278 172 C 230 182 170 182 122 172 Z"),
        fill(CREAM, "M 118 140 C 160 150 240 150 282 140 L 278 172 C 230 182 170 182 122 172 Z"),
        line("#d0c8b8", 5, "M 162 96 L 165 128"), line("#d0c8b8", 5, "M 200 90 L 200 130"), line("#d0c8b8", 5, "M 238 96 L 235 128"),
    ]),
    ("Noël", [
        fill("#c62f36", "M 100 168 C 102 96 150 48 214 50 C 276 52 322 92 334 146 C 336 156 326 160 318 154 C 308 144 300 138 288 136 C 296 148 299 158 300 168 Z"),
        fill("#e24a4c", "M 100 168 C 102 96 150 48 214 50 C 176 66 152 108 150 168 Z"),
        line("#93202a", 5, "M 288 136 C 276 116 262 104 244 98"),
        fill(CREAM, box(82, 146, 236, 42, 21)),
        fill("#ddd6c8", "M 90 172 C 150 180 250 180 310 172 C 306 184 300 188 292 188 L 108 188 C 100 188 94 184 90 172 Z", "", 0.7),
        fill(CREAM, oval(330, 166, 25)), fill("#ddd6c8", oval(337, 175, 11, 9), "", 0.7),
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
        fill("#8a5a34", "M 122 168 C 120 112 128 66 156 60 C 178 56 186 74 200 74 C 214 74 222 56 244 60 C 272 66 280 112 278 168 Z"),
        fill("#a97345", "M 122 168 C 120 112 128 66 156 60 C 166 58 174 62 180 66 C 160 90 154 130 156 168 Z"),
        fill("#4a2c18", "M 122 138 C 160 150 240 150 278 138 L 279 166 C 240 176 160 176 121 166 Z"),
        fill(GOLD, star(200, 158, 15, 0.5), "f"),
        fill("#8a5a34", "M 42 142 C 60 152 88 160 122 164 C 170 170 230 170 278 164 C 312 160 340 152 358 142 C 366 140 370 148 366 156 C 344 190 268 198 200 198 C 132 198 56 190 34 156 C 30 148 34 140 42 142 Z"),
        line("#6d4425", 4, "M 46 158 C 90 186 310 186 354 158"),
    ]),
]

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
    ("Papillon", [
        fill("#a81f33", "M 200 356 C 182 336 150 328 138 334 C 132 344 132 370 138 380 C 150 386 182 378 200 358 Z", "ms"),
        fill(RED, "M 196 354 C 180 340 156 334 145 339 C 141 346 141 364 145 371 C 158 374 182 368 196 356 Z", "ms"),
        fill("#7d1424", box(187, 341, 26, 32, 10), "s"), fill("#c9404c", box(191, 345, 11, 20, 5), "s"),
    ]),
    ("Écharpe", [
        fill("#c9502f", "M 262 344 L 306 334 C 314 356 316 380 312 404 L 270 408 C 272 386 270 364 262 344 Z", "s"),
        *[line("#c9502f", 6, f"M {x} 402 L {x+1} 415", "s") for x in (276, 288, 300, 308)],
        fill(CREAM, "M 271 376 L 314 370 L 314 386 L 272 392 Z", "s"),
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
    ("Taches de rousseur", [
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
        fill("#b47a18", oval(200, 370, 25), "s"), fill("#ffd15c", oval(200, 369, 21), "s"),
        fill("#b47a18", "M 189 359 L 212 359 L 212 364 L 198 375 L 212 375 L 212 380 L 188 380 L 188 375 L 202 364 L 189 364 Z", "s"),
    ]),
    ("Collier de fleurs", [
        line("#3f7d4c", 8, "M 80 334 C 122 372 278 372 320 334", "s"),
        *flower(80, 334, 20, "#ffc85c", "#b5542a", 5, "s"), *flower(320, 334, 20, "#ff8fae", GOLD, 15, "s"),
        *flower(116, 353, 22, "#ff6f91", GOLD, 25, "s"), *flower(284, 353, 22, "#ffc85c", "#b5542a", 0, "s"),
        *flower(154, 364, 23, CREAM, GOLD, 40, "s"), *flower(246, 364, 23, CREAM, GOLD, 10, "s"),
        *flower(200, 368, 24, "#ff6f91", GOLD, -18, "s"),
    ]),
]


# --- Outils : tenus à droite, au pied de la flamme ---------------------------------------------

def turned(turn, about, *layers):
    return [[f, c, a, w, move(d, turn, about)] for f, c, a, w, d in layers]


OUTILS = [
    ("Guimauve", turned(
        24, (300, 340),
        line("#8a5a34", 9, "M 300 384 L 300 214", "s"),
        fill(CREAM, box(274, 196, 52, 62, 16), "s"),
        fill("#c98a4e", "M 274 222 L 274 212 C 274 201 282 196 290 196 L 310 196 C 318 196 326 201 326 212 L 326 226 C 312 218 306 234 294 226 C 286 220 282 230 274 222 Z", "s"),
        fill("#8a5530", "M 280 206 C 284 198 316 198 320 206 C 310 212 290 210 280 206 Z", "s", 0.6),
        line("#ddd6c8", 4, "M 316 236 L 316 246", "s"))),
    ("Micro", turned(
        -22, (322, 330),
        fill("#2b2e38", "M 308 300 L 336 300 L 331 384 C 330 392 314 392 313 384 Z", "s"),
        fill("#4a4e5c", "M 308 300 L 317 300 L 319 388 C 315 388 313 387 313 384 Z", "s"),
        fill("#a9aebc", oval(322, 270, 31, 33), "s"), fill("#d5d8e2", oval(315, 260, 17, 18), "s", 0.7),
        line("#7d8292", 3.5, "M 294 260 Q 322 274 350 260", "s"), line("#7d8292", 3.5, "M 293 276 Q 322 290 351 276", "s"),
        line("#7d8292", 3.5, "M 310 241 Q 303 270 311 300", "s"), line("#7d8292", 3.5, "M 334 241 Q 341 270 333 300", "s"),
        fill(ORANGE, box(299, 294, 46, 13, 6), "s"))),
    ("Tasse", [
        line("#c7ccd8", 6, "M 304 288 C 294 276 314 268 304 254", "s"), line("#c7ccd8", 6, "M 328 288 C 318 276 338 268 328 254", "s"),
        line("#2f8a78", 11, "M 350 316 C 378 312 378 356 346 354", "s"),
        fill("#3f9d8a", "M 280 302 L 352 302 L 349 368 C 348 380 340 386 330 386 L 302 386 C 292 386 284 380 283 368 Z", "s"),
        fill("#6fc4b2", "M 280 302 L 298 302 L 300 385 C 291 384 284 379 283 368 Z", "s", 0.7),
        fill("#5a3220", oval(316, 302, 36, 9), "s"), fill(CREAM, heart(319, 344, 14), "s"),
    ]),
    ("Manette", turned(
        -10, (308, 350),
        fill("#343846", "M 262 316 C 280 310 336 310 354 316 C 372 322 382 372 370 388 C 358 398 346 372 334 366 L 282 366 C 270 372 258 398 246 388 C 234 372 244 322 262 316 Z", "s"),
        fill("#50566a", "M 262 316 C 280 310 336 310 354 316 C 360 318 364 324 367 332 C 340 322 276 322 249 332 C 252 324 256 318 262 316 Z", "s"),
        fill(CREAM, box(262, 339, 28, 9, 3), "s"), fill(CREAM, box(271.5, 329.5, 9, 28, 3), "s"),
        fill(ORANGE, oval(352, 343, 6), "s"), fill(TEAL, oval(330, 343, 6), "s"), fill(GOLD, oval(341, 333, 6), "s"), fill(BLUE, oval(341, 354, 6), "s"))),
    ("Marteau", turned(
        20, (318, 330),
        fill("#a9703f", box(309, 250, 18, 138, 8), "s"), fill("#c78d58", box(311, 252, 6, 134, 3), "s"),
        fill("#7f8696", "M 278 230 L 346 230 C 362 232 368 244 370 258 C 358 252 350 262 340 264 L 278 264 Z", "s"),
        fill("#aab1c0", "M 278 230 L 346 230 C 354 231 360 235 364 241 L 278 241 Z", "s"),
        fill("#646a7a", box(266, 224, 20, 46, 6), "s"))),
    ("Clé à molette", turned(
        28, (318, 330),
        fill("#8c95a8", box(306, 262, 24, 100, 6), "s"), fill("#b6bdcc", box(309, 266, 7, 92, 3.5), "s"),
        fill("#8c95a8", "M 286 236 C 284 218 292 204 304 200 L 304 230 L 318 238 L 332 230 L 332 200 C 344 204 352 218 350 236 C 348 256 336 268 318 268 C 300 268 288 256 286 236 Z", "s"),
        fill("#b6bdcc", "M 286 236 C 284 218 292 204 304 200 L 304 212 C 296 220 294 244 304 262 C 294 257 287 248 286 236 Z", "s"),
        fill("#8c95a8", oval(318, 368, 23), "s"), fill("#3a3f4d", oval(318, 369, 10), "s"))),
    ("Baguette", turned(
        22, (312, 330),
        line("#4b3579", 11, "M 312 386 L 312 262", "s"), line(CREAM, 11, "M 312 386 L 312 372", "s"),
        fill("#c4801a", star(312, 236, 42, 0.52), "s"), fill("#ffd96b", star(312, 236, 33, 0.52), "s"),
        fill("#fff2c2", star(362, 214, 12, 0.35, points=4), "s"), fill("#fff2c2", star(274, 190, 10, 0.35, points=4), "s"),
        fill("#fff2c2", star(352, 272, 8, 0.35, points=4), "s"))),
    ("Guitare", turned(
        26, (312, 330),
        fill("#5a3220", box(304, 190, 16, 130, 4), "s"), fill("#3a2016", box(298, 166, 28, 36, 7), "s"),
        *[fill(CREAM, oval(x, y, 3.5), "s") for x in (295, 329) for y in (175, 190)],
        fill("#c4552a", "M 312 280 C 336 276 346 292 340 306 C 338 316 356 326 356 350 C 356 378 336 392 312 392 C 288 392 268 378 268 350 C 268 326 286 316 284 306 C 278 292 288 276 312 280 Z", "s"),
        fill("#e8824a", "M 312 280 C 292 277 280 288 283 303 C 286 316 270 328 269 350 C 269 366 276 378 288 385 C 278 356 296 340 294 316 C 292 298 298 286 312 280 Z", "s"),
        fill("#3a2016", oval(312, 334, 15), "s"), fill("#3a2016", box(294, 366, 36, 9, 4), "s"),
        line(CREAM, 2.5, "M 308 196 L 308 368", "s"), line(CREAM, 2.5, "M 316 196 L 316 368", "s"))),
    ("Épée", turned(
        24, (314, 330),
        fill("#aeb7c9", "M 300 328 L 300 196 L 314 172 L 328 196 L 328 328 Z", "s"),
        fill("#e1e6f0", "M 300 328 L 300 196 L 314 172 L 314 328 Z", "s"),
        fill("#5a3220", box(306, 336, 16, 42, 5), "s"), fill(GOLD, box(280, 324, 68, 16, 8), "s"), fill(GOLD, oval(314, 382, 11), "s"),
        fill("#e0365a", oval(314, 332, 6), "s"))),
    ("Ballon", [
        line("#c7ccd8", 3.5, "M 304 376 C 344 320 310 250 344 178", "s"),
        fill("#b32a35", "M 344 168 L 354 186 L 333 185 Z", "s"),
        fill(RED, "M 345 172 C 306 156 296 116 304 86 C 312 58 334 48 352 50 C 378 52 396 74 394 106 C 392 138 372 164 345 172 Z", "s"),
        fill("#ff8a8a", oval(326, 84, 11, 19, 24), "s", 0.75),
    ]),
]

# --- Le catalogue -----------------------------------------------------------------------------
# Niveau de chaque objet : 0 gratuit, 1 petit, 2 moyen, 3 grand, 4 rare. Les familles sont
# dans l'ordre où elles voyagent. Yeux, bouches, mèches et matières sont dessinés
# par `flame.rs` et `lobby.js` ; ce qui existait déjà reste gratuit.
# Niveau le plus haut que l'atelier propose. À 0, seuls les objets gratuits se
# choisissent ; les autres restent visibles sur ceux qui les portent.
NIVEAU_MAX = 4
NIVEAUX = {
    "yeux": [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 2, 1, 2, 1, 1],
    "bouche": [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1],
    "lunettes": [0, 1, 2, 0, 2, 2, 4, 2, 3, 2, 3],
    "tete": [0, 0, 4, 3, 1, 3, 2, 4, 2, 3, 2, 2, 2, 1, 3],
    "parure": [0, 1, 1, 2, 0, 0, 0, 1, 4, 2],
    "outil": [0, 1, 0, 2, 1, 1, 3, 3, 4, 2],
    "meches": [0, 0, 0, 0, 0],
    "matiere": [0, 2, 2, 3, 3, 4],
}


def tidy(slot, items):
    out = []
    for name, layers in items:
        done = []
        for flags, color, alpha, width, d in layers:
            # De dos, on ne voit ni lunettes ni moustache ; une écharpe, si.
            if slot != "tete" and "s" not in flags and "f" not in flags:
                flags += "f"
            assert len(d) % 6 == 2, name
            num = lambda v: int(v) if v == int(v) else v
            done.append([flags, color, alpha, width, [num(round(v, 1)) for v in d]])
        out.append([name, done])
    return out


def main():
    all_ = {"lunettes": tidy("lunettes", LUNETTES), "tete": tidy("tete", TETE), "parure": tidy("parure", PARURE), "outil": tidy("outil", OUTILS)}
    for slot, items in all_.items():
        assert len(items) == len(NIVEAUX[slot]), slot
    lines = [f'"niveau_max":{NIVEAU_MAX}', f'"niveaux":{json.dumps(NIVEAUX, separators=(",", ":"))}']
    for slot, items in all_.items():
        rows = ",\n".join(json.dumps(i, ensure_ascii=False, separators=(",", ":")) for i in items)
        lines.append(f"{json.dumps(slot)}:[\n{rows}\n]")
    to = ROOT / "assets/accessoires.json"
    to.write_text("{" + ",\n".join(lines) + "}\n", encoding="utf-8")
    print(to, to.stat().st_size, {k: len(v) for k, v in all_.items()})


if __name__ == "__main__":
    main()

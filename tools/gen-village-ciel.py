#!/usr/bin/env python3
"""Le ciel de « Loup-garou » et ce qui y bouge, pour l'application et la page web.

    python3 tools/gen-village-ciel.py      (demande bpy, numpy et Pillow)

Écrit dans `assets/jeux/` : `village-ciel.webp` (la nuit, puis le jour en dessous),
`village-lune.webp`, `village-nuages.webp` (une bande qui se répète, pour les nuages
comme pour la brume), `village-halo.webp` (une tache douce : fumée, flammes, lueurs),
`village-devant.webp` (les branches du premier plan, à gauche ; à droite, on les
retourne) et `village-mini.webp` (le village en petit), une fois `gen-village.py` passé.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageFilter

sys.path.insert(0, str(Path(__file__).resolve().parent))
from volume import *  # noqa: E402,F403

ROOT = Path(__file__).resolve().parent.parent
SORTIE = ROOT / "assets/jeux"
hasard = np.random.default_rng(7)


def bruit(w, h, px, py, graine):
    """Un bruit doux qui se répète d'un bord à l'autre : `px` × `py` bosses."""
    r = np.random.default_rng(graine)
    g = r.random((py, px))
    x, y = np.linspace(0, px, w, endpoint=False), np.linspace(0, py, h, endpoint=False)
    x0, y0 = x.astype(int), y.astype(int)
    fx, fy = x - x0, y - y0
    fx, fy = fx * fx * (3 - 2 * fx), (fy * fy * (3 - 2 * fy))[:, None]
    a, b = g[y0 % py][:, x0 % px], g[y0 % py][:, (x0 + 1) % px]
    c, d = g[(y0 + 1) % py][:, x0 % px], g[(y0 + 1) % py][:, (x0 + 1) % px]
    return (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy


def fumee(w, h, px, py, graine, n=6):
    return sum(bruit(w, h, px * 2 ** i, py * 2 ** i, graine + i) * 0.5 ** (i + 1) for i in range(n))


def rampe(h, points):
    y = np.linspace(0, 1, h)
    c = [[int(q[i:i + 2], 16) for i in (1, 3, 5)] for _, q in points]
    return np.stack([np.interp(y, [p for p, _ in points], [q[i] for q in c]) for i in range(3)], -1)


def ciel_de_nuit(w, h):
    a = np.repeat(rampe(h, [(0, "#070a26"), (0.3, "#131a4c"), (0.55, "#2f2f74"), (0.75, "#5a4488"), (1, "#7a5488")])[:, None], w, 1)
    x, y = np.meshgrid(np.linspace(0, 1, w), np.linspace(0, 1, h))
    # La Voie lactée, en travers.
    d = (y - 0.02 - 0.42 * x) / 0.13
    voie = np.exp(-d * d) * (0.35 + 0.9 * fumee(w, h, 5, 4, 30)) * np.clip(1 - y * 1.7, 0, 1)
    a += voie[..., None] * np.array([74, 72, 128])
    a += (hasard.normal(0, 0.9, (h, w)))[..., None]
    im = Image.fromarray(a.clip(0, 255).astype("uint8"))
    etoiles = np.zeros((h, w, 3))
    for _ in range(1100):
        px, py = int(hasard.random() * (w - 2)), int(hasard.random() ** 1.3 * h * 0.6)
        etoiles[py, px] = np.array([[255, 255, 255], [200, 214, 255], [255, 232, 200]][hasard.integers(3)]) * hasard.random() ** 2.6
    return ImageChops.add(im, Image.fromarray(etoiles.astype("uint8")))


def ciel_de_jour(w, h):
    a = np.repeat(rampe(h, [(0, "#3f8fd6"), (0.3, "#74bbea"), (0.55, "#bfe2f0"), (0.75, "#ffe9c4"), (1, "#ffd9a8")])[:, None], w, 1)
    a += (hasard.normal(0, 0.9, (h, w)))[..., None]
    return Image.fromarray(a.clip(0, 255).astype("uint8"))


def nuages(w, h):
    n = fumee(w, h, 6, 3, 60, 7)
    y = np.linspace(-1, 1, h)[:, None]
    bosse = np.clip(1 - np.abs(y) ** 2.2, 0, 1)
    a = np.clip((n * 0.62 + bosse * 0.36 - 0.60) / 0.20, 0, 1)
    a = a * a * (3 - 2 * a) * np.clip((1 - np.abs(y)) * 4, 0, 1)
    # Éclairés par le haut.
    haut = np.roll(a, 7, 0)
    clair = np.clip(0.80 + 0.32 * (a - haut) + 0.22 * (n - 0.5), 0.6, 1)
    c = (clair * 255)[..., None].repeat(3, -1)
    return Image.fromarray(np.dstack([c, a * 235]).clip(0, 255).astype("uint8"), "RGBA")


def lune(n):
    s = neuf(n, n, 48)
    ciel("#20284a", 0.25)
    o = vue((0, -10, 0), (0, 0, 0), 50)
    o.data.type, o.data.ortho_scale = "ORTHO", 2.04
    m = mat("#fff0cc", 1.0, glow=0.42, bump=0.35, grain=2.2, autre="#d9bf90")
    boule(m, 0, 0, 0, 1, fin=96)
    r = random.Random(4)
    for _ in range(26):
        a, b, k = r.uniform(-1.1, 1.1), r.uniform(-1.1, 1.1), r.uniform(0.04, 0.17)
        d = Vector((math.sin(a) * math.cos(b), -math.cos(a) * math.cos(b), math.sin(b)))
        q = d.to_track_quat("Z", "Y").to_matrix().to_4x4()
        tour([(k * 0.02, -0.012), (k * 0.7, -0.008), (k * 0.86, 0.016), (k, 0.02), (k * 1.25, -0.012)], m, Matrix.Translation(d * 0.997) @ q, 32)
    lampe((-6, -7, 6), "#fff4dc", 3.0, 0.05, "SUN", (0, 0, 0))
    rendre("/tmp/village/lune.png")
    return Image.open("/tmp/village/lune.png").convert("RGBA")


def devant(w, h):
    """Des branches de sapin qui entrent par la gauche, et des fougères en bas."""
    neuf(w, h, 32)
    ciel("#c0d0ff", 0.5)
    o = vue((0, -20, 0), (0, 0, 0), 50)
    o.data.type, o.data.ortho_scale = "ORTHO", 10
    r = random.Random(3)
    V, F = [[], [], []], [[], [], []]
    bois = mat("#4a3524", 0.9)

    def aiguille(p, d, l, e):
        k = r.randrange(3)
        n = Vector((d.z, 0, -d.x)).normalized() * e
        i = len(V[k])
        V[k] += [p - n, p + n, p + d * l]
        F[k].append([i, i + 1, i + 2])

    def branche(p, d, l, e, rang=0):
        pts = [p + d * l * t + Vector((0, r.uniform(-0.1, 0.1), -0.30 * l * t * t)) for t in (0, 0.33, 0.66, 1)]
        tuyau(bois, pts, e, bout=e * 0.25, fin=6)
        for i in range(int(l * 46)):
            t = r.random()
            q = p + d * l * t + Vector((0, r.uniform(-0.2, 0.2), -0.30 * l * t * t))
            c = r.choice((-1, 1))
            u = (d + Vector((-d.z, 0, d.x)) * c * r.uniform(0.5, 1.2) + Vector((0, r.uniform(-0.4, 0.4), -0.25))).normalized()
            aiguille(q, u, r.uniform(0.2, 0.36) * (1.1 - 0.5 * t), 0.017)
        if rang < 2:
            for i in range(7 if rang == 0 else 4):
                t = 0.12 + 0.8 * i / 7
                q = p + d * l * t + Vector((0, 0, -0.30 * l * t * t))
                c = 1 if i % 2 else -1
                u = (d * 0.9 + Vector((-d.z, 0, d.x)) * c * 0.75).normalized()
                branche(q, u, l * (0.44 - 0.22 * t), e * 0.5, rang + 1)
    for z, l, a in ((5.1, 3.4, -0.28), (4.1, 3.0, -0.16), (3.0, 2.3, -0.2), (1.9, 1.5, -0.1)):
        branche(Vector((-2.75, r.uniform(-0.5, 0.5), z)), Vector((math.cos(a), 0, math.sin(a))), l, 0.07)
    for x, l, a in ((-2.6, 2.6, 0.9), (-2.4, 2.9, 1.25), (-2.0, 2.3, 1.0), (-2.9, 2.9, 1.5), (-1.5, 1.7, 1.1), (-0.9, 1.1, 1.25)):
        d = Vector((math.cos(a), 0, math.sin(a)))
        p = Vector((x, r.uniform(-0.6, 0.2), -5.4))
        for i in range(90):
            t = i / 90
            q = p + d * l * t + Vector((0.5 * l * t * t, 0, -0.28 * l * t * t))
            for c in (-1, 1):
                aiguille(q, (Vector((c * 0.95, -0.2, 0.32)) + d * 0.3).normalized(), 0.62 * l * 0.36 * math.sin(math.pi * min(1, 0.12 + t * 0.88)) + 0.02, 0.026)
    for v, f, c in zip(V, F, ("#3f7a5a", "#2f6349", "#4f8a5e")):
        objet(v, f, mat(c, 0.8))
    lampe((8, -6, 9), "#ffffff", 2.4, 0.2, "SUN", (0, 0, 0))
    rendre("/tmp/village/devant.png")
    # Trop près pour être net.
    return Image.open("/tmp/village/devant.png").convert("RGBA").filter(ImageFilter.GaussianBlur(1.6))


def ecrit(im, nom, q=86):
    im.save(SORTIE / nom, quality=q, method=6)
    print(nom, im.size, (SORTIE / nom).stat().st_size // 1024, "Ko")


w, h = 1200, 750
deux = Image.new("RGB", (w, h * 2))
nuit = ciel_de_nuit(w, h)
deux.paste(nuit, (0, 0))
deux.paste(ciel_de_jour(w, h), (0, h))
ecrit(deux, "village-ciel.webp", 88)
ecrit(nuages(1536, 384), "village-nuages.webp", 80)
n = 128
d = np.hypot(*np.meshgrid(np.linspace(-1, 1, n), np.linspace(-1, 1, n))).clip(0, 1)
doux = np.dstack([np.full((n, n, 3), 255), ((1 - d * d) ** 2.4 * 255)]).astype("uint8")
Image.fromarray(doux, "RGBA").save(SORTIE / "village-halo.webp", lossless=True)
ecrit(lune(512), "village-lune.webp", 88)
ecrit(devant(480, 960), "village-devant.webp", 82)
if (SORTIE / "village-lueurs.webp").exists():
    v = Image.open(SORTIE / "village-nuit.webp").convert("RGBA")
    f = nuit.resize(v.size).convert("RGBA")
    l = Image.open(SORTIE / "village-lune.webp").convert("RGBA").resize((250, 250), Image.LANCZOS)
    f.alpha_composite(l, (1290, 70))
    f.alpha_composite(v)
    f = f.convert("RGB")
    e = Image.open(SORTIE / "village-lueurs.webp").convert("RGB")
    for g in (0, 1):
        f = ImageChops.add(f, e.crop((0, g * e.height // 2, e.width, (g + 1) * e.height // 2)).resize(v.size, Image.BICUBIC))
    ecrit(f.crop((160, 60, 1760, 1060)).resize((800, 500), Image.LANCZOS), "village-mini.webp", 84)

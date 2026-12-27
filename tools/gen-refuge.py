#!/usr/bin/env python3
"""Modélise le refuge du jeu « Qui a soufflé ? » et le rend d'avance, vu d'en haut.

    python3 tools/gen-refuge.py [--essai]      (demande bpy, numpy et Pillow)
    python3 tools/gen-refuge.py --plan         (le plan seul, sans bpy)

Écrit `assets/jeux/refuge.webp`, `refuge-mini.webp` et `refuge.json`. Le plan donne les
cases où l'on marche (`.`), les murs (`#`) et les meubles (`o` : on ne passe pas, mais
on voit par-dessus), puis les corvées, les cheminées et le reste. Le serveur, l'application
et la page web lisent le même : une case mesure une unité, x vers la droite, y vers le bas.

L'image est penchée : ce qui est haut monte d'autant. Un mur monte d'une case, donc il
faut deux rangées de `#` entre deux pièces l'une au-dessus de l'autre.
"""
import json
import math
import random
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SORTIE = ROOT / "assets/jeux"
W, H = 50, 34
FIN = 60  # points par case

# Pièces : nom, x, y, largeur, hauteur, sol (sorte, couleurs), lumière (couleur, force).
PIECES = [
    ("Observatoire", 2, 3, 12, 8, ("tapis", "#2c3766", "#36437c"), ("#8fb0ff", 1.0)),
    ("Dortoir", 18, 3, 12, 7, ("bois", "#a4603f", "#8a4d33"), ("#ffb9a0", 0.9)),
    ("Cuisine", 35, 3, 13, 8, ("damier", "#e9cfa6", "#c9713f"), ("#ffd9a0", 1.0)),
    ("Serre", 2, 15, 10, 8, ("dalle", "#5d8a6b", "#4c7760"), ("#b8ffce", 0.9)),
    ("Grande salle", 17, 13, 16, 10, ("bois", "#b97842", "#9c6136"), ("#ffb070", 1.0)),
    ("Atelier", 38, 15, 10, 8, ("bois", "#c39a5c", "#a98149"), ("#ffe0a8", 1.0)),
    ("Chaufferie", 2, 26, 12, 6, ("dalle", "#7c4a48", "#693c3e"), ("#ff8a66", 1.1)),
    ("Réserve", 19, 26, 12, 6, ("bois", "#74558c", "#634878"), ("#e3b0ff", 0.9)),
    ("Bûcher", 36, 26, 12, 6, ("neige", "#b9cfe6", "#a6bfda"), ("#bcdcff", 0.9)),
]
COULOIRS = [
    (14, 6, 4, 2), (30, 6, 5, 2), (12, 18, 5, 2), (33, 18, 5, 2), (14, 28, 5, 2), (31, 28, 5, 2),
    (6, 11, 2, 4), (6, 23, 2, 3), (23, 10, 2, 3), (42, 11, 2, 4), (42, 23, 2, 3),
]
# Meubles : cases prises (x, y, largeur, hauteur). Le décor de chacun est dans `meubles`.
PRIS = [
    (7, 5, 2, 2),                                    # lunette
    (18, 3, 2, 1), (21, 3, 2, 2), (24, 3, 2, 2), (27, 3, 1, 2),    # commode, lits, table de nuit
    (35, 3, 8, 1), (39, 7, 3, 1), (47, 6, 1, 3),     # plan de travail, table, évier
    (3, 17, 3, 1), (3, 20, 3, 1), (9, 16, 2, 1), (9, 21, 2, 1),    # bacs
    (24, 17, 2, 2), (30, 20, 1, 1), (18, 21, 2, 1),  # grand feu, cloche, canapé
    (38, 15, 3, 1), (47, 18, 1, 2), (45, 21, 1, 1),  # établi, radio, meule
    (9, 26, 3, 2), (2, 29, 1, 2),                    # chaudière, pompe
    (20, 26, 4, 1), (28, 26, 2, 1), (19, 31, 2, 1), (30, 31, 1, 1), (25, 29, 1, 1),  # étagères, coffre, tonneaux
    (36, 26, 5, 1), (39, 29, 1, 1),                  # bûches, billot
]
# Corvées : sorte de geste, ce qu'on fait, et où l'on se tient.
CORVEES = [
    ("Regler", "Régler la lunette", 8.0, 7.5),
    ("Trier", "Relier les étoiles", 11.6, 3.7),
    ("Retenir", "Remonter la boîte à musique", 19.0, 4.5),
    ("Frotter", "Secouer le tapis", 24.0, 7.4),
    ("Remplir", "Servir la soupe", 37.6, 4.5),
    ("Trier", "Ranger les épices", 41.0, 4.5),
    ("Frotter", "Faire la vaisselle", 46.5, 7.5),
    ("Remplir", "Arroser les semis", 4.5, 18.5),
    ("Trier", "Cueillir les tomates", 9.9, 17.5),
    ("Frotter", "Balayer les cendres", 18.4, 14.4),
    ("Viser", "Planter des clous", 39.5, 16.5),
    ("Regler", "Capter la radio", 46.4, 19.0),
    ("Regler", "Régler la chaudière", 10.5, 28.5),
    ("Viser", "Pomper l'eau", 3.6, 30.0),
    ("Trier", "Ranger les bocaux", 22.0, 27.5),
    ("Retenir", "Ouvrir le coffre", 29.0, 27.5),
    ("Viser", "Fendre du bois", 39.5, 30.5),
    ("Frotter", "Déblayer la neige", 46.4, 30.4),
]
# Conduits de cheminée : trois réseaux de trois.
CHEMINEES = [
    (3.6, 3.6, 0), (3.2, 15.6, 0), (13.0, 26.6, 0),
    (29.0, 3.6, 1), (31.0, 13.6, 1), (26.0, 26.6, 1),
    (45.4, 3.6, 2), (45.9, 15.6, 2), (46.9, 26.6, 2),
]
VOLETS = [(5.8, 3.6), (44.7, 26.6)]
LANTERNE = (4.6, 26.6)
CLOCHE = (30.5, 21.5)
FEU = (25.0, 18.0)


def plan():
    cases = [["#"] * W for _ in range(H)]
    for x, y, w, h in [p[1:5] for p in PIECES] + COULOIRS:
        for j in range(y, y + h):
            cases[j][x:x + w] = "." * w
    for x, y, w, h in PRIS:
        for j in range(y, y + h):
            for i in range(x, x + w):
                assert cases[j][i] == ".", (x, y)
                cases[j][i] = "o"
    return {
        "taille": [W, H],
        "cases": ["".join(r) for r in cases],
        "pieces": [{"nom": n, "x": x, "y": y, "w": w, "h": h} for n, x, y, w, h, _, _ in PIECES],
        "corvees": [{"geste": g, "nom": n, "x": x, "y": y} for g, n, x, y in CORVEES],
        "cheminees": [{"x": x, "y": y, "reseau": r} for x, y, r in CHEMINEES],
        "volets": [list(v) for v in VOLETS],
        "lanterne": list(LANTERNE),
        "cloche": list(CLOCHE),
        "feu": list(FEU),
    }


def rendre(essai):
    import bpy
    from mathutils import Vector
    from PIL import Image

    ANGLE = math.radians(52)
    SIN, COS = math.sin(ANGLE), math.cos(ANGLE)
    MUR = 1 / COS  # monte d'une case exactement
    cases = plan()["cases"]
    alea = random.Random(7)

    def lin(c, k=1.0):
        c = c.lstrip("#")
        f = lambda v: v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
        return tuple(f(int(c[i:i + 2], 16) / 255) * k for i in (0, 2, 4)) + (1,)

    def at(x, y, z=0.0):
        """Un point de la carte, à cette hauteur."""
        return Vector((x, -y / SIN, z))

    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.device = "CPU"
    s.cycles.samples = 12 if essai else 72
    s.cycles.use_denoising = True
    s.cycles.max_bounces = 4
    s.cycles.caustics_reflective = s.cycles.caustics_refractive = False
    s.view_settings.view_transform = "Standard"
    k = 0.4 if essai else 1
    s.render.resolution_x, s.render.resolution_y = round(W * FIN * k), round(H * FIN * k)
    s.render.image_settings.file_format = "PNG"
    cam = bpy.data.cameras.new("vue")
    cam.type, cam.ortho_scale, cam.clip_end = "ORTHO", max(W, H), 300
    eye = bpy.data.objects.new("vue", cam)
    eye.location = at(W / 2, H / 2) + Vector((0, -COS, SIN)) * 90
    eye.rotation_euler = (math.pi / 2 - ANGLE, 0, 0)
    s.collection.objects.link(eye)
    s.camera = eye
    world = bpy.data.worlds.new("ciel")
    s.world = world
    world.use_nodes = True
    fond = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    fond.inputs[0].default_value = (0.42, 0.40, 0.60, 1)
    fond.inputs[1].default_value = 0.42

    # --- Matières -----------------------------------------------------------------------
    cache = {}

    def mat(color, rough=0.6, metal=0.0, glow=0.0, bump=0.0):
        key = (color, rough, metal, glow, bump)
        if key in cache:
            return cache[key]
        m = bpy.data.materials.new("m")
        m.use_nodes = True
        nt = m.node_tree
        b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
        b.inputs["Base Color"].default_value = lin(color)
        b.inputs["Roughness"].default_value = rough
        b.inputs["Metallic"].default_value = metal
        if glow:
            b.inputs["Emission Color"].default_value = lin(color)
            b.inputs["Emission Strength"].default_value = glow
        if bump:
            noise, bu = nt.nodes.new("ShaderNodeTexNoise"), nt.nodes.new("ShaderNodeBump")
            noise.inputs["Scale"].default_value = 6
            bu.inputs["Strength"].default_value = bump
            nt.links.new(noise.outputs[0], bu.inputs["Height"])
            nt.links.new(bu.outputs[0], b.inputs["Normal"])
        cache[key] = m
        return m

    def sol(kind, a, c):
        """Un sol : planches, damier, dalles, tapis ou neige."""
        m = bpy.data.materials.new("sol")
        m.use_nodes = True
        nt = m.node_tree
        n, link = nt.nodes, nt.links
        b = next(x for x in n if x.type == "BSDF_PRINCIPLED")
        b.inputs["Roughness"].default_value = 0.55 if kind in ("bois", "damier") else 0.85
        geo = n.new("ShaderNodeNewGeometry")
        noise = n.new("ShaderNodeTexNoise")
        noise.inputs["Scale"].default_value = 1.6
        if kind in ("bois", "dalle"):
            t = n.new("ShaderNodeTexBrick")
            t.inputs["Color1"].default_value, t.inputs["Color2"].default_value = lin(a), lin(c)
            t.inputs["Mortar"].default_value = lin(c, 0.35)
            t.inputs["Scale"].default_value = 1
            t.inputs["Mortar Size"].default_value = 0.018 if kind == "bois" else 0.035
            t.inputs["Brick Width"].default_value = 3.2 if kind == "bois" else 1.3
            t.inputs["Row Height"].default_value = 0.52 if kind == "bois" else 1.1
            link.new(geo.outputs["Position"], t.inputs["Vector"])
            out = t.outputs["Color"]
        elif kind == "damier":
            t = n.new("ShaderNodeTexChecker")
            t.inputs["Color1"].default_value, t.inputs["Color2"].default_value = lin(a), lin(c)
            t.inputs["Scale"].default_value = 1
            link.new(geo.outputs["Position"], t.inputs["Vector"])
            out = t.outputs["Color"]
        else:
            mix = n.new("ShaderNodeValToRGB")
            e = mix.color_ramp.elements
            e[0].position, e[0].color = 0.4, lin(c)
            e[1].position, e[1].color = 0.6, lin(a)
            link.new(geo.outputs["Position"], noise.inputs["Vector"])
            link.new(noise.outputs[0], mix.inputs[0])
            out = mix.outputs[0]
        link.new(out, b.inputs["Base Color"])
        bump = n.new("ShaderNodeBump")
        bump.inputs["Strength"].default_value = 0.35 if kind == "neige" else 0.12
        fine = n.new("ShaderNodeTexNoise")
        fine.inputs["Scale"].default_value = 2.5 if kind == "neige" else 9
        link.new(geo.outputs["Position"], fine.inputs["Vector"])
        link.new(fine.outputs[0], bump.inputs["Height"])
        link.new(bump.outputs[0], b.inputs["Normal"])
        return m

    # --- Formes ---------------------------------------------------------------------------
    def ajoute(o, m, rond=0.0, lisse=False):
        o.data.materials.clear()
        o.data.materials.append(m)
        if rond:
            b = o.modifiers.new("b", "BEVEL")
            b.width, b.segments, b.limit_method = rond, 3, "ANGLE"
        if lisse:
            for p in o.data.polygons:
                p.use_smooth = True
        return o

    def bloc(x, y, w, d, h, m, z=0.0, rond=0.05, tour=0.0):
        """Un pavé : coin en haut à gauche sur la carte, largeur, profondeur, hauteur."""
        bpy.ops.mesh.primitive_cube_add(size=1, location=at(x + w / 2, y + d / 2, z + h / 2), rotation=(0, 0, tour))
        o = bpy.context.object
        o.scale = (w, d / SIN, h)
        bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
        return ajoute(o, m, rond)

    def tube(x, y, r, h, m, z=0.0, r2=None, rond=0.03, rot=(0, 0, 0), cotes=32):
        bpy.ops.mesh.primitive_cone_add(vertices=cotes, radius1=r, radius2=r if r2 is None else r2, depth=h, location=at(x, y, z + h / 2), rotation=rot)
        return ajoute(bpy.context.object, m, rond)

    def boule(x, y, z, r, m, aplati=1.0):
        bpy.ops.mesh.primitive_uv_sphere_add(segments=24, ring_count=14, radius=r, location=at(x, y, z))
        o = bpy.context.object
        o.scale = (1, 1, aplati)
        return ajoute(o, m, lisse=True)

    def buche(x, y, z, long, r, m, bout, tour=0.0):
        o = tube(x, y, r, long, m, z - long / 2, rot=(0, math.pi / 2, tour), cotes=18)
        for c in (-1, 1):
            d = Vector((math.cos(tour), math.sin(tour), 0)) * (long / 2 + 0.004) * c
            e = tube(x, y, r * 0.82, 0.02, bout, z - 0.01, rot=(0, math.pi / 2, tour), rond=0, cotes=18)
            e.location = e.location + d
        return o

    def lampe(x, y, z, color, power, r=0.4):
        l = bpy.data.lights.new("l", "POINT")
        l.energy, l.color, l.shadow_soft_size = power, lin(color)[:3], r
        o = bpy.data.objects.new("l", l)
        o.location = at(x, y, z)
        s.collection.objects.link(o)

    BOIS, FONCE, CLAIR = mat("#8a4f2c", 0.55, bump=0.1), mat("#54301f", 0.6, bump=0.1), mat("#d79a5b", 0.55)
    PIERRE, SOMBRE = mat("#8b7f86", 0.85, bump=0.35), mat("#5a5160", 0.85, bump=0.35)
    LAITON, FER = mat("#e0a63f", 0.28, 0.9), mat("#6d7486", 0.38, 0.8)
    NOIR, CREME = mat("#1b1520", 0.7), mat("#f6e6cc", 0.7)
    ORANGE, TEAL, OR = mat("#ff502b", 0.5), mat("#2f9c86", 0.5), mat("#f2b84b", 0.5)
    BRAISE, LUEUR = mat("#ff6a20", glow=5), mat("#ffd58a", glow=6)

    # --- Sols et murs -----------------------------------------------------------------------
    def plaque(x, y, w, h, m, z):
        bpy.ops.mesh.primitive_plane_add(size=1, location=at(x + w / 2, y + h / 2, z))
        o = bpy.context.object
        o.scale = (w, h / SIN, 1)
        return ajoute(o, m)

    couloir = sol("bois", "#7d5140", "#6b4335")
    for x, y, w, h in COULOIRS:
        plaque(x - 0.2, y - 0.2, w + 0.4, h + 0.4, couloir, 0.0)
        tapis = mat("#a13a3a", 0.95, bump=0.3)
        if w > h:
            plaque(x + 0.3, y + 0.55, w - 0.6, h - 1.1, tapis, 0.012)
        else:
            plaque(x + 0.55, y + 0.3, w - 1.1, h - 0.6, tapis, 0.012)
    for _, x, y, w, h, (kind, a, c), (teinte, force) in PIECES:
        plaque(x, y, w, h, sol(kind, a, c), 0.004)
        for i in range(2):
            lampe(x + w * (0.27 + 0.46 * i), y + h * 0.55, 3.4, teinte, 265 * force, 0.9)
    for x, y, w, h in COULOIRS:
        lampe(x + w / 2, y + h / 2, 2.6, "#ffc080", 45, 0.5)
    teintes = {n: t for n, t in zip([p[0] for p in PIECES], [
        "#4a5aa0", "#c9806a", "#e8b06a", "#77a98a", "#a8553a", "#b98a50", "#8a4c4a", "#8a6aa8", "#7f9cc0"])}
    dessus = mat("#2a1a26", 0.9)

    def piece_sous(x, y):
        for n, px, py, pw, ph, _, _ in PIECES:
            if px <= x < px + pw and py <= y < py + ph:
                return n
        return None
    for j in range(H):
        i = 0
        while i < W:
            # Une suite de cases de mur qui ont un mur au-dessus d'elles.
            if not (cases[j][i] == "#" and (j == 0 or cases[j - 1][i] == "#")):
                i += 1
                continue
            bas = j + 1 < H and cases[j + 1][i] != "#"
            nom = piece_sous(i, j + 1) if bas else None
            k2 = i
            while k2 < W and cases[j][k2] == "#" and (j == 0 or cases[j - 1][k2] == "#"):
                b2 = j + 1 < H and cases[j + 1][k2] != "#"
                if (b2, piece_sous(k2, j + 1) if b2 else None) != (bas, nom):
                    break
                k2 += 1
            # Le corps du mur, plus sombre au-dessus qu'en façade.
            bloc(i, j, k2 - i, 1, MUR - 0.02, dessus, rond=0)
            if bas:
                face = mat(teintes.get(nom, "#8d5f4a"), 0.8, bump=0.08)
                bloc(i, j + 0.96, k2 - i, 0.06, MUR, face, rond=0)
                bloc(i, j + 0.94, k2 - i, 0.13, 0.34, FONCE, rond=0.02)
                bloc(i, j + 0.93, k2 - i, 0.13, 0.12, BOIS, z=MUR - 0.1, rond=0.02)
                for q in range(i, k2 + 1, 2):
                    bloc(q - 0.06, j + 0.93, 0.14, 0.13, MUR, FONCE, rond=0.02)
            i = k2
    # Un liseré clair en haut de chaque mur : on lit la forme des pièces d'un coup d'œil.
    bord = mat("#7a4a3a", 0.7)
    for j in range(H):
        for i in range(W):
            if cases[j][i] == "#":
                continue
            for dx in (-1, 1):
                if cases[j][i + dx] == "#" and cases[j - 1][i + dx] == "#":
                    bloc(i + (1 if dx > 0 else -0.12), j, 0.12, 1, MUR + 0.03, bord, rond=0)
            if cases[j + 1][i] == "#":
                bloc(i, j + 2, 1, 0.12, MUR + 0.03, bord, rond=0)

    # --- Ce qui se retrouve partout ------------------------------------------------------------
    def cheminee(x, y):
        """Un foyer au mur, assez large pour s'y glisser."""
        n = math.floor(y)
        bloc(x - 0.95, n - 0.08, 0.36, 0.42, 1.25, PIERRE)
        bloc(x + 0.59, n - 0.08, 0.36, 0.42, 1.25, PIERRE)
        bloc(x - 1.05, n - 0.1, 2.1, 0.5, 0.2, FONCE, z=1.25)
        bloc(x - 0.6, n - 0.02, 1.2, 0.05, 1.25, NOIR, rond=0)
        bloc(x - 0.6, n, 1.2, 0.5, 0.03, NOIR, rond=0)
        bloc(x - 0.7, n - 0.05, 1.4, 0.3, 0.6, SOMBRE, z=1.45)
        for d in (-0.2, 0.15):
            boule(x + d, n + 0.18, 0.05, 0.09, BRAISE, 0.6)
    for x, y, _ in CHEMINEES:
        cheminee(x, y)

    def volet(x, y):
        n = math.floor(y)
        bloc(x - 0.62, n - 0.06, 1.24, 0.1, 1.2, FONCE, z=0.3)
        bloc(x - 0.5, n - 0.03, 1.0, 0.1, 0.98, mat("#9fd0ff", 0.2, glow=1.1), z=0.41, rond=0)
        bloc(x - 0.04, n - 0.01, 0.08, 0.1, 1.0, FONCE, z=0.4, rond=0)
        bloc(x - 0.5, n - 0.01, 1.0, 0.1, 0.07, FONCE, z=0.86, rond=0)
        for c in (-1, 1):
            bloc(x + c * 0.86 - 0.24, n + 0.0, 0.48, 0.07, 1.2, TEAL, z=0.3)
            for q in range(4):
                bloc(x + c * 0.86 - 0.18, n + 0.03, 0.36, 0.06, 0.07, mat("#237a69"), z=0.45 + q * 0.26, rond=0)
    for v in VOLETS:
        volet(*v)

    def bougie(x, y, z):
        tube(x, y, 0.06, 0.2, CREME, z)
        boule(x, y, z + 0.27, 0.05, LUEUR, 1.6)

    def pot(x, y, r=0.26, haut=0.8, z=0.0):
        tube(x, y, r * 0.75, 0.38, mat("#c8653a", 0.7), z, r2=r)
        for n in range(9):
            a = n / 9 * math.tau
            f = tube(x + math.cos(a) * 0.12, y + math.sin(a) * 0.1, 0.09, haut, mat("#3f8a55" if n % 2 else "#57a868", 0.6), z + 0.3, r2=0.0, rot=(math.sin(-a) * -0.5, math.cos(a) * 0.5, 0), cotes=6)
            f.scale = (1, 0.5, 1)

    def tapis_rond(x, y, r, couleurs):
        for n, c in enumerate(couleurs):
            q = tube(x, y, r * (1 - n * 0.17), 0.015, mat(c, 0.95, bump=0.25), 0.006 + n * 0.008, rond=0, cotes=64)
            q.scale = (1, 1, 1)

    # --- Observatoire
    tapis_rond(8, 6.2, 3.1, ["#f2b84b", "#24305e", "#3b4b8f"])
    for a in (0, 1, 2):
        t = a / 3 * math.tau + 0.5
        tube(8 + math.cos(t) * 0.35, 5.95 + math.sin(t) * 0.3, 0.05, 0.95, FONCE, 0, rot=(math.sin(t) * -0.35, math.cos(t) * -0.35, 0))
    tube(8, 5.95, 0.12, 0.3, LAITON, 0.85)
    tube(8, 5.95, 0.25, 1.5, mat("#d8503a", 0.35), 0.55, r2=0.32, rot=(math.radians(-58), 0, 0.35))
    for d, r in ((0.05, 0.35), (1.28, 0.28)):
        o = tube(8, 5.95, r, 0.14, LAITON, 1.23, rot=(math.radians(-58), 0, 0.35))
        o.location = o.location + (o.rotation_euler.to_matrix() @ Vector((0, 0, d - 0.65)))
    bloc(10.3, 2.95, 2.6, 0.08, 1.15, mat("#141a3c", 0.8), z=0.35)
    bloc(10.2, 2.93, 2.8, 0.08, 1.3, LAITON, z=0.27)
    for n in range(16):
        boule(10.5 + alea.random() * 2.2, 3.05, 0.5 + alea.random() * 0.85, 0.03 + 0.03 * alea.random(), LUEUR)
    boule(12.4, 9.6, 0.62, 0.42, mat("#3f86c9", 0.35))
    tube(12.4, 9.6, 0.3, 0.2, LAITON)
    pot(2.8, 9.9)
    for n, c in enumerate(["#d9503a", "#2f9c86", "#f2b84b", "#5a6bd0"]):
        bloc(2.4, 7.0 + n * 0.02, 0.8, 0.5, 0.13, mat(c), z=n * 0.13, tour=0.1 * (n % 3 - 1))

    # --- Dortoir
    tapis_rond(24, 7.35, 1.5, ["#fff0d8", "#e0705a", "#f6cf8a", "#e0705a"])
    for x, c in ((21, "#2f9c86"), (24, "#5a6bd0")):
        bloc(x + 0.1, 3.05, 1.8, 0.12, 1.1, BOIS)
        bloc(x + 0.1, 3.1, 1.8, 1.8, 0.35, BOIS)
        bloc(x + 0.18, 3.18, 1.64, 1.66, 0.22, CREME, z=0.3, rond=0.09)
        bloc(x + 0.14, 3.85, 1.72, 1.04, 0.24, mat(c, 0.9, bump=0.2), z=0.32, rond=0.1)
        bloc(x + 0.4, 3.25, 1.2, 0.42, 0.2, mat("#ffffff", 0.9), z=0.48, rond=0.09)
    bloc(27.1, 3.1, 0.8, 0.8, 0.7, BOIS)
    bougie(27.5, 3.5, 0.7)
    bloc(18.1, 3.05, 1.8, 0.85, 0.75, CLAIR)
    for q in (0, 1):
        bloc(18.25 + q * 0.85, 3.86, 0.7, 0.08, 0.5, mat("#b87a42"), z=0.12)
        boule(18.6 + q * 0.85, 3.98, 0.4, 0.05, LAITON)
    bloc(18.65, 3.25, 0.7, 0.4, 0.3, mat("#c03a5a", 0.3), z=0.75)
    boule(19.0, 3.4, 1.2, 0.13, OR)
    pot(29.3, 9.0)
    bloc(18.2, 8.6, 1.0, 0.7, 0.5, mat("#7a4630"))
    bloc(18.15, 8.55, 1.1, 0.8, 0.14, FONCE, z=0.5)

    # --- Cuisine
    bloc(35.05, 3.05, 7.9, 0.85, 0.72, mat("#3f7f86", 0.5))
    bloc(35, 3.0, 8, 0.95, 0.1, CREME, z=0.72)
    for q in range(7):
        bloc(35.2 + q * 1.1, 3.88, 0.95, 0.05, 0.5, mat("#58a0a4", 0.5), z=0.12)
        boule(35.7 + q * 1.1, 3.98, 0.5, 0.045, LAITON)
    tube(37.6, 3.45, 0.42, 0.45, FER, 0.82, r2=0.48)
    tube(37.6, 3.45, 0.41, 0.03, mat("#f08a34", 0.35), 1.24)
    tube(36.2, 3.45, 0.24, 0.3, mat("#d9503a", 0.35), 0.82)
    for q in range(3):
        tube(38.7 + q * 0.36, 3.6, 0.15, 0.1, CREME, 0.82, r2=0.2)
    for q, c in enumerate(["#d9503a", "#f2b84b", "#57a868", "#8a4fd0", "#e08a3a"]):
        tube(40.2 + q * 0.38, 3.35, 0.13, 0.3, mat(c, 0.25), 0.82)
        tube(40.2 + q * 0.38, 3.35, 0.1, 0.08, CLAIR, 1.12)
    bloc(39.0, 7.05, 3, 0.9, 0.12, CLAIR, z=0.55)
    for a, b in ((39.15, 7.15), (41.65, 7.15), (39.15, 7.65), (41.65, 7.65)):
        bloc(a, b, 0.16, 0.16, 0.55, BOIS)
    tube(40.5, 7.45, 0.34, 0.1, mat("#ffffff", 0.3), 0.67)
    for q, c in enumerate(["#ff8a3a", "#e0403a", "#ffd04a"]):
        boule(40.35 + q * 0.16, 7.42 + (q % 2) * 0.1, 0.86, 0.12, mat(c, 0.4))
    bloc(47.05, 6.0, 0.9, 3.0, 0.72, mat("#3f7f86", 0.5))
    bloc(47.0, 5.98, 1.0, 3.04, 0.1, CREME, z=0.72)
    bloc(47.18, 6.9, 0.65, 1.2, 0.05, mat("#8fd4e8", 0.1), z=0.81)
    for q in range(4):
        tube(47.5, 8.6, 0.24, 0.04, mat("#ffffff", 0.3), 0.82 + q * 0.05)
    pot(35.6, 10.0)

    # --- Serre
    for x, y, w, c in ((3, 17, 3, None), (3, 20, 3, "#ff8fb0"), (9, 16, 2, "#e0402f"), (9, 21, 2, "#ffd04a")):
        bloc(x + 0.05, y + 0.1, w - 0.1, 0.8, 0.45, CLAIR)
        bloc(x + 0.15, y + 0.2, w - 0.3, 0.6, 0.06, mat("#4a2c20", 0.95, bump=0.5), z=0.42)
        for q in range(int(w * 3)):
            px, py = x + 0.3 + q * (w - 0.6) / (w * 3 - 1), y + 0.35 + 0.3 * (q % 2)
            tube(px, py, 0.14, 0.42 if c else 0.24, mat("#57a868" if q % 2 else "#3f8a55", 0.6), 0.45, r2=0.02, cotes=7)
            if c:
                boule(px + 0.05, py + 0.06, 0.78, 0.1, mat(c, 0.4))
    tube(5.6, 19.0, 0.2, 0.3, mat("#3f86c9", 0.35))
    pot(2.7, 22.2, 0.3, 1.1)
    pot(11.3, 15.6, 0.28, 1.0)
    pot(11.2, 20.3, 0.24, 0.8)

    # --- Grande salle
    tapis_rond(25, 18, 4.6, ["#f2b84b", "#8f2f36", "#a83a3c", "#c04a40", "#8f2f36"])
    for n in range(14):
        a = n / 14 * math.tau
        o = boule(25 + math.cos(a) * 0.98, 18 + math.sin(a) * 0.98 * SIN, 0.12, 0.25, PIERRE if n % 2 else SOMBRE, 0.8)
        o.rotation_euler = (0, 0, a)
    tube(25, 18, 0.85, 0.05, NOIR, 0.02)
    for n in range(4):
        buche(25, 18, 0.16 + 0.1 * (n % 2), 1.3, 0.12, FONCE, CLAIR, n * math.pi / 4 + 0.2)
    for n in range(9):
        boule(25 + alea.uniform(-0.5, 0.5), 18 + alea.uniform(-0.4, 0.4), 0.09, 0.09, BRAISE)
    lampe(25, 18, 1.3, "#ff8a3a", 330, 0.5)
    bloc(30.42, 20.42, 0.16, 0.16, 1.3, FONCE)
    bloc(30.1, 20.42, 0.8, 0.14, 0.12, FONCE, z=1.25)
    tube(30.5, 20.62, 0.3, 0.4, LAITON, 0.78, r2=0.12)
    boule(30.5, 20.62, 0.78, 0.08, LAITON)
    tube(30.5, 20.5, 0.42, 0.1, PIERRE)
    bloc(18.05, 21.1, 1.9, 0.8, 0.4, mat("#2f9c86", 0.9, bump=0.2), rond=0.12)
    bloc(18.05, 21.6, 1.9, 0.32, 0.75, mat("#2f9c86", 0.9, bump=0.2), rond=0.12)
    bloc(18.3, 21.15, 0.5, 0.35, 0.18, OR, z=0.42, rond=0.08, tour=0.2)
    for n in range(26):
        boule(18.4 + alea.gauss(0, 0.32), 14.0 + alea.gauss(0, 0.16), 0.03, alea.uniform(0.05, 0.14), mat(alea.choice(["#4a434c", "#6b626d", "#37313a"]), 0.95), 0.5)
    for x in (19.5, 27.4):
        bloc(x, 12.93, 1.5, 0.08, 0.9, LAITON, z=0.5)
        bloc(x + 0.1, 12.96, 1.3, 0.08, 0.76, mat("#24305e"), z=0.57)
        tube(x + 0.75, 13.02, 0.24, 0.5, ORANGE if x < 20 else TEAL, 0.65, r2=0.02, cotes=18)
    pot(32.3, 14.2, 0.3, 1.0)
    pot(17.7, 16.6, 0.26, 0.8)

    # --- Atelier
    bloc(38.05, 15.05, 2.9, 0.85, 0.12, CLAIR, z=0.62)
    for q in (38.15, 40.65):
        bloc(q, 15.15, 0.2, 0.65, 0.62, BOIS)
    for q in range(4):
        tube(38.6 + q * 0.42, 15.5, 0.03, 0.2, FER, 0.74, cotes=8)
        tube(38.6 + q * 0.42, 15.5, 0.07, 0.03, FER, 0.92, cotes=10)
    bloc(40.2, 15.4, 0.5, 0.12, 0.1, FONCE, z=0.76)
    bloc(40.1, 15.3, 0.16, 0.32, 0.18, FER, z=0.74)
    bloc(38.3, 14.93, 2.4, 0.07, 0.7, mat("#6b4a35"), z=0.75)
    for q, c in enumerate(["#d9503a", "#f2b84b", "#2f9c86", "#5a6bd0"]):
        bloc(38.5 + q * 0.55, 15.0, 0.12, 0.06, 0.5, mat(c), z=0.85)
    bloc(47.05, 18.1, 0.9, 1.8, 0.6, BOIS)
    bloc(47.15, 18.3, 0.55, 1.4, 0.62, mat("#d9503a", 0.4), z=0.6, rond=0.12)
    for q in (18.6, 19.4):
        tube(47.35, q, 0.16, 0.05, LAITON, 1.22)
    tube(47.6, 18.45, 0.02, 1.1, FER, 1.2, cotes=8)
    tube(45.5, 21.5, 0.42, 0.2, PIERRE, 0.35, rot=(0, math.pi / 2, 0.3))
    bloc(45.2, 21.3, 0.6, 0.45, 0.35, BOIS)
    for q in range(5):
        bloc(38.3 + q * 0.12, 21.7 + q * 0.03, 1.9, 0.18, 0.12, CLAIR if q % 2 else BOIS, z=0.1 * (q // 2), tour=0.04 * (q - 2))
    pot(47.4, 22.2)

    # --- Chaufferie
    tube(10.5, 27.0, 1.15, 1.15, mat("#b5483a", 0.35, 0.4), r2=1.05)
    tube(10.5, 27.0, 1.2, 0.12, LAITON, 0.2)
    tube(10.5, 27.0, 1.12, 0.12, LAITON, 0.95)
    boule(10.5, 27.0, 1.12, 1.03, mat("#b5483a", 0.35, 0.4), 0.45)
    tube(10.5, 26.6, 0.22, 1.2, FER, 1.4)
    o = tube(10.5, 28.0, 0.34, 0.08, CREME, 0.62, rot=(math.radians(70), 0, 0))
    o = tube(10.5, 28.02, 0.4, 0.05, LAITON, 0.62, rot=(math.radians(70), 0, 0))
    for d in (-0.62, 0.62):
        tube(10.5 + d, 27.92, 0.13, 0.07, LUEUR, 0.62, rot=(math.radians(70), 0, 0))
    lampe(10.5, 29.0, 0.8, "#ff7a3a", 50, 0.3)
    tube(2.5, 30.1, 0.34, 0.12, PIERRE)
    tube(2.5, 30.1, 0.16, 0.9, TEAL)
    bloc(2.45, 29.4, 0.1, 0.8, 0.08, TEAL, z=0.95, rond=0.02)
    tube(2.9, 30.4, 0.22, 0.3, FER, r2=0.27)
    bloc(3.7, 25.93, 1.9, 0.08, 1.0, FONCE, z=0.35)
    for q in range(3):
        bloc(3.95 + q * 0.55, 26.02, 0.3, 0.16, 0.42, LAITON, z=0.65)
        bloc(4.0 + q * 0.55, 26.06, 0.2, 0.16, 0.28, LUEUR, z=0.72, rond=0.02)
    for q in range(12):
        boule(12.9 + alea.gauss(0, 0.3), 31.2 + alea.gauss(0, 0.15), 0.1, alea.uniform(0.1, 0.2), NOIR, 0.8)

    # --- Réserve
    for z in (0.1, 0.6, 1.1):
        bloc(20.05, 26.05, 3.9, 0.6, 0.08, CLAIR, z=z)
    for q in (20.0, 21.9, 23.85):
        bloc(q, 26.05, 0.12, 0.62, 1.35, BOIS)
    for z in (0.18, 0.68, 1.18):
        for q in range(9):
            if q == 4:
                continue
            c = alea.choice(["#d9503a", "#f2b84b", "#57a868", "#8a4fd0", "#e08a3a", "#e88ab0"])
            tube(20.38 + q * 0.41, 26.4, 0.14, 0.27, mat(c, 0.2), z)
            tube(20.38 + q * 0.41, 26.4, 0.12, 0.06, CREME, z + 0.27)
    bloc(28.1, 26.1, 1.8, 0.8, 0.5, mat("#8a4f2c", 0.5))
    bloc(28.06, 26.08, 1.88, 0.84, 0.28, mat("#a5623a", 0.5), z=0.5, rond=0.12)
    for q in (28.35, 29.45):
        bloc(q, 26.06, 0.14, 0.88, 0.8, LAITON, rond=0.03)
    bloc(28.86, 26.88, 0.28, 0.1, 0.3, LAITON, z=0.38)
    for x, y in ((19.5, 31.45), (20.5, 31.45), (30.5, 31.45), (25.5, 29.45)):
        tube(x, y, 0.4, 0.75, mat("#a5623a", 0.6))
        for z in (0.1, 0.55):
            tube(x, y, 0.42, 0.07, FER, z)
        tube(x, y, 0.35, 0.02, CLAIR, 0.75)
    for q in range(3):
        o = boule(23.6 + q * 0.55, 31.4, 0.22, 0.26, mat("#e6cfa0", 0.95), 1.1)

    # --- Bûcher
    for z in range(3):
        for q in range(12 - z):
            buche(36.4 + q * 0.4 + z * 0.2, 26.45, 0.19 + z * 0.33, 0.85, 0.19, BOIS, CLAIR, math.pi / 2)
    tube(39.5, 29.5, 0.42, 0.42, BOIS)
    tube(39.5, 29.5, 0.36, 0.02, CLAIR, 0.42)
    bloc(39.42, 29.45, 0.08, 0.1, 0.75, CLAIR, z=0.5, tour=0.3)
    bloc(39.25, 29.42, 0.36, 0.1, 0.24, FER, z=0.44)
    for q in range(4):
        buche(37.4 + 0.5 * q, 31.2 + 0.12 * (q % 2), 0.14, 0.8, 0.14, BOIS, CLAIR, 0.5 * q)
    blanc = mat("#f2f7ff", 0.9, bump=0.2)
    for x, y, r in ((46.6, 29.7, 0.75), (47.3, 30.6, 0.65), (45.9, 29.4, 0.5), (47.2, 31.5, 0.6), (36.4, 31.6, 0.6), (37.0, 30.9, 0.35)):
        boule(x, y, 0, r, blanc, 0.45)
    bloc(45.4, 31.2, 0.5, 0.3, 0.05, FER, z=0.05)
    bloc(44.4, 31.3, 1.1, 0.06, 0.06, CLAIR, z=0.08)

    brut = Path("/tmp/refuge-brut.png")
    s.render.filepath = str(brut)
    bpy.ops.render.render(write_still=True)
    image = Image.open(brut).convert("RGB")
    if essai:
        image.save("/tmp/refuge-essai.png")
        return
    image.save(SORTIE / "refuge.webp", quality=84, method=6)
    # La vignette : le grand feu et ce qui l'entoure.
    x0, y0, x1, y1 = [v * FIN for v in (17, 12.0, 33, 21.75)]
    image.crop((int(x0), int(y0), int(x1), int(y1))).resize((640, 390), Image.LANCZOS).save(SORTIE / "refuge-mini.webp", quality=82, method=6)


if __name__ == "__main__":
    (SORTIE / "refuge.json").write_text(json.dumps(plan(), ensure_ascii=False, separators=(",", ":")) + "\n")
    if "--plan" not in sys.argv:
        rendre("--essai" in sys.argv)

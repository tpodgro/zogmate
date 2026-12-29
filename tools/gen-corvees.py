#!/usr/bin/env python3
"""Modélise les objets des corvées de « Qui a soufflé ? » et les rend d'avance.

    python3 tools/gen-corvees.py [--essai] [nom…]      (demande bpy et Pillow)

Écrit `assets/jeux/corvees.webp`, une planche de tous les objets, `corvees.json`, la place
de chacun dessus, et un fond par matière (`corvee-bois.webp`…). L'application (`chores.rs`)
et la page web (`chores.js`) lisent les mêmes. Les objets se regardent de face : x vers la
droite, y vers le haut, z vers soi. Une unité mesure dix points du plateau.
"""
import json
import math
import random
import sys
from pathlib import Path

import bpy
from mathutils import Vector
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
SORTIE = ROOT / "assets/jeux"
ESSAI = "--essai" in sys.argv
FIN = 2.5  # pixels par point du plateau
alea = random.Random(11)

bpy.ops.wm.read_factory_settings(use_empty=True)
s = bpy.context.scene
s.render.engine = "CYCLES"
s.cycles.device = "CPU"
s.cycles.samples = 10 if ESSAI else 48
s.cycles.use_denoising = True
s.cycles.max_bounces = 4
s.view_settings.view_transform = "Standard"
s.render.film_transparent = True
s.render.image_settings.file_format = "PNG"
s.render.image_settings.color_mode = "RGBA"
cam = bpy.data.cameras.new("vue")
cam.type, cam.clip_end = "ORTHO", 400
eye = bpy.data.objects.new("vue", cam)
eye.location = (0, 0, 100)
s.collection.objects.link(eye)
s.camera = eye
world = bpy.data.worlds.new("ciel")
s.world = world
world.use_nodes = True
fond = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
fond.inputs[0].default_value = (0.75, 0.72, 0.9, 1)
fond.inputs[1].default_value = 0.6


def soleil(rot, force, couleur, angle):
    l = bpy.data.lights.new("l", "SUN")
    l.energy, l.color, l.angle = force, couleur, angle
    o = bpy.data.objects.new("l", l)
    o.rotation_euler = rot
    s.collection.objects.link(o)


soleil((math.radians(-38), math.radians(-34), 0), 3.0, (1, 0.93, 0.82), 0.25)
soleil((math.radians(50), math.radians(40), 0), 0.7, (0.6, 0.72, 1), 0.8)
FIXES = set(bpy.data.objects)

cache = {}


def lin(c, k=1.0):
    c = c.lstrip("#")
    f = lambda v: v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    return tuple(f(int(c[i:i + 2], 16) / 255) * k for i in (0, 2, 4)) + (1,)


def mat(color, rough=0.5, metal=0.0, glow=0.0, bump=0.0, grain=0.5, alpha=1.0):
    key = (color, rough, metal, glow, bump, grain, alpha)
    if key in cache:
        return cache[key]
    m = bpy.data.materials.new("m")
    m.use_nodes = True
    nt = m.node_tree
    b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    b.inputs["Base Color"].default_value = lin(color)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    b.inputs["Alpha"].default_value = alpha
    if glow:
        b.inputs["Emission Color"].default_value = lin(color)
        b.inputs["Emission Strength"].default_value = glow
    if bump:
        geo, noise, bu = nt.nodes.new("ShaderNodeNewGeometry"), nt.nodes.new("ShaderNodeTexNoise"), nt.nodes.new("ShaderNodeBump")
        noise.inputs["Scale"].default_value = grain
        bu.inputs["Strength"].default_value = bump
        nt.links.new(geo.outputs["Position"], noise.inputs["Vector"])
        nt.links.new(noise.outputs[0], bu.inputs["Height"])
        nt.links.new(bu.outputs[0], b.inputs["Normal"])
    cache[key] = m
    return m


def bois(a, c, long=26.0, haut=6.4, veine=True):
    """Des planches couchées, avec leur fil."""
    m = bpy.data.materials.new("bois")
    m.use_nodes = True
    nt = m.node_tree
    n, link = nt.nodes, nt.links
    b = next(x for x in n if x.type == "BSDF_PRINCIPLED")
    b.inputs["Roughness"].default_value = 0.6
    geo, t = n.new("ShaderNodeNewGeometry"), n.new("ShaderNodeTexBrick")
    t.inputs["Color1"].default_value, t.inputs["Color2"].default_value = lin(a), lin(c)
    t.inputs["Mortar"].default_value = lin(c, 0.3)
    t.inputs["Scale"].default_value = 1
    t.inputs["Mortar Size"].default_value = 0.12
    t.inputs["Brick Width"].default_value, t.inputs["Row Height"].default_value = long, haut
    link.new(geo.outputs["Position"], t.inputs["Vector"])
    etire, noise = n.new("ShaderNodeMapping"), n.new("ShaderNodeTexNoise")
    etire.inputs["Scale"].default_value = (0.05, 1.1, 1)
    noise.inputs["Scale"].default_value = 1.4
    link.new(geo.outputs["Position"], etire.inputs[0])
    link.new(etire.outputs[0], noise.inputs["Vector"])
    ramp, mix = n.new("ShaderNodeValToRGB"), n.new("ShaderNodeMixRGB")
    ramp.color_ramp.elements[0].position, ramp.color_ramp.elements[0].color = 0.35, (0.55, 0.5, 0.5, 1)
    ramp.color_ramp.elements[1].position, ramp.color_ramp.elements[1].color = 0.62, (1, 1, 1, 1)
    link.new(noise.outputs[0], ramp.inputs[0])
    mix.blend_type = "MULTIPLY"
    mix.inputs[0].default_value = 0.8 if veine else 0
    link.new(t.outputs["Color"], mix.inputs[1])
    link.new(ramp.outputs[0], mix.inputs[2])
    link.new(mix.outputs[0], b.inputs["Base Color"])
    bump = n.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.25
    link.new(noise.outputs[0], bump.inputs["Height"])
    link.new(bump.outputs[0], b.inputs["Normal"])
    return m


# --- Formes ------------------------------------------------------------------------------------
def fini(o, m, rond=0.0, lisse=False):
    o.data.materials.clear()
    o.data.materials.append(m)
    if rond:
        b = o.modifiers.new("b", "BEVEL")
        b.width, b.segments, b.limit_method, b.angle_limit = rond, 4, "ANGLE", 0.6
    if lisse or rond:
        for p in o.data.polygons:
            p.use_smooth = True
        if rond:
            n = o.modifiers.new("n", "WEIGHTED_NORMAL")
            n.keep_sharp = False
    return o


def bloc(x, y, w, h, d, m, z=0.0, rond=0.3, tour=0.0):
    """Un pavé centré là, posé sur la hauteur `z`."""
    bpy.ops.mesh.primitive_cube_add(size=1, location=(x, y, z + d / 2), rotation=(0, 0, tour))
    o = bpy.context.object
    o.scale = (w, h, d)
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return fini(o, m, min(rond, w * 0.49, h * 0.49, d * 0.49))


def disque(x, y, r, d, m, z=0.0, r2=None, rond=0.15, cotes=64, tour=0.0):
    bpy.ops.mesh.primitive_cone_add(vertices=cotes, radius1=r, radius2=r if r2 is None else r2, depth=d, location=(x, y, z + d / 2), rotation=(0, 0, tour))
    return fini(bpy.context.object, m, min(rond, d * 0.49))


def tige(x, y, long, r, m, tour=0.0, z=None, r2=None, rond=0.1, cotes=32):
    """Un cylindre couché, dans le sens de la hauteur quand `tour` est nul."""
    bpy.ops.mesh.primitive_cone_add(vertices=cotes, radius1=r, radius2=r if r2 is None else r2, depth=long, location=(x, y, r if z is None else z), rotation=(-math.pi / 2, 0, 0))
    o = bpy.context.object
    o.rotation_mode = "XYZ"
    bpy.ops.object.transform_apply(location=False, rotation=True, scale=False)
    o.rotation_euler = (0, 0, tour)
    return fini(o, m, rond, True)


def boule(x, y, r, m, z=0.0, plat=(1, 1, 1), tour=0.0):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=40, ring_count=20, radius=r, location=(x, y, z), rotation=(0, 0, tour))
    o = bpy.context.object
    o.scale = plat
    return fini(o, m, lisse=True)


def anneau(x, y, r, epais, m, z=0.0, plat=1.0):
    bpy.ops.mesh.primitive_torus_add(major_radius=r, minor_radius=epais, major_segments=72, minor_segments=16, location=(x, y, z))
    o = bpy.context.object
    o.scale = (1, 1, plat)
    return fini(o, m, lisse=True)


def tube(points, r, m, ferme=False):
    """Un boudin le long de ces points."""
    c = bpy.data.curves.new("c", "CURVE")
    c.dimensions, c.bevel_depth, c.bevel_resolution, c.resolution_u = "3D", r, 6, 16
    sp = c.splines.new("BEZIER")
    sp.bezier_points.add(len(points) - 1)
    for p, q in zip(sp.bezier_points, points):
        p.co = q if len(q) == 3 else (*q, r)
        p.handle_left_type = p.handle_right_type = "AUTO"
    sp.use_cyclic_u = ferme
    c.use_fill_caps = True
    o = bpy.data.objects.new("t", c)
    s.collection.objects.link(o)
    c.materials.append(m)
    return o


def forme(points, d, m, z=0.0, rond=0.3):
    """Un contour plein, d'épaisseur `d`."""
    me = bpy.data.meshes.new("f")
    n = len(points)
    me.from_pydata([(x, y, z) for x, y in points] + [(x, y, z + d) for x, y in points], [],
                   [tuple(range(n))[::-1], tuple(range(n, 2 * n))] + [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)])
    me.update()
    o = bpy.data.objects.new("f", me)
    s.collection.objects.link(o)
    return fini(o, m, rond)


def rond_de(r, n=48, x=0.0, y=0.0, a=0.0, b=math.tau):
    return [(x + r * math.cos(a + (b - a) * i / (n - 1)), y + r * math.sin(a + (b - a) * i / (n - 1))) for i in range(n)]


LAITON, FER, ACIER = mat("#e8ad42", 0.25, 0.9), mat("#7a8296", 0.35, 0.8), mat("#c9d2de", 0.22, 0.9)
NOIR, CREME, BLANC = mat("#241b2b", 0.6), mat("#f8ead0", 0.6), mat("#e6ebf4", 0.3)
ROUGE, ORANGE, OR = mat("#e0483a", 0.35), mat("#ff7a2b", 0.4), mat("#f2b84b", 0.4)
VERT, BLEU, TEAL = mat("#57b068", 0.4), mat("#5a8fe0", 0.35), mat("#2f9c86", 0.4)
BRUN, FONCE, CLAIR = mat("#9a5a32", 0.55, bump=0.15, grain=0.8), mat("#5a3422", 0.6, bump=0.15, grain=0.8), mat("#dda468", 0.55, bump=0.12, grain=0.8)
CUIVRE = mat("#d9794a", 0.28, 0.85)

# --- Les objets ----------------------------------------------------------------------------------
OBJETS = {}


def objet(w, h, ombre=True, noms=None):
    """Une image de cette taille, en points. `noms` : une par argument."""
    def pose(f):
        for n in noms or [None]:
            nom = f.__name__ if n is None else f"{f.__name__}{n}"
            OBJETS[nom] = (w, h, ombre, (lambda f=f, n=n: f() if n is None else f(n)))
        return f
    return pose


@objet(460, 84)
def planche():
    m = bois("#c98a52", "#c98a52", 90, 30)
    bloc(0, 0, 44, 6.6, 2, m, rond=0.5)
    for x in (-20.6, 20.6):
        disque(x, 1.6, 0.35, 0.2, FER, 1.95)
        disque(x, -1.6, 0.35, 0.2, FER, 1.95)


@objet(40, 100, False)
def clou():
    tige(0, -0.8, 7.4, 0.42, ACIER, r2=0.34)
    bloc(0, 3.4, 2.9, 0.8, 1.6, ACIER, rond=0.3)


@objet(150, 150)
def marteau():
    t = 0.75
    d = Vector((math.sin(t), -math.cos(t)))
    tige(1.2, -1.2, 10.5, 0.62, ORANGE, tour=t, z=1.0)
    tige(1.2 + d.x * 3.6, -1.2 + d.y * 3.6, 3.6, 0.82, NOIR, tour=t, z=1.0)
    c = Vector((1.2, -1.2)) - d * 5
    bloc(c.x, c.y, 6.2, 2.5, 2.4, ACIER, tour=t, rond=0.5)
    n = Vector((math.cos(t), math.sin(t)))
    e = c - n * 3.2
    bloc(e.x, e.y, 1.1, 3.1, 2.9, FER, z=-0.2, tour=t, rond=0.35)


@objet(84, 114, noms=[1, 2, 3, 4, 5])
def cloche(n):
    c = mat(["#ff5a35", "#f4bb45", "#35ad93", "#6cb8ff", "#f08fc0"][n - 1], 0.22, 0.25)
    pts = [(0.0, 4.2), (1.5, 3.9), (2.4, 2.8), (2.7, 0.6), (3.1, -1.4), (3.9, -2.8), (3.6, -3.1), (0, -3.1)]
    tour = bpy.data.meshes.new("c")
    k = 48
    v = [(x * math.cos(a), y, x * math.sin(a)) for x, y in pts for a in (i / k * math.tau for i in range(k))]
    f = [(j * k + i, j * k + (i + 1) % k, (j + 1) * k + (i + 1) % k, (j + 1) * k + i) for j in range(len(pts) - 1) for i in range(k)]
    tour.from_pydata(v, [], f)
    o = bpy.data.objects.new("c", tour)
    s.collection.objects.link(o)
    bpy.context.view_layer.objects.active = o
    o.select_set(True)
    fini(o, c, lisse=True)
    sub = o.modifiers.new("s", "SUBSURF")
    sub.levels = sub.render_levels = 2
    boule(0, -3.6, 1.0, LAITON)
    anneau(0, 4.5, 0.75, 0.24, LAITON)


@objet(250, 250)
def assiette():
    disque(0, 0, 11.6, 1, BLANC, r2=11.9, rond=0.4)
    anneau(0, 0, 11.3, 0.5, BLANC, 1.0)
    anneau(0, 0, 9.9, 0.28, BLEU, 0.98, 0.25)
    disque(0, 0, 7.6, 0.2, mat("#f3f6fb", 0.25), 0.95, rond=0.1)
    anneau(0, 0, 7.6, 0.22, mat("#dfe6f0", 0.3), 1.05, 0.6)
    for a in range(8):
        t = a / 8 * math.tau
        boule(math.cos(t) * 8.75, math.sin(t) * 8.75, 0.42, ORANGE if a % 2 else BLEU, 1.0, (1, 1, 0.3))


@objet(250, 250)
def lentille():
    anneau(0, 0, 11, 1.1, LAITON, 0.8)
    disque(0, 0, 10.6, 0.6, mat("#bfeaf5", 0.08, 0.1), 0.1)
    for r in (9, 7.2, 5.4, 3.6):
        anneau(0, 0, r, 0.34, mat("#e6fbff", 0.08, 0.1), 0.75, 0.7)
    boule(0, 0, 2.4, mat("#fff3c0", 0.1, glow=0.7), 0.4, (1, 1, 0.5))
    for a in range(8):
        t = a / 8 * math.tau
        boule(math.cos(t) * 11, math.sin(t) * 11, 0.45, FER, 1.8)


@objet(300, 250)
def vitre():
    bloc(0, 0, 28.6, 23.6, 1.2, BRUN, rond=0.5)
    for x in (-6.6, 6.6):
        for y in (-5.4, 5.4):
            bloc(x, y, 11.6, 9.4, 0.4, mat("#8fcdf4", 0.06, 0.1, glow=0.12), 1.0, rond=0.05)
            bloc(x - 2.6, y + 1.2, 0.9, 5, 0.1, mat("#e8f8ff", 0.2, glow=0.5), 1.4, rond=0.05, tour=-0.6)
            bloc(x - 0.9, y + 1.2, 0.4, 5, 0.1, mat("#e8f8ff", 0.2, glow=0.5), 1.4, rond=0.05, tour=-0.6)


@objet(330, 250)
def cour():
    bloc(0, 0, 32, 24, 0.5, mat("#59616e", 0.9), rond=1.0)
    for j in range(5):
        for i in range(6):
            w = 5.0
            x = -13 + i * 5.2 + (1.3 if j % 2 else -1.3) * 0.5
            g = alea.choice(["#a7a1ab", "#98929e", "#b3abb0", "#8d8893"])
            bloc(x, -9.2 + j * 4.6, w - 0.4, 4.1, 0.9, mat(g, 0.85, bump=0.3, grain=0.7), 0.3, rond=0.6)


@objet(110, 84)
def eponge():
    bloc(0, 0.4, 9, 6, 2.4, mat("#f7c948", 0.95, bump=0.7, grain=1.8), rond=0.8)
    bloc(0, -2.2, 9.1, 1.6, 2.6, mat("#3fa66b", 0.95, bump=0.5, grain=2.4), rond=0.5)
    for _ in range(12):
        disque(alea.uniform(-3.8, 3.8), alea.uniform(-0.6, 2.8), alea.uniform(0.15, 0.4), 0.05, mat("#c9952a", 0.95), 2.4, rond=0)


@objet(110, 120)
def pelle():
    tige(0, 2.4, 6.4, 0.42, CLAIR, z=0.9)
    bloc(0, 5.2, 3.2, 0.9, 1.0, ROUGE, z=0.4)
    forme([(-3.4, -0.6), (3.4, -0.6), (3.6, -4.2), (2.4, -5.4), (-2.4, -5.4), (-3.6, -4.2)], 0.7, FER, 0.4, rond=0.3)
    bloc(0, -1.0, 1.1, 2.0, 1.2, FER, 0.4)


@objet(126, 126)
def manometre():
    disque(0, 0, 5.9, 1.4, LAITON, rond=0.5)
    disque(0, 0, 5.0, 0.3, CREME, 1.3, rond=0.05)
    for i in range(11):
        a = math.radians(225 - 27 * i)
        bloc(math.cos(a) * 4.3, math.sin(a) * 4.3, 0.9, 0.2 if i % 5 else 0.34, 0.1, NOIR, 1.58, rond=0, tour=a)
    anneau(0, 0, 5.2, 0.35, LAITON, 1.6)


@objet(96, 96)
def soupape():
    for a in range(6):
        t = a / 6 * math.tau
        boule(math.cos(t) * 3.4, math.sin(t) * 3.4, 1.15, ROUGE, 1.0, (1, 1, 0.7))
    anneau(0, 0, 3.2, 0.7, ROUGE, 1.1)
    for a in range(3):
        bloc(0, 0, 6.2, 0.8, 0.7, ROUGE, 0.7, tour=a / 3 * math.pi)
    disque(0, 0, 1.3, 1.0, LAITON, 0.9, rond=0.3)


@objet(130, 110)
def pichet():
    pts = [(-3.0, 3.6), (3.1, 3.6), (3.6, 0.4), (4.0, -2.6), (3.2, -4.0), (-3.2, -4.0), (-4.0, -2.6), (-3.5, 0.4)]
    forme(pts, 4.5, TEAL, rond=1.4)
    tube([(3.2, 2.6, 2.2), (5.6, 1.8, 2.2), (5.4, -1.2, 2.2), (3.6, -2.2, 2.2)], 0.5, TEAL)
    forme([(-5.0, 4.4), (-2.2, 4.0), (-2.6, 2.0)], 2.4, TEAL, 1.0, rond=0.5)
    bloc(0, 3.5, 6.4, 0.8, 4.8, CREME, rond=0.35)
    bloc(0, -1.2, 7.6, 0.7, 4.7, OR, rond=0.3)


@objet(150, 104)
def caisse():
    bloc(0, 0, 14, 9, 0.6, FONCE, rond=0.2)
    m = bois("#cd8f55", "#c08048", 60, 3)
    for y in (-3.1, 0, 3.1):
        bloc(0, y, 14, 2.7, 1.4, m, 0.4, rond=0.25)
    for x in (-6.2, 6.2):
        bloc(x, 0, 1.7, 9.3, 1.0, BRUN, 1.6, rond=0.25)
        for y in (-3.1, 0, 3.1):
            disque(x, y, 0.28, 0.2, ACIER, 2.55, rond=0.05)


@objet(62, 62)
def pomme():
    boule(-0.8, -0.3, 2.0, ROUGE, 1.6, (1, 1.05, 0.9))
    boule(0.8, -0.3, 2.0, ROUGE, 1.6, (1, 1.05, 0.9))
    tige(0.15, 2.2, 1.4, 0.18, FONCE, tour=-0.25, z=2)
    boule(1.2, 2.3, 0.9, VERT, 2, (1, 0.45, 0.3), 0.4)


@objet(62, 62)
def carotte():
    tige(-0.3, -0.5, 4.8, 1.2, ORANGE, tour=math.pi - 0.65, r2=0.15, rond=0.12)
    for a in (-0.35, 0.0, 0.35):
        boule(1.75 + math.sin(0.7 + a) * 0.8, 1.85 + math.cos(0.7 + a) * 0.8, 0.95, VERT, 1.2, (0.32, 1, 0.4), -0.7 - a)


@objet(62, 62)
def pain():
    m = mat("#d98f45", 0.6, bump=0.2, grain=1.5)
    boule(0, 0, 2.5, m, 1.1, (1, 0.66, 0.62), 0.35)
    for q in (-1.1, 0.1, 1.3):
        boule(q, q * 0.36 + 0.1, 0.85, mat("#f6d79a", 0.8), 2.2, (0.28, 1, 0.5), -0.25)


@objet(62, 62)
def cle():
    t = -0.75
    tige(0, 0, 3.6, 0.45, ACIER, tour=t, z=0.8)
    for c in (1, -1):
        x, y = -math.sin(t) * 1.95 * c, math.cos(t) * 1.95 * c
        anneau(x, y, 0.75, 0.42, ACIER, 0.8)
    bloc(1.98, 2.08, 0.9, 1.1, 1.6, NOIR, 0, rond=0.05, tour=t).hide_render = True


@objet(62, 62)
def scie():
    forme([(-2.7, 0.5), (0.9, 1.7), (0.9, -0.9), (-2.7, -0.3)], 0.3, ACIER, 0.6, rond=0.05)
    for q in range(8):
        x = -2.6 + q * 0.44
        forme([(x, -0.3 - (x + 2.7) / 3.6 * 0.6), (x + 0.44, -0.3 - (x + 3.14) / 3.6 * 0.6), (x + 0.22, -0.95 - (x + 2.7) / 3.6 * 0.6)], 0.3, ACIER, 0.6, rond=0)
    bloc(1.8, 0.3, 1.7, 3.0, 1.2, ORANGE, 0.2, rond=0.5)
    bloc(1.85, 0.3, 0.6, 1.5, 1.3, NOIR, 0.2, rond=0.25)


@objet(62, 62)
def ampoule():
    boule(0, 0.7, 1.85, mat("#ffe08a", 0.12, glow=0.7), 1.6)
    tige(0, -1.4, 1.3, 0.95, mat("#ffe08a", 0.15, glow=0.4), z=1.6)
    for q in range(3):
        tige(0, -1.9 - q * 0.36, 0.3, 0.9 - q * 0.08, FER, z=1.6)


@objet(62, 62)
def bonnet():
    boule(0, 0.1, 2.2, ROUGE, 1.0, (1, 1, 0.7))
    bloc(0, -1.4, 5.0, 1.5, 2.6, CREME, rond=0.65)
    boule(0, 2.3, 0.8, CREME, 1.4)


@objet(62, 62)
def chaussette():
    tube([(0.9, 2.4), (0.8, 0.2), (0.4, -1.3), (-1.4, -1.7)], 1.0, BLEU)
    bloc(0.92, 2.2, 2.5, 0.9, 2.3, CREME, rond=0.4)
    boule(-1.6, -1.72, 1.06, CREME, 1.0)
    bloc(0.8, 0.8, 2.1, 0.4, 2.15, CREME, rond=0.15)


@objet(62, 62)
def gant():
    bloc(0.2, -0.1, 3.0, 3.0, 1.5, TEAL, rond=0.7)
    for q, h in enumerate((1.5, 1.9, 1.75)):
        tige(-0.75 + q * 0.95, 1.3 + h / 4, h + 0.8, 0.52, TEAL, z=0.8, rond=0.4)
    tige(-1.7, 0.1, 2.0, 0.52, TEAL, tour=0.7, z=0.8, rond=0.4)
    bloc(0.2, -1.9, 3.1, 1.0, 1.8, OR, rond=0.4)


@objet(400, 176)
def ecran():
    bloc(0, 0, 39, 16.8, 1.4, mat("#4a5264", 0.45, 0.4), rond=1.0)
    bloc(0, 0, 36, 13.8, 0.4, mat("#0d2a26", 0.25), 1.2, rond=0.15)
    for x in (-18.4, 18.4):
        for y in (-7.3, 7.3):
            disque(x, y, 0.45, 0.3, LAITON, 1.35)


@objet(92, 92)
def bouton():
    disque(0, 0, 4.2, 0.5, NOIR, rond=0.2)
    disque(0, 0, 3.5, 2.0, LAITON, 0.4, r2=3.2, rond=0.4)
    for a in range(20):
        t = a / 20 * math.tau
        bloc(math.cos(t) * 3.4, math.sin(t) * 3.4, 0.5, 0.45, 1.5, LAITON, 0.45, rond=0.12, tour=t)
    bloc(0, 2.1, 0.55, 1.8, 0.4, ROUGE, 2.3, rond=0.15)


@objet(76, 54)
def borne():
    bloc(0, 0, 6.6, 4.4, 1.4, mat("#38414f", 0.45, 0.3), rond=0.6)
    disque(0, 0, 1.5, 0.8, LAITON, 1.3, rond=0.25)
    disque(0, 0, 0.75, 0.3, NOIR, 2.05, rond=0.05)


@objet(66, 66, False)
def tuyau_droit():
    tige(0, 0, 6.6, 1.35, CUIVRE, tour=math.pi / 2, rond=0)
    for x in (-2.6, 2.6):
        tige(x, 0, 1.3, 1.75, LAITON, tour=math.pi / 2, z=1.35, rond=0.25)


@objet(66, 66, False)
def tuyau_coude():
    tube([(3.3 - 3.3 * math.sin(a), 3.3 - 3.3 * math.cos(a), 1.35) for a in (i / 10 * math.pi / 2 for i in range(11))], 1.35, CUIVRE)
    tige(2.6, 0, 1.3, 1.75, LAITON, tour=math.pi / 2, z=1.35, rond=0.25)
    tige(0, 2.6, 1.3, 1.75, LAITON, z=1.35, rond=0.25)


@objet(56, 56, False)
def luciole():
    boule(0, -0.7, 1.35, mat("#fff08a", 0.2, glow=2.2), 1, (0.9, 1.25, 0.9))
    boule(0, 1.2, 0.95, NOIR, 1)
    for c in (-1, 1):
        boule(c * 1.7, 0.7, 1.5, mat("#e8f4ff", 0.1, alpha=0.75), 1.6, (0.95, 0.5, 0.12), c * 0.5)
        boule(c * 0.36, 1.45, 0.22, mat("#ffffff", 0.2, glow=1), 1.9)


@objet(60, 60, False)
def guepe():
    boule(0, -0.5, 1.5, mat("#ff4b3a", 0.3, glow=0.15), 1, (0.95, 1.4, 0.95))
    for q in (-1.4, -0.4, 0.6):
        boule(0, q, 1.46 * math.sqrt(max(0.1, 1 - ((q + 0.5) / 2.15) ** 2)), NOIR, 1.05, (1, 0.17, 1))
    boule(0, 1.75, 0.95, NOIR, 1)
    for c in (-1, 1):
        boule(c * 1.8, 0.8, 1.4, mat("#ffe0e0", 0.1, alpha=0.75), 1.7, (1, 0.45, 0.12), c * 0.45)
        boule(c * 0.4, 1.9, 0.24, mat("#ffd04a", 0.2, glow=1), 1.85)


@objet(240, 240)
def cadran():
    disque(0, 0, 11.4, 1.4, FER, rond=0.5)
    disque(0, 0, 10.6, 0.8, mat("#2a2f3c", 0.4, 0.4), 1.2, rond=0.2)
    for i in range(60):
        a = i / 60 * math.tau
        big = i % 5 == 0
        bloc(math.sin(a) * (9.4 if big else 9.8), math.cos(a) * (9.4 if big else 9.8), 0.26 if big else 0.14, 1.6 if big else 0.8, 0.12, CREME, 1.95, rond=0, tour=-a)
    disque(0, 0, 5.2, 2.4, ACIER, 1.6, r2=4.6, rond=0.5)
    for i in range(24):
        a = i / 24 * math.tau
        bloc(math.cos(a) * 5.0, math.sin(a) * 5.0, 0.7, 0.6, 1.9, ACIER, 1.7, rond=0.15, tour=a)
    bloc(0, 2.6, 0.8, 2.6, 0.5, ROUGE, 3.9, rond=0.2)


@objet(130, 60)
def plateau():
    forme([(5.6 * math.cos(a), 0.8 + 3.0 * math.sin(a)) for a in (math.pi + math.pi * i / 24 for i in range(25))], 4, LAITON, rond=0.9)
    bloc(0, 1.1, 12, 0.9, 4.6, LAITON, rond=0.4)


@objet(90, 160)
def pied():
    bloc(0, -6.6, 8, 1.6, 4, LAITON, rond=0.6)
    bloc(0, -5.2, 5, 1.6, 3, LAITON, rond=0.6)
    tige(0, 0.8, 12, 0.7, LAITON, z=1.6)
    boule(0, 7.0, 1.2, LAITON, 1.6)


@objet(64, 70)
def poids():
    forme([(-2.5, -2.7), (2.5, -2.7), (2.0, 1.4), (-2.0, 1.4)], 2.4, mat("#59627a", 0.35, 0.6), rond=0.5)
    bloc(0, 1.7, 1.9, 0.9, 1.6, mat("#59627a", 0.35, 0.6), 0.4, rond=0.3)
    anneau(0, 2.5, 0.75, 0.26, LAITON, 1.2)


@objet(92, 92)
def sac():
    m = mat("#d6b27a", 0.95, bump=0.5, grain=1.0)
    boule(0, -1.0, 3.6, m, 1.4, (1, 0.9, 0.7))
    boule(0, 2.6, 1.5, m, 1.4, (1.2, 0.8, 0.7))
    tige(0, 1.9, 0.6, 1.35, ROUGE, z=1.4, rond=0.2)


@objet(260, 260)
def horloge():
    disque(0, 0, 12.2, 2, bois("#8a4a2a", "#8a4a2a", 90, 60), rond=0.8)
    anneau(0, 0, 10.9, 0.6, LAITON, 2.0)
    disque(0, 0, 10.6, 0.4, CREME, 1.8, rond=0.05)
    for i in range(60):
        a = i / 60 * math.tau
        big = i % 5 == 0
        r = 9.3 if big else 9.8
        bloc(math.sin(a) * r, math.cos(a) * r, 0.55 if i % 15 == 0 else 0.4 if big else 0.14, 1.6 if big else 0.6, 0.12, NOIR, 2.16, rond=0, tour=-a)


@objet(440, 240)
def tissu():
    m = mat("#3f6fae", 0.95, bump=0.35, grain=2.6)
    bloc(0, 0, 42.5, 22.4, 1.2, m, rond=0.6)
    for x in (-20.2, 20.2):
        for q in range(12):
            bloc(x, -10 + q * 1.82, 1.1, 0.24, 0.1, CREME, 1.2, rond=0.05)
    for c, x, y in ((ROUGE, -15, 7), (OR, 15.5, -7), (ROUGE, 15, 7.4), (OR, -15.5, -7.4)):
        for a in range(5):
            t = a / 5 * math.tau
            boule(x + math.cos(t) * 0.8, y + math.sin(t) * 0.8, 0.62, c, 1.25, (1, 1, 0.3))
        boule(x, y, 0.45, CREME, 1.45, (1, 1, 0.4))


@objet(96, 96)
def aiguille():
    tige(0.2, 0.2, 8.4, 0.34, ACIER, tour=-math.pi / 4 + math.pi, z=1.2, r2=0.04, rond=0)
    anneau(3.35, 3.35, 0.5, 0.2, ACIER, 1.2)


@objet(230, 230)
def manivelle():
    disque(0, 0, 3.4, 1.4, FER, rond=0.4)
    disque(0, 0, 2.0, 2.4, LAITON, rond=0.4)
    bloc(0, 4.2, 2.0, 9.4, 1.2, ACIER, 1.6, rond=0.5)
    disque(0, 8.4, 2.5, 1.8, FONCE, 2.4, rond=0.6)
    boule(0, 8.4, 2.3, ORANGE, 4.4, (1, 1, 0.7))


@objet(72, 72)
def touche():
    bloc(0, 0, 6.4, 6.4, 1.0, NOIR, rond=0.9)
    bloc(0, 0.25, 5.8, 5.6, 1.6, CREME, 0.5, rond=0.9)


@objet(330, 330)
def viseur():
    anneau(0, 0, 14.4, 1.5, LAITON, 1.5)
    anneau(0, 0, 12.8, 0.9, NOIR, 1.6)
    for a in range(12):
        t = a / 12 * math.tau
        boule(math.cos(t) * 14.4, math.sin(t) * 14.4, 0.42, FER, 2.9)


@objet(96, 76, False)
def bateau():
    forme([(-4, -0.6), (4, -0.6), (3, -2.8), (-3, -2.8)], 2.2, ROUGE, rond=0.4)
    bloc(0, -0.7, 8, 0.6, 2.4, CREME, rond=0.2)
    bloc(-0.4, 0.7, 3.4, 2.0, 1.8, CREME, rond=0.3)
    for x in (-1.2, 0.4):
        disque(x, 0.8, 0.42, 0.2, mat("#ffd58a", 0.3, glow=2), 1.75, rond=0.05)
    tige(1.0, 2.4, 1.8, 0.55, ORANGE, z=1)
    boule(-3.4, 0.2, 0.3, mat("#fff0b0", 0.3, glow=4), 1.4)


@objet(116, 72, False)
def train():
    tige(-1.2, 0.2, 6.6, 1.6, TEAL, tour=math.pi / 2, z=1.6)
    bloc(3.0, 0.9, 3.0, 4.2, 3, TEAL, rond=0.3)
    bloc(3.0, 3.1, 3.8, 0.6, 3.4, ROUGE, rond=0.25)
    bloc(3.0, 1.4, 1.5, 1.4, 0.2, mat("#ffd58a", 0.3, glow=2), 2.95, rond=0.05)
    tige(-3.0, 2.2, 1.6, 0.55, NOIR, z=1.6, r2=0.8)
    bloc(0, -1.6, 9.4, 0.8, 2.6, ROUGE, rond=0.25)
    for x in (-3.2, -0.8, 1.6, 3.6):
        disque(x, -2.2, 0.95, 0.6, NOIR, 2.0)
        disque(x, -2.2, 0.35, 0.3, LAITON, 2.5, rond=0.05)
    boule(-4.6, 0.2, 0.55, mat("#fff0b0", 0.3, glow=4), 1.8)


@objet(84, 130, noms=["_eteinte", "_allumee"])
def lanterne(n):
    on = n == "_allumee"
    verre = mat("#ffc85a", 0.2, glow=2.6) if on else mat("#3b4360", 0.15)
    bloc(0, -4.6, 6.2, 1.2, 4, LAITON if on else FER, rond=0.4)
    bloc(0, -0.8, 4.6, 6.6, 3, verre, 0.4, rond=0.5)
    if on:
        boule(0, -1.4, 1.25, mat("#fff6d8", 0.2, glow=6), 3.0, (0.8, 1.4, 0.4))
    for x in (-2.6, 2.6):
        bloc(x, -0.8, 0.6, 7, 3.8, LAITON if on else FER, rond=0.2)
    bloc(0, 3.0, 6.2, 1.1, 4, LAITON if on else FER, rond=0.4)
    forme([(-2.4, 3.4), (2.4, 3.4), (1.0, 5.0), (-1.0, 5.0)], 3, LAITON if on else FER, rond=0.3)
    anneau(0, 5.4, 0.8, 0.24, LAITON if on else FER, 1.5)


# --- Les fonds --------------------------------------------------------------------------------------
FONDS = {}


def fond_de(f):
    FONDS[f.__name__] = f
    return f


@fond_de
def etabli():
    bloc(0, 0, 60, 44, 1, bois("#a8693f", "#94582f", 34, 6.4), -1, rond=0)


@fond_de
def pierre():
    bloc(0, 0, 60, 44, 0.5, mat("#2c2732", 0.95), -1, rond=0)
    for j in range(7):
        x = -30.0 - (3 if j % 2 else 0)
        while x < 30:
            w = alea.uniform(6, 10)
            g = alea.choice(["#5f586b", "#565063", "#696175", "#514b5e"])
            bloc(x + w / 2, -18 + j * 6, w - 0.5, 5.5, 1.4, mat(g, 0.9, bump=0.45, grain=0.5), -1, rond=0.6)
            x += w


@fond_de
def nappe():
    for j in range(-5, 6):
        for i in range(-7, 8):
            c = ["#f7ecd6", "#e98a78", "#d9503f"][(i % 2) + (j % 2)]
            bloc(i * 4, j * 4, 4.0, 4.0, 0.3, mat(c, 0.95, bump=0.25, grain=3), -0.3, rond=0)


@fond_de
def metal():
    bloc(0, 0, 60, 44, 1, mat("#3d4656", 0.5, 0.35, bump=0.06, grain=0.4), -1.5, rond=0)
    bloc(0, 0, 45.6, 29.6, 0.8, mat("#4c586c", 0.45, 0.4, bump=0.05, grain=0.4), -0.6, rond=0.3)
    for x in (-21.6, 21.6):
        for y in (-13.6, 13.6):
            boule(x, y, 0.6, ACIER, 0.2, (1, 1, 0.5))


@fond_de
def bureau():
    bloc(0, 0, 60, 44, 1, bois("#6d3f2b", "#5f3524", 40, 11), -1.6, rond=0)
    bloc(0, 0, 45, 29.4, 0.6, mat("#2f5d54", 0.8, bump=0.25, grain=2.2), -0.7, rond=0.4)
    for y in (-14.0, 14.0):
        bloc(0, y, 43.6, 0.22, 0.1, LAITON, -0.1, rond=0)
    for x in (-21.8, 21.8):
        bloc(x, 0, 0.22, 28.2, 0.1, LAITON, -0.1, rond=0)


@fond_de
def nuit():
    bloc(0, 0, 60, 44, 0.2, mat("#17204d", 1), -30, rond=0)
    for _ in range(150):
        r = alea.choice([0.05, 0.05, 0.08, 0.12])
        disque(alea.uniform(-25, 25), alea.uniform(-9, 17), r, 0.02, mat("#cfdcff", 0.5, glow=1.5), -28, rond=0, cotes=10)
    for z, c, h, n in ((-20, "#263a6b", 6.5, 5), (-12, "#1d2c54", 4.5, 7), (-4, "#141c38", 2.6, 9)):
        pts = [(-32, -24)] + [(-32 + 64 * i / (2 * n), -16 + (h + alea.uniform(-1, 1.5) if i % 2 else h * 0.3)) for i in range(2 * n + 1)] + [(32, -24)]
        forme(pts, 1, mat(c, 1), z, rond=0)


@fond_de
def jardin():
    bloc(0, 0, 60, 44, 0.4, mat("#20452f", 0.95, bump=0.5, grain=0.6), -4, rond=0)
    for _ in range(170):
        x, y = alea.uniform(-26, 26), alea.uniform(-18, 18)
        bord = min(1.0, max(abs(x) / 24, abs(y) / 16)) ** 2
        if alea.random() > 0.25 + bord:
            continue
        g = alea.choice(["#2c6a42", "#357a4b", "#255a3a", "#3f8a55"])
        t = alea.random() * math.tau
        boule(x, y, alea.uniform(1.6, 3.2), mat(g, 0.7), -3 + 2 * bord, (0.42, 1, 0.16), t)
    for _ in range(16):
        x, y = alea.uniform(-23, 23), alea.choice([-1, 1]) * alea.uniform(12, 16)
        for a in range(5):
            t = a / 5 * math.tau
            boule(x + math.cos(t) * 0.7, y + math.sin(t) * 0.7, 0.55, mat("#c9a6ff" if x > 0 else "#ffd9ec", 0.6), 0, (1, 1, 0.3))
        boule(x, y, 0.42, OR, 0.2, (1, 1, 0.5))


def vide():
    for o in list(bpy.data.objects):
        if o not in FIXES:
            bpy.data.objects.remove(o, do_unlink=True)


def rendre(w, h, transparent):
    k = 1.25 if ESSAI else FIN
    s.render.resolution_x, s.render.resolution_y = round(w * k), round(h * k)
    cam.ortho_scale = max(w, h) / 10
    s.render.film_transparent = transparent
    s.render.filepath = "/tmp/corvee.png"
    bpy.ops.render.render(write_still=True)
    return Image.open("/tmp/corvee.png").convert("RGBA")


def ombre(im):
    """Une ombre douce, sous l'objet."""
    k = 1.25 if ESSAI else FIN
    noir = Image.new("RGBA", im.size, (12, 6, 14, 0))
    a = im.getchannel("A").filter(ImageFilter.GaussianBlur(3.2 * k)).point(lambda v: int(v * 0.5))
    noir.putalpha(a)
    out = Image.new("RGBA", im.size, (0, 0, 0, 0))
    out.alpha_composite(noir, (0, round(3.4 * k)))
    out.alpha_composite(im)
    return out


def voie_lactee(im):
    """Une traînée claire en travers du ciel, au-dessus des montagnes."""
    w, h = im.size
    voile = Image.new("L", im.size, 0)
    ImageDraw.Draw(voile).line([(-w * 0.1, h * 0.62), (w * 1.1, h * 0.02)], fill=120, width=round(h * 0.2))
    voile = voile.filter(ImageFilter.GaussianBlur(h * 0.09))
    ImageDraw.Draw(voile).rectangle([0, h * 0.76, w, h], fill=0)
    return Image.composite(Image.new("RGB", im.size, (112, 124, 208)), im, voile.filter(ImageFilter.GaussianBlur(h * 0.02)))


if __name__ == "__main__":
    voulus = [a for a in sys.argv[1:] if not a.startswith("--")]
    stock = Path("/tmp/corvees")
    stock.mkdir(exist_ok=True)
    for nom, f in FONDS.items():
        if voulus and nom not in voulus:
            continue
        vide()
        f()
        im = rendre(480, 320, False).convert("RGB")
        (voie_lactee(im) if nom == "nuit" else im).save(stock / f"fond-{nom}.png")
    for nom, (w, h, o, f) in OBJETS.items():
        if voulus and nom not in voulus:
            continue
        vide()
        f()
        im = rendre(w, h, True)
        (ombre(im) if o else im).save(stock / f"{nom}.png")
    # La planche : par rangées, des plus hauts aux plus bas.
    tous = sorted(((n, Image.open(stock / f"{n}.png")) for n in OBJETS if (stock / f"{n}.png").exists()), key=lambda t: -t[1].height)
    large, x, y, rang, places = 3072, 0, 0, 0, {}
    for nom, im in tous:
        if x + im.width > large:
            x, y, rang = 0, y + rang + 4, 0
        places[nom] = (x, y, im.width, im.height)
        x, rang = x + im.width + 4, max(rang, im.height)
    planche_ = Image.new("RGBA", (large, y + rang), (0, 0, 0, 0))
    for nom, im in tous:
        planche_.paste(im, places[nom][:2])
    if ESSAI:
        planche_.save("/tmp/corvees-essai.png")
        sys.exit()
    planche_.save(SORTIE / "corvees.webp", quality=86, method=6)
    ordre = {n: places[n] for n in sorted(places)}
    (SORTIE / "corvees.json").write_text(json.dumps({"finesse": FIN, "taille": [large, y + rang], "objets": ordre}, separators=(",", ":")) + "\n")
    for nom in FONDS:
        if (stock / f"fond-{nom}.png").exists():
            Image.open(stock / f"fond-{nom}.png").resize((960, 640), Image.LANCZOS).save(SORTIE / f"corvee-{nom}.webp", quality=80, method=6)

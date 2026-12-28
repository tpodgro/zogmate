#!/usr/bin/env python3
"""Modélise les outils des flammes en 3D et les rend d'avance, en boucles animées.

    python3 tools/gen-outils.py [--essai] [outil ...]      (demande bpy, numpy et Pillow)
    python3 tools/gen-accessoires.py                       (ensuite : reprend leur plan)

Chaque outil donne une planche `assets/outils/<numéro>.webp` : `IMAGES` images, une
boucle parfaite. `repos.webp` réunit la première image de tous les outils, pour ce qui
ne bouge pas. `plan.json` dit où les poser. Sans nom, tous sont refaits.

Repère : celui de `gen-accessoires.py`, x vers la droite, y vers le bas, et z vers
nous. Un outil se modélise droit autour de `poignee`, le point que tient la main ; il
est ensuite penché, mis à sa taille et posé dans la main (`MAIN`).
"""
import importlib.util
import json
import math
import random
import sys
import tempfile
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SORTIE = ROOT / "assets/outils"
_spec = importlib.util.spec_from_file_location("accessoires", ROOT / "tools/gen-accessoires.py")
ACC = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ACC)
path, star, oval, box2, heart, move = ACC.path, ACC.star, ACC.oval, ACC.box, ACC.heart, ACC.move
MAIN = ACC.MAIN
INK, CREAM, WHITE, ORANGE, GOLD, TEAL, BLUE = ACC.INK, ACC.CREAM, ACC.WHITE, ACC.ORANGE, ACC.GOLD, ACC.TEAL, ACC.BLUE

IMAGES, CADENCE = 48, 22
# Pixels par unité du repère, et le cadre rendu avant d'être rogné : x, y, largeur, hauteur.
FIN = 0.9
CADRE = (60, -60, 480, 560)
TAU = 2 * math.pi


def vec(x, y, z=0.0):
    return Vector((x / 100, -z / 100, -y / 100))


def lin(c):
    c = c.lstrip("#")
    f = lambda v: v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    return tuple(f(int(c[i:i + 2], 16) / 255) for i in (0, 2, 4))


# --- Scène ----------------------------------------------------------------------------------

def scene(essai):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.device = "CPU"
    s.cycles.samples = 20 if essai else 48
    s.cycles.use_denoising = True
    s.cycles.max_bounces = 6
    s.cycles.transparent_max_bounces = 24
    s.cycles.caustics_reflective = s.cycles.caustics_refractive = False
    s.render.film_transparent = True
    s.render.use_persistent_data = True
    s.view_settings.view_transform = "Standard"
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGBA"
    s.render.image_settings.compression = 5
    x, y, w, h = CADRE
    s.render.resolution_x, s.render.resolution_y = round(w * FIN), round(h * FIN)
    cam = bpy.data.cameras.new("cam")
    cam.type, cam.ortho_scale = "ORTHO", max(w, h) / 100
    eye = bpy.data.objects.new("cam", cam)
    # On regarde un peu d'en haut : les objets montrent leur dessus.
    middle = vec(x + w / 2, y + h / 2)
    tilt = math.radians(9)
    eye.location = middle + Vector((0, -20 * math.cos(tilt), 20 * math.sin(tilt)))
    eye.rotation_euler = (math.pi / 2 - tilt, 0, 0)
    s.collection.objects.link(eye)
    s.camera = eye

    def area(at, size, power, color):
        l = bpy.data.lights.new("l", "AREA")
        l.size, l.energy, l.color = size, power, color
        o = bpy.data.objects.new("l", l)
        o.location = middle + Vector(at)
        o.rotation_euler = (middle - o.location).to_track_quat("-Z", "Y").to_euler()
        s.collection.objects.link(o)
    area((-4, -6, 6), 3.5, 620, (1, 0.97, 0.92))
    area((6, -3, 1), 4, 130, (0.75, 0.85, 1))
    area((2, 6, 4), 3, 420, (1, 0.8, 0.65))
    world = bpy.data.worlds.new("w")
    s.world = world
    world.use_nodes = True
    n, link = world.node_tree.nodes, world.node_tree.links
    # Un ciel clair en haut et sombre en bas : les métaux ont quelque chose à refléter.
    ramp, sep, geo = n.new("ShaderNodeValToRGB"), n.new("ShaderNodeSeparateXYZ"), n.new("ShaderNodeTexCoord")
    half = n.new("ShaderNodeMapRange")
    half.inputs["From Min"].default_value = -1
    link.new(geo.outputs["Generated"], sep.inputs[0])
    link.new(sep.outputs["Z"], half.inputs["Value"])
    link.new(half.outputs[0], ramp.inputs[0])
    e = ramp.color_ramp.elements
    e[0].position, e[0].color = 0.3, (0.16, 0.15, 0.2, 1)
    e[1].position, e[1].color = 0.75, (1, 1, 1.05, 1)
    link.new(ramp.outputs[0], n["Background"].inputs[0])
    n["Background"].inputs[1].default_value = 0.8
    return s


class Noeud:
    """Un groupe d'objets qui bouge d'un bloc autour de `origine`."""

    def __init__(self, origine=(0, 0, 0), parent=None):
        self.o = tuple(origine) + (0,) * (3 - len(origine))
        self.e = bpy.data.objects.new("n", None)
        bpy.context.scene.collection.objects.link(self.e)
        self.parent = parent
        if parent:
            self.e.parent = parent.e
        self.pose()

    def pose(self, tour=0, penche=0, avant=0, dx=0, dy=0, dz=0, taille=1, large=1, haut=1):
        """tour : sur l'axe vertical ; penche : dans le plan de l'image ; avant : vers nous (degrés)."""
        p = self.parent.o if self.parent else (0, 0, 0)
        at = vec(self.o[0] - p[0] + dx, self.o[1] - p[1] + dy, self.o[2] - p[2] + dz)
        turn = Matrix.Rotation(math.radians(penche), 4, "Y") @ Matrix.Rotation(math.radians(avant), 4, "X") @ Matrix.Rotation(math.radians(tour), 4, "Z")
        taille = max(taille, 0.001)
        size = Matrix.Diagonal((taille * max(large, 0.001), taille, taille * max(haut, 0.001), 1))
        self.e.matrix_local = Matrix.Translation(at) @ turn @ size

    def cache(self, oui):
        for c in self.e.children_recursive:
            c.hide_render = oui


MATS = {}


def mat(color, rough=0.42, metal=0.0, emit=0.0, alpha=1.0, coat=0.0, color2=None, axe=None):
    """`color2` et `axe` (y du haut, y du bas) : un dégradé vertical."""
    key = (color, rough, metal, emit, alpha, coat, color2, axe)
    if key in MATS:
        return MATS[key]
    m = bpy.data.materials.new("m")
    m.use_nodes = True
    n, link = m.node_tree.nodes, m.node_tree.links
    b = n["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*lin(color), 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    b.inputs["Alpha"].default_value = alpha
    b.inputs["Coat Weight"].default_value = coat
    b.inputs["Coat Roughness"].default_value = 0.08
    if emit:
        b.inputs["Emission Color"].default_value = (*lin(color), 1)
        b.inputs["Emission Strength"].default_value = emit
        if emit >= 1:
            b.inputs["Base Color"].default_value = (0, 0, 0, 1)
            b.inputs["Specular IOR Level"].default_value = 0
    if color2:
        geo, sep, rng, mix = n.new("ShaderNodeTexCoord"), n.new("ShaderNodeSeparateXYZ"), n.new("ShaderNodeMapRange"), n.new("ShaderNodeMix")
        mix.data_type = "RGBA"
        link.new(geo.outputs["Object"], sep.inputs[0])
        link.new(sep.outputs["Z"], rng.inputs["Value"])
        rng.interpolation_type = "SMOOTHSTEP"
        rng.inputs["From Min"].default_value, rng.inputs["From Max"].default_value = axe
        link.new(rng.outputs[0], mix.inputs[0])
        mix.inputs[6].default_value, mix.inputs[7].default_value = (*lin(color), 1), (*lin(color2), 1)
        link.new(mix.outputs[2], b.inputs["Emission Color" if emit >= 1 else "Base Color"])
        if 0 < emit < 1:
            link.new(mix.outputs[2], b.inputs["Emission Color"])
    MATS[key] = m
    return m


def metal(color, rough=0.28):
    return mat(color, rough, 0.6)


def lum(color, force=1.0, alpha=1.0):
    return mat(color, 0.5, 0, max(1.0, force), alpha)


def halo_mat(color, force):
    key = ("halo", color, force)
    if key not in MATS:
        m = bpy.data.materials.new("h")
        m.use_nodes = True
        n, link = m.node_tree.nodes, m.node_tree.links
        n.clear()
        out, mix, clear, emit = n.new("ShaderNodeOutputMaterial"), n.new("ShaderNodeMixShader"), n.new("ShaderNodeBsdfTransparent"), n.new("ShaderNodeEmission")
        co, length, rng = n.new("ShaderNodeTexCoord"), n.new("ShaderNodeVectorMath"), n.new("ShaderNodeMapRange")
        length.operation = "LENGTH"
        rng.interpolation_type = "SMOOTHERSTEP"
        rng.inputs["From Min"].default_value, rng.inputs["From Max"].default_value = 0, 1
        rng.inputs["To Min"].default_value, rng.inputs["To Max"].default_value = force, 0
        emit.inputs[0].default_value = (*lin(color), 1)
        link.new(co.outputs["Object"], length.inputs[0])
        link.new(length.outputs["Value"], rng.inputs["Value"])
        link.new(rng.outputs[0], mix.inputs[0])
        link.new(clear.outputs[0], mix.inputs[1])
        link.new(emit.outputs[0], mix.inputs[2])
        link.new(mix.outputs[0], out.inputs[0])
        MATS[key] = m
    return MATS[key]


def voile(color, alpha, bord=None):
    """Une fumée, un verre : une couleur qui laisse voir au travers, sans grain. `bord`
    est sa force là où la surface fuit le regard."""
    key = ("voile", color, alpha, bord)
    if key not in MATS:
        m = bpy.data.materials.new("v")
        m.use_nodes = True
        n, link = m.node_tree.nodes, m.node_tree.links
        n.clear()
        out, mix, clear, emit = n.new("ShaderNodeOutputMaterial"), n.new("ShaderNodeMixShader"), n.new("ShaderNodeBsdfTransparent"), n.new("ShaderNodeEmission")
        emit.inputs[0].default_value = (*lin(color), 1)
        mix.inputs[0].default_value = alpha
        if bord is not None:
            biais, rng = n.new("ShaderNodeLayerWeight"), n.new("ShaderNodeMapRange")
            rng.inputs["From Min"].default_value = 0.35
            rng.inputs["To Min"].default_value, rng.inputs["To Max"].default_value = alpha, bord
            link.new(biais.outputs["Facing"], rng.inputs["Value"])
            link.new(rng.outputs[0], mix.inputs[0])
        link.new(clear.outputs[0], mix.inputs[1])
        link.new(emit.outputs[0], mix.inputs[2])
        link.new(mix.outputs[0], out.inputs[0])
        MATS[key] = m
    return MATS[key]


def pose_objet(o, noeud, m, lisse=True):
    bpy.context.scene.collection.objects.link(o)
    o.parent = noeud.e
    if m:
        o.data.materials.append(m)
    if lisse and o.type == "MESH":
        o.data.shade_smooth()
    return o


def maille(noeud, sommets, faces, m, lisse=True, at=None):
    """Des sommets en (x, y, z) du repère. `at` : leur origine, pour les dégradés."""
    at = at or noeud.o
    me = bpy.data.meshes.new("m")
    me.from_pydata([vec(x - at[0], y - at[1], z - at[2]) for x, y, z in sommets], [], faces)
    o = pose_objet(bpy.data.objects.new("o", me), noeud, m, lisse)
    o.location = vec(*(at[i] - noeud.o[i] for i in range(3)))
    return o


def tourne(noeud, profil, cx, m, cz=0, n=40, plat=1.0, lisse=True, arrondi=True):
    """Une pièce tournée : `profil` va de haut en bas, en (rayon, y)."""
    if arrondi:
        # Un petit congé à chaque angle : la lumière accroche les arêtes.
        out = [profil[0]]
        for a, b, c in zip(profil, profil[1:], profil[2:]):
            for d in (a, c):
                far = math.dist(b, d) or 1
                k = min(1.6, far * 0.4) / far
                out.append((b[0] + (d[0] - b[0]) * k, b[1] + (d[1] - b[1]) * k))
        profil = out + [profil[-1]]
    v, f = [], []
    for r, y in profil:
        v += [(cx + r * math.cos(i / n * TAU), y, cz + r * plat * math.sin(i / n * TAU)) for i in range(n)]
    for j in range(len(profil) - 1):
        f += [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for i in range(n)]
    if profil[0][0] > 0.01:
        f.append(tuple(range(n))[::-1])
    if profil[-1][0] > 0.01:
        f.append(tuple(range((len(profil) - 1) * n, len(profil) * n)))
    return maille(noeud, v, f, m, lisse)


def boule(noeud, x, y, z, r, m, ry=None, rz=None, turn=0, n=28):
    ry, rz = ry or r, rz or r
    v, f = [], []
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    for j in range(n // 2 + 1):
        a = j / (n // 2) * math.pi
        for i in range(n):
            b = i / n * TAU
            p, q = r * math.sin(a) * math.cos(b), -ry * math.cos(a)
            v.append((x + p * c - q * s, y + p * s + q * c, z + rz * math.sin(a) * math.sin(b)))
    for j in range(n // 2):
        f += [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for i in range(n)]
    return maille(noeud, v, f, m)


def biseau(o, w, seg=3):
    b = o.modifiers.new("b", "BEVEL")
    b.width, b.segments, b.limit_method = w / 100, seg, "ANGLE"
    b.use_clamp_overlap = True
    return o


def pave(noeud, x, y, w, h, prof, m, z=0, rond=4, turn=0):
    """Un pavé aux arêtes rondes, centré en profondeur sur `z`."""
    a, b = x + w / 2, y + h / 2
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    v = []
    for dz in (-prof / 2, prof / 2):
        for dx, dy in ((-w / 2, -h / 2), (w / 2, -h / 2), (w / 2, h / 2), (-w / 2, h / 2)):
            v.append((a + dx * c - dy * s, b + dx * s + dy * c, z + dz))
    f = [(0, 1, 2, 3), (7, 6, 5, 4), (4, 5, 1, 0), (5, 6, 2, 1), (6, 7, 3, 2), (7, 4, 0, 3)]
    return biseau(maille(noeud, v, f, m), min(rond, w / 2.1, h / 2.1, prof / 2.1))


def decoupe(noeud, d, prof, m, z=0, rond=3, fond=None):
    """Une forme du repère mise en volume, aux bords ronds. `fond` évide la forme."""
    cu = bpy.data.curves.new("c", "CURVE")
    cu.dimensions, cu.fill_mode, cu.resolution_u = "2D", "BOTH", 8
    cu.extrude, cu.bevel_depth, cu.bevel_resolution = max(0.0, prof / 2 - rond) / 100, rond / 100, 4
    cu.offset = -rond / 100
    for one in [d] + ([fond] if fond else []):
        one = path(one) if isinstance(one, str) else one
        pts, curves = [tuple(one[:2])], [one[i:i + 6] for i in range(2, len(one), 6)]
        sp = cu.splines.new("BEZIER")
        closed = math.dist(one[:2], one[-2:]) < 0.2
        sp.bezier_points.add(len(curves) - (1 if closed else 0))
        sp.use_cyclic_u = True
        to = lambda x, y: ((x - noeud.o[0]) / 100, -(y - noeud.o[1]) / 100, 0)
        n = len(sp.bezier_points)
        for p in sp.bezier_points:
            p.handle_left_type = p.handle_right_type = "FREE"
        sp.bezier_points[0].co = to(*pts[0])
        sp.bezier_points[0].handle_left = to(*pts[0])
        sp.bezier_points[-1].handle_right = to(*(one[-2:]))
        for i, (ax, ay, bx, by, x, y) in enumerate(curves):
            sp.bezier_points[i].handle_right = to(ax, ay)
            q = sp.bezier_points[(i + 1) % n]
            q.handle_left = to(bx, by)
            if i + 1 < n:
                q.co = to(x, y)
    o = pose_objet(bpy.data.objects.new("o", cu), noeud, m)
    o.matrix_local = Matrix.Translation(vec(0, 0, z - noeud.o[2])) @ Matrix.Rotation(math.pi / 2, 4, "X")
    return o


def tube(noeud, pts, r, m, bouts=None):
    """Un tuyau le long de points (x, y, z) ; `bouts` : le rayon relatif de chacun."""
    cu = bpy.data.curves.new("t", "CURVE")
    cu.dimensions, cu.bevel_depth, cu.bevel_resolution, cu.use_fill_caps = "3D", r / 100, 5, True
    cu.resolution_u = 6
    sp = cu.splines.new("NURBS" if len(pts) > 2 else "POLY")
    sp.points.add(len(pts) - 1)
    if len(pts) > 2:
        sp.order_u, sp.use_endpoint_u = min(4, len(pts)), True
    o = bpy.data.objects.new("o", cu)
    retube(o, noeud, pts, bouts)
    return pose_objet(o, noeud, m)


def retube(o, noeud, pts, bouts=None):
    for i, (p, q) in enumerate(zip(o.data.splines[0].points, pts)):
        q = tuple(q) + (0,) * (3 - len(q))
        p.co = (*vec(*(q[k] - noeud.o[k] for k in range(3))), 1)
        p.radius = bouts[i] if bouts else 1


def tore(noeud, x, y, z, R, r, m, haut=False, plat=1.0):
    """Un anneau face à nous, ou couché (`haut`)."""
    pts, n, k = [], 40, 12
    for i in range(n):
        a = i / n * TAU
        for j in range(k):
            b = j / k * TAU
            q = R + r * math.cos(b)
            p = (q * math.cos(a), q * math.sin(a) * plat, r * math.sin(b))
            pts.append((x + p[0], y + (p[2] if haut else p[1]), z + (p[1] if haut else p[2])))
    f = [(i * k + j, ((i + 1) % n) * k + j, ((i + 1) % n) * k + (j + 1) % k, i * k + (j + 1) % k) for i in range(n) for j in range(k)]
    return maille(noeud, pts, f, m)


def halo(noeud, x, y, r, color, force=0.5, z=-40):
    n = 32
    v = [(math.cos(i / n * TAU), 0, math.sin(i / n * TAU)) for i in range(n)]
    me = bpy.data.meshes.new("h")
    me.from_pydata(v, [], [tuple(range(n))])
    o = pose_objet(bpy.data.objects.new("h", me), noeud, halo_mat(color, force), False)
    o.location, o.scale = vec(x - noeud.o[0], y - noeud.o[1], z - noeud.o[2]), (r / 100,) * 3
    o.visible_shadow = o.visible_diffuse = o.visible_glossy = False
    return o


class Eclats:
    """Des étoiles à quatre branches qui naissent et s'éteignent, chacune son tour."""

    def __init__(self, noeud, liste, color="#fff2c2", z=60):
        self.all = []
        for i, (x, y, r) in enumerate(liste):
            n = Noeud((x, y, z), noeud)
            o = decoupe(n, star(x, y, r, 0.26, points=4), 1.5, lum(color), z, 0.6)
            o.visible_shadow = False
            self.all.append((n, i / len(liste)))

    def anime(self, k):
        for n, q in self.all:
            f = (k + q) % 1
            n.pose(taille=max(0, math.sin(min(1, f * 1.7) * math.pi)), penche=f * 50)


class Feu:
    """Une petite flamme : trois langues emboîtées qui ondulent."""

    def __init__(self, noeud, x, y, h, z=0, couleurs=("#ff6a1f", "#ffb52e", "#fff2c2")):
        self.parts = []
        for i, c in enumerate(couleurs):
            s = (1, 0.68, 0.4)[i]
            n = Noeud((x, y, z), noeud)
            prof = [(0, y - h * s), (h * 0.09 * s, y - h * 0.8 * s), (h * 0.24 * s, y - h * 0.48 * s), (h * 0.33 * s, y - h * 0.24 * s), (h * 0.24 * s, y - h * 0.05 * s), (0, y)]
            o = tourne(n, prof, x, lum(c), z + i * h * 0.35, 20, 0.5)
            sub = o.modifiers.new("s", "SUBSURF")
            sub.levels = sub.render_levels = 2
            o.visible_shadow = False
            me = o.data
            self.parts.append((n, me, [v.co.copy() for v in me.vertices], h * s / 100, i))

    def anime(self, k):
        for n, me, rest, h, i in self.parts:
            for v, r in zip(me.vertices, rest):
                up = max(0, r.z / h)
                v.co.x = r.x + h * 0.2 * up * up * math.sin(TAU * (2 * k - up * 0.6) + i)
            me.update()
            n.pose(haut=1 + 0.13 * math.sin(TAU * 3 * k + i * 2) + 0.05 * math.sin(TAU * 5 * k), large=1 - 0.05 * math.sin(TAU * 3 * k + i))


def onde(k, n=1, q=0.0):
    return math.sin(TAU * (n * k + q))


# --- Les outils -----------------------------------------------------------------------------
# Chacun rend (inclinaison, poignée, taille, anime). `m` tourne avec l'outil, `p` reste
# face à nous. `anime(k)` pose la boucle à l'instant k, de 0 à 1.

def guimauve(m, p):
    tube(m, [(300, 396), (300, 206)], 5.5, mat("#a97345", 0.6))
    corps = [(0, 168), (22, 168), (30, 172), (33, 181), (33, 236), (30, 244), (22, 247), (0, 247)]
    o = tourne(m, corps, 300, mat("#fff4e2", 0.55, color2="#a8622c", axe=(-2.2, -1.72)), n=48)
    o.modifiers.new("s", "SUBSURF").render_levels = 1
    # Des taches grillées, tout autour : on la voit tourner.
    rnd = random.Random(4)
    for i in range(9):
        a, y = i / 9 * TAU, rnd.uniform(186, 224)
        tache = Noeud((300, y, 0), m)
        boule(tache, 300, y, 31.5, rnd.uniform(6, 10), mat("#7d451f", 0.7), rnd.uniform(5, 9), 2.4)
        tache.pose(tour=math.degrees(a))
    feu = Feu(p, 300, 172, 44)
    halo(p, 300, 156, 46, "#ff9a2e", 0.42)

    def anime(k):
        m.tour = 360 * k
        feu.anime(k)
    return 16, (300, 344), 0.98, anime


def micro(m, p):
    tourne(m, [(0, 292), (19, 292), (18, 330), (13, 392), (11, 400), (0, 402)], 322, mat("#363a47", 0.35, coat=0.6))
    boule(m, 322, 256, 0, 36, metal("#8f95a6", 0.35), 38)
    for i in range(12):
        a = i / 12 * math.pi
        tube(m, [(322 + 38.5 * math.sin(b) * math.cos(a), 256 - 40.5 * math.cos(b), 38.5 * math.sin(b) * math.sin(a)) for b in (j / 20 * TAU for j in range(21))], 1.5, metal("#e6e9f0", 0.2))
    for j in range(1, 7):
        b = j / 7 * math.pi
        tore(m, 322, 256 - 40.5 * math.cos(b), 0, 38.5 * math.sin(b), 1.5, metal("#e6e9f0", 0.2), True)
    tore(m, 322, 258, 0, 39.5, 3.6, metal("#c3c9d6", 0.2), True)
    tourne(m, [(26, 284), (30, 287), (30, 299), (24, 304), (18, 304)], 322, mat(ORANGE, 0.3, coat=0.5))
    pave(m, 316, 318, 12, 22, 6, mat("#1b1d25"), 16, 2.5)
    led = Noeud((322, 324, 19), m)
    boule(led, 322, 324, 19, 3.4, lum("#7dffb0", 1.6))
    ondes = []
    for i in range(3):
        n = Noeud((322, 250, 0), p)
        for s in (-1, 1):
            o = tube(n, [(322 + s * 56 * math.cos(a), 250 + 56 * math.sin(a), 20) for a in (-0.55, -0.28, 0, 0.28, 0.55)], 2.6, lum("#ffd9a0"), (0.4, 1, 1.2, 1, 0.4))
            o.visible_shadow = False
        ondes.append(n)

    def anime(k):
        m.tour, m.penche = 40 * onde(k), 0
        led.pose(taille=1 + 0.25 * onde(k, 2))
        for i, n in enumerate(ondes):
            f = (k * 2 + i / 3) % 1
            n.pose(taille=0.86 + 0.34 * f)
            for c in n.e.children:
                c.data.bevel_depth = 0.026 * math.sin(f * math.pi)
    return -8, (322, 344), 0.84, anime


def tasse(m, p):
    teal = mat("#3fae9a", 0.25, coat=0.8)
    prof = [(36, 290), (43, 290), (44, 296), (42, 370), (36, 388), (26, 393), (0, 393)]
    tourne(m, [(37, 340), (37, 296)] + prof, 327, teal, n=56)
    tourne(m, [(0, 303), (37.5, 303)], 327, mat("#5a3220", 0.12), arrondi=False)
    creme = Noeud((327, 302, 0), m)
    for i, a in enumerate((0, 120, 240)):
        r = math.radians(a)
        tube(creme, [(327 + q * math.cos(r + q / 14), 302, q * math.sin(r + q / 14)) for q in range(4, 30, 4)], 2.6, mat("#e8c9a0", 0.4), (1.2, 1.2, 1.1, 1, 0.8, 0.5, 0.2))
    tube(m, [(290, 312), (268, 306), (254, 322), (256, 346), (272, 362), (294, 362)], 6.5, teal)
    decoupe(m, heart(327, 344, 18), 8, mat(CREAM, 0.4), 41, 2)
    fumees = [(tube(p, [(0, 0)] * 6, 4.6, voile("#eef1f8", 0.6)), i) for i in range(3)]
    for f, _ in fumees:
        f.visible_shadow = False

    def anime(k):
        m.tour = 26 * onde(k)
        creme.pose(tour=360 * k)
        for o, i in fumees:
            f = (k + i / 3) % 1
            x, y = 327 + (i - 1) * 17, 292 - 40 * f
            pts = [(x + 7 * math.sin(TAU * (j / 5 + f)), y - j * 9, 0) for j in range(6)]
            retube(o, p, pts, [math.sin(f * math.pi) * w for w in (0.2, 0.8, 1, 0.9, 0.6, 0.15)])
    return 0, (276, 336), 0.92, anime


def manette(m, p):
    d = "M 262 312 C 284 302 352 302 374 312 C 398 322 412 384 396 402 C 380 416 364 382 350 374 L 286 374 C 272 382 256 416 240 402 C 224 384 238 322 262 312 Z"
    decoupe(m, d, 34, mat("#4a5068", 0.4, coat=0.4), 0, 13)
    face = 17
    croix = mat(CREAM, 0.4)
    pave(m, 262, 335, 34, 11, 9, croix, face, 2)
    pave(m, 273.5, 323.5, 11, 34, 9, croix, face, 2)
    touches = []
    for x, y, c in ((373, 340, ORANGE), (343, 340, TEAL), (358, 326, GOLD), (358, 354, BLUE)):
        n = Noeud((x, y, face), m)
        boule(n, x, y, face, 7.6, mat(c, 0.2, coat=0.8), 7.6, 6)
        touches.append(n)
    manches = []
    for x in (296, 340):
        n = Noeud((x, 366, face - 4), m)
        tourne_z(n, x, 366, [(12, face - 2), (12, face + 2)], mat("#23262f", 0.5))
        tourne_z(n, x, 366, [(5, face), (5, face + 9), (11, face + 11), (11, face + 15), (8, face + 14), (0, face + 13)], mat("#2f3340", 0.45))
        manches.append(n)
    led = Noeud((318, 326, face), m)
    boule(led, 318, 326, face, 4, lum("#7dffb0", 1.5), 4, 3)
    for x in (262, 374):
        pave(m, x - 17, 309, 34, 16, 20, mat("#2b2e3a", 0.4), -8, 6)

    def anime(k):
        m.tour, m.avant = 24 * onde(k), -14 + 6 * onde(k, 2)
        for i, n in enumerate(touches):
            f = (k * 2 + i / 4) % 1
            n.pose(dz=-4.5 * max(0, math.sin(f * TAU)) ** 3)
        for i, n in enumerate(manches):
            n.pose(tour=22 * onde(k, 1 + i, i * 0.3), avant=18 * onde(k, 2 - i, 0.25))
        led.pose(taille=1 + 0.25 * onde(k, 2))
    return -8, (268, 372), 0.92, anime


def tourne_z(noeud, x, y, profil, m, n=32):
    """Une pièce tournée face à nous : `profil` en (rayon, z)."""
    v, f = [], []
    for r, z in profil:
        v += [(x + r * math.cos(i / n * TAU), y + r * math.sin(i / n * TAU), z) for i in range(n)]
    for j in range(len(profil) - 1):
        f += [(j * n + i, (j + 1) * n + i, (j + 1) * n + (i + 1) % n, j * n + (i + 1) % n) for i in range(n)]
    f.append(tuple(range((len(profil) - 1) * n, len(profil) * n)))
    return biseau(maille(noeud, v, f, m), 1, 2)


def marteau(m, p):
    tourne(m, [(0, 228), (10, 229), (10, 330), (12, 392), (11, 406), (0, 408)], 318, mat("#a9703f", 0.55))
    for y in range(372, 400, 7):
        tore(m, 318, y, 0, 11.3, 2.6, mat("#4a2a16", 0.6), True)
    acier = metal("#b9c0d0", 0.26)
    decoupe(m, "M 270 198 L 352 198 C 380 200 392 220 398 246 C 380 234 368 246 350 246 L 270 246 Z", 40, acier, 0, 5)
    tourne_x(m, [(20, 270), (20, 262), (29, 258), (30, 246), (26, 242), (0, 242)], 222, metal("#8c95a8", 0.3))
    pave(m, 302, 192, 32, 60, 48, metal("#ffc94a", 0.22), 0, 5)
    for s in (-1, 1):
        boule(m, 318, 222, s * 24, 7, mat("#e0365a", 0.12, coat=1), 7, 5)
    eclat = Eclats(p, [(262, 200, 17), (392, 216, 13)], WHITE)

    def anime(k):
        m.tour = 48 * onde(k)
        eclat.anime(k)
    return 12, (318, 366), 0.98, anime


def tourne_x(noeud, profil, y, m, n=36, z=0):
    """Une pièce tournée sur l'axe horizontal : `profil` en (rayon, x)."""
    v, f = [], []
    for r, x in profil:
        v += [(x, y + r * math.cos(i / n * TAU), z + r * math.sin(i / n * TAU)) for i in range(n)]
    for j in range(len(profil) - 1):
        f += [(j * n + i, (j + 1) * n + i, (j + 1) * n + (i + 1) % n, j * n + (i + 1) % n) for i in range(n)]
    return biseau(maille(noeud, v, f, m), 1.5, 2)


def cle(m, p):
    acier = metal("#aab2c4", 0.24)
    pave(m, 304, 246, 28, 140, 16, acier, 0, 5)
    decoupe(m, "M 278 222 C 274 196 286 176 302 170 L 302 212 L 318 222 L 334 212 L 334 170 C 352 176 362 196 358 222 C 354 248 340 262 318 262 C 296 262 282 248 278 222 Z", 24, acier, 0, 4)
    pave(m, 300, 300, 36, 76, 24, mat(ORANGE, 0.45, coat=0.3), 0, 9)
    for y in (316, 330, 344, 358):
        pave(m, 304, y, 28, 5, 27, mat("#c23c1a", 0.6), 0, 2)
    tore(m, 318, 394, 0, 15, 7, acier)
    molette = Noeud((318, 240, 0), m)
    tourne_z(molette, 318, 240, [(10, -15), (10, 15), (7, 16), (0, 16)], metal("#ffc94a", 0.2))
    for i in range(6):
        a = i / 6 * TAU
        boule(molette, 318 + 10 * math.cos(a), 240 + 10 * math.sin(a), 13, 2.6, metal("#c98a1a"))
    eclat = Eclats(p, [(284, 188, 15), (352, 196, 12)], WHITE)

    def anime(k):
        m.tour = 46 * onde(k)
        molette.pose(penche=120 * k)
        eclat.anime(k)
    return 20, (318, 350), 0.98, anime


def baguette(m, p):
    tourne(m, [(0, 236), (5, 237), (7, 386), (0, 388)], 312, mat("#6a4aa8", 0.35, coat=0.5))
    for y in (380, 392):
        tourne(m, [(0, y - 7), (8.5, y - 7), (8.5, y + 4), (0, y + 5)], 312, mat(CREAM, 0.4))
    for y in range(258, 372, 14):
        tube(m, [(312 + 7.4 * math.cos(a), y + a * 2.2, 7.4 * math.sin(a)) for a in (j / 8 * TAU for j in range(9))], 1.7, metal("#ffd96b"))
    e = Noeud((312, 200, 0), m)
    decoupe(e, star(312, 200, 54, 0.52), 24, mat("#ffcf3a", 0.25, 0.2, 0.35, coat=0.8), 0, 5)
    decoupe(e, star(312, 200, 30, 0.52), 30, mat("#fff2b0", 0.3, 0, 0.7), 0, 4)
    halo(p, 312, 198, 74, "#ffd96b", 0.5)
    eclat = Eclats(p, [(374, 168, 17), (256, 160, 14), (372, 236, 12), (252, 236, 12), (318, 122, 13)])

    def anime(k):
        m.tour = 180 * k
        e.pose(taille=1 + 0.05 * onde(k, 2))
        eclat.anime(k)
    return 16, (312, 352), 0.96, anime


def guitare(m, p):
    bois = "M 312 288 C 344 282 358 304 350 322 C 346 336 372 350 372 382 C 372 416 344 434 312 434 C 280 434 252 416 252 382 C 252 350 278 336 274 322 C 266 304 280 282 312 288 Z"
    decoupe(m, bois, 34, mat("#8f3517", 0.35, coat=0.8), 0, 5)
    decoupe(m, move(path(bois), 0, (312, 362), size=0.93), 5, mat("#e8772f", 0.3, coat=1), 16, 2)
    tourne_z(m, 312, 356, [(23, 18), (23, 19.6), (0, 19.6)], mat("#ffd15c", 0.4))
    tourne_z(m, 312, 356, [(18, 19), (18, 20.4), (0, 20.4)], mat("#1c0e08", 0.7))
    pave(m, 301, 172, 22, 160, 14, mat("#4a2a1a", 0.45), 18, 3)
    decoupe(m, "M 294 128 C 304 120 320 120 330 128 L 326 178 L 298 178 Z", 12, mat("#2c1810", 0.4, coat=0.5), 15, 3)
    for y in (196, 216, 236, 256, 276):
        pave(m, 301, y, 22, 2.6, 3, metal("#e6d3a0"), 26, 1)
    for x in (287, 337):
        for y in (140, 160):
            boule(m, x, y, 15, 5.5, metal(GOLD))
    pave(m, 288, 396, 48, 11, 9, mat("#23120b"), 21, 2.5)
    cordes = [tube(m, [(x, 134, 26), (x, 200, 27), (x, 300, 28), (x, 400, 27)], 0.9, metal("#fff2df", 0.2)) for x in (306, 310, 314, 318)]
    notes = []
    for i, (x, c) in enumerate(((380, "#8fe3ff"), (398, "#ffd34f"), (372, "#ff9ad0"))):
        n = Noeud((x, 290, 40), p)
        for o in (boule(n, x - 6, 296, 40, 7.5, mat(c, 0.3, 0, 0.7), 6, 5, -20), tube(n, [(x, 295, 40), (x, 268, 40)], 1.8, mat(c, 0.3, 0, 0.7)), tube(n, [(x, 268, 40), (x + 7, 274, 40), (x + 10, 284, 40)], 2.4, mat(c, 0.3, 0, 0.7))):
            o.visible_shadow = False
        notes.append(n)

    def anime(k):
        m.tour = 34 * onde(k)
        for i, o in enumerate(cordes):
            x, d = 306 + 4 * i, 1.6 * onde(k, 6, i * 0.25)
            retube(o, m, [(x, 134, 26), (x + d, 200, 27), (x + d, 300, 28), (x, 400, 27)])
        for i, n in enumerate(notes):
            f = (k + i / 3) % 1
            n.pose(dx=8 * math.sin(f * TAU), dy=20 - 96 * f, penche=14 * math.sin(f * TAU), taille=math.sin(min(1, f * 1.2) * math.pi) ** 0.6 if f < 0.83 else 0)
    return 22, (322, 340), 0.8, anime


def losange(noeud, cx, contour, prof, m):
    """Une lame : un contour (demi-largeur, y) taillé en losange, à arêtes vives."""
    v, f = [], []
    for w, y in contour:
        v += [(cx - w, y, 0), (cx, y, prof * min(1, w / contour[1][0]) if w else 0), (cx + w, y, 0), (cx, y, -prof * min(1, w / contour[1][0]) if w else 0)]
    for j in range(len(contour) - 1):
        f += [(j * 4 + i, j * 4 + (i + 1) % 4, (j + 1) * 4 + (i + 1) % 4, (j + 1) * 4 + i) for i in range(4)]
    return maille(noeud, v, f, m, False)


def epee(m, p):
    losange(m, 314, [(0, 138), (17, 172), (21, 336)], 8, metal("#e6eaf3", 0.16))
    pave(m, 310.5, 180, 7, 150, 15, metal("#a9b2c6", 0.25), 0, 2)
    tourne(m, [(0, 342), (9, 343), (10, 392), (0, 393)], 314, mat("#5a1a26", 0.6))
    for y in range(352, 392, 8):
        tore(m, 314, y, 0, 10, 1.8, metal(GOLD), True)
    decoupe(m, "M 258 322 C 276 338 300 332 314 332 C 328 332 352 338 370 322 C 374 344 352 354 314 354 C 276 354 254 344 258 322 Z", 24, metal("#ffc53a", 0.2), 0, 7)
    boule(m, 314, 403, 0, 14, metal("#ffc53a", 0.2))
    for s in (-1, 1):
        boule(m, 314, 403, s * 11, 7.5, mat("#e0365a", 0.1, coat=1), 7.5, 5)
        boule(m, 314, 343, s * 11, 8.5, mat("#e0365a", 0.1, coat=1), 8.5, 5)
    reflet = Noeud((314, 240, 40), p)
    decoupe(reflet, star(314, 240, 20, 0.2, points=4), 1.5, lum(WHITE), 40, 0.6).visible_shadow = False

    def anime(k):
        m.tour = 58 * onde(k)
        # Un éclat court le long de la lame.
        f = min(1, (k * 1.6) % 1.6)
        reflet.pose(dy=80 - 175 * f, taille=math.sin(f * math.pi), penche=90 * f)
    return 16, (314, 362), 0.98, anime


def ballon(m, p):
    n = Noeud((332, 196, 0), m)
    prof = [(0, 20)] + [(64 * math.sin(a) * (1 if a < 1.57 else math.sin(a) ** 0.25), 88 - 68 * math.cos(a) * (1 if a < 1.57 else 1.38)) for a in (j / 16 * math.pi for j in range(1, 16))] + [(4, 184), (4, 187)]
    o = tourne(n, prof, 332, mat("#e02c3c", 0.12, coat=1), n=56, arrondi=False)
    tourne(n, [(3, 184), (12, 198), (9, 200), (0, 196)], 332, mat("#b01f2e", 0.3))
    boule(n, 303, 62, 47, 8, lum("#ffe0e0"), 18, 3, 24)
    fil = tube(m, [(0, 0)] * 7, 1.9, mat("#eef0f6", 0.6))
    reflet = lum("#ffc0c4", 1, 0.5)

    def anime(k):
        dx, dy = 9 * onde(k), 5 * onde(k, 2)
        n.pose(dx=dx, dy=dy, penche=6 * onde(k, 1, 0.1), tour=30 * onde(k, 1, 0.25), large=1 + 0.02 * onde(k, 2), haut=1 - 0.02 * onde(k, 2))
        retube(fil, m, [(318 + (332 + dx - 318) * j / 6 + 9 * math.sin(j / 6 * TAU + TAU * k) * math.sin(j / 6 * math.pi), 390 + (198 + dy - 390) * j / 6) for j in range(7)])
    return 4, (318, 350), 0.92, anime


def trident(m, p):
    corps = metal("#4fc4d6", 0.25)
    tourne(m, [(0, 200), (7, 201), (7, 400), (0, 402)], 320, metal("#2f7fb0", 0.3))
    boule(m, 320, 408, 0, 11, metal("#ffd15c", 0.2))
    for s in (-1, 1):
        tube(m, [(320, 226), (320 + s * 30, 224), (320 + s * 56, 206), (320 + s * 58, 172), (320 + s * 48, 146)], 8.5, corps, (1, 1, 1, 0.95, 0.8))
        losange(m, 320 + s * 48, [(0, 104), (15, 140), (5, 152)], 8, metal("#a8f4f0", 0.18))
        boule(m, 320 + s * 56, 206, 0, 10, metal("#ffd15c", 0.2))
    tourne(m, [(8, 118), (8, 222), (0, 222)], 320, corps)
    losange(m, 320, [(0, 66), (21, 118), (7, 132)], 11, metal("#a8f4f0", 0.18))
    boule(m, 320, 226, 0, 17, metal("#ffd15c", 0.2))
    perle = Noeud((320, 226, 0), m)
    for s in (-1, 1):
        boule(perle, 320, 226, s * 10, 10.5, mat("#ff6f61", 0.1, 0, 0.35, coat=1), 10.5, 9)
    for y in (262, 296, 372):
        tore(m, 320, y, 0, 7.5, 2.6, metal("#ffd15c"), True)
    bulles = []
    for i, (x, r) in enumerate(((394, 9), (246, 7), (380, 6), (262, 5), (404, 5))):
        n = Noeud((x, 180, 20), p)
        o = boule(n, x, 180, 20, r, mat("#bff4ff", 0.05, 0, 0.25, 0.5, 1))
        boule(n, x - r * 0.35, 180 - r * 0.35, 20 + r * 0.8, r * 0.25, lum(WHITE))
        o.visible_shadow = False
        bulles.append((n, i / 5))

    def anime(k):
        m.tour = 52 * onde(k)
        perle.pose(taille=1 + 0.08 * onde(k, 2))
        for n, q in bulles:
            f = (k + q) % 1
            n.pose(dy=60 - 130 * f, dx=6 * math.sin(f * TAU * 1.5), taille=math.sin(f * math.pi) ** 0.5)
    return 10, (320, 344), 0.94, anime


def faux(m, p):
    tube(m, [(324, 412), (320, 330), (324, 230), (322, 112)], 7.5, mat("#4a3560", 0.45, coat=0.3))
    for y in (250, 264, 278):
        tore(m, 323, y, 0, 8, 2.2, lum("#59ffa8", 1.2), True)
    lame = "M 336 88 C 272 62 186 82 142 168 C 200 122 272 116 338 140 Z"
    decoupe(m, lame, 9, metal("#8a93ab", 0.25), 0, 2)
    decoupe(m, "M 330 122 C 270 104 196 114 142 168 C 200 122 272 116 334 138 Z", 13, metal("#eef2fb", 0.14), 0, 2.5)
    fil = tube(m, [(140, 170), (176, 141), (222, 126), (280, 124), (332, 138)], 2.8, lum("#59ffa8", 1.3), (0.2, 1, 1, 1, 0.8))
    lueur = [halo(m, x, y, r, "#59ffa8", 0.34, -14 - x / 20) for x, y, r in ((190, 144, 40), (240, 132, 44), (290, 134, 42))]
    pave(m, 304, 82, 36, 64, 26, mat("#352645", 0.4, coat=0.5), 0, 8)
    for s in (-1, 1):
        boule(m, 322, 113, s * 12, 9, lum("#7dffbe", 1.2), 9, 5)
    ames = Eclats(p, [(170, 176, 9), (228, 158, 8), (286, 160, 9)], "#a9ffcf")

    def anime(k):
        m.tour = 26 * onde(k)
        fil.data.bevel_depth = 0.028 * (1 + 0.35 * onde(k, 2))
        for i, h in enumerate(lueur):
            h.scale = ((0.4 + 0.07 * onde(k, 2, i / 3)),) * 3
        ames.anime(k)
    return 22, (322, 344), 0.94, anime


def sabre(m, p):
    lame = Noeud((316, 316, 0), m)
    tourne(lame, [(0, 112), (5, 114), (8, 121), (8.5, 316), (0, 316)], 316, lum("#e4fff1", 1.4))
    o = tourne(lame, [(0, 104), (9, 108), (14, 118), (14, 316), (0, 316)], 316, lum("#5dffac", 1.0, 0.55))
    o.visible_shadow = False
    aura = []
    for y in range(126, 316, 24):
        aura.append(halo(p, 316, y, 44, "#1fe88a", 0.3, -40 - y / 10))
    tourne(m, [(0, 312), (15, 313), (19, 318), (19, 326), (14, 332), (14, 396), (17, 400), (17, 408), (0, 410)], 316, metal("#c3cad8", 0.22))
    for i in range(6):
        a = i / 6 * TAU
        tube(m, [(316 + 14.5 * math.cos(a), 350, 14.5 * math.sin(a)), (316 + 14.5 * math.cos(a), 392, 14.5 * math.sin(a))], 2.8, mat("#23262f", 0.5))
    pave(m, 309, 334, 14, 11, 8, mat("#e0365a", 0.2, 0, 0.5), 14, 2)
    tore(m, 316, 398, 0, 16, 2.4, metal("#ffc53a"), True)
    grains = Eclats(p, [(338, 150, 9), (296, 214, 8), (340, 268, 9)], "#d4ffe8")

    def anime(k):
        m.tour = 60 * onde(k)
        lame.pose(large=1 + 0.1 * onde(k, 6))
        for i, h in enumerate(aura):
            h.scale = (0.44 * (1 + 0.1 * onde(k, 3, -i / 6)),) * 3
        grains.anime(k)
    return 18, (316, 362), 0.98, anime


def sceptre(m, p):
    or_ = metal("#ffc53a", 0.2)
    tourne(m, [(0, 214), (12, 216), (7, 228), (7, 276), (14, 283), (14, 293), (7, 300), (7, 396), (0, 398)], 318, or_)
    boule(m, 318, 408, 0, 13, or_)
    for i in range(6):
        a = i / 6 * TAU
        boule(m, 318 + 14 * math.cos(a), 288, 14 * math.sin(a), 3.6, mat("#8a2fe0", 0.1, 0, 0.3, coat=1))
    # Quatre griffes tiennent le cristal.
    for i in range(4):
        a = i / 4 * TAU + math.pi / 4
        at = lambda r, y: (318 + r * math.cos(a), y, r * math.sin(a))
        tube(m, [at(6, 222), at(34, 214), at(54, 184), at(52, 146), at(38, 116)], 7, or_, (1.2, 1.2, 1, 0.7, 0.15))
    cristal = Noeud((318, 130, 0), m)
    rang = lambda r, y, q: [(318 + r * math.cos((i + q) / 6 * TAU), y, r * math.sin((i + q) / 6 * TAU)) for i in range(6)]
    v = [(318, 60, 0)] + rang(27, 98, 0) + rang(33, 132, 0.5) + [(318, 194, 0)]
    f = [(0, 1 + (i + 1) % 6, 1 + i) for i in range(6)] + [(1 + i, 1 + (i + 1) % 6, 7 + i) for i in range(6)] + [(7 + i, 1 + (i + 1) % 6, 7 + (i + 1) % 6) for i in range(6)] + [(13, 7 + i, 7 + (i + 1) % 6) for i in range(6)]
    maille(cristal, v, f, mat("#9b4bf0", 0.08, 0, 0.35, coat=1), False)
    lueur = halo(p, 318, 132, 84, "#c98bff", 0.45)
    eclat = Eclats(p, [(380, 88, 18), (256, 82, 15), (388, 160, 12), (250, 160, 10)])

    def anime(k):
        m.tour = 20 * onde(k)
        cristal.pose(tour=120 * k, dy=4 * onde(k))
        lueur.scale = (0.84 + 0.08 * onde(k, 2),) * 3
        eclat.anime(k)
    return 8, (318, 344), 0.94, anime


def galaxie(m, p):
    x, y = MAIN
    disque = Noeud((x, y, 0), m)
    rnd = random.Random(7)
    grains = {c: ([], []) for c in ("#8a5bff", "#ff7ad9", "#6fe3ff", "#ffffff", "#ffd9a0")}
    for i in range(900):
        bras_ = i % 2
        r = 12 + 88 * rnd.random() ** 0.75
        a = bras_ * math.pi + r / 26 + rnd.gauss(0, 0.26 + 6 / r)
        c = "#ffd9a0" if r < 24 else rnd.choice(("#ffffff", "#ff7ad9", "#ff7ad9", "#8a5bff") if r < 58 else ("#6fe3ff", "#8a5bff", "#8a5bff", "#ffffff"))
        q = rnd.uniform(0.7, 2.0) * (1.5 if rnd.random() < 0.06 else 1)
        v, f = grains[c]
        b, cx, cy, cz = len(v), x + r * math.cos(a), y + rnd.gauss(0, 3), r * math.sin(a)
        v += [(cx, cy - q, cz), (cx + q, cy, cz), (cx, cy, cz + q), (cx - q, cy, cz), (cx, cy, cz - q), (cx, cy + q, cz)]
        f += [(b, b + 1, b + 2), (b, b + 2, b + 3), (b, b + 3, b + 4), (b, b + 4, b + 1), (b + 5, b + 2, b + 1), (b + 5, b + 3, b + 2), (b + 5, b + 4, b + 3), (b + 5, b + 1, b + 4)]
    for c, (v, f) in grains.items():
        maille(disque, v, f, lum(c, 1.15), False)
    # Les nuages des bras : des halos couchés, qui tournent avec eux.
    for i in range(34):
        bras_, r = i % 2, 18 + 70 * (i // 2) / 16
        a = bras_ * math.pi + r / 26
        h = halo(disque, x + r * math.cos(a), y, 27 - r * 0.1, "#b23fe0" if r < 40 else "#7a4bff" if r < 66 else "#2f8fe0", 0.62, r * math.sin(a))
        h.rotation_euler = (math.pi / 2, 0, 0)
    fond = halo(m, x, y, 112, "#3a1fa0", 0.7, 0)
    fond.rotation_euler, fond.location = (math.pi / 2, 0, 0), vec(x, y + 4, 0)
    boule(m, x, y, 0, 15, lum("#fff6d8", 1.3), 12)
    coeur = halo(p, x, y, 40, "#ffd9a0", 0.85, 60)
    eclat = Eclats(p, [(x + 70, y - 52, 16), (x - 62, y - 44, 12), (x + 26, y + 60, 13)], "#ffe9a8", 90)

    def anime(k):
        m.avant, m.penche = 34, 0
        disque.pose(tour=180 * k)
        coeur.scale = (0.4 + 0.03 * onde(k, 2),) * 3
        eclat.anime(k)
    return 0, MAIN, 1.0, anime


def dragonnet(m, p):
    vert, clair, sombre, ventre, corne = mat("#22b592", 0.35, coat=0.4), mat("#35d6ae", 0.35, coat=0.4), mat("#0f7a64", 0.4), mat("#ffe2a0", 0.5), mat("#ffb52e", 0.35, coat=0.4)
    boule(m, 324, 350, 0, 36, vert, 42, 32)
    boule(m, 318, 356, 13, 26, ventre, 33, 24)
    for y in (340, 354, 368):
        tube(m, [(300, y, 35.5 - abs(y - 354) * 0.25), (318, y + 3, 38.6 - abs(y - 354) * 0.35), (336, y, 34 - abs(y - 354) * 0.25)], 1.3, mat("#d9a850"))
    for s in (-1, 1):
        boule(m, 322 + s * 22, 388, 14, 14, clair, 9, 18)
        boule(m, 322 + s * 31, 348, 22, 8, clair, 13, 9, s * -30)
    queue = tube(m, [(0, 0)] * 6, 13, vert, (1.3, 1.1, 0.9, 0.7, 0.5, 0.3))
    pointe = Noeud((414, 330, 0), m)
    decoupe(pointe, "M 398 334 L 414 304 L 430 334 L 414 328 Z", 8, corne, 0, 2)
    tete = Noeud((322, 318, 0), m)
    boule(tete, 320, 282, 4, 48, vert, 43, 42)
    boule(tete, 312, 300, 32, 30, clair, 19, 20)
    for x in (302, 318):
        boule(tete, x, 293, 51, 2.8, sombre)
    tube(tete, [(294, 306, 47), (306, 311, 50), (320, 311, 50), (334, 304, 45)], 1.8, mat("#0b4a3e"))
    yeux = []
    for x in (296, 342):
        n = Noeud((x, 272, 34), tete)
        boule(n, x, 272, 34, 15, mat(WHITE, 0.15, coat=1), 17, 12)
        boule(n, x - 2, 275, 43, 9, mat(INK, 0.1, coat=1), 11, 5.5)
        boule(n, x - 5, 269, 48.5, 3.2, lum(WHITE))
        yeux.append(n)
    for s, x in ((-1, 294), (1, 346)):
        tube(tete, [(x, 250, -4), (x + s * 10, 230, -8), (x + s * 8, 208, -8)], 8.5, corne, (1.2, 0.8, 0.05))
        boule(tete, x + s * 22, 268, -4, 15, sombre, 8, 5, s * -28)
    for x, y, z in ((320, 238, 8), (322, 240, -14), (322, 256, -34)):
        tourne(tete, [(0, y - 17), (8, y + 4), (0, y + 5)], x, corne, z, 16)
    ailes = []
    for s in (-1, 1):
        n = Noeud((324 + s * 20, 330, -22), m)
        x = lambda v: 324 + s * (v - 324)
        d = path("M 344 334 C 352 284 384 244 432 236 C 420 250 420 266 428 280 C 410 278 402 290 404 304 C 386 298 366 316 350 342 Z")
        d = [x(v) if i % 2 == 0 else v for i, v in enumerate(d)]
        decoupe(n, d, 5, sombre, -22, 2)
        decoupe(n, move(d, 0, (x(376), 290), size=0.82), 9, clair, -22, 2)
        ailes.append((n, s))
    feu = Noeud((290, 306, 50), tete)
    flamme = Feu(feu, 290, 306, 46, 50)

    def anime(k):
        m.tour = -16 + 12 * onde(k)
        w = 14 * onde(k, 1, 0.2)
        pts = [(344, 376, -10), (376, 392, -14), (406, 388, -8), (422, 366 + w * 0.4, 0), (420 + w * 0.5, 346 + w * 0.6, 4), (412 + w, 328 + w * 0.5, 4)]
        retube(queue, m, pts, (1.3, 1.1, 0.9, 0.7, 0.5, 0.3))
        pointe.pose(dx=w - 2, dy=w * 0.5, dz=4, penche=w * 1.5)
        for n, s in ailes:
            n.pose(tour=s * (10 + 38 * onde(k, 2)), penche=s * 7 * onde(k, 2, 0.1))
        tete.pose(penche=4 * onde(k), dy=2.5 * onde(k, 2))
        for n in yeux:
            n.pose(haut=0.12 if 0.44 < k < 0.5 else 1)
        # Il souffle une petite flamme, puis reprend son air.
        f = max(0, math.sin(TAU * k - 0.4))
        feu.pose(penche=-112, taille=0.01 + f)
        flamme.anime(k)
    return 0, (296, 312), 0.84, anime


def parapluie(m, p):
    tube(m, [(318, 84), (318, 200), (318, 396), (316, 414), (303, 420), (291, 412), (290, 398)], 5, mat("#6d4425", 0.45, coat=0.4))
    toile = Noeud((318, 80, 0), m)
    n, pas, rang = 8, 8, 10
    # Huit pans tendus : le bord se creuse entre deux baleines.
    for pan in range(n):
        v, f = [], []
        for j in range(rang + 1):
            u = j / rang
            for i in range(pas + 1):
                a = (pan + i / pas) / n * TAU
                creux = math.sin(i / pas * math.pi)
                r = 114 * math.sin(u * 1.45) / math.sin(1.45) * (1 - 0.09 * creux * u)
                y = 80 + 92 * (1 - math.cos(u * 1.45)) / (1 - math.cos(1.45)) - 9 * creux * u ** 3
                v.append((318 + r * math.cos(a), y, r * math.sin(a)))
        for j in range(rang):
            f += [(j * (pas + 1) + i, j * (pas + 1) + i + 1, (j + 1) * (pas + 1) + i + 1, (j + 1) * (pas + 1) + i) for i in range(pas)]
        o = maille(toile, v, f, mat("#d8323f" if pan % 2 else "#fff0e2", 0.5, coat=0.2))
        ep = o.modifiers.new("e", "SOLIDIFY")
        ep.thickness = 0.02
    tourne(toile, [(0, 58), (3.5, 60), (6, 80), (0, 84)], 318, mat("#23262f"))
    for i in range(n):
        a = i / n * TAU
        boule(toile, 318 + 114 * math.cos(a), 172, 114 * math.sin(a), 3.6, metal(GOLD))
        tube(toile, [(318, 120, 0), (318 + 74 * math.cos(a), 118, 74 * math.sin(a))], 1.3, metal("#a9b0c0"))

    def anime(k):
        m.tour = 0
        m.avant = 6
        toile.pose(tour=90 * k)
    return 10, (318, 344), 0.86, anime


def canne(m, p):
    tube(m, [(316, 410), (315, 330), (313, 240), (307, 170), (296, 104)], 5, mat("#a97345", 0.4, coat=0.6), (1.2, 1, 0.8, 0.55, 0.3))
    tourne(m, [(0, 350), (9, 351), (10, 404), (8, 411), (0, 412)], 316, mat("#d9a066", 0.7))
    for y, x in ((300, 315), (230, 312.5), (160, 305)):
        tore(m, x, y, 0, 5, 1.6, metal("#c3cad9"), True)
    pave(m, 316, 332, 16, 8, 8, metal("#6f788c"), 0, 2)
    moulinet = Noeud((336, 336, 0), m)
    tourne_z(moulinet, 336, 336, [(16, -9), (16, 9), (10, 11), (0, 11)], metal("#5b6276", 0.3))
    tourne_z(moulinet, 336, 336, [(9, 9), (9, 13), (0, 13)], metal("#ffc53a", 0.25))
    tube(moulinet, [(336, 336, 13), (352, 336, 15)], 2.6, metal("#c3cad9"))
    boule(moulinet, 353, 336, 18, 5, mat("#e0365a", 0.3))
    fil = tube(m, [(0, 0)] * 6, 1.3, mat("#eef0f6", 0.6))
    bouchon = Noeud((398, 200, 0), m)
    tourne(bouchon, [(0, 186), (5, 188), (11, 200)], 398, mat("#e0323c", 0.25, coat=1), n=28)
    tourne(bouchon, [(11, 200), (8, 209), (0, 213)], 398, mat(WHITE, 0.25, coat=1), n=28)
    poisson = Noeud((398, 222, 0), m)
    boule(poisson, 398, 246, 0, 13, mat("#3f9fe0", 0.25, coat=0.8), 24, 9)
    boule(poisson, 394, 246, 1, 9, mat("#bfe6ff", 0.3), 20, 9)
    queue = Noeud((398, 268, 0), poisson)
    decoupe(queue, "M 398 264 L 384 288 C 394 284 402 284 412 288 Z", 5, mat("#2a6fb8", 0.3), 0, 1.8)
    decoupe(poisson, "M 408 238 L 422 248 L 409 256 Z", 4, mat("#2a6fb8", 0.3), 0, 1.4)
    for s in (-1, 1):
        boule(poisson, 393, 233, s * 8.4, 3.2, mat(WHITE, 0.2))
        boule(poisson, 393, 233, s * 10.8, 1.8, mat(INK, 0.1))
    gouttes = []
    for i, x in enumerate((390, 406, 398)):
        n = Noeud((x, 290, 0), m)
        boule(n, x, 290, 0, 3, mat("#9fdcff", 0.05, 0, 0.4, coat=1), 4.4)
        gouttes.append((n, i / 3))

    def anime(k):
        m.tour = 14 * onde(k)
        moulinet.pose(penche=360 * k)
        s = 8 * onde(k, 1, 0.15)
        retube(fil, m, [(296, 104), (326, 94), (358, 100), (386, 132), (397 + s * 0.6, 166), (398 + s, 188)])
        bouchon.pose(dx=s, dy=2 * onde(k, 2), penche=-s * 1.5)
        poisson.pose(dx=s * 1.2, dy=-6, tour=26 * onde(k, 3), penche=-s * 2 + 14 * onde(k, 3))
        queue.pose(tour=44 * onde(k, 3, -0.2))
        for n, q in gouttes:
            f = (k + q) % 1
            n.pose(dx=s, dy=54 * f * f - 8, taille=1 - f)
    return 24, (316, 372), 0.92, anime


def livre(m, p):
    cx, cy = 318, 322
    for s in (-1, 1):
        n = Noeud((cx, cy, 0), m)
        pave(n, cx if s > 0 else cx - 88, 262, 88, 122, 5, mat("#6a35a0", 0.4, coat=0.4), -4, 2)
        n.pose(tour=s * -14)

    # Une page courbée : `ouverture` va de 0 (à droite) à 1 (à gauche).
    def feuille(ouverture, creux):
        v, a = [], math.pi * (0.06 + 0.88 * ouverture)
        x, z = 0.0, 1.0
        cols = [(x, z)]
        for i in range(12):
            b = a + creux * math.sin(i / 11 * math.pi) * math.sin(ouverture * math.pi) + (0.55 * math.exp(-i / 2.2)) * (1 if ouverture < 0.5 else -1)
            x += 6.8 * math.cos(b)
            z += 6.8 * math.sin(b)
            cols.append((x, max(z, 1.0)))
        for px, pz in cols:
            v += [(cx + px, 268, pz), (cx + px, 378, pz)]
        return v
    faces = [(i * 2, i * 2 + 1, i * 2 + 3, i * 2 + 2) for i in range(12)]
    papier = mat("#fff8ea", 0.8)
    for q in range(6):
        for ouv in (0.0 + q * 0.012, 1 - q * 0.012):
            maille(m, feuille(ouv, 0), faces, mat("#f3e6cc", 0.8) if q % 2 else papier)
    # Les lignes, posées sur les deux pages.
    base = {1: feuille(0.075, 0), -1: feuille(0.925, 0)}
    for s in (1, -1):
        for i, y in enumerate((286, 300, 314, 328, 342, 356)):
            if s > 0 and i in (2, 3, 4):
                continue
            pts = [(base[s][c * 2][0], y, base[s][c * 2][2] + 1.6) for c in range(3, 11 if i != 5 else 8)]
            tube(m, pts, 1.0, mat("#a89878", 0.9))
    decoupe(m, star(360, 328, 17, 0.45), 4, mat("#ffb52e", 0.3, 0, 0.3), 14, 1.4)
    tourne_page = maille(m, feuille(0.2, 0.5), faces, papier)
    tube(m, [(cx + 6, 262, 8), (cx + 5, 330, 9), (cx + 6, 386, 8), (cx + 10, 404, 6)], 3, mat("#d8323a", 0.5))
    eclat = Eclats(p, [(276, 250, 11), (318, 236, 14), (360, 250, 11)], "#ffe08a")

    def anime(k):
        m.avant, m.tour = -26, 10 * onde(k)
        f = min(1, k * 1.5)
        f = f * f * (3 - 2 * f)
        for vert, (x, y, z) in zip(tourne_page.data.vertices, feuille(0.075 + 0.85 * f, -0.75)):
            vert.co = vec(x - m.o[0], y - m.o[1], z + 2.4 - m.o[2])
        tourne_page.data.update()
        eclat.anime(k)
    return -6, (320, 372), 0.9, anime


def pizza(m, p):
    decoupe(m, "M 240 226 C 292 204 344 204 396 226 L 320 394 C 317 400 313 400 311 394 Z", 15, mat("#e8a845", 0.6), -5, 5)
    decoupe(m, "M 242 228 C 292 208 344 208 394 228 L 319 390 C 317 394 313 394 312 390 Z", 13, mat("#ffcb3f", 0.3, coat=0.5), 4, 5)
    tube(m, [(232, 222, 2), (262, 206, 3), (318, 196, 3), (374, 206, 3), (404, 222, 2)], 15, mat("#c9803a", 0.6), (0.85, 1, 1.05, 1, 0.85))
    for x, y, r in ((284, 254, 18), (344, 256, 17), (316, 308, 16)):
        tourne_z(m, x, y, [(r, 8), (r, 12.5), (r - 3, 14), (0, 13)], mat("#d9402c", 0.35, coat=0.5))
        for a in (0.4, 2.3, 4.4):
            boule(m, x + r * 0.5 * math.cos(a), y + r * 0.5 * math.sin(a), 13.4, 2.6, mat("#a8261c"), None, 1)
    for x, y, a in ((316, 236, 20), (296, 286, -40), (342, 290, 50), (315, 350, -10)):
        boule(m, x, y, 12, 9, mat("#3f8a3a", 0.45), 4.5, 2.5, a)
    fumees = [(tube(p, [(0, 0)] * 6, 4.4, voile("#eef1f8", 0.55)), i) for i in range(3)]
    for f, _ in fumees:
        f.visible_shadow = False

    def anime(k):
        m.tour = 34 * onde(k)
        for o, i in fumees:
            f = (k + i / 3) % 1
            x, y = 318 + (i - 1) * 34, 190 - 26 * f
            retube(o, p, [(x + 6 * math.sin(TAU * (j / 5 + f)), y - j * 7, 0) for j in range(6)], [math.sin(f * math.pi) * w for w in (0.2, 0.8, 1, 0.9, 0.6, 0.15)])
    return 14, (316, 376), 0.94, anime


def glace(m, p):
    cone = [(0, 414), (4, 410), (44, 270), (44, 264), (36, 262), (0, 262)][::-1]
    tourne(m, cone, 318, mat("#d99a48", 0.6))
    # Le quadrillage de la gaufre : des spirales dans les deux sens.
    for s in (-1, 1):
        for i in range(9):
            pts = []
            for j in range(12):
                y = 270 + j * 11.5
                r = max(3, 4 + (410 - y) * 0.286) + 0.6
                a = i / 9 * TAU + s * j * 0.16
                pts.append((318 + r * math.cos(a), y, r * math.sin(a)))
            tube(m, pts, 1.7, mat("#a8692a", 0.6))
    tore(m, 318, 268, 0, 43, 4.5, mat("#c98a3a", 0.6), True)
    boules = []
    for x, y, z, r, c in ((292, 238, 6, 37, "#ff8fb0"), (345, 238, 2, 37, "#8fe0c6"), (318, 192, 4, 40, "#ffeebc")):
        o = boule(m, x, y, z, r, mat(c, 0.45, coat=0.25), r * 0.95)
        t = bpy.data.textures.new("b", "CLOUDS")
        t.noise_scale = 0.12
        d = o.modifiers.new("d", "DISPLACE")
        d.texture, d.strength = t, 0.035
        boules.append(o)
        tore(m, x, y + r * 0.62, z, r * 0.78, 5.5, mat(c, 0.45, coat=0.25), True)
    rnd = random.Random(3)
    for i in range(22):
        a, b = rnd.uniform(0, TAU), rnd.uniform(0.35, 1.45)
        q = 40.5
        at = (318 + q * math.sin(b) * math.cos(a), 192 - q * 0.95 * math.cos(b), 4 + q * math.sin(b) * math.sin(a))
        t = rnd.uniform(0, TAU)
        tube(m, [at, (at[0] + 6 * math.cos(t), at[1] + 5 * abs(math.sin(t)), at[2] + 3 * math.sin(t))], 2.1, mat(rnd.choice(("#ff6f91", "#5ad0ff", "#ffb52e", "#8a6cf0", "#7dd06a")), 0.3))
    cerise = Noeud((318, 156, 4), m)
    boule(cerise, 318, 145, 4, 14, mat("#d8202e", 0.08, coat=1))
    tube(cerise, [(318, 134, 4), (322, 120, 4), (334, 110, 4)], 1.8, mat("#4f8a4c"))
    goutte = tube(m, [(0, 0)] * 4, 6, mat("#ff8fb0", 0.3, coat=0.5))
    bout = Noeud((300, 262, 39), m)
    boule(bout, 300, 262, 39, 7, mat("#ff8fb0", 0.3, coat=0.5), 8.5)

    def anime(k):
        m.tour = 44 * onde(k)
        cerise.pose(penche=8 * onde(k, 2), haut=1 + 0.04 * onde(k, 2))
        h = 20 + 12 * onde(k, 1, 0.3)
        retube(goutte, m, [(300, 262, 39), (300, 262 + h * 0.5, 40 - h * 0.12), (300, 262 + h * 0.8, 40 - h * 0.22), (300, 262 + h, 40 - h * 0.28)], (1.2, 0.9, 0.9, 1))
        bout.pose(dy=h, dz=1 - h * 0.28)
    return 8, (318, 372), 0.94, anime


def lanterne(m, p):
    fer = mat("#363a47", 0.35, 0.5, coat=0.4)
    tube(m, [(284, 296), (284, 268), (300, 252), (320, 248), (340, 252), (356, 268), (356, 296)], 4.5, fer)
    tourne(m, [(0, 276), (8, 277), (12, 286), (34, 293), (46, 308), (42, 312), (0, 312)], 320, fer, n=48)
    tourne(m, [(0, 380), (42, 380), (47, 386), (47, 398), (40, 402), (0, 402)], 320, fer, n=48)
    tore(m, 320, 390, 0, 47, 2.5, metal("#ffc53a"), True)
    for i in range(6):
        a = i / 6 * TAU
        tube(m, [(320 + 40 * math.cos(a), 310, 40 * math.sin(a)), (320 + 40 * math.cos(a), 384, 40 * math.sin(a))], 3.2, fer)
    verre = tourne(m, [(37, 311), (37, 382)], 320, mat("#ffe0a0", 0.08, 0, 0.35, 0.22, 1), n=48, arrondi=False)
    verre.visible_shadow = False
    feu = Feu(p, 320, 381, 62, 0)
    fond = halo(p, 320, 346, 44, "#ffc45c", 0.8, -34)
    lueur = halo(p, 320, 348, 92, "#ffb52e", 0.42, -60)
    lucioles = Eclats(p, [(262, 330, 8), (382, 316, 9), (388, 372, 7), (256, 380, 8)], "#ffe08a")

    def anime(k):
        m.tour = 60 * k
        feu.anime(k)
        g = 1 + 0.06 * onde(k, 3) + 0.03 * onde(k, 5)
        lueur.scale, fond.scale = (0.92 * g,) * 3, (0.44 * g,) * 3
        lucioles.anime(k)
    return 0, (320, 262), 0.8, anime


def photo(m, p):
    pave(m, 252, 290, 142, 96, 44, mat("#2b2e3a", 0.4, coat=0.3), 0, 10)
    pave(m, 251, 314, 144, 48, 47, mat("#c98a4e", 0.65), 0, 5)
    decoupe(m, "M 292 292 L 302 272 L 346 272 L 356 292 Z", 34, mat("#5b6276", 0.35, coat=0.4), 0, 5)
    bouton = Noeud((272, 288, 0), m)
    tourne(bouton, [(0, 279), (9, 280), (9, 292), (0, 292)], 272, mat("#e0323c", 0.3, coat=0.6))
    tourne(m, [(0, 281), (12, 282), (12, 292), (0, 292)], 374, metal("#c3cad9"))
    objectif = Noeud((323, 338, 20), m)
    tourne_z(objectif, 323, 338, [(37, 20), (37, 34), (33, 37)], mat("#17181d", 0.35, coat=0.5))
    tourne_z(objectif, 323, 338, [(33, 34), (33, 46), (28, 49), (27, 49), (25, 44), (0, 44)], metal("#aab2c4", 0.2))
    tourne_z(objectif, 323, 338, [(24, 44.2), (24, 45), (0, 45)], mat("#101320", 0.3))
    boule(objectif, 323, 338, 43, 19, mat("#3f6fe0", 0.04, 0, 0.12, coat=1), 19, 9)
    boule(objectif, 316, 330, 50.4, 4.5, lum("#dce8ff"), 3.2, 1.6, -30)
    pave(m, 360, 296, 26, 15, 6, mat("#fff6d8", 0.2, 0, 0.6), 22, 3)
    n = Noeud((373, 303, 40), p)
    for o in (decoupe(n, star(373, 303, 52, 0.18, points=4), 1.5, lum(WHITE), 40, 0.5), decoupe(n, star(373, 303, 30, 0.2, 45, 4), 1.5, lum("#fff2c2"), 39, 0.5), halo(n, 373, 303, 62, "#fff6d8", 0.75, 36)):
        o.visible_shadow = False

    def anime(k):
        m.tour = 30 * onde(k)
        objectif.pose(dz=5 * onde(k, 1, 0.25))
        f = max(0, 1 - abs(k - 0.3) / 0.09)
        bouton.pose(dy=5 * max(0, 1 - abs(k - 0.24) / 0.08))
        n.pose(taille=f, penche=30 * k, dx=8 * onde(k))
    return -6, (276, 366), 0.92, anime


def pinceau(m, p):
    tourne(m, [(0, 250), (11, 251), (13, 290), (9, 380), (5, 402), (0, 405)], 316, mat("#ff6236", 0.25, coat=0.9))
    tourne(m, [(10, 212), (15, 214), (15, 250), (12, 257), (0, 257)], 316, metal("#cdd3e0", 0.2))
    for y in (224, 242):
        tore(m, 316, y, 0, 15, 1.7, metal("#9aa2b5"), True)
    poils = Noeud((316, 214, 0), m)
    tourne(poils, [(0, 176), (12, 181), (18, 192), (15, 206), (12, 216)], 316, mat("#6d4425", 0.7), n=40)
    bout = tourne(poils, [(0, 128), (4, 140), (13, 162), (19, 184), (18, 194), (0, 196)], 316, mat("#2fb8e0", 0.15, 0, 0.12, coat=1), n=40)
    bout.modifiers.new("s", "SUBSURF").render_levels = 1
    taches = []
    for i, (c, r) in enumerate((("#ff6f91", 9), ("#ffd34f", 7), ("#7dd06a", 8), ("#8a6cf0", 6))):
        n = Noeud((316, 176, 0), p)
        boule(n, 316 + 48, 176, 0, r, mat(c, 0.12, 0, 0.15, coat=1))
        taches.append((n, i / 4))

    def anime(k):
        m.tour, m.avant = 0, 7 * onde(k, 1, 0.25)
        poils.pose(penche=9 * onde(k, 2))
        for n, q in taches:
            a = (k + q) % 1
            n.pose(tour=360 * a, dy=14 * math.sin(TAU * a * 2), taille=1 + 0.12 * math.sin(TAU * a))
    return 22, (316, 350), 0.98, anime


def dedans(x, y, d):
    pts, out = [], False
    for i in range(2, len(d), 6):
        a = d[i - 2:i]
        for j in range(8):
            t, u = j / 8, 1 - j / 8
            pts.append([a[q] * u ** 3 + 3 * d[i + q] * u * u * t + 3 * d[i + 2 + q] * u * t * t + d[i + 4 + q] * t ** 3 for q in (0, 1)])
    for (x1, y1), (x2, y2) in zip(pts, pts[1:] + pts[:1]):
        if (y1 > y) != (y2 > y) and x < (x2 - x1) * (y - y1) / (y2 - y1) + x1:
            out = not out
    return out


def drapeau(m, p):
    tourne(m, [(0, 122), (5.5, 123), (6.5, 408), (0, 412)], 300, mat("#a0703c", 0.45, coat=0.4))
    boule(m, 300, 114, 0, 11, metal("#ffc53a", 0.18))
    tourne(m, [(9, 124), (9, 130), (0, 130)], 300, metal("#ffc53a", 0.2))
    logo = path("M 362 218 C 336 218 332 194 345 177 C 349 188 354 188 355 177 C 355 168 361 158 370 151 C 369 170 389 176 387 196 C 387 209 377 218 362 218 Z")
    nx, ny = 120, 96
    v = [(306 + 116 * i / nx, 134 + 94 * j / ny, 0) for j in range(ny + 1) for i in range(nx + 1)]
    f = [(j * (nx + 1) + i, j * (nx + 1) + i + 1, (j + 1) * (nx + 1) + i + 1, (j + 1) * (nx + 1) + i) for j in range(ny) for i in range(nx)]
    o = maille(m, v, f, mat(ORANGE, 0.6))
    o.data.materials.append(mat(CREAM, 0.6))
    for i, poly in enumerate(o.data.polygons):
        if dedans(306 + 116 * (i % nx + 0.5) / nx, 134 + 94 * (i // nx + 0.5) / ny, logo):
            poly.material_index = 1
    ep = o.modifiers.new("e", "SOLIDIFY")
    ep.thickness = 0.015

    def anime(k):
        m.tour = 16 * onde(k)
        for vert, (x, y, _) in zip(o.data.vertices, v):
            u = (x - 306) / 116
            q = TAU * (u * 1.15 + (y - 134) / 520 - 2 * k)
            vert.co = vec(x - 6 * u * u - m.o[0], y + u * 7 * math.sin(q + 0.8) + 5 * u - m.o[1], 21 * u ** 0.8 * math.sin(q))
        o.data.update()
    return 6, (300, 356), 0.92, anime


def bouclier(m, p):
    bord = "M 322 236 C 348 252 376 256 402 252 C 408 326 384 384 322 414 C 260 384 236 326 242 252 C 268 256 296 252 322 236 Z"
    dans = "M 322 250 C 346 264 368 268 390 266 C 392 324 372 372 322 398 C 272 372 252 324 254 266 C 276 268 298 264 322 250 Z"
    bois = decoupe(m, bord, 16, metal("#8d97ad", 0.25), 0, 6)
    decoupe(m, dans, 12, mat("#2f6fd0", 0.3, coat=0.7), 7, 5)
    decoupe(m, "M 322 252 L 322 396 C 274 371 254 324 256 268 C 278 269 299 265 322 252 Z", 13, mat("#5a9bf0", 0.3, coat=0.7), 7.5, 4)
    or_ = metal("#ffc53a", 0.2)
    decoupe(m, "M 312 257 L 332 257 L 332 391 L 322 397 L 312 391 Z", 12, or_, 11, 3)
    decoupe(m, "M 257 306 L 387 306 L 384 326 L 260 326 Z", 12, or_, 11, 3)
    boule(m, 322, 316, 14, 24, or_, 24, 13)
    boule(m, 322, 316, 24, 12, mat("#e0365a", 0.08, 0, 0.2, coat=1), 12, 9)
    for x, y in ((254, 262), (390, 262), (322, 404), (262, 344), (382, 344)):
        boule(m, x, y, 8, 5, metal("#e6eaf3", 0.15), 5, 4)
    eclat = Eclats(p, [(268, 272, 18), (380, 300, 15)], WHITE)

    def anime(k):
        m.tour, m.avant = 40 * onde(k), 5 * onde(k, 1, 0.25)
        eclat.anime(k)
    return 0, (322, 330), 1.0, anime


def potion(m, p):
    # Une panse ronde, puis un col.
    panse = [(57 * math.sin(a), 343 - 57 * math.cos(a)) for a in (0.3 + j / 22 * 2.5 for j in range(23))]
    prof = [(16, 240), (16.5, 262), (17, 280)] + panse + [(0, panse[-1][1])]
    verre = tourne(m, prof, 318, voile("#d4f1fb", 0.12, 0.75), n=56, arrondi=False)
    verre.visible_shadow = False
    tore(m, 318, 240, 0, 17, 4.5, mat("#d6f2fc", 0.05, 0, 0.1, 1, 1), True)
    tourne(m, [(0, 212), (14, 213), (15, 226), (12, 246), (0, 247)], 318, mat("#c98a4e", 0.8))
    niveau, n = 326, 40
    rayon = lambda y: math.sqrt(max(0, 54 ** 2 - (y - 343) ** 2)) if y < 395 else 0
    v, f = [(318, niveau, 0)], []
    rangs = [niveau, 334, 342, 352, 362, 372, 382, 390, 395, 397.5]
    for y in rangs:
        v += [(318 + rayon(y) * math.cos(i / n * TAU), y, rayon(y) * math.sin(i / n * TAU)) for i in range(n)]
    f += [(0, 1 + (i + 1) % n, 1 + i) for i in range(n)]
    for j in range(len(rangs) - 1):
        f += [(1 + j * n + i, 1 + j * n + (i + 1) % n, 1 + (j + 1) * n + (i + 1) % n, 1 + (j + 1) * n + i) for i in range(n)]
    jus = maille(m, v, f, mat("#8f1fd0", 0.2, 0, 0.45, color2="#ff8af0", axe=(-3.95, -3.2)))
    bulles = []
    rnd = random.Random(2)
    for i in range(9):
        a, r = rnd.uniform(0.3, 2.8), rnd.uniform(16, 38)
        x, z = 318 + r * math.cos(a), 26 + 22 * math.sin(a)
        b = Noeud((x, 380, z), m)
        boule(b, x, 380, z, rnd.uniform(3, 6), lum("#ffd0ff"))
        bulles.append((b, i / 9, x))
    vapeurs = []
    for i in range(4):
        b = Noeud((318, 204, 0), p)
        o = boule(b, 318, 204, 0, 8, voile("#e8a8ff", 0.35, 0.6))
        o.visible_shadow = False
        vapeurs.append((b, i / 4))
    boule(m, 288, 318, 41, 4.5, lum(WHITE), 13, 2.5, 28)

    def anime(k):
        m.tour = 24 * onde(k)
        # Le liquide reste à plat et clapote.
        w = 0.17 * onde(k, 1, 0.3)
        for vert, (x, y, z) in zip(jus.data.vertices, v):
            d = (x - 318) * w * max(0, 1 - (y - niveau) / 24)
            vert.co = vec(x - m.o[0], y + d - m.o[1], z)
        jus.data.update()
        for b, q, x in bulles:
            f = (k + q) % 1
            b.pose(dy=-50 * f, dx=4 * math.sin(TAU * f * 2), dz=12 * math.sin(f * math.pi), taille=math.sin(f * math.pi) ** 0.5)
        for b, q in vapeurs:
            f = (k + q) % 1
            b.pose(dy=-38 * f, dx=9 * math.sin(TAU * (f + q)), taille=math.sin(f * math.pi) * (0.6 + 0.6 * f))
    return 8, (318, 300), 0.94, anime


def foudre(m, p):
    d = "M 354 104 L 272 257 L 322 253 L 297 372 L 380 225 L 325 231 L 373 104 Z"
    decoupe(m, "M 350 90 L 256 267 L 306 263 L 274 412 L 398 213 L 340 219 L 390 90 Z", 18, mat("#1f7fe8", 0.25, 0, 0.35, coat=0.8), 0, 1.5)
    decoupe(m, d, 32, mat("#ffdc2e", 0.22, 0, 0.42, coat=0.9), 0, 2)
    lueur = halo(p, 326, 236, 120, "#5ab4ff", 0.32)
    arcs = [tube(p, [(0, 0)] * 7, 2.6, lum("#c4f0ff", 1.3)) for _ in range(3)]
    for a in arcs:
        a.data.splines[0].type = "POLY"
        a.visible_shadow = False
    eclat = Eclats(p, [(398, 150, 16), (252, 316, 13), (400, 262, 11)], WHITE)
    ancres = [((250, 170), (262, 236)), ((408, 268), (380, 344)), ((300, 108), (262, 176))]

    def anime(k):
        m.tour = 46 * onde(k)
        i = round(k * IMAGES)
        lueur.scale = (1.2 + 0.14 * onde(k, 4),) * 3
        for q, (o, (a, b)) in enumerate(zip(arcs, ancres)):
            rnd = random.Random(i * 12 // IMAGES * 10 + q)
            pts = [(a[0] + (b[0] - a[0]) * j / 6 + rnd.uniform(-9, 9), a[1] + (b[1] - a[1]) * j / 6 + rnd.uniform(-3, 3), 30) for j in range(7)]
            retube(o, p, pts, (0.2, 1, 1, 1, 1, 0.8, 0.2))
            o.hide_render = (i * 12 // IMAGES + q) % 3 == 0
        eclat.anime(k)
    return 14, (318, 340), 0.96, anime


def comete(m, p):
    x, y = 346, 318
    astre = Noeud((x, y, 0), m)
    o = boule(astre, x, y, 0, 32, mat("#bfeaff", 0.35, 0, 0.35, coat=0.6), n=48)
    rnd = random.Random(5)
    for i in range(16):
        a, b = i * 2.4, math.acos(1 - 2 * (i + 0.5) / 16)
        c = Noeud((x, y, 0), astre)
        r = rnd.uniform(4, 9)
        boule(c, x, y, 30.6, r, mat("#6fb4f0", 0.5, 0, 0.2), r, 2.4)
        tore(c, x, y, 31, r, 1.4, mat("#eafaff", 0.4, 0, 0.35))
        c.pose(tour=math.degrees(a), avant=math.degrees(b) - 90)
    # Trois voiles de lumière, de plus en plus longs, qui ondulent derrière elle.
    voiles = []
    for i, (long, large, c, al) in enumerate(((168, 33, "#2f6bff", 0.4), (128, 25, "#5fc0ff", 0.55), (84, 17, "#e4faff", 0.75))):
        v = []
        rangs, n = 20, 20
        for j in range(rangs + 1):
            u = j / rangs
            v += [(u, math.cos(q / n * TAU), math.sin(q / n * TAU)) for q in range(n)]
        f = [(j * n + q, j * n + (q + 1) % n, (j + 1) * n + (q + 1) % n, (j + 1) * n + q) for j in range(rangs) for q in range(n)]
        t = maille(m, [(x, y, 0)] * len(v), f, lum(c, 1, al))
        t.visible_shadow = False
        voiles.append((t, v, long, large, i))
    halo(p, x, y, 62, "#8fd8ff", 0.55, -60)
    grains = []
    for i in range(12):
        n = Noeud((x, y, 0), p)
        r = rnd.uniform(1.6, 3.4)
        boule(n, x, y, 10, r, lum(rnd.choice(("#ffe9a8", "#ffffff", "#9fe4ff"))), n=12)
        grains.append((n, i / 12, rnd.uniform(-26, 26)))
    eclat = Eclats(p, [(212, 278, 12), (266, 250, 10), (240, 348, 11), (372, 288, 16)], "#fff2c2")

    def anime(k):
        astre.pose(tour=360 * k, avant=20)
        for t, v, long, large, i in voiles:
            for vert, (u, c, s) in zip(t.data.vertices, v):
                r = large * (1 - u) ** 0.7 * (1 + 0.22 * u * math.sin(TAU * (u * 2 - 2 * k) + i)) * (1 + 0.16 * math.cos(3 * math.atan2(s, c) + TAU * k))
                vert.co = vec(x - u * long - m.o[0], y - u * u * 26 + 16 * u * math.sin(TAU * (u * 0.9 - k) + i * 0.9) + c * r - m.o[1], s * r - 6 + 5 * i)
            t.data.update()
        for n, q, h in grains:
            f = (k + q) % 1
            n.pose(dx=-20 - 140 * f, dy=h * (0.5 + f) - 20 * f * f, taille=math.sin(f * math.pi))
        eclat.anime(k)
    return 0, MAIN, 1.0, anime


OUTILS = {
    "Guimauve": guimauve, "Micro": micro, "Tasse": tasse, "Manette": manette, "Marteau": marteau, "Clé à molette": cle, "Baguette": baguette,
    "Guitare": guitare, "Épée": epee, "Ballon": ballon, "Trident": trident, "Faux": faux, "Sabre néon": sabre, "Sceptre": sceptre,
    "Galaxie": galaxie, "Dragonnet": dragonnet, "Parapluie": parapluie, "Canne à pêche": canne, "Livre": livre, "Pizza": pizza, "Glace": glace,
    "Lanterne": lanterne, "Appareil photo": photo, "Pinceau": pinceau, "Drapeau": drapeau, "Bouclier": bouclier, "Potion": potion,
    "Foudre": foudre, "Comète": comete,
}


# --- Rendu ----------------------------------------------------------------------------------

def rendre(nom, essai):
    """Les images d'un outil, en tableaux RGBA."""
    MATS.clear()
    s = scene(essai)
    m, p = Noeud(), Noeud()
    # `poignee` n'est connue qu'une fois l'outil construit : on construit, puis on pose.
    m.tour = m.penche = m.avant = 0
    penche, grip, taille, anime = OUTILS[nom](m, p)
    out = []
    pas = (0, 3, 6, 12, 18) if essai else range(IMAGES)
    with tempfile.TemporaryDirectory() as d:
        for i in pas:
            anime(i / IMAGES)
            tenu = Matrix.Translation(vec(*MAIN)) @ Matrix.Rotation(math.radians(penche), 4, "Y") @ Matrix.Scale(taille, 4)
            axe = Matrix.Rotation(math.radians(m.penche), 4, "Y") @ Matrix.Rotation(math.radians(m.avant), 4, "X") @ Matrix.Rotation(math.radians(m.tour), 4, "Z")
            m.e.matrix_local = tenu @ axe @ Matrix.Translation(-vec(*grip))
            p.e.matrix_local = tenu @ Matrix.Translation(-vec(*grip))
            s.render.filepath = f"{d}/{i}.png"
            bpy.ops.render.render(write_still=True)
            out.append(np.array(Image.open(s.render.filepath).convert("RGBA")))
    return out


def planche(images):
    """Rogne toutes les images au même cadre et les range en grille."""
    vu = np.max([im[:, :, 3] for im in images], axis=0) > 6
    ys, xs = np.where(vu)
    x0, x1, y0, y1 = max(0, xs.min() - 1), xs.max() + 2, max(0, ys.min() - 1), ys.max() + 2
    cases = [im[y0:y1, x0:x1] for im in images]
    h, w = cases[0].shape[:2]
    n = len(cases)
    cols = min((c for c in range(1, n + 1) if n % c == 0), key=lambda c: abs(c * w - n / c * h))
    tout = np.zeros((h * (n // cols), w * cols, 4), np.uint8)
    for i, one in enumerate(cases):
        y, x = divmod(i, cols)
        tout[y * h:(y + 1) * h, x * w:(x + 1) * w] = one
    # Le cadre dans le repère : x, y, largeur, hauteur.
    place = [round(CADRE[0] + x0 / FIN, 2), round(CADRE[1] + y0 / FIN, 2), round(w / FIN, 2), round(h / FIN, 2)]
    return Image.fromarray(tout), Image.fromarray(cases[0]), place, cols


def ranger_repos(unes):
    """Toutes les premières images sur une planche, à la moitié de leur taille."""
    petites = [im.resize((max(1, im.width // 2), max(1, im.height // 2)), Image.LANCZOS) for im in unes]
    large, x, y, rang, cases = 640, 2, 2, 0, []
    for i in sorted(range(len(petites)), key=lambda i: -petites[i].height):
        w, h = petites[i].size
        if x + w + 2 > large:
            x, y, rang = 2, y + rang + 4, 0
        cases.append((i, x, y, w, h))
        x, rang = x + w + 4, max(rang, h)
    haut = y + rang + 2
    tout = Image.new("RGBA", (large, haut))
    ou = {}
    for i, x, y, w, h in cases:
        tout.paste(petites[i], (x, y))
        ou[i] = [x, y, w, h]
    return tout, [ou[i] for i in range(len(petites))]


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    essai = "--essai" in sys.argv
    noms = [name for name, *_ in ACC.OUTILS]
    assert noms == list(OUTILS), "les outils ne sont plus dans l'ordre de gen-accessoires.py"
    SORTIE.mkdir(parents=True, exist_ok=True)
    plan = SORTIE / "plan.json"
    vieux = json.loads(plan.read_text()) if plan.exists() else {"outils": {}}
    if essai:
        dossier = Path(tempfile.gettempdir()) / "outils"
        dossier.mkdir(exist_ok=True)
        for nom in args or noms:
            images = rendre(nom, True)
            Image.fromarray(np.concatenate(images, axis=1)).save(dossier / f"{noms.index(nom) + 1}.png")
        return
    for nom in [] if "--repos" in sys.argv else args or noms:
        i = noms.index(nom) + 1
        tout, _, place, cols = planche(rendre(nom, False))
        tout.save(SORTIE / f"{i}.webp", quality=82, alpha_quality=90, method=6)
        # Relu à chaque fois : plusieurs rendus peuvent tourner côte à côte.
        vieux = json.loads(plan.read_text()) if plan.exists() else vieux
        vieux["outils"][nom] = {"place": place, "colonnes": cols, "images": IMAGES, "cadence": CADENCE}
        print(nom, tout.size, (SORTIE / f"{i}.webp").stat().st_size, flush=True)
        plan.write_text(json.dumps(vieux, ensure_ascii=False, indent=1) + "\n")
    if all((SORTIE / f"{i + 1}.webp").exists() for i in range(len(noms))):
        unes = []
        for i, nom in enumerate(noms):
            o, tout = vieux["outils"][nom], Image.open(SORTIE / f"{i + 1}.webp").convert("RGBA")
            unes.append(tout.crop((0, 0, tout.width // o["colonnes"], tout.height * o["colonnes"] // o["images"])))
        tout, cases = ranger_repos(unes)
        tout.save(SORTIE / "repos.webp", quality=88, alpha_quality=95, method=6)
        vieux["repos"] = {"taille": list(tout.size), "cases": cases}
        plan.write_text(json.dumps(vieux, ensure_ascii=False, indent=1) + "\n")


if __name__ == "__main__":
    main()

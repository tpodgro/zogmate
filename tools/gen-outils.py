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


def petale(noeud, x, y, z, r, h, a, m, ouvre=0.3, large=0.62, nu=8, nv=8):
    """Un pétale enroulé autour de l'axe vertical, le bord ourlé vers l'extérieur."""
    v = []
    for j in range(nv + 1):
        t = j / nv
        for i in range(nu + 1):
            u = 2 * i / nu - 1
            q = r * (0.22 + 0.78 * math.sin(min(1, t * 1.25) * math.pi / 2)) + ouvre * r * t ** 3
            haut = h * (t * (1 - 0.2 * u * u) - ouvre * 0.4 * t ** 4)
            b = a + u * large * (0.7 + 0.3 * math.sin(t * math.pi))
            v.append((x + q * math.cos(b), y - haut, z + q * math.sin(b)))
    n = nu + 1
    f = [(j * n + i, j * n + i + 1, (j + 1) * n + i + 1, (j + 1) * n + i) for j in range(nv) for i in range(nu)]
    o = maille(noeud, v, f, m)
    e = o.modifiers.new("e", "SOLIDIFY")
    e.thickness = max(0.012, r * 0.0007)
    return o


def rose3d(noeud, x, y, z, r, clair, sombre, vert="#3f9a4a"):
    """Une rose épanouie, posée sur son calice en (x, y, z)."""
    for rang, (n, q, h, ouvre) in enumerate(((3, 0.3, 1.18, 0.05), (4, 0.52, 1.14, 0.2), (5, 0.76, 1.04, 0.42), (6, 0.98, 0.86, 0.62))):
        for i in range(n):
            petale(noeud, x, y, z, r * q, r * h, i / n * TAU + rang * 0.7, mat(clair if rang > 1 else sombre, 0.5, coat=0.25), ouvre, 3.6 / n)
    boule(noeud, x, y - r * 0.5, z, r * 0.24, mat(sombre, 0.5), r * 0.5)
    boule(noeud, x, y + r * 0.02, z, r * 0.42, mat(vert, 0.55), r * 0.24)


def feuille(noeud, x, y, z, long, m, turn=0, prof=3):
    d = f"M 0 0 C {long * 0.3} {-long * 0.34} {long * 0.74} {-long * 0.3} {long} 0 C {long * 0.74} {long * 0.22} {long * 0.3} {long * 0.28} 0 0 Z"
    return decoupe(noeud, move(path(d), turn, (0, 0), (x, y)), prof, m, z, 1.2)


def bouquet(m, p):
    vert, tige = mat("#4fa85a", 0.55), mat("#3b8a48", 0.6)
    for i in range(9):
        a = i / 9 * TAU
        tube(m, [(318 + 30 * math.cos(a), 236, 24 * math.sin(a)), (318 + 6 * math.cos(a), 330, 6 * math.sin(a)), (318 - 16 * math.cos(a), 398, -14 * math.sin(a))], 3.4, tige)
    fleurs = []
    for i, (x, y, z, r, clair, sombre) in enumerate((
            (318, 178, -20, 33, "#ff9cc6", "#e85a96"), (272, 196, -10, 31, "#fff1f4", "#ffc2d6"), (364, 196, -10, 31, "#c9a4ff", "#8d5be0"),
            (290, 222, 26, 34, "#ff5c86", "#c81f52"), (346, 222, 26, 34, "#ffd9e6", "#ff94b8"))):
        n = Noeud((x, y + 30, z), m)
        rose3d(n, x, y, z, r, clair, sombre)
        n.pose(avant=42, penche=(x - 318) * 0.35)
        fleurs.append((n, x, i))
    for i, (x, y, z, a) in enumerate(((262, 226, 18, 200), (374, 226, 18, -20), (300, 168, -34, 245), (340, 164, -34, 292), (316, 248, 46, 95))):
        feuille(m, x, y, z, 40, vert, a)
    for i, (x, y, z) in enumerate(((248, 178, 8), (392, 176, 8), (296, 148, -10), (346, 146, -10), (318, 196, 44), (262, 160, -24), (376, 156, -24))):
        tube(m, [(318, 240, 0), ((x + 318) / 2, (y + 236) / 2, z * 0.7), (x, y, z)], 1.4, tige)
        for j in range(5):
            b = j / 5 * TAU
            boule(m, x + 6 * math.cos(b), y + 6 * math.sin(b), z, 4.6, mat(WHITE, 0.5), n=12)
        boule(m, x, y, z + 3, 3.6, mat("#ffd23f", 0.5), n=12)
    # Le papier du bouquet, plissé, et son ruban.
    n, v = 60, []
    for r, y in ((66, 236), (44, 276), (17, 326), (15, 336), (30, 376)):
        for i in range(n):
            a = i / n * TAU
            q = r * (1 + 0.07 * math.cos(a * 10))
            v.append((318 + q * math.cos(a), y + (8 * math.cos(a * 5) if r == 66 else 0), q * 0.82 * math.sin(a)))
    f = [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for j in range(4) for i in range(n)]
    o = maille(m, v, f, mat("#ffe3ee", 0.6))
    o.modifiers.new("e", "SOLIDIFY").thickness = 0.02
    satin = mat("#ff4f8f", 0.25, coat=0.6)
    tore(m, 318, 331, 0, 17, 5, satin, True)
    noeud = Noeud((318, 330, 20), m)
    for s in (-1, 1):
        decoupe(noeud, path(f"M 318 330 C {318 + s * 16} 308 {318 + s * 38} 306 {318 + s * 38} 326 C {318 + s * 38} 344 {318 + s * 16} 346 318 330 Z"), 9, satin, 20, 3.5)
        decoupe(noeud, path(f"M 318 330 L {318 + s * 22} 372 L {318 + s * 12} 366 L {318 + s * 4} 376 Z"), 4, satin, 17, 1.5)
    boule(noeud, 318, 330, 24, 7, satin)
    petales = []
    for i in range(5):
        q = Noeud((318, 200, 50), p)
        o = decoupe(q, "M 318 190 C 328 192 330 204 318 210 C 306 204 308 192 318 190 Z", 2, mat(("#ff9cc6", "#ffd9e6", "#ff5c86")[i % 3], 0.5), 50, 0.8)
        o.visible_shadow = False
        petales.append((q, i / 5, (-64, 58, -30, 74, 20)[i]))
    eclat = Eclats(p, [(250, 140, 13), (392, 150, 15), (322, 118, 12)], "#fff2f8", 80)

    def anime(k):
        m.tour = 30 * onde(k)
        for n, x, i in fleurs:
            n.pose(avant=42 + 3 * onde(k, 2, i / 5), penche=(x - 318) * 0.35 + 4 * onde(k, 1, i / 5), taille=1 + 0.03 * onde(k, 2, i / 5))
        noeud.pose(penche=5 * onde(k, 2))
        for q, d, x in petales:
            f = (k + d) % 1
            q.pose(dx=x * (0.5 + f * 0.7) + 10 * math.sin(TAU * (f * 1.0 + d)), dy=-40 + 190 * f, penche=300 * f, tour=360 * f, taille=math.sin(f * math.pi) ** 0.6)
        eclat.anime(k)
    return 24, (318, 344), 0.86, anime


def miroir_main(m, p):
    rose_, or_ = mat("#ff8fbd", 0.3, coat=0.8), metal("#ffc94a", 0.2)
    tourne(m, [(0, 272), (9, 274), (13, 284), (9, 300), (12, 340), (9, 382), (13, 392), (9, 402), (0, 404)], 318, rose_)
    for y in (286, 388):
        tore(m, 318, y, 0, 12, 3.4, or_, True)
    boule(m, 318, 410, 0, 9, or_)
    decoupe(m, oval(318, 192, 74, 82), 22, rose_, 0, 9)
    tourne_z_ovale = [(318 + 66 * math.cos(i / 40 * TAU), 192 + 74 * math.sin(i / 40 * TAU)) for i in range(40)]
    for i, (x, y) in enumerate(tourne_z_ovale[::2]):
        boule(m, x, y, 11, 4.4, mat("#fff3e6", 0.15, coat=1), n=16)
    decoupe(m, oval(318, 192, 59, 67), 6, or_, 11, 2.5)
    decoupe(m, oval(318, 192, 54, 62), 4, mat("#6fb4ea", 0.12, 0, 0.22, coat=0.25), 14, 1)
    # Un reflet qui balaie la glace, coupé à ses bords.
    reflets = []
    for large, al in ((15, 0.75), (5, 0.6)):
        o = maille(m, [(318, 192, 17)] * 26, [(i, i + 1, i + 14, i + 13) for i in range(12)], lum(WHITE, 1, al), False)
        o.visible_shadow = False
        reflets.append((o, large))
    # La couronne du miroir : un cœur entre deux volutes.
    for s in (-1, 1):
        tube(m, [(318 + s * 8, 116, 4), (318 + s * 26, 100, 4), (318 + s * 42, 108, 4), (318 + s * 36, 122, 4), (318 + s * 28, 116, 4)], 4.4, or_, (1.2, 1.1, 0.9, 0.7, 0.5))
    coeur = Noeud((318, 102, 8), m)
    decoupe(coeur, heart(318, 104, 24), 14, mat("#e8266a", 0.08, 0, 0.18, coat=1), 8, 5)
    boule(coeur, 310, 97, 15.5, 3.6, lum(WHITE), 2.6, 1.2, -30)
    eclat = Eclats(p, [(252, 132, 16), (392, 170, 17), (264, 252, 12), (372, 104, 13)], WHITE, 80)

    def anime(k):
        m.tour = 26 * onde(k)
        coeur.pose(taille=1 + 0.09 * max(0, onde(k, 2)))
        c = -130 + 260 * min(1, k * 1.6)
        for i, (o, large) in enumerate(reflets):
            pts = []
            for bord in (0, 1):
                d = c + i * 20 + bord * large
                # La bande x + y/2 = d, bornée par l'ovale.
                a_, b_, e_ = 1 / 54 ** 2, 1 / 62 ** 2, 0.45
                A, B, C = a_ * e_ * e_ + b_, -2 * a_ * d * e_, a_ * d * d - 0.96
                disc = B * B - 4 * A * C
                y0, y1 = ((-B - math.sqrt(disc)) / 2 / A, (-B + math.sqrt(disc)) / 2 / A) if disc > 0 else (0, 0)
                bon = disc > 0
                pts += [(318 + (d - e_ * (y0 + (y1 - y0) * j / 12)) if bon else 318 + max(-53, min(53, d)), 192 + (y0 + (y1 - y0) * j / 12) if bon else 192, 17) for j in range(13)]
            for vert, (x, y, z) in zip(o.data.vertices, pts):
                vert.co = vec(x - m.o[0], y - m.o[1], z)
            o.data.update()
        eclat.anime(k)
    return 12, (318, 344), 0.94, anime


def sac(m, p):
    cuir, bord, or_ = mat("#ff6fa3", 0.32, coat=0.7), mat("#d93a78", 0.35, coat=0.5), metal("#ffcf52", 0.18)
    corps = "M 262 318 C 262 306 270 300 282 300 L 372 300 C 384 300 392 306 392 318 L 402 390 C 404 406 396 414 382 414 L 272 414 C 258 414 250 406 252 390 Z"
    decoupe(m, corps, 50, cuir, 0, 13)
    # Le matelassé : des coutures en losange sur le devant.
    for x in range(-3, 4):
        for s in (-1, 1):
            a, b = (327 + x * 24 - s * 24, 354), (327 + x * 24 + s * 24, 410)
            pts = [(a[0] + (b[0] - a[0]) * j / 6, a[1] + (b[1] - a[1]) * j / 6) for j in range(7)]
            pts = [(u, w, 25.4) for u, w in pts if 262 + (400 - w) * 0.1 < u < 392 - (400 - w) * 0.1 and w < 407]
            if len(pts) > 1:
                tube(m, pts, 1.5, bord)
    decoupe(m, "M 258 306 C 262 296 270 293 282 293 L 372 293 C 384 293 392 296 396 306 L 398 334 C 380 364 350 368 327 368 C 304 368 274 364 256 334 Z", 58, bord, 0, 9)
    decoupe(m, "M 264 306 C 268 300 274 298 284 298 L 370 298 C 380 298 386 300 390 306 L 392 332 C 376 358 348 362 327 362 C 306 362 278 358 262 332 Z", 63, cuir, 0, 7)
    fermoir = Noeud((327, 356, 33), m)
    decoupe(fermoir, heart(327, 358, 34), 11, or_, 33, 4)
    decoupe(fermoir, heart(327, 357, 18), 6, mat("#fff0f6", 0.1, 0, 0.2, coat=1), 39, 2)
    anses = []
    for z in (-14, 14):
        n = Noeud((327, 298, z), m)
        tube(n, [(284, 298, z), (282, 272, z), (298, 252, z), (327, 248, z), (356, 252, z), (372, 272, z), (370, 298, z)], 5.6, bord)
        for x in (284, 370):
            tore(n, x, 298, z + (8 if z > 0 else -8), 8, 2.8, or_)
        anses.append(n)
    pompon = Noeud((392, 312, 26), m)
    tube(pompon, [(392, 312, 26), (396, 324, 30), (398, 336, 32)], 1.6, or_)
    o = boule(pompon, 399, 350, 34, 16, mat("#fff4fa", 0.9))
    t = bpy.data.textures.new("b", "CLOUDS")
    t.noise_scale = 0.05
    d = o.modifiers.new("d", "DISPLACE")
    d.texture, d.strength = t, 0.09
    eclat = Eclats(p, [(268, 318, 13), (388, 396, 14), (262, 396, 11), (346, 344, 12)], WHITE, 90)

    def anime(k):
        m.tour = 28 * onde(k)
        for i, n in enumerate(anses):
            n.pose(avant=4 * onde(k, 2, i * 0.5))
        fermoir.pose(taille=1 + 0.05 * onde(k, 2))
        pompon.pose(penche=16 * onde(k, 2, 0.1), avant=8 * onde(k, 1))
        eclat.anime(k)
    return 0, (327, 257), 0.74, anime


def rouge(m, p):
    noir, or_ = mat("#2a2130", 0.18, coat=1), metal("#ffcf5a", 0.16)
    tourne(m, [(0, 410), (29, 410), (31, 404), (31, 322), (0, 322)][::-1], 318, noir, n=48)
    tore(m, 318, 396, 0, 31, 2.6, or_, True)
    decoupe(m, heart(318, 362, 24), 7, or_, 30, 2)
    tourne(m, [(0, 296), (25, 296), (26, 300), (26, 326), (0, 326)], 318, or_, n=48)
    for y in (304, 312):
        tore(m, 318, y, 0, 26, 1.5, metal("#c98a1a", 0.3), True)
    baton = Noeud((318, 300, 0), m)
    tourne(baton, [(0, 262), (22, 262), (23, 266), (23, 340), (0, 340)], 318, or_, n=48)
    # Le bâton, taillé en biseau.
    n, v = 40, []
    rangs = [(20, 0), (20, 0.5), (19, 0.8), (16.5, 0.93), (11, 0.99), (0.4, 1)]
    for r, t in rangs:
        for i in range(n):
            a = i / n * TAU
            x, z = r * math.cos(a), r * math.sin(a)
            haut = 172 + 0.95 * (x + 20) + 0.2 * (z + 20)
            v.append((318 + x, 270 + (haut - 270) * t, z))
    f = [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for j in range(len(rangs) - 1) for i in range(n)]
    maille(baton, v, f, mat("#f01f5a", 0.16, coat=0.9))
    boule(baton, 306, 226, 18.4, 2.8, lum("#ffd0de"), 22, 1.4)
    coeurs = []
    for i in range(4):
        q = Noeud((318, 160, 40), p)
        o = decoupe(q, heart(318, 160, 24), 7, mat(("#ff3f78", "#ff9cc0")[i % 2], 0.2, 0, 0.35, coat=0.8), 40, 3)
        o.visible_shadow = False
        coeurs.append((q, i / 4, (-52, 48, -26, 66)[i]))
    eclat = Eclats(p, [(270, 200, 13), (372, 262, 14), (276, 300, 11)], WHITE, 80)

    def anime(k):
        m.tour = 40 * onde(k)
        baton.pose(dy=26 - 26 * math.cos(TAU * k), tour=180 * (0.5 - 0.5 * math.cos(TAU * k)) * 0.25)
        for q, d, x in coeurs:
            f = (k + d) % 1
            q.pose(dx=x + 9 * math.sin(TAU * f + d * 9), dy=50 - 96 * f, taille=math.sin(f * math.pi) ** 0.7 * (0.6 + 0.4 * d), penche=14 * math.sin(TAU * f))
        eclat.anime(k)
    return 12, (318, 366), 0.98, anime


def eventail(m, p):
    x, y, N = 318, 356, 13
    bois, or_ = mat("#fff0dc", 0.35, coat=0.5), metal("#ffcf5a", 0.2)
    lames = []
    for i in range(N):
        n = Noeud((x, y, 0), m)
        z = (i - N / 2) * 1.1
        decoupe(n, f"M {x - 4} {y + 14} C {x - 4} {y + 20} {x + 4} {y + 20} {x + 4} {y + 14} L {x + 5} {y - 96} L {x - 5} {y - 96} Z", 2.4, bois if 0 < i < N - 1 else or_, z, 0.9)
        lames.append(n)
    tourne_z(m, x, y, [(7, -10), (7, 11), (4, 13), (0, 13)], or_)
    # La toile : deux plis par lame, du clair au foncé, et son liseré.
    plis, rangs = (N - 1) * 2, ((86, 0), (118, 0.35), (150, 0.7), (176, 1))
    f = [(j * (plis + 1) + i, j * (plis + 1) + i + 1, (j + 1) * (plis + 1) + i + 1, (j + 1) * (plis + 1) + i) for j in range(3) for i in range(plis)]
    toiles = []
    for c, bas, haut in (("#ff4f8f", 84, 120), ("#ff86b4", 120, 152), ("#ffc2da", 152, 172), ("#ffdf8a", 172, 178)):
        o = maille(m, [(x, y, 0)] * (2 * (plis + 1)), [(i, i + 1, plis + 2 + i, plis + 1 + i) for i in range(plis)], mat(c, 0.5, coat=0.2), False)
        o.modifiers.new("e", "SOLIDIFY").thickness = 0.012
        toiles.append((o, bas, haut))
    fleurs = []
    for i, (part, r, s) in enumerate(((0.16, 140, 0.9), (0.33, 118, 0.7), (0.5, 146, 1.15), (0.68, 116, 0.7), (0.84, 140, 0.9))):
        n = Noeud((x, y, 0), m)
        c = Noeud((x, y - r, 12), n)
        for j in range(5):
            a = j / 5 * TAU
            boule(c, x + 9 * math.cos(a), y - r + 9 * math.sin(a), 12, 7.4, mat("#fff6fa", 0.45), 7.4, 2, n=16)
        boule(c, x, y - r, 14, 4.4, mat("#ffc02e", 0.4), n=12)
        fleurs.append((n, c, part, s))
    gland = Noeud((x, y + 14, 8), m)
    tube(gland, [(x, y + 6, 10), (x + 3, y + 24, 10), (x, y + 38, 10)], 1.6, or_)
    tourne(gland, [(0, y + 34), (5, y + 36), (4, y + 42), (8, y + 66), (0, y + 66)], x, mat("#ff4f8f", 0.5), 10, 16)
    eclat = Eclats(p, [(226, 214, 13), (320, 158, 14), (416, 220, 13)], "#fff2f8", 60)

    def anime(k):
        # Il s'ouvre, s'évente, et se referme un peu.
        ouvert = 66 + 10 * onde(k, 1, 0.7) + 3 * onde(k, 3)
        m.tour, m.penche = 20 * onde(k, 2), 7 * onde(k, 1)
        for i, n in enumerate(lames):
            n.pose(penche=-ouvert + 2 * ouvert * i / (N - 1))
        for o, bas, haut in toiles:
            pts = []
            for r in (bas, haut):
                for i in range(plis + 1):
                    a = math.radians(-ouvert + 2 * ouvert * i / plis)
                    pts.append((x + r * math.sin(a), y - r * math.cos(a), 3 + (6.5 if i % 2 else 0) * r / 170 + (i - plis / 2) * 0.5))
            for vert, q in zip(o.data.vertices, pts):
                vert.co = vec(*(q[j] - m.o[j] for j in range(3)))
            o.data.update()
        for n, c, part, s in fleurs:
            n.pose(penche=-ouvert + 2 * ouvert * part)
            c.pose(penche=40 * onde(k), taille=s, large=0.8, dz=(part - 0.5) * 8)
        gland.pose(penche=20 * onde(k, 2, 0.15))
        eclat.anime(k)
    return 30, (318, 352), 0.86, anime


def barbapapa(m, p):
    tourne(m, [(0, 262), (24, 262), (4, 404), (0, 406)], 318, mat("#fff6ea", 0.6))
    for i in range(7):
        y = 280 + i * 17
        tube(m, [(318 + (24 - (y + j * 1.4 - 262) * 0.141 + 0.5) * math.cos(j / 12 * TAU), y + j * 1.4, (24 - (y + j * 1.4 - 262) * 0.141 + 0.5) * math.sin(j / 12 * TAU)) for j in range(13)], 2.6, mat("#ff8fbd", 0.5))
    rnd = random.Random(8)
    nuage = Noeud((318, 190, 0), m)
    t = bpy.data.textures.new("b", "CLOUDS")
    t.noise_scale, t.noise_depth = 0.16, 3
    boucles = []
    for i in range(24):
        q = (i + 0.5) / 24
        a, v = i * 2.4, 1 - 2 * q
        r = 44 * math.sqrt(1 - v * v) * (1.12 if v < 0 else 0.86)
        x, y, z = 318 + r * math.cos(a), 188 - 54 * v, r * math.sin(a)
        n = Noeud((x, y, z), nuage)
        c = ("#ff9fce", "#ffb6da", "#ffa8d8", "#e0b4ff", "#bfd4ff")[min(4, int(q * 3) + (i % 3))]
        o = boule(n, x, y, z, rnd.uniform(25, 31), mat(c, 0.9, 0, 0.12))
        d = o.modifiers.new("d", "DISPLACE")
        d.texture, d.strength = t, 0.1
        boucles.append((n, i / 24))
    boule(nuage, 318, 190, 0, 46, mat("#ffa8d8", 0.9, 0, 0.12), 56)
    pointe = Noeud((318, 130, 0), nuage)
    tube(pointe, [(306, 140, 0), (322, 118, 4), (338, 108, 4), (342, 122, 4), (332, 126, 4)], 13, mat("#ffb6da", 0.9, 0, 0.12), (1.3, 1, 0.7, 0.45, 0.2))
    for i in range(16):
        a, v = rnd.uniform(0, TAU), rnd.uniform(-0.7, 0.8)
        q = math.sqrt(1 - v * v)
        n = Noeud((318, 190, 0), nuage)
        decoupe(n, star(318, 190, 7, 0.5), 3, mat(rnd.choice(("#fff2a8", "#ffffff", "#8fe4ff")), 0.3, 0, 0.35), 70, 1)
        n.pose(tour=math.degrees(a), avant=math.degrees(math.asin(v)) * 0.75)
    eclat = Eclats(p, [(246, 146, 14), (392, 176, 15), (258, 236, 11), (376, 118, 12)], WHITE, 90)

    def anime(k):
        nuage.pose(tour=360 * k, haut=1 + 0.02 * onde(k, 2), large=1 - 0.012 * onde(k, 2))
        m.tour = 0
        for n, q in boucles:
            n.pose(taille=1 + 0.05 * onde(k, 2, q))
        pointe.pose(penche=9 * onde(k, 2))
        eclat.anime(k)
    return 12, (318, 346), 0.94, anime


def bubbletea(m, p):
    r_ = lambda y: 34 + (404 - y) * 0.115
    verre = tourne(m, [(r_(268), 268), (r_(404), 404), (r_(404) - 6, 410), (0, 410)], 318, voile("#eaf6ff", 0.1, 0.6), n=56, arrondi=False)
    verre.visible_shadow = False
    ys = (292, 296, 330, 366, 400, 406)
    prof = [(0, 292)] + [(r_(y) - 7 - (4 if y == 406 else 0), y) for y in ys] + [(0, 406)]
    tourne(m, prof, 318, mat("#ffd9e4", 0.25, 0, 0.18, coat=0.7, color2="#d98ab8", axe=(-4.0, -3.0)), n=56, arrondi=False)
    # Le nappage de sucre roux descend le long du verre.
    for i in range(7):
        a = i / 7 * TAU + 0.3
        h = (44, 26, 58, 34, 50, 22, 40)[i]
        tube(m, [(318 + (r_(y) - 7) * math.cos(a), y, (r_(y) - 7) * math.sin(a)) for y in (297, 294 + h * 0.4, 294 + h * 0.8, 294 + h)], 3.8, mat("#b0567e", 0.25, coat=0.6), (1.5, 0.9, 0.8, 1.1))
    tore(m, 318, 268, 0, r_(268), 4.2, mat("#ff8fbd", 0.3, coat=0.7), True)
    dome = tourne(m, [(9, 226)] + [(r_(268) * math.sin(a), 268 - 42 * math.cos(a)) for a in (j / 12 * math.pi / 2 for j in range(2, 13))], 318, voile("#f2faff", 0.1, 0.65), n=48, arrondi=False)
    dome.visible_shadow = False
    creme = Noeud((318, 290, 0), m)
    for i, (y, r) in enumerate(((284, 34), (268, 25), (254, 14))):
        tore(creme, 318, y, 0, r * 0.62, r * 0.46, mat("#fffaf2", 0.5), True)
    paille = Noeud((326, 330, 0), m)
    tube(paille, [(322, 330, -4), (346, 158, -10)], 7, mat("#7fd8e8", 0.25, coat=0.8))
    for i in range(7):
        t = 0.32 + i * 0.1
        x, y, z = 322 + 24 * t, 330 - 172 * t, -4 - 6 * t
        tore(paille, x, y, z, 6.6, 1.5, mat(WHITE, 0.3), True)
    perles, rnd = [], random.Random(6)
    for i in range(30):
        a, q = i * 2.4, rnd.random() ** 0.5
        y = 398 - 8.5 * (i // 9)
        r = r_(y) - 9 if i % 3 else (r_(y) - 10) * q
        x, z = 318 + r * math.cos(a), r * math.sin(a)
        n = Noeud((x, y, z), m)
        boule(n, x, y, z, 7.2, mat("#3a1822", 0.12, coat=1), n=18)
        boule(n, x - 2, y - 3, z + 6.4, 1.6, lum("#ffd0dc"), n=10)
        perles.append((n, i / 30, i % 5 == 0))
    # Un petit visage sur le verre.
    face = Noeud((318, 340, 42), m)
    for s in (-1, 1):
        boule(face, 318 + s * 15, 338, 41, 4.6, mat("#3a1822", 0.15, coat=1), 5.6, 3)
        boule(face, 318 + s * 15 - 1.4, 335.6, 44, 1.7, lum(WHITE), n=10)
        boule(face, 318 + s * 25, 347, 38, 5.4, mat("#ff6f9c", 0.5), 3.4, 2)
    tube(face, [(311, 342, 43), (314.5, 347, 44), (318, 343, 44), (321.5, 347, 44), (325, 342, 43)], 1.5, mat("#3a1822", 0.2))
    eclat = Eclats(p, [(262, 290, 13), (382, 246, 14), (376, 372, 11)], WHITE, 90)

    def anime(k):
        m.tour = 24 * onde(k)
        creme.pose(taille=1 + 0.03 * onde(k, 2), tour=360 * k)
        paille.pose(penche=3 * onde(k, 2), tour=20 * onde(k))
        for n, q, monte in perles:
            f = (k + q) % 1
            n.pose(dy=-(46 if monte else 7) * math.sin(f * math.pi) ** 2, dx=3 * onde(k, 1, q))
        face.pose(haut=0.75 if 0.46 < k < 0.52 else 1)
        eclat.anime(k)
    return 8, (318, 372), 0.94, anime


def nounours(m, p):
    poil, clair, sombre = mat("#c98a56", 0.85), mat("#f6dcb8", 0.85), mat("#8a5530", 0.85)
    t = bpy.data.textures.new("b", "CLOUDS")
    t.noise_scale = 0.045

    def peluche(o):
        d = o.modifiers.new("d", "DISPLACE")
        d.texture, d.strength = t, 0.035
        return o
    peluche(boule(m, 322, 356, 0, 40, poil, 40, 34, n=48))
    peluche(boule(m, 322, 360, 14, 28, clair, 29, 24, n=40))
    tete = Noeud((322, 320, 0), m)
    peluche(boule(tete, 322, 278, 4, 50, poil, 44, 42, n=48))
    peluche(boule(tete, 322, 296, 34, 21, clair, 16, 16, n=32))
    boule(tete, 322, 287, 50, 7.5, mat("#3a2118", 0.15, coat=1), 5.4, 5)
    tube(tete, [(322, 292, 52), (322, 299, 52)], 1.5, mat("#3a2118"))
    tube(tete, [(312, 299, 49), (317, 304, 51), (322, 299, 52), (327, 304, 51), (332, 299, 49)], 1.6, mat("#3a2118"))
    yeux = []
    for s in (-1, 1):
        peluche(boule(tete, 322 + s * 38, 242, 0, 18, poil, 18, 11, n=32))
        peluche(boule(tete, 322 + s * 38, 243, 7, 11, mat("#ffb6c8", 0.85), 11, 7))
        n = Noeud((322 + s * 21, 273, 40), tete)
        boule(n, 322 + s * 21, 273, 39, 6.4, mat("#1d1210", 0.08, coat=1), 7.6, 5)
        boule(n, 322 + s * 21 - 2, 270, 43.6, 2.4, lum(WHITE), n=10)
        yeux.append(n)
        boule(tete, 322 + s * 33, 289, 33, 8, mat("#ff9cb4", 0.8), 5.4, 4)
        peluche(boule(m, 322 + s * 26, 392, 18, 19, poil, 17, 22, n=32))
        boule(m, 322 + s * 26, 392, 37.5, 11, clair, 10.5, 4)
        for x, y, r in ((0, 3, 4.4), (-6, -4, 2.2), (0, -6.4, 2.2), (6, -4, 2.2)):
            boule(m, 322 + s * 26 + x, 392 + y, 41, r, mat("#ff9cb4", 0.7), r * 0.85, 1.4, n=12)
    bras = []
    for s in (-1, 1):
        n = Noeud((322 + s * 32, 334, 10), m)
        peluche(boule(n, 322 + s * 42, 350, 18, 12.5, poil, 24, 13, s * -24, n=32))
        bras.append((n, s))
    satin = mat("#ff4f8f", 0.25, coat=0.7)
    noeud = Noeud((322, 322, 38), m)
    for s in (-1, 1):
        decoupe(noeud, path(f"M 322 322 C {322 + s * 12} 306 {322 + s * 30} 304 {322 + s * 30} 320 C {322 + s * 30} 336 {322 + s * 12} 338 322 322 Z"), 9, satin, 38, 3.5)
    boule(noeud, 322, 322, 43, 6, satin)
    coeur = Noeud((322, 360, 46), m)
    decoupe(coeur, heart(322, 362, 40), 16, mat("#ff2f62", 0.2, 0, 0.12, coat=0.9), 44, 7)
    boule(coeur, 312, 353, 53, 4.6, lum("#ffe0ea"), 3, 1.4, -34)
    vols = []
    for i in range(3):
        q = Noeud((322, 230, 30), p)
        o = decoupe(q, heart(322, 230, 22), 6, mat("#ff5c8c", 0.2, 0, 0.35, coat=0.8), 30, 2.5)
        o.visible_shadow = False
        vols.append((q, i / 3, (-62, 66, 40)[i]))

    def anime(k):
        m.tour, m.penche = 16 * onde(k), 3 * onde(k)
        tete.pose(penche=7 * onde(k, 1, 0.15), dy=2 * onde(k, 2), avant=3 * onde(k, 2))
        for n, s in bras:
            n.pose(penche=s * (6 + 9 * onde(k, 2)))
        for n in yeux:
            n.pose(haut=0.12 if 0.6 < k < 0.66 else 1)
        noeud.pose(penche=4 * onde(k, 2))
        coeur.pose(taille=1 + 0.09 * max(0, onde(k, 2)) + 0.05 * max(0, onde(k, 2, 0.8)))
        for q, d, x in vols:
            f = (k + d) % 1
            q.pose(dx=x + 8 * math.sin(TAU * f), dy=30 - 78 * f, taille=math.sin(f * math.pi) ** 0.7, penche=16 * math.sin(TAU * f))
    return 0, (296, 318), 0.86, anime


def rose_eternelle(m, p):
    or_ = metal("#ffc53a", 0.18)
    tourne(m, [(0, 312), (56, 312), (60, 316), (60, 322), (52, 327), (20, 334), (9, 342), (8, 368), (12, 376), (34, 390), (38, 396), (36, 402), (0, 403)], 318, or_, n=56)
    for i in range(16):
        a = i / 16 * TAU
        boule(m, 318 + 59.5 * math.cos(a), 319, 59.5 * math.sin(a), 3.2, mat("#ff3f78", 0.1, 0, 0.3, coat=1), n=12)
    tourne(m, [(0, 309), (50, 309), (50, 313), (0, 313)], 318, mat("#5a2a4a", 0.6))
    # La cloche de verre et son bouton.
    cloche = tourne(m, [(5, 150)] + [(54 * math.sin(a), 206 - 56 * math.cos(a)) for a in (j / 14 * math.pi / 2 for j in range(2, 15))] + [(54, 310)], 318, voile("#dff2ff", 0.07, 0.62), n=60, arrondi=False)
    cloche.visible_shadow = False
    tourne(m, [(0, 134), (6, 136), (8, 142), (5, 148), (9, 152), (0, 153)], 318, or_)
    for x, y, h in ((282, 232, 40), (350, 262, 22)):
        o = tube(m, [(x, y - h, 38), (x - 2, y, 40), (x - 2, y + h, 40)], 2.6, lum(WHITE, 1, 0.7), (0.2, 1, 0.2))
        o.visible_shadow = False
    fleur = Noeud((318, 262, 0), m)
    tube(fleur, [(318, 300, 0), (314, 272, 0), (319, 244, 0), (318, 224, 0)], 2.8, mat("#3f9a4a", 0.5, 0, 0.1))
    feuille(fleur, 316, 276, 0, 25, mat("#4fb45c", 0.5, 0, 0.1), -28)
    feuille(fleur, 316, 262, 2, 23, mat("#4fb45c", 0.5, 0, 0.1), 214)
    tete = Noeud((318, 224, 0), fleur)
    for rang, (n, q, h, ouvre) in enumerate(((3, 0.3, 1.18, 0.05), (4, 0.52, 1.14, 0.2), (5, 0.76, 1.04, 0.42), (6, 0.98, 0.86, 0.62))):
        for i in range(n):
            petale(tete, 318, 224, 0, 29 * q, 29 * h, i / n * TAU + rang * 0.7, mat("#ff2f5e" if rang > 1 else "#c4103c", 0.4, 0, 0.3, coat=0.4), ouvre, 3.6 / n)
    boule(tete, 318, 226, 0, 12, mat("#3f9a4a", 0.5), 7)
    boule(tete, 318, 210, 0, 7, mat("#c4103c", 0.5, 0, 0.3), 14)
    lueur = halo(p, 318, 220, 80, "#ff5c94", 0.6, -70)
    petales = []
    for i in range(3):
        q = Noeud((318, 236, 20), m)
        decoupe(q, "M 318 228 C 327 230 329 240 318 246 C 307 240 309 230 318 228 Z", 2, mat("#ff4f78", 0.4, 0, 0.35), 20, 0.8)
        petales.append((q, i / 3, (-24, 22, 4)[i]))
    for i, (x, z) in enumerate(((290, 14), (342, 22), (312, 34), (356, -6), (280, -10))):
        boule(m, x, 307, z, 7, mat("#ff4f78", 0.4, 0, 0.25), 2, 5, n=14)
    lucioles = []
    for i in range(12):
        n = Noeud((318, 240, 0), m)
        boule(n, 318, 240, 0, 2.2, lum("#ffe6a0", 1.4), n=10)
        lucioles.append((n, i))
    eclat = Eclats(p, [(258, 168, 15), (382, 188, 16), (264, 290, 11), (366, 134, 12)], "#ffe9f2", 90)

    def anime(k):
        m.tour = 24 * onde(k)
        fleur.pose(dy=-6 + 4 * onde(k))
        tete.pose(avant=30 + 4 * onde(k, 2), tour=14 * onde(k), taille=1 + 0.03 * onde(k, 2))
        lueur.scale = (0.78 + 0.07 * onde(k, 2),) * 3
        for q, d, x in petales:
            f = (k + d) % 1
            q.pose(dx=x * min(1, f * 1.6) + 6 * math.sin(TAU * f * 1.5), dy=2 + 66 * f, penche=200 * f, avant=70 * f, taille=min(1, f * 5, (1 - f) * 8))
        for n, i in lucioles:
            a, r = TAU * (k + i / 12), 28 + 14 * math.sin(i * 2.1)
            n.pose(dx=r * math.cos(a), dz=r * math.sin(a), dy=-34 + (i * 37 % 90) + 7 * onde(k, 2, i / 12), taille=0.6 + 0.5 * onde(k, 3, i / 5))
        eclat.anime(k)
    return 0, (318, 356), 0.96, anime


def popcorn(m, p):
    # Une boîte évasée, rayée de rouge et de blanc.
    n_, h0, h1 = 40, 266, 408
    coin = lambda i: (math.copysign(abs(math.cos(i / n_ * TAU)) ** 0.42, math.cos(i / n_ * TAU)), math.copysign(abs(math.sin(i / n_ * TAU)) ** 0.42, math.sin(i / n_ * TAU)))
    for c, garde in (("#e62f3c", 0), ("#fff6ea", 1)):
        v, f = [], []
        for i in range(n_):
            if (i // 2 + 0) % 2 != garde:
                continue
            for q in (0, 1):
                a, b = coin((i + q - 1 + 0.0)), None
                for y, r in ((h0, 50), (h1, 36)):
                    v.append((318 + r * a[0], y + (5 * math.cos((i + q) / n_ * TAU * 10) if y == h0 else 0), r * 0.82 * a[1]))
            b = len(v) - 4
            f.append((b, b + 2, b + 3, b + 1))
        o = maille(m, v, f, mat(c, 0.4, coat=0.4), False)
        o.modifiers.new("e", "SOLIDIFY").thickness = 0.03
    v = [(318 + 36 * coin(i)[0], h1, 29.5 * coin(i)[1]) for i in range(n_)]
    maille(m, v, [tuple(range(n_))], mat("#b01f2e"), False)
    decoupe(m, oval(318, 338, 27, 21), 5, mat("#ffcf3a", 0.3, coat=0.6), 38, 2)
    decoupe(m, star(318, 339, 17, 0.5), 5, mat("#e62f3c", 0.3, coat=0.6), 41, 1.5)
    rnd = random.Random(9)

    def grain(n, x, y, z, s):
        for j in range(5):
            a, b = rnd.uniform(0, TAU), rnd.uniform(-1, 1)
            q = math.sqrt(1 - b * b)
            boule(n, x + 6.6 * s * q * math.cos(a), y + 6.6 * s * b, z + 6.6 * s * q * math.sin(a), rnd.uniform(6, 8.4) * s, mat(rnd.choice(("#fff6dc", "#fff1c8", "#ffe9a6")), 0.65), n=14)
        boule(n, x, y + 3 * s, z + 4 * s, 4.4 * s, mat("#e8a42e", 0.5), n=12)
    boule(m, 318, 276, 0, 44, mat("#ffe9a6", 0.7), 26, 36)
    tas = []
    for i in range(46):
        q = (i + 0.5) / 46
        r, a = 49 * math.sqrt(q), i * 2.4
        x, z = 318 + r * math.cos(a), 0.8 * r * math.sin(a)
        y = 262 - 34 * (1 - q) + rnd.uniform(-3, 3)
        n = Noeud((x, y, z), m)
        grain(n, x, y, z, 1)
        tas.append((n, rnd.random()))
    sauts = []
    for i in range(7):
        n = Noeud((318, 240, 6), p)
        grain(n, 318, 240, 6, 1)
        sauts.append((n, i / 7, rnd.uniform(-62, 62), rnd.uniform(66, 116)))

    def anime(k):
        m.tour = 28 * onde(k)
        for n, q in tas:
            n.pose(dy=-3.4 * abs(onde(k, 2, q)), penche=9 * onde(k, 1, q))
        for n, q, x, h in sauts:
            f = (k + q) % 1
            n.pose(dx=x * f, dy=10 - 4 * h * f * (1 - f) + 26 * f, penche=x * 5 * f, taille=min(1, f * 6, (1 - f) * 5))
    return 8, (318, 376), 0.94, anime


def hache(m, p):
    bois, cuir, acier, or_ = mat("#b06e3a", 0.5, coat=0.3), mat("#5a2f1e", 0.6), metal("#aeb8c8", 0.24), metal("#ffc53a", 0.22)
    tube(m, [(318, 128, 0), (316, 210, 0), (322, 310, 0), (314, 408, 0)], 9, bois, (1, 1, 1, 1.25))
    boule(m, 314, 408, 0, 12, or_, 9)
    for i in range(9):
        y = 320 + i * 8
        tore(m, 319.5 - i * 0.35, y, 0, 8.6, 3.9, cuir, True)
    decoupe(m, "M 300 142 L 336 142 C 352 140 370 126 388 104 C 412 140 414 206 390 242 C 372 218 354 206 336 204 L 300 204 C 290 196 290 150 300 142 Z", 20, acier, 0, 3)
    decoupe(m, "M 380 108 C 404 142 406 204 384 238 C 408 214 420 194 420 172 C 420 148 410 122 380 108 Z", 7, metal("#eef3fa", 0.12), 0, 3)
    pave(m, 278, 156, 26, 34, 18, acier, 0, 4)
    for x, y in ((318, 158), (318, 188)):
        tourne_z(m, x, y, [(6, -13), (6, 13), (3, 15), (0, 15)], or_)
    decoupe(m, "M 346 172 C 354 158 372 152 384 150 C 376 160 376 184 384 196 C 372 192 354 186 346 172 Z", 24, mat("#e0402a", 0.35, coat=0.5), 0, 2)
    copeaux = []
    rnd = random.Random(3)
    for i in range(6):
        n = Noeud((404, 176, 20), p)
        tube(n, [(396, 176, 20), (400, 168, 22), (408, 170, 20), (408, 178, 18)], 2.6, mat("#f0c48a", 0.7), (0.4, 1, 1, 0.3))
        copeaux.append((n, i / 6, rnd.uniform(10, 46), rnd.uniform(-60, 30)))
    eclat = Eclats(p, [(418, 128, 17), (420, 220, 14), (292, 134, 11)], WHITE, 70)

    def anime(k):
        m.tour = 44 * onde(k)
        for n, q, x, y in copeaux:
            f = (k + q) % 1
            n.pose(dx=x * f, dy=y * f + 80 * f * f, penche=400 * f, taille=math.sin(f * math.pi))
        eclat.anime(k)
    return 8, (318, 344), 0.84, anime


def arc(m, p):
    bois, or_ = mat("#8a4bd6", 0.3, coat=0.8), metal("#ffc53a", 0.18)
    branches = []
    for s in (-1, 1):
        n = Noeud((340, 300 + s * 22, 0), m)
        y = lambda v: 300 + s * v
        tube(n, [(340, y(18), 0), (346, y(52), 0), (336, y(92), 0), (306, y(124), 0), (284, y(140), 0), (286, y(156), 0), (300, y(156), 0)], 8.4, bois, (1.2, 1.2, 1, 0.8, 0.6, 0.5, 0.35))
        tore(n, 343, y(40), 0, 11.5, 3, or_, True)
        decoupe(n, path(f"M 346 {y(56)} C 376 {y(66)} 372 {y(96)} 350 {y(110)} C 358 {y(92)} 354 {y(78)} 338 {y(72)} Z"), 6, or_, 0, 2.4)
        boule(n, 301, y(156), 0, 5, mat("#6fe3ff", 0.1, 0, 0.6, coat=1), n=14)
        branches.append((n, s))
    tourne(m, [(0, 274), (11, 276), (13, 300), (11, 324), (0, 326)], 340, mat("#3a2350", 0.6))
    boule(m, 352, 300, 0, 8, mat("#6fe3ff", 0.08, 0, 0.5, coat=1), 10, 10)
    corde = tube(m, [(0, 0), (1, 1), (2, 2)], 1.7, lum("#e6fbff", 1.2))
    corde.data.splines[0].order_u = 2
    corde.visible_shadow = False
    fleche = Noeud((340, 300, 14), m)
    clair = lum("#8ff0ff", 1.2)
    a_ = [tube(fleche, [(268, 300, 14), (400, 300, 14)], 3, clair), decoupe(fleche, "M 424 300 L 392 284 L 400 300 L 392 316 Z", 7, lum("#eaffff", 1.3), 14, 2)]
    for s in (-1, 1):
        a_.append(decoupe(fleche, path(f"M 270 300 L 256 {300 + s * 13} L 284 {300 + s * 13} L 298 300 Z"), 3, lum("#ff8fe0", 1.1), 14, 1))
    a_.append(halo(fleche, 408, 300, 44, "#5ad8ff", 0.7, 4))
    for o in a_:
        o.visible_shadow = False
    trainee = []
    for i in range(8):
        n = Noeud((400, 300, 20), p)
        decoupe(n, star(400, 300, 10, 0.3, points=4), 2, lum("#c4f6ff", 1.2), 20, 0.6).visible_shadow = False
        trainee.append((n, i))
    eclat = Eclats(p, [(290, 158, 14), (296, 442, 12), (382, 232, 11)], "#e6fbff", 60)

    def anime(k):
        m.tour = 18 * onde(k)
        # On bande, on tient, on lâche ; une flèche neuve apparaît. Au repos, l'arc est armé.
        k = (k + 0.24) % 1
        if k < 0.5:
            tire = math.sin(min(1, k / 0.38) * math.pi / 2) ** 2
        else:
            f = (k - 0.5) / 0.5
            tire = math.exp(-9 * f) * math.cos(26 * f) * (1 - f)
        for n, s in branches:
            n.pose(penche=s * 7 * tire)
        coin = []
        for s in (-1, 1):
            a = math.radians(s * 7 * tire)
            coin.append((340 - 40 * math.cos(a) - s * 134 * math.sin(a), 300 + s * 22 - 40 * math.sin(a) + s * 134 * math.cos(a), 0))
        retube(corde, m, [coin[0], (300 - 50 * tire, 300, 4), coin[1]])
        parti = max(0, k - 0.5) / 0.12
        if parti <= 0:
            fleche.pose(dx=32 - 46 * tire, taille=min(1, 0.01 + k / 0.12))
        elif parti < 1:
            fleche.pose(dx=-14 + 110 * parti, large=1 + 0.2 * parti, taille=max(0.01, 1 - parti ** 3))
        else:
            fleche.pose(taille=0.001)
        for n, i in trainee:
            f = (k - 0.52 - i * 0.012) / 0.3
            f = f if 0 < f < 1 else 0
            n.pose(dx=-40 + i * 15, dy=(10 if i % 2 else -10) * f * 1.6, taille=math.sin(f * math.pi) * 1.2, penche=120 * f)
        eclat.anime(k)
    return 0, (340, 304), 0.76, anime


def loupe(m, p):
    laiton, bois = metal("#ffc24a", 0.2), mat("#7a3f22", 0.35, coat=0.8)
    tourne(m, [(0, 288), (10, 288), (12, 296), (13, 330), (10, 380), (13, 396), (9, 406), (0, 408)], 318, bois)
    tourne(m, [(0, 262), (7, 262), (8, 280), (13, 286), (13, 294), (0, 294)], 318, laiton)
    tore(m, 318, 392, 0, 12.6, 2.4, laiton, True)
    tore(m, 318, 194, 0, 66, 8.5, laiton)
    tore(m, 318, 194, 8, 66, 3, metal("#fff0b8", 0.12))
    verre = tourne_z(m, 318, 194, [(62, -2), (60, 2), (46, 6), (24, 9), (0, 10)], mat("#a8dcf4", 0.04, 0, 0.1, 0.26, 1), 48)
    verre.visible_shadow = False
    reflets = []
    for r, a0, a1, e in ((47, 200, 262, 4.6), (47, 274, 288, 4.2)):
        n = Noeud((318, 194, 11), m)
        o = tube(n, [(318 + r * math.cos(math.radians(a0 + (a1 - a0) * j / 6)), 194 + r * math.sin(math.radians(a0 + (a1 - a0) * j / 6)), 11) for j in range(7)], e, lum(WHITE, 1, 0.9), (0.5, 1, 1, 1, 1, 1, 0.5))
        o.visible_shadow = False
        reflets.append(n)
    # Un indice : des traces de pas qui passent sous le verre.
    pas_ = []
    for i in range(4):
        n = Noeud((318, 194, -12), m)
        b = -46 + 31 * i
        s = 10 if i % 2 else -10
        for o in (boule(n, 318 + b, 194 + s, -12, 9, mat("#7cc8f4", 0.6, 0, 0.3), 6.4, 2), boule(n, 318 + b - 14, 194 + s, -12, 5, mat("#7cc8f4", 0.6, 0, 0.3), 5, 2)):
            o.visible_shadow = False
        n.pose(taille=0.001)
        pas_.append((n, i))
    eclat = Eclats(p, [(372, 142, 18), (256, 246, 13), (264, 138, 12)], WHITE, 60)

    def anime(k):
        m.tour = 34 * onde(k)
        for n in reflets:
            n.pose(penche=22 * onde(k))
        for n, i in pas_:
            f = (k * 1.0 - i * 0.12) % 1
            n.pose(taille=max(0.001, min(1, f * 14, (0.72 - f) * 9)))
        eclat.anime(k)
    return 18, (318, 350), 0.98, anime


def telephone(m, p):
    coque = mat("#ff7fb0", 0.3, coat=0.8)
    pave(m, 270, 226, 96, 178, 17, coque, 0, 7.5)
    for s in (-1, 1):
        tourne_z(m, 318 + s * 34, 226, [(17, -7), (17, 6), (0, 7)], coque)
        tourne_z(m, 318 + s * 34, 226, [(9, 6), (9, 8.2), (0, 9)], mat("#ffd0e2", 0.4))
    pave(m, 276, 234, 84, 162, 5, mat("#17131f", 0.08, coat=1), 8, 2.4)
    ecran = pave(m, 280, 240, 76, 150, 2, mat("#6a4bff", 0.4, 0, 1.0, color2="#ff9ad8", axe=(-3.9, -2.4)), 10.5, 0.9)
    pave(m, 306, 243, 24, 6, 2, mat("#17131f", 0.2), 12, 0.9)
    # Une conversation : les bulles arrivent l'une après l'autre.
    bulles = []
    for i, (x, y, w, c) in enumerate(((284, 256, 46, WHITE), (308, 284, 44, "#ffe45c"), (284, 312, 36, WHITE), (300, 340, 52, "#ffe45c"))):
        n = Noeud((x if i % 2 == 0 else x + w, y + 11, 12), m)
        pave(n, x, y, w, 21, 3, lum(c), 13, 1.4)
        for j in range(2):
            pave(n, x + 6, y + 6 + j * 6, (w - 12) * (1 if j == 0 else 0.6), 2.6, 1.2, lum("#b088d8" if i % 2 == 0 else "#c98a1a"), 15.2, 0.5)
        bulles.append((n, i))
    touche = Noeud((318, 378, 12), m)
    decoupe(touche, heart(318, 379, 19), 4, lum("#ff2f6e", 1.1), 13, 1.2)
    vols = []
    for i in range(5):
        n = Noeud((318, 300, 30), p)
        c = ("#ff3f78", "#ff9cc0", "#ffcf3a")[i % 3]
        o = decoupe(n, heart(318, 300, 22) if i % 3 != 2 else star(318, 300, 15, 0.5), 8, mat(c, 0.2, 0, 0.4, coat=0.8), 30, 3)
        o.visible_shadow = False
        vols.append((n, i / 5, (58, 76, 64, 84, 70)[i]))
    charme = Noeud((364, 396, 0), m)
    tube(charme, [(364, 394, 0), (372, 404, 2), (374, 416, 2)], 1.5, metal("#ffc53a"))
    boule(charme, 374, 424, 2, 8, mat("#6fe3ff", 0.1, 0, 0.2, coat=1))

    def anime(k):
        m.tour, m.penche = 22 * onde(k), 2 * onde(k, 2)
        for n, i in bulles:
            f = (k - i * 0.17 - 0.02) % 1
            n.pose(taille=max(0.001, min(1.0, f * 14, (0.94 - i * 0.04 - f) * 12)) * (1 + 0.16 * math.sin(min(1, f * 8) * math.pi)))
        touche.pose(taille=1 + 0.16 * max(0, onde(k, 3)))
        charme.pose(penche=22 * onde(k, 2, 0.1))
        for n, d, x in vols:
            f = (k + d) % 1
            n.pose(dx=x * (0.7 + 0.3 * f) + 8 * math.sin(TAU * f + d * 7), dy=70 - 160 * f, taille=math.sin(f * math.pi) ** 0.7 * 0.95, penche=18 * math.sin(TAU * f))
    return 8, (318, 380), 0.98, anime


def radio(m, p):
    corps, gris, or_ = mat("#19b5b0", 0.3, coat=0.7), mat("#23262f", 0.45), metal("#c3cad9", 0.2)
    pave(m, 226, 292, 188, 104, 46, corps, 0, 12)
    pave(m, 234, 300, 172, 88, 48, mat("#ff5c9c", 0.35, coat=0.5), 0, 8)
    membranes = []
    for x in (264, 376):
        tourne_z(m, x, 350, [(33, 22), (33, 28), (29, 31), (27, 29), (26, 26), (0, 26)], or_, 40)
        n = Noeud((x, 350, 26), m)
        tourne_z(n, x, 350, [(26, 25), (24, 29), (14, 24), (0, 24)], gris, 40)
        boule(n, x, 350, 25, 9.5, metal("#ffd76a", 0.18), 9.5, 6)
        membranes.append(n)
    pave(m, 298, 330, 44, 34, 5, gris, 25, 2.4)
    pave(m, 301, 333, 38, 28, 3, mat("#ffe9a8", 0.3, 0, 0.3), 27.5, 1.2)
    bobines = []
    for x in (310, 330):
        n = Noeud((x, 347, 30), m)
        for j in range(3):
            pave(n, x - 6, 345.6, 12, 2.8, 2, gris, 30, 0.8, j * 60)
        tore(n, x, 347, 29.5, 6.4, 1.3, gris)
        bobines.append(n)
    barres = []
    for i in range(9):
        n = Noeud((296 + i * 6, 322, 26), m)
        pave(n, 293.8 + i * 6, 306, 4.4, 16, 2.4, lum(("#7dffb0", "#ffe45c", "#ff6a4a")[i // 3], 1.2), 26, 0.9)
        barres.append((n, i))
    for i, c in enumerate(("#ffe45c", "#6fe3ff", "#ffe45c", "#ff8fd0")):
        pave(m, 300 + i * 11, 372, 8, 8, 6, mat(c, 0.3, coat=0.6), 25, 2)
    for x in (246, 394):
        pave(m, x - 6, 270, 12, 30, 12, gris, 0, 4)
    tube(m, [(246, 272, 0), (246, 262, 0), (262, 260, 0), (320, 260, 0), (378, 260, 0), (394, 262, 0), (394, 272, 0)], 7, gris)
    antenne = Noeud((400, 296, -16), m)
    tube(antenne, [(400, 296, -16), (438, 204, -16)], 2.2, or_)
    boule(antenne, 438, 203, -16, 4.6, mat("#ff5c9c", 0.2, coat=0.8), n=16)
    notes = []
    for i in range(4):
        n = Noeud((320, 250, 40), p)
        c = lum(("#ffe45c", "#6fe3ff", "#ff8fd0", "#7dffb0")[i])
        os_ = [boule(n, 314, 262, 40, 7.6, c, 5.8, 3, -20), tube(n, [(321, 261, 40), (321, 234, 40)], 1.9, c)]
        if i % 2:
            os_ += [boule(n, 334, 258, 40, 7.6, c, 5.8, 3, -20), tube(n, [(341, 257, 40), (341, 230, 40)], 1.9, c), tube(n, [(321, 236, 40), (341, 232, 40)], 3.4, c)]
        else:
            os_ += [tube(n, [(321, 235, 40), (330, 240, 40), (331, 250, 40)], 2.6, c, (1.2, 1, 0.3))]
        for o in os_:
            o.visible_shadow = False
        notes.append((n, i / 4, (-96, 84, -56, 110)[i]))

    def anime(k):
        b = max(0, math.sin(TAU * 4 * k)) ** 2
        m.tour, m.penche = 18 * onde(k), 2.5 * onde(k, 2)
        for i, n in enumerate(membranes):
            n.pose(dz=4 + 4 * b, taille=1 + 0.06 * b)
        for i, n in enumerate(bobines):
            n.pose(penche=-120 * k * 2)
        for n, i in barres:
            n.pose(haut=0.42 + 0.58 * abs(math.sin(TAU * (2 * k + i * 0.17)) * math.cos(TAU * (k * (1 + i % 2) + i * 0.31))))
        antenne.pose(penche=5 * onde(k, 4))
        for n, d, x in notes:
            f = (k + d) % 1
            n.pose(dx=x * (0.75 + 0.35 * f) + 8 * math.sin(TAU * f * 2), dy=46 - 104 * f, taille=math.sin(f * math.pi) ** 0.6 * 1.1, penche=18 * math.sin(TAU * f))
    return 0, (320, 262), 0.86, anime


def trophee(m, p):
    or_, vif = metal("#ffc02e", 0.16), metal("#ffe08a", 0.12)
    coupe = [(54, 166), (58, 170), (56, 176), (54, 206), (46, 240), (30, 266), (12, 280), (8, 292), (8, 340), (14, 352), (34, 362), (34, 370), (0, 370)]
    tourne(m, [(0, 236), (30, 226), (46, 196), (50, 172), (54, 166)] + coupe[1:], 318, or_, n=60)
    tore(m, 318, 170, 0, 55, 4, vif, True)
    tore(m, 318, 288, 0, 10, 4.6, vif, True)
    tourne(m, [(0, 370), (42, 370), (44, 374), (44, 404), (40, 408), (0, 408)], 318, mat("#3a2a5a", 0.25, coat=0.9), n=48)
    pave(m, 294, 379, 48, 18, 4, vif, 44, 1.8)
    for s in (-1, 1):
        x = lambda v: 318 + s * v
        tube(m, [(x(52), 184, 0), (x(74), 176, 0), (x(92), 190, 0), (x(88), 222, 0), (x(62), 238, 0), (x(42), 246, 0)], 6.6, or_)
    etoile = Noeud((318, 212, 52), m)
    decoupe(etoile, star(318, 213, 29, 0.5), 13, mat("#ff4f6a", 0.12, 0, 0.12, coat=1), 50, 4)
    decoupe(m, star(318, 213, 37, 0.52), 8, vif, 46, 2.5)
    lueur = halo(p, 318, 170, 100, "#ffd75a", 0.4, -60)
    rnd, confettis = random.Random(4), []
    for i in range(22):
        n = Noeud((318, 150, 0), p)
        c = mat(("#ff4f8f", "#6fe3ff", "#ffe45c", "#8aff9c", "#b07bff")[i % 5], 0.35, 0, 0.25, coat=0.5)
        if i % 3 == 0:
            boule(n, 318, 150, 0, 4, c, 4, 1.6, n=12)
        else:
            pave(n, 313, 147, 10, 6, 1.6, c, 0, 0.7)
        confettis.append((n, i / 22, rnd.uniform(-88, 88), rnd.uniform(50, 104), rnd.uniform(-40, 50)))
    eclat = Eclats(p, [(262, 178, 17), (376, 206, 15), (300, 272, 12), (356, 160, 13)], WHITE, 90)

    def anime(k):
        m.tour = 32 * onde(k)
        etoile.pose(taille=1 + 0.07 * onde(k, 2))
        lueur.scale = (1 + 0.08 * onde(k, 2),) * 3
        for n, q, x, h, z in confettis:
            f = (k + q) % 1
            n.pose(dx=x * f ** 0.7, dy=24 - 4 * h * f * (1 - f) + 60 * f * f, dz=z * f, penche=x * 6 * f, tour=720 * f, avant=360 * f, taille=min(1, f * 7, (1 - f) * 5))
        eclat.anime(k)
    return 4, (318, 326), 0.9, anime


def chaton(m, p):
    poil, blanc, rose_, raye = mat("#ffb765", 0.7), mat("#fff6ea", 0.7), mat("#ff8fa8", 0.5), mat("#e8893a", 0.7)
    boule(m, 324, 362, 0, 38, poil, 40, 34, n=40)
    boule(m, 322, 360, 14, 24, blanc, 31, 23, n=32)
    for s in (-1, 1):
        boule(m, 324 + s * 16, 390, 26, 13, blanc, 11, 14)
        boule(m, 324 + s * 33, 386, 8, 15, poil, 17, 20)
        for y in (350, 364):
            tube(m, [(324 + s * 36, y, 13), (324 + s * 38.5, y + 2, 2), (324 + s * 36, y + 4, -12)], 3, raye, (0.5, 1, 0.4))
    queue = tube(m, [(0, 0)] * 6, 10, poil, (1.1, 1, 1, 1, 1, 0.7))
    bout = Noeud((400, 300, -10), m)
    boule(bout, 400, 300, -10, 11, blanc, 13)
    tete = Noeud((324, 326, 0), m)
    boule(tete, 324, 286, 6, 50, poil, 42, 40, n=48)
    boule(tete, 324, 303, 28, 27, blanc, 18, 21, n=32)
    oreilles = []
    for s in (-1, 1):
        n = Noeud((324 + s * 30, 262, 4), tete)
        x = lambda v: 324 + s * v
        decoupe(n, path(f"M {x(12)} 254 C {x(18)} 232 {x(30)} 214 {x(42)} 206 C {x(50)} 222 {x(52)} 250 {x(46)} 272 Z"), 15, poil, 4, 5)
        decoupe(n, path(f"M {x(22)} 252 C {x(26)} 238 {x(32)} 226 {x(39)} 219 C {x(44)} 232 {x(45)} 246 {x(41)} 260 Z"), 6, rose_, 12, 2)
        oreilles.append((n, s))
        for dy in (0, 7):
            tube(tete, [(x(27), 300 + dy, 42), (x(46), 297 + dy * 1.6, 42), (x(66), 297 + dy * 2.2, 36)], 1.1, mat("#fffaf2", 0.4), (1, 1, 0.3))
        boule(tete, x(33), 300, 33, 7.5, rose_, 4.6, 4)
    for dx, h in ((-11, 14), (0, 19), (11, 14)):
        tube(tete, [(324 + dx, 246, 16), (324 + dx * 0.9, 251, 25), (324 + dx * 0.8, 247 + h, 35.5)], 3.2, raye, (0.6, 1, 0.3))
    yeux = []
    for s in (-1, 1):
        n = Noeud((324 + s * 20, 283, 38), tete)
        x = 324 + s * 20
        boule(n, x, 283, 36, 12.5, mat("#1d1a22", 0.1, coat=1), 14, 9)
        boule(n, x, 284, 39, 10.4, mat("#38c98a", 0.1, 0, 0.25, coat=1), 11.8, 7.6)
        boule(n, x, 284, 43, 5.6, mat("#14121a", 0.1, coat=1), 9, 5)
        boule(n, x - 3.4, 278, 47, 3.4, lum(WHITE), n=12)
        boule(n, x + 3.6, 289, 46.5, 1.7, lum(WHITE), n=10)
        yeux.append(n)
    decoupe(tete, "M 319 296 L 329 296 C 330 299 326 302 324 302 C 322 302 318 299 319 296 Z", 6, mat("#ff6f8c", 0.25, coat=0.8), 49, 1.6)
    tube(tete, [(314, 303, 47), (319, 308, 49), (324, 303, 50), (329, 308, 49), (334, 303, 47)], 1.5, mat("#7a3f2a"))
    tore(m, 324, 326, 4, 30, 4.4, mat("#ff4f8f", 0.3, coat=0.7), True)
    grelot = Noeud((324, 328, 35), m)
    boule(grelot, 324, 336, 36, 8.6, metal("#ffcf3a", 0.15))
    pave(grelot, 319, 336, 10, 2.2, 3, mat("#7a4a08"), 43.6, 0.8)
    patte = Noeud((298, 346, 22), m)
    tube(patte, [(300, 346, 20), (286, 340, 30), (280, 324, 36)], 9.5, poil, (1.1, 1, 1))
    boule(patte, 280, 320, 37, 11.5, blanc, 11.5, 9)
    for dx, dy, r in ((0, 3, 4.2), (-5.5, -4, 2), (0, -6.4, 2), (5.5, -4, 2)):
        boule(patte, 280 + dx, 320 + dy, 45.6, r, rose_, r * 0.85, 1.4, n=12)
    vols = []
    for i in range(3):
        q = Noeud((324, 224, 30), p)
        o = decoupe(q, heart(324, 224, 21), 6, mat("#ff5c8c", 0.2, 0, 0.35, coat=0.8), 30, 2.5)
        o.visible_shadow = False
        vols.append((q, i / 3, (-60, 62, 26)[i]))

    def anime(k):
        m.tour = -8 + 12 * onde(k)
        w = onde(k, 2)
        pts = [(346, 384, -14), (386, 396, -20), (410, 376, -16), (408, 346, -12), (404 + 12 * w, 322, -10), (398 + 24 * w, 298, -10)]
        retube(queue, m, pts, (1.1, 1, 1, 1, 1, 1))
        bout.pose(dx=-2 + 24 * w, dy=-6, penche=20 * w)
        tete.pose(penche=8 * onde(k, 1, 0.1), dy=2 * onde(k, 2), avant=2 * onde(k, 2))
        for n, s in oreilles:
            n.pose(penche=s * 13 * max(0, math.sin(TAU * (4 * k + (0.3 if s > 0 else 0)))) * (1 if 0.2 < k < 0.45 else 0))
        for n in yeux:
            n.pose(haut=0.1 if 0.7 < k < 0.76 else 1)
        patte.pose(penche=16 * onde(k, 3), dy=2 * onde(k, 3))
        grelot.pose(penche=18 * onde(k, 3, 0.2))
        for q, d, x in vols:
            f = (k + d) % 1
            q.pose(dx=x + 8 * math.sin(TAU * f), dy=26 - 72 * f, taille=math.sin(f * math.pi) ** 0.7, penche=16 * math.sin(TAU * f))
    return 0, (296, 324), 0.86, anime


def fee(m, p):
    x, y = MAIN
    peau, cheveux, robe = mat("#ffd9bc", 0.5, 0, 0.12), mat("#ff8fd0", 0.35, 0, 0.18, coat=0.5), mat("#8a5bff", 0.35, 0, 0.25, coat=0.6, color2="#ff9ae0", axe=(-0.2, 0.25))
    corps = Noeud((x, y, 0), m)
    fond = halo(p, x, y - 6, 100, "#b48bff", 0.62, -70)
    halo(p, x, y - 6, 58, "#ffd0f4", 0.6, -60)
    # Quatre ailes de libellule, nervurées de lumière.
    ailes = []
    for s in (-1, 1):
        for bas in (0, 1):
            n = Noeud((x + s * 5, y - 6 + bas * 6, -14), corps)
            q = lambda v: x + s * v
            d = f"M {q(4)} {y - 6} C {q(20)} {y - 62} {q(58)} {y - 84} {q(78)} {y - 66} C {q(86)} {y - 40} {q(48)} {y - 4} {q(4)} {y - 6} Z" if not bas else f"M {q(4)} {y} C {q(30)} {y - 4} {q(60)} {y + 12} {q(56)} {y + 36} C {q(40)} {y + 46} {q(12)} {y + 24} {q(4)} {y} Z"
            o = decoupe(n, path(d), 1.6, lum("#bff0ff", 1, 0.55), -14, 0.6)
            c = decoupe(n, move(path(d), 0, (q(34 if not bas else 28), y - 40 if not bas else y + 16), size=0.66), 1.2, lum("#ffe0fb", 1, 0.6), -12, 0.5)
            t = tube(n, [(q(5), y - 6, -11), (q(34), y - 40, -11), (q(66), y - 62, -11)] if not bas else [(q(5), y, -11), (q(28), y + 14, -11), (q(46), y + 30, -11)], 1.2, lum(WHITE, 1.2), (1.2, 1, 0.3))
            for one in (o, c, t):
                one.visible_shadow = False
            ailes.append((n, s, bas))
    # Une robe en corolle.
    n_, v = 48, []
    for r, h in ((5, -6), (7, 2), (12, 12), (22, 26), (30, 36)):
        for i in range(n_):
            a = i / n_ * TAU
            g = r * (1 + 0.16 * (r / 30) ** 2 * math.cos(a * 6))
            v.append((x + g * math.cos(a), y + h + (7 * abs(math.cos(a * 3)) if r == 30 else 0), g * math.sin(a)))
    f = [(j * n_ + i, j * n_ + (i + 1) % n_, (j + 1) * n_ + (i + 1) % n_, (j + 1) * n_ + i) for j in range(4) for i in range(n_)]
    maille(corps, v, f, robe).modifiers.new("e", "SOLIDIFY").thickness = 0.015
    tore(corps, x, y + 2, 0, 7.4, 2, metal("#ffd75a", 0.15), True)
    jambes = Noeud((x, y + 26, 0), corps)
    for s in (-1, 1):
        tube(jambes, [(x + s * 6, y + 24, 0), (x + s * 7, y + 44, 0), (x + s * 5, y + 60, -4)], 3.6, peau, (1.1, 1, 0.8))
        boule(jambes, x + s * 5, y + 61, -2, 4.4, mat("#ffd75a", 0.3), 5.6, 6)
    boule(corps, x, y - 8, 0, 6.4, peau, 9, 5.5)
    tete = Noeud((x, y - 14, 0), corps)
    boule(tete, x, y - 31, 2, 19, peau, 18, 18, n=36)
    boule(tete, x, y - 36, -4, 21.5, cheveux, 20, 19, n=36)
    for s in (-1, 1):
        boule(tete, x + s * 17, y - 26, 0, 6, cheveux, 15, 8, s * -10)
        boule(tete, x + s * 13, y - 54, -4, 9.5, cheveux, 9.5, 9)
        boule(tete, x + s * 7, y - 30, 18.6, 2.9, mat("#3a1a4a", 0.1, coat=1), 4, 2)
        boule(tete, x + s * 7 - 1, y - 31.6, 20.4, 1.1, lum(WHITE), n=8)
        boule(tete, x + s * 11.4, y - 24.6, 16, 3, mat("#ff8fa8", 0.6), 2, 1.4, n=12)
    tube(tete, [(x - 3.4, y - 24.6, 19.6), (x, y - 22.4, 20), (x + 3.4, y - 24.6, 19.6)], 0.9, mat("#a0304a"))
    for i in range(5):
        a = -0.9 + i * 0.45
        boule(tete, x + 19 * math.sin(a), y - 47 + 4 * abs(a), 11, 3.6, mat(("#ffffff", "#ffe45c")[i % 2], 0.3, 0, 0.3), n=12)
    bras_ = Noeud((x + 6, y - 10, 2), corps)
    tube(bras_, [(x + 5, y - 11, 2), (x + 16, y - 10, 8), (x + 25, y - 20, 12)], 2.8, peau)
    tube(bras_, [(x + 24, y - 18, 12), (x + 38, y - 42, 14)], 1.5, metal("#ffd75a", 0.15))
    pointe = Noeud((x + 39, y - 45, 14), bras_)
    decoupe(pointe, star(x + 39, y - 45, 12, 0.48), 5, lum("#fff2a0", 1.3), 14, 1.6).visible_shadow = False
    halo(pointe, x + 39, y - 45, 24, "#ffe45c", 0.8, 6)
    tube(corps, [(x - 5, y - 11, 2), (x - 16, y - 4, 6), (x - 23, y - 12, 8)], 2.8, peau)
    rnd, poudre = random.Random(12), []
    for i in range(22):
        n = Noeud((x, y, 10), p)
        r = rnd.uniform(6, 11)
        c = lum(rnd.choice(("#ffe9a8", "#ffffff", "#ffb0ec", "#b8f0ff")), 1.2)
        o = decoupe(n, star(x, y, r, 0.3, points=4), 1.2, c, 10, 0.4) if i % 2 else boule(n, x, y, 10, r * 0.42, c, n=10)
        o.visible_shadow = False
        poudre.append((n, i / 22, rnd.uniform(-34, 34)))

    def anime(k):
        corps.pose(dy=5 * onde(k, 2), penche=8 * onde(k), tour=22 * onde(k, 1, 0.25))
        for n, s, bas in ailes:
            n.pose(tour=s * (8 + 40 * onde(k, 6, bas * 0.12)))
        tete.pose(penche=5 * onde(k, 1, 0.2))
        jambes.pose(penche=8 * onde(k, 2, 0.2), avant=6 * onde(k, 1))
        bras_.pose(penche=16 * onde(k, 2))
        pointe.pose(penche=90 * k * 0.8, taille=1 + 0.12 * onde(k, 3))
        fond.scale = (1 + 0.07 * onde(k, 2),) * 3
        for n, q, h in poudre:
            f = (k + q) % 1
            n.pose(dx=h * 1.5 - 14 * f, dy=16 + abs(h) * 0.3 + 66 * f, taille=math.sin(f * math.pi) * (0.7 + 0.5 * onde(k, 4, q)), penche=120 * f)
    return 0, MAIN, 1.0, anime


def trident_enfers(m, p):
    rouge, lame = metal("#d8142c", 0.24), mat("#c40a20", 0.2, 0.45, 0.1, coat=0.9)
    noir, or_ = metal("#4a1420", 0.32), metal("#ffb23a", 0.2)
    # Le manche, de fer noirci, où monte une veine de lave.
    tourne(m, [(0, 212), (7.5, 213), (7.5, 392), (0, 394)], 320, noir)
    veine = [tube(m, [(320, 300)] * 34, 2.3, lum("#ff7a1f", 1.3)) for _ in range(2)]
    losange(m, 320, [(0, 386), (10, 398), (0, 424)], 10, rouge)
    for y in (246, 300, 384):
        tore(m, 320, y, 0, 8.5, 3.2, or_, True)

    def pointe(x, y, q):
        """Une pointe à barbes, comme la queue d'un diable, et sa rainure incandescente."""
        d = f"M 0 0 C 8 26 20 50 34 74 C 24 71 17 70 10 72 L 9 90 L -9 90 L -10 72 C -17 70 -24 71 -34 74 C -20 50 -8 26 0 0 Z"
        decoupe(m, move(path(d), 0, (0, 0), (x, y), q), 13 * q, lame, 0, 4)
        losange(m, x, [(0, y + 14 * q), (5.5 * q, y + 54 * q), (0, y + 70 * q)], 26 * q, lum("#ffa53a", 1.1))

    # Trois dents à barbes, et deux cornes sous la garde.
    for s in (-1, 1):
        tube(m, [(320, 230), (320 + s * 34, 232), (320 + s * 64, 212), (320 + s * 62, 176), (320 + s * 50, 144)], 9.5, rouge, (1.1, 1.1, 1.05, 0.95, 0.75))
        pointe(320 + s * 50, 84, 0.84)
        tube(m, [(320 + s * 10, 236), (320 + s * 30, 262), (320 + s * 52, 264), (320 + s * 62, 244)], 7, noir, (1.2, 1, 0.65, 0.12))
        decoupe(m, f"M {320 + s * 62} 196 L {320 + s * 84} 178 L {320 + s * 66} 216 Z", 8, rouge, 0, 2)
    tourne(m, [(8, 130), (9.5, 226), (0, 226)], 320, rouge)
    pointe(320, 50, 1)
    boule(m, 320, 228, 0, 19, noir, 19, 14)
    oeil = Noeud((320, 228, 0), m)
    for s in (-1, 1):
        tore(m, 320, 228, s * 12, 15.5, 3.4, or_)
        boule(oeil, 320, 228, s * 12, 14, lum("#ff9a24", 1.25), 14, 9)
        boule(oeil, 320, 228, s * 20, 3, mat("#2a0508", 0.3), 10, 3)
    # Le feu brûle derrière les dents, qui s'y découpent ; il reste face à nous.
    feux = []
    for x, y, h, z in ((-54, 186, 98, -110), (54, 186, 98, -110), (0, 176, 128, -130), (-26, 224, 78, -90), (26, 224, 78, -90), (-61, 214, 36, 14), (63, 212, 33, 14)):
        n = Noeud((320 + x, y, z), p)
        feux.append((n, x, Feu(n, 320 + x, y, h, z, ("#ff6a1a", "#ffa52e", "#ffe27a"))))
    lueur = halo(p, 320, 152, 112, "#ff3a1a", 0.42, -60)
    braises = []
    rnd = random.Random(6)
    for i in range(12):
        n = Noeud((320, 190, 30), p)
        o = boule(n, 320, 190, 30, rnd.uniform(1.8, 3.8), lum(rnd.choice(("#ffd24a", "#ff8a2a", "#ff5a2a"))), n=12)
        o.visible_shadow = False
        braises.append((n, i / 12, rnd.uniform(-74, 74)))

    def anime(k):
        m.tour = 28 * onde(k)
        cos = math.cos(math.radians(m.tour))
        for i, (n, x, feu) in enumerate(feux):
            n.pose(dx=x * (cos - 1), taille=1 + 0.09 * onde(k, 2, i * 0.37))
            feu.anime((k + i * 0.29) % 1)
        for q, o in enumerate(veine):
            tours = [j / 33 for j in range(34)]
            retube(o, m, [(320 + 8 * math.cos(TAU * (3 * u + q / 2 + k)), 382 - 132 * u, 8 * math.sin(TAU * (3 * u + q / 2 + k))) for u in tours])
            o.data.bevel_depth = 0.023 * (1 + 0.3 * onde(k, 2, q / 2))
        oeil.pose(taille=1 + 0.07 * onde(k, 3))
        lueur.scale = (1.12 + 0.08 * onde(k, 3),) * 3
        for n, q, x in braises:
            f = (k + q) % 1
            n.pose(dx=x * (0.7 + 0.3 * f) + 6 * math.sin(f * TAU * 2), dy=30 - 170 * f, taille=math.sin(f * math.pi) ** 0.6)
    return 10, (320, 340), 0.94, anime


def moulin_vent(m, p):
    """Un moulin à vent en papier : quatre ailes pliées, deux couleurs par aile."""
    tourne(m, [(0, 190), (4.6, 191), (5.6, 396), (0, 399)], 318, mat("#fff6e6", 0.45, coat=0.4))
    for i in range(8):
        y = 250 + i * 18
        tube(m, [(318 + 5.6 * math.cos(a), y + a * 1.5, 5.6 * math.sin(a)) for a in (j / 8 * TAU for j in range(9))], 1.5, mat("#ff6f91", 0.4, coat=0.5))
    roue = Noeud((318, 190, 16), m)
    for i, (clair, sombre) in enumerate((("#ff5a7a", "#b81f45"), ("#ffc93a", "#c97a0a"), ("#3fc4d8", "#12788f"), ("#9a6bff", "#5427b8"))):
        aile = Noeud((318, 190, 16), roue)
        u, v, n = 8, 8, 0
        # La feuille part du moyeu, puis son coin se replie vers nous et revient au centre.
        som, tri = [], []
        for a in range(u + 1):
            for b in range(v + 1):
                s, t = a / u, b / v
                x, y = 74 * s * (1 - 0.5 * t * t * s), -74 * s * t * (1 - 0.14 * s)
                creux = 26 * math.sin(math.pi * min(1, t * 1.02)) * s ** 0.8
                som.append((318 + x, 190 + y, 16 + creux))
        for a in range(u):
            for b in range(v):
                n = a * (v + 1) + b
                tri.append((n, n + 1, n + v + 2, n + v + 1))
        o = maille(aile, som, tri, mat(clair, 0.35, coat=0.6, emit=0.12))
        o.modifiers.new("e", "SOLIDIFY").thickness = 0.018
        decoupe(aile, f"M 322 186 L 386 186 C 378 160 352 140 330 134 C 334 152 332 170 322 186 Z", 1.6, mat(sombre, 0.4, coat=0.4), 12, 0.6)
        tube(aile, [(326, 190, 18), (356, 190, 20), (391, 190, 18)], 1.6, mat("#fffaf0", 0.3, emit=0.2))
        aile.pose(penche=i * 90)
    boule(roue, 318, 190, 36, 11, metal("#ffd75a", 0.14), 11, 8)
    boule(roue, 315, 186, 43, 3, lum(WHITE), 2.2, 1.4, n=12)
    vent = Eclats(p, [(232, 150, 12), (402, 132, 14), (388, 262, 11), (246, 250, 13), (322, 88, 11)], "#ffffff")

    def anime(k):
        m.tour = 16 * onde(k)
        roue.pose(penche=90 * (2 * k + 0.12 * onde(k)))
        vent.anime(k)
    return 9, (318, 352), 0.95, anime


def cierge(m, p):
    """Un cierge magique : sa tête crépite, des étincelles jaillissent en gerbe."""
    tube(m, [(318, 396, 0), (318, 300, 0), (318, 196, 0)], 2.6, metal("#c3cad9", 0.2))
    tourne(m, [(0, 196), (5, 200), (6, 232), (5.4, 290), (3, 296), (0, 297)], 318, mat("#6b6f7c", 0.85))
    tourne(m, [(0, 190), (5.6, 193), (6.6, 204), (6, 214), (0, 216)], 318, lum("#ffb03a", 1.3))
    poignee_ = [(0, 366), (6, 367), (6.6, 394), (0, 397)]
    tourne(m, poignee_, 318, mat("#d8323a", 0.35, coat=0.7))
    for y in (372, 388):
        tore(m, 318, y, 0, 6.6, 1.5, metal("#ffd75a", 0.15), True)
    grand, moyen = halo(p, 318, 194, 112, "#ff9a2e", 0.5, -50), halo(p, 318, 194, 56, "#ffe9a8", 0.85, 20)
    coeur = Noeud((318, 194, 30), p)
    for pointes, r, c in ((8, 34, "#fff2c2"), (6, 22, "#ffffff")):
        decoupe(coeur, star(318, 194, r, 0.28, points=pointes), 1.6, lum(c, 1.4), 30, 0.5).visible_shadow = False
    rnd, traits = random.Random(21), []
    for i in range(64):
        a = i * 2.39996
        n = Noeud((318, 194, 20), p)
        long = rnd.uniform(13, 26)
        o = tube(n, [(318, 194, 20), (318, 194 - long * 0.5, 20), (318, 194 - long, 20)], 1.5, lum(rnd.choice(("#fff6cf", "#ffd75a", "#ffb03a", "#ffffff")), 1.5), (0.3, 1, 1.5))
        o.visible_shadow = False
        etoile = None
        if i % 3 == 0:
            etoile = Noeud((318, 194, 24), p)
            decoupe(etoile, star(318, 194, rnd.uniform(6, 10), 0.24, points=4), 1.2, lum("#fff6cf", 1.4), 24, 0.4).visible_shadow = False
        traits.append((n, etoile, a, rnd.uniform(58, 108), rnd.random(), rnd.choice((2, 3))))

    def anime(k):
        m.tour = 20 * onde(k)
        coeur.pose(penche=45 * onde(k, 1), taille=1 + 0.22 * onde(k, 5) + 0.1 * onde(k, 8))
        grand.scale = (1.12 + 0.1 * onde(k, 4),) * 3
        moyen.scale = (0.56 + 0.07 * onde(k, 7),) * 3
        for n, etoile, a, loin, q, fois in traits:
            f = (k * fois + q) % 1
            r = loin * (1 - (1 - f) ** 2)
            x, y = math.sin(a) * r, -math.cos(a) * r + 30 * f * f
            vx, vy = math.sin(a) * loin * 2 * (1 - f), -math.cos(a) * loin * 2 * (1 - f) + 60 * f
            n.pose(dx=x, dy=y, penche=math.degrees(math.atan2(vx, -vy)), taille=min(1, f * 8) * (1 - f) ** 0.6, haut=1.25 - 0.6 * f)
            if etoile:
                etoile.pose(dx=x, dy=y, taille=max(0, math.sin(min(1, max(0, f - 0.45) / 0.55) * math.pi)), penche=90 * f)
    return 13, (318, 380), 0.85, anime


def sablier(m, p):
    """Un sablier : le sable file, et l'heure se retourne une fois par boucle."""
    x = 318
    or_, bois = metal("#ffcf4a", 0.14), mat("#7a3f22", 0.35, coat=0.7)
    for s in (-1, 1):
        y = 310 + s * 78
        tourne(m, [(0, y - 9), (46, y - 9), (50, y - 5), (50, y + 5), (46, y + 9), (0, y + 9)], x, bois)
        tore(m, x, y - s * 9, 0, 40, 3.4, or_, True)
        tourne(m, [(0, y + min(0, s * 15)), (20, y + min(0, s * 15) + (0 if s < 0 else 9)), (20, y + max(0, s * 15) - (0 if s > 0 else 9)), (0, y + max(0, s * 15))], x, or_)
    for i in range(3):
        a = math.radians(30 + i * 120)
        px, pz = x + 42 * math.cos(a), 42 * math.sin(a)
        tourne(m, [(0, 238), (4, 239), (3, 262), (5, 300), (6, 310), (5, 320), (3, 358), (4, 381), (0, 382)], px, or_, pz, 18)
    gorge = lambda t: 4.5 + 30 * math.sin(min(1, abs(t) * 1.12) * math.pi / 2) ** 1.5 if abs(t) < 0.9 else 34.5 - 40 * (abs(t) - 0.9)
    verre = tourne(m, [(gorge(t), 310 + 68 * t) for t in (i / 24 - 1 for i in range(49))], x, voile("#dff4ff", 0.1, 0.72), n=48, arrondi=False)
    verre.visible_shadow = False
    sable = mat("#ffa63c", 0.7, 0, 0.35)

    def tas(noeud):
        me = bpy.data.meshes.new("s")
        n, rangs = 32, 14
        me.from_pydata([(0, 0, 0)] * (n * rangs), [], [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for j in range(rangs - 1) for i in range(n)] + [tuple(range(n))[::-1], tuple(range((rangs - 1) * n, rangs * n))])
        return me, pose_objet(bpy.data.objects.new("s", me), noeud, sable), n, rangs

    def forme(t, a, b, creux):
        """Le sable entre les hauteurs `a` et `b` (de -1 à 1), sa surface creusée ou bombée."""
        me, o, n, rangs = t
        pts = []
        for j in range(rangs):
            u = j / (rangs - 1)
            if u < 0.5:  # la surface, du milieu vers le verre
                v = u * 2
                r, y = max(0.2, gorge(a) * 0.93 * v), a + creux * (1 - v) * 0.3
            else:
                v = (u - 0.5) * 2
                y = a + (b - a) * v
                r = max(0.2, gorge(y) * 0.93)
            pts += [(x + r * math.cos(i / n * TAU), 310 + 68 * y, r * math.sin(i / n * TAU)) for i in range(n)]
        for v, q in zip(me.vertices, pts):
            v.co = vec(*q)
        me.update()
    haut, bas = tas(m), tas(m)
    filet = tube(m, [(x, 310, 0), (x, 340, 0), (x, 370, 0)], 1.9, lum("#ffc45a"))
    boule(m, x - 20, 268, 27, 4, lum(WHITE), 12, 2, 14)
    halo(p, x, 310, 104, "#ffc45a", 0.34, -60)
    grains_ = Eclats(p, [(246, 236, 13), (392, 262, 15), (252, 372, 11), (388, 380, 13), (322, 196, 12)], "#ffe9a8")

    def anime(k):
        # Le sable tombe pendant les quatre cinquièmes de la boucle, puis le sablier se retourne.
        f = min(1, k / 0.8)
        g = max(0, (k - 0.8) / 0.2)
        g = g * g * (3 - 2 * g)
        m.penche, m.tour = 180 * g, 24 * onde(k)
        forme(haut, -0.62 + 0.57 * f ** 0.8, 0.0, 0.7 * min(1, f * 6) * (1 - f))
        # En se retournant, le tas glisse contre la gorge : la boucle repart de là.
        forme(bas, (0.948 - 0.328 * f ** 0.8) * (1 - g), 0.97 - 0.35 * g, -0.6 * min(1, f * 6) * (1 - f))
        haut[1].hide_render = f >= 1
        filet.hide_render = not 0.01 < f < 0.99
        grains_.anime(k)
    return 8, (318, 310), 0.86, anime


def boule_cristal(m, p):
    """Une boule de cristal : une nébuleuse y tourne, sur un socle d'or ciselé."""
    x, y = 318, 262
    or_ = metal("#ffcf4a", 0.14)
    tourne(m, [(0, 322), (34, 324), (38, 330), (26, 340), (22, 352), (34, 366), (46, 372), (48, 382), (0, 384)], x, mat("#4a2a86", 0.3, coat=0.8))
    for r, h, g in ((36, 325, 4), (24, 347, 3), (47, 377, 3.4)):
        tore(m, x, h, 0, r, g, or_, True)
    griffes = Noeud((x, 322, 0), m)
    for i in range(5):
        a = i / 5 * TAU + 0.3
        tube(griffes, [(x + r * math.cos(a), h, r * math.sin(a)) for r, h in ((30, 332), (48, 318), (57, 298), (55, 282))], 4, or_, (1.3, 1.2, 0.9, 0.4))
        boule(griffes, x + 47 * math.cos(a), 374, 47 * math.sin(a), 4, mat("#ff5a9a", 0.1, 0, 0.35, coat=1))
    boule(p, x, y + 8, -54, 54, lum("#1a0d4a"), 54, 5)
    halo(p, x, y, 100, "#a86bff", 0.5, -70)
    # Des bras de spirale en grains de lumière, et une brume qui respire.
    nebuleuse, rnd = Noeud((x, y, 0), p), random.Random(8)
    for i in range(170):
        u = (i / 170) ** 0.62
        a = i % 3 / 3 * TAU + u * 4.4 + rnd.uniform(-0.26, 0.26)
        r = 46 * u
        boule(nebuleuse, x + r * math.cos(a), y + rnd.uniform(-5, 5) * (1 - u), r * math.sin(a), rnd.uniform(1.1, 3.1) * (1.2 - 0.5 * u), lum(("#fff2ff", "#ff9ae8", "#b48bff", "#6fd8ff")[min(3, int(u * 3.4 + rnd.random() * 0.8))], 1.25), n=8).visible_shadow = False
    boule(nebuleuse, x, y, 0, 7.5, lum("#fff6e0", 1.4)).visible_shadow = False
    brumes = []
    for i, (dx, dy, r, c) in enumerate(((-18, 12, 26, "#ff6ad0"), (20, -14, 28, "#4a8bff"), (4, 22, 22, "#b46bff"))):
        brumes.append((halo(p, x + dx, y + dy, r, c, 0.5, 20), r, i))
    verre = boule(m, x, y, 0, 58, voile("#d8c8ff", 0.06, 0.62), n=64)
    verre.visible_shadow = False
    boule(p, x - 24, y - 30, 50, 13, lum(WHITE), 6.5, 3, -38).visible_shadow = False
    boule(p, x - 38, y - 12, 44, 4, lum(WHITE), 3, 2).visible_shadow = False
    boule(p, x + 30, y + 32, 42, 11, lum("#d8b8ff", 1), 2.4, 2, -42).visible_shadow = False
    etoiles = Eclats(p, [(300, 236, 9), (344, 282, 11), (244, 200, 15), (398, 216, 13), (338, 234, 8), (392, 318, 12), (240, 300, 11)], "#ffe9ff", 62)

    def anime(k):
        griffes.pose(tour=72 * k)
        m.tour = 0
        nebuleuse.pose(tour=-120 * k, avant=34, penche=10 * onde(k))
        for o, r, i in brumes:
            o.scale = (r / 100 * (1.1 + 0.25 * onde(k, 1, i / 3)),) * 3
        etoiles.anime(k)
    return 8, (318, 352), 0.98, anime


def meduse(m, p):
    """Une méduse lumineuse qui nage : sa cloche pulse, ses bras suivent."""
    x, y = MAIN
    corps = Noeud((x, y - 30, 0), m)
    n, rangs = 48, 15
    fond = halo(p, x, y - 30, 104, "#6a8bff", 0.5, -80)

    def cloche(c, alpha, bord_, taille):
        me = bpy.data.meshes.new("c")
        me.from_pydata([(0, 0, 0)] * (n * rangs), [], [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for j in range(rangs - 1) for i in range(n)])
        o = pose_objet(bpy.data.objects.new("c", me), corps, voile(c, alpha, bord_))
        o.visible_shadow = False
        return me, taille

    def gonfle(c, serre):
        me, z = c
        for j in range(rangs):
            u = j / (rangs - 1)
            a = u * 1.95
            r = 55 * z * math.sin(a) ** 0.9 * (1 - serre * u ** 2) if a > 0 else 0.1
            h = -46 * z * math.cos(a) * (1 + serre * 0.5)
            for i in range(n):
                t = i / n * TAU
                pli = 1 + 0.07 * u ** 5 * math.cos(8 * t)
                me.vertices[j * n + i].co = vec(r * pli * math.cos(t), h + 4 * u ** 6 * math.cos(8 * t), r * pli * math.sin(t))
        me.update()
    cloches = [cloche("#7fa8ff", 0.34, 0.9, 1), cloche("#ff8ae8", 0.42, 0.72, 0.72)]
    for i in range(4):
        t = i / 4 * TAU + 0.4
        tore(corps, x + 15 * math.cos(t), y - 52, 15 * math.sin(t), 9, 3, lum("#ffd0fa", 1.15), True).visible_shadow = False
    boule(corps, x, y - 56, 0, 9, lum("#fff2ff", 1.3)).visible_shadow = False
    perles = []
    for i in range(16):
        b = Noeud((x, y - 30, 0), corps)
        boule(b, x, y - 30, 0, 3, lum(("#9ff0ff", "#ffe0ff")[i % 2], 1.4), n=10).visible_shadow = False
        perles.append((b, i / 16 * TAU))
    bras, fils = [], []
    for i in range(5):
        t = i / 5 * TAU + 0.2
        o = tube(corps, [(x, y, 0)] * 8, 5.4, lum(("#ffb0f0", "#c9a0ff", "#ffd0f6")[i % 3], 1.05, 0.9), (1, 1.5, 1.2, 1.4, 1, 1.1, 0.7, 0.15))
        o.visible_shadow = False
        bras.append((o, t))
    for i in range(14):
        t = i / 14 * TAU
        o = tube(corps, [(x, y, 0)] * 8, 1.5, lum(("#8fd8ff", "#b8a0ff")[i % 2], 1.2), (1.3, 1.1, 1, 0.9, 0.8, 0.7, 0.5, 0.2))
        o.visible_shadow = False
        fils.append((o, t))
    boule(corps, x - 21, y - 58, 40, 9, lum(WHITE, 1, 0.9), 4.4, 2, -38).visible_shadow = False
    rnd, plancton = random.Random(3), []
    for i in range(16):
        b = Noeud((x, y, 20), p)
        boule(b, x, y, 20, rnd.uniform(1.8, 4), lum(rnd.choice(("#bff0ff", "#ffd0fa", "#ffffff")), 1.2), n=10).visible_shadow = False
        plancton.append((b, i / 16, rnd.uniform(-88, 88)))

    def anime(k):
        # Un battement vif, un long relâchement, deux fois par boucle.
        b = (2 * k) % 1
        serre = math.sin(min(1, b / 0.34) * math.pi / 2) ** 2 if b < 0.34 else (0.5 + 0.5 * math.cos((b - 0.34) / 0.66 * math.pi))
        serre = 0.06 + 0.3 * serre
        corps.pose(dy=-9 * onde(k, 2, 0.58) + 4, penche=6 * onde(k), dx=5 * onde(k, 1, 0.2))
        for c in cloches:
            gonfle(c, serre)
        bas = y - 30 + 17
        large = 51 * (1 - serre * 0.92)
        for o, t in perles:
            o.pose(dx=large * math.cos(t), dz=large * math.sin(t), dy=15 + 3 * math.cos(8 * t), taille=1 + 0.35 * onde(k, 2, t / TAU))
        for o, t in bras:
            pts = []
            for j in range(8):
                u = j / 7
                r = 11 * (1 - 0.4 * u) + 9 * u * math.sin(TAU * (2 * k - 0.8 * u) + t * 2)
                pts.append((x + r * math.cos(t) + 9 * u * math.sin(TAU * (k - 0.5 * u) + t), y - 44 + 112 * u * (1 - 0.16 * math.sin(TAU * (2 * k - 0.2))), r * math.sin(t)))
            retube(o, corps, pts, (1, 1.5, 1.2, 1.5, 1, 1.2, 0.7, 0.1))
        for o, t in fils:
            pts = []
            for j in range(8):
                u = j / 7
                r = large * (1 - 0.3 * u) + 8 * u * math.sin(TAU * (2 * k - 0.9 * u) + t * 3)
                pts.append((x + r * math.cos(t) + 10 * u * u * math.sin(TAU * (k - 0.4 * u)), bas + 88 * u * (0.8 + 0.2 * math.cos(t * 5)), r * math.sin(t)))
            retube(o, corps, pts, (1.3, 1.1, 1, 0.9, 0.8, 0.7, 0.5, 0.2))
        fond.scale = (1 + 0.08 * onde(k, 2, 0.1),) * 3
        for o, q, h in plancton:
            f = (k + q) % 1
            o.pose(dx=h + 8 * math.sin(TAU * (f + q)), dy=78 - 170 * f, taille=math.sin(f * math.pi) * (0.8 + 0.4 * onde(k, 3, q)))
    return 0, MAIN, 1.0, anime


def phenix(m, p):
    """Un petit phénix qui vole sur place : ses ailes et sa traîne sont de feu."""
    x, y = MAIN[0], MAIN[1] - 12
    corps = Noeud((x, y, 0), m)
    fond, fond2 = halo(p, x, y - 4, 116, "#ff7a1f", 0.5, -90), halo(p, x, y - 6, 62, "#ffe08a", 0.6, -80)
    rouge, orange, jaune, creme = mat("#f0341c", 0.35, 0, 0.3, coat=0.5), mat("#ff7a1f", 0.35, 0, 0.35, coat=0.5), mat("#ffc23a", 0.35, 0, 0.45, coat=0.5), mat("#fff0b8", 0.4, 0, 0.5)
    plume = lambda l, w: f"M 0 0 C {l * 0.25} {-w} {l * 0.75} {-w * 1.05} {l} {-w * 0.15} C {l * 0.8} {w * 0.55} {l * 0.3} {w * 0.7} 0 0 Z"
    ailes = []
    for s in (-1, 1):
        epaule = Noeud((x + s * 11, y - 8, -4), corps)
        main_ = Noeud((x + s * 37, y - 20, -4), epaule)
        # Les rémiges, des plus longues, au bout, aux plus courtes ; puis deux rangs de couvertures.
        for noeud, ox, oy, rangee in ((main_, 37, -20, ((-52, 64, 10), (-36, 64, 10), (-20, 60, 10), (-3, 54, 10), (14, 48, 9.5))), (epaule, 15, -10, ((-24, 42, 9.5), (-6, 50, 10), (11, 50, 10), (28, 46, 9.5), (45, 40, 9), (62, 33, 8.5)))):
            for i, (a, l, w) in enumerate(rangee):
                for z, k, mt in ((-8, 1, rouge), (-4.5, 0.74, orange), (-1, 0.46, jaune)):
                    d = move(path(plume(l * k, w * (0.72 + 0.28 * k))), a, (0, 0), (ox, oy))
                    d = [(v if j % 2 else v * s) + (y if j % 2 else x) for j, v in enumerate(d)]
                    decoupe(noeud, d, 2.2, mt, z + i * 0.35, 0.9).visible_shadow = False
        tube(epaule, [(x + s * 9, y - 6, 0), (x + s * 24, y - 20, 2), (x + s * 38, y - 21, 1)], 6, rouge, (1.3, 1.1, 0.9))
        tube(main_, [(x + s * 37, y - 21, 1), (x + s * 50, y - 34, 1), (x + s * 62, y - 54, 0)], 4.6, rouge, (1.15, 0.9, 0.3))
        ailes.append((epaule, main_, s))
    boule(corps, x, y + 2, 2, 18, rouge, 25, 17, 0, 36)
    boule(corps, x, y + 7, 8, 13, orange, 18, 13)
    boule(corps, x, y + 11, 13, 8.5, jaune, 11, 9.5)
    tete = Noeud((x, y - 20, 4), corps)
    boule(tete, x, y - 33, 6, 17.5, rouge, 16.5, 16.5, n=36)
    for s in (-1, 1):
        boule(tete, x + s * 8, y - 29, 13, 8, creme, 8, 6)
        boule(tete, x + s * 8, y - 33.5, 18.4, 4.3, mat("#2a0a10", 0.08, coat=1), 5.6, 3)
        boule(tete, x + s * 8 - 1.5, y - 36, 21, 1.6, lum(WHITE), n=10)
    bec = tourne_z(tete, x, y - 27, [(5.4, 17), (4, 24), (1.6, 30), (0, 32)], mat("#ffb52e", 0.25, 0, 0.2, coat=0.8))
    bec.scale = (1, 1, 1)
    huppe = [Feu(tete, x + dx, y - 44 + abs(dx) * 0.35, h, 2 - abs(dx) * 0.2, ("#f0341c", "#ff8a1f", "#ffe27a")) for dx, h in ((0, 36), (-9, 25), (9, 25))]
    traine = []
    for i, (a, l) in enumerate(((-40, 74), (-20, 94), (0, 108), (20, 94), (40, 74))):
        for w, c, z, k in ((6.8, rouge, -10, 1), (4.2, orange, -6, 0.9), (1.9, jaune, -2, 0.82)):
            o = tube(corps, [(x, y, 0)] * 7, w, c, (0.6, 1, 1.1, 1.15, 1, 0.8, 0.1))
            o.visible_shadow = False
            traine.append((o, a, l * k, z, i))
        oeil = Noeud((x, y, 0), corps)
        d = f"M {x} {y - 15} C {x + 11} {y - 5} {x + 9} {y + 9} {x} {y + 12} C {x - 9} {y + 9} {x - 11} {y - 5} {x} {y - 15} Z"
        for k, c, z in ((1, rouge, 2), (0.72, orange, 4), (0.42, lum("#fff0b0", 1.2), 6)):
            decoupe(oeil, move(path(d), 0, (x, y), size=k), 2.4, c, z, 0.9).visible_shadow = False
        traine.append((oeil, a, l, 0, i))
    rnd, braises = random.Random(17), []
    for i in range(26):
        b = Noeud((x, y, 24), p)
        r, c = rnd.uniform(5, 10), lum(rnd.choice(("#fff0b0", "#ffc23a", "#ff8a1f", "#ff5a2a")), 1.25)
        o = decoupe(b, star(x, y, r, 0.3, points=4), 1.2, c, 24, 0.4) if i % 3 == 0 else boule(b, x, y, 24, r * 0.36, c, n=10)
        o.visible_shadow = False
        braises.append((b, i / 26, rnd.uniform(-88, 88)))

    def anime(k):
        bat = onde(k, 3)
        corps.pose(dy=-7 * onde(k, 3, -0.2), penche=4 * onde(k), tour=14 * onde(k, 1, 0.25))
        for e, mn, s in ailes:
            e.pose(penche=s * -(6 + 24 * bat), tour=s * 10 * onde(k, 3, 0.25))
            mn.pose(penche=s * -(4 + 24 * onde(k, 3, -0.13)))
        tete.pose(penche=5 * onde(k, 1, 0.3), dy=2 * onde(k, 3, 0.1))
        for i, f in enumerate(huppe):
            f.anime((k + i * 0.3) % 1)
        for o, a, l, z, i in traine:
            def point(u):
                t = math.radians(a * (0.35 + 0.65 * u)) + 0.3 * u * math.sin(TAU * (k - 0.5 * u) + i * 0.7)
                return x + math.sin(t) * l * u, y + 18 + math.cos(t) * l * u * 0.94, z - 4 * u
            if isinstance(o, Noeud):
                (ax, ay, _), (bx, by, bz) = point(0.9), point(1)
                o.pose(dx=bx - x, dy=by - y, dz=bz, penche=math.degrees(math.atan2(-(bx - ax), by - ay)), taille=1 + 0.08 * onde(k, 3, i / 5))
            else:
                retube(o, corps, [point(j / 6) for j in range(7)], (0.6, 1, 1.1, 1.15, 1, 0.8, 0.1))
        fond.scale = (1.16 + 0.08 * onde(k, 3),) * 3
        fond2.scale = (0.62 + 0.05 * onde(k, 5),) * 3
        for b, q, h in braises:
            f = (k + q) % 1
            b.pose(dx=h + 9 * math.sin(TAU * (2 * f + q)), dy=70 - 150 * f, taille=math.sin(f * math.pi) * (0.8 + 0.4 * onde(k, 4, q)), penche=140 * f)
    return 0, MAIN, 1.0, anime


OUTILS = {
    "Guimauve": guimauve, "Micro": micro, "Tasse": tasse, "Manette": manette, "Marteau": marteau, "Clé à molette": cle, "Baguette": baguette,
    "Guitare": guitare, "Épée": epee, "Ballon": ballon, "Trident": trident, "Faux": faux, "Sabre néon": sabre, "Sceptre": sceptre,
    "Galaxie": galaxie, "Dragonnet": dragonnet, "Parapluie": parapluie, "Canne à pêche": canne, "Livre": livre, "Pizza": pizza, "Glace": glace,
    "Lanterne": lanterne, "Appareil photo": photo, "Pinceau": pinceau, "Drapeau": drapeau, "Bouclier": bouclier, "Potion": potion,
    "Foudre": foudre, "Comète": comete,
    "Bouquet": bouquet, "Miroir": miroir_main, "Sac à main": sac, "Rouge à lèvres": rouge, "Éventail": eventail, "Barbe à papa": barbapapa,
    "Bubble tea": bubbletea, "Nounours": nounours, "Rose éternelle": rose_eternelle, "Pop-corn": popcorn, "Hache": hache, "Arc": arc,
    "Loupe": loupe, "Téléphone": telephone, "Radio": radio, "Trophée": trophee, "Chaton": chaton, "Fée": fee,
    "Trident des enfers": trident_enfers,
    "Moulin à vent": moulin_vent, "Cierge magique": cierge, "Sablier": sablier, "Boule de cristal": boule_cristal, "Méduse": meduse, "Phénix": phenix,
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

"""Ce que partagent les outils qui modélisent « Loup-garou » avec Blender (`bpy`)."""
import math
import random

import bpy
import numpy as np
from mathutils import Euler, Matrix, Vector


def lin(c, k=1.0):
    """Une couleur `#rrggbb`, en lumière linéaire."""
    c = c.lstrip("#")
    f = lambda v: v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    return tuple(f(int(c[i:i + 2], 16) / 255) * k for i in (0, 2, 4)) + (1,)


def neuf(w, h, finesse, transparent=True):
    """Une scène vide, prête à rendre sans carte graphique."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    MATS.clear()
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.device = "CPU"
    s.cycles.samples = finesse
    s.cycles.use_denoising = True
    s.cycles.max_bounces = 5
    s.cycles.caustics_reflective = s.cycles.caustics_refractive = False
    s.view_settings.view_transform = "Standard"
    s.render.film_transparent = transparent
    s.render.resolution_x, s.render.resolution_y = w, h
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGBA"
    s.render.use_persistent_data = True
    s.world = bpy.data.worlds.new("ciel")
    s.world.use_nodes = True
    return s


def ciel(couleur, force):
    fond = next(n for n in bpy.context.scene.world.node_tree.nodes if n.type == "BACKGROUND")
    fond.inputs[0].default_value = lin(couleur)
    fond.inputs[1].default_value = force


def vue(oeil, cible, focale):
    cam = bpy.data.cameras.new("vue")
    cam.lens, cam.clip_end = focale, 900
    o = bpy.data.objects.new("vue", cam)
    o.location = oeil
    o.rotation_euler = (Vector(cible) - Vector(oeil)).to_track_quat("-Z", "Y").to_euler()
    s = bpy.context.scene
    s.collection.objects.link(o)
    s.camera = o
    return o


def camera(plan):
    """La caméra d'une salle, retrouvée dans sa projection."""
    p = np.array(plan["vue"])
    oeil = -np.linalg.solve(p[:, :3], p[:, 3])
    loin = p[2, :3]
    droite = p[0, :3] - loin / 2
    focale = np.linalg.norm(droite)
    droite = droite / focale
    o = vue(oeil, oeil + loin, focale * 36)
    haut = np.cross(droite, loin)
    o.matrix_world = Matrix([[droite[i], haut[i], -loin[i], oeil[i]] for i in range(3)] + [[0, 0, 0, 1]])
    o.data.sensor_fit, o.data.sensor_width = "HORIZONTAL", 36
    return o


def rendre(chemin):
    s = bpy.context.scene
    s.render.filepath = str(chemin)
    bpy.ops.render.render(write_still=True)


def lampe(lieu, couleur, force, rayon=0.3, sorte="POINT", cible=None, taille=None):
    l = bpy.data.lights.new("l", sorte)
    l.energy, l.color = force, lin(couleur)[:3]
    if sorte == "SUN":
        l.angle = rayon
    elif sorte == "AREA":
        l.size = taille or 1
    else:
        l.shadow_soft_size = rayon
    if sorte == "SPOT":
        l.spot_size, l.spot_blend = taille or 1.0, 0.7
    o = bpy.data.objects.new("l", l)
    o.location = lieu
    if cible is not None:
        o.rotation_euler = (Vector(cible) - Vector(lieu)).to_track_quat("-Z", "Y").to_euler()
    bpy.context.scene.collection.objects.link(o)
    return o


MATS = {}


def mat(couleur, rough=0.6, metal=0.0, glow=0.0, bump=0.0, grain=6.0, autre=None, sss=0.0, verre=0.0, vernis=0.0):
    """Une matière ; `autre` la marbre d'une seconde couleur."""
    cle = (couleur, rough, metal, glow, bump, grain, autre, sss, verre, vernis)
    if cle in MATS:
        return MATS[cle]
    m = bpy.data.materials.new("m")
    m.use_nodes = True
    nt = m.node_tree
    b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    b.inputs["Base Color"].default_value = lin(couleur)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    b.inputs["Coat Weight"].default_value = vernis
    if verre:
        b.inputs["Transmission Weight"].default_value = verre
        b.inputs["IOR"].default_value = 1.2
    if sss:
        b.inputs["Subsurface Weight"].default_value = sss
        b.inputs["Subsurface Radius"].default_value = (0.5, 0.25, 0.12)
        b.inputs["Subsurface Scale"].default_value = 0.35
    if glow:
        b.inputs["Emission Color"].default_value = lin(couleur)
        b.inputs["Emission Strength"].default_value = glow
    if bump or autre:
        t, geo = nt.nodes.new("ShaderNodeTexNoise"), nt.nodes.new("ShaderNodeNewGeometry")
        t.inputs["Scale"].default_value = grain
        t.inputs["Detail"].default_value = 5
        nt.links.new(geo.outputs["Position"], t.inputs["Vector"])
        if bump:
            bu = nt.nodes.new("ShaderNodeBump")
            bu.inputs["Strength"].default_value = bump
            nt.links.new(t.outputs[0], bu.inputs["Height"])
            nt.links.new(bu.outputs[0], b.inputs["Normal"])
        if autre:
            r = nt.nodes.new("ShaderNodeValToRGB")
            e = r.color_ramp.elements
            e[0].position, e[0].color = 0.36, lin(couleur)
            e[1].position, e[1].color = 0.66, lin(autre)
            nt.links.new(t.outputs[0], r.inputs[0])
            nt.links.new(r.outputs[0], b.inputs["Base Color"])
    MATS[cle] = m
    return m


def degrade(bas, haut, z0, z1, rough=0.5, sss=0.0, glow=0.0, bump=0.0, grain=8.0, objet=True):
    """Une matière qui change de couleur avec la hauteur (de l'objet, ou de la scène)."""
    m = mat(bas, rough, sss=sss, bump=bump, grain=grain).copy()
    nt = m.node_tree
    b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    co, sep = nt.nodes.new("ShaderNodeTexCoord" if objet else "ShaderNodeNewGeometry"), nt.nodes.new("ShaderNodeSeparateXYZ")
    rg, rp = nt.nodes.new("ShaderNodeMapRange"), nt.nodes.new("ShaderNodeValToRGB")
    rg.inputs["From Min"].default_value, rg.inputs["From Max"].default_value = z0, z1
    e = rp.color_ramp.elements
    e[0].color, e[1].color = lin(bas), lin(haut)
    nt.links.new(co.outputs["Object" if objet else "Position"], sep.inputs[0])
    nt.links.new(sep.outputs["Z"], rg.inputs[0])
    nt.links.new(rg.outputs[0], rp.inputs[0])
    nt.links.new(rp.outputs[0], b.inputs["Base Color"])
    if glow:
        nt.links.new(rp.outputs[0], b.inputs["Emission Color"])
        b.inputs["Emission Strength"].default_value = glow
    return m


def objet(sommets, faces, m, ou=None, lisse=False, rond=0.0, subdiv=0):
    """Un maillage donné par ses points."""
    me = bpy.data.meshes.new("o")
    me.from_pydata([tuple(v) for v in sommets], [], faces)
    me.materials.append(m)
    me.update()
    o = bpy.data.objects.new("o", me)
    bpy.context.scene.collection.objects.link(o)
    if ou is not None:
        o.matrix_world = ou
    if lisse:
        me.polygons.foreach_set("use_smooth", [True] * len(me.polygons))
    if rond:
        b = o.modifiers.new("b", "BEVEL")
        b.width, b.segments, b.limit_method = rond, 2, "ANGLE"
    if subdiv:
        q = o.modifiers.new("s", "SUBSURF")
        q.levels = q.render_levels = subdiv
    return o


def place(x, y, z, rx=0.0, ry=0.0, rz=0.0, k=1.0):
    e = k if isinstance(k, (tuple, list)) else (k, k, k)
    return Matrix.Translation((x, y, z)) @ Euler((rx, ry, rz)).to_matrix().to_4x4() @ Matrix.Diagonal((*e, 1))


class Lot:
    """Beaucoup de pavés, réunis en un maillage par matière."""

    def __init__(self, ou=None):
        self.ou = ou or Matrix.Identity(4)
        self.tas = {}

    def pave(self, m, x, y, z, w, d, h, rx=0.0, ry=0.0, rz=0.0):
        """Centré en x et y, posé à la hauteur z."""
        self.brut(m, place(x, y, z + h / 2, rx, ry, rz), w, d, h)

    def brut(self, m, ou, w, d, h):
        v, f = self.tas.setdefault(m, ([], []))
        n, t = len(v), self.ou @ ou
        for a in (-0.5, 0.5):
            for b in (-0.5, 0.5):
                for c in (-0.5, 0.5):
                    v.append(t @ Vector((a * w, b * d, c * h)))
        for q in ((0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)):
            f.append([n + i for i in q])

    def poutre(self, m, a, b, e, p=None):
        """Une poutre d'un point à l'autre, épaisse de `e`, profonde de `p`."""
        a, b = Vector(a), Vector(b)
        ou = Matrix.Translation((a + b) / 2) @ (b - a).to_track_quat("Z", "Y").to_matrix().to_4x4()
        self.brut(m, ou, e, p or e, (b - a).length)

    def faces(self, m, points, faces):
        v, f = self.tas.setdefault(m, ([], []))
        n = len(v)
        v.extend(self.ou @ Vector(p) for p in points)
        f.extend([n + i for i in q] for q in faces)

    def pose(self, rond=0.02):
        return [objet(v, f, m, rond=rond) for m, (v, f) in self.tas.items()]


def tour(profil, m, ou=None, cotes=48, lisse=True, tordre=None, subdiv=0):
    """Un solide de révolution : `profil` donne ses rayons et ses hauteurs."""
    v, f = [], []
    for r, z in profil:
        for i in range(cotes):
            a = i / cotes * math.tau
            p = Vector((math.cos(a) * r, math.sin(a) * r, z))
            v.append(tordre(p) if tordre else p)
    for j in range(len(profil) - 1):
        for i in range(cotes):
            k = (i + 1) % cotes
            f.append([j * cotes + i, j * cotes + k, (j + 1) * cotes + k, (j + 1) * cotes + i])
    f.append(list(range(cotes))[::-1])
    f.append([(len(profil) - 1) * cotes + i for i in range(cotes)])
    return objet(v, f, m, ou, lisse, subdiv=subdiv)


def boule(m, x, y, z, r, k=(1, 1, 1), rx=0.0, ry=0.0, rz=0.0, fin=32, ou=None):
    n = fin // 2
    profil = [(max(0.002, math.sin(j / n * math.pi)) * r, -math.cos(j / n * math.pi) * r) for j in range(n + 1)]
    t = place(x, y, z, rx, ry, rz, k)
    return tour(profil, m, ou @ t if ou else t, fin)


def tuyau(m, points, r, ou=None, bout=None, fin=8):
    """Un trait en volume, qui s'affine de `r` à `bout`."""
    c = bpy.data.curves.new("t", "CURVE")
    c.dimensions, c.bevel_depth, c.bevel_resolution, c.use_fill_caps = "3D", 1.0, fin // 2, True
    s = c.splines.new("NURBS")
    s.points.add(len(points) - 1)
    for i, p in enumerate(points):
        s.points[i].co = (*p, 1)
        s.points[i].radius = r + ((bout if bout is not None else r) - r) * i / max(1, len(points) - 1)
    s.use_endpoint_u, s.order_u, s.resolution_u = True, min(4, len(points)), 10
    c.materials.append(m)
    o = bpy.data.objects.new("t", c)
    bpy.context.scene.collection.objects.link(o)
    if ou is not None:
        o.matrix_world = ou
    return o


def plaque(m, contours, epais, ou=None, rond=0.02):
    """Une forme plate, découpée dans une épaisseur : contours en x et z."""
    c = bpy.data.curves.new("p", "CURVE")
    c.dimensions, c.fill_mode, c.extrude, c.bevel_depth, c.bevel_resolution = "2D", "BOTH", epais / 2, rond, 3
    for tour_ in contours:
        s = c.splines.new("POLY")
        s.points.add(len(tour_) - 1)
        for i, (x, y) in enumerate(tour_):
            s.points[i].co = (x, y, 0, 1)
        s.use_cyclic_u = True
    c.materials.append(m)
    o = bpy.data.objects.new("p", c)
    bpy.context.scene.collection.objects.link(o)
    debout = Euler((math.pi / 2, 0, 0)).to_matrix().to_4x4()
    o.matrix_world = (ou if ou is not None else Matrix.Identity(4)) @ debout
    return o


def copie(o, ou):
    """Le même objet ailleurs, sans le recopier."""
    n = o.copy()
    bpy.context.scene.collection.objects.link(n)
    n.matrix_world = ou
    return n


__all__ = ["Euler", "Lot", "Matrix", "Vector", "boule", "bpy", "camera", "ciel", "copie", "degrade", "lampe", "lin", "mat", "math", "neuf", "objet", "place", "plaque", "random", "rendre", "tour", "tuyau", "vue"]

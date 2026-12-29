#!/usr/bin/env python3
"""Modélise les cartes du jeu « Qui a soufflé ? » et les rend d'avance, vues d'en haut.

    python3 tools/gen-refuge.py [refuge|phare|gare] [--essai]   (demande bpy et Pillow)
    python3 tools/gen-refuge.py --plan                          (les plans seuls, sans bpy)

Écrit `assets/jeux/refuge.webp`, `refuge-mini.webp` et `refuge.json`, et autant pour
chaque carte. Le plan donne les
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
FIN = 60  # points par case

# Une pièce : nom, x, y, largeur, hauteur, sol (sorte, couleurs), lumière (couleur, force),
# murs, bruit des pas, et ce qu'on y entend.
# Meubles : cases prises (x, y, largeur, hauteur). Leur dessin est dans `decor_…`.
# Corvées : le mini-jeu, ce qu'on fait, où l'on se tient, et ce qu'on y voit s'il a
# plusieurs habits. L'application compte sur les
# dix-huit premières du refuge et sur leur place : ne pas les déplacer.
# Cheminées : trois conduits de trois.
CARTES = {
    "refuge": {
        "taille": (50, 34), "murs": "#2a1a26",
        "pieces": [
            ("Observatoire", 2, 3, 12, 8, ("tapis", "#2c3766", "#36437c"), ("#8fb0ff", 1.0), "#4a5aa0", "bois", "observatoire"),
            ("Dortoir", 18, 3, 12, 7, ("bois", "#a4603f", "#8a4d33"), ("#ffb9a0", 0.9), "#c9806a", "bois", None),
            ("Cuisine", 35, 3, 13, 8, ("damier", "#e9cfa6", "#c9713f"), ("#ffd9a0", 1.0), "#e8b06a", "bois", "cuisine"),
            ("Serre", 2, 15, 10, 8, ("dalle", "#5d8a6b", "#4c7760"), ("#b8ffce", 0.9), "#77a98a", "terre", "serre"),
            ("Grande salle", 17, 13, 16, 10, ("bois", "#b97842", "#9c6136"), ("#ffb070", 1.0), "#a8553a", "bois", None),
            ("Atelier", 38, 15, 10, 8, ("bois", "#c39a5c", "#a98149"), ("#ffe0a8", 1.0), "#b98a50", "bois", "atelier"),
            ("Chaufferie", 2, 26, 12, 6, ("dalle", "#7c4a48", "#693c3e"), ("#ff8a66", 1.1), "#8a4c4a", "pierre", "chaufferie"),
            ("Réserve", 19, 26, 12, 6, ("bois", "#74558c", "#634878"), ("#e3b0ff", 0.9), "#8a6aa8", "pierre", None),
            ("Bûcher", 36, 26, 12, 6, ("neige", "#b9cfe6", "#a6bfda"), ("#bcdcff", 0.9), "#7f9cc0", "pierre", None),
        ],
        "couloirs": [
            (14, 6, 4, 2), (30, 6, 5, 2), (12, 18, 5, 2), (33, 18, 5, 2), (14, 28, 5, 2), (31, 28, 5, 2),
            (6, 11, 2, 4), (6, 23, 2, 3), (23, 10, 2, 3), (42, 11, 2, 4), (42, 23, 2, 3),
        ],
        "pris": [
            (7, 5, 2, 2),                                    # lunette
            (18, 3, 2, 1), (21, 3, 2, 2), (24, 3, 2, 2), (27, 3, 1, 2),    # commode, lits, table de nuit
            (35, 3, 8, 1), (39, 7, 3, 1), (47, 6, 1, 3),     # plan de travail, table, évier
            (3, 17, 3, 1), (3, 20, 3, 1), (9, 16, 2, 1), (9, 21, 2, 1),    # bacs
            (24, 17, 2, 2), (30, 20, 1, 1), (18, 21, 2, 1),  # grand feu, cloche, canapé
            (38, 15, 3, 1), (47, 18, 1, 2), (45, 21, 1, 1),  # établi, radio, meule
            (9, 26, 3, 2), (2, 29, 1, 2),                    # chaudière, pompe
            (20, 26, 4, 1), (28, 26, 2, 1), (19, 31, 2, 1), (30, 31, 1, 1), (25, 29, 1, 1),  # étagères, coffre, tonneaux
            (36, 26, 5, 1), (39, 29, 1, 1),                  # bûches, dynamo
        ],
        "corvees": [
            ("Pointer", "Suivre la comète", 8.0, 7.5, "comete"),
            ("Relier", "Relier les étoiles", 11.6, 3.7),
            ("Retenir", "Remonter la boîte à musique", 19.0, 4.5),
            ("Suivre", "Recoudre le tapis", 24.0, 7.4),
            ("Remplir", "Servir la soupe", 37.6, 4.5, "soupe"),
            ("Mouliner", "Moudre les épices", 41.0, 4.5),
            ("Frotter", "Faire la vaisselle", 46.5, 7.5, "assiette"),
            ("Attraper", "Attraper les lucioles", 4.5, 18.5),
            ("Peser", "Peser la récolte", 9.9, 17.5),
            ("Assembler", "Recoller la carte", 18.4, 14.4),
            ("Viser", "Planter des clous", 39.5, 16.5),
            ("Onde", "Capter la radio", 46.4, 19.0),
            ("Regler", "Régler la chaudière", 10.5, 28.5),
            ("Tuyaux", "Réparer la pompe", 3.6, 30.0),
            ("Ranger", "Ranger la réserve", 22.0, 27.5),
            ("Crocheter", "Ouvrir le coffre", 29.0, 27.5),
            ("Brancher", "Rebrancher la dynamo", 39.5, 30.5),
            ("Frotter", "Déblayer la neige", 46.4, 30.4, "neige"),
        ],
        "cheminees": [
            (3.6, 3.6, 0), (3.2, 15.6, 0), (13.0, 26.6, 0),
            (29.0, 3.6, 1), (31.0, 13.6, 1), (26.0, 26.6, 1),
            (45.4, 3.6, 2), (45.9, 15.6, 2), (46.9, 26.6, 2),
        ],
        "volets": [(5.8, 3.6), (44.7, 26.6)], "lanterne": (4.6, 26.6), "cloche": (30.5, 20.6), "feu": (25.0, 18.0),
    },
    "phare": {
        "taille": (46, 38), "murs": "#12262f",
        "pieces": [
            ("Hangar à bateau", 2, 3, 12, 7, ("bois", "#8f7a63", "#7b6853"), ("#ffe2b8", 1.0), "#5f8a96", "bois", "atelier"),
            ("Salle de la lampe", 18, 3, 11, 7, ("damier", "#f0e6d2", "#c8493c"), ("#fff0c0", 1.15), "#d8584a", "pierre", None),
            ("Poste de guet", 33, 3, 11, 7, ("tapis", "#234a5c", "#2d5c70"), ("#a8dcff", 1.0), "#3f7d94", "bois", "observatoire"),
            ("Jetée", 2, 13, 9, 13, ("bois", "#7f8f93", "#6b7b80"), ("#a9c8ff", 0.95), "#4d6f86", "bois", None),
            ("Salle commune", 15, 13, 15, 10, ("bois", "#b9824f", "#a06c3e"), ("#ffb878", 1.0), "#2f7f86", "bois", None),
            ("Jardin salé", 34, 13, 10, 9, ("herbe", "#5c8f56", "#4b7d4b"), ("#d0ffc0", 0.95), "#6d9c70", "terre", "serre"),
            ("Grotte", 2, 29, 13, 7, ("roche", "#4b5a78", "#3c4a66"), ("#7fd0ff", 1.0), "#56688c", "pierre", None),
            ("Cellier", 19, 28, 10, 7, ("dalle", "#8f7560", "#7c6450"), ("#ffcf98", 0.9), "#9a7a5c", "pierre", None),
            ("Machines", 33, 25, 11, 8, ("dalle", "#59616e", "#4b525f"), ("#ffb48a", 1.05), "#a85a3c", "pierre", "chaufferie"),
        ],
        "couloirs": [
            (14, 5, 4, 2), (29, 5, 4, 2), (5, 10, 2, 3), (22, 10, 2, 3), (38, 10, 2, 3), (11, 17, 4, 2), (30, 17, 4, 2),
            (5, 26, 2, 3), (38, 22, 2, 3), (22, 23, 2, 5), (15, 31, 4, 2), (29, 29, 4, 2),
        ],
        "pris": [
            (6, 5, 4, 2), (10, 3, 3, 1), (2, 8, 1, 2),       # barque, établi, rames
            (22, 5, 2, 2), (25, 3, 3, 1), (19, 3, 2, 1),     # lampe, lentille, bidons
            (37, 5, 2, 2), (42, 3, 2, 1),                    # longue-vue, radar
            (2, 16, 2, 1), (9, 22, 2, 1), (2, 23, 1, 2),     # voile, balance, caisses
            (22, 17, 2, 2), (28, 20, 1, 1), (16, 21, 2, 1), (28, 14, 2, 1), (15, 19, 1, 1),  # feu, cloche, canapé, tables
            (35, 15, 3, 1), (41, 15, 2, 1), (35, 20, 3, 1), (41, 19, 2, 2),  # bacs, citerne
            (10, 29, 2, 1), (2, 33, 1, 1), (8, 33, 3, 2),    # malle, cristaux, bassin
            (19, 28, 3, 1), (19, 34, 2, 1), (27, 34, 2, 1),  # étagère, tonneaux
            (35, 27, 3, 2), (42, 31, 2, 1),                  # générateur, caisses
        ],
        "corvees": [
            ("Viser", "Réparer la barque", 8.0, 7.5),
            ("Brancher", "Réparer le moteur", 11.5, 4.5),
            ("Mouliner", "Remonter la lampe", 23.0, 7.5),
            ("Frotter", "Nettoyer la lentille", 26.5, 4.5, "lentille"),
            ("Remplir", "Remplir les lampes à huile", 20.0, 4.5, "huile"),
            ("Pointer", "Suivre le bateau", 38.0, 7.5, "bateau"),
            ("Onde", "Régler le radar", 42.8, 4.5),
            ("Relier", "Lire les étoiles", 34.8, 3.7),
            ("Suivre", "Recoudre la voile", 3.2, 17.5),
            ("Peser", "Peser la pêche", 9.8, 23.5),
            ("Horloge", "Remettre la pendule à l'heure", 17.5, 13.7),
            ("Assembler", "Recoller la carte marine", 28.6, 15.6),
            ("Paires", "Retrouver les paires", 16.6, 19.6),
            ("Attraper", "Attraper les lucioles", 36.5, 16.5),
            ("Tuyaux", "Purger la citerne", 40.5, 20.0),
            ("Crocheter", "Ouvrir la malle", 11.0, 30.5),
            ("Retenir", "Faire chanter les cristaux", 3.6, 33.4),
            ("Ranger", "Ranger le cellier", 20.5, 29.5),
            ("Regler", "Stabiliser le générateur", 36.5, 29.6),
            ("Composer", "Entrer le code des machines", 41.9, 25.7),
        ],
        "cheminees": [
            (3.6, 3.6, 0), (26.4, 13.6, 0), (8.4, 29.6, 0),
            (23.2, 3.6, 1), (42.4, 13.6, 1), (26.4, 28.6, 1),
            (37.4, 3.6, 2), (9.2, 13.6, 2), (36.9, 25.6, 2),
        ],
        "volets": [(3.5, 13.6), (40.3, 3.6)], "lanterne": (34.4, 25.6), "cloche": (28.5, 20.6), "feu": (23.0, 18.0),
    },
    "gare": {
        "taille": (58, 33), "murs": "#1c2230",
        "pieces": [
            ("Locomotive", 2, 3, 10, 5, ("dalle", "#4c5262", "#404655"), ("#ff9a6a", 1.1), "#7a3038", "pierre", "chaufferie"),
            ("Voiture-lits", 15, 3, 12, 5, ("tapis", "#5a2f4c", "#6c3a5b"), ("#ffc0b0", 0.95), "#3f5f8c", "bois", None),
            ("Wagon-restaurant", 30, 3, 12, 5, ("damier", "#ecd9b4", "#4d8a80"), ("#ffdca0", 1.05), "#3f8a7c", "bois", "cuisine"),
            ("Fourgon", 45, 3, 11, 5, ("bois", "#9a7044", "#855e38"), ("#ffdca8", 0.95), "#a8703c", "bois", None),
            ("Quai", 2, 12, 54, 8, ("dalle", "#8b93a6", "#7b8397"), ("#b8cfff", 0.95), "#5c6f94", "pierre", None),
            ("Remise", 2, 23, 11, 8, ("bois", "#7d6a55", "#6b5a48"), ("#ffd8a0", 1.0), "#8c6f4c", "bois", "atelier"),
            ("Guichet", 17, 23, 9, 8, ("bois", "#a4633c", "#8c5231"), ("#ffd9a0", 1.0), "#2f7a68", "bois", None),
            ("Salle d'attente", 30, 23, 12, 8, ("damier", "#e6d6bc", "#a9583f"), ("#ffd0a0", 1.0), "#b0683c", "bois", None),
            ("Consigne", 46, 23, 10, 8, ("bois", "#6f6596", "#5f5683"), ("#d8c0ff", 0.95), "#7566a4", "bois", None),
        ],
        "couloirs": [
            (12, 5, 3, 2), (27, 5, 3, 2), (42, 5, 3, 2), (6, 8, 2, 4), (20, 8, 2, 4), (35, 8, 2, 4), (50, 8, 2, 4),
            (7, 20, 2, 3), (21, 20, 2, 3), (35, 20, 2, 3), (50, 20, 2, 3), (13, 26, 4, 2), (26, 26, 4, 2), (42, 26, 4, 2),
        ],
        "pris": [
            (3, 3, 3, 2), (2, 7, 2, 1),                      # foyer, charbon
            (15, 3, 2, 2), (18, 3, 2, 2), (22, 3, 1, 1),     # couchettes, table de nuit
            (30, 3, 5, 1), (38, 3, 2, 1),                    # comptoir, table
            (46, 3, 2, 1), (53, 3, 2, 1), (45, 7, 2, 1), (54, 7, 2, 1),  # balance, coffre, malles
            (27, 15, 2, 2), (32, 17, 1, 1), (53, 15, 1, 1),  # feu, cloche, longue-vue
            (15, 18, 3, 1), (39, 18, 3, 1), (44, 15, 3, 1), (10, 15, 2, 1),  # bancs, massif, chariot
            (4, 27, 3, 2), (2, 30, 2, 1), (11, 30, 2, 1),    # draisine, roues, caisses
            (17, 23, 3, 1), (25, 29, 1, 2), (17, 30, 2, 1),  # guichet, télégraphe, sacs
            (31, 28, 3, 1), (38, 28, 3, 1),                  # bancs
            (46, 23, 3, 1), (47, 29, 2, 1), (53, 29, 2, 1),  # étagère, valises
        ],
        "corvees": [
            ("Regler", "Mettre la chaudière en pression", 4.5, 5.6),
            ("Tuyaux", "Réparer la locomotive", 8.4, 3.7),
            ("Suivre", "Recoudre la couverture", 19.0, 5.6),
            ("Retenir", "Remonter la boîte à musique", 22.5, 4.6),
            ("Remplir", "Servir le chocolat chaud", 31.2, 4.5, "chocolat"),
            ("Mouliner", "Moudre le café", 33.8, 4.5),
            ("Paires", "Retrouver les paires", 39.0, 4.5),
            ("Peser", "Peser les colis", 47.0, 4.5),
            ("Crocheter", "Ouvrir le coffre", 54.0, 4.5),
            ("Horloge", "Remettre l'horloge à l'heure", 24.6, 12.7),
            ("Pointer", "Guetter le train", 53.5, 16.6, "train"),
            ("Assembler", "Recoller l'affiche", 13.5, 12.7),
            ("Attraper", "Attraper les lucioles", 45.5, 16.6),
            ("Brancher", "Rebrancher la remise", 10.8, 23.7),
            ("Viser", "Clouer la draisine", 5.5, 29.6),
            ("Composer", "Composter les billets", 18.5, 24.5),
            ("Onde", "Capter le télégraphe", 24.4, 30.0),
            ("Frotter", "Laver les vitres", 39.0, 23.7, "vitre"),
            ("Ranger", "Trier les objets trouvés", 47.5, 24.5),
        ],
        "cheminees": [
            (10.6, 3.6, 0), (5.7, 23.6, 0), (30.5, 12.6, 0),
            (25.2, 3.6, 1), (32.4, 23.6, 1), (36.4, 3.6, 1),
            (50.4, 3.6, 2), (53.6, 23.6, 2), (24.4, 23.6, 2),
        ],
        "volets": [(3.6, 12.6), (54.2, 12.6)], "lanterne": (3.5, 23.6), "cloche": (32.5, 17.6), "feu": (28.0, 16.0),
    },
}


def plan(carte):
    c = CARTES[carte]
    W, H = c["taille"]
    cases = [["#"] * W for _ in range(H)]
    for x, y, w, h in [p[1:5] for p in c["pieces"]] + c["couloirs"]:
        for j in range(y, y + h):
            cases[j][x:x + w] = "." * w
    for x, y, w, h in c["pris"]:
        for j in range(y, y + h):
            for i in range(x, x + w):
                assert cases[j][i] == ".", (carte, x, y)
                cases[j][i] = "o"

    def piece(p):
        nom, x, y, w, h = p[:5]
        return {"nom": nom, "x": x, "y": y, "w": w, "h": h, "pas": p[8], **({"fond": p[9]} if p[9] else {})}
    return {
        "taille": [W, H],
        "cases": ["".join(r) for r in cases],
        "pieces": [piece(p) for p in c["pieces"]],
        "corvees": [{"geste": g, "nom": n, "x": x, "y": y, **({"decor": d[0]} if d else {})} for g, n, x, y, *d in c["corvees"]],
        "cheminees": [{"x": x, "y": y, "reseau": r} for x, y, r in c["cheminees"]],
        "volets": [list(v) for v in c["volets"]],
        "lanterne": list(c["lanterne"]),
        "cloche": list(c["cloche"]),
        "feu": list(c["feu"]),
    }


def rendre(carte, essai):
    import bpy
    from mathutils import Vector
    from PIL import Image

    ANGLE = math.radians(52)
    SIN, COS = math.sin(ANGLE), math.cos(ANGLE)
    MUR = 1 / COS  # monte d'une case exactement
    c = CARTES[carte]
    W, H = c["taille"]
    PIECES, COULOIRS, CHEMINEES, VOLETS = c["pieces"], c["couloirs"], c["cheminees"], c["volets"]
    cases = plan(carte)["cases"]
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
        bump.inputs["Strength"].default_value = 0.35 if kind in ("neige", "herbe", "roche") else 0.12
        fine = n.new("ShaderNodeTexNoise")
        fine.inputs["Scale"].default_value = 2.5 if kind in ("neige", "roche") else 9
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
    for _, x, y, w, h, (kind, un, deux), (teinte, force), *_ in PIECES:
        plaque(x, y, w, h, sol(kind, un, deux), 0.004)
        combien = max(2, round(w / 6))
        for i in range(combien):
            lampe(x + w * (i + 0.55 - 0.1 * i / (combien - 1)) / combien, y + h * 0.55, 3.4, teinte, 265 * force, 0.9)
    for x, y, w, h in COULOIRS:
        lampe(x + w / 2, y + h / 2, 2.6, "#ffc080", 45, 0.5)
    teintes = {p[0]: p[7] for p in PIECES}
    dessus = mat(c["murs"], 0.9)

    def piece_sous(x, y):
        for n, px, py, pw, ph, *_ in PIECES:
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

    # --- Des meubles qui servent à plusieurs cartes ---------------------------------------------
    def feu(x, y):
        """Le grand feu et son cercle de pierres."""
        for n in range(14):
            a = n / 14 * math.tau
            o = boule(x + math.cos(a) * 0.98, y + math.sin(a) * 0.98 * SIN, 0.12, 0.25, PIERRE if n % 2 else SOMBRE, 0.8)
            o.rotation_euler = (0, 0, a)
        tube(x, y, 0.85, 0.05, NOIR, 0.02)
        for n in range(4):
            buche(x, y, 0.16 + 0.1 * (n % 2), 1.3, 0.12, FONCE, CLAIR, n * math.pi / 4 + 0.2)
        for n in range(9):
            boule(x + alea.uniform(-0.5, 0.5), y + alea.uniform(-0.4, 0.4), 0.09, 0.09, BRAISE)
        lampe(x, y, 1.3, "#ff8a3a", 330, 0.5)

    def cloche(x, y):
        bloc(x - 0.08, y - 0.08, 0.16, 0.16, 1.3, FONCE)
        bloc(x - 0.4, y - 0.08, 0.8, 0.14, 0.12, FONCE, z=1.25)
        tube(x, y + 0.12, 0.3, 0.4, LAITON, 0.78, r2=0.12)
        boule(x, y + 0.12, 0.78, 0.08, LAITON)
        tube(x, y, 0.42, 0.1, PIERRE)

    def lanternes(x, y):
        n = math.floor(y)
        bloc(x - 0.95, n - 0.07, 1.9, 0.08, 1.0, FONCE, z=0.35)
        for q in range(3):
            bloc(x - 0.7 + q * 0.55, n + 0.02, 0.3, 0.16, 0.42, LAITON, z=0.65)
            bloc(x - 0.65 + q * 0.55, n + 0.06, 0.2, 0.16, 0.28, LUEUR, z=0.72, rond=0.02)

    def tonneau(x, y, c="#a5623a"):
        tube(x, y, 0.4, 0.75, mat(c, 0.6))
        for z in (0.1, 0.55):
            tube(x, y, 0.42, 0.07, FER, z)
        tube(x, y, 0.35, 0.02, CLAIR, 0.75)

    def caisse(x, y, w=0.8, h=0.6, tour=0.0, z=0.0):
        bloc(x, y, w, 0.7, h, CLAIR, z=z, tour=tour)
        for q in (0.0, w - 0.14):
            bloc(x + q, y - 0.02, 0.14, 0.76, h + 0.03, BOIS, z=z, tour=tour, rond=0.02)

    def table(x, y, w, d=0.85, h=0.6):
        bloc(x, y, w, d, 0.12, CLAIR, z=h)
        for a in (x + 0.08, x + w - 0.24):
            for b in (y + 0.08, y + d - 0.22):
                bloc(a, b, 0.16, 0.14, h, BOIS)

    def etagere(x, y, w):
        for z in (0.1, 0.6, 1.1):
            bloc(x + 0.05, y + 0.05, w - 0.1, 0.6, 0.08, CLAIR, z=z)
        for q in (x, x + w / 2 - 0.06, x + w - 0.14):
            bloc(q, y + 0.05, 0.12, 0.62, 1.35, BOIS)
        for z in (0.18, 0.68, 1.18):
            for q in range(int(w * 2.2)):
                c = mat(alea.choice(["#d9503a", "#f2b84b", "#57a868", "#5a8fd0", "#e08a3a", "#e88ab0"]), 0.3)
                px = x + 0.32 + q * (w - 0.6) / (int(w * 2.2) - 1)
                if alea.random() < 0.6:
                    tube(px, y + 0.4, 0.14, 0.27, c, z)
                    tube(px, y + 0.4, 0.12, 0.06, CREME, z + 0.27)
                else:
                    bloc(px - 0.15, y + 0.25, 0.3, 0.3, 0.26, c, z=z)

    def coffre(x, y, c="#8a4f2c", haut="#a5623a"):
        bloc(x + 0.1, y + 0.1, 1.8, 0.8, 0.5, mat(c, 0.5))
        bloc(x + 0.06, y + 0.08, 1.88, 0.84, 0.28, mat(haut, 0.5), z=0.5, rond=0.12)
        for q in (0.35, 1.45):
            bloc(x + q, y + 0.06, 0.14, 0.88, 0.8, LAITON, rond=0.03)
        bloc(x + 0.86, y + 0.88, 0.28, 0.1, 0.3, LAITON, z=0.38)

    def bac(x, y, w, c):
        bloc(x + 0.05, y + 0.1, w - 0.1, 0.8, 0.45, CLAIR)
        bloc(x + 0.15, y + 0.2, w - 0.3, 0.6, 0.06, mat("#4a2c20", 0.95, bump=0.5), z=0.42)
        for q in range(int(w * 3)):
            px, py = x + 0.3 + q * (w - 0.6) / (w * 3 - 1), y + 0.35 + 0.3 * (q % 2)
            tube(px, py, 0.14, 0.42 if c else 0.24, mat("#57a868" if q % 2 else "#3f8a55", 0.6), 0.45, r2=0.02, cotes=7)
            if c:
                boule(px + 0.05, py + 0.06, 0.78, 0.1, mat(c, 0.4))

    def canape(x, y, c):
        bloc(x + 0.05, y + 0.1, 1.9, 0.8, 0.4, mat(c, 0.9, bump=0.2), rond=0.12)
        bloc(x + 0.05, y + 0.6, 1.9, 0.32, 0.75, mat(c, 0.9, bump=0.2), rond=0.12)
        bloc(x + 0.3, y + 0.15, 0.5, 0.35, 0.18, OR, z=0.42, rond=0.08, tour=0.2)

    def lunette(x, y, c):
        for a in (0, 1, 2):
            t = a / 3 * math.tau + 0.5
            tube(x + math.cos(t) * 0.35, y + math.sin(t) * 0.3, 0.05, 0.95, FONCE, 0, rot=(math.sin(t) * -0.35, math.cos(t) * -0.35, 0))
        tube(x, y, 0.12, 0.3, LAITON, 0.85)
        tube(x, y, 0.2, 1.3, mat(c, 0.35), 0.65, r2=0.27, rot=(math.radians(-58), 0, 0.35))
        for d, r in ((0.05, 0.3), (1.12, 0.24)):
            o = tube(x, y, r, 0.14, LAITON, 1.23, rot=(math.radians(-58), 0, 0.35))
            o.location = o.location + (o.rotation_euler.to_matrix() @ Vector((0, 0, d - 0.56)))

    def carte_dechiree(x, y):
        """Une petite table basse, et des morceaux de carte."""
        table(x - 0.8, y - 0.4, 1.6, 0.7, 0.3)
        for n, c in enumerate(["#f3e2bd", "#e8d2a4", "#f6ead0", "#ead7ae"]):
            bloc(x - 0.68 + n * 0.34, y - 0.28 + 0.12 * (n % 2), 0.3, 0.3, 0.02, mat(c, 0.9), z=0.43, rond=0, tour=0.3 * (n - 1.5))

    def dynamo(x, y):
        bloc(x - 0.45, y - 0.4, 0.9, 0.8, 0.18, SOMBRE)
        tube(x, y, 0.32, 0.8, mat("#d9503a", 0.4), 0.05, rot=(0, math.pi / 2, 0))
        for q in (-0.3, 0.3):
            tube(x + q, y, 0.35, 0.08, LAITON, 0.41, rot=(0, math.pi / 2, 0))
        boule(x + 0.1, y + 0.2, 0.85, 0.07, LUEUR)
        for q, c in enumerate(["#7cc4ff", "#f2b84b"]):
            tube(x - 0.1 + q * 0.2, y + 0.42, 0.04, 0.5, mat(c, 0.5), 0.05, rot=(0.7, 0.3 * q, 0), cotes=8)

    def balance(x, y, w=2):
        table(x + 0.05, y + 0.05, w - 0.1)
        cx, cy = x + w / 2, y + 0.45
        tube(cx, cy, 0.22, 0.06, LAITON, 0.72)
        tube(cx, cy, 0.04, 0.6, LAITON, 0.72, cotes=10)
        bloc(cx - 0.6, cy - 0.03, 1.2, 0.06, 0.06, LAITON, z=1.3, rond=0.02)
        for q in (-0.55, 0.55):
            tube(cx + q, cy, 0.22, 0.05, LAITON, 0.95 + 0.06 * (q > 0), r2=0.28)

    def tableau(x, y, c, taches):
        """Un cadre au mur : fond uni et points de couleur."""
        n = math.floor(y)
        bloc(x - 1.05, n - 0.07, 2.1, 0.08, 1.1, LAITON, z=0.35)
        bloc(x - 0.95, n - 0.04, 1.9, 0.08, 0.94, mat(c, 0.8), z=0.43, rond=0)
        for q, t in enumerate(taches):
            boule(x - 0.7 + 1.4 * q / max(1, len(taches) - 1), n + 0.05, 0.65 + 0.5 * alea.random(), 0.06, mat(t, 0.4, glow=1.2 if t == "#ffd58a" else 0.0))

    def pendule(x, y, r=0.5):
        n = math.floor(y)
        tube(x, n + 0.05, r, 0.12, LAITON, 0.86, rot=(math.pi / 2, 0, 0))
        tube(x, n + 0.11, r * 0.85, 0.08, CREME, 0.88, rot=(math.pi / 2, 0, 0))
        bloc(x - 0.03, n + 0.15, 0.06, 0.04, r * 0.62, NOIR, z=0.92, rond=0)
        bloc(x, n + 0.15, r * 0.5, 0.04, 0.06, NOIR, z=0.89, rond=0)

    def fenetre(x, y, c="#9fd0ff"):
        n = math.floor(y)
        bloc(x - 0.95, n - 0.06, 1.9, 0.1, 1.15, FONCE, z=0.32)
        bloc(x - 0.85, n - 0.03, 1.7, 0.1, 0.95, mat(c, 0.2, glow=0.9), z=0.42, rond=0)
        for q in (-0.3, 0.28):
            bloc(x + q, n - 0.01, 0.07, 0.1, 0.95, FONCE, z=0.42, rond=0)

    def armoire_electrique(x, y):
        n = math.floor(y)
        bloc(x - 0.7, n - 0.05, 1.4, 0.2, 1.1, FER, z=0.3)
        bloc(x - 0.58, n + 0.02, 1.16, 0.16, 0.86, mat("#38414f", 0.6), z=0.42)
        for q, c in enumerate(["#ff5a52", "#f2b84b", "#7ed069", "#7cc4ff"]):
            boule(x - 0.4 + q * 0.27, n + 0.2, 1.08, 0.05, mat(c, 0.4, glow=2.5))
            tube(x - 0.4 + q * 0.27, n + 0.2, 0.035, 0.42, mat(c, 0.5), 0.5, cotes=8)

    def valise(x, y, c, w=0.9, tour=0.0, z=0.0):
        bloc(x, y, w, 0.5, 0.55, mat(c, 0.6), z=z, tour=tour, rond=0.09)
        bloc(x + w * 0.35, y + 0.2, w * 0.3, 0.12, 0.08, FONCE, z=z + 0.55, tour=tour)
        for q in (0.18, 0.72):
            bloc(x + w * q, y - 0.01, 0.08, 0.53, 0.57, LAITON, z=z, tour=tour, rond=0.02)

    def banc(x, y, w, c="#8a4f2c"):
        for q in range(3):
            bloc(x + 0.05, y + 0.12 + q * 0.2, w - 0.1, 0.16, 0.08, mat(c, 0.6), z=0.38, rond=0.03)
        for q in range(2):
            bloc(x + 0.05, y + 0.74, w - 0.1, 0.08, 0.14, mat(c, 0.6), z=0.5 + q * 0.2, rond=0.03)
        for q in (x + 0.2, x + w - 0.35):
            bloc(q, y + 0.15, 0.12, 0.65, 0.4, NOIR)

    def lit(x, y, c):
        bloc(x + 0.1, y + 0.05, 1.8, 0.12, 1.1, BOIS)
        bloc(x + 0.1, y + 0.1, 1.8, 1.8, 0.35, BOIS)
        bloc(x + 0.18, y + 0.18, 1.64, 1.66, 0.22, CREME, z=0.3, rond=0.09)
        bloc(x + 0.14, y + 0.85, 1.72, 1.04, 0.24, mat(c, 0.9, bump=0.2), z=0.32, rond=0.1)
        bloc(x + 0.4, y + 0.25, 1.2, 0.42, 0.2, mat("#ffffff", 0.9), z=0.48, rond=0.09)

    def ampoule(x, y, h=1.5):
        """Un petit réverbère."""
        tube(x, y, 0.16, 0.12, FER)
        tube(x, y, 0.05, h, FER, cotes=10)
        boule(x, y, h + 0.12, 0.16, LUEUR)
        tube(x, y, 0.2, 0.08, FER, h + 0.24, r2=0.04)
        lampe(x, y + 0.3, h + 0.1, "#ffd080", 60, 0.2)

    def decor_refuge():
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
        carte_dechiree(18.4, 14.1)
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
        dynamo(39.5, 29.5)
        for q in range(4):
            buche(37.4 + 0.5 * q, 31.2 + 0.12 * (q % 2), 0.14, 0.8, 0.14, BOIS, CLAIR, 0.5 * q)
        blanc = mat("#f2f7ff", 0.9, bump=0.2)
        for x, y, r in ((46.6, 29.7, 0.75), (47.3, 30.6, 0.65), (45.9, 29.4, 0.5), (47.2, 31.5, 0.6), (36.4, 31.6, 0.6), (37.0, 30.9, 0.35)):
            boule(x, y, 0, r, blanc, 0.45)
        bloc(45.4, 31.2, 0.5, 0.3, 0.05, FER, z=0.05)
        bloc(44.4, 31.3, 1.1, 0.06, 0.06, CLAIR, z=0.08)


    def decor_phare():
        # --- Hangar à bateau
        for q, (w, z, c) in enumerate(((3.5, 0.06, "#a83a3c"), (3.8, 0.24, "#f0e6d2"), (4.0, 0.42, "#2f7f86"))):
            o = tube(8, 6, 1, 0.2, mat(c, 0.5), z, cotes=40)
            o.scale = (w / 2, 0.95 - 0.06 * (2 - q), 1)
        o = tube(8, 6, 1, 0.04, mat("#7b5132", 0.7), 0.6, cotes=40)
        o.scale = (1.82, 0.78, 1)
        for x in (7.1, 8.0, 8.9):
            bloc(x - 0.14, 5.3, 0.28, 1.4, 0.08, CLAIR, z=0.64)
        table(10.05, 3.05, 2.9)
        bloc(10.7, 3.2, 1.1, 0.55, 0.45, FER, z=0.72, rond=0.1)
        tube(11.9, 3.45, 0.22, 0.35, mat("#d9503a", 0.4), 0.72)
        for q in range(3):
            tube(10.95 + q * 0.3, 3.4, 0.08, 0.25, LAITON, 1.17)
        for q in range(2):
            bloc(2.2 + q * 0.3, 8.1, 0.1, 1.7, 0.1, CLAIR, z=0.1 + q * 0.1, tour=0.1 * q)
            bloc(2.1 + q * 0.3, 9.3, 0.3, 0.6, 0.08, ORANGE, z=0.1 + q * 0.1, tour=0.1 * q)
        tableau(6.6, 3.7, "#234a5c", ["#f2b84b", "#ff8a6a", "#f6e6cc"])
        tube(12.9, 8.9, 0.42, 0.16, ORANGE)
        tube(12.9, 8.9, 0.24, 0.17, mat("#8f7a63", 0.9))
        # --- Salle de la lampe
        tapis_rond(23, 6.2, 2.5, ["#f2b84b", "#24485a", "#2f6276"])
        tube(23, 6, 0.9, 0.35, LAITON, cotes=12)
        tube(23, 6, 0.75, 1.1, mat("#ffe9a8", 0.15, glow=2.2), 0.35, r2=0.68, cotes=12)
        for z in (0.55, 0.85, 1.15):
            tube(23, 6, 0.82, 0.05, LAITON, z, cotes=12)
        tube(23, 6, 0.85, 0.3, FER, 1.45, r2=0.1, cotes=12)
        lampe(23, 7.4, 1.2, "#ffe08a", 160, 0.6)
        table(25.05, 3.05, 2.9)
        tube(26.5, 3.5, 0.42, 0.12, mat("#bfe8f5", 0.1), 0.95, rot=(math.radians(60), 0, 0))
        tube(26.5, 3.45, 0.5, 0.1, LAITON, 0.92, rot=(math.radians(60), 0, 0))
        bloc(25.3, 3.3, 0.5, 0.35, 0.12, mat("#f2b84b", 0.9), z=0.72)
        for q, c in enumerate(["#d9503a", "#2f9c86", "#f2b84b"]):
            tube(19.4 + q * 0.55, 3.5, 0.24, 0.5, mat(c, 0.35, 0.2))
            tube(19.4 + q * 0.55, 3.5, 0.08, 0.16, FER, 0.5)
        pot(27.9, 9.1)
        tonneau(18.6, 9.3, "#2f7f86")
        # --- Poste de guet
        tapis_rond(38, 6.2, 2.6, ["#f2b84b", "#1c3c4c", "#3f7d94"])
        lunette(38, 5.95, "#2f7f86")
        tableau(34.8, 3.7, "#141a3c", ["#ffd58a"] * 7)
        bloc(42.05, 3.05, 1.9, 0.85, 0.75, mat("#38414f", 0.6))
        tube(42.9, 3.55, 0.34, 0.06, mat("#5dffa0", 0.3, glow=1.4), 0.78, rot=(math.radians(25), 0, 0))
        for q in range(3):
            boule(42.3 + q * 0.6, 3.92, 0.5, 0.06, mat(["#ff5a52", "#f2b84b", "#7ed069"][q], 0.4, glow=2))
        bloc(33.2, 8.4, 0.9, 0.6, 0.14, mat("#d9503a"))
        bloc(33.25, 8.42, 0.8, 0.55, 0.13, mat("#f2b84b"), z=0.14, tour=0.1)
        pot(43.3, 9.2, 0.28, 0.9)
        # --- Jetée
        for y in (13.6, 20.2, 25.3):
            tube(10.5, y, 0.18, 0.7, BOIS)
            tube(10.5, y, 0.2, 0.08, CREME, 0.62)
        voile = mat("#f6ead0", 0.95, bump=0.4)
        bloc(2.1, 16.1, 1.8, 0.8, 0.14, voile, rond=0.06)
        bloc(2.3, 16.25, 1.2, 0.5, 0.12, mat("#d9503a", 0.95, bump=0.4), z=0.14, tour=0.1)
        balance(9, 22)
        caisse(2.05, 23.1)
        caisse(2.15, 24.1, z=0.0, tour=0.1)
        for q in range(6):
            o = boule(2.35 + 0.2 * (q % 3), 23.35 + 0.18 * (q // 3), 0.66, 0.13, mat("#8fb0c8", 0.25, 0.4), 0.5)
            o.scale = (1.4, 0.6, 0.5)
        ampoule(8.2, 20.0)
        tube(4.4, 21.6, 0.34, 0.12, mat("#c8a060", 0.95, bump=0.5))
        tube(4.4, 21.6, 0.18, 0.13, mat("#6b7b80", 0.9))
        # --- Salle commune
        tapis_rond(23, 18, 4.4, ["#f2b84b", "#1f5f68", "#2f7f86", "#4aa0a4", "#1f5f68"])
        feu(23, 18)
        cloche(28.5, 20.5)
        canape(16, 21, "#d9503a")
        table(28.05, 14.05, 1.9)
        for n, c in enumerate(["#bfe0e6", "#a8d0da", "#d6ecee", "#9cc6d2"]):
            bloc(28.2 + n * 0.38, 14.2 + 0.16 * (n % 2), 0.34, 0.36, 0.02, mat(c, 0.9), z=0.73, rond=0, tour=0.25 * (n - 1.5))
        tube(15.5, 19.5, 0.44, 0.1, CLAIR, 0.45)
        tube(15.5, 19.5, 0.1, 0.45, BOIS)
        for q in range(4):
            bloc(15.18 + 0.3 * (q % 2), 19.2 + 0.28 * (q // 2), 0.22, 0.24, 0.02, mat("#d9503a" if q % 3 else "#f6e6cc"), z=0.56, rond=0)
        pendule(17.5, 13.7)
        tableau(20.0, 13.7, "#234a5c", ["#f6e6cc", "#ff8a6a", "#f6e6cc"])
        pot(29.3, 22.2)
        # --- Jardin salé
        bac(35, 15, 3, "#ffd04a")
        bac(41, 15, 2, "#e88ab0")
        bac(35, 20, 3, None)
        tube(42, 20, 0.92, 1.1, mat("#2f7f86", 0.4, 0.3))
        for z in (0.15, 0.85):
            tube(42, 20, 0.96, 0.08, LAITON, z)
        tube(42, 20, 0.8, 0.03, mat("#7cc4ff", 0.1), 1.1)
        tube(41.1, 20.6, 0.08, 0.5, FER, 0.2, rot=(0, math.pi / 2, 0))
        for q in range(12):
            boule(34.4 + alea.random() * 9.2, 13.6 + alea.random() * 8, 0.03, 0.05 + 0.05 * alea.random(), mat(alea.choice(["#ffffff", "#ffd04a", "#e88ab0"]), 0.6))
        # --- Grotte
        coffre(10, 29, "#4a5a3c", "#5f7048")
        for q, (dx, dy, h, c) in enumerate(((0.5, 0.45, 1.1, "#7cc4ff"), (0.2, 0.7, 0.7, "#f08fc0"), (0.8, 0.75, 0.8, "#7ed0c0"))):
            tube(2 + dx, 33 + dy, 0.2, h, mat(c, 0.15, glow=0.9), 0, r2=0.03, cotes=6, rot=(0.1 * q, 0.12 * (q - 1), 0))
        lampe(2.9, 33.8, 0.9, "#8fd8ff", 70, 0.3)
        o = tube(9.5, 34, 1, 0.03, mat("#3fa0c8", 0.05, glow=0.35), 0.02, rond=0, cotes=48)
        o.scale = (1.5, 1.2, 1)
        for n in range(13):
            a = n / 13 * math.tau
            boule(9.5 + math.cos(a) * 1.48, 34 + math.sin(a) * 1.2 * SIN * 1.0, 0.05, 0.16 + 0.1 * alea.random(), PIERRE if n % 2 else SOMBRE, 0.7)
        for x, y in ((3.0, 29.7), (13.8, 34.8), (13.2, 29.8), (5.0, 35.2)):
            tube(x, y, 0.3, 0.8 * alea.uniform(0.7, 1.2), mat("#56688c", 0.9, bump=0.4), r2=0.04, cotes=7)
        # --- Cellier
        etagere(19, 28, 3)
        for x, y in ((19.5, 34.45), (20.5, 34.45), (27.5, 34.45), (28.45, 34.45)):
            tonneau(x, y)
        tapis_rond(24, 31.4, 1.6, ["#a83a3c", "#f2b84b", "#a83a3c"])
        # --- Machines
        bloc(35.05, 27.1, 2.9, 1.8, 0.3, SOMBRE)
        tube(36.2, 28, 0.62, 1.9, mat("#d9503a", 0.4, 0.3), -0.1, rot=(0, math.pi / 2, 0))
        for q in (35.5, 36.2, 36.9):
            tube(q, 28, 0.67, 0.1, LAITON, 0.8, rot=(0, math.pi / 2, 0))
        bloc(37.2, 27.4, 0.65, 1.2, 1.0, FER, z=0.3)
        for q in range(3):
            tube(37.4 + 0.0 * q, 28.62, 0.1, 0.05, LUEUR, 0.5 + 0.28 * q, rot=(math.pi / 2, 0, 0))
        lampe(36.5, 29.3, 0.8, "#ffb070", 45, 0.3)
        bloc(41.4, 24.95, 1.0, 0.16, 0.9, FER, z=0.4)
        for q in range(9):
            bloc(41.55 + 0.24 * (q % 3), 25.08, 0.18, 0.1, 0.16, mat("#7ed0c0" if q % 2 else "#f2b84b", 0.4, glow=0.8), z=0.5 + 0.24 * (q // 3), rond=0.02)
        lanternes(34.4, 25.6)
        caisse(42.05, 31.1)
        caisse(43.0, 31.15)
        tonneau(33.6, 32.4, "#59616e")

    def decor_gare():
        rail = mat("#b8c0cc", 0.3, 0.8)
        # --- Locomotive
        tube(4.5, 4.0, 0.95, 2.6, mat("#30343f", 0.35, 0.4), -0.35, rot=(0, math.pi / 2, 0))
        for q in (3.4, 4.5, 5.6):
            tube(q, 4.0, 1.0, 0.1, LAITON, 0.9, rot=(0, math.pi / 2, 0))
        tube(4.5, 4.86, 0.36, 0.08, BRAISE, 0.55, rot=(math.pi / 2, 0, 0))
        tube(4.5, 4.9, 0.44, 0.05, LAITON, 0.55, rot=(math.pi / 2, 0, 0))
        lampe(4.5, 5.6, 0.7, "#ff7a3a", 60, 0.3)
        for q, c in enumerate(["#f6e6cc", "#f6e6cc"]):
            tube(3.7 + q * 1.6, 4.9, 0.2, 0.08, mat(c), 0.9, rot=(math.pi / 2, 0, 0))
        for q in range(3):
            tube(7.7 + q * 0.6, 3.1, 0.09, 1.2, [LAITON, FER, mat("#b5603a", 0.3, 0.8)][q], 0.15)
        tube(8.4, 3.15, 0.24, 0.1, mat("#d9503a", 0.4), 0.7, rot=(math.pi / 2, 0, 0))
        for q in range(16):
            boule(3.0 + alea.gauss(0, 0.4), 7.5 + alea.gauss(0, 0.14), 0.08, alea.uniform(0.12, 0.24), NOIR, 0.8)
        # --- Voiture-lits
        lit(15, 3, "#d9503a")
        lit(18, 3, "#5a6bd0")
        bloc(22.1, 3.1, 0.8, 0.8, 0.65, BOIS)
        bloc(22.2, 3.3, 0.6, 0.4, 0.28, mat("#c03a5a", 0.3), z=0.65)
        boule(22.5, 3.45, 1.05, 0.12, OR)
        plaque(17.6, 6.0, 6.6, 0.9, mat("#c9805a", 0.95, bump=0.3), 0.014)
        # --- Wagon-restaurant
        bloc(30.05, 3.05, 4.9, 0.85, 0.72, mat("#a83a3c", 0.5))
        bloc(30, 3.0, 5, 0.95, 0.1, CREME, z=0.72)
        for q in range(3):
            tube(30.6 + q * 0.42, 3.5, 0.16, 0.24, mat(["#d9503a", "#f2b84b", "#2f9c86"][q], 0.35), 0.82)
            tube(30.6 + q * 0.42, 3.5, 0.14, 0.02, mat("#5a3220", 0.4), 1.05)
        bloc(33.4, 3.25, 0.55, 0.5, 0.35, BOIS, z=0.82)
        tube(33.68, 3.5, 0.2, 0.18, LAITON, 1.17, r2=0.27)
        bloc(33.68, 3.47, 0.5, 0.07, 0.06, FER, z=1.42)
        boule(34.15, 3.5, 1.5, 0.08, ORANGE)
        table(38.05, 3.05, 1.9)
        for q in range(6):
            bloc(38.3 + 0.45 * (q % 3), 3.2 + 0.32 * (q // 3), 0.26, 0.26, 0.02, mat("#5a6bd0" if q % 2 else "#f6e6cc"), z=0.73, rond=0)
        pot(41.4, 3.6)
        # --- Fourgon
        balance(46, 3)
        coffre(53, 3, "#4b525f", "#5b6472")
        valise(45.1, 7.2, "#d9503a")
        valise(46.05, 7.25, "#2f9c86", 0.8)
        caisse(54.05, 7.1)
        caisse(55.0, 7.15)
        # --- Quai
        plaque(2, 18.95, 54, 0.12, mat("#f2b84b", 0.7), 0.012)
        tapis_rond(28, 16, 4.0, ["#7b5a48", "#a8553a", "#8f4636"])
        feu(28, 16)
        cloche(32.5, 17.5)
        pendule(24.6, 12.7, 0.55)
        tableau(13.5, 12.7, "#d9503a", ["#f6e6cc", "#f2b84b", "#f6e6cc", "#f2b84b"])
        tableau(17.0, 12.7, "#234a5c", ["#f6e6cc", "#ff8a6a"])
        fenetre(41.0, 12.7, "#ffd9a0")
        fenetre(45.0, 12.7, "#ffd9a0")
        banc(15, 18, 3)
        banc(39, 18, 3)
        bac(44, 15, 3, "#e88ab0")
        lunette(53.5, 15.5, "#d9503a")
        bloc(10.05, 15.2, 1.9, 0.7, 0.16, BOIS, z=0.2)
        for q in (10.35, 11.65):
            tube(q, 15.9, 0.18, 0.08, FER, 0.1, rot=(math.pi / 2, 0, 0))
        valise(10.15, 15.25, "#f2b84b", z=0.36)
        valise(11.1, 15.3, "#5a6bd0", 0.75, z=0.36)
        for x in (12.8, 19.0, 37.4, 49.0):
            ampoule(x, 14.6 if x != 19.0 else 14.0)
        # --- Remise
        for y in (27.25, 28.75):
            bloc(2.2, y - 0.05, 8.6, 0.1, 0.1, rail, rond=0.01)
        for q in range(9):
            bloc(2.4 + q * 0.95, 27.0, 0.25, 2.0, 0.05, FONCE, rond=0.01)
        for a, b in ((4.5, 27.3), (6.5, 27.3), (4.5, 28.7), (6.5, 28.7)):
            tube(a, b, 0.3, 0.1, FER, 0.25, rot=(math.pi / 2, 0, 0))
        bloc(4.05, 27.3, 2.9, 1.4, 0.16, mat("#d9503a", 0.5), z=0.42)
        bloc(5.42, 27.9, 0.16, 0.16, 0.75, FER, z=0.55)
        bloc(4.7, 27.92, 1.6, 0.12, 0.1, CLAIR, z=1.28)
        lanternes(3.5, 23.6)
        armoire_electrique(10.8, 23.7)
        for x in (2.5, 3.4):
            tube(x, 30.5, 0.42, 0.14, FER, 0.2, rot=(math.radians(50), 0, 0.2))
        caisse(11.05, 30.1)
        caisse(12.0, 30.15)
        # --- Guichet
        bloc(17.05, 23.05, 2.9, 0.85, 0.75, mat("#7a4630", 0.5))
        bloc(17, 23.0, 3, 0.95, 0.1, CREME, z=0.75)
        for q in (17.1, 18.45, 19.8):
            bloc(q, 23.1, 0.08, 0.08, 0.7, LAITON, z=0.85)
        bloc(17.05, 23.08, 2.9, 0.08, 0.08, LAITON, z=1.5)
        bloc(18.1, 23.45, 0.45, 0.3, 0.25, ORANGE, z=0.85)
        for q in range(4):
            bloc(18.75 + q * 0.2, 23.5, 0.16, 0.26, 0.02, mat("#f6e6cc" if q % 2 else "#f2b84b"), z=0.86, rond=0)
        bloc(25.1, 29.05, 0.85, 1.85, 0.65, BOIS)
        bloc(25.25, 29.4, 0.5, 0.6, 0.12, LAITON, z=0.65)
        tube(25.5, 30.3, 0.2, 0.25, mat("#c8a060", 0.4, 0.6), 0.65)
        for q in range(2):
            boule(17.5 + q * 0.9, 30.4, 0.3, 0.42, mat("#c9a878", 0.95, bump=0.3), 0.9)
        tapis_rond(21.4, 27.6, 1.7, ["#f2b84b", "#a83a3c", "#c04a40"])
        # --- Salle d'attente
        banc(31, 28, 3, "#2f7a68")
        banc(38, 28, 3, "#2f7a68")
        tapis_rond(36, 26.4, 1.9, ["#f2b84b", "#2f7a68", "#3f9484"])
        fenetre(39.0, 23.7)
        pot(41.3, 24.0, 0.3, 1.1)
        pot(30.7, 30.1, 0.3, 1.0)
        # --- Consigne
        etagere(46, 23, 3)
        valise(47.05, 29.3, "#d9503a")
        valise(48.0, 29.35, "#2f9c86", 0.85)
        valise(53.05, 29.3, "#f2b84b")
        valise(53.2, 29.3, "#5a6bd0", 0.8, z=0.56)
        valise(54.05, 29.35, "#8a5fc0", 0.85)
        tapis_rond(51.4, 26.8, 1.5, ["#e3b0ff", "#5f5683", "#7566a4"])

    {"refuge": decor_refuge, "phare": decor_phare, "gare": decor_gare}[carte]()

    brut = Path(f"/tmp/{carte}-brut.png")
    s.render.filepath = str(brut)
    bpy.ops.render.render(write_still=True)
    image = Image.open(brut).convert("RGB")
    if essai:
        image.save(f"/tmp/{carte}-essai.png")
        return
    image.save(SORTIE / f"{carte}.webp", quality=84, method=6)
    # La vignette : le grand feu et ce qui l'entoure.
    x0, y0, x1, y1 = [v * FIN for v in (c["feu"][0] - 8, c["feu"][1] - 6, c["feu"][0] + 8, c["feu"][1] + 3.75)]
    image.crop((int(x0), int(y0), int(x1), int(y1))).resize((640, 390), Image.LANCZOS).save(SORTIE / f"{carte}-mini.webp", quality=82, method=6)


if __name__ == "__main__":
    choix = [a for a in sys.argv[1:] if not a.startswith("--")] or list(CARTES)
    for carte in choix:
        (SORTIE / f"{carte}.json").write_text(json.dumps(plan(carte), ensure_ascii=False, separators=(",", ":")) + "\n")
        if "--plan" not in sys.argv:
            rendre(carte, "--essai" in sys.argv)

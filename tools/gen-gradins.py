"""Les gradins des spectateurs, dans la salle de poker : modélisés avec Blender (`bpy`).

    python3 tools/gen-gradins.py [dossier de travail]

La vue de chaque salle se relit dans `assets/jeux/salle.json` : les gradins tombent
donc pile dans son décor, sans le refaire. Une seule tribune par salle, à gauche : celle
de droite est son reflet. Écrit `gradins-large.webp`, `gradins-haut.webp` et
`gradins.json` (où poser l'image et où s'assoient les spectateurs, devant d'abord).
`gen-salles.py` refait les mêmes gradins aux couleurs de chaque autre salle.
"""
import json
import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).parent))
from volume import *  # noqa: E402,F403

ICI = Path(__file__).resolve().parent.parent / "assets/jeux"

# Le milieu du premier rang, vers où il regarde (en degrés), ses places, la hauteur de sa
# marche, et dans quel ordre on s'assoit : d'abord où aucun joueur ne cache la vue.
TRIBUNES = {
    "large": dict(ou=(-7.15, 4.35), angle=52, places=4, bas=0.62, ordre=[2, 1, 3, 0, 6, 5, 7, 4]),
    "haut": dict(ou=(-5.0, 6.55), angle=24, places=3, bas=1.15, ordre=[0, 4, 5, 1, 2, 3]),
}
PAS = 1.18
RANGS = 2
FOND = 1.15
MARCHE = 0.78


# Le bois, le dessus des marches (deux teintes chacun), l'ombre dessous, le métal, puis le
# tissu et le liseré des coussins.
SALON = ("#6d2a14", "#8a3a1a", "#9c4a20", "#b45c28", "#2c0f0c", "#e2a23c", "#e8481c", "#e9a53a")


def coussin(ou, teintes):
    """Le même coussin que les tabourets, en plus petit."""
    tissu = mat(teintes[6], 0.55, bump=0.05, grain=30)
    liser = mat(teintes[7], 0.35, 0.6)
    tour([(0.02, 0.0), (0.44, 0.0), (0.5, 0.05), (0.5, 0.11), (0.43, 0.17), (0.25, 0.2), (0.02, 0.205)], tissu, ou)
    tour([(0.49, 0.035), (0.52, 0.045), (0.52, 0.065), (0.49, 0.075)], liser, ou)
    for n in range(4):
        a = n * math.pi / 4
        c, s = math.cos(a), math.sin(a)
        ligne = [(0.49, 0.1), (0.42, 0.178), (0.25, 0.208), (0.0, 0.214)]
        points = [(-r * c, -r * s, z) for r, z in ligne] + [(r * c, r * s, z) for r, z in ligne[-2::-1]]
        tuyau(liser, points, 0.011, ou)


def tribune(ou, places, bas, teintes=SALON):
    """Des marches vers `+y`, vues de face depuis `-y`. Rend les places."""
    bois = mat(teintes[0], 0.42, bump=0.12, grain=5, autre=teintes[1], vernis=0.35)
    dessus = mat(teintes[2], 0.38, bump=0.1, grain=5, autre=teintes[3], vernis=0.4)
    sombre = mat(teintes[4], 0.7)
    laiton = mat(teintes[5], 0.28, 0.9)
    l = places * PAS + 0.35
    lot, sieges = Lot(ou), []
    for r in range(RANGS):
        z, y = bas + r * MARCHE, r * FOND
        # Le plateau, sa face avant en lattes et son filet de laiton.
        lot.pave(dessus, 0, y, z - 0.12, l, FOND + 0.08, 0.12)
        avant = y - FOND / 2
        lot.pave(sombre, 0, avant + 0.1, 0, l - 0.1, 0.06, z - 0.12)
        n = int(l / 0.42)
        for i in range(n):
            x = (i + 0.5) / n * l - l / 2
            lot.pave(bois, x, avant + 0.04, 0.0 if r == 0 else z - MARCHE, l / n - 0.03, 0.07, (bas if r == 0 else MARCHE) - 0.14)
        lot.pave(laiton, 0, avant - 0.045, z - 0.085, l, 0.025, 0.05)
        for i in range(places):
            x = (i - (places - 1) / 2) * PAS
            coussin(ou @ place(x, y - 0.02, z), teintes)
            s = ou @ Vector((x, y - 0.02, z + 0.19))
            sieges.append([round(v, 2) for v in s])
    # Les joues, en escalier, et le dossier du fond avec sa rampe.
    fond = (RANGS - 0.5) * FOND
    for c in (-1, 1):
        for r in range(RANGS):
            lot.pave(bois, c * (l / 2 + 0.05), r * FOND + 0.0, 0, 0.12, FOND + 0.1, bas + r * MARCHE + 0.06)
        x = c * (l / 2 + 0.05)
        lot.pave(bois, x, fond, 0, 0.2, 0.2, bas + (RANGS - 1) * MARCHE + 1.05)
        boule(laiton, x, fond, bas + (RANGS - 1) * MARCHE + 1.17, 0.14, ou=ou)
    haut = bas + (RANGS - 1) * MARCHE
    lot.pave(bois, 0, fond, haut + 0.72, l, 0.12, 0.2)
    lot.pave(bois, 0, fond, haut + 0.2, l, 0.09, 0.16)
    lot.pose(0.02)
    return sieges


def lumieres():
    ciel("#5a1420", 0.55)
    # Le lustre au-dessus de la table, les deux lampadaires, le feu et les néons.
    lampe((0, 0.5, 9), "#ffc58a", 1500, sorte="AREA", taille=5, cible=(0, 0, 0))
    lampe((-9.3, 5.2, 5.4), "#ffb066", 420, 0.6)
    lampe((9.3, 5.2, 5.4), "#ffb066", 160, 0.6)
    lampe((0, 8.6, 1.2), "#ff7a2a", 260, 0.5)
    lampe((-3, -5, 8), "#ff9d6e", 800, 2.0)


def rendu(plan, t, tas, finesse=80, eclaire=lumieres, teintes=SALON):
    """L'image entière, transparente hors des gradins, et leurs places."""
    neuf(*plan["taille"], finesse)
    camera(plan)
    eclaire()
    # Le sol ne se voit pas : il ne garde que l'ombre.
    sol = objet([(-14, -8, 0), (14, -8, 0), (14, 14, 0), (-14, 14, 0)], [(0, 1, 2, 3)], mat("#3a1a10", 0.6))
    sol.is_shadow_catcher = True
    ou = place(*t["ou"], 0, rz=math.radians(t["angle"]))
    sieges = tribune(ou, t["places"], t["bas"], teintes)
    tas.parent.mkdir(parents=True, exist_ok=True)
    # Rien à voir hors de ce coin : inutile de le calculer.
    r = bpy.context.scene.render
    r.use_border = True
    r.border_min_x, r.border_max_x, r.border_min_y, r.border_max_y = 0, 0.42, 0.36, 1
    rendre(tas)
    tout = Image.open(tas)
    # Une ombre trop légère pour se voir n'agrandit pas l'image, et ne s'y coupe pas net.
    a = tout.getchannel("A").point(lambda a: max(0, a - 40) * 255 // 215)
    tout.putalpha(a)
    return tout, sieges


def pose(nom, plan, t, tas, finesse):
    (w, h), (tout, sieges) = plan["taille"], rendu(plan, t, tas / f"{nom}.png", finesse)
    x0, y0, x1, y1 = tout.getchannel("A").getbbox()
    tout.crop((x0, y0, x1, y1)).save(ICI / f"gradins-{nom}.webp", quality=88, method=6)
    return {"cadre": [round(x0 / w, 5), round(y0 / h, 5), round(x1 / w, 5), round(y1 / h, 5)], "places": [sieges[i] for i in t["ordre"]]}


if __name__ == "__main__":
    tas = Path(sys.argv[1] if len(sys.argv) > 1 else "/tmp/gradins")
    finesse = int(sys.argv[2]) if len(sys.argv) > 2 else 80
    salles = json.loads((ICI / "salle.json").read_text())
    plan = {nom: pose(nom, salles[nom], t, tas, finesse) for nom, t in TRIBUNES.items()}
    (ICI / "gradins.json").write_text(json.dumps(plan, separators=(",", ":")))

#!/usr/bin/env python3
"""Écrit dans places.json les places du cercle quand il s'agrandit.

    python3 tools/gen-cercle.py

`foule` donne, pour 6 puis 18 personnes autour de moi, où vont les huit coussins.
Jusqu'à 2, ils restent où le décor les a peints ; entre deux, l'application et
la version web passent de l'un à l'autre. Le banc et ma place ne bougent pas.
"""
import json
import pathlib

LIEUX = pathlib.Path(__file__).resolve().parent.parent / "assets/lieux/places.json"
MOI, FOND = 8, 4
# Les places de gauche, dans le décor de dehors : la droite est leur miroir.
# De chaque côté, la troisième va au large et la quatrième passe devant, vers moi.
LARGE = {6: {4: (0.452, 0.6045), 0: (0.345, 0.637), 2: (0.236, 0.696), 6: (0.333, 0.806)},
         18: {4: (0.413, 0.668), 0: (0.312, 0.684), 2: (0.212, 0.722), 6: (0.327, 0.820)}}


def sol(sieges):
    """Le sol vu d'ici : la hauteur dans l'image et la taille ne dépendent que du recul."""
    (_, y1, s1), (_, y2, s2) = sieges[MOI], sieges[FOND]
    pente = (y1 / s1 - y2 / s2) / (1 / s1 - 1 / s2)
    return y1 / s1 - pente / s1, pente


def main():
    lieux = json.loads(LIEUX.read_text())
    dehors = lieux["toit"]["sieges"]
    haut, pente = sol(dehors)
    pres, loin = 1 / dehors[MOI][2], 1 / dehors[FOND][2]
    for lieu in lieux.values():
        sieges = lieu["sieges"]
        h, p = sol(sieges)
        a, b = 1 / sieges[MOI][2], 1 / sieges[FOND][2]
        lieu["foule"] = []
        for places in LARGE.values():
            rang = [None] * MOI
            for i, (x, y) in places.items():
                # Le même point du sol, dans ce lieu-ci.
                recul = haut / (y - pente)
                large = (x - 0.5) * recul
                recul = a + (recul - pres) / (loin - pres) * (b - a)
                x, y, taille = large / recul, (h + p * recul) / recul, 1 / recul
                rang[i] = [round(0.5 + x, 5), round(y, 5), round(taille, 5)]
                rang[i + 1] = [round(0.5 - x, 5), round(y, 5), round(taille, 5)]
            lieu["foule"].append(rang)
    LIEUX.write_text(json.dumps(lieux, separators=(",", ":"), ensure_ascii=False))


main()

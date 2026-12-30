#!/usr/bin/env python3
"""Fabrique les sons de notification : un enregistrement par ensemble (assets/sons/*.mp3),
et sons.json, qui dit où y commence chaque son et combien il dure, en secondes.

  pip install numpy   (et ffmpeg)
  tools/gen-notifs.py [dossier]      avec un dossier, y écrit aussi chaque son en .wav

Tout est calculé ici, sans aucun enregistrement : rien à créditer. Les matières viennent
de `gen-sons.py`. L'application (`sounds.rs`) et le client web (`app.js`) lisent les mêmes
fichiers. Chaque ensemble a un son pour chaque notification (`KEYS`, les noms de
`Sound::key`) : on peut en prendre un ici et l'autre là. Le premier est celui de départ.
"""
import importlib.util, json, subprocess, sys, zlib
from pathlib import Path
import numpy as np

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("matieres", HERE / "gen-sons.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
from_sons = ("RATE", "TAU", "WOOD", "MARIMBA", "BELL", "GLASS", "IRON", "NOTE", "clock", "hiss", "struck", "string", "sweep", "swell", "tone", "pad", "mix", "room", "filtered", "warm")
RATE, TAU, WOOD, MARIMBA, BELL, GLASS, IRON, NOTE, clock, hiss, struck, string, sweep, swell, tone, pad, mix, room, filtered, warm = (getattr(m, n) for n in from_sons)

GAP = 0.12  # silence entre deux sons
KEYS = "connect disconnect join leave moved message private mention mute unmute deafen undeafen share shareend live request accepted gift lost back kicked micblocked micfreed whisper whisperfailed poke ring callend missed gamenew gameturn gamedraw gamefound gameover error".split()
# Ce qui doit s'entendre un peu plus, ou un peu moins, que le reste.
FORCE = {"poke": 1.3, "ring": 1.3, "mention": 1.15, "kicked": 1.15, "message": 0.9, "mute": 0.8, "unmute": 0.8, "deafen": 0.85, "undeafen": 0.85, "moved": 0.85, "leave": 0.9}
SETS = {}

def sound(where, key):
    def keep(make):
        SETS.setdefault(where, {})[key] = make
        return make
    return keep


# --- Zogmate : du bois chaud, un peu de feu, et le geste de chaque action ------------------
ours = lambda key: sound("zogmate", key)
KALIMBA = [(1, 1, 1), (2.0, 0.16, 0.6), (5.4, 0.14, 0.18), (8.9, 0.05, 0.1)]
def bar(note, long=0.5, hold=0.16):
    """Une lame de bois, avec le petit choc du doigt."""
    return mix(long, (0, 1, struck(long, NOTE(note), KALIMBA, hold)), (0, 0.35, struck(long, NOTE(note), MARIMBA, hold * 0.5)), (0, 0.10, struck(0.05, 1500, WOOD, 0.006)))
def bars(long, *notes, hold=0.16):
    return mix(long, *[(at, force, bar(n, min(0.7, long), hold)) for at, n, force in notes])
def puff(secs, start, end, rise=0.3, fall=4):
    return sweep(secs, start, end, rise, fall)
def knock(note, hold=0.035):
    return mix(0.25, (0, 1, struck(0.25, NOTE(note), WOOD, hold)), (0, 0.7, tone(0.2, NOTE(note) * 0.6, NOTE(note) * 0.45, 0.03)))
def click(high, low=0.0):
    """Un bouton qu'on enfonce : un cran sec, et son corps."""
    return mix(0.09, (0, 0.7, struck(0.05, high, IRON, 0.005)), (0, 0.5, struck(0.08, high * 0.31, WOOD, 0.012)), (0, low, tone(0.08, 170, 90, 0.02)))
def crackle(secs, count):
    """Quelques braises."""
    return mix(secs, *[(m.rng.uniform(0, secs * 0.8), m.rng.uniform(0.2, 1), struck(0.03, m.rng.uniform(1500, 4200), WOOD, 0.004)) for _ in range(count)])

@ours("connect")
def _():  # Le feu prend, et trois lames montent.
    return room(mix(1.1, (0, 0.17, puff(0.5, 350, 2200, 0.5, 5)), (0.05, 0.16, crackle(0.5, 9)), (0.12, 1, bars(0.95, (0, 62, 0.8), (0.1, 69, 0.8), (0.2, 74, 1), (0.2, 78, 0.5), hold=0.22))), 0.22, 0.7)

@ours("disconnect")
def _():  # On souffle dessus.
    return room(mix(1.0, (0, 1, bars(0.8, (0, 74, 0.9), (0.11, 69, 0.85), (0.22, 62, 0.9))), (0.22, 0.24, puff(0.45, 2400, 300, 0.08, 5))), 0.22, 0.7)

@ours("join")
def _():  # On toque, puis bonjour.
    return room(mix(0.65, (0, 0.8, knock(55)), (0.08, 0.7, knock(57)), (0.17, 0.95, bar(76, 0.45, 0.15))), 0.2, 0.45)

@ours("leave")
def _():  # Au revoir, et la porte se referme doucement.
    return room(mix(0.65, (0, 0.8, bar(71, 0.45, 0.11)), (0.12, 0.12, puff(0.16, 900, 350, 0.6, 3)), (0.24, 1, knock(45, 0.05))), 0.2, 0.45)

@ours("moved")
def _():  # Trois pas légers.
    return room(mix(0.5, (0, 0.6, knock(52, 0.02)), (0.1, 0.7, knock(55, 0.02)), (0.2, 0.9, knock(59, 0.025)), (0, 0.10, puff(0.32, 500, 2400, 0.7, 4))), 0.16, 0.35)

@ours("message")
def _():  # Une bulle.
    return room(mix(0.3, (0, 1, tone(0.12, 480, 980, 0.05)), (0.055, 0.5, bar(83, 0.24, 0.05))), 0.14, 0.3)

@ours("private")
def _():  # La même bulle, plus près de l'oreille : deux notes tout bas.
    return room(mix(0.55, (0, 0.9, tone(0.12, 260, 520, 0.05)), (0.08, 0.8, bar(69, 0.45, 0.12)), (0.2, 0.9, bar(72, 0.35, 0.15))), 0.2, 0.45)

@ours("mention")
def _():  # On m'appelle : deux syllabes claires, la seconde haute.
    return room(mix(0.8, (0, 0.7, tone(0.1, 480, 980, 0.04)), (0.07, 0.8, bar(79, 0.5, 0.1)), (0.18, 1, bar(86, 0.6, 0.2)), (0.18, 0.18, struck(0.6, NOTE(98), GLASS, 0.14))), 0.2, 0.5)

@ours("mute")
def _():  # Le bouton s'enfonce : grave.
    return mix(0.2, (0, 0.8, click(1500, 0.6)), (0.012, 0.8, struck(0.18, NOTE(57), KALIMBA, 0.045)))

@ours("unmute")
def _():  # Il ressort : aigu.
    return mix(0.22, (0, 0.6, click(2600)), (0.012, 0.7, struck(0.2, NOTE(76), KALIMBA, 0.05)))

def cover(opening):
    """Une note qu'on couvre avec les mains, ou qu'on découvre."""
    secs = 0.42
    x = pad(secs, (NOTE(57), NOTE(64)), 0.4, 2600) + 0.35 * hiss(secs, 300, 5000)
    k = np.linspace(0, 1, len(x)) if opening else np.linspace(1, 0, len(x))
    k = k ** 0.7
    return (filtered(x, 80, 260) * (1 - k) + x * k * 0.55) * swell(len(x), 0.55 if opening else 0.03, 4 if opening else 2.4)

@ours("deafen")
def _():
    return mix(0.5, (0, 0.5, cover(False)), (0.16, 0.9, tone(0.25, 150, 80, 0.07)))

@ours("undeafen")
def _():
    return mix(0.6, (0, 0.5, cover(True)), (0.2, 0.7, bar(76, 0.35, 0.09)))

@ours("share")
def _():  # Un écran qui s'allume.
    return room(mix(0.95, (0, 0.8, click(1900, 0.3)), (0.04, 0.22, pad(0.8, (NOTE(57), NOTE(64), NOTE(69)), 0.3, 1500) * swell(int(0.8 * RATE), 0.35, 5)), (0.12, 0.7, bar(69, 0.6, 0.15)), (0.22, 0.9, bar(76, 0.6, 0.2))), 0.18, 0.5)

@ours("shareend")
def _():
    return room(mix(0.7, (0, 0.7, bar(76, 0.4, 0.09)), (0.1, 0.8, bar(69, 0.4, 0.09)), (0.16, 0.4, tone(0.35, 440, 110, 0.12)), (0.36, 0.7, click(1500, 0.5))), 0.16, 0.4)

@ours("live")
def _():  # « À l'antenne » : le voyant s'allume, puis trois notes.
    return room(mix(1.1, (0, 0.5, click(2300, 0.3)), (0.06, 0.8, bar(72, 0.4, 0.08)), (0.16, 0.8, bar(72, 0.4, 0.08)), (0.30, 1, bar(79, 0.7, 0.24)), (0.30, 0.5, bar(84, 0.7, 0.24)), (0.26, 0.10, puff(0.6, 1200, 4200, 0.3, 5))), 0.22, 0.6)

@ours("request")
def _():  # Une main tendue : ça reste en suspens.
    return room(mix(0.95, (0, 0.8, bar(69, 0.6, 0.14)), (0.16, 0.8, bar(74, 0.6, 0.14)), (0.32, 1, bar(80, 0.6, 0.24))), 0.24, 0.6)

@ours("accepted")
def _():  # La réponse qui manquait.
    return room(mix(1.05, (0, 0.8, bar(69, 0.5, 0.12)), (0.09, 0.8, bar(74, 0.5, 0.12)), (0.2, 1, bar(81, 0.8, 0.26)), (0.2, 0.6, bar(78, 0.8, 0.26)), (0.2, 0.2, crackle(0.4, 8))), 0.24, 0.7)

def tear(secs):
    n = int(secs * RATE)
    return hiss(secs, 1600, 7500) * (0.2 + 0.8 * np.clip(np.abs(hiss(secs, 15, 90)), 0, 1.4)) * swell(n, 0.6, 3)

@ours("gift")
def _():  # Le ruban, le papier, et ce qui brille dedans.
    shine = [(0.36 + 0.065 * i, 0.55 + 0.1 * i, struck(0.7, NOTE(n), GLASS, 0.2)) for i, n in enumerate((81, 86, 90, 93))]
    return room(mix(1.3, (0, 0.28, tear(0.2)), (0.17, 0.32, tear(0.2)), *shine, (0.36, 0.6, bar(69, 0.6, 0.2))), 0.26, 0.7)

@ours("lost")
def _():  # La flamme vacille et baisse.
    flick = lambda at, note, f: (at, f, bar(note, 0.45, 0.10))
    return room(mix(1.05, flick(0, 69, 0.9), flick(0.15, 68, 0.75), flick(0.34, 62, 0.9), (0.34, 0.8, tone(0.55, 220, 62, 0.2)), (0.02, 0.13, puff(0.8, 1700, 260, 0.1, 3))), 0.2, 0.6)

@ours("back")
def _():  # Elle repart.
    return room(mix(1.0, (0, 0.20, puff(0.35, 260, 2000, 0.6, 5)), (0.04, 0.8, tone(0.3, 70, 200, 0.14)), (0.2, 0.8, bar(62, 0.5, 0.12)), (0.3, 0.9, bar(69, 0.6, 0.2)), (0.3, 0.6, bar(74, 0.6, 0.22)), (0.1, 0.16, crackle(0.4, 8))), 0.2, 0.6)

def slam(body=105):
    return warm(mix(0.6, (0, 1, tone(0.4, body * 1.5, body * 0.5, 0.09)), (0, 0.8, struck(0.5, body * 1.7, WOOD, 0.09)), (0, 0.35, hiss(0.1, 300, 3500) * np.exp(-clock(0.1) / 0.02)), (0.05, 0.25, struck(0.3, 640, IRON, 0.05))), 1.8)

@ours("kicked")
def _():  # La porte claque.
    return room(mix(0.9, (0, 0.18, puff(0.13, 400, 1500, 0.85, 3)), (0.11, 1, slam()), (0.42, 0.45, bar(50, 0.4, 0.12)), (0.42, 0.45, bar(51, 0.4, 0.12))), 0.3, 0.8)

@ours("micblocked")
def _():  # Le bouton s'enfonce, et un verrou se ferme dessus.
    return room(mix(0.5, (0, 0.8, click(1500, 0.6)), (0.12, 0.8, struck(0.2, 720, IRON, 0.03)), (0.17, 1, struck(0.25, 420, IRON, 0.04)), (0.17, 0.7, bar(50, 0.3, 0.08))), 0.14, 0.35)

@ours("micfreed")
def _():  # Le verrou s'ouvre, et le bouton ressort.
    return room(mix(0.55, (0, 0.8, struck(0.2, 420, IRON, 0.03)), (0.06, 0.8, struck(0.2, 840, IRON, 0.03)), (0.17, 0.5, click(2600)), (0.18, 0.9, bar(76, 0.35, 0.1))), 0.14, 0.35)

def squelch(secs, low=700, high=3300):
    """Le souffle d'une radio, entre deux voix."""
    return filtered(hiss(secs, low, high) * (0.75 + 0.25 * np.clip(hiss(secs, 30, 200), -1, 1)), low, high, 3)

@ours("whisper")
def _():  # Un talkie-walkie qui s'ouvre : trois bips, puis un souffle. Court : la voix l'attend.
    return compose([("radio", 796, 796, 0, 52, 1.5), ("radio", 988, 988, 50, 52, 1.3), ("radio", 1174, 1174, 100, 54, 1.1),
                    ("paper", 1400, 1700, 146, 74, 2.6), ("paper", 560, 700, 146, 74, 2.6)])

@ours("whisperfailed")
def _():  # Le même talkie, qui n'accroche pas.
    beeps = compose([("radio", 796, 796, 0, 52, 1.5), ("radio", 796, 760, 75, 52, 1.2)])
    burst = squelch(0.07) * swell(int(0.07 * RATE), 0.05, 2)
    return mix(0.6, (0, 1, beeps / np.max(np.abs(beeps))), (0.14, 0.4, burst), (0.23, 0.9, bar(55, 0.3, 0.07)), (0.35, 1, bar(51, 0.24, 0.09)))

@ours("poke")
def _():  # Un doigt sur l'épaule, deux fois, puis « hé ! ».
    boing = tone(0.28, 300, 760, 0.12) + 0.3 * tone(0.28, 600, 1520, 0.08)
    return room(mix(0.75, (0, 1, knock(58, 0.03)), (0.11, 1, knock(58, 0.03)), (0.25, 0.8, boing), (0.36, 0.6, bar(81, 0.35, 0.12))), 0.16, 0.4)

@ours("ring")
def _():  # Une ritournelle à la kalimba, qui se répète.
    tune = ((0, 74), (0.15, 78), (0.3, 81), (0.6, 78), (0.75, 81), (0.9, 86), (1.2, 81))
    low = ((0, 62), (0.6, 66), (1.2, 57))
    return room(mix(1.75, *[(t, 0.9, bar(n, 0.7, 0.2)) for t, n in tune], *[(t, 0.55, bar(n, 0.7, 0.24)) for t, n in low]), 0.22, 0.6)

@ours("callend")
def _():  # On repose le combiné.
    return room(mix(0.7, (0, 0.8, bar(74, 0.35, 0.09)), (0.13, 0.8, bar(66, 0.4, 0.11)), (0.33, 0.9, click(1100, 0.9)), (0.40, 0.5, click(900, 0.5))), 0.18, 0.4)

@ours("missed")
def _():  # Le début de la sonnerie, qui retombe.
    return room(mix(1.1, *[(t, f, bar(n, 0.6, 0.15)) for t, n, f in ((0, 74, 0.8), (0.14, 78, 0.8), (0.28, 81, 0.8), (0.52, 77, 0.8), (0.72, 70, 0.9))]), 0.24, 0.6)

def dice(secs, count):
    """Des dés qui roulent, de moins en moins vite."""
    at, hits = 0.0, []
    for i in range(count):
        hits.append((at, 1 - 0.5 * i / count, struck(0.05, m.rng.uniform(900, 1700), WOOD, 0.008)))
        at += secs / count * (0.5 + i / count)
    return mix(secs + 0.1, *hits)

@ours("gamenew")
def _():  # Les dés roulent : tu joues ?
    return room(mix(0.95, (0, 0.8, dice(0.32, 7)), (0.36, 0.8, bar(74, 0.5, 0.12)), (0.47, 1, bar(81, 0.5, 0.17))), 0.2, 0.5)

@ours("gameturn")
def _():  # Un pion posé devant moi, puis une note qui insiste.
    return room(mix(0.75, (0, 1, knock(64, 0.025)), (0.13, 0.9, bar(81, 0.5, 0.1)), (0.25, 1, bar(81, 0.5, 0.17))), 0.18, 0.45)

def stroke(secs, up):
    grain = 0.35 + 0.65 * np.clip(np.abs(hiss(secs, 40, 160)), 0, 1.3)
    return hiss(secs, 1300 if up else 900, 5200 if up else 3300) * grain * swell(int(secs * RATE), 0.45, 4)

@ours("gamedraw")
def _():  # Trois coups de crayon.
    return room(mix(0.8, (0, 0.30, stroke(0.13, True)), (0.13, 0.30, stroke(0.12, False)), (0.25, 0.34, stroke(0.17, True)), (0.44, 0.9, bar(79, 0.34, 0.13))), 0.14, 0.4)

@ours("gamefound")
def _():  # Le bouchon saute : trouvé !
    return room(mix(0.65, (0, 1, tone(0.09, 280, 1150, 0.035)), (0.08, 0.7, bar(79, 0.4, 0.08)), (0.15, 1, bar(88, 0.45, 0.14))), 0.2, 0.45)

@ours("gameover")
def _():  # Une petite fanfare de bois.
    run = ((0, 69, 0.8), (0.11, 69, 0.6), (0.22, 74, 0.9), (0.38, 78, 0.9), (0.54, 81, 1), (0.54, 74, 0.7), (0.54, 62, 0.8))
    return room(mix(1.4, *[(t, f, bar(n, 0.7, 0.22)) for t, n, f in run], (0.54, 0.2, crackle(0.5, 12))), 0.26, 0.8)

@ours("error")
def _():  # Deux coups sourds : non.
    dull = lambda n: mix(0.3, (0, 1, struck(0.3, NOTE(n), MARIMBA, 0.07)), (0, 0.8, struck(0.3, NOTE(n + 1), MARIMBA, 0.06)))
    return room(mix(0.45, (0, 0.9, dull(50)), (0.14, 1, dull(46))), 0.12, 0.3)


# --- Bruitages : de vrais gestes, presque sans note ------------------------------------------
real = lambda key: sound("bruitages", key)
def lock(high=900):
    return mix(0.2, (0, 0.6, struck(0.1, high * 1.4, IRON, 0.01)), (0.05, 1, struck(0.15, high, IRON, 0.022)), (0.05, 0.6, struck(0.15, 210, WOOD, 0.03)))
def creak(secs, a, b):
    saw = np.sign(np.sin(TAU * np.cumsum(np.linspace(a, b, int(secs * RATE))) / RATE))
    return filtered(saw, 450, 2600) * swell(int(secs * RATE), 0.6, 2)
def droplet(a, b, secs=0.14):
    return mix(secs, (0, 1, tone(secs, a, b, 0.045)), (0, 0.18, hiss(0.02, 1500, 7000) * np.exp(-clock(0.02) / 0.004)))
def hum(secs, a, b, rise=0.3, fall=2.0):
    """Un appareil qui prend ou perd son courant."""
    x = sum(tone(secs, a * k, b * k, 9, 0.02) / k for k in (1, 2, 3, 5))
    return x * swell(int(secs * RATE), rise, fall)
def bell_old(secs):
    """Le timbre d'un vieux téléphone : un marteau entre deux coupes."""
    hits = [(i * 0.043, 1, struck(0.45, 1480 if i % 2 else 1245, BELL, 0.13)) for i in range(int(secs / 0.043))]
    return mix(secs + 0.4, *hits)

@real("connect")
def _():
    return room(mix(0.95, (0, 0.8, lock(760)), (0.2, 0.12, creak(0.28, 60, 130)), (0.42, 0.12, puff(0.3, 500, 1800, 0.4, 4)), (0.5, 0.4, struck(0.4, NOTE(86), GLASS, 0.12))), 0.3, 0.7)
@real("disconnect")
def _():
    return room(mix(0.95, (0, 0.10, creak(0.26, 120, 55)), (0.27, 0.9, slam(120)), (0.52, 0.7, lock(620))), 0.3, 0.7)
@real("join")
def _():
    return room(mix(0.7, (0, 1, knock(50, 0.04)), (0.14, 0.9, knock(50, 0.04)), (0.32, 0.6, lock(980))), 0.25, 0.5)
@real("leave")
def _():
    return room(mix(0.65, (0, 0.14, puff(0.2, 1100, 400, 0.6, 3)), (0.18, 0.9, slam(140)), (0.27, 0.4, lock(880))), 0.25, 0.5)
@real("moved")
def _():
    walk = lambda f: mix(0.12, (0, 1, struck(0.12, f, WOOD, 0.022)), (0, 0.16, hiss(0.05, 700, 3000) * np.exp(-clock(0.05) / 0.012)))
    return room(mix(0.85, (0, 0.8, walk(150)), (0.19, 0.9, walk(172)), (0.38, 1, walk(150)), (0.56, 1, walk(172))), 0.25, 0.5)
@real("message")
def _():
    return room(droplet(620, 1500), 0.22, 0.4)
@real("private")
def _():  # Une enveloppe glissée sous la porte.
    slide = hiss(0.26, 1200, 5500) * (0.6 + 0.4 * np.clip(hiss(0.26, 20, 90), -1, 1)) * swell(int(0.26 * RATE), 0.55, 5)
    return room(mix(0.5, (0, 0.34, slide), (0.24, 0.9, knock(52, 0.02)), (0.31, 0.5, knock(55, 0.015))), 0.18, 0.35)
@real("mention")
def _():  # La sonnette du comptoir.
    return room(mix(1.0, (0, 0.4, click(2600)), (0.01, 1, struck(0.95, 2093, GLASS, 0.24)), (0.01, 0.4, struck(0.9, 2098, BELL, 0.18))), 0.2, 0.5)
@real("mute")
def _():
    return mix(0.12, (0, 1, click(1250, 0.9)))
@real("unmute")
def _():
    return mix(0.16, (0, 0.6, click(2300, 0.2)), (0.055, 0.9, click(3100, 0.1)))
@real("deafen")
def _():  # On pose son casque.
    return room(mix(0.5, (0, 0.2, stroke(0.13, False)), (0.13, 1, struck(0.25, 190, WOOD, 0.045)), (0.18, 0.6, struck(0.2, 330, WOOD, 0.02))), 0.15, 0.3)
@real("undeafen")
def _():  # Un bouchon qui saute.
    return room(mix(0.35, (0, 1, tone(0.09, 240, 900, 0.03)), (0.045, 0.16, puff(0.2, 3000, 900, 0.1, 5))), 0.2, 0.35)
@real("share")
def _():  # Le projecteur démarre.
    reel = [(0.3 + 0.05 * i, 0.22, struck(0.04, 1300, WOOD, 0.006)) for i in range(11)]
    return room(mix(1.0, (0, 0.9, click(1300, 0.9)), (0.05, 0.4, hum(0.85, 60, 170, 0.5, 3)), *reel), 0.16, 0.4)
@real("shareend")
def _():
    reel = [(0.05 * i * (1 + 0.09 * i), 0.24, struck(0.04, 1200, WOOD, 0.006)) for i in range(7)]
    return room(mix(0.85, *reel, (0, 0.4, hum(0.6, 170, 45, 0.03, 2.5)), (0.6, 0.9, click(1100, 0.9))), 0.16, 0.4)
@real("live")
def _():  # Le clap.
    return room(mix(0.6, (0, 0.16, creak(0.12, 140, 200)), (0.15, 1, struck(0.2, 980, WOOD, 0.018)), (0.15, 0.8, struck(0.2, 520, WOOD, 0.03)), (0.15, 0.4, hiss(0.03, 1500, 8000) * np.exp(-clock(0.03) / 0.006))), 0.35, 0.7)
@real("request")
def _():  # La sonnette de l'entrée.
    return room(mix(1.3, (0, 1, struck(0.9, NOTE(76), BELL, 0.28)), (0.36, 1, struck(0.9, NOTE(72), BELL, 0.34))), 0.3, 0.8)
@real("accepted")
def _():  # Deux verres qui trinquent.
    return room(mix(1.0, (0, 1, struck(0.9, 1870, GLASS, 0.24)), (0.008, 0.9, struck(0.9, 2230, GLASS, 0.2)), (0.06, 0.35, struck(0.6, 2790, GLASS, 0.12)), (0, 0.3, click(3300))), 0.25, 0.6)
@real("gift")
def _():
    return room(mix(1.0, (0, 0.34, tear(0.24)), (0.22, 0.36, tear(0.3)), (0.52, 0.8, struck(0.3, 230, WOOD, 0.04)), (0.62, 0.35, struck(0.35, 2637, GLASS, 0.1))), 0.2, 0.5)
@real("lost")
def _():  # La prise qu'on arrache.
    return room(mix(0.95, (0, 1, click(1700, 0.6)), (0.015, 0.22, squelch(0.07) * swell(int(0.07 * RATE), 0.05, 2)), (0.06, 0.6, hum(0.85, 210, 34, 0.02, 2.2))), 0.16, 0.4)
@real("back")
def _():
    return room(mix(0.95, (0, 0.8, click(1500, 0.7)), (0.09, 0.9, click(1900, 0.7)), (0.12, 0.6, hum(0.75, 40, 230, 0.75, 6)), (0.62, 0.4, struck(0.3, 1568, GLASS, 0.08))), 0.16, 0.4)
@real("kicked")
def _():
    return room(mix(0.9, (0, 0.3, puff(0.16, 350, 1700, 0.9, 3)), (0.14, 1, slam(82)), (0.34, 0.35, struck(0.3, 540, IRON, 0.05)), (0.42, 0.2, struck(0.3, 560, IRON, 0.04))), 0.4, 1.0)
@real("micblocked")
def _():  # Un verrou, tourné deux fois.
    return room(mix(0.45, (0, 0.9, lock(700)), (0.17, 1, lock(560))), 0.16, 0.35)
@real("micfreed")
def _():
    return room(mix(0.45, (0, 0.8, lock(820)), (0.18, 0.9, lock(1250)), (0.27, 0.12, puff(0.14, 900, 2600, 0.4, 4))), 0.16, 0.35)
@real("whisper")
def _():  # « Psst ».
    return mix(0.2, (0, 0.5, tone(0.02, 300, 120, 0.006)), (0.008, 0.5, hiss(0.18, 3800, 9500) * swell(int(0.18 * RATE), 0.12, 3)))
@real("whisperfailed")
def _():
    return mix(0.45, (0, 0.5, hiss(0.13, 3600, 9000) * swell(int(0.13 * RATE), 0.12, 2)), (0.17, 1, struck(0.25, 165, WOOD, 0.04)), (0.17, 0.5, tone(0.2, 120, 70, 0.05)))
@real("poke")
def _():  # Trois coups francs sur la porte.
    return room(mix(0.7, *[(0.13 * i, 0.85 + 0.07 * i, knock(47, 0.05)) for i in range(3)]), 0.3, 0.5)
@real("ring")
def _():
    return room(mix(2.0, (0, 1, bell_old(0.62)), (0.95, 1, bell_old(0.62))), 0.15, 0.4)
@real("callend")
def _():  # Le combiné sur son socle.
    return room(mix(0.55, (0, 1, click(900, 1)), (0.02, 0.8, struck(0.2, 260, WOOD, 0.03)), (0.11, 0.6, click(1200, 0.5)), (0.115, 0.14, struck(0.4, 1480, BELL, 0.08))), 0.16, 0.35)
@real("missed")
def _():
    return room(mix(1.15, (0, 0.9, bell_old(0.3)), (0.72, 0.9, click(900, 1)), (0.74, 0.7, struck(0.2, 240, WOOD, 0.03))), 0.16, 0.4)
@real("gamenew")
def _():
    return room(mix(0.75, (0, 0.5, dice(0.2, 7)), (0.24, 1, dice(0.36, 8))), 0.2, 0.4)
@real("gameturn")
def _():  # Un jeton d'argile sur le tapis.
    clay = lambda f: struck(0.1, f, [(1, 0.8, 1), (1.47, 0.6, 0.9), (2.09, 0.5, 0.7), (2.9, 0.25, 0.5)], 0.013)
    return room(mix(0.35, (0, 1, clay(1900)), (0.07, 0.8, clay(2150)), (0.13, 0.6, clay(2000)), (0, 0.5, tone(0.1, 180, 90, 0.02))), 0.16, 0.3)
@real("gamedraw")
def _():
    return room(mix(0.75, *[(0.15 * i, 0.4, stroke(0.16, i % 2 == 0)) for i in range(4)]), 0.1, 0.3)
@real("gamefound")
def _():  # On claque des doigts.
    snap = mix(0.12, (0, 1, struck(0.1, 1750, WOOD, 0.012)), (0, 0.5, hiss(0.06, 1200, 5500) * np.exp(-clock(0.06) / 0.01)))
    return room(mix(0.4, (0, 0.10, puff(0.05, 1500, 2500, 0.8, 3)), (0.05, 1, snap)), 0.4, 0.5)
@real("gameover")
def _():  # On applaudit.
    clap = lambda: hiss(0.05, m.rng.uniform(700, 1100), m.rng.uniform(2300, 4200)) * np.exp(-clock(0.05) / 0.009)
    hands = [(max(0.0, t + m.rng.uniform(-0.03, 0.03)), m.rng.uniform(0.3, 0.8) * min(1, (1.25 - t) * 1.6), clap()) for t in np.linspace(0, 1.15, 70)]
    return room(mix(1.3, *hands), 0.3, 0.6)
@real("error")
def _():  # Un tiroir qui coince.
    return room(mix(0.4, (0, 0.9, struck(0.2, 240, IRON, 0.02)), (0, 0.8, struck(0.2, 130, WOOD, 0.04)), (0.13, 1, struck(0.2, 210, IRON, 0.02)), (0.13, 0.9, struck(0.2, 112, WOOD, 0.05))), 0.14, 0.3)


# --- Doux et Cristal : les mêmes airs, sur deux instruments -----------------------------------
# (début, note, force). Une note grave retombe, une aiguë ouvre.
AIRS = {
    "connect": [(0, 60, 0.7), (0.11, 64, 0.8), (0.22, 67, 0.8), (0.35, 72, 1)],
    "disconnect": [(0, 72, 0.9), (0.13, 67, 0.8), (0.28, 60, 0.9), (0.28, 48, 0.6)],
    "join": [(0, 67, 0.9), (0.12, 72, 1)],
    "leave": [(0, 72, 0.9), (0.12, 65, 1)],
    "moved": [(0, 62, 0.6), (0.06, 66, 0.7), (0.12, 69, 0.8), (0.18, 74, 0.9)],
    "message": [(0, 76, 1)],
    "private": [(0, 69, 0.8), (0.15, 69, 1)],
    "mention": [(0, 79, 0.8), (0.1, 79, 0.8), (0.21, 84, 1)],
    "mute": [(0, 57, 1)],
    "unmute": [(0, 69, 0.8), (0.06, 81, 1)],
    "deafen": [(0, 65, 1), (0.08, 60, 0.8), (0.16, 53, 0.8)],
    "undeafen": [(0, 53, 0.8), (0.08, 60, 0.8), (0.16, 65, 1)],
    "share": [(0, 60, 0.8), (0.03, 67, 0.8), (0.06, 76, 1), (0.09, 79, 0.6)],
    "shareend": [(0, 76, 0.7), (0, 67, 0.7), (0.2, 64, 0.8), (0.2, 55, 0.8)],
    "live": [(0, 72, 0.8), (0.1, 72, 0.6), (0.2, 72, 0.8), (0.33, 77, 1), (0.33, 81, 0.6)],
    "request": [(0, 74, 0.9), (0.22, 81, 1)],
    "accepted": [(0, 69, 0.8), (0.09, 73, 0.8), (0.18, 76, 0.8), (0.29, 81, 1), (0.29, 69, 0.6)],
    "gift": [(0.055 * i, n, 0.6 + 0.06 * i) for i, n in enumerate((79, 83, 86, 91, 95, 98))],
    "lost": [(0, 64, 1), (0.2, 63, 0.8), (0.42, 57, 0.9)],
    "back": [(0, 57, 0.8), (0.17, 64, 0.9), (0.34, 69, 1), (0.34, 73, 0.6)],
    "kicked": [(0, 67, 0.8), (0.07, 61, 0.8), (0.14, 55, 0.9), (0.23, 43, 1), (0.23, 49, 0.8)],
    "micblocked": [(0, 57, 0.9), (0.13, 52, 0.8), (0.13, 53, 0.8)],
    "micfreed": [(0, 52, 0.8), (0.12, 76, 0.7), (0.18, 81, 1)],
    "whisper": [(0, 86, 0.7), (0.05, 93, 0.6)],
    "whisperfailed": [(0, 86, 0.6), (0.1, 63, 0.9), (0.22, 58, 1)],
    "poke": [(0, 70, 1), (0.1, 70, 1), (0.2, 70, 1), (0.36, 78, 1)],
    "ring": [(t, n, 0.9) for t, n in ((0, 72), (0.18, 79), (0.36, 76), (0.54, 84), (0.9, 72), (1.08, 79), (1.26, 76), (1.44, 81))] + [(0, 60, 0.6), (0.9, 57, 0.6)],
    "callend": [(0, 69, 0.9), (0.2, 69, 0.8), (0.4, 64, 0.9)],
    "missed": [(0, 79, 0.8), (0.18, 76, 0.8), (0.36, 72, 0.8), (0.6, 68, 1)],
    "gamenew": [(0, 74, 0.8), (0.08, 71, 0.8), (0.16, 74, 0.8), (0.24, 78, 1)],
    "gameturn": [(0, 83, 1), (0.12, 78, 1)],
    "gamedraw": [(0, 64, 0.8), (0.12, 71, 0.8), (0.24, 64, 0.8), (0.36, 74, 1)],
    "gamefound": [(0, 76, 0.8), (0.07, 88, 1)],
    "gameover": [(0, 67, 0.8), (0.12, 67, 0.6), (0.24, 72, 0.9), (0.4, 76, 0.9), (0.56, 79, 1), (0.56, 72, 0.7), (0.56, 60, 0.7)],
    "error": [(0, 51, 1), (0, 52, 0.7), (0.15, 46, 1), (0.15, 47, 0.7)],
}
# Un bref : la voix l'attend, ou le doigt vient de cliquer.
BRISK = {"mute", "unmute", "whisper", "deafen", "undeafen", "message"}

def felt(note, hold):
    """Un piano étouffé : pas d'attaque, peu d'aigus."""
    long, f = hold * 3.2, NOTE(note)
    t = clock(long)
    x = sum(g * np.sin(TAU * f * k * t) * np.exp(-t * (0.7 + 0.5 * k) / hold) for k, g in ((1, 1), (2, 0.28), (3, 0.09), (4, 0.03)))
    return x * np.minimum(1, t / 0.012) + 0.02 * filtered(hiss(long, 200, 900), 200, 900) * np.exp(-t / 0.02)

def glass(note, hold):
    """Un verre qu'on effleure, une octave plus haut."""
    note += 12 if note < 80 else 0
    long = hold * 3.6
    return struck(long, NOTE(note), GLASS, hold * 1.3) + 0.35 * struck(long, NOTE(note) * 1.004, GLASS, hold)

def play(key, voice, hold):
    hold = 0.05 if key in BRISK else hold
    parts = [(t, f, voice(n, hold)) for t, n, f in AIRS[key]]
    return mix(max(t + len(x) / RATE for t, _, x in parts), *parts)

for key in KEYS:
    @sound("doux", key)
    def _(key=key):
        x = play(key, felt, 0.17)
        return x if key in BRISK else room(x, 0.28, 0.7, 1500, early=False)
    @sound("cristal", key)
    def _(key=key):
        x = play(key, glass, 0.15)
        return x if key in BRISK else room(x, 0.3, 0.8, 5000, early=False)


# --- Arcade : une vieille console ---------------------------------------------------------------
game = lambda key: sound("arcade", key)
def square(secs, a, b=None, duty=0.5, fall=9.0, curve=1.0, wobble=0.0):
    """Une onde carrée, de la note `a` à la note `b`."""
    t = np.linspace(0, 1, int(secs * RATE), endpoint=False)
    f = NOTE(a + ((a if b is None else b) - a) * t ** curve + wobble * np.sin(TAU * 7 * t * secs))
    phase = np.cumsum(f) / RATE % 1
    x = np.where(phase < duty, 1.0, -1.0) * np.exp(-t * secs * fall) * np.minimum(1, (1 - t) * secs / 0.006)
    return filtered(x - np.mean(x), 60, 7000)
def noise(secs, hold, fall=14.0):
    """Le bruit d'une console : tiré au sort, puis tenu."""
    n = int(secs * RATE)
    x = np.repeat(m.rng.choice([-1.0, 1.0], n // hold + 1), hold)[:n]
    return filtered(x * np.exp(-clock(secs) * fall)[:n], 60, 7000)
def run(step, *notes, duty=0.5, last=0.2, fall=4.0):
    """Des notes à la suite, la dernière tenue."""
    parts = [(i * step, 1, square(last if i == len(notes) - 1 else step, n, duty=duty, fall=6 if i == len(notes) - 1 else fall)) for i, n in enumerate(notes) if n]
    return mix((len(notes) - 1) * step + last, *parts)
def join(*parts):
    return mix(max(at + len(x) / RATE for at, _, x in parts), *parts)

ARCADE = {
    "connect": lambda: run(0.07, 60, 64, 67, 72, 76, 79, 84, last=0.3),
    "disconnect": lambda: run(0.08, 79, 76, 72, 67, 60, 48, last=0.25),
    "join": lambda: run(0.08, 67, 0, 74, last=0.16, duty=0.25),
    "leave": lambda: run(0.08, 74, 0, 65, last=0.16, duty=0.25),
    "moved": lambda: square(0.26, 48, 84, 0.25, 3),
    "message": lambda: square(0.09, 81, 88, 0.25, 12),
    "private": lambda: join((0, 1, square(0.08, 69, 76, 0.125, 10)), (0.12, 1, square(0.1, 69, 76, 0.125, 10))),
    "mention": lambda: run(0.075, 83, 88, last=0.42, duty=0.5),
    "mute": lambda: square(0.11, 60, 48, 0.5, 10),
    "unmute": lambda: square(0.11, 72, 84, 0.5, 10),
    "deafen": lambda: run(0.05, 67, 60, 55, 48, last=0.1),
    "undeafen": lambda: run(0.05, 48, 55, 60, 67, last=0.1),
    "share": lambda: join((0, 1, run(0.035, 57, 64, 69, 57, 64, 69, 76, last=0.1)), (0.3, 1, square(0.32, 81, duty=0.25, fall=6))),
    "shareend": lambda: join((0, 1, square(0.4, 76, 40, 0.25, 3)), (0.4, 0.8, noise(0.08, 6, 30))),
    "live": lambda: run(0.09, 72, 72, 72, 0, 79, last=0.35, duty=0.25),
    "request": lambda: run(0.1, 74, 0, 74, 81, last=0.32, duty=0.125),
    "accepted": lambda: run(0.06, 69, 73, 76, 81, 76, 81, last=0.3),
    "gift": lambda: run(0.045, 72, 79, 76, 84, 79, 88, 84, 91, 96, last=0.3, duty=0.25),
    "lost": lambda: join((0, 1, square(0.3, 64, 58, 0.5, 2, wobble=0.6)), (0.3, 1, square(0.5, 56, 34, 0.5, 2.5, wobble=0.8))),
    "back": lambda: join((0, 1, square(0.3, 36, 60, 0.5, 1)), (0.3, 1, run(0.07, 64, 69, 76, last=0.28))),
    "kicked": lambda: join((0, 1, square(0.14, 72, 45, 0.5, 4)), (0.12, 1.1, noise(0.42, 14, 7))),
    "micblocked": lambda: join((0, 1, square(0.09, 60, 48, 0.5, 10)), (0.12, 1, square(0.09, 45, fall=6)), (0.24, 1, square(0.12, 45, fall=8))),
    "micfreed": lambda: join((0, 1, square(0.08, 45, fall=6)), (0.1, 1, run(0.05, 72, 79, 84, last=0.14))),
    "whisper": lambda: join((0, 0.7, noise(0.07, 2, 20)), (0.08, 1, square(0.1, 91, 96, 0.125, 14))),
    "whisperfailed": lambda: join((0, 0.7, noise(0.07, 2, 20)), (0.1, 1, square(0.12, 57, 55, 0.25, 6)), (0.24, 1, square(0.2, 51, 46, 0.25, 6))),
    "poke": lambda: join(*[(0.1 * i, 1, square(0.07, 64, 72, 0.5, 8)) for i in range(3)], (0.36, 1, square(0.26, 72, 91, 0.5, 5))),
    "ring": lambda: join(*[(0.8 * k + 0.05 * i, 1, square(0.05, 84 if i % 2 else 79, duty=0.25, fall=2)) for k in range(2) for i in range(10)], *[(0.8 * k, 0.5, square(0.5, 55, fall=3)) for k in range(2)]),
    "callend": lambda: join(*[(0.2 * i, 1, square(0.12, 71 - 3 * i, duty=0.5, fall=4)) for i in range(3)]),
    "missed": lambda: join((0, 1, run(0.05, 84, 79, 84, 79, 84, 79, last=0.05, duty=0.25)), (0.38, 1, square(0.16, 72, fall=5)), (0.56, 1, square(0.34, 66, 62, 0.5, 5))),
    "gamenew": lambda: run(0.08, 67, 67, 0, 67, 72, 76, last=0.24, duty=0.25),
    "gameturn": lambda: join(*[(0.13 * i, 1, square(0.09, 88, duty=0.5, fall=10)) for i in range(3)]),
    "gamedraw": lambda: join((0, 0.8, noise(0.07, 3, 12)), (0.1, 0.8, noise(0.07, 5, 12)), (0.2, 0.8, noise(0.07, 3, 12)), (0.31, 1, square(0.18, 76, 83, 0.25, 7))),
    "gamefound": lambda: square(0.24, 60, 96, 0.5, 5, 0.6),
    "gameover": lambda: join((0, 1, run(0.11, 67, 67, 67, 72, 0, 67, 72, last=0.45)), (0.66, 0.7, square(0.45, 64, fall=6)), (0.33, 0.6, square(0.3, 48, fall=4))),
    "error": lambda: join((0, 1, square(0.12, 43, duty=0.5, fall=3)), (0.16, 1, square(0.24, 38, duty=0.5, fall=5))),
}
for key, make in ARCADE.items():
    game(key)(make)


# --- Classique : les premiers sons de Zogmate ----------------------------------------------------
# [matière, fréquence de départ, d'arrivée, début et durée en ms, force]
SHAPES = {
    "soft": ([(1, 1), (2, 0.2)], 12, 2), "bell": ([(1, 0.8), (2.76, 0.4), (5.4, 0.2)], 2, 4),
    "wood": ([(1, 1), (3.93, 0.5), (9.2, 0.15)], 1.5, 6), "drop": ([(1, 1)], 4, 1.5),
    "buzz": ([(1, 0.6), (3, 0.35), (5, 0.22), (7, 0.15), (9, 0.1)], 10, 1.2), "air": ([], 5, 0.5), "paper": ([], 2, 0.8),
    "radio": ([(1, 1), (3, 0.25), (5, 0.09)], 4, 0.2),
}
CLASSIC = {
    "connect": [("soft", 261.63, 261.63, 0, 620, 0.55), ("bell", 523.25, 523.25, 0, 420, 0.7), ("bell", 783.99, 783.99, 120, 420, 0.7), ("bell", 1046.5, 1046.5, 240, 560, 0.8)],
    "disconnect": [("bell", 783.99, 783.99, 0, 300, 0.75), ("bell", 523.25, 523.25, 130, 320, 0.75), ("bell", 349.23, 349.23, 260, 520, 0.8), ("soft", 174.61, 130.81, 260, 560, 0.8)],
    "join": [("wood", 392, 392, 0, 90, 1), ("wood", 659.25, 659.25, 110, 190, 1)],
    "leave": [("air", 1500, 320, 0, 240, 0.8), ("soft", 170, 95, 190, 210, 1.3)],
    "moved": [("air", 500, 3800, 0, 230, 1), ("wood", 880, 880, 200, 90, 0.6)],
    "message": [("drop", 520, 1250, 0, 90, 1), ("drop", 780, 1750, 95, 90, 0.7)],
    "private": [("drop", 300, 700, 0, 110, 1), ("soft", 587.33, 587.33, 130, 110, 0.8), ("soft", 880, 880, 250, 260, 0.8)],
    "mention": [("drop", 520, 1250, 0, 90, 0.9), ("bell", 1174.7, 1174.7, 110, 130, 0.7), ("bell", 1760, 1760, 230, 380, 0.8)],
    "mute": [("wood", 233.08, 185, 0, 130, 1.3)],
    "unmute": [("wood", 932.33, 932.33, 0, 50, 1.2), ("wood", 1244.5, 1244.5, 65, 90, 1.2)],
    "deafen": [("soft", 620, 130, 0, 330, 1.1)],
    "undeafen": [("soft", 130, 620, 0, 330, 1.1)],
    "share": [("buzz", 220, 220, 0, 380, 0.55), ("buzz", 329.63, 329.63, 60, 340, 0.5), ("buzz", 440, 440, 120, 420, 0.5)],
    "live": [("air", 700, 3000, 0, 200, 0.9), ("buzz", 659.25, 659.25, 180, 110, 0.6), ("buzz", 987.77, 987.77, 300, 380, 0.6)],
    "shareend": [("buzz", 440, 440, 0, 120, 0.5), ("buzz", 329.63, 329.63, 110, 120, 0.5), ("buzz", 220, 110, 220, 300, 0.7)],
    "request": [("bell", 987.77, 987.77, 0, 200, 0.7), ("bell", 1480, 1480, 200, 460, 0.7)],
    "accepted": [("wood", 523.25, 523.25, 0, 90, 0.9), ("wood", 659.25, 659.25, 80, 90, 0.9), ("wood", 783.99, 783.99, 160, 90, 0.9), ("bell", 1046.5, 1046.5, 240, 420, 0.8)],
    "gift": [("paper", 1800, 3600, 0, 240, 1), ("bell", 1568, 1568, 220, 160, 0.6), ("bell", 2093, 2093, 320, 160, 0.6), ("bell", 2637, 2637, 420, 440, 0.7)],
    "lost": [("buzz", 392, 98, 0, 520, 0.8), ("soft", 196, 65, 120, 560, 0.9)],
    "back": [("buzz", 98, 196, 0, 140, 0.8), ("bell", 659.25, 659.25, 130, 160, 0.8), ("bell", 987.77, 987.77, 260, 420, 0.8)],
    "kicked": [("air", 300, 1400, 0, 130, 0.9), ("wood", 130, 90, 120, 160, 1.6), ("buzz", 98, 73.4, 130, 420, 0.8)],
    "micblocked": [("wood", 233.08, 185, 0, 110, 1.3), ("buzz", 185, 185, 110, 260, 0.7)],
    "micfreed": [("buzz", 185, 370, 0, 160, 0.6), ("wood", 1244.5, 1244.5, 160, 110, 1.2)],
    "callend": [("soft", 480, 480, 0, 130, 0.9), ("soft", 480, 480, 220, 130, 0.9), ("soft", 480, 480, 440, 130, 0.9)],
    "missed": [("bell", 880, 880, 0, 200, 0.65), ("bell", 698.46, 698.46, 0, 200, 0.65), ("bell", 587.33, 587.33, 240, 200, 0.7), ("bell", 440, 440, 460, 440, 0.8)],
    "whisper": [("air", 4200, 2400, 0, 110, 1.2), ("bell", 1396.9, 1396.9, 80, 140, 0.8)],
    "whisperfailed": [("air", 3600, 700, 0, 150, 1.2), ("soft", 311.13, 293.66, 140, 110, 1.1), ("soft", 220, 196, 270, 230, 1.2)],
    "poke": [("wood", 311.13, 280, 0, 90, 1.5), ("wood", 311.13, 280, 120, 90, 1.5), ("wood", 311.13, 280, 240, 90, 1.5), ("buzz", 740, 1108.7, 380, 240, 0.8)],
    "ring": [("bell", 880, 880, 0, 330, 0.65), ("bell", 698.46, 698.46, 0, 330, 0.65), ("bell", 880, 880, 380, 420, 0.65), ("bell", 698.46, 698.46, 380, 420, 0.65)],
    "gamenew": [("wood", 587.33, 523.25, 0, 60, 1), ("wood", 440, 392, 80, 60, 1), ("wood", 698.46, 659.25, 150, 60, 1), ("bell", 880, 880, 240, 380, 0.7)],
    "gameturn": [("wood", 1568, 1568, 0, 70, 1.1), ("wood", 1046.5, 1046.5, 120, 160, 1.2)],
    "gamedraw": [("air", 2600, 1400, 0, 180, 0.9), ("air", 1400, 2600, 180, 180, 0.9), ("drop", 700, 1400, 360, 140, 1)],
    "gamefound": [("drop", 330, 990, 0, 110, 1), ("soft", 1318.5, 1318.5, 110, 240, 0.8)],
    "gameover": [("buzz", 392, 392, 0, 110, 0.6), ("buzz", 392, 392, 130, 80, 0.6), ("buzz", 523.25, 523.25, 230, 160, 0.6), ("buzz", 659.25, 659.25, 400, 420, 0.6)],
    "error": [("buzz", 155.56, 155.56, 0, 120, 0.9), ("buzz", 116.54, 116.54, 150, 220, 0.9)],
}
def compose(layers):
    """Comme `compose` dans `sounds.rs`, qui sert encore aux jeux."""
    out = np.zeros(int((max(l[3] + l[4] for l in layers) + 60) / 1000 * RATE))
    for timbre, a, b, start, long, gain in layers:
        partials, attack, fall = SHAPES[timbre]
        n, at = int(long / 1000 * RATE), int(start / 1000 * RATE)
        t = np.arange(n) / n
        f = a * (b / a) ** t
        env = np.minimum(1, np.arange(n) / (attack / 1000 * RATE)) * np.exp(-t * fall) * np.minimum(1, (1 - t) / 0.2)
        if partials:
            turn = TAU * np.cumsum(f) / RATE
            s = sum(g * np.sin(turn * k) * np.exp(-t * fall * (k - 1) * 0.4) * (f * k < RATE * 0.45) for k, g in partials)
        else:
            noise, s, low, band, rough = m.rng.uniform(-1, 1, n), np.empty(n), 0.0, 0.0, 1.0
            for i in range(n):
                c = 2 * np.sin(np.pi * f[i] / RATE)
                low += c * band
                band += c * (noise[i] - low - 0.35 * band)
                if timbre == "paper" and i % int(RATE * 0.003) == 0:
                    rough = 0.25 + 0.75 * (noise[i] * 0.5 + 0.5)
                s[i] = band * 1.5 * rough
            s *= np.sin(np.pi * t)
        out[at : at + n] += s * env * gain
    return out
for key, layers in CLASSIC.items():
    sound("classique", key)(lambda layers=layers: compose(layers))


# --- Les fichiers --------------------------------------------------------------------------------
LOUD, PEAK = 0.05, 0.34

def loudness(x):
    """Force perçue : l'oreille entend mal les graves et l'extrême aigu (courbe A), et
    retient le moment le plus fort."""
    n = len(x) + RATE // 4
    f2 = np.fft.rfftfreq(n, 1 / RATE) ** 2
    curve = 1.2589 * 12194 ** 2 * f2 ** 2 / ((f2 + 20.6 ** 2) * np.sqrt((f2 + 107.7 ** 2) * (f2 + 737.9 ** 2)) * (f2 + 12194 ** 2))
    y = np.fft.irfft(np.fft.rfft(x, n) * curve, n) ** 2
    size = int(0.12 * RATE)
    return np.sqrt(np.max(np.convolve(y, np.ones(size) / size, "valid")))

def finished(where, key):
    m.rng = np.random.default_rng(zlib.crc32(f"{where} {key}".encode()))
    x = filtered(SETS[where][key](), 50, 13000)
    x *= min(LOUD * FORCE.get(key, 1) / loudness(x), PEAK / np.max(np.abs(x)))
    # Du silence devant ferait attendre ; derrière, la queue s'efface quand on ne l'entend plus.
    heard = np.nonzero(np.abs(x) > 0.0015)[0]
    x = x[heard[0] : heard[-1] + 1]
    fade = min(len(x) // 4, int(0.04 * RATE))
    x[len(x) - fade :] *= np.linspace(1, 0, fade)
    return x

def main():
    root = HERE.parent / "assets/sons"
    root.mkdir(exist_ok=True)
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    index = {}
    for where, sounds in SETS.items():
        assert set(sounds) == set(KEYS), (where, set(KEYS) ^ set(sounds))
        tape, places, at = [np.zeros(int(GAP * RATE))], {}, GAP
        for key in KEYS:
            x = finished(where, key)
            places[key] = [round(at, 3), round(len(x) / RATE, 4)]
            if out:
                (out / where).mkdir(parents=True, exist_ok=True)
                m.write(out / where / f"{key}.wav", x)
            # Un nombre entier de millièmes : la place écrite est exacte.
            n = int(np.ceil((len(x) / RATE + GAP) * 1000)) * RATE // 1000
            tape.append(np.pad(x, (0, n - len(x))))
            at += n / RATE
        index[where] = places
        raw = root / f"{where}.tmp.wav"
        m.write(raw, np.concatenate(tape))
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", raw, "-c:a", "libmp3lame", "-b:a", "64k", "-map_metadata", "-1", root / f"{where}.mp3"], check=True)
        raw.unlink()
        print(f"{where} : {at:.0f} s, {(root / f'{where}.mp3').stat().st_size // 1024} Ko")
    lines = [f'"{where}":{{' + ",".join(f'"{k}":{json.dumps(v, separators=(",", ":"))}' for k, v in places.items()) + "}" for where, places in index.items()]
    (root / "sons.json").write_text("{" + ",\n".join(lines) + "}\n", encoding="utf-8")

if __name__ == "__main__":
    main()

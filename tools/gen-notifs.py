#!/usr/bin/env python3
"""Fabrique les sons de notification : un enregistrement par ensemble (assets/sons/*.mp3),
et sons.json, qui dit où y commence chaque son et combien il dure, en secondes.

  pip install numpy   (et ffmpeg)
  tools/gen-notifs.py [dossier]      avec un dossier, y écrit aussi chaque son en .wav

Tout est calculé ici, sans aucun enregistrement : rien à créditer. Les matières viennent
de `gen-sons.py`. L'application (`sounds.rs`) et le client web (`app.js`) lisent les mêmes
fichiers. Chaque ensemble a un son pour chaque notification (`KEYS`, les noms de
`Sound::key`) : on peut en prendre un ici et l'autre là. Le premier est celui de départ.
Un enregistrement de plus, `animations.mp3`, a un bruit par animation de poke.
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


# --- Zogmate : à chaque action, un bruit qu'on reconnaît sans l'avoir appris ------------------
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

def vowel(secs, a, b, formants, breath=0.02):
    """Une voix, de la note `a` à la note `b` (Hz) : la gorge, puis la bouche."""
    n = int(secs * RATE)
    phase = np.cumsum(np.linspace(a, b, n) * (1 + 0.012 * np.sin(TAU * 6 * clock(secs)[:n]))) / RATE % 1
    x = 1 - 2 * phase + breath * hiss(secs, 200, 6000)
    return sum(g * filtered(x, f * 0.86, f * 1.16, 3) for f, g in formants)
def whistle(secs, a, b, curve=1.0):
    """Quelqu'un siffle : presque pur, avec du souffle."""
    n = int(secs * RATE)
    f = a * (b / a) ** (np.linspace(0, 1, n) ** curve) * (1 + 0.006 * np.sin(TAU * 7 * clock(secs)[:n]))
    air = filtered(hiss(secs, 800, 5000), min(a, b) * 0.8, max(a, b) * 1.3)
    return (np.sin(TAU * np.cumsum(f) / RATE) + 0.10 * air) * np.minimum(1, np.linspace(0, 1, n) / 0.12) * np.minimum(1, np.linspace(1, 0, n) / 0.25)
def bubbles(secs, count, low=250, high=900):
    return mix(secs, *[(m.rng.uniform(0, secs * 0.8), m.rng.uniform(0.3, 1), (lambda f: tone(0.07, f, f * 1.7, 0.025))(m.rng.uniform(low, high))) for _ in range(count)])
def clapping(secs, count):
    clap = lambda: hiss(0.05, m.rng.uniform(700, 1100), m.rng.uniform(2300, 4200)) * np.exp(-clock(0.05) / 0.009)
    return mix(secs, *[(m.rng.uniform(0, secs * 0.93), m.rng.uniform(0.3, 1), clap()) for _ in range(count)]) * np.linspace(1, 0.1, int(secs * RATE))

@ours("connect")
def _():  # Une allumette qu'on craque : le feu prend, et l'accord chauffe.
    scratch = hiss(0.17, 2200, 8500) * (0.35 + 0.65 * np.clip(np.abs(hiss(0.17, 40, 160)), 0, 1.3)) * swell(int(0.17 * RATE), 0.75, 4)
    return room(mix(1.15, (0, 0.30, scratch), (0.15, 0.55, puff(0.5, 420, 1500, 0.12, 5)), (0.2, 0.35, crackle(0.8, 26)), (0.3, 0.30, pad(0.8, (NOTE(50), NOTE(57), NOTE(62), NOTE(66)), 0.3, 1300) * swell(int(0.8 * RATE), 0.25, 5))), 0.2, 0.6)

@ours("disconnect")
def _():  # Un seau d'eau sur le feu : « pshhh ».
    steam = hiss(0.95, 2600, 9500) * np.exp(-clock(0.95) / 0.26) * np.minimum(1, clock(0.95) / 0.02)
    return room(mix(1.05, (0, 0.6, hiss(0.12, 300, 2200) * np.exp(-clock(0.12) / 0.03)), (0, 0.25, tone(0.2, 170, 70, 0.06)), (0.05, 0.6, steam), (0.1, 0.4, bubbles(0.5, 7, 180, 420))), 0.18, 0.5)

@ours("join")
def _():  # La clochette au-dessus de la porte d'une boutique.
    ding = lambda f, h: struck(0.8, f, [(1, 1, 1), (2.41, 0.5, 0.6), (3.9, 0.3, 0.35), (6.1, 0.12, 0.2)], h)
    return room(mix(0.85, (0, 0.8, ding(1650, 0.10)), (0.07, 0.6, ding(1960, 0.08)), (0.15, 1, ding(1650, 0.18)), (0.24, 0.6, ding(1960, 0.16)), (0.35, 0.35, ding(1650, 0.14))), 0.2, 0.4)

@ours("leave")
def _():  # La porte grince et se referme.
    return room(mix(0.75, (0, 0.30, creak(0.32, 115, 58)), (0.34, 1, slam(95)), (0.43, 0.35, lock(760))), 0.25, 0.5)

@ours("moved")
def _():  # Des pas qui changent de pièce.
    foot = lambda f: mix(0.12, (0, 1, struck(0.12, f, WOOD, 0.024)), (0.012, 0.22, hiss(0.06, 500, 2400) * np.exp(-clock(0.06) / 0.014)))
    return room(mix(0.7, (0, 1, foot(165)), (0.14, 0.8, foot(205)), (0.28, 0.9, foot(165)), (0.42, 0.7, foot(205))), 0.25, 0.4)

@ours("message")
def _():  # Une bulle qui éclate.
    return room(mix(0.2, (0, 1, tone(0.1, 420, 1150, 0.04)), (0.075, 0.35, hiss(0.02, 1500, 7000) * np.exp(-clock(0.02) / 0.004))), 0.12, 0.25)

@ours("private")
def _():  # Deux touches de machine à écrire, et sa clochette.
    key = lambda f: mix(0.08, (0, 0.9, struck(0.08, f, IRON, 0.007)), (0, 0.8, struck(0.08, f * 0.22, WOOD, 0.012)))
    return room(mix(0.34, (0, 0.9, key(1500)), (0.07, 0.8, key(1720)), (0.14, 0.42, struck(0.2, 2850, GLASS, 0.06))), 0.08, 0.15)

@ours("mention")
def _():  # On me siffle : « fuit-fuiiit ! »
    return room(mix(0.65, (0, 0.8, whistle(0.15, 1250, 2150)), (0.22, 1, whistle(0.36, 1300, 2500, 0.6))), 0.25, 0.5)

@ours("mute")
def _():  # Le bouton s'enfonce : grave.
    return mix(0.2, (0, 0.8, click(1500, 0.6)), (0.012, 0.8, struck(0.18, NOTE(57), KALIMBA, 0.045)))

@ours("unmute")
def _():  # Il ressort : aigu.
    return mix(0.22, (0, 0.6, click(2600)), (0.012, 0.7, struck(0.2, NOTE(76), KALIMBA, 0.05)))

@ours("deafen")
def _():  # La tête sous l'eau.
    n = int(0.45 * RATE)
    under = filtered(hiss(0.45, 60, 420), 60, 420) * swell(n, 0.1, 3)
    return mix(0.5, (0, 0.5, hiss(0.07, 500, 4500) * np.exp(-clock(0.07) / 0.02)), (0.01, 0.55, under), (0.07, 0.8, bubbles(0.4, 8, 160, 420)))

@ours("undeafen")
def _():  # On sort de l'eau, l'air revient.
    n = int(0.3 * RATE)
    return mix(0.5, (0, 0.7, bubbles(0.18, 5, 350, 800)), (0.14, 0.45, hiss(0.3, 900, 8500) * swell(n, 0.12, 5)), (0.26, 0.35, tone(0.06, 1300, 2100, 0.015)), (0.36, 0.3, tone(0.06, 1600, 2500, 0.015)))

def brass(secs, *notes):
    """Des cuivres : le timbre s'ouvre avec le souffle, puis se referme."""
    t, out = clock(secs), 0
    blow = np.minimum(1, t / 0.035) * np.minimum(1, t[::-1] / 0.09) * (0.75 + 0.25 * np.exp(-t / 0.12))
    for note in notes:
        turn = TAU * NOTE(note) * (t + 0.0006 * np.sin(TAU * 5.5 * t) * np.minimum(1, t / 0.4) / 5.5)
        out = out + sum(np.sin(turn * k) / k ** 0.7 * blow ** (1 + 0.45 * k) for k in range(1, 13) if NOTE(note) * k < 9000)
    return out / len(notes)

def curtain(secs, tune):
    """Un rideau de scène : l'étoffe qui file, et ses anneaux sur la tringle."""
    cloth = hiss(secs, 500, 5000) * swell(int(secs * RATE), 0.6, 5)
    rail = [(0.02 + (secs - 0.06) * (i / 13) ** 0.8, 0.12 + 0.012 * i, struck(0.05, 2600 + tune * i, IRON, 0.008)) for i in range(14)]
    return cloth, rail

@ours("share")
def _():  # Le rideau s'ouvre sur la scène : « ta-daaa ! »
    cloth, rail = curtain(0.36, 90)
    return room(mix(1.2, (0, 0.2, cloth), *rail, (0.34, 0.55, brass(0.11, 60, 67, 72, 76)), (0.48, 0.75, brass(0.6, 60, 67, 72, 76, 79))), 0.2, 0.5)

@ours("shareend")
def _():  # Deux notes qui redescendent, et le rideau se referme.
    cloth, rail = curtain(0.34, -70)
    rail = [(0.24 + at, 1.3 * force, ring) for at, force, ring in rail]
    return room(mix(0.85, (0, 0.5, brass(0.1, 60, 64, 67, 72)), (0.13, 0.5, brass(0.22, 55, 60, 64)), (0.24, 0.3, cloth), *rail, (0.56, 1, tone(0.22, 130, 62, 0.06))), 0.16, 0.4)

@ours("live")
def _():  # Le générique d'une émission : un roulement, et le jingle.
    roll = [(0.021 * i, 0.12 + 0.03 * i, mix(0.06, (0, 1, hiss(0.05, 900, 6000) * np.exp(-clock(0.05) / 0.012)), (0, 0.5, tone(0.05, 240, 190, 0.02)))) for i in range(12)]
    crash = hiss(0.7, 3500, 11000) * np.exp(-clock(0.7) / 0.16)
    beat = lambda note, long: mix(long, (0, 1, string(long, NOTE(note), 0.9, 0.5)), (0, 0.6, string(long, NOTE(note + 12), 0.9, 0.4)), (0, 0.5, bar(note, long, 0.2)))
    return room(mix(1.35, *roll, (0.27, 0.9, beat(74, 0.2)), (0.37, 0.8, beat(74, 0.2)), (0.47, 0.9, beat(79, 0.2)), (0.62, 1, beat(83, 0.6)), (0.62, 0.8, beat(86, 0.6)), (0.62, 0.8, tone(0.25, 150, 75, 0.08)), (0.62, 0.22, crash)), 0.2, 0.5)

@ours("request")
def _():  # Quelqu'un sonne à la porte : « ding, dong ».
    chime = lambda n: struck(1.1, NOTE(n), [(1, 1, 1), (2, 0.4, 0.7), (3.0, 0.2, 0.5), (4.2, 0.12, 0.3)], 0.32)
    return room(mix(1.35, (0, 1, chime(76)), (0.38, 1, chime(72))), 0.25, 0.7)

@ours("accepted")
def _():  # Tope là, et on trinque.
    slap = hiss(0.1, 600, 5500) * np.exp(-clock(0.1) / 0.014)
    clink = lambda f: struck(0.7, f, GLASS, 0.17)
    return room(mix(0.95, (0, 1, slap), (0, 0.6, tone(0.1, 260, 130, 0.02)), (0.24, 0.32, clink(2350)), (0.25, 0.32, clink(2790)), (0.33, 0.14, clink(3520))), 0.25, 0.5)

def tear(secs):
    n = int(secs * RATE)
    return hiss(secs, 1600, 7500) * (0.2 + 0.8 * np.clip(np.abs(hiss(secs, 15, 90)), 0, 1.4)) * swell(n, 0.6, 3)

@ours("gift")
def _():  # Le papier qu'on arrache, puis une boîte à musique.
    comb = lambda n: struck(0.5, NOTE(n), [(1, 1, 1), (6.27, 0.25, 0.2), (2, 0.12, 0.6)], 0.16)
    return room(mix(1.45, (0, 0.45, tear(0.18)), (0.15, 0.5, tear(0.2)), *[(0.42 + 0.115 * i, 0.55, comb(n)) for i, n in enumerate((88, 84, 88, 91, 96))]), 0.25, 0.6)

@ours("lost")
def _():  # Un court-circuit, puis le courant tombe.
    zap = lambda secs: filtered(np.sign(np.sin(TAU * 100 * clock(secs))) * hiss(secs, 1500, 8000), 900, 8000) * np.exp(-clock(secs) / (secs * 0.5))
    return room(mix(1.0, (0, 0.40, zap(0.07)), (0.12, 0.45, zap(0.12)), (0.24, 0.6, hum(0.7, 230, 32, 0.02, 1.8))), 0.14, 0.4)

@ours("back")
def _():  # La prise rentre, et le courant remonte.
    return room(mix(0.95, (0, 1, click(1500, 0.9)), (0.07, 0.8, click(1900, 0.6)), (0.12, 0.55, hum(0.55, 45, 330, 0.85, 8)), (0.62, 0.30, np.sin(TAU * 1320 * clock(0.09)) * swell(int(0.09 * RATE), 0.1, 2)), (0.74, 0.34, np.sin(TAU * 1760 * clock(0.14)) * swell(int(0.14 * RATE), 0.1, 2))), 0.12, 0.3)

def slam(body=105):
    return warm(mix(0.6, (0, 1, tone(0.4, body * 1.5, body * 0.5, 0.09)), (0, 0.8, struck(0.5, body * 1.7, WOOD, 0.09)), (0, 0.35, hiss(0.1, 300, 3500) * np.exp(-clock(0.1) / 0.02)), (0.05, 0.25, struck(0.3, 640, IRON, 0.05))), 1.8)

@ours("kicked")
def _():  # Un coup de pied, le vol plané, et la chute au loin.
    crash = mix(0.45, *[(m.rng.uniform(0, 0.16), m.rng.uniform(0.3, 1), struck(0.25, m.rng.uniform(500, 2600), IRON, 0.035)) for _ in range(9)])
    return room(mix(1.35, (0, 1, slam(120)), (0.12, 0.55, whistle(0.62, 1900, 420, 1.3)), (0.8, 0.5, slam(90)), (0.8, 0.22, crash)), 0.25, 0.6)

def scotch(secs):
    """Du ruban adhésif qu'on tire d'un coup."""
    n = int(secs * RATE)
    teeth = 0.15 + 0.85 * (np.sin(TAU * np.cumsum(np.linspace(70, 190, n)) / RATE) > 0.2)
    return hiss(secs, 900, 7500) * teeth * swell(n, 0.8, 6)

@ours("micblocked")
def _():  # Du scotch sur la bouche : « mmh ! mmh ! »
    mmh = lambda f: vowel(0.15, f, f * 0.9, ((260, 1), (900, 0.05))) * swell(int(0.15 * RATE), 0.2, 3)
    return mix(0.75, (0, 0.40, scotch(0.22)), (0.23, 0.6, struck(0.1, 200, WOOD, 0.02)), (0.34, 1, mmh(150)), (0.53, 1, mmh(172)))

@ours("micfreed")
def _():  # On l'arrache : « ah ! »
    ah = vowel(0.3, 215, 175, ((760, 1), (1220, 0.6), (2600, 0.2)), 0.08) * swell(int(0.3 * RATE), 0.12, 4)
    return room(mix(0.55, (0, 0.55, scotch(0.13)), (0.17, 1, ah)), 0.12, 0.3)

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
def _():  # On frappe à la porte : « toc, toc, toc ! »
    door = lambda f: mix(0.2, (0, 1, struck(0.2, f, [(1, 1, 1), (1.62, 0.8, 0.8), (2.41, 0.7, 0.6), (3.9, 0.35, 0.35)], 0.032)), (0, 0.3, tone(0.1, 230, 130, 0.025)), (0, 0.45, hiss(0.012, 900, 4500)))
    return room(mix(0.72, (0, 0.9, door(520)), (0.17, 0.9, door(506)), (0.34, 1.1, door(540))), 0.16, 0.3, 4000)

@ours("ring")
def _():  # Une ritournelle à la kalimba, qui se répète.
    tune = ((0, 74), (0.15, 78), (0.3, 81), (0.6, 78), (0.75, 81), (0.9, 86), (1.2, 81))
    low = ((0, 62), (0.6, 66), (1.2, 57))
    return room(mix(1.75, *[(t, 0.9, bar(n, 0.7, 0.2)) for t, n in tune], *[(t, 0.55, bar(n, 0.7, 0.24)) for t, n in low]), 0.22, 0.6)

@ours("callend")
def _():  # On raccroche : la ligne sonne occupé.
    busy = lambda: (np.sin(TAU * 440 * clock(0.17)) + 0.5 * np.sin(TAU * 480 * clock(0.17))) * np.minimum(1, np.minimum(clock(0.17), clock(0.17)[::-1]) / 0.008)
    return mix(0.95, (0, 1, click(900, 1)), (0.04, 0.6, struck(0.12, 240, WOOD, 0.025)), (0.24, 0.45, busy()), (0.54, 0.42, busy()))

@ours("missed")
def _():  # Le téléphone vibre sur la table, puis le bip du répondeur.
    def vibrate(secs):
        t = clock(secs)
        return filtered(np.sign(np.sin(TAU * 148 * t)) * (0.7 + 0.3 * np.sin(TAU * 23 * t)), 120, 1500) * swell(len(t), 0.08, 0.3)
    return mix(1.35, (0, 0.55, vibrate(0.28)), (0.4, 0.55, vibrate(0.28)), (0.86, 0.40, np.sin(TAU * 1400 * clock(0.36)) * swell(int(0.36 * RATE), 0.03, 0.4)))

@ours("gamenew")
def _():  # Une pièce dans la borne d'arcade, puis « start ».
    coin = mix(0.4, (0, 1, square(0.07, 83, duty=0.5, fall=3)), (0.07, 1, square(0.3, 88, duty=0.5, fall=9)))
    return mix(1.25, (0, 1, coin), (0.42, 1, run(0.065, 60, 64, 67, 72, 76, 79, 84, last=0.32, duty=0.25)))

@ours("gameturn")
def _():  # La cloche du ring : à toi !
    gong = lambda h: struck(0.8, 880, [(1, 1, 1), (1.51, 0.7, 0.8), (2.32, 0.6, 0.6), (3.6, 0.4, 0.4), (5.2, 0.25, 0.2)], h)
    return room(mix(0.9, (0, 0.9, gong(0.09)), (0.14, 1, gong(0.24)), (0, 0.4, click(2300)), (0.14, 0.4, click(2300))), 0.2, 0.5)

def stroke(secs, up):
    grain = 0.35 + 0.65 * np.clip(np.abs(hiss(secs, 40, 160)), 0, 1.3)
    return hiss(secs, 1300 if up else 900, 5200 if up else 3300) * grain * swell(int(secs * RATE), 0.45, 4)

@ours("gamedraw")
def _():  # Un crayon qui gribouille.
    return room(mix(0.85, *[(0.105 * i, 0.4 + 0.05 * (i % 3), stroke(0.12 - 0.008 * (i % 2), i % 2 == 0)) for i in range(7)]), 0.08, 0.25)

@ours("gamefound")
def _():  # Le bouchon saute, et la harpe s'envole.
    harp = [(0.1 + 0.032 * i, 0.4 + 0.06 * i, string(0.6, NOTE(n), 0.35, 0.3)) for i, n in enumerate((72, 74, 76, 79, 81, 84, 86, 88, 91))]
    return room(mix(0.95, (0, 1.6, tone(0.09, 260, 1100, 0.03)), *harp), 0.25, 0.5)

@ours("gameover")
def _():  # La musique de fin de niveau, et le public.
    brass = run(0.11, 67, 67, 67, 72, 0, 70, 72, last=0.5, duty=0.25)
    return room(mix(1.5, (0, 0.8, brass), (0.55, 0.45, clapping(0.95, 60))), 0.12, 0.35)

@ours("error")
def _():  # Le buzzer des mauvaises réponses.
    t = clock(0.42)
    buzz = sum(np.sign(np.sin(TAU * f * t)) for f in (98, 104, 147))
    return mix(0.45, (0, 1, filtered(buzz, 80, 2600) * np.minimum(1, np.minimum(t, t[::-1]) / 0.012)))


# --- Bruitages : de vrais gestes, presque sans note ------------------------------------------
real = lambda key: sound("bruitages", key)
def lock(high=900):
    return mix(0.2, (0, 0.6, struck(0.1, high * 1.4, IRON, 0.01)), (0.05, 1, struck(0.15, high, IRON, 0.022)), (0.05, 0.6, struck(0.15, 210, WOOD, 0.03)))
def creak(secs, a, b):
    saw = np.sign(np.sin(TAU * np.cumsum(np.linspace(a, b, int(secs * RATE))) / RATE))
    return filtered(saw, 450, 2600) * swell(int(secs * RATE), 0.6, 2)
def dice(secs, count):
    """Des dés qui roulent, de moins en moins vite."""
    at, hits = 0.0, []
    for i in range(count):
        hits.append((at, 1 - 0.5 * i / count, struck(0.05, m.rng.uniform(900, 1700), WOOD, 0.008)))
        at += secs / count * (0.5 + i / count)
    return mix(secs + 0.1, *hits)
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
def _():  # La fermeture d'une veste, puis les clés.
    n = int(0.36 * RATE)
    teeth = np.clip(np.sin(TAU * np.cumsum(np.linspace(55, 150, n)) / RATE) * 3, 0, 1)
    keys = [(0.42 + m.rng.uniform(0, 0.3), m.rng.uniform(0.3, 1), struck(0.2, m.rng.uniform(2600, 5200), IRON, 0.03)) for _ in range(8)]
    return room(mix(0.95, (0, 0.40, hiss(0.36, 1400, 6000) * teeth * swell(n, 0.8, 5)), *[(t, g * 0.5, x) for t, g, x in keys]), 0.18, 0.4)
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
def _():  # « Psst », puis on se racle la gorge.
    rasp = filtered(np.sign(np.sin(TAU * 92 * clock(0.2))) * (0.5 + 0.5 * hiss(0.2, 200, 1500)), 250, 1300) * swell(int(0.2 * RATE), 0.2, 3)
    return mix(0.6, (0, 0.5, hiss(0.13, 3600, 9000) * swell(int(0.13 * RATE), 0.12, 2)), (0.2, 0.6, rasp), (0.38, 0.45, rasp))
@real("poke")
def _():  # Du bout de l'ongle, sur une vitre.
    pane = lambda f: mix(0.2, (0, 1, struck(0.2, f, [(1, 1, 1), (1.87, 0.6, 0.7), (3.1, 0.35, 0.4)], 0.028)), (0, 0.4, struck(0.04, 3300, IRON, 0.005)))
    return room(mix(0.6, *[(0.12 * i, 0.85 + 0.07 * i, pane(870 + 12 * i)) for i in range(4)]), 0.14, 0.3)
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
def _():  # L'aiguille qui dérape sur le disque.
    n = int(0.3 * RATE)
    f = 900 + 700 * np.sin(np.linspace(0, 9, n)) * np.linspace(1, 0.4, n)
    return mix(0.42, (0, 0.7, np.sign(np.sin(TAU * np.cumsum(f) / RATE)) * swell(n, 0.1, 2) * 0.5 + 0.25 * hiss(0.3, 1200, 6000) * swell(n, 0.1, 3)), (0.3, 0.7, struck(0.1, 180, WOOD, 0.02)))


# --- Doux et Cristal : les mêmes airs, chaque famille d'actions a son instrument ----------------
# (début, note, force). Une note grave retombe, une aiguë ouvre.
AIRS = {
    "connect": [(0, 60, 0.7), (0.11, 64, 0.8), (0.22, 67, 0.8), (0.35, 72, 1)],
    "disconnect": [(0, 72, 0.9), (0.13, 67, 0.8), (0.28, 60, 0.9), (0.28, 48, 0.6)],
    "join": [(0, 67, 0.9), (0.12, 72, 1)],
    "leave": [(0, 72, 0.9), (0.12, 65, 1)],
    "moved": [(0, 79, 0.7), (0.2, 74, 0.9)],
    "message": [(0, 76, 1)],
    "private": [(0, 74, 0.8), (0.16, 67, 0.7), (0.32, 74, 1)],
    "mention": [(0, 79, 0.8), (0.1, 79, 0.8), (0.21, 84, 1)],
    "mute": [(0, 57, 1)],
    "unmute": [(0, 69, 0.8), (0.06, 81, 1)],
    "deafen": [(0, 65, 1), (0.08, 60, 0.8), (0.16, 53, 0.8)],
    "undeafen": [(0, 53, 0.8), (0.08, 60, 0.8), (0.16, 65, 1)],
    "share": [(0, 60, 0.8), (0.03, 67, 0.8), (0.06, 76, 1), (0.09, 79, 0.6)],
    "shareend": [(0, 76, 0.7), (0, 67, 0.7), (0.2, 64, 0.8), (0.2, 55, 0.8)],
    "live": [(0, 72, 0.8), (0.1, 72, 0.6), (0.2, 72, 0.8), (0.33, 77, 1), (0.33, 81, 0.6)],
    "request": [(0, 74, 0.9), (0.22, 81, 1)],
    "accepted": [(0, 81, 0.8), (0.1, 81, 0.8), (0.24, 86, 1), (0.24, 78, 0.7), (0.24, 62, 0.6)],
    "gift": [(0.055 * i, n, 0.6 + 0.06 * i) for i, n in enumerate((79, 83, 86, 91, 95, 98))],
    "lost": [(0, 64, 1), (0.2, 63, 0.8), (0.42, 57, 0.9)],
    "back": [(0, 57, 0.8), (0.3, 81, 1), (0.42, 81, 0.8)],
    "kicked": [(0, 67, 0.8), (0.07, 61, 0.8), (0.14, 55, 0.9), (0.23, 43, 1), (0.23, 49, 0.8)],
    "micblocked": [(0, 57, 0.9), (0.13, 52, 0.8), (0.13, 53, 0.8)],
    "micfreed": [(0, 52, 0.8), (0.12, 76, 0.7), (0.18, 81, 1)],
    "whisper": [(0, 86, 0.7), (0.05, 93, 0.6)],
    "whisperfailed": [(0, 86, 0.6), (0.1, 63, 0.9), (0.22, 58, 1)],
    "poke": [(0.09 * i, 57 + 12 * (i % 2), 1) for i in range(6)],
    "ring": [(t, n, 0.9) for t, n in ((0, 72), (0.18, 79), (0.36, 76), (0.54, 84), (0.9, 72), (1.08, 79), (1.26, 76), (1.44, 81))] + [(0, 60, 0.6), (0.9, 57, 0.6)],
    "callend": [(0, 69, 0.9), (0.2, 69, 0.8), (0.4, 64, 0.9)],
    "missed": [(0, 79, 0.8), (0.18, 76, 0.8), (0.36, 72, 0.8), (0.6, 68, 1)],
    "gamenew": [(0, 74, 0.8), (0.08, 71, 0.8), (0.16, 74, 0.8), (0.24, 78, 1)],
    "gameturn": [(0, 83, 1), (0.12, 78, 1)],
    "gamedraw": [(0, 64, 0.8), (0.12, 71, 0.8), (0.24, 64, 0.8), (0.36, 74, 1)],
    "gamefound": [(0.045 * i, 67 + 4 * i, 0.6 + 0.08 * i) for i in range(6)],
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

FAMILIES = {
    "people": "join leave request accepted gift",
    "words": "message private mention whisper whisperfailed poke",
    "calls": "ring callend missed",
    "stage": "share shareend live",
    "games": "gamenew gameturn gamedraw gamefound gameover",
    "mine": "mute unmute deafen undeafen micblocked micfreed",
    "line": "connect disconnect moved lost back kicked error",
}
def hush(note, hold):
    """Un chœur bouche fermée, qui enfle."""
    long = hold * 3.4
    return filtered(pad(long, (NOTE(note),), 0.5, 700), 100, 1100) * swell(int(long * RATE), 0.22, 4) * 0.7
def nylon(note, hold):
    return filtered(string(hold * 4, NOTE(note), 0.45, hold * 2), 100, 2600)
def mallet(note, hold):
    return struck(hold * 3, NOTE(note), MARIMBA, hold * 0.6)
def palm(note, hold):
    """Du bout des doigts, sur du bois."""
    return mix(0.2, (0, 1, struck(0.2, NOTE(note), WOOD, 0.03)), (0, 0.5, tone(0.15, NOTE(note) * 0.7, NOTE(note) * 0.5, 0.03)))
def thumb(note, hold):
    """Un piano à pouces."""
    return struck(hold * 3, NOTE(note), KALIMBA, hold * 0.7) + 0.12 * struck(hold * 3, 900, WOOD, 0.008)
def flute(note, hold):
    long, f = hold * 2.2, NOTE(note)
    t = clock(long)
    return (np.sin(TAU * f * t + 0.5 * np.sin(TAU * 5.5 * t)) + 0.15 * np.sin(TAU * 2 * f * t) + 0.12 * hiss(long, f, f * 3)) * swell(len(t), 0.18, 3)
def bowed(note, hold):
    """Le doigt mouillé sur le bord d'un verre."""
    long, f = hold * 3, NOTE(note + 12)
    t = clock(long)
    return (np.sin(TAU * f * t) + 0.5 * np.sin(TAU * f * 1.005 * t) + 0.1 * np.sin(TAU * 3 * f * t)) * swell(len(t), 0.35, 4)
def carillon(note, hold):
    return struck(hold * 4, NOTE(note), BELL, hold * 1.4)
def musicbox(note, hold):
    return struck(hold * 2.5, NOTE(note + 12), [(1, 1, 1), (6.27, 0.3, 0.2), (2, 0.15, 0.6)], hold * 0.6) + 0.1 * struck(hold * 2.5, 3100, WOOD, 0.004)
def dewdrop(note, hold):
    f = NOTE(note)
    return mix(0.14, (0, 1, tone(0.14, f, f * 2.1, 0.035)))
def triangle(note, hold):
    return struck(hold * 4, NOTE(note + 12), IRON, hold)
def shard(note, hold):
    return struck(0.2, NOTE(note + 19), GLASS, 0.03) + 0.4 * hiss(0.2, 5000, 11000) * np.exp(-clock(0.2) / 0.012)
VOICES = {
    "doux": {"people": nylon, "words": felt, "calls": mallet, "stage": flute, "games": thumb, "mine": palm, "line": hush},
    "cristal": {"people": carillon, "words": dewdrop, "calls": musicbox, "stage": bowed, "games": triangle, "mine": shard, "line": glass},
}
def play(where, key, hold):
    family = next(f for f, keys in FAMILIES.items() if key in keys.split())
    voice, hold = VOICES[where][family], 0.05 if key in BRISK else hold
    parts = [(t, f, voice(n, hold)) for t, n, f in AIRS[key]]
    return mix(max(t + len(x) / RATE for t, _, x in parts), *parts)

for key in KEYS:
    @sound("doux", key)
    def _(key=key):
        x = play("doux", key, 0.17)
        return x if key in BRISK else room(x, 0.2, 0.6, 1500, early=False)
    @sound("cristal", key)
    def _(key=key):
        x = play("cristal", key, 0.15)
        return x if key in BRISK else room(x, 0.22, 0.6, 5000, early=False)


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


# --- Les pokes : à chaque animation son bruit, dans tous les ensembles ----------------------------
# Les clés sont les numéros de `pokes.rs`, et chaque bruit suit le mouvement de `startle.rs`. La
# première animation, le sursaut, garde le son de poke qu'on a choisi.
move = lambda style: sound("animations", str(style))

@move(1)
def _():  # Tremblote : on claque des dents.
    return room(mix(0.9, *[(0.043 * i, (0.6 + 0.4 * (i % 2)) * (1 - i / 22), struck(0.06, 1150 + 260 * (i % 2) + m.rng.uniform(-40, 40), WOOD, 0.011)) for i in range(20)]), 0.08, 0.2)

@move(2)
def _():  # Pirouette : deux tours qui sifflent, et une étincelle.
    turn = lambda a, b: hiss(0.36, a, b) * swell(int(0.36 * RATE), 0.5, 5)
    return room(mix(1.25, (0, 0.35, turn(500, 2200)), (0.36, 0.4, turn(700, 3200)), (0.04, 0.5, whistle(0.72, 620, 1750, 1.4)), (0.82, 0.5, struck(0.4, 2637, GLASS, 0.12)), (0.88, 0.4, struck(0.35, 3520, GLASS, 0.1))), 0.2, 0.4)

def boing(secs, note, wide, speed):
    """Un ressort : la note tremble de moins en moins."""
    t = clock(secs)
    f = note * (1 + wide * np.exp(-t / (secs * 0.4)) * np.sin(TAU * speed * t)) * (1 + 0.35 * t / secs)
    turn = TAU * np.cumsum(f) / RATE
    return sum(np.sin(turn * k) / k ** 0.8 for k in (1, 2, 3, 5)) * np.exp(-t / (secs * 0.35)) * np.minimum(1, t / 0.004)

@move(3)
def _():  # Salto : le ressort, le vol, la réception.
    return room(mix(1.05, (0, 0.8, boing(0.45, 210, 0.3, 17)), (0.18, 0.4, whistle(0.5, 700, 1500, 0.6)), (0.74, 1.4, tone(0.16, 210, 75, 0.05)), (0.74, 0.5, hiss(0.07, 400, 2600) * np.exp(-clock(0.07) / 0.02))), 0.12, 0.3)

@move(4)
def _():  # Crêpe : « splatch », et elle se décolle en rebondissant.
    splat = mix(0.25, (0, 1, hiss(0.2, 250, 3200) * np.exp(-clock(0.2) / 0.035)), (0, 1.2, tone(0.15, 260, 70, 0.04)), (0.02, 0.6, bubbles(0.2, 9, 300, 900)))
    return room(mix(1.25, (0.02, 1.2, splat), (0.5, 0.7, boing(0.7, 150, 0.45, 9))), 0.1, 0.25)

@move(5)
def _():  # Ballon : trois souffles, puis il se dégonfle.
    blow = lambda i: hiss(0.2, 700 + 250 * i, 3000 + 700 * i) * swell(int(0.2 * RATE), 0.55, 3)
    creaks = [(0.27 * i + 0.1, 0.12, whistle(0.1, 520 + 160 * i, 760 + 200 * i)) for i in range(3)]
    n = int(0.62 * RATE)
    f = np.linspace(520, 150, n) * (1 + 0.12 * np.sin(TAU * 9 * clock(0.62)[:n]))
    flap = np.maximum(0, np.sin(TAU * np.cumsum(f) / RATE)) ** 3 - 0.3
    air = filtered(flap * (1 + 0.5 * hiss(0.62, 300, 5000)), 250, 4200) * np.minimum(1, clock(0.62) / 0.02) * np.linspace(1, 0.25, n)
    return room(mix(1.75, *[(0.27 * i, 0.4 + 0.08 * i, blow(i)) for i in range(3)], *creaks, (1.05, 1, air)), 0.08, 0.2)

@move(6)
def _():  # Fusée : la mise à feu, la montée, et la retombée.
    n = int(0.95 * RATE)
    burn = hiss(0.95, 120, 2400) * np.minimum(1, clock(0.95) / 0.22) * np.minimum(1, clock(0.95)[::-1] / 0.45)
    return room(mix(1.75, (0, 0.9, burn), (0.22, 0.35, whistle(0.7, 420, 2300, 0.8)), (1.02, 0.25, whistle(0.45, 1700, 480, 1.2)), (1.49, 1.6, tone(0.2, 180, 60, 0.06)), (1.49, 0.5, hiss(0.1, 300, 2000) * np.exp(-clock(0.1) / 0.03))), 0.16, 0.4)

@move(7)
def _():  # Coup de foudre : le claquement, et le tonnerre qui roule.
    t = clock(1.25)
    rumble = hiss(1.25, 60, 420) * np.exp(-t / 0.4) * (0.65 + 0.35 * np.sin(TAU * 5.3 * t + 2 * np.sin(TAU * 1.9 * t)))
    zap = mix(0.15, *[(m.rng.uniform(0, 0.12), m.rng.uniform(0.3, 1), struck(0.02, m.rng.uniform(2000, 5000), IRON, 0.004)) for _ in range(12)])
    crack = hiss(0.3, 700, 9000) * np.exp(-clock(0.3) / 0.045)
    return room(mix(1.45, (0, 0.35, zap), (0.156, 1.1, crack), (0.2, 0.5, crack), (0.16, 1.6, rumble)), 0.22, 0.6)

@move(8)
def _():  # Feu d'artifice : trois gerbes, qui montent et crépitent.
    def burst(high):
        sparks = [(m.rng.uniform(0.08, 0.55), m.rng.uniform(0.1, 0.45), struck(0.03, m.rng.uniform(2500, 5500), WOOD, 0.004)) for _ in range(26)]
        return mix(0.65, (0, 1.3, tone(0.25, 170 * high, 55, 0.07)), (0, 0.6, hiss(0.25, 400, 5000) * np.exp(-clock(0.25) / 0.05)), *sparks)
    return room(mix(1.75, (0, 0.3, whistle(0.18, 900, 2300)), (0.19, 0.9, burst(1)), (0.37, 0.2, whistle(0.15, 1000, 2500)), (0.53, 0.8, burst(1.15)), (0.7, 0.2, whistle(0.16, 1100, 2800)), (0.87, 1, burst(0.9))), 0.2, 0.5)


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
    x *= min(LOUD * FORCE.get("poke" if where == "animations" else key, 1) / loudness(x), PEAK / np.max(np.abs(x)))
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
        keys = KEYS if where != "animations" else list(sounds)
        assert set(sounds) == set(keys), (where, set(keys) ^ set(sounds))
        tape, places, at = [np.zeros(int(GAP * RATE))], {}, GAP
        for key in keys:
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

#!/usr/bin/env python3
"""Fabrique les sons de « Qui a soufflé ? » : assets/jeux/refuge.mp3 et refuge-sons.json.

  pip install numpy   (et ffmpeg)
  tools/gen-sons.py [dossier]      avec un dossier, y écrit aussi chaque son en .wav

Tout est calculé ici, sans aucun enregistrement : rien à créditer. L'application
(`styles.rs`) et le client web (`styles.js`) lisent le même fichier. Le JSON donne à
chaque son sa place et sa durée, en secondes, et pour un son bref quand le suivant peut
commencer. Une boucle (`BEDS`) est périodique : le fichier en
contient un peu plus d'un tour, et n'importe quelle tranche d'un tour s'enchaîne avec
elle-même, sans se soucier du retard que l'encodeur ajoute.
"""
import json, subprocess, sys, wave
from pathlib import Path
import numpy as np

RATE = 32000
GAP = 0.12      # silence entre deux sons
SPARE = 0.3     # ce qu'une boucle a en plus d'un tour
rng = np.random.default_rng(1899)
TAU = 2 * np.pi


# --- Les matières ----------------------------------------------------------------------
def clock(secs):
    return np.arange(int(secs * RATE)) / RATE

def shaped(n, curve):
    """Du bruit dont `curve(hertz)` donne la force : périodique, donc sans couture."""
    spec = np.fft.rfft(rng.standard_normal(n)) * curve(np.fft.rfftfreq(n, 1 / RATE))
    out = np.fft.irfft(spec, n)
    return out / (np.sqrt(np.mean(out ** 2)) + 1e-9)

def band(low, high, slope=2):
    """Laisse passer entre deux fréquences."""
    return lambda f: 1 / np.sqrt(1 + (f / high) ** (2 * slope)) / np.sqrt(1 + (low / np.maximum(f, 1e-3)) ** (2 * slope))

def hiss(secs, low, high, slope=2):
    return shaped(int(secs * RATE), band(low, high, slope))

def struck(secs, freq, modes, fall):
    """Un corps qu'on frappe : chaque mode (rapport, force, tenue) s'éteint à son rythme."""
    t = clock(secs)
    out = np.zeros_like(t)
    for ratio, force, hold in modes:
        if freq * ratio < RATE * 0.45:
            out += force * np.sin(TAU * freq * ratio * t + rng.uniform(0, TAU) * 0.15) * np.exp(-t / (fall * hold))
    return out * np.minimum(1, t / 0.001)

WOOD = [(1, 1, 1), (2.57, 0.45, 0.45), (4.95, 0.22, 0.25), (7.8, 0.1, 0.15)]
MARIMBA = [(1, 1, 1), (3.93, 0.28, 0.3), (9.5, 0.08, 0.12)]
BELL = [(0.5, 0.35, 1.5), (1, 0.8, 1), (1.003, 0.4, 1), (1.19, 0.5, 0.8), (1.5, 0.3, 0.7), (2, 0.55, 0.6), (2.52, 0.22, 0.4), (3.01, 0.2, 0.32), (4.1, 0.12, 0.2), (5.4, 0.07, 0.13)]
GLASS = [(1, 1, 1), (2.76, 0.3, 0.5), (5.4, 0.14, 0.25)]
IRON = [(1, 1, 1), (1.47, 0.7, 0.8), (2.09, 0.6, 0.7), (2.56, 0.4, 0.5), (3.7, 0.3, 0.3), (5.1, 0.2, 0.2)]

def string(secs, freq, bright=0.5, fall=0.9):
    """Une corde pincée, dans une caisse en bois."""
    return struck(secs, freq, [(k * np.sqrt(1 + 0.0004 * k * k), bright ** (k - 1) / k ** 0.4, 1 / k ** 0.7) for k in range(1, 12)], fall)

def sweep(secs, start, end, low, high, curve=1.0):
    """Un souffle dont la hauteur glisse : bruit lu à travers un filtre qui bouge."""
    n = int(secs * RATE)
    t = np.linspace(0, 1, n) ** curve
    f = 2 * np.sin(np.pi * (start * (end / start) ** t) / RATE)
    x = rng.standard_normal(n)
    lo = b = 0.0
    out = np.empty(n)
    for i in range(n):
        lo += f[i] * b
        b += f[i] * (x[i] - lo - 0.55 * b)
        out[i] = b
    return out / (np.sqrt(np.mean(out ** 2)) + 1e-9) * swell(n, low, high)

def swell(n, rise, fall):
    """Monte pendant la part `rise`, puis retombe d'autant plus vite que `fall` est grand."""
    t = np.linspace(0, 1, n)
    return np.minimum(1, t / max(rise, 1e-4)) ** 1.4 * np.exp(-np.maximum(0, t - rise) * fall) * np.minimum(1, (1 - t) / 0.08)

def tone(secs, start, end, fall, rise=0.004):
    t = clock(secs)
    f = start * (end / start) ** (t / secs)
    return np.sin(TAU * np.cumsum(f) / RATE) * np.exp(-t / fall) * np.minimum(1, t / rise)

def pad(secs, freqs, wobble=0.18, soft=900):
    """Une nappe : plusieurs voix qui flottent l'une contre l'autre."""
    t = clock(secs)
    out = np.zeros_like(t)
    for f in freqs:
        for off in (-wobble, 0, wobble):
            for k in range(1, 7):
                out += np.sin(TAU * (f + off) * k * t + rng.uniform(0, TAU)) / k ** 1.3 / (1 + (f * k / soft) ** 2)
    return out / np.sqrt(np.mean(out ** 2))

def mix(secs, *parts):
    """Pose des sons (début, force, son) sur une même bande."""
    out = np.zeros(int(secs * RATE))
    for at, force, sound in parts:
        i = int(at * RATE)
        part = sound[: max(0, len(out) - i)]
        out[i : i + len(part)] += force * part
    return out

def room(x, wet=0.25, secs=0.9, dark=2600, early=True):
    """Le refuge autour : du bois, de la pierre, et ce qu'ils renvoient."""
    t = clock(secs)
    tail = shaped(len(t), band(150, dark, 1)) * np.exp(-t / (secs / 5)) * np.minimum(1, t / 0.012)
    if early:
        for ms, g in ((11, 2.2), (17, 1.7), (23, 1.5), (31, 1.0)):
            tail[int(ms / 1000 * RATE)] += g * 3
    tail /= np.sqrt(np.sum(tail ** 2))
    n = len(x) + len(t)
    size = 1 << int(np.ceil(np.log2(n)))
    back = np.fft.irfft(np.fft.rfft(x, size) * np.fft.rfft(tail, size), size)[:n]
    out = np.concatenate([x, np.zeros(len(t))]) + wet * back
    return out

def filtered(x, low, high, slope=2):
    """Filtre un son fini."""
    n = len(x) * 2
    return np.fft.irfft(np.fft.rfft(x, n) * band(low, high, slope)(np.fft.rfftfreq(n, 1 / RATE)), n)[: len(x)]

def warm(x, push=1.6):
    """Arrondit les crêtes, comme une bande magnétique."""
    x = x / (np.max(np.abs(x)) + 1e-9)
    return np.tanh(x * push) / np.tanh(push)

NOTE = lambda n: 440 * 2 ** ((n - 69) / 12)  # numéro MIDI


# --- Les sons brefs -----------------------------------------------------------------------
SHOTS = {}

def shot(name, force, then=0.42):
    """Déclare un son bref. `force` : sa crête, à côté des autres. `then` : quand un
    autre peut commencer par-dessus, au plus tard."""
    def keep(make):
        SHOTS[name] = (force, then, make)
        return make
    return keep

def step(body, high, grit, long):
    """Un pas de flamme : léger, rond, avec un peu de matière."""
    secs = 0.16
    k = rng.uniform(0.9, 1.12)
    x = mix(secs, (0, 1, struck(secs, body * k, WOOD, long)), (0, 0.5, tone(secs, body * 1.5 * k, body * 0.7 * k, 0.018)))
    n = hiss(secs, high * 0.4, high) * np.exp(-clock(secs) / 0.018) * np.minimum(1, clock(secs) / 0.003)
    return room(filtered(x + grit * n, 60, 5200), 0.12, 0.25)

for n in range(1, 5):
    shot(f"pas_bois{n}", 0.30)(lambda: step(150, 1900, 0.13, 0.035))
    shot(f"pas_pierre{n}", 0.28)(lambda: step(230, 4200, 0.30, 0.013))
    shot(f"pas_terre{n}", 0.28)(lambda: step(95, 1100, 0.55, 0.02))

@shot("ouvre", 0.36)
def _():
    return room(mix(0.3, (0, 0.7, sweep(0.12, 900, 2600, 0.4, 3) * 0.22), (0.05, 1, struck(0.2, 420, WOOD, 0.03)), (0.10, 0.7, struck(0.2, 630, WOOD, 0.03))), 0.15, 0.3)

@shot("ferme", 0.32)
def _():
    return room(mix(0.3, (0, 0.9, struck(0.2, 520, WOOD, 0.03)), (0.06, 1, struck(0.22, 330, WOOD, 0.035))), 0.15, 0.3)

@shot("plan", 0.34)
def _():
    paper = hiss(0.32, 1800, 6500) * (0.35 + 0.65 * np.abs(hiss(0.32, 8, 40))) * swell(int(0.32 * RATE), 0.35, 4)
    return room(mix(0.36, (0, 0.5, paper), (0.24, 0.5, struck(0.1, 260, WOOD, 0.02))), 0.1, 0.25)

@shot("choix", 0.34)
def _():
    return room(mix(0.25, (0, 1, struck(0.22, NOTE(76), MARIMBA, 0.06))), 0.15, 0.3)

@shot("rate", 0.42)
def _():
    return room(mix(0.42, (0, 1, struck(0.3, 175, WOOD, 0.06)), (0.09, 1, struck(0.3, 147, WOOD, 0.08)), (0, 0.15, hiss(0.06, 500, 2500))), 0.15, 0.3)

# Une gamme sans fausse note : les corvées montent en jouant.
for n, note in enumerate((67, 69, 72, 74, 76, 79), 1):
    shot(f"note{n}", 0.46)(lambda note=note: room(mix(0.6, (0, 1, struck(0.6, NOTE(note), MARIMBA, 0.16)), (0, 0.12, struck(0.06, 1900, WOOD, 0.008))), 0.22, 0.5))

for n, note in enumerate((72, 76, 79, 84), 1):
    shot(f"grelot{n}", 0.44)(lambda note=note: room(mix(1.0, (0, 1, struck(1.0, NOTE(note), GLASS, 0.32)), (0.004, 0.25, struck(1.0, NOTE(note) * 2.003, GLASS, 0.18))), 0.25, 0.6))

for n in range(1, 4):
    @shot(f"frotte{n}", 0.26)
    def _(n=n):
        secs = 0.2
        grain = 0.45 + 0.55 * np.clip(hiss(secs, 30, 120), -1, 1)
        return hiss(secs, 700 + 150 * n, 3600 + 500 * n) * grain * swell(int(secs * RATE), 0.35, 3.5)

@shot("cran", 0.2)
def _():
    return struck(0.07, 1250, WOOD, 0.007)

@shot("cale", 0.42)
def _():
    return room(mix(0.4, (0, 0.6, struck(0.1, 620, WOOD, 0.015)), (0.03, 1, struck(0.35, NOTE(79), MARIMBA, 0.09))), 0.18, 0.35)

@shot("plein", 0.42)
def _():
    drop = lambda a, b: tone(0.12, a, b, 0.05)
    return room(mix(0.45, (0, 0.8, drop(420, 900)), (0.07, 1, drop(620, 1350)), (0.12, 0.6, struck(0.3, NOTE(76), MARIMBA, 0.1))), 0.2, 0.4)

@shot("corvee", 0.6)
def _():
    run = [(0.075 * i, 0.8 + 0.1 * i, struck(0.7, NOTE(n), MARIMBA, 0.2)) for i, n in enumerate((67, 71, 74, 79))]
    return room(mix(1.3, *run, (0.225, 0.35, struck(1.0, NOTE(91), GLASS, 0.3)), (0.18, 0.10, sweep(0.5, 500, 2400, 0.3, 5))), 0.3, 0.8)

@shot("rejoint", 0.42)
def _():
    return room(mix(0.7, (0, 0.8, struck(0.2, 190, WOOD, 0.04)), (0.09, 0.9, string(0.6, NOTE(62))), (0.18, 0.8, string(0.5, NOTE(69)))), 0.25, 0.7)

@shot("quitte", 0.36)
def _():
    return room(mix(0.7, (0, 0.8, string(0.6, NOTE(69))), (0.1, 0.8, string(0.6, NOTE(62))), (0.26, 0.7, struck(0.2, 170, WOOD, 0.04))), 0.25, 0.7)

@shot("debut", 0.8)
def _():
    # Trois accords qui descendent dans la nuit, sur le vent.
    parts = [(0, 0.16, sweep(2.6, 260, 900, 0.5, 2.5))]
    for i, chord in enumerate(((62, 69, 74), (60, 67, 72), (58, 65, 74))):
        parts += [(0.15 + 0.62 * i + 0.03 * k, 0.8, string(1.6, NOTE(n), 0.55, 0.8)) for k, n in enumerate(chord)]
        parts.append((0.15 + 0.62 * i, 0.9, string(1.6, NOTE(chord[0] - 12), 0.4, 1.0)))
    return room(mix(3.0, *parts), 0.35, 1.4)

@shot("flamme", 0.75)
def _():
    parts = [(0, 0.16, sweep(0.9, 300, 1700, 0.45, 5))]
    parts += [(0.22 + 0.11 * i, 0.8, string(1.4, NOTE(n), 0.55, 0.7)) for i, n in enumerate((62, 66, 69, 74, 78))]
    parts += [(0.72, 0.3, struck(1.4, NOTE(86), GLASS, 0.5)), (0.72, 0.7, string(1.5, NOTE(50), 0.45, 1.0))]
    return room(mix(2.2, *parts), 0.35, 1.3)

@shot("souffleur", 0.9)
def _():
    low = pad(2.8, (NOTE(38), NOTE(39), NOTE(45)), 0.35, 420) * swell(int(2.8 * RATE), 0.35, 2.2)
    beat = lambda f: tone(0.5, 95, 38, 0.13)
    return room(mix(2.9, (0, 0.34, warm(low)), (0, 0.10, sweep(1.6, 2600, 240, 0.12, 2.5)), (0.45, 1, beat(0)), (0.68, 0.7, beat(0)), (1.45, 1, beat(0)), (1.68, 0.7, beat(0)), (0.45, 0.45, string(2.2, NOTE(62), 0.6, 0.8)), (1.45, 0.45, string(1.4, NOTE(63), 0.6, 0.9))), 0.4, 1.6, 1800)

@shot("souffle", 0.78)
def _():
    gust = sweep(0.62, 3400, 260, 0.08, 4.5)
    return room(mix(0.8, (0, 0.5, gust), (0.05, 0.9, tone(0.4, 210, 45, 0.12)), (0.10, 0.12, hiss(0.4, 3000, 9000) * np.exp(-clock(0.4) / 0.07))), 0.25, 0.7)

@shot("eteinte", 0.9)
def _():
    fall = [(0.55 + 0.27 * i, 0.75, string(1.5, NOTE(n), 0.5, 0.8)) for i, n in enumerate((69, 68, 65, 62))]
    fizz = hiss(1.6, 2500, 9000) * np.exp(-clock(1.6) / 0.35) * (0.6 + 0.4 * np.clip(hiss(1.6, 10, 60), -1, 1))
    return room(mix(2.8, (0, 0.5, sweep(0.7, 3600, 200, 0.06, 4)), (0.02, 1, tone(0.6, 180, 36, 0.2)), (0.15, 0.07, fizz), *fall, (1.36, 0.7, string(1.5, NOTE(38), 0.4, 1.0))), 0.4, 1.5, 2000)

@shot("cendres", 1.0)
def _():
    # Le choc : tout s'arrête.
    hit = warm(mix(1.4, (0, 1, tone(0.9, 130, 40, 0.28)), (0, 0.7, struck(1.0, 98, IRON, 0.35)), (0, 0.4, hiss(0.25, 200, 3000) * np.exp(-clock(0.25) / 0.05))), 2.2)
    stab = lambda n, l: warm(pad(l, (NOTE(n), NOTE(n + 1), NOTE(n + 6)), 0.6, 1500) * swell(int(l * RATE), 0.02, 4), 1.8)
    return room(mix(2.3, (0, 0.95, hit), (0, 0.42, stab(57, 1.0)), (0.34, 0.75, hit), (0.34, 0.46, stab(60, 1.6)), (0.3, 0.3, struck(1.8, NOTE(69), BELL, 0.5))), 0.35, 1.4)

@shot("cloche", 0.95)
def _():
    toll = lambda: mix(2.4, (0, 1, struck(2.4, NOTE(74), BELL, 0.8)), (0, 0.25, struck(0.08, 2400, IRON, 0.01)))
    return room(mix(3.1, (0, 1, toll()), (0.36, 0.7, toll()), (0.72, 0.95, toll())), 0.35, 1.5)

@shot("vote", 0.5)
def _():
    return room(mix(0.4, (0, 0.18, hiss(0.1, 1500, 5000) * np.exp(-clock(0.1) / 0.03)), (0.05, 1, struck(0.3, 300, WOOD, 0.05)), (0.05, 0.4, struck(0.3, 602, WOOD, 0.03))), 0.25, 0.5)

def roll(secs):
    """Un roulement qui monte, avant de savoir."""
    hits, at = [], 0.0
    while at < secs:
        k = at / secs
        hits.append((at, 0.25 + 0.75 * k, struck(0.2, 120 + rng.uniform(-6, 6), WOOD, 0.05)))
        at += 0.105 - 0.045 * k
    return mix(secs + 0.2, *hits)

@shot("verdict", 0.8, 0.62)
def _():
    return room(mix(1.6, (0, 0.8, roll(0.55)), (0.6, 1, tone(0.6, 110, 48, 0.2)), (0.6, 0.5, struck(0.6, 180, WOOD, 0.08))), 0.3, 1.0)

@shot("demasque", 0.85)
def _():
    parts = [(0.1 * i, 0.8, string(1.3, NOTE(n), 0.6, 0.7)) for i, n in enumerate((62, 66, 69, 74))]
    return room(mix(1.9, *parts, (0.4, 0.4, struck(1.4, NOTE(86), GLASS, 0.4)), (0.4, 0.5, string(1.4, NOTE(50), 0.5, 0.9)), (0, 0.10, sweep(0.8, 400, 2600, 0.5, 4))), 0.35, 1.2)

@shot("innocent", 0.8)
def _():
    parts = [(0.26 * i, 0.8, string(1.4, NOTE(n), 0.5, 0.8)) for i, n in enumerate((69, 65, 61))]
    return room(mix(2.2, *parts, (0.52, 0.8, string(1.6, NOTE(37), 0.45, 1.0)), (0.52, 0.10, sweep(1.2, 1500, 200, 0.2, 3))), 0.4, 1.4)

@shot("desole", 0.3)
def _():
    # Un bouton qui ne peut rien faire ici.
    return struck(0.1, 200, WOOD, 0.02)

@shot("personne", 0.6)
def _():
    return room(mix(1.4, (0, 0.8, string(1.2, NOTE(65), 0.5, 0.7)), (0.22, 0.8, string(1.1, NOTE(62), 0.5, 0.8))), 0.35, 1.0)

@shot("tempete", 0.95)
def _():
    crash = hiss(2.2, 40, 700, 1) * np.exp(-clock(2.2) / 0.5) * (0.6 + 0.4 * np.clip(hiss(2.2, 3, 14), -1, 1))
    slam = mix(0.5, (0, 1, struck(0.5, 105, WOOD, 0.1)), (0, 0.5, struck(0.4, 340, IRON, 0.06)))
    return room(mix(2.4, (0, 0.5, warm(crash, 2)), (0, 0.9, slam), (0.21, 0.7, slam), (0.1, 0.28, sweep(2.0, 300, 1500, 0.4, 2.2))), 0.3, 1.2)

@shot("bourrasque", 0.85)
def _():
    puffs = [(0.32 + 0.16 * i, 0.22, sweep(0.22, 3000, 500, 0.1, 5)) for i in range(4)]
    return room(mix(1.9, (0, 0.5, sweep(1.6, 420, 1500, 0.35, 3)), *puffs, (0.95, 0.8, tone(0.5, 150, 42, 0.18))), 0.35, 1.2)

@shot("rallume", 0.7)
def _():
    lit = [(0.12 + 0.13 * i, 0.75, string(1.2, NOTE(n), 0.55, 0.7)) for i, n in enumerate((62, 69, 74))]
    whoosh = [(0.13 * i, 0.2, sweep(0.3, 500, 2200, 0.15, 5)) for i in range(3)]
    return room(mix(1.6, *whoosh, *lit, (0.38, 0.25, struck(1.0, NOTE(86), GLASS, 0.35))), 0.3, 1.0)

@shot("volet", 0.6)
def _():
    creak = np.sign(np.sin(TAU * np.cumsum(np.linspace(38, 95, int(0.24 * RATE))) / RATE)) * swell(int(0.24 * RATE), 0.6, 2)
    return room(mix(0.7, (0, 0.10, filtered(creak, 400, 2200)), (0.22, 1, struck(0.4, 150, WOOD, 0.07)), (0.22, 0.4, struck(0.4, 620, IRON, 0.05))), 0.25, 0.6)

@shot("lache", 0.45)
def _():
    return room(mix(0.4, (0, 0.8, struck(0.3, 210, WOOD, 0.05)), (0.06, 0.4, struck(0.3, 540, IRON, 0.04))), 0.25, 0.5)

@shot("conduit", 0.6)
def _():
    soot = hiss(0.7, 600, 2600) * (0.4 + 0.6 * np.clip(hiss(0.7, 14, 60), 0, 1)) * swell(int(0.7 * RATE), 0.2, 4)
    return room(mix(0.8, (0, 0.8, struck(0.4, 92, IRON, 0.09)), (0.04, 0.28, soot), (0.05, 0.35, sweep(0.55, 300, 900, 0.4, 3))), 0.45, 1.0, 1400)

@shot("pret", 0.5)
def _():
    return room(mix(0.9, (0, 0.12, sweep(0.5, 700, 2600, 0.7, 6)), (0.3, 0.9, tone(0.4, 90, 45, 0.12)), (0.3, 0.4, string(0.6, NOTE(63), 0.6, 0.4))), 0.3, 0.8)

@shot("tic", 0.36)
def _():
    return room(struck(0.09, 860, WOOD, 0.012), 0.15, 0.25)

@shot("victoire", 0.95)
def _():
    tune = ((0, 62), (0.16, 66), (0.32, 69), (0.48, 74), (0.80, 71), (0.96, 74), (1.12, 78), (1.28, 81))
    parts = [(at, 0.75, string(1.8, NOTE(n), 0.6, 0.8)) for at, n in tune]
    parts += [(at, 0.5, struck(0.7, NOTE(n + 12), MARIMBA, 0.2)) for at, n in tune]
    parts += [(0, 0.8, string(1.6, NOTE(50), 0.5, 1.0)), (0.80, 0.8, string(1.6, NOTE(55), 0.5, 1.0)), (1.28, 1, string(2.2, NOTE(50), 0.5, 1.2))]
    parts += [(1.28 + 0.03 * k, 0.6, string(2.2, NOTE(n), 0.6, 1.1)) for k, n in enumerate((62, 66, 69, 74))]
    parts += [(1.28, 0.35, struck(2.2, NOTE(74), BELL, 0.7)), (1.0, 0.10, sweep(1.2, 400, 2800, 0.4, 3))]
    return room(mix(3.6, *parts), 0.35, 1.5)

@shot("fin", 0.9)
def _():
    tune = ((0, 69), (0.34, 68), (0.68, 65), (1.02, 62), (1.5, 61))
    parts = [(at, 0.75, string(1.9, NOTE(n), 0.5, 0.9)) for at, n in tune]
    parts += [(0, 0.7, string(1.8, NOTE(50), 0.45, 1.1)), (1.5, 1, string(2.2, NOTE(38), 0.45, 1.3)), (1.5, 0.7, tone(1.0, 90, 34, 0.35))]
    low = pad(2.2, (NOTE(38), NOTE(45), NOTE(46)), 0.3, 420) * swell(int(2.2 * RATE), 0.3, 2)
    return room(mix(3.8, *parts, (1.4, 0.22, low), (0, 0.10, sweep(2.6, 1900, 180, 0.2, 2))), 0.4, 1.6, 2000)


# Les mini-jeux des corvées.
shot("grelot5", 0.44)(lambda: room(mix(1.0, (0, 1, struck(1.0, NOTE(88), GLASS, 0.3)), (0.004, 0.25, struck(1.0, NOTE(88) * 2.003, GLASS, 0.16))), 0.25, 0.6))

@shot("marteau", 0.5)
def _():
    return room(mix(0.4, (0, 1, struck(0.3, 190, WOOD, 0.04)), (0, 0.55, struck(0.35, 2350, GLASS, 0.05)), (0, 0.3, hiss(0.03, 1200, 6000) * swell(int(0.03 * RATE), 0.02, 3))), 0.18, 0.3)

@shot("prend", 0.26)
def _():
    return room(mix(0.12, (0, 1, tone(0.08, 330, 620, 0.03))), 0.1, 0.2)

@shot("pose", 0.34)
def _():
    return room(mix(0.2, (0, 1, struck(0.16, 240, WOOD, 0.03)), (0, 0.4, tone(0.08, 300, 150, 0.025))), 0.14, 0.25)

@shot("carte", 0.28)
def _():
    paper = hiss(0.09, 1500, 7000) * swell(int(0.09 * RATE), 0.3, 3)
    return room(mix(0.16, (0, 0.8, paper), (0.055, 0.6, struck(0.08, 700, WOOD, 0.01))), 0.1, 0.2)

@shot("etincelle", 0.34)
def _():
    crack = hiss(0.12, 2500, 9000) * np.clip(hiss(0.12, 40, 200), 0, 1) * swell(int(0.12 * RATE), 0.05, 2)
    return room(mix(0.35, (0, 0.7, crack), (0.04, 1, struck(0.3, NOTE(83), GLASS, 0.07))), 0.15, 0.3)

@shot("bip", 0.26)
def _():
    return room(mix(0.14, (0, 1, tone(0.09, 990, 990, 0.04)), (0, 0.4, struck(0.05, 900, WOOD, 0.008))), 0.1, 0.2)


# --- Les fonds, qui tournent en boucle --------------------------------------------------------
BEDS = {}

def bed(name, secs, force):
    """Déclare une boucle. `force` : sa puissance moyenne, à côté des autres."""
    def keep(make):
        BEDS[name] = (secs, force, make)
        return make
    return keep

def ring(secs, *parts):
    """Comme `mix`, mais ce qui dépasse la fin revient au début."""
    n = int(secs * RATE)
    out = np.zeros(n)
    for at, force, sound in parts:
        i = (int(at * RATE) + np.arange(len(sound))) % n
        np.add.at(out, i, force * sound)
    return out

def drift(secs, turns, low=0.0):
    """Une force qui va et vient, et retombe sur elle-même au bout d'un tour."""
    t = clock(secs) / secs
    out = sum(np.sin(TAU * (k * t + rng.uniform())) / (1 + i * 0.4) for i, k in enumerate(turns))
    out = (out - out.min()) / (out.max() - out.min())
    return low + (1 - low) * out

def whole(secs, f):
    """La fréquence la plus proche qui fait un nombre entier de tours."""
    return round(f * secs) / secs

def hum(secs, freqs, soft=600):
    t = clock(secs)
    out = np.zeros_like(t)
    for f in freqs:
        for k in range(1, 7):
            out += np.sin(TAU * whole(secs, f * k) * t + rng.uniform(0, TAU)) / k ** 1.2 / (1 + (f * k / soft) ** 2)
    return out / np.sqrt(np.mean(out ** 2))

@bed("nuit", 9, 0.5)
def _(s):
    # Le vent dehors, et une note grave qu'on devine.
    wind = hiss(s, 140, 520) * drift(s, (1, 2, 5), 0.25) + 0.35 * hiss(s, 600, 1300, 4) * drift(s, (1, 3, 4)) ** 2
    creaks = [(at, 0.5, filtered(struck(0.5, f, WOOD, 0.06), 80, 1500)) for at, f in ((2.3, 120), (2.42, 134), (6.8, 101))]
    return wind + 0.5 * hum(s, (NOTE(38), NOTE(45)), 260) * drift(s, (1, 2), 0.5) + ring(s, *creaks)

@bed("feu", 8, 0.8)
def _(s):
    roar = hiss(s, 60, 380) * drift(s, (2, 5, 9, 14), 0.55)
    pops = []
    for _ in range(95):
        hard = rng.random() ** 4
        pop = hiss(0.05, 900, 3000 + 5000 * hard, 1) * np.exp(-clock(0.05) / (0.002 + 0.006 * hard))
        pops.append((rng.uniform(0, s), 0.5 + 5 * hard, pop))
    return roar + ring(s, *pops)

@bed("tempete_fond", 8, 1.6)
def _(s):
    howl = 1.0 * hiss(s, 200, 900) * drift(s, (2, 3, 7), 0.4) + 0.9 * hiss(s, 520, 760, 6) * drift(s, (1, 4, 6)) ** 1.5
    # L'alerte : deux notes, toutes les deux secondes, qui restent sous les voix.
    ping = lambda n: room(struck(0.9, NOTE(n), BELL, 0.28), 0.4, 0.9)
    calls = [(2 * i + 0.42 * k, 1.5, ping(n)) for i in range(4) for k, n in enumerate((74, 69))]
    slams = [(at, 1.2, struck(0.5, 95, WOOD, 0.09)) for at in (1.1, 3.6, 3.8, 6.5)]
    return howl + ring(s, *calls, *slams)

@bed("bourrasque_fond", 8, 1.1)
def _(s):
    return hiss(s, 180, 640) * drift(s, (1, 3, 5), 0.35) + 0.7 * hiss(s, 380, 560, 6) * drift(s, (2, 3)) ** 2 + 0.7 * hum(s, (NOTE(38), NOTE(39)), 240)

@bed("chaufferie", 8, 0.7)
def _(s):
    puff = lambda: sweep(0.5, 900, 1800, 0.15, 5)
    knock = lambda f: struck(0.4, f, IRON, 0.05)
    return hum(s, (55, 82.5), 300) + ring(s, *[(2 * i, 0.32, puff()) for i in range(4)], *[(2 * i + 1.0, 0.8, knock(180 + 8 * i)) for i in range(4)])

@bed("cuisine", 8, 0.55)
def _(s):
    blop = lambda: tone(0.09, rng.uniform(190, 420), rng.uniform(480, 900), 0.03, 0.008)
    tinks = [(at, 0.25, struck(0.5, f, GLASS, 0.1)) for at, f in ((1.7, 2100), (5.2, 2480), (5.36, 2230))]
    return 0.12 * hiss(s, 300, 1800) + ring(s, *[(rng.uniform(0, s), rng.uniform(0.3, 1), blop()) for _ in range(70)], *tinks)

@bed("serre", 9, 0.5)
def _(s):
    drops = [(rng.uniform(0, s), rng.uniform(0.3, 1), room(tone(0.1, f, f * 1.9, 0.03), 0.6, 0.8)) for f in rng.uniform(600, 1500, 13)]
    t = clock(0.4)
    cricket = np.sin(TAU * 4300 * t) * (np.sin(TAU * 26 * t) > 0) * swell(len(t), 0.3, 2) * 0.09
    return 0.05 * hiss(s, 800, 4000) + ring(s, *drops, *[(at, 1, cricket) for at in (0.8, 1.4, 4.9, 5.5, 7.6)])

@bed("atelier", 8, 0.45)
def _(s):
    ticks = [(0.5 * i, 1 if i % 2 else 0.75, struck(0.12, 1500 if i % 2 else 1180, WOOD, 0.012)) for i in range(16)]
    radio = hiss(s, 700, 2400) * drift(s, (3, 5, 11)) ** 3 * 0.05
    return radio + ring(s, *ticks)

@bed("observatoire", 9, 0.5)
def _(s):
    stars = [(rng.uniform(0, s), rng.uniform(0.3, 0.8), room(struck(1.6, NOTE(n), GLASS, 0.5), 0.6, 1.4)) for n in (86, 81, 89, 93, 88, 81, 84)]
    return 0.7 * hiss(s, 250, 800) * drift(s, (1, 2, 4), 0.2) + ring(s, *stars)

@bed("reunion", 8, 0.7)
def _(s):
    # Un cœur qui bat lentement, et des cordes qui hésitent.
    beats = [(2 * i + d, g, tone(0.4, 88, 40, 0.1)) for i in range(4) for d, g in ((0, 2.4), (0.26, 1.6))]
    notes = [(at, 0.55, room(string(1.6, NOTE(n), 0.45, 0.7), 0.4, 1.2)) for at, n in ((0.5, 62), (2.5, 65), (4.5, 62), (5.5, 61), (6.5, 57))]
    return 0.35 * hum(s, (NOTE(38), NOTE(45)), 260) + ring(s, *beats, *notes)

@bed("fantome", 9, 0.5)
def _(s):
    air = hiss(s, 500, 1100, 4) * drift(s, (1, 2, 3), 0.2)
    return 0.6 * air + 0.8 * hum(s, (NOTE(57), NOTE(64), NOTE(69)), 420) * drift(s, (1, 3), 0.3)

@bed("remplit", 2, 0.8)
def _(s):
    blop = lambda: tone(0.07, rng.uniform(260, 520), rng.uniform(600, 1100), 0.025, 0.006)
    return 0.3 * hiss(s, 500, 2600) + ring(s, *[(rng.uniform(0, s), rng.uniform(0.4, 1), blop()) for _ in range(45)])


# --- Le fichier -----------------------------------------------------------------------------------
PEAK, MEAN = 0.52, 0.042

def main():
    root = Path(__file__).resolve().parent.parent / "assets/jeux"
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    tape, index, at = [np.zeros(int(GAP * RATE))], {"brefs": {}, "fonds": {}}, GAP
    def lay(where, name, data, *times):
        nonlocal at
        index[where][name] = [round(v, 4) for v in (at, *times)]
        if out:
            out.mkdir(parents=True, exist_ok=True)
            write(out / f"{name}.wav", data)
        # Un nombre entier de millièmes : la place écrite est exacte.
        n = int(np.ceil((len(data) / RATE + GAP) * 1000)) * RATE // 1000
        tape.append(np.pad(data, (0, n - len(data))))
        at += n / RATE
    for name, (force, then, make) in SHOTS.items():
        x = filtered(make(), 45, 13000)
        x *= PEAK * force / np.max(np.abs(x))
        # La queue s'arrête quand on ne l'entend plus, en s'effaçant.
        end = min(len(x), int(np.max(np.nonzero(np.abs(x) > 0.0012)[0])) + 1)
        x = x[:end]
        fade = min(len(x) // 4, int(0.03 * RATE))
        x[len(x) - fade :] *= np.linspace(1, 0, fade)
        lay("brefs", name, x, len(x) / RATE, min(then, 0.6 * len(x) / RATE))
    for name, (secs, force, make) in BEDS.items():
        x = make(secs)
        n = len(x)
        spec = np.fft.rfft(x) * band(45, 9000)(np.fft.rfftfreq(n, 1 / RATE))
        x = np.fft.irfft(spec, n)
        x *= MEAN * force / np.sqrt(np.mean(x ** 2))
        x = np.tanh(x / 0.5) * 0.5
        lay("fonds", name, np.concatenate([x, x[: int(SPARE * RATE)]]), secs)
    tape = np.concatenate(tape)
    raw = root / "refuge.tmp.wav"
    write(raw, tape)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", raw, "-c:a", "libmp3lame", "-b:a", "80k", "-map_metadata", "-1", root / "refuge.mp3"], check=True)
    raw.unlink()
    lines = [f'"{where}":{{\n' + ",\n".join(f'  "{k}":{json.dumps(v)}' for k, v in names.items()) + "\n}" for where, names in index.items()]
    (root / "refuge-sons.json").write_text("{" + ",\n".join(lines) + "}\n", encoding="utf-8")
    print(f"{len(SHOTS)} sons, {len(BEDS)} fonds, {at:.0f} s, {(root / 'refuge.mp3').stat().st_size // 1024} Ko")

def write(path, x):
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes((np.clip(x, -1, 1) * 32767).astype("<i2").tobytes())

if __name__ == "__main__":
    main()

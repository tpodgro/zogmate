"""Dessine le jeu de cartes de Zogmate : `assets/jeux/cartes.webp`.

Les quatre signes sont des flammes, et les figures des flammes habillées. La
planche a 13 colonnes, du deux à l'as, et 4 rangées : pique, cœur, carreau,
trèfle. Suivent les figures en anglais, le dos, puis les signes seuls. Il faut
Chromium, ou son chemin dans CHROMIUM.

    python3 tools/gen-cartes.py            # écrit la planche
    python3 tools/gen-cartes.py apercu.png # et un aperçu
"""

import base64
import math
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
W, H = 240, 340
COLS, ROWS = 13, 6
MARGIN = 5
CREAM, INK, GOLD = "#fff6e9", "#141518", "#f2b84b"

# La flamme de Zogmate, dans un carré de 400.
BODY = (
    "M196 368C110 368 56 312 56 236C56 156 112 124 142 84C156 65 160 48 158 32C157 20 168 14 179 19"
    "C214 35 236 60 244 88C254 82 262 72 266 60C270 50 282 49 289 58C322 100 342 160 342 226"
    "C342 312 284 368 196 368z"
)

# Signe : encre, encre claire, fond du cadre, robe, corps de la figure.
SUITS = [
    dict(ink="#20222c", soft="#565b73", panel="#d9d6e6", robe="#343850", body="#3b4060"),
    dict(ink="#e02a3c", soft="#ff7a6b", panel="#ffd5cb", robe="#b01f35", body="#ff502b"),
    dict(ink="#ee7a12", soft="#ffb545", panel="#ffe5b4", robe="#c4560c", body="#ffab2e"),
    dict(ink="#12695f", soft="#3fa590", panel="#c9e8dc", robe="#0f5249", body="#2f9c86"),
]


def suit(n, x, y, size, ink=None, soft=None):
    """Un signe centré ici, haut de `size`."""
    ink = ink or SUITS[n]["ink"]
    soft = soft or SUITS[n]["soft"]
    k = size / 100
    if n == 0:  # Pique : une flamme noire sur son pied.
        shape = (
            f'<path d="M50 74C54 86 60 93 69 98H31C40 93 46 86 50 74z" fill="{ink}"/>'
            f'<g transform="translate(-2.6 -5.6) scale(.262)"><path d="{BODY}" fill="{ink}"/>'
            f'<path d="M196 330C150 330 116 296 116 250C116 214 142 196 158 168C176 196 214 214 214 256'
            f'C214 290 212 316 196 330z" fill="{soft}"/></g>'
        )
    elif n == 1:  # Cœur : il prend feu.
        shape = (
            f'<path d="M50 98C20 76 3 58 3 37C3 22 14 12 27 12C31 12 34 13 37 14C41 11 43 6 42 1C52 3 59 9 62 16'
            f'C66 13 70 12 74 12C87 12 97 22 97 37C97 58 80 76 50 98z" fill="{ink}"/>'
            f'<path d="M22 24C14 27 12 36 15 45" fill="none" stroke="{soft}" stroke-width="8" stroke-linecap="round"/>'
        )
    elif n == 2:  # Carreau : une braise taillée.
        shape = (
            f'<path d="M50 1C56 20 72 38 90 50C72 62 56 80 50 99C44 80 28 62 10 50C28 38 44 20 50 1z" fill="{ink}"/>'
            f'<path d="M50 27C54 38 60 44 70 50C60 56 54 62 50 73C46 62 40 56 30 50C40 44 46 38 50 27z" fill="{soft}"/>'
        )
    else:  # Trèfle : trois petites flammes.
        one = lambda dx, dy, r: (
            f'<g transform="translate({dx} {dy}) rotate({r} 25 30) scale(.135)"><path d="{BODY}" fill="{ink}"/>'
            f'<circle cx="190" cy="248" r="58" fill="{soft}"/></g>'
        )
        shape = (
            f'<path d="M50 56C54 82 60 92 69 98H31C40 92 46 82 50 56z" fill="{ink}"/>'
            f'<circle cx="50" cy="54" r="14" fill="{ink}"/>' + one(23.4, -2, 0) + one(-1, 33, -14) + one(48, 33, 14)
        )
    return f'<g transform="translate({x - size / 2:.2f} {y - size / 2:.2f}) scale({k:.4f})">{shape}</g>'


# Les points de chaque carte, dans le cadre du bas (0 à 1).
L, C, R = 0.2, 0.5, 0.8
PIPS = {
    2: [(C, 0.24), (C, 0.76)],
    3: [(L, 0.22), (C, 0.5), (R, 0.78)],
    4: [(L + 0.06, 0.25), (R - 0.06, 0.25), (L + 0.06, 0.75), (R - 0.06, 0.75)],
    5: [(L, 0.22), (R, 0.22), (C, 0.5), (L, 0.78), (R, 0.78)],
    6: [(x, y) for y in (0.27, 0.73) for x in (L, C, R)],
    7: [(L, 0.2), (R, 0.2), (L, 0.5), (C, 0.5), (R, 0.5), (L, 0.8), (R, 0.8)],
    8: [(L, 0.19), (C, 0.19), (R, 0.19), (0.35, 0.5), (0.65, 0.5), (L, 0.81), (C, 0.81), (R, 0.81)],
    9: [(x, y) for y in (0.19, 0.5, 0.81) for x in (L, C, R)],
    10: [(x, y) for y in (0.2, 0.8) for x in (L, C, R)] + [(x, 0.5) for x in (0.125, 0.375, 0.625, 0.875)],
}
PIP = {2: 88, 3: 76, 4: 76, 5: 66, 6: 56, 7: 56, 8: 54, 9: 54, 10: 45}
FX, FY, FW, FH = 12, 116, 216, 212


def eyes(kind, white="#fff", lid=INK):
    """Les yeux du logo, à peine changés d'une figure à l'autre."""
    out = ""
    for side in (-1, 1):
        t = f'transform="translate(200 0) scale({side} 1)"'
        if kind == "R":  # Le roi : à demi fermés, sûrs d'eux.
            out += (
                f'<g {t}><path d="M16 226L112 214C112 296 16 296 16 226z" fill="{white}"/>'
                f'<circle cx="58" cy="247" r="19" fill="{lid}"/><path d="M8 218L118 203V222L10 237z" fill="{lid}"/></g>'
            )
        elif kind == "D":  # La dame : grands yeux et longs cils.
            out += (
                f'<g {t}><ellipse cx="64" cy="234" rx="42" ry="46" fill="{white}"/><circle cx="58" cy="240" r="25" fill="{lid}"/>'
                f'<circle cx="67" cy="229" r="9" fill="#fff"/><path d="M20 212C40 176 92 180 108 214" fill="none" stroke="{lid}" stroke-width="13" stroke-linecap="round"/>'
                f'<path d="M96 196L120 182M106 211L132 204" stroke="{lid}" stroke-width="11" stroke-linecap="round"/></g>'
            )
        else:  # Le valet : l'un ouvert, l'autre qui cligne.
            out += (
                f'<g {t}><circle cx="62" cy="234" r="42" fill="{white}"/><circle cx="54" cy="238" r="22" fill="{lid}"/></g>'
                if side < 0
                else f'<path d="M222 244C240 218 286 216 304 238" fill="none" stroke="{lid}" stroke-width="15" stroke-linecap="round"/>'
            )
    return out


def figure(n, kind):
    """Une flamme en costume, dans le cadre du bas."""
    s = SUITS[n]
    rays = "".join(
        f'<path d="M200 230L{200 + 460 * math.cos(a):.0f} {230 + 460 * math.sin(a):.0f}L{200 + 460 * math.cos(a + 0.16):.0f} {230 + 460 * math.sin(a + 0.16):.0f}z"/>'
        for a in (i / 20 * math.tau for i in range(20))
    )
    out = f'<g fill="{CREAM}" opacity=".5">{rays}</g>'
    # Le manteau, son col et ses boutons.
    out += (
        f'<path d="M-20 470C-10 376 70 330 200 330C330 330 410 376 420 470z" fill="{s["robe"]}"/>'
        f'<path d="M-20 470C-10 376 70 330 200 330C330 330 410 376 420 470" fill="none" stroke="{GOLD}" stroke-width="12"/>'
    )
    # Sa chevelure de feu dépasse de la coiffe.
    hair = {"R": "translate(34 -92) scale(.83 1)", "D": "translate(-30 -62) scale(1.15 1.05)", "J": "translate(22 -74) scale(.86 1)"}[kind]
    out += f'<path transform="{hair}" d="{BODY}" fill="{s["soft"]}"/>'
    out += f'<path d="{BODY}" fill="{s["body"]}"/>'
    out += f'<path d="M100 300C120 346 158 356 196 356C246 356 296 330 312 280C322 330 280 368 196 368C140 368 108 344 100 300z" fill="{INK}" opacity=".14"/>'
    out += eyes(kind, lid=INK)
    if kind == "R":
        beard = "M92 282C120 270 160 284 200 284C240 284 280 270 308 282C312 340 268 404 200 420C132 404 88 340 92 282z"
        out += f'<path d="{beard}" fill="{CREAM}"/><path d="M150 312C168 296 186 300 200 312C214 300 232 296 250 312C234 330 214 330 200 320C186 330 166 330 150 312z" fill="{s["robe"]}"/>'
        crown = "M72 150L50 40L126 92L200 34L274 92L350 40L328 150C250 130 150 130 72 150z"
        out += f'<path d="{crown}" fill="{GOLD}" stroke="{INK}" stroke-width="9" stroke-linejoin="round"/>'
        out += f'<path d="M72 150C150 128 250 128 328 150L322 184C250 164 150 164 78 184z" fill="{s["robe"]}" stroke="{INK}" stroke-width="9" stroke-linejoin="round"/>'
        out += "".join(f'<circle cx="{x}" cy="{y}" r="13" fill="{CREAM}" stroke="{INK}" stroke-width="8"/>' for x, y in ((50, 38), (200, 30), (350, 38)))
        out += suit(n, 200, 104, 52)
    elif kind == "D":
        out += f'<path d="M170 304C186 292 194 298 200 304C206 298 214 292 230 304C218 330 182 330 170 304z" fill="{s["robe"]}"/>'
        out += "".join(f'<ellipse cx="{x}" cy="294" rx="21" ry="12" fill="{s["soft"] if n else "#ff7a6b"}" opacity=".75"/>' for x in (104, 296))
        tiara = "M92 148C100 96 142 88 160 104C168 70 186 52 200 28C214 52 232 70 240 104C258 88 300 96 308 148C240 126 160 126 92 148z"
        out += f'<path d="{tiara}" fill="{GOLD}" stroke="{INK}" stroke-width="9" stroke-linejoin="round"/>' + suit(n, 200, 92, 46)
        out += "".join(f'<circle cx="{200 + 104 * math.sin(a):.0f}" cy="{322 + 62 * math.cos(a):.0f}" r="13" fill="{CREAM}" stroke="{INK}" stroke-width="7"/>' for a in (-1.0, -0.6, -0.2, 0.2, 0.6, 1.0))
        out += "".join(f'<g>{suit(n, x, 300, 44, GOLD, CREAM)}</g>' for x in (46, 354))
    else:
        out += f'<path d="M162 296C182 326 224 324 244 292" fill="none" stroke="{INK}" stroke-width="13" stroke-linecap="round"/>'
        hat = "M56 160C40 108 104 66 206 72C308 74 362 112 346 160C260 128 140 128 56 160z"
        out += f'<path d="M282 92C330 40 332 -18 392 -50C404 16 374 78 312 116z" fill="{CREAM}" stroke="{INK}" stroke-width="9" stroke-linejoin="round"/><path d="M296 100C338 58 350 12 384 -34" fill="none" stroke="{INK}" stroke-width="6"/>'
        out += f'<path d="{hat}" fill="{s["robe"]}" stroke="{INK}" stroke-width="9" stroke-linejoin="round"/><path d="M58 158C140 126 260 126 344 158L340 182C260 150 140 150 62 182z" fill="{GOLD}" stroke="{INK}" stroke-width="9" stroke-linejoin="round"/>'
        out += suit(n, 286, 112, 50, GOLD, CREAM)
        out += f'<path d="M110 360L200 398L290 360L276 420L200 402L124 420z" fill="{CREAM}" stroke="{INK}" stroke-width="8" stroke-linejoin="round"/>'
    k = 0.445
    return f'<g transform="translate({FX + FW / 2 - 200 * k:.1f} {FY + 40 - (12 if kind == "J" else 0) + (10 if kind == "J" else 0)}) scale({k})">{out}</g>'


def ace(n):
    """L'as : le signe en grand, qui te regarde."""
    s = SUITS[n]
    cx, cy = FX + FW / 2, FY + FH / 2
    rays = "".join(
        f'<path d="M{cx} {cy}L{cx + 240 * math.cos(a):.1f} {cy + 240 * math.sin(a):.1f}L{cx + 240 * math.cos(a + 0.196):.1f} {cy + 240 * math.sin(a + 0.196):.1f}z"/>'
        for a in (i / 16 * math.tau for i in range(16))
    )
    out = f'<g fill="{CREAM}" opacity=".6">{rays}</g>' + suit(n, cx, cy, 184, soft=s["ink"])
    y = {0: 26, 1: -8, 2: 0, 3: 22}[n]
    k = {0: 0.42, 1: 0.5, 2: 0.34, 3: 0.42}[n]
    # Les yeux du logo.
    eye = (
        f'<path d="M92 229L184 239C184 307.6 92 307.6 92 229z" fill="{CREAM}"/><path d="M124 230.5L170 235.5C170 282 124 282 124 230.5z" fill="{INK}"/>'
        f'<path d="M216 239L308 229C308 307.6 216 307.6 216 239z" fill="{CREAM}"/><path d="M230 235.5L276 230.5C276 282 230 282 230 235.5z" fill="{INK}"/>'
    )
    return out + f'<g transform="translate({cx - 200 * k:.1f} {cy + y - 262 * k:.1f}) scale({k})">{eye}</g>'


def card(n, rank, letters):
    s = SUITS[n]
    label = "A" if rank == 14 else str(rank) if rank <= 10 else letters[rank - 11]
    kind = {11: "J", 12: "D", 13: "R"}.get(rank)
    clip = f"c{n}-{rank}-{letters}"
    out = f'<rect width="{W}" height="{H}" rx="34" fill="{CREAM}"/>'
    tight = ' letter-spacing="-9"' if label == "10" else ""
    out += f'<text x="{14 if label != "10" else 8}" y="98" font-family="Rubik" font-weight="700" font-size="116" fill="{s["ink"]}"{tight}>{label}</text>'
    out += suit(n, *((190, 60, 68) if label == "10" else (184, 58, 84)))
    out += f'<clipPath id="{clip}"><rect x="{FX}" y="{FY}" width="{FW}" height="{FH}" rx="24"/></clipPath>'
    out += f'<rect x="{FX}" y="{FY}" width="{FW}" height="{FH}" rx="24" fill="{s["panel"]}"/><g clip-path="url(#{clip})">'
    if kind:
        out += figure(n, kind)
    elif rank == 14:
        out += ace(n)
    else:
        out += "".join(suit(n, FX + 14 + x * (FW - 28), FY + 10 + y * (FH - 20), PIP[rank]) for x, y in PIPS[rank])
    return out + "</g>"


def back():
    """Le dos : la flamme qui dort dans son médaillon."""
    out = f'<rect width="{W}" height="{H}" rx="34" fill="{CREAM}"/><clipPath id="dos"><rect x="12" y="12" width="{W - 24}" height="{H - 24}" rx="24"/></clipPath>'
    out += f'<g clip-path="url(#dos)"><rect width="{W}" height="{H}" fill="#ff502b"/>'
    for j in range(-1, 10):
        for i in range(-1, 6):
            x, y = 12 + i * 54 + (27 if j % 2 else 0), 10 + j * 40
            out += f'<g transform="translate({x - 17} {y - 17}) scale(.088)"><path d="{BODY}" fill="#e03a1a"/></g>'
    out += f'<rect x="22" y="22" width="{W - 44}" height="{H - 44}" rx="16" fill="none" stroke="{GOLD}" stroke-width="5"/>'
    cx, cy = W / 2, H / 2
    petals = "".join(f'<path transform="rotate({a} {cx} {cy})" d="M{cx} {cy - 92}C{cx + 15} {cy - 76} {cx + 13} {cy - 66} {cx} {cy - 58}C{cx - 13} {cy - 66} {cx - 15} {cy - 76} {cx} {cy - 92}z"/>' for a in range(0, 360, 30))
    out += f'<g fill="{GOLD}">{petals}</g><circle cx="{cx}" cy="{cy}" r="67" fill="{INK}" stroke="{GOLD}" stroke-width="7"/>'
    lids = '<path d="M96 240C112 268 160 270 180 246M220 246C240 270 288 268 304 240" fill="none" stroke="#141518" stroke-width="17" stroke-linecap="round"/>'
    out += f'<g transform="translate({cx - 53} {cy - 55}) scale(.265)"><path d="{BODY}" fill="{GOLD}"/>{lids}</g>'
    return out + "</g>"


def sheet():
    cells = [(col, n, card(n, rank, "VDR")) for n in range(4) for col, rank in enumerate(range(2, 15))]
    cells += [(n * 3 + k, 4, card(n, 11 + k, "JQK")) for n in range(4) for k in range(3)]
    cells.append((12, 4, back()))
    # Les signes seuls, pour le décor.
    cells += [(n, 5, suit(n, W / 2, H / 2, 210)) for n in range(4)]
    # Un bord transparent autour de chaque carte : penchée, elle garde un contour doux.
    k = 1 - 2 * MARGIN / W
    body = "".join(f'<g transform="translate({c * W + MARGIN} {r * H + MARGIN * H / W:.3f}) scale({k:.5f})">{x}</g>' for c, r, x in cells)
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{COLS * W}" height="{ROWS * H}">{body}</svg>'


def main():
    font = base64.b64encode((ROOT / "assets/polices/Rubik-Bold.ttf").read_bytes()).decode()
    html = f"<style>@font-face{{font-family:Rubik;font-weight:700;src:url(data:font/ttf;base64,{font})}}body{{margin:0}}svg{{display:block}}</style>{sheet()}"
    chromium = os.environ.get("CHROMIUM") or shutil.which("chromium") or "/opt/pw-browsers/chromium"
    with tempfile.TemporaryDirectory() as d:
        page, shot = Path(d, "cartes.html"), Path(d, "cartes.png")
        page.write_text(html, encoding="utf-8")
        flags = ["--headless", "--no-sandbox", "--hide-scrollbars", "--default-background-color=00000000", f"--window-size={COLS * W},{ROWS * H}"]
        subprocess.run([chromium, *flags, f"--screenshot={shot}", page.as_uri()], check=True, capture_output=True, timeout=120)
        im = Image.open(shot).convert("RGBA")
    im.save(ROOT / "assets/jeux/cartes.webp", quality=88, alpha_quality=95, method=6)
    if len(sys.argv) > 1:
        im.save(sys.argv[1])


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Fabrique la planche d'émojis en couleur et sa table.

Sources (à télécharger à part, non versionnées) :
  - le paquet npm `emoji-datasource-twitter` décompressé (images Twemoji,
    CC-BY 4.0, et `emoji.json`, MIT) ;
  - `common/annotations/fr.xml` et `common/annotationsDerived/fr.xml` du
    dépôt unicode-org/cldr (mots-clés français).

Usage : tools/gen-emoji.py <dossier package> <fr.xml> <fr dérivé.xml>
Écrit crates/zogmate-client/assets/emoji.png et emoji.tsv, et
crates/zogmate-server/web/emoji.js.
"""
import json, os, re, sys, html
from PIL import Image

pkg, fr1, fr2 = sys.argv[1:4]
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
CATS = ["Smileys & Emotion", "People & Body", "Animals & Nature", "Food & Drink",
        "Travel & Places", "Activities", "Objects", "Symbols", "Flags"]
CELL, PAD, COLS = 32, 1, 44

french = {}
for path in (fr1, fr2):
    text = open(path, encoding="utf-8").read()
    for cp, kind, body in re.findall(r'<annotation cp="([^"]+)"( type="tts")?>([^<]*)</annotation>', text):
        key = html.unescape(cp).replace("\ufe0f", "")
        words = [w.strip() for w in html.unescape(body).split("|")]
        entry = french.setdefault(key, [])
        # Le nom lu à voix haute passe en premier.
        french[key] = (words + entry) if kind else (entry + words)

data = json.load(open(os.path.join(pkg, "emoji.json"), encoding="utf-8"))
data = [e for e in data if e["has_img_twitter"] and e["category"] in CATS]
data.sort(key=lambda e: (CATS.index(e["category"]), e["sort_order"]))

rows = (len(data) + COLS - 1) // COLS
step = CELL + 2 * PAD
sheet = Image.new("RGBA", (COLS * step, rows * step), (0, 0, 0, 0))
lines, web = [], []
for i, e in enumerate(data):
    chars = "".join(chr(int(c, 16)) for c in e["unified"].split("-"))
    img = Image.open(os.path.join(pkg, "img", "twitter", "64", e["image"])).convert("RGBA")
    img = img.resize((CELL, CELL), Image.LANCZOS)
    sheet.paste(img, ((i % COLS) * step + PAD, (i // COLS) * step + PAD))
    words = []
    for w in french.get(chars.replace("\ufe0f", ""), []) + [n.replace("_", " ") for n in e["short_names"]]:
        w = w.lower().replace("\t", " ")
        if w and w not in words:
            words.append(w)
    title = words[0] if words else e["short_name"]
    keys = " ".join(dict.fromkeys(" ".join(words).split()))
    en = e["short_names"][0].replace("_", " ")
    lines.append(f"{CATS.index(e['category'])}\t{chars}\t{title}\t{en}\t{keys}")
    web.append([CATS.index(e["category"]), chars, title, en, keys])

assets = os.path.join(root, "crates", "zogmate-client", "assets")
# 256 couleurs avec transparence : quatre fois plus léger, sans différence visible à cette taille.
sheet.quantize(colors=256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE).save(
    os.path.join(assets, "emoji.png"), optimize=True)
open(os.path.join(assets, "emoji.tsv"), "w", encoding="utf-8").write("\n".join(lines) + "\n")
open(os.path.join(root, "crates", "zogmate-server", "web", "emoji.js"), "w", encoding="utf-8").write(
    "// Fichier fabriqué par tools/gen-emoji.py : ne pas modifier à la main.\n"
    "window.EMOJI = " + json.dumps(web, ensure_ascii=False, separators=(",", ":")) + ";\n")
print(len(data), "émojis,", sheet.size)

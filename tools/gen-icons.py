#!/usr/bin/env python3
"""Fabrique les icônes communes à l'application et au client web.

Une seule liste, un seul dessin : l'application lit une petite police
(`assets/icons.ttf`) et ses constantes (`gui/icons.rs`), le client web lit la
table `ICONS` de `app.js`.

Dessins : ceux de Zogmate (`tools/icones-zogmate.json`) pour ce qui fait
l'application, Material Symbols Rounded (Google, licence Apache 2.0) pour le reste.

    npm pack @material-symbols/svg-400 && tar xzf material-symbols-*.tgz
    pip install fonttools
    python3 tools/gen-icons.py package/rounded
"""
import json
import re
import sys
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.reverseContourPen import ReverseContourPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path

ROOT = Path(__file__).resolve().parent.parent
EM = 960

# Nom dans le code -> (dessin, plein, à quoi il sert).
ICONS = {
    "MIC": ("mic", 1, "micro ouvert"),
    "MIC_OFF": ("mic_off", 1, "micro coupé"),
    "HEADSET": ("headphones", 1, "son actif"),
    "HEADSET_OFF": ("headset_off", 1, "son coupé"),
    "SCREEN": ("screen_share", 1, "partager son écran"),
    "SCREEN_STOP": ("stop_screen_share", 1, "arrêter le partage"),
    "MONITOR": ("desktop_windows", 1, "écran d'une personne"),
    "SETTINGS": ("settings", 1, "réglages"),
    "LEAVE": ("logout", 0, "quitter le serveur"),
    "JOIN": ("login", 0, "entrer dans un canal"),
    "EDIT": ("edit", 1, "modifier"),
    "PIN": ("keep", 1, "épingler"),
    "PIN_OFF": ("keep_off", 1, "détacher"),
    "LINK": ("link", 0, "lien"),
    "DELETE": ("delete", 1, "supprimer"),
    "COPY": ("content_copy", 1, "copier"),
    "PASTE": ("content_paste", 1, "coller"),
    "ADD": ("add", 0, "ajouter"),
    "CLOSE": ("close", 0, "fermer"),
    "CHECK": ("check", 0, "valider"),
    "MENU": ("menu", 0, "menu"),
    "MORE": ("more_vert", 0, "autres actions"),
    "PEOPLE": ("group", 1, "membres"),
    "PERSON": ("person", 1, "personne"),
    "PERSON_ADD": ("person_add", 1, "ajouter un ami"),
    "STAR": ("star", 1, "favori"),
    "STAR_EMPTY": ("star", 0, "pas en favori"),
    "LOCK": ("lock", 1, "canal protégé"),
    "VOLUME": ("volume_up", 1, "canal vocal, volume"),
    "VOLUME_OFF": ("volume_off", 1, "volume à zéro"),
    "TAG": ("tag", 0, "canal textuel"),
    "GLOBAL": ("public", 0, "tout le serveur, web"),
    "HEARING": ("hearing", 0, "écoute ouverte"),
    "HEART": ("favorite", 1, "ami"),
    "SHIELD": ("shield", 1, "modérateur"),
    "CROWN": ("crown", 1, "administrateur"),
    "ATTACH": ("attach_file", 0, "joindre"),
    "MOOD": ("mood", 0, "émojis"),
    "REACT": ("add_reaction", 0, "réagir"),
    "GIF": ("gif_box", 1, "GIF"),
    "SEND": ("send", 1, "envoyer"),
    "DOWNLOAD": ("download", 0, "télécharger"),
    "FILE": ("description", 1, "fichier"),
    "IMAGE": ("image", 1, "image"),
    "IMAGE_ADD": ("add_photo_alternate", 1, "choisir une image"),
    "MOVIE": ("movie", 1, "vidéo"),
    "MUSIC": ("music_note", 1, "son"),
    "PLAY": ("play_arrow", 1, "lire"),
    "PAUSE": ("pause", 1, "pause"),
    "STOP": ("stop", 1, "arrêter"),
    "FULLSCREEN": ("fullscreen", 0, "plein écran"),
    "FULLSCREEN_EXIT": ("fullscreen_exit", 0, "quitter le plein écran"),
    "CALL": ("call", 1, "appeler"),
    "CALL_END": ("call_end", 1, "raccrocher"),
    "MAIL": ("mail", 1, "message privé"),
    "FORUM": ("forum", 1, "discussions"),
    "SERVER": ("dns", 1, "serveur"),
    "HOME": ("home", 1, "hébergé ici"),
    "KEY": ("key", 1, "clé"),
    "BLOCK": ("block", 0, "bannissement"),
    "EYE": ("visibility", 1, "regarder"),
    "POKE": ("waving_hand", 1, "poke"),
    "WHISPER": ("record_voice_over", 1, "chuchoter"),
    "SEARCH": ("search", 0, "rechercher"),
    "BACK": ("arrow_back", 0, "retour"),
    "NEXT": ("chevron_right", 0, "suite"),
    "PALETTE": ("palette", 1, "apparence"),
    "RECENT": ("schedule", 0, "récents"),
    "FOLDER": ("folder", 1, "dossier"),
    "FOLDER_OPEN": ("folder_open", 1, "dossier déplié"),
    "OPEN": ("open_in_new", 0, "ouvrir ailleurs"),
    "REFRESH": ("refresh", 0, "recommencer"),
    "DEVICES": ("computer", 1, "appareils"),
    "TUNE": ("tune", 0, "options"),
    "BANNER": ("wallpaper", 1, "bannière"),
    "INFO": ("info", 1, "information"),
    "REPLY": ("reply", 1, "répondre"),
    "POWER": ("power_settings_new", 0, "démarrer"),
    "MOVE": ("drag_indicator", 0, "déplacer"),
    "QUIET": ("do_not_disturb_on", 1, "ne pas déranger"),
    "LOCKED": ("lock_person", 1, "canal verrouillé"),
    "MINIMIZE": ("remove", 0, "réduire"),
    "POLL": ("bar_chart", 1, "sondage"),
    "EVENT": ("event", 1, "évènement"),
    "PLACE": ("location_on", 1, "lieu"),
    "DONE": ("check_circle", 1, "choisi"),
    "SPEAKER": ("speaker_phone", 1, "haut-parleur du téléphone"),
    "EARPIECE": ("phone_in_talk", 1, "écouteur du téléphone"),
    "UP": ("keyboard_arrow_up", 0, "ouvrir vers le haut"),
    "NATURE": ("emoji_nature", 0, "émojis d'animaux et de nature"),
    "FOOD": ("emoji_food_beverage", 0, "émojis de nourriture"),
    "SPORT": ("sports_basketball", 0, "émojis d'activités"),
    "TRAVEL": ("directions_car", 0, "émojis de voyages"),
    "OBJECTS": ("lightbulb", 0, "émojis d'objets"),
    "SYMBOLS": ("emoji_symbols", 0, "émojis de symboles"),
    "FLAGS": ("flag", 0, "drapeaux"),
    "TRENDING": ("trending_up", 0, "GIF du moment"),
    "LAUGH": ("sentiment_very_satisfied", 0, "GIF drôles"),
    "SAD": ("sentiment_dissatisfied", 0, "GIF tristes"),
    "LOVE": ("favorite", 0, "GIF d'amour"),
    "THUMB": ("thumb_up", 0, "GIF d'approbation"),
    "BOLD": ("format_bold", 0, "gras"),
    "ITALIC": ("format_italic", 0, "italique"),
    "UNDERLINE": ("format_underlined", 0, "souligné"),
    "STRIKE": ("strikethrough_s", 0, "barré"),
    "CODE": ("code", 0, "code"),
    "CODE_BLOCK": ("code_blocks", 0, "bloc de code"),
    "QUOTE": ("format_quote", 1, "citation"),
    "INK": ("format_color_text", 0, "couleur du texte"),
    "MARKER": ("format_ink_highlighter", 0, "couleur de fond"),
    "STYLE": ("match_case", 0, "mise en forme"),
    "TV": ("tv", 0, "GIF de séries et de films"),
    "GLOW": ("flare", 0, "halo autour d'un partage en plein écran"),
    "UPDATE": ("system_update_alt", 0, "mise à jour"),
    "DIAMOND": ("diamond", 1, "rôle, diamant"),
    "BOLT": ("bolt", 1, "rôle, éclair"),
    "FIRE": ("local_fire_department", 1, "rôle, flamme"),
    "TROPHY": ("trophy", 1, "rôle, trophée"),
    "MEDAL": ("military_tech", 1, "rôle, médaille"),
    "ROCKET": ("rocket_launch", 1, "rôle, fusée"),
    "SWORDS": ("swords", 1, "rôle, épées"),
    "GAMEPAD": ("sports_esports", 1, "rôle, manette"),
    "TOOL": ("build", 1, "rôle, outil"),
    "SKULL": ("skull", 1, "rôle, crâne"),
    "PAW": ("pets", 1, "rôle, patte"),
    "LEAF": ("eco", 1, "rôle, feuille"),
    "VERIFIED": ("verified", 1, "rôle, vérifié"),
    "GAVEL": ("gavel", 1, "rôle, marteau"),
    "MEGAPHONE": ("campaign", 1, "rôle, mégaphone"),
    "ROBOT": ("smart_toy", 1, "rôle, robot"),
    "SNOW": ("ac_unit", 1, "rôle, flocon"),
    "MOON": ("dark_mode", 1, "rôle, lune"),
    "HANDSHAKE": ("handshake", 1, "rôle, poignée de main"),
    "SCHOOL": ("school", 1, "rôle, études"),
    "CAMERA": ("videocam", 1, "webcam"),
    "CAMERA_FLIP": ("cameraswitch", 1, "changer de caméra"),
    "LIVE": ("sensors", 1, "stream Twitch en direct"),
    "SUN": ("light_mode", 1, "jour"),
    "FLOATING": ("picture_in_picture", 1, "fenêtre flottante"),
    "BRUSH": ("brush", 1, "dessiner"),
    "FILL": ("format_color_fill", 1, "remplir de couleur"),
    "UNDO": ("undo", 0, "annuler le dernier trait"),
    "CARDS": ("playing_cards", 1, "poker"),
    "BELL": ("notifications", 1, "centre de notifications"),
    "EYE_OFF": ("visibility_off", 1, "cacher"),
}

# Nom dans le code -> dessin de Zogmate, sur une grille de 100.
OURS = {
    "CROWN": "admin", "CALL": "appel", "QUIET": "calme", "HEADSET": "casque",
    "HEADSET_OFF": "casque_coupe", "WHISPER": "chuchote", "KEY": "cle",
    "HEARING": "ecoute", "SCREEN": "ecran", "SEND": "envoie", "CLOSE": "ferme",
    "FIRE": "feu", "INFO": "info", "MOON": "lune", "PEOPLE": "membres",
    "MIC": "micro", "MIC_OFF": "micro_coupe", "SHIELD": "modo",
    "FULLSCREEN": "plein", "POKE": "poke", "LOCK": "prive",
    "SETTINGS": "reglages", "SERVER": "serveur", "SUN": "soleil",
    "FORUM": "tchat", "LEAVE": "quitte", "JOIN": "entre", "TAG": "texte", "VOLUME": "voix", "CAMERA": "webcam",
}


def contours_of(d: str) -> list[list]:
    """Tracés fermés d'un dessin, un par un."""
    pen = RecordingPen()
    parse_path(d, pen)
    out = []
    for step in pen.value:
        if step[0] == "moveTo":
            out.append([])
        out[-1].append(step)
    return out


def ours(d: str) -> str:
    """Un dessin de Zogmate sur la grille de Material, les trous tournés à
    l'envers du plein : une police ne connaît pas la règle pair-impair."""
    contours = contours_of(d)
    points = [[p for _, args in c for p in args] for c in contours]

    def area(p):
        return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(p, p[1:] + p[:1]))

    def inside(q, p):
        hit = False
        for a, b in zip(p, p[1:] + p[:1]):
            if (a[1] > q[1]) != (b[1] > q[1]):
                hit ^= q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0]
        return hit

    svg = SVGPathPen(None, ntos=lambda v: f"{v:.0f}")
    grid = TransformPen(svg, (9.6, 0, 0, 9.6, 0, -960))
    for i, contour in enumerate(contours):
        depth = sum(inside(points[i][0], p) for j, p in enumerate(points) if j != i)
        pen = grid if (area(points[i]) > 0) == (depth % 2 == 0) else ReverseContourPen(grid)
        for name, args in contour:
            getattr(pen, name)(*args)
    return svg.getCommands()


def path_of(source: Path, symbol: str, filled: int) -> str:
    svg = (source / f"{symbol}{'-fill' if filled else ''}.svg").read_text()
    return re.search(r'<path d="([^"]+)"', svg).group(1)


def main() -> None:
    source = Path(sys.argv[1])
    paths = {name: path_of(source, s, f) for name, (s, f, _) in ICONS.items()}
    drawn = json.loads((ROOT / "tools/icones-zogmate.json").read_text())
    paths |= {name: ours(drawn[mine]) for name, mine in OURS.items()}

    glyphs = {".notdef": TTGlyphPen(None).glyph()}
    cmap = {}
    for i, (name, d) in enumerate(paths.items()):
        pen = TTGlyphPen(None)
        # L'axe vertical est inversé entre une police et un SVG.
        parse_path(d, TransformPen(Cu2QuPen(pen, 1.0), (1, 0, 0, -1, 0, 0)))
        glyphs[name] = pen.glyph()
        cmap[0xE000 + i] = name
    fb = FontBuilder(EM, isTTF=True)
    fb.setupGlyphOrder(list(glyphs))
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({g: (EM, 0) for g in glyphs})
    fb.setupHorizontalHeader(ascent=EM, descent=0)
    fb.setupNameTable({"familyName": "Zogmate Icons", "styleName": "Regular"})
    fb.setupOS2(sTypoAscender=EM, sTypoDescender=0, usWinAscent=EM, usWinDescent=0)
    fb.setupPost()
    # Date fixe : le même dessin donne le même fichier.
    fb.updateHead(created=0, modified=0)
    fb.font.recalcTimestamp = False
    fb.save(ROOT / "crates/zogmate-client/assets/icons.ttf")

    lines = [
        "// Fichier produit par `tools/gen-icons.py` : ne pas modifier à la main.",
        "",
    ]
    for i, (name, (_, _, use)) in enumerate(ICONS.items()):
        lines += [f"/// Icône : {use}.", f'pub const {name}: &str = "\\u{{{0xE000 + i:x}}}";']
    (ROOT / "crates/zogmate-client/src/gui/icon_table.rs").write_text("\n".join(lines) + "\n")

    js = ["const ICONS = {"]
    for name, d in paths.items():
        first, *rest = name.lower().split("_")
        js.append(f"  {first + ''.join(w.title() for w in rest)}: '{d}',")
    js.append("};")
    app = ROOT / "crates/zogmate-server/web/app.js"
    text = app.read_text()
    text, n = re.subn(r"const ICONS = \{.*?\n\};", lambda _: "\n".join(js), text, count=1, flags=re.S)
    assert n == 1, "table ICONS introuvable dans app.js"
    app.write_text(text)
    print(f"{len(ICONS)} icônes")


main()

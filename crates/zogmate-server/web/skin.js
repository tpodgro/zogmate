// La tenue d'une flamme : ses yeux, sa bouche, ses accessoires, ses mèches et sa
// matière. Mêmes règles que `skin.rs` et `flame.rs`. Les dessins et le catalogue
// viennent de `accessoires.js`, commun à l'application. Chargé avant lobby.js.
'use strict';

// Un octet par famille, dans cet ordre ; zéro quand rien n'est choisi. Trois places
// sans objet portent la couleur de la barbe : rouge, vert et bleu, trois zéros sans choix.
const SLOTS = ['yeux', 'bouche', 'lunettes', 'tete', 'parure', 'outil', 'meches', 'matiere', 'barbe', 'coupe', '', '', '', 'tatouage', 'maquillage'];
const BEARD_COLOR = 10;
// Après les familles, une seconde place pour trois d'entre elles : une autre parure, l'outil
// de l'autre main et le tatouage du dos. Un serveur d'avant le protocole 48 n'accepte que les
// `OLD_PLACES` premières.
const SECOND = { parure: 15, outil: 16, tatouage: 17 }, OLD_PLACES = 15;
const familyAt = (i) => SLOTS[i] || Object.keys(SECOND).find((slot) => SECOND[slot] === i) || '';
// L'endroit où va un objet, à partir de 1 ; zéro s'il se porte seul.
const spotOf = (slot, item) => WARDROBE.paires[slot]?.[item - 1] || 0;
// Ces deux objets d'une même famille se portent-ils ensemble ?
function pairs(slot, a, b) {
  if (slot === 'tatouage' || !a || !b) return true;
  const [p, q] = [spotOf(slot, a), spotOf(slot, b)];
  return a !== b && p > 0 && q > 0 && (slot === 'outil' || p !== q);
}
const trimmed = (skin) => { const next = [...skin]; while (next.length && !next[next.length - 1]) next.pop(); return next; };
const olderSkin = (skin) => trimmed(skin.slice(0, OLD_PLACES));
// `skin` : une liste, ou la même en texte. Un objet inconnu ici ne se voit pas.
function skinOf(skin) {
  const list = String(skin || '').split(',').map(Number);
  const worn = Object.fromEntries(SLOTS.map((slot, i) => [slot, list[i] > 0 && list[i] <= WARDROBE.niveaux[slot]?.length ? list[i] : 0]));
  const second = (slot) => { const n = list[SECOND[slot]]; return n > 0 && n <= WARDROBE.niveaux[slot].length && pairs(slot, worn[slot], n) ? n : 0; };
  return Object.assign(worn, { poil: beardColor(list), parure2: second('parure'), outil2: second('outil'), dos: second('tatouage') });
}
// La couleur choisie pour la barbe, ou rien. Le noir pur ne voyage pas : il dirait
// « sans choix ».
function beardColor(list) {
  const own = [0, 1, 2].map((i) => clamp(list[BEARD_COLOR + i] | 0, 0, 255));
  return own.some(Boolean) ? '#' + own.map((n) => n.toString(16).padStart(2, '0')).join('') : '';
}
function withBeardColor(skin, color) {
  const next = Array.from({ length: Math.max(skin.length, BEARD_COLOR + 3) }, (_, i) => skin[i] || 0);
  next.splice(BEARD_COLOR, 3, ...(color ? channels(color === '#000000' ? '#010101' : color) : [0, 0, 0]));
  return trimmed(next);
}

// Yeux : un nom, puis un œil de `FACES` par côté, ou le nom d'un dessin à part.
const EYES = () => [
  ['Billes', E_ROUND], ['Rieurs', E_LAUGH], ['Malicieux', E_SLY], ['Doux', E_SHY], ['Écarquillés', E_WOW], ['Blasés', E_COOL], ['Rêveurs', E_DREAM], ['Grognons', E_GRUMPY], ["Clin d'œil", E_ROUND, E_LAUGH],
  ['Perles', 'pearl'], ['Cœurs', 'heart'], ['Étoiles', 'star'], ['Pétillants', 'sparkle'], ['Spirales', 'spiral'], ['Félins', 'cat'], ['Cils', 'lash'],
  ['Cyclope', E_ROUND], ['Gourmands', E_BITE], ...WARDROBE.yeux.map(([name], i) => [name, i + 1]),
];
const CYCLOPS = 17;
// Un seul œil, au milieu : le visage Cyclope sans yeux choisis, ou ses yeux choisis.
const oneEyed = (form) => (form.skin.yeux ? form.skin.yeux === CYCLOPS : FACES[form.face - 1].extra === 'one');
// Bouches : demi-largeur, sourire, travers, ouverture au repos, et son détail.
const MOUTHS = [
  ['Sourire', [36, 1, 0, 0]], ['Grand rire', [40, 0.9, 0, 0.55]], ['En coin', [34, 0.7, 1, 0]], ['Petite', [15, 0.9, 0, 0]], ['Oh !', [13, 0, 0, 0.5]], ['Blasée', [26, 0.1, 0.7, 0]], ['Langue tirée', [34, 0.9, 0, 0], 'tongue'], ['Crocs', [42, 0.8, 0, 0], 'fangs'], ['Boudeuse', [28, -0.8, 0, 0]],
  ['Minou', [30, 0.6, 0, 0], 'cat'], ['Lapin', [36, 0.9, 0, 0], 'rabbit'], ['Toutes dents', [45, 0.9, 0, 0.5], 'grin'], ['Rouge à lèvres', [30, 0.4, 0, 0], 'lips'],
  ...WARDROBE.bouche.map(([name, base, extra], i) => [name, base, extra, i + 1]),
];
const LOCK_NAMES = ['Une mèche', 'Deux mèches', 'Trois mèches', 'Quatre mèches', 'Cinq mèches'];
// Un pack : une tenue entière, vendue moins cher que ses objets un par un.
const PACKS = WARDROBE.packs.map(([name, skin]) => ({ name, skin: SLOTS.map((_, i) => skin[i] || 0) }));
// Noms d'une famille, dans l'ordre des numéros.
const slotNames = (slot) => ({ yeux: () => EYES().map((e) => e[0]), bouche: () => MOUTHS.map((m) => m[0]), meches: () => LOCK_NAMES }[slot] || (() => WARDROBE[slot].map((i) => i[0])))();

// Une coupe remplace les mèches de la silhouette, et sa largeur.
function withCut(form) {
  const cut = WARDROBE.coupe[form.skin.coupe - 1];
  if (cut) [, form.wide, form.locks, form.dips] = cut;
}

// Le même caractère de silhouette, avec le nombre de mèches voulu.
function withLocks(locks, dips, n) {
  if (!n || n === locks.length) return [locks, dips];
  const last = locks.length - 1, at = (x) => {
    const out = (l, far) => [l[1] + far * 0.9, l[2] + clamp((x - l[0]) * 0.4, -34, 34), l[4]];
    if (x <= locks[0][0]) return out(locks[0], locks[0][0] - x);
    if (x >= locks[last][0]) return out(locks[last], x - locks[last][0]);
    const i = locks.findIndex((l) => l[0] > x), a = locks[i - 1], b = locks[i], k = (x - a[0]) / (b[0] - a[0]);
    return [mixed(a[1], b[1], k), mixed(a[2], b[2], k), mixed(a[4], b[4], k)];
  };
  const [from, to, open] = [[0, 0, 17], [132, 274, 26], [106, 302, 22], [84, 314, 21], [72, 328, 21]][n - 1];
  let made;
  if (n === 1) { const top = locks.reduce((a, b) => (b[1] < a[1] ? b : a)); made = [[mixed(top[0], FLAME_X, 0.55), Math.min(20, top[1]) - 8, clamp(top[2], -26, 26), open, top[4]]]; }
  else made = Array.from({ length: n }, (_, i) => { const x = mixed(from, to, i / (n - 1)), [y, a, r] = at(x); return [x, clamp(y + (i % 2 === n % 2 ? 0 : 12), -20, 126), clamp(a, -60, 60), open, r]; });
  return [made, made.slice(1).map((b, i) => [(made[i][0] + b[0]) / 2, clamp(Math.max(made[i][1], b[1]) + 40, 94, 142)])];
}

// Un chapeau qui couvre la tête range les mèches dessous, au ras du crâne.
const skull = (x) => 122 + 94 * (1 - Math.sqrt(1 - clamp(Math.abs(x - FLAME_X) / 143, 0, 0.96) ** 2));
function underHat(locks, dips, hat) {
  if (!WARDROBE.couvre.includes(hat)) return [locks, dips];
  return [locks.map(([x, y, ...rest]) => [x, Math.max(y, skull(x)), ...rest]), dips.map(([x, y]) => [x, Math.max(y, skull(x) + 8)])];
}

// Une matière teint le corps, puis ses pointes et son pied : trois couleurs, avec
// leur force. Celle du corps :
function matterBase(color, matter) {
  const tints = WARDROBE.teintes[matter - 1];
  return tints ? blend(color, tints[0], tints[1]) : color;
}
// Ce que `flamme.glsl` taille ou fait luire lui-même : 1, une pierre ; 2, de la glace ; 3, de la
// nacre ; 4, de l'or. Zéro : une matière simple.
const gemCut = (matter) => WARDROBE.eclats[matter - 1] || 0;
// Couleur du corps à la hauteur `y` de son repère.
function matterAt(color, matter, y) {
  if (!matter) return color;
  const [, , tip, strong, foot, deep] = WARDROBE.teintes[matter - 1], soft = (k) => k * k * (3 - 2 * k);
  const up = blend(matterBase(color, matter), tip, strong * soft(clamp((250 - y) / 210)));
  return blend(up, foot, deep * soft(clamp((y - 225) / 125)));
}
const MATTER_STOPS = [30, 80, 130, 180, 215, 250, 290, 330, 368];
function bodyFill(g, color, matter) {
  if (!matter) return color;
  const fill = g.createLinearGradient(0, MATTER_STOPS[0], 0, FLAME_BASE);
  for (const y of MATTER_STOPS) fill.addColorStop((y - MATTER_STOPS[0]) / (FLAME_BASE - MATTER_STOPS[0]), matterAt(color, matter, y));
  return fill;
}

// Une forme d'accessoire en points : les courbes sont coupées une fois pour toutes.
function polyline(d) {
  const out = [[d[0], d[1]]];
  for (let i = 2; i < d.length; i += 6) {
    const [x, y] = out[out.length - 1], [a, b, c, e, X, Y] = d.slice(i, i + 6);
    if (a === x && b === y && c === X && e === Y) { out.push([X, Y]); continue; }
    for (let j = 1; j <= 7; j++) { const t = j / 7, u = 1 - t, k = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t]; out.push([x * k[0] + a * k[1] + c * k[2] + X * k[3], y * k[0] + b * k[1] + e * k[2] + Y * k[3]]); }
  }
  const [first, end] = [out[0], out[out.length - 1]];
  if (out.length > 2 && Math.hypot(first[0] - end[0], first[1] - end[1]) < 0.2) out.pop();
  return out;
}
const CUT = new Map();
function layersOf(slot, n) {
  const id = slot + n;
  // Sans points à elle, une couche suit le chemin de la précédente.
  let points;
  if (!CUT.has(id)) CUT.set(id, WARDROBE[slot][n - 1].at(-1).map(([flags, color, alpha, width, d, life, axe, motif, vif]) => ({ flags, color, alpha, width, life, axe: axe?.length ? axe : null, motif: motif?.length ? motif : null, vif, points: points = d.length ? polyline(d) : points })));
  return CUT.get(id);
}

// Ce qui dépasse du pied de la flamme quand elle porte une cravate ou une longue
// barbe, en part de sa taille. `sag` : une flamme qui s'endort s'affaisse.
const HANGING = [['barbe', 'barbe'], ['parure', 'parure'], ['parure', 'parure2']], LOWEST = new Map();
function hangOf(skin, sag = 0) {
  const id = HANGING.map(([, place]) => skin[place]).join();
  if (!LOWEST.has(id)) LOWEST.set(id, Math.max(0, ...HANGING.flatMap(([slot, place]) => (skin[place] ? layersOf(slot, skin[place]).flatMap((l) => l.points.map(([, y]) => y + l.width / 2)) : []))));
  return Math.max(0, LOWEST.get(id) + sag * 150 - FLAME_BASE) / 400;
}

// Une couche vit autour d'un point : elle se balance, gonfle, tourne ou glisse (voir
// `vit` dans `gen-accessoires.py`).
function alive({ life, points }, t, phase, level) {
  if (!life || t <= 0) return points;
  const [px, py, swing, speed, late, swell, spin, dx, dy] = life, on = clamp(t), wave = on * Math.sin(t * speed + phase + late);
  const angle = swing * wave * (1 + level) + spin * t, size = 1 + swell * wave, c = Math.cos(angle) * size, s = Math.sin(angle) * size;
  // Une aile se referme et se rouvre, un poisson se retourne.
  const [flap, often, after] = life.length > 17 ? life.slice(17) : [0, 0, 0], thin = 1 - on * flap * (0.5 - 0.5 * Math.sin(t * often + phase + after));
  const made = points.map(([a, b]) => { const q = (a - px) * thin; return [px + q * c - (b - py) * s + dx * wave, py + q * s + (b - py) * c + dy * wave]; });
  if (life.length < 17) return made;
  // Une houle la parcourt : ce qui est loin de son ancre bouge plus.
  const [ax, ay, kx, ky, quick, ox, oy, reach] = life.slice(9), power = on * (1 + 0.6 * level);
  return points.map(([x, y], i) => {
    const far = reach > 0 ? Math.hypot(x - ox, y - oy) / reach : reach < 0 ? Math.abs(y - oy) / -reach : 1, k = power * clamp(far) * Math.sin(kx * x + ky * y - quick * t + phase);
    return [made[i][0] + ax * k, made[i][1] + ay * k];
  });
}
// Un éclat dort, puis jaillit : sa force, de 0 à 1.
const flash = ([[x, y]], t) => clamp(t) * Math.max(0, Math.sin(t * 0.9 + x * 0.11 + y * 0.07)) ** 16;
function flashed(points, k) {
  const n = points.length, cx = points.reduce((v, p) => v + p[0], 0) / n, cy = points.reduce((v, p) => v + p[1], 0) / n, c = Math.cos(k) * k, s = Math.sin(k) * k;
  return points.map(([a, b]) => [cx + (a - cx) * c - (b - cy) * s, cy + (a - cx) * s + (b - cy) * c]);
}

// --- Les couches vives ------------------------------------------------------------------
// Du feu, un éclair, un reflet qui passe : une couche dont les formes se calculent à chaque
// image, autour de son dessin. `vif`, dans `gen-accessoires.py`, les décrit ; mêmes règles que
// `vivid.rs` de l'application. Rend des couches simples, à peindre à sa place.
function vivid(l, t, phase, level) {
  if (!l.vif) return [l];
  const [kind, inks, d, inside] = l.vif, time = t > 0 ? t + phase : 0, out = [];
  const show = (color, alpha, points, width = 0) => { if (points.length > 2 || width) out.push({ ...l, color, alpha: alpha * l.alpha, width, points, vif: null }); };
  if (kind === 'grains') grains(inks, d, time, level, (p) => p, inside ? (color, alpha, points) => show(color, alpha, clipped(points, l.points)) : show);
  else ({ filet: runner, reflet: gleam, eclair: bolt })[kind](inks, d, time, l, show);
  return out;
}
const vividLayers = (layers, t, phase, level) => (layers.some((l) => l.vif) ? layers.flatMap((l) => vivid(l, t, phase, level)) : layers);
// La part d'une forme d'un côté d'une droite : là où `side` est positif.
function halved(points, side) {
  const out = [];
  points.forEach((p, i) => {
    const q = points[(i + 1) % points.length], a = side(p), b = side(q);
    if (a >= 0) out.push(p);
    if (a >= 0 !== b >= 0) { const k = a / (a - b); out.push([mixed(p[0], q[0], k), mixed(p[1], q[1], k)]); }
  });
  return out;
}
// Une forme, coupée au bord d'une autre, sans creux.
function clipped(points, edge) {
  const turn = Math.sign(edge.reduce((v, [x, y], i) => { const [p, q] = edge[(i + 1) % edge.length]; return v + x * q - p * y; }, 0));
  edge.forEach(([x, y], i) => {
    const [p, q] = edge[(i + 1) % edge.length], side = ([a, b]) => turn * ((p - x) * (b - y) - (q - y) * (a - x));
    if (points.some((one) => side(one) < 0)) points = halved(points, side);
  });
  return points;
}
// Une lueur qui court le long du dessin : sa durée, sa longueur (en part du chemin), sa
// largeur, son retard, puis la part du temps où elle court.
function runner(inks, [life, long, wide, late, busy], t, { points, flags }, show) {
  const loop = flags.includes('o'), path = loop ? [...points, points[0]] : points, far = [0];
  for (let i = 1; i < path.length; i++) far.push(far[i - 1] + Math.hypot(path[i][0] - path[i - 1][0], path[i][1] - path[i - 1][1]));
  const whole = far[far.length - 1], turn = (t / life + late) % 1 / busy, ROWS = 12;
  if (turn >= 1) return;
  const at = (s) => {
    const d = (loop ? (s + 1) % 1 : clamp(s)) * whole;
    let i = 1;
    while (i < far.length - 1 && far[i] < d) i++;
    const k = (d - far[i - 1]) / (far[i] - far[i - 1] || 1);
    return [mixed(path[i - 1][0], path[i][0], k), mixed(path[i - 1][1], path[i][1], k)];
  };
  // Sur une boucle, elle ne s'arrête jamais ; sinon, elle entre par un bout et sort par l'autre.
  const head = loop && busy >= 1 ? turn : turn * (1 + long), line = Array.from({ length: ROWS + 1 }, (_, i) => at(head - long * (1 - i / ROWS)));
  const soft = loop && busy < 1 ? Math.sin(turn * Math.PI) : 1;
  for (const [color, part, alpha] of inks) {
    const left = [], right = [];
    line.forEach((p, i) => {
      const a = line[Math.max(0, i - 1)], b = line[Math.min(ROWS, i + 1)], n = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, k = i / ROWS, r = wide / 2 * part * Math.min(1, k * 1.25) * Math.sqrt(Math.max(0, 1 - Math.max(0, k * 6 - 5) ** 2));
      left.push([p[0] - (b[1] - a[1]) / n * r, p[1] + (b[0] - a[0]) / n * r]); right.unshift([p[0] + (b[1] - a[1]) / n * r, p[1] - (b[0] - a[0]) / n * r]);
    });
    show(color, alpha * soft, [...left, ...right]);
  }
}
// Un reflet qui traverse le dessin : sa durée, la part du temps où il passe, son angle, son retard.
// Chaque encre est une bande : couleur, opacité, décalage et largeur.
function gleam(inks, [life, busy, angle, late], t, { points }, show) {
  const turn = (t / life + late) % 1 / busy;
  if (turn >= 1) return;
  const c = Math.cos(angle), s = Math.sin(angle), along = ([x, y]) => x * c + y * s, all = points.map(along), low = Math.min(...all), high = Math.max(...all), room = Math.max(...inks.map(([, , by, wide]) => Math.abs(by) + wide)), soft = turn * turn * (3 - 2 * turn), middle = mixed(low - room, high + room, soft);
  for (const [color, alpha, by, wide] of inks) show(color, alpha, halved(halved(points, (p) => along(p) - middle - by + wide / 2), (p) => middle + by + wide / 2 - along(p)));
}
// Un éclair, du premier au dernier point du dessin : sa durée, la part du temps où on le voit, ses
// écarts, son nombre de coudes, son retard. Il change de chemin plusieurs fois par seconde.
function bolt(inks, [life, busy, jag, bends, late], t, { points }, show) {
  const turn = (t / life + late) % 1 / busy;
  if (turn >= 1) return;
  const beat = Math.floor((t / life + late) * 97) % 991 + Math.floor(t * 14) % 997, [a, b] = [points[0], points[points.length - 1]], n = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  const line = Array.from({ length: bends + 1 }, (_, i) => {
    const k = i / bends, off = i % bends ? (loose(beat * 7 + i * 13 + 1, 0.618034) * 2 - 1) * jag : 0;
    return [mixed(a[0], b[0], k) - (b[1] - a[1]) / n * off, mixed(a[1], b[1], k) + (b[0] - a[0]) / n * off];
  });
  const power = (1 - turn * turn) * (0.7 + 0.3 * loose(beat + 3, 0.754878));
  for (const [color, alpha, wide] of inks) show(color, alpha * power, line, wide);
}

// Un poil teint : plus sombre ou plus clair que la couleur choisie, comme il l'était
// à côté de `base`, la première couche. Une couleur presque noire ne peut que
// s'éclaircir, une presque blanche que s'assombrir.
const lightness = (color) => { const [r, g, b] = channels(color); return (0.299 * r + 0.587 * g + 0.114 * b) / 255; };
function hairInk(color, base, chosen) {
  const own = lightness(chosen);
  let by = lightness(color) - lightness(base);
  if (own < 0.22) by = Math.abs(by); else if (own > 0.8) by = Math.min(by, -0.5 * by) * 0.5;
  return by < 0 ? blend(chosen, '#000000', -by * 1.4) : blend(chosen, '#ffffff', by);
}
// Ce qu'un œil ou une bouche dessinés à part ajoutent au visage. `put` place les points.
function faceLayers(slot, n, t, add, keep, put) {
  for (const l of vividLayers(layersOf(slot, n), t, 0, 0)) {
    const has = (f) => l.flags.includes(f);
    if (!keep(has)) continue;
    const { points, alpha } = put(has, alive(l, t, 0, 0), l.points, l.life);
    add(l.color === TINTS.ink[0] ? 'ink' : [l.color, l.alpha * alpha], l.width, l.width && has('o') ? [...points, points[0]] : points);
  }
}

// Sa barbe couvre-t-elle sa bouche ? Elle s'ouvre alors autour d'elle.
const mouthInBeard = (skin) => WARDROBE.cache_bouche.includes(skin.barbe);
// Ce qu'un point d'une barbe suit du visage : tout au milieu, rien au bord du corps, qui
// se resserre vers le bas. `x` : 1 au plus large du corps.
const beardLoose = (x, y) => 1 - Math.min(1, x * x / Math.max(0.45, 1 - clamp((y - 236) / 132) ** 2));

// Les accessoires d'un instant. `when` : 'behind' (sous la flamme), 'under' (sous
// le visage) ou 'over'. `turn` dit comment la tête les emporte : voir `turnHead`.
// `side` : 1, devant seulement ; -1, dans le dos seulement ; 3, sous le menton : de dos,
// on le voit dépasser derrière la flamme. `back` et `spin` : où en
// est son demi-tour ; `solid`, si elle est en volume, où l'on voit passer les deux faces.
const HAND = 134, HAND_Z = 70; // Où est sa main gauche : de côté, et vers l'avant.
function skinParts(form, when, mood, { x = 0, y = 0, aim = 0, blink = false } = {}, { t = 0, level: voice = 0, shout: cry = 0, shock = 0, lean = 0, pose = POSES.calm, gum } = {}, back = false, spin = 0, solid = false) {
  const { skin } = form, talking = mood === 'talking', shout = talking ? cry : 0, level = talking ? clamp(voice) : 0, on = clamp(t), out = [];
  const one = oneEyed(form), facing = spin + (back ? Math.PI : 0);
  // De face, une cravate passe devant une barbe qui la cacherait.
  const above = skin.barbe && Math.cos(facing) > 0 && layersOf('barbe', skin.barbe).some((l) => l.flags.includes('i'));
  // Une barbe suit les bords du corps, une écharpe et un chapeau vont à la taille de chacun.
  const sides = skin.barbe ? flameSides(form, { t, level: voice, pose, shout: cry }, solid) : [143, 143];
  const wide = form.wide * (1 + pose.sag * 0.4), wave = (speed, more = 0) => Math.sin(t * speed + form.phase + more);
  // De dos, la barbe est devant la cravate.
  // Deux parures se peignent de la plus loin à la plus proche.
  const trims = [['parure', skin.parure], ['parure', skin.parure2]].sort((a, b) => spotOf(...a) - spotOf(...b)), beard = ['barbe', skin.barbe];
  // Un costume couvre la poitrine : vue de dos, la barbe pend devant lui, donc derrière son tissu.
  const dressed = trims.some(([slot, item]) => item && layersOf(slot, item).some((l) => l.flags.includes('z')));
  for (const [slot, item, other] of [['matiere', skin.matiere], ['tatouage', skin.tatouage], ['tatouage', skin.dos, true], ['maquillage', skin.maquillage], ...(back && when === 'behind' && !(solid && dressed) ? [...trims, beard] : [beard, ...trims]), ['lunettes', skin.lunettes], ['tete', skin.tete], ['outil', skin.outil], ['outil', skin.outil2, true]]) {
    if (!item) continue;
    let layers = layersOf(slot, item), dx = 0, dy = 0, angle = 0, about = [200, 170], size = 1, turn = slot === 'matiere' ? 'peau' : slot === 'lunettes' && solid ? 'verre' : 'ball', held = [0, 0], early = false;
    if (slot === 'tete') {
      // Un chapeau suit la tête, frémit avec la voix et saute quand on crie.
      turn = 'rigid'; dx = x * aim * 8;
      dy = pose.sag * 250 - aim * 9 - level * 5 - shout * (8 + 22 * Math.abs(Math.sin(t * 13))) - shock * 24;
      angle = lean * 0.25 + on * (0.026 * Math.sin(t * 1.7 + form.phase) + 0.03 * level * Math.sin(t * 9.4 + form.phase)) + 0.07 * shout * Math.sin(t * 21);
    } else if (slot === 'outil') {
      // Tenu par une main au bord du corps ; chaque outil a son geste.
      const [sway, swayAt, hit, hitAt, ox, oy, moveAt, orbit] = WARDROBE.gestes[item - 1], wave = (speed) => Math.sin(t * speed + form.phase + (other ? 1.9 : 0));
      turn = ''; about = [334, 318];
      angle = on * (sway * wave(swayAt) * (1 + level) + hit * Math.max(0, wave(hitAt)) ** 6 + 0.04 * level * Math.sin(t * 8)) + 0.08 * shout * Math.sin(t * 25);
      // Deux outils s'écartent un peu : on voit encore ses yeux.
      dx = 134 * (wide - 1) + (skin.outil && skin.outil2 ? 8 : 0) + on * ox * wave(moveAt / 2); dy = pose.sag * 60 - on * oy * wave(moveAt) - 10 * shout;
      if (orbit) {
        // Il tourne autour de la flamme, et passe derrière elle.
        const a = 0.5 + t * 1.1 + (other ? Math.PI : 0), near = Math.sin(a);
        dx = 200 + orbit * wide * Math.cos(a) - about[0]; dy += 262 + 62 * near - about[1];
        size = 0.72 + 0.12 * near; early = near < 0; angle = -0.35;
      }
      held = [dx, dy];
    } else if (slot === 'matiere') {
      // Elle suit le corps, qui s'affaisse quand on s'endort.
      dy = 0;
    } else {
      dx = x * aim * 16; dy = pose.sag * 150 - aim * 18 - (slot === 'lunettes' || slot === 'maquillage' ? 2 * level + 14 * shout : 4 * level + 12 * shout);
      if (slot === 'lunettes' && one && layers.some((l) => l.flags.includes('v'))) { layers = layers.filter((l) => l.flags.includes('v')).map((l) => ({ ...l, flags: l.flags.replace('m', '') })); dx += 62; size = 1.14; about = [138, 246]; }
    }
    const c = Math.cos(angle) * size, s = Math.sin(angle) * size, hair = slot === 'barbe' && skin.poil && layers.find((l) => l.flags.includes('w'));
    // Une main et son outil passent d'un côté à l'autre avec le corps : de dos, derrière lui.
    // Le second est dans l'autre main : c'est le reflet du premier.
    const orbits = slot === 'outil' && WARDROBE.gestes[item - 1][7] > 0, reflected = slot === 'outil' && other && !orbits, grip = orbits ? '' : other ? 'other' : 'tool';
    const hand = (deep) => (deep * Math.cos(facing) - (reflected ? -HAND : HAND) * Math.sin(facing) < 0 ? 'behind' : 'over'), across = ([a, b]) => [reflected ? 400 - a : a, b];
    if (slot === 'outil' && when === (orbits ? (early ? 'behind' : 'over') : hand(WARDROBE.images[item - 1][0].includes('b') ? -HAND_Z : HAND_Z))) out.push(toolImage(item, t, grip, ([a, b]) => {
      a -= about[0]; b -= about[1];
      return across([about[0] + a * c - b * s + dx, about[1] + a * s + b * c + dy]);
    }));
    for (const drawn of layers) {
      const has = (f) => drawn.flags.includes(f), { axe } = drawn, kind = axe ? axe[0] : -1;
      // En volume, un vrai volume remplace ce dessin, ou `flamme.glsl` le fait lui-même.
      if (solid && has('3')) continue;
      // Un tatouage est sur le visage ou dans le dos, jamais des deux côtés à la fois.
      if (slot === 'tatouage' && has(other ? 'f' : 'q')) continue;
      const far = (slot === 'barbe' || has('i')) && (has('b') || (back && when === 'behind'));
      const shaped = solid && (slot === 'lunettes' || slot === 'barbe' || (kind === 0 && !axe[4]) || kind === 6), time = shaped && when === 'behind' ? 'behind' : far && !has('b') ? 'behind' : slot === 'outil' && !orbits ? hand(HAND_Z) : early || (has('b') && !(back && has('k')) && !(above && has('i'))) ? 'behind' : has('u') || ['matiere', 'tatouage', 'maquillage'].includes(slot) ? 'under' : 'over';
      // Un costume dépasse sous la tête, et tourne avec le corps.
      const fixed = has('s') && slot !== 'outil', suit = has('z'), hold = slot === 'outil' ? grip : fixed ? (has('k') ? 'back' : suit ? 'suit' : 'neck')  : slot === 'barbe' || (solid && kind === 6) ? 'beard' : turn, skinned = solid && (shaped || kind === 5 || hold === 'ball' || hold === 'peau');
      // Pendant un demi-tour, ce qui est devant glisse hors de vue pendant que le dos arrive.
      if (time !== when || (!far && !skinned && has(back ? 'f' : 'q') && !(solid && spin && (!has('b') || suit) && !has('k')))) continue;
      const broad = has('k') ? 1 + (wide - 1) * 0.4 : fixed || slot === 'tete' || slot === 'matiere' || slot === 'tatouage' ? wide : 1; // Des ailes ne grandissent qu'un peu.
      // Une aile bat, une étoile flotte et scintille : voir `gen-accessoires.py`.
      const flap = has('a') ? 1 + on * (0.13 * Math.sin(t * 2.6 + form.phase) + 0.06 * level * Math.sin(t * 9)) : 1, hover = has('d') ? on * 6 * Math.sin(t * 1.7 + form.phase) : 0;
      // Une couche vive ne se calcule que là où elle se peint.
      const eyes = has('y'), peers = has('p'), still = has('h'), spun = has('t'), cosW = Math.cos(t * 1.3), sinW = Math.sin(t * 1.3);
      for (const l of vivid(drawn, t, form.phase, level)) {
        // Une bulle monte et s'efface ; un disque tourne à plat, vu de biais.
        const [first] = l.points, climb = has('r') ? (t * 0.32 + first[0] * 0.137 + first[1] * 0.071) % 1 : 0, rise = on * climb * 64;
        const alpha = l.alpha * (has('c') ? 1 - on * 0.35 * (1 + Math.sin(t * 3.1 + first[0])) : 1) * (has('r') ? mixed(1, Math.sin(climb * Math.PI), on) : 1) * (has('n') ? 1 - 0.75 * shout : 1);
        const middle = slot === 'outil' ? about[0] : 200, squash = 1 - 1.375 * pose.sag, spark = has('e') ? flash(l.points, t) : 1, drop = has('j') ? 16 * shout : 0;
        if (spark < 0.02) continue;
        // Le Cyclope ne maquille qu'un œil, au milieu ; ses joues et son front, comme les autres.
        const lone = slot === 'maquillage' && one && has('v');
        const put = ([p, q]) => {
          if (lone) return [200 + (p - 138) * 1.14 + dx, 246 + (q - 246) * 1.14 + dy];
          let a = middle + (p - middle) * (slot === 'barbe' ? sides[p < 200 ? 0 : 1] / 143 : broad * flap), b = q + hover - rise;
          // Des yeux dessinés sur des lunettes regardent, clignent et dorment.
          if (eyes) b = 248 + (b - 248) * (blink ? 0.12 : 1 - 0.92 * clamp((pose.sag - 0.04) / 0.09));
          if (peers) { a += x * 8; b += y * 6; }
          if (fixed) return [a, b + drop];
          // Une barbe pend du menton : le bas se balance, et ne quitte pas le sol.
          // Son milieu suit le visage ; ses bords restent sur ceux du corps.
          if (slot === 'barbe') { const near = beardLoose((p - 200) / 143, q); return [a + dx * near + on * Math.max(0, b - 300) * 0.05 * wave(1.7) * (1 + level), b + (pose.sag * 150 + (dy - pose.sag * 150) * near) * clamp((380 - b) / 60), near]; }
          if (slot === 'matiere') return [a, FLAME_BASE - (FLAME_BASE - b) * squash];
          // Un tatouage est dans la peau : il s'affaisse avec le corps, et son milieu suit le visage.
          if (slot === 'tatouage') { const near = beardLoose((p - 200) / 143, q); return [a + dx * near, FLAME_BASE - (FLAME_BASE - b) * squash + (dy - pose.sag * 150) * near]; }
          if (still) return [a + held[0], b + held[1]];
          a -= about[0]; b -= about[1];
          if (spun) [a, b] = [a * cosW - b * sinW, (a * sinW + b * cosW) * 0.5];
          return [about[0] + a * c - b * s + dx, about[1] + a * s + b * c + dy];
        };
        const side = far ? 3 : has('b') && !suit ? (has('q') ? 2 : 0) : has('f') ? 1 : has('q') ? -1 : 0, seen = skinned ? 1 : far && !has('b') ? clamp(-3 * Math.cos(facing)) : Math.abs(side) === 1 && !has('k') ? clamp((1 + side * Math.cos(facing)) * 3) : 1; // Il s'efface en passant de l'autre côté.
        // Un petit motif qui se déplace emmène le point qui le tient.
        const [heart] = l.motif ? alive({ life: l.life, points: [l.motif] }, t, form.phase, level) : [];
        const add = (points, twin) => out.push({ twin, fire: !!drawn.vif, color: hair && has('w') ? hairInk(l.color, hair.color, skin.poil) : l.color, alpha: alpha * seen, width: l.width, glow: has('l'), cut: has('x') || ['matiere', 'tatouage', 'maquillage'].includes(slot), axe: solid && axe, motif: heart && put(twin ? [400 - heart[0], heart[1]] : heart), lens: has('v'), span: solid && hold === 'beard' && [Math.min(...points.map((p) => p[0])), Math.max(...points.map((p) => p[0]))], centre: slot === 'tete' && solid && axisOf(item), hair: suit || (slot === 'barbe' && has('w')), closed: !l.width || has('o'), side, turn: hold, points: points.map(put).map(slot === 'outil' ? across : (p) => p) });
        let points = alive(l, t, form.phase, level);
        if (has('e')) points = flashed(points, spark);
        add(points);
        if (has('m') && !lone) add(points.map(([a, b]) => [400 - a, b]), true);
      }
    }
  }
  if (solid && when !== 'under') out.push(...solidParts(form, when, mood, { x, y, aim, blink }, { t, level: voice, shout: cry, shock, lean, pose, gum }, facing));
  return out;
}
// --- Le chewing-gum ---------------------------------------------------------------------
// Une bulle rose qui éclate dès qu'on parle, puis se regonfle une fois le silence revenu.
// Mêmes règles que `gum.rs` de l'application.
const GUM_POP = 0.75, GUM_REST = 0.9, GUM_BLOW = 2.4;
// Où en est celle de quelqu'un : sa taille, depuis quand elle éclate (rien : elle tient), et
// depuis quand il se tait. Sans suivi, elle est entière, et absente d'une bouche qui parle.
const newGum = () => ({ size: 1, burst: null, quiet: 0 });
function chewGum(gum, talking, dt) {
  gum.quiet = talking ? 0 : gum.quiet + dt;
  if (gum.burst !== null) {
    gum.burst += dt;
    if (gum.burst >= GUM_POP) Object.assign(gum, { burst: null, size: 0 });
  } else if (talking) { if (gum.size > 0.25) gum.burst = 0; else gum.size = 0; }
  else if (gum.size < 1 && gum.quiet > GUM_REST) gum.size = Math.min(1, gum.size + dt / GUM_BLOW);
}
// Celle d'une flamme que rien d'autre ne suit d'une image à l'autre : au poker, en grand.
const GUMS = new Map();
function gumAt(id, talking) {
  const now = performance.now() / 1000;
  let gum = GUMS.get(id);
  if (!gum || now - gum.seen > 1) {
    for (const [other, { seen }] of GUMS) if (now - seen > 1) GUMS.delete(other);
    GUMS.set(id, gum = { ...newGum(), seen: now });
  }
  chewGum(gum, talking, now - gum.seen); gum.seen = now;
  return gum;
}
// Ses formes, du fond vers l'avant : points, couleur, opacité, et épaisseur d'un trait. `lip` :
// où elle tient aux lèvres ; `middle` et `full` : son milieu et son rayon, bien gonflée.
function gumShapes(lip, middle, full, gum, talking, t) {
  const { size, burst } = gum || newGum(), out = [], on = clamp(t);
  const add = (points, color, alpha = 1, width = 0) => out.push([points, color, alpha, width]);
  const round = (n, x, y, far) => Array.from({ length: n }, (_, i) => { const a = i / n * TAU, [p, q] = far(a, i); return [x + Math.cos(a) * p, y + Math.sin(a) * q]; });
  if (burst === null && (talking || size < 0.02)) return out;
  // Elle grossit par bouffées.
  const puff = size >= 1 ? 1 : clamp(size + 0.035 * Math.sin(size * 5 * TAU)), grown = Math.sqrt(puff), swell = burst === null ? 1 : 1 + 2.4 * Math.min(burst, 0.05);
  const r = full * (0.16 + 0.84 * grown) * swell, x = lip[0] + (middle[0] - lip[0]) * grown, y = lip[1] + (middle[1] - lip[1]) * grown;
  if (burst === null || burst < 0.05) {
    // La gomme plissée qui la tient aux lèvres.
    const dx = x - lip[0], dy = y - lip[1], far = Math.hypot(dx, dy) || 1, [u, v] = [-dy / far, dx / far], neck = Math.min(10, r * 0.55), wide = r * 0.72;
    add([[lip[0] + u * neck, lip[1] + v * neck], [x + u * wide, y + v * wide], [x - u * wide, y - v * wide], [lip[0] - u * neck, lip[1] - v * neck]], '#d9487f');
    add(round(16, lip[0], lip[1], () => [neck * 1.25, neck * 0.72]), '#d9487f');
    for (const k of [-0.5, 0, 0.5]) add([[lip[0] + u * neck * k, lip[1] + v * neck * k], [x + u * wide * k, y + v * wide * k]], '#ffa3c8', 0.8, 1.6);
    // Une membrane molle : son bord est épais et foncé, son milieu, fin, laisse passer le jour.
    const soft = on * 0.022, w = 1 + soft * Math.sin(t * 2.3), h = 1 - soft * Math.sin(t * 2.3 + 0.5), disc = (k, a, b) => round(36, x + a * r, y + b * r, () => [r * k * w, r * k * h]);
    add(disc(1, 0, 0), '#e0558f');
    for (let i = 0; i < 9; i++) { const k = i / 8; add(disc(0.955 - 0.6 * k, -0.17 * k, -0.19 * k), blend('#f277a8', '#ffb9d5', k)); }
    // Le jour qui la traverse, en bas ; puis ses reflets, doux comme sur de la gomme.
    const band = (from, to, far, thick) => { const arc = (q) => Array.from({ length: 11 }, (_, i) => { const k = i / 10, a = (from + (to - from) * k) * RAD, z = far + q * thick * Math.sin(k * Math.PI); return [x + Math.cos(a) * r * z * w, y + Math.sin(a) * r * z * h]; }); return [...arc(1), ...arc(-1).reverse()]; };
    add(band(8, 92, 0.79, 0.09), '#ffd0e2', 0.45);
    add(band(182, 286, 0.6, 0.2), '#ffe3ee', 0.45); add(band(204, 256, 0.64, 0.08), '#ffffff', 0.85);
    // Les plis de la gomme étirée, du côté des lèvres.
    const to = Math.atan2(-dy, -dx);
    for (const [turn, deep] of [[-0.62, 0.84], [-0.3, 0.76], [0.02, 0.8], [0.34, 0.74], [0.66, 0.85]]) add([0.97, (0.97 + deep) / 2, deep].map((q, i) => [x + Math.cos(to + turn * (1 - 0.08 * i)) * r * q, y + Math.sin(to + turn * (1 - 0.08 * i)) * r * q]), '#d9487f', 0.55, 1.8);
    return out;
  }
  const k = clamp((burst - 0.05) / (GUM_POP - 0.05)), chance = (i, n) => { const v = Math.sin(i * 12.9898 + n * 78.233) * 43758.5453; return v - Math.floor(v); };
  // La peau déchirée : elle claque autour de la bouche, pend, puis rentre entre les lèvres.
  const back = clamp((k - 0.28) / 0.72), hung = (1 - back) ** 1.5, sx = lip[0] + (x - lip[0]) * hung, sy = lip[1] + (y - lip[1]) * hung;
  const skin = (q) => round(56, sx, sy, (a) => { const z = r * q * (0.05 + 0.95 * hung) * (1 + 0.2 * Math.cos(a * 7 + 0.9 * Math.sin(a * 2)) + 0.13 * Math.sin(a * 4 + 1) + 0.07 * Math.sin(a * 3)); return [z * 1.08, z * (Math.sin(a) > 0 ? 1 + 0.3 * k : 0.85)]; });
  add(skin(1), '#d9487f'); add(skin(0.91), '#ff8fbb'); add(skin(0.55), '#ffb3d1', 0.7);
  // Ses lambeaux volent et retombent ; un éclat s'ouvre autour.
  const time = burst - 0.05;
  for (let i = 0; i < 12; i++) {
    const a = (i + 0.7 * chance(i, 1)) / 12 * TAU, speed = r * (2.9 + 2.4 * chance(i, 2)), left = 1 - k ** 2, big = r * (0.09 + 0.1 * chance(i, 4)) * left;
    const vx = Math.cos(a) * speed, vy = Math.sin(a) * speed - r, px = x + Math.cos(a) * r * 0.8 + vx * time * (1 - 0.35 * k), py = y + Math.sin(a) * r * 0.8 + vy * time * (1 - 0.35 * k) + r * 5 * time * time;
    const way = Math.atan2(vy + r * 10 * time, vx), c = Math.cos(way), s = Math.sin(way), drop = (q) => round(12, 0, 0, () => [big * q * (1.7 - 0.7 * k), big * q]).map(([p, e]) => [px + p * c - e * s, py + p * s + e * c]);
    if (big > 0.3) { add(drop(1), '#d9487f'); add(drop(0.72), i % 3 ? '#ff8fbb' : '#ffc4dc'); }
  }
  const snap = clamp(time / 0.24);
  if (snap < 1) for (let i = 0; i < 10; i++) { const a = (i + 0.5) / 10 * TAU, from = r * (1.2 + 0.75 * snap), to = r * (1.42 + 0.95 * snap ** 0.6); add([[x + Math.cos(a) * from, y + Math.sin(a) * from], [x + Math.cos(a) * to, y + Math.sin(a) * to]], '#fff0f7', 1 - snap, 3.2 * (1 - 0.6 * snap)); }
  return out;
}
// La bulle d'une bouche du catalogue, si c'en est une : ses lèvres, son milieu, son rayon.
const gumOf = (item) => WARDROBE.solides.bouche[item]?.find(([kind]) => kind === 'gomme')?.[4];
// --- Les objets en volume ---------------------------------------------------------------
// Une pipe, une sucette, une corne : des tubes, des boules et des plaques, coupés en facettes
// que la lumière nuance une à une. `solides`, dans le catalogue, les décrit (voir `gen-accessoires.py`).
const minus = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], crossed = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit3 = (a) => { const d = Math.hypot(...a) || 1; return a.map((v) => v / d); }, dot3 = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const FACETS = new Map();
// Des anneaux qui se suivent, et le côté où regarde leur dehors.
function strung(rings, out) {
  const n = rings[0].length;
  for (let i = 0; i + 1 < rings.length; i++) for (let j = 0; j < n; j++) {
    const k = (j + 1) % n;
    out.push([rings[i][j], rings[i][k], rings[i + 1][k], rings[i + 1][j]]);
  }
}
function facetsOf(slot, item) {
  const id = slot + item;
  if (FACETS.has(id)) return FACETS.get(id);
  const made = (WARDROBE.solides[slot]?.[item] || []).map(([kind, flags, color, gloss, d, life]) => {
    // Plus c'est gros, plus il faut de facettes pour paraître rond.
    const big = kind === 'boule' ? Math.max(d[3], d[4], d[5]) : kind === 'tube' ? Math.max(...d.filter((_, i) => i % 4 === 3)) : kind === 'tour' ? Math.max(...d.slice(6).filter((_, i) => i % 2)) : 0, AROUND = big < 5 ? 8 : big < 14 ? 14 : big < 40 ? 22 : 32;
    const faces = [], ring = (c, u, v, r) => Array.from({ length: AROUND }, (_, j) => { const a = j / AROUND * TAU, p = Math.cos(a) * r, q = Math.sin(a) * r; return [c[0] + u[0] * p + v[0] * q, c[1] + u[1] * p + v[1] * q, c[2] + u[2] * p + v[2] * q]; });
    if (kind === 'tube') {
      // Un tube : des centres et leur rayon.
      const at = []; for (let i = 0; i < d.length; i += 4) at.push(d.slice(i, i + 4));
      const way = (i) => unit3(minus(at[Math.min(at.length - 1, i + 1)], at[Math.max(0, i - 1)]));
      let w = way(0), u = unit3(crossed(w, Math.abs(w[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0]));
      const rings = at.map((p, i) => { w = way(i); const k = dot3(u, w); u = unit3(u.map((q, j) => q - w[j] * k)); return ring(p, u, crossed(w, u), p[3]); });
      strung(rings, faces);
      if (!flags.includes('o')) faces.push([...rings[0]].reverse(), rings[rings.length - 1]);
    } else if (kind === 'tour') {
      // Un profil qui tourne autour d'un axe : un départ, une direction, puis hauteur et rayon.
      const [x, y, z, ...rest] = d, w = unit3(rest.slice(0, 3)), u = unit3(crossed(w, Math.abs(w[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0])), v = crossed(w, u), rings = [];
      for (let i = 3; i < rest.length; i += 2) rings.push(ring([x + w[0] * rest[i], y + w[1] * rest[i], z + w[2] * rest[i]], u, v, rest[i + 1]));
      strung(rings, faces);
    } else if (kind === 'boule') {
      const [x, y, z, a, b, c, turn] = d, co = Math.cos(turn * RAD), si = Math.sin(turn * RAD), rows = AROUND / 2, rings = Array.from({ length: rows + 1 }, (_, i) => { const e = Math.PI * i / rows; return Array.from({ length: AROUND }, (_, j) => { const h = j / AROUND * TAU, p = Math.sin(e) * Math.cos(h) * a, q = Math.sin(e) * Math.sin(h) * b; return [x + p * co - q * si, y + p * si + q * co, z - Math.cos(e) * c]; }); });
      strung(rings, faces);
    } else if (kind === 'plaque') {
      // Un contour épais, entre deux profondeurs.
      const [far, near, ...line] = d, front = []; for (let i = 0; i < line.length; i += 2) front.push([line[i], line[i + 1], near]);
      const rear = front.map(([a, b]) => [a, b, far]), n = front.length, area = front.reduce((s, [a, b], i) => s + a * front[(i + 1) % n][1] - front[(i + 1) % n][0] * b, 0);
      if (area < 0) { front.reverse(); rear.reverse(); }
      faces.push(front, [...rear].reverse());
      for (let i = 0; i < n; i++) { const k = (i + 1) % n; faces.push([front[i], rear[i], rear[k], front[k]]); }
    }
    // Le sens de chaque facette : son dehors.
    const own = faces.map((points) => { let n = [0, 0, 0]; for (let i = 0; i < points.length; i++) { const a = points[i], b = points[(i + 1) % points.length]; n = [n[0] + (a[1] - b[1]) * (a[2] + b[2]), n[1] + (a[2] - b[2]) * (a[0] + b[0]), n[2] + (a[0] - b[0]) * (a[1] + b[1])]; } return { points, normal: unit3(n), tiny: Math.hypot(...n) < 1e-3 }; }).filter((f) => !f.tiny);
    return { kind, flags, color, gloss, d, life, faces: own };
  });
  FACETS.set(id, made);
  return made;
}
// Du feu ou de l'eau qui jaillit d'une bouche, calculé à chaque image : voir `JETS` dans
// `gen-accessoires.py`, et `jets.rs`. `put` place un point, avec sa profondeur ; `voice` pousse le jet.
// Rend des formes pleines, de la première à la dernière peinte.
function jets(item, t, voice, put) {
  const out = [], show = (color, alpha, points) => out.push({ color, alpha, points });
  for (const [kind, inks, d] of WARDROBE.jets[item] || []) (kind === 'nappe' ? pourSheet : grains)(inks, d, Math.max(0, t), voice, put, show);
  return out;
}
const along = (d, i, s) => { const a = (1 - s) * (1 - s), b = 2 * s * (1 - s), c = s * s; return [a * d[i] + b * d[i + 3] + c * d[i + 6], a * d[i + 1] + b * d[i + 4] + c * d[i + 7], a * d[i + 2] + b * d[i + 5] + c * d[i + 8]]; };
// Le tour d'une goutte : une petite se contente de moins de points.
const DROPS = [10, 18].map((n) => Array.from({ length: n }, (_, i) => [Math.cos(i / n * 2 * Math.PI), Math.sin(i / n * 2 * Math.PI)]));
const loose = (seed, by) => seed * by % 1; // Un hasard régulier, le même partout.
function grains(inks, d, t, voice, put, show) {
  const [n, life] = d, [r0, r1, peak, r2, near, far, rise, point, rush, reach, grow, puff, puffs, swirl, shape, single, fade] = d.slice(11);
  const all = Array.from({ length: n }, (_, i) => {
    const turn = t / life + i / n, age = turn % 1, seed = (i + Math.floor(turn) * n) % 997, [a, b, c] = [loose(seed, 0.618034), loose(seed, 0.754878), loose(seed, 0.56984)];
    const at = (s, tight) => {
      const p = along(d, 2, s), away = mixed(near, far, s) * (2 * a - 1) * tight * (1 + reach * voice), up = mixed(near, far, s) * (2 * c - 1) * tight * rise, go = 1 + reach * voice * s;
      return [d[2] + (p[0] - d[2]) * go + away, d[3] + (p[1] - d[3]) * go + up + swirl * s * Math.sin(s * 8 - t * 6 + b * TAU), p[2] + up];
    };
    const k = age < peak ? age / peak : (age - peak) / (1 - peak), soft = k * k * (3 - 2 * k), size = (age < peak ? mixed(r0, r1, soft) : mixed(r1, r2, k)) * (1 + grow * voice) * (0.75 + 0.5 * b) * (1 - puff * (0.5 + 0.5 * Math.sin((t - age * life) * puffs)));
    const s = age ** rush, from = at(s, 1), to = at(s + 0.04, 1), p = put(from), q = put(to), flat = Math.hypot(q[0] - p[0], q[1] - p[1]), long = Math.hypot(...minus(to, from)) || 1;
    const aim = Math.atan2(q[1] - p[1], q[0] - p[0]) + (point < 0 ? Math.PI : 0);
    return { age, seed, spot: (tight) => put(at(s, tight)), size, aim: shape ? a + t : aim, stretch: Math.abs(point) * Math.min(1, age * 3) * Math.min(1, flat / long) };
  });
  const one = ([color, part, until, alpha], { age, spot, size, aim, stretch }) => {
    // Une encre s'éteint en rapetissant.
    const r = size * part * clamp((until - age) * 6);
    if (r < 0.7) return;
    const p = spot(Math.min(1, part)), c = Math.cos(aim), s = Math.sin(aim), slim = 1 - 0.5 * Math.min(1, stretch);
    const corner = shape ? (_, i) => { const e = i / 8 * TAU + c * 0.3, q = i % 2 ? r * 0.26 : r; return [p[0] + Math.cos(e) * q, p[1] + Math.sin(e) * q]; }
      : ([cos, sin]) => { const ahead = Math.max(0, cos), x = cos * r * (1 + stretch * ahead * ahead), y = sin * r * (1 - (1 - slim) * ahead); return [p[0] + x * c - y * s, p[1] + x * s + y * c]; };
    show(color, alpha * (fade ? 1 - age * age : 1), shape ? Array.from({ length: 8 }, corner) : DROPS[r < 7 ? 0 : 1].map(corner));
  };
  if (single) for (const g of all) one(inks[g.seed % inks.length], g); else for (const ink of inks) for (const g of all) one(ink, g);
}
function pourSheet([[rim], ...inks], d, t, voice, put, show) {
  const [top, low, wave, quick, bulge, grow, runs, long, life] = d.slice(9), n = inks.length, ROWS = 12;
  const at = (j, s, more = 0) => {
    const k = 2 * j / n - 1, p = along(d, 0, s), half = (mixed(top, low, s * s) + more) * (1 + grow * voice * (0.4 + 0.6 * s));
    return put([p[0] + k * half + wave * s * Math.sin(s * 7 - t * quick + j * 0.9), p[1], p[2] + bulge * (1 - k * k)]);
  };
  // D'un bord à l'autre, entre deux hauteurs.
  const strip = (from, to, a, b, more) => { const side = (j, back) => Array.from({ length: ROWS + 1 }, (_, i) => { const k = (back ? ROWS - i : i) / ROWS; return at(j(k), mixed(a, b, k), more); }); return [...side(from, false), ...side(to, true)]; };
  show(rim, 1, strip(() => 0, () => n, 0, 1, 2.6));
  // Chaque bande passe un peu sous la suivante : aucun joint ne s'ouvre.
  inks.forEach(([color], j) => show(color, 1, strip(() => j, () => Math.min(n, j + 1.3), 0, 1)));
  inks.forEach(([, shine], j) => {
    for (let i = 0; i < runs; i++) {
      const turn = t / life + loose(j * 5 + i * 3 + 1, 0.618034) + i / runs, head = turn % 1 * (1 + long), a = Math.max(0, head - long) ** 1.4, b = Math.min(1, head) ** 1.4, mid = j + 0.5, thin = (k) => 0.24 * Math.sin(Math.PI * clamp(k * 0.92 + 0.04));
      show(shine, 0.9, strip((k) => mid - thin(k), (k) => mid + thin(k), a, b));
    }
  });
}
const SHINE = unit3([-0.45, -0.75, 0.55]), GLINT = unit3([SHINE[0], SHINE[1], SHINE[2] + 1]);
function solidParts(form, when, mood, gaze, now, facing) {
  const { skin } = form, { t = 0, level = 0, shout = 0, pose = POSES.calm, shock = 0, gum } = now, talking = mood === 'talking', loud = talking ? level : 0, cry = talking ? shout : 0, all = [];
  const drawn = skin.bouche - 13, list = [['bouche', drawn], ['tete', skin.tete], ['parure', skin.parure], ['parure', skin.parure2]].filter(([slot, item]) => item > 0 && (WARDROBE.solides[slot]?.[item] || (slot === 'bouche' && WARDROBE.jets[item])));
  if (!list.length) return [];
  const [look, pitch] = turned(gaze).map((v) => v * Math.max(0, Math.cos(facing))), { roof, wide } = flameCurves(form, now).bones, tall = FLAME_BASE - roof, middle = roof + tall * 0.4917, body = () => skinOn(form, middle, wide, tall * (form.locks.length > 1 ? 0.44 : 0.5) / FLAME_BODY);
  for (const [slot, item] of list) {
    let ox = 0, oy = 0, oz = 0, turn = facing + look, closed = true;
    if (slot === 'bouche') {
      const spot = flameFace(form, mood, gaze, now).mouth;
      if (!spot || mood === 'away') continue;
      [ox, oy, closed] = spot;
      const near = Math.sqrt(Math.max(0.05, 1 - ((oy - middle) / 150) ** 2));
      oy += near * Math.sin(pitch) * 150; ox -= FLAME_X;
      oz = (mouthInBeard(skin) ? beardDepth(body(), middle, wide)(ox / FLAME_BODY, oy, FLAME_X + ox) : body().face(FLAME_X + ox, oy)) * FLAME_BODY;
    } else if (slot === 'tete') {
      const aim = gaze.aim || 0;
      oy = pose.sag * 250 - aim * 9 - loud * 5 - cry * (8 + 22 * Math.abs(Math.sin(t * 13))) - shock * 24; ox = (gaze.x || 0) * aim * 8;
    } else turn = facing;
    const c = Math.cos(turn), s = Math.sin(turn), spin = ([x, y, z]) => [x * c + z * s, y, z * c - x * s];
    if (slot === 'bouche') {
      // Un jet passe d'un bloc devant ou derrière : on n'en coupe pas le feu en deux.
      const [, , front] = spin([ox, 0, oz + 40]);
      if (front < 0 === (when === 'behind')) for (const p of jets(item, t, loud + cry, (q) => { const p = spin([ox + q[0], oy + q[1], oz + q[2]]); return [FLAME_X + p[0], p[1], p[2]]; })) all.push([front, { ...p, width: 0, glow: true, hair: true, closed: true, side: 0, turn: '' }]);
    }
    for (const { kind, flags, color, gloss, d, life, faces } of facetsOf(slot, item)) {
      if ((flags.includes('r') && !closed) || (flags.includes('g') && closed)) continue;
      const drop = flags.includes('j') && !closed ? 12 : 0, glow = flags.includes('l'), dip = flags.includes('p') ? 0.3 : 0, big = slot === 'bouche' ? 1 : wide;
      const [px, py, swing, speed, late, swell, round, dx, dy] = life || [0, 0, 0, 0, 0, 0, 0, 0, 0], wave = clamp(t) * Math.sin(t * speed + late), co = Math.cos(swing * wave), si = Math.sin(swing * wave), size = 1 + swell * wave;
      // Un tour complet, sans fin, autour de la verticale de son milieu : un globe, une lune.
      const cr = Math.cos(round * t), sr = Math.sin(round * t);
      const put = ([u, y, w]) => { const x = px + (u - px) * cr + w * sr, z = w * cr - (u - px) * sr, a = (x - px) * size, b = (y - py) * size, p = spin([ox + (px + a * co - b * si + dx * wave) * (slot === 'bouche' ? 1 : big), oy + py + a * si + b * co + dy * wave + drop, oz + z * (slot === 'bouche' ? size : big)]); return [FLAME_X + p[0], p[1] + p[2] * dip, p[2]]; };
      const push = (points, z, ink, alpha, more) => { if (z < 0 === (when === 'behind')) all.push([z, { color: ink, alpha, width: 0, glow, hair: true, closed: true, side: 0, turn: '', points, ...more }]); };
      if (kind === 'bulle') {
        // Une bulle se voit toujours de face : un voile, un liseré, un reflet.
        const [x, y, z] = put(d), r = d[3], disc = (a, b, q) => Array.from({ length: 20 }, (_, i) => [a + Math.cos(i / 20 * TAU) * q, b + Math.sin(i / 20 * TAU) * q]);
        push(disc(x, y, r), z, color, 0.35); push(disc(x, y, r), z + 0.01, '#e6f8ff', 0.9, { width: 1.8 }); push(disc(x - r * 0.35, y - r * 0.4, r * 0.26), z + 0.02, '#ffffff', 0.95); push(disc(x + r * 0.4, y + r * 0.42, r * 0.12), z + 0.02, '#ffffff', 0.6);
        continue;
      }
      if (kind === 'gomme') {
        const lip = put(d), middle = put(d.slice(3));
        gumShapes(lip, middle, d[6], gum, talking, t).forEach(([points, ink, alpha, width], i) => push(points, middle[2] + i * 0.01, ink, alpha, { width, closed: !width }));
        continue;
      }
      if (kind === 'trait') {
        // Un trait posé sur une boule : on n'en voit que ce qui est de ce côté.
        const [width, cx, cy, cz, ...line] = d, [, , far] = put([cx, cy, cz]);
        let run = [];
        const end = () => { if (run.length > 1) { const z = Math.max(...run.map((p) => p[2])); push(run, z + 6, color, 1, { width, closed: false }); } run = []; };
        for (let i = 0; i < line.length; i += 3) { const p = put(line.slice(i, i + 3)); if (p[2] >= far) run.push(p); else end(); }
        end();
        continue;
      }
      for (const { points, normal } of faces) {
        const nx = normal[0] * cr + normal[2] * sr, a = [nx * co - normal[1] * si, nx * si + normal[1] * co, normal[2] * cr - normal[0] * sr], n = spin(a);
        if (n[2] - n[1] * dip <= 0) continue;
        const on = points.map(put), z = on.reduce((v, p) => v + p[2], 0) / on.length;
        if (z < 0 !== (when === 'behind')) continue;
        const lit = 0.56 + 0.56 * Math.max(0, dot3(n, SHINE)) + 0.1 * (1 - n[2]), shiny = Math.max(0, dot3(n, GLINT)) ** 26 * gloss;
        let ink = color;
        if (!glow) { ink = lit < 1 ? blend('#000000', color, lit) : blend(color, '#ffffff', (lit - 1) * 1.2); if (shiny > 0.01) ink = blend(ink, '#ffffff', shiny); }
        push(on, z, ink, 1, { seam: true });
      }
    }
  }
  return all.sort((a, b) => a[0] - b[0]).map(([, part]) => part);
}

// Le milieu d'un chapeau qui penche, à chaque hauteur ; rien s'il est droit.
function axisOf(item) {
  const row = WARDROBE.milieux[item - 1];
  if (!row.length) return null;
  const [top, step, ...at] = row;
  return (y) => { const k = clamp((y - top) / step, 0, at.length - 1.001), i = Math.floor(k); return mixed(at[i], at[i + 1], k - i); };
}
// Les outils : des images en 3D rendues d'avance, en boucle (voir `gen-outils.py`).
// Celles d'un outil n'arrivent que s'il est porté et bouge ; toutes les premières,
// en petit, sont sur une même planche.
const TOOLS = new Map();
function toolSheet(name) {
  let img = TOOLS.get(name);
  if (!img) {
    img = new Image();
    img.src = `outils/${name}.webp`;
    img.onload = () => { lobby.stale = true; };
    TOOLS.set(name, img);
    // Une dizaine d'outils gardés, pas plus.
    if (TOOLS.size > 11) TOOLS.delete([...TOOLS.keys()].find((k) => k !== 'repos'));
  }
  return img;
}
function toolImage(n, t, turn, put) {
  const [flags, [x, y, w, h], [, frames, rate]] = WARDROBE.images[n - 1], points = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(put);
  return { image: n, frame: (Math.max(0, t) * rate) % frames, still: t <= 0, color: '#ffffff', alpha: 1, glow: flags.includes('l'), turn, points };
}
// Une image posée sur un parallélogramme : trois de ses coins suffisent.
const tinted = document.createElement('canvas');
function paintImage(g, { image: n, frame, still, points: [a, b, , d] }, ink, open) {
  const [, , [cols, frames], [x, y, w, h]] = WARDROBE.images[n - 1], whole = !still && toolSheet(n), moving = whole && whole.complete && whole.naturalWidth > 0, img = moving ? whole : toolSheet('repos');
  if (!img.complete || !img.naturalWidth) return;
  const W = moving ? whole.naturalWidth / cols : w, H = moving ? whole.naturalHeight * cols / frames : h, from = Math.floor(frame), k = frame - from;
  g.save();
  g.transform((b[0] - a[0]) / W, (b[1] - a[1]) / W, (d[0] - a[0]) / H, (d[1] - a[1]) / H, a[0], a[1]);
  const put = (i, alpha) => {
    const X = moving ? i % cols * W : x, Y = moving ? Math.floor(i / cols) * H : y;
    g.globalAlpha = open * alpha;
    if (ink === '#ffffff') { g.drawImage(img, X, Y, W, H, 0, 0, W, H); return; }
    // La lumière du lieu teinte l'image, sur une toile à part.
    const c = tinted.getContext('2d');
    if (tinted.width < W || tinted.height < H) { tinted.width = Math.max(tinted.width, W); tinted.height = Math.max(tinted.height, H); }
    c.globalCompositeOperation = 'copy'; c.drawImage(img, X, Y, W, H, 0, 0, W, H);
    c.globalCompositeOperation = 'source-atop'; c.globalAlpha = 1; c.fillStyle = ink; c.globalCompositeOperation = 'multiply'; c.fillRect(0, 0, W, H);
    c.globalCompositeOperation = 'destination-in'; c.drawImage(img, X, Y, W, H, 0, 0, W, H);
    g.drawImage(tinted, 0, 0, W, H, 0, 0, W, H);
  };
  // Une image se fond dans la suivante : la boucle reste douce.
  put(from, moving ? 1 - k ** 4 : 1);
  if (moving && k > 0.02) put((from + 1) % frames, k);
  g.restore();
}

// Un verre opaque cache les yeux : tous les deux, ou le gauche. Le Cyclope garde le
// sien sous un verre clair.
const eyesHidden = (skin) => [WARDROBE.cache.includes(skin.lunettes) || WARDROBE.cache_gauche.includes(skin.lunettes), WARDROBE.cache.includes(skin.lunettes)];
function eyeHidden(skin) {
  const glass = skin.lunettes && layersOf('lunettes', skin.lunettes).find((l) => l.flags.includes('v') && !l.width);
  return !!skin.lunettes && !(glass && glass.alpha < 0.3);
}
const partPath = ({ points, closed }) => 'M' + points.map(([a, b]) => `${a.toFixed(1)} ${b.toFixed(1)}`).join('L') + (closed ? 'z' : '');
const partsSvg = (parts, color) => parts.map((p) => {
  if (p.image) {
    const [x, y, w, h] = WARDROBE.images[p.image - 1][3], [W, H] = WARDROBE.repos, [a, b, , d] = p.points, m = [(b[0] - a[0]) / w, (b[1] - a[1]) / w, (d[0] - a[0]) / h, (d[1] - a[1]) / h, a[0], a[1]];
    // Le style en ligne : la page donne sa taille à tout `svg`, et le laisse déborder.
    return `<g transform="matrix(${m.map((v) => v.toFixed(4)).join(' ')})"><svg width="${w}" height="${h}" style="width:${w}px;height:${h}px;overflow:hidden" viewBox="${x} ${y} ${w} ${h}"><image href="outils/repos.webp" width="${W}" height="${H}"/></svg></g>`;
  }
  const ink = p.color === 'F' ? color(p) : p.color, soft = p.alpha < 1 ? ` opacity="${p.alpha.toFixed(2)}"` : '';
  return p.width ? `<path fill="none" stroke="${ink}"${soft} stroke-width="${p.width}" stroke-linecap="round" stroke-linejoin="round" d="${partPath(p)}"/>` : `<path fill="${ink}"${soft} d="${partPath(p)}"/>`;
}).join('');

// Une couleur sous la lumière du lieu, à cet endroit : `Light::on` de `flame.rs`.
function litAt(color, { sky, day, fx, fy, behind, warm, own }, [ax, ay], low) {
  const middle = 246 + low * 0.5, x = clamp((ax - FLAME_X) / 158, -0.94, 0.94), y = clamp((ay - middle) / (ay < middle ? 215 : 134), -0.9, 0.94), z = Math.sqrt(Math.max(0.05, 1 - x * x - y * y));
  const lit = (a, b, c) => Math.max(0, x * a + y * b + z * c), self = 0.45 * own, foot = clamp((ay - 300) / 68), part = 0.22 * (1 - own);
  const shade = mixed((0.52 + 0.64 * lit(-0.42, -0.7, 0.58)) * (0.9 + 0.14 * day), 1.04, self) * (1 - 0.2 * foot * foot * (1 - self));
  const heat = warm * (behind ? 1.5 * (1 - z) ** 1.6 * Math.max(0, x * fx + y * fy + 0.25) : 0.95 * lit(fx * 0.8, fy * 0.8, 0.45) ** 1.4), gloss = lit(-0.36, -0.52, 0.775) ** 16 * 0.17 * (0.6 + 0.4 * day);
  return '#' + channels(color).map((n, i) => { const c = n / 255, v = c * shade * mixed(1, sky[i], part) + (c * 0.55 + 0.2) * [1, 0.56, 0.24][i] * heat; return Math.round(clamp(v + Math.max(0, 1 - v) * gloss) * 255).toString(16).padStart(2, '0'); }).join('');
}
// Un accessoire est d'un seul ton par pièce : l'ombre du corps rendrait grise une aile sur
// deux. À gauche et à droite, la même lumière.
const pieceLit = (color, light, [x, y], low) => blend(litAt(color, light, [x, y], low), litAt(color, light, [2 * FLAME_X - x, y], low), 0.5);
// La couleur de la flamme là où se trouve cette pièce : une matière la fait varier.
const partMiddle = (points) => points.reduce((a, b) => [a[0] + b[0] / points.length, a[1] + b[1] / points.length], [0, 0]);
const flameInk = (color, matter) => (p) => matterAt(color, matter, partMiddle(p.points)[1]);
// Sa main gauche et ce qu'elle tient : à droite de face, à gauche de dos, et devant le
// corps entre les deux.
// Un objet épais ne devient jamais une ligne : de profil, il se retourne d'un geste.
const flip = (cos, least) => { const far = Math.abs(cos), k = clamp(far / 0.1); return Math.max(far, least) * (0.6 + 0.4 * k * k * (3 - 2 * k)) * (cos < 0 ? -1 : 1); };
function handTurn(points, cos, sin) {
  const x = 200 + HAND * cos - 7 * (1 - cos) + HAND_Z * sin, wide = flip(cos, 0.62);
  return points.map(([a, b]) => [x + (a - 200 - HAND) * wide, b]);
}
// Son autre main : le reflet de la première.
const mirrored = (points) => points.map(([a, b]) => [400 - a, b]);
const otherTurn = (points, cos, sin) => mirrored(handTurn(mirrored(points), cos, -sin));
// Une flamme à plat se retourne comme une carte.
function turnCard(back, spin) {
  const cos = Math.cos(spin + (back ? Math.PI : 0)), thin = Math.max(0.05, Math.abs(cos));
  return (points, how, side) => [how === 'tool' ? handTurn(points, cos, 0) : how === 'other' ? otherTurn(points, cos, 0) : how ? points.map(([a, b]) => [200 + (a - 200) * thin * (back && (side === 3 || (how === 'rigid' && !side)) ? -1 : 1), b]) : points];
}
// Peint des accessoires dans le repère de la flamme. `turned` place une forme quand
// la tête tourne : elle peut disparaître, ou se voir des deux côtés.
function paintParts(g, parts, { color, light, now, form, mood }, open, turned = null) {
  const own = flameInk(color, form.skin.matiere), seam = 1 / Math.max(0.05, Math.hypot(g.getTransform().a, g.getTransform().b));
  g.lineCap = g.lineJoin = 'round';
  // Des formes pleines et opaques d'une même encre, qui se suivent, se peignent d'un seul coup : un
  // feu en a des centaines. Un reflet se parcourt à l'envers, sinon il trouerait ce qu'il recouvre.
  let held = null;
  const pour = () => { if (held) { g.globalAlpha = open; g.fillStyle = held; g.fill(); held = null; } };
  for (const p of parts) for (const points of turned ? turned(p.points, p.turn, p.side, p) : [p.points]) {
    if (p.fire && !p.width && p.alpha === 1 && !points.faded && !points.open && p.color !== 'F' && (!light || p.glow)) {
      if (held !== p.color) { pour(); held = p.color; g.beginPath(); }
      const n = points.length - 1;
      for (let i = 0; i <= n; i++) { const [a, b] = points[p.twin ? n - i : i]; if (i) g.lineTo(a, b); else g.moveTo(a, b); }
      g.closePath(); continue;
    }
    pour();
    let ink = p.color === 'F' ? own(p) : p.color;
    if (light && !p.glow) {
      const lit = pieceLit(ink, light, partMiddle(points), now.pose.sag * 150);
      // Une barbe ou un costume est au pied, dans l'ombre : il garde l'essentiel de sa couleur. Des ailes aussi.
      ink = p.hair || p.turn === 'back' ? blend(lit, ink, 0.85) : lit;
    }
    // Un outil a déjà son relief : le lieu le teinte à moitié.
    if (p.image) { paintImage(g, { ...p, points }, blend(ink, '#ffffff', 0.5), open); continue; }
    g.globalAlpha = open * p.alpha * (1 - (points.faded || 0)); g.beginPath();
    points.forEach(([a, b], i) => (i ? g.lineTo(a, b) : g.moveTo(a, b)));
    if (p.closed && !points.open) g.closePath();
    if (p.width) { g.strokeStyle = ink; g.lineWidth = p.width; g.stroke(); } else { g.fillStyle = ink; g.fill(); if (p.seam) { g.strokeStyle = ink; g.lineWidth = seam; g.stroke(); } }
  }
  pour();
}

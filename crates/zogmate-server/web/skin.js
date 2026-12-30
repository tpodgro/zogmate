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
// Une pierre taillée : la matière est faite de facettes.
const gemCut = (matter) => matter > 0 && layersOf('matiere', matter).some((l) => l.flags.includes('x'));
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
  if (!CUT.has(id)) CUT.set(id, WARDROBE[slot][n - 1].at(-1).map(([flags, color, alpha, width, d, life]) => ({ flags, color, alpha, width, life, points: points = d.length ? polyline(d) : points })));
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
  return points.map(([a, b]) => [px + (a - px) * c - (b - py) * s + dx * wave, py + (a - px) * s + (b - py) * c + dy * wave]);
}
// Un éclat dort, puis jaillit : sa force, de 0 à 1.
const flash = ([[x, y]], t) => clamp(t) * Math.max(0, Math.sin(t * 0.9 + x * 0.11 + y * 0.07)) ** 16;
function flashed(points, k) {
  const n = points.length, cx = points.reduce((v, p) => v + p[0], 0) / n, cy = points.reduce((v, p) => v + p[1], 0) / n, c = Math.cos(k) * k, s = Math.sin(k) * k;
  return points.map(([a, b]) => [cx + (a - cx) * c - (b - cy) * s, cy + (a - cx) * s + (b - cy) * c]);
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
// Ce qu'un œil ou une bouche dessinés à part ajoutent au visage. `put` place un point.
function faceLayers(slot, n, t, add, keep, put) {
  for (const l of layersOf(slot, n)) {
    const has = (f) => l.flags.includes(f);
    if (!keep(has)) continue;
    const { points, alpha } = put(has, alive(l, t, 0, 0), l.points);
    add(l.color === TINTS.ink[0] ? 'ink' : [l.color, l.alpha * alpha], l.width, l.width && has('o') ? [...points, points[0]] : points);
  }
}

// Ce qu'un point d'une barbe suit du visage : tout au milieu, rien au bord du corps, qui
// se resserre vers le bas. `x` : 1 au plus large du corps.
const beardLoose = (x, y) => 1 - Math.min(1, x * x / Math.max(0.45, 1 - clamp((y - 236) / 132) ** 2));

// Les accessoires d'un instant. `when` : 'behind' (sous la flamme), 'under' (sous
// le visage) ou 'over'. `turn` dit comment la tête les emporte : voir `turnHead`.
// `side` : 1, devant seulement ; -1, dans le dos seulement ; 3, sous le menton : de dos,
// on le voit dépasser derrière la flamme. `back` et `spin` : où en
// est son demi-tour ; `solid`, si elle est en volume, où l'on voit passer les deux faces.
const HAND = 134, HAND_Z = 70; // Où est sa main gauche : de côté, et vers l'avant.
function skinParts(form, when, mood, { x = 0, y = 0, aim = 0, blink = false } = {}, { t = 0, level: voice = 0, shout: cry = 0, shock = 0, lean = 0, pose = POSES.calm } = {}, back = false, spin = 0, solid = false) {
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
  for (const [slot, item, other] of [['matiere', skin.matiere], ['tatouage', skin.tatouage], ['tatouage', skin.dos, true], ['maquillage', skin.maquillage], ...(back && when === 'behind' ? [...trims, beard] : [beard, ...trims]), ['lunettes', skin.lunettes], ['tete', skin.tete], ['outil', skin.outil], ['outil', skin.outil2, true]]) {
    if (!item) continue;
    let layers = layersOf(slot, item), dx = 0, dy = 0, angle = 0, about = [200, 170], size = 1, turn = 'ball', held = [0, 0], early = false;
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
    for (const l of layers) {
      const has = (f) => l.flags.includes(f);
      // Un tatouage est sur le visage ou dans le dos, jamais des deux côtés à la fois.
      if (slot === 'tatouage' && has(other ? 'f' : 'q')) continue;
      const far = (slot === 'barbe' || has('i')) && (has('b') || (back && when === 'behind'));
      const time = far && !has('b') ? 'behind' : slot === 'outil' && !orbits ? hand(HAND_Z) : early || (has('b') && !(back && has('k')) && !(above && has('i'))) ? 'behind' : has('u') || ['matiere', 'tatouage', 'maquillage'].includes(slot) ? 'under' : 'over';
      // Un costume dépasse sous la tête, et tourne avec le corps.
      const fixed = has('s') && slot !== 'outil', suit = has('z');
      // Pendant un demi-tour, ce qui est devant glisse hors de vue pendant que le dos arrive.
      if (time !== when || (!far && has(back ? 'f' : 'q') && !(solid && spin && (!has('b') || suit) && !has('k')))) continue;
      const broad = has('k') ? 1 + (wide - 1) * 0.4 : fixed || slot === 'tete' || slot === 'matiere' || slot === 'tatouage' ? wide : 1; // Des ailes ne grandissent qu'un peu.
      // Une aile bat, une étoile flotte et scintille : voir `gen-accessoires.py`.
      const flap = has('a') ? 1 + on * (0.13 * Math.sin(t * 2.6 + form.phase) + 0.06 * level * Math.sin(t * 9)) : 1, hover = has('d') ? on * 6 * Math.sin(t * 1.7 + form.phase) : 0;
      // Une bulle monte et s'efface ; un disque tourne à plat, vu de biais.
      const [first] = l.points, climb = has('r') ? (t * 0.32 + first[0] * 0.137 + first[1] * 0.071) % 1 : 0, rise = on * climb * 64, whirl = t * 1.3;
      const alpha = l.alpha * (has('c') ? 1 - on * 0.35 * (1 + Math.sin(t * 3.1 + first[0])) : 1) * (has('r') ? mixed(1, Math.sin(climb * Math.PI), on) : 1) * (has('n') ? 1 - 0.75 * shout : 1);
      const middle = slot === 'outil' ? about[0] : 200, squash = 1 - 1.375 * pose.sag, spark = has('e') ? flash(l.points, t) : 1, drop = has('j') ? 16 * shout : 0;
      if (spark < 0.02 || (solid && has('x'))) continue; // En volume, `flamme.glsl` taille les facettes.
      // Le Cyclope ne maquille qu'un œil, au milieu ; ses joues et son front, comme les autres.
      const lone = slot === 'maquillage' && one && has('v');
      const put = ([p, q]) => {
        if (lone) return [200 + (p - 138) * 1.14 + dx, 246 + (q - 246) * 1.14 + dy];
        let a = middle + (p - middle) * (slot === 'barbe' ? sides[p < 200 ? 0 : 1] / 143 : broad * flap), b = q + hover - rise;
        // Des yeux dessinés sur des lunettes regardent, clignent et dorment.
        if (has('y')) b = 248 + (b - 248) * (blink ? 0.12 : 1 - 0.92 * clamp((pose.sag - 0.04) / 0.09));
        if (has('p')) { a += x * 8; b += y * 6; }
        if (fixed) return [a, b + drop];
        // Une barbe pend du menton : le bas se balance, et ne quitte pas le sol.
        // Son milieu suit le visage ; ses bords restent sur ceux du corps.
        if (slot === 'barbe') { const near = beardLoose((p - 200) / 143, q); return [a + dx * near + on * Math.max(0, b - 300) * 0.05 * wave(1.7) * (1 + level), b + (pose.sag * 150 + (dy - pose.sag * 150) * near) * clamp((380 - b) / 60), near]; }
        if (slot === 'matiere') return [a, FLAME_BASE - (FLAME_BASE - b) * squash];
        // Un tatouage est dans la peau : il s'affaisse avec le corps, et son milieu suit le visage.
        if (slot === 'tatouage') { const near = beardLoose((p - 200) / 143, q); return [a + dx * near, FLAME_BASE - (FLAME_BASE - b) * squash + (dy - pose.sag * 150) * near]; }
        if (has('h')) return [a + held[0], b + held[1]];
        a -= about[0]; b -= about[1];
        if (has('t')) [a, b] = [a * Math.cos(whirl) - b * Math.sin(whirl), (a * Math.sin(whirl) + b * Math.cos(whirl)) * 0.5];
        return [about[0] + a * c - b * s + dx, about[1] + a * s + b * c + dy];
      };
      const side = far ? 3 : has('b') && !suit ? (has('q') ? 2 : 0) : has('f') ? 1 : has('q') ? -1 : 0, seen = far && !has('b') ? clamp(-3 * Math.cos(facing)) : Math.abs(side) === 1 && !has('k') ? clamp((1 + side * Math.cos(facing)) * 3) : 1; // Il s'efface en passant de l'autre côté.
      const add = (points) => out.push({ color: hair && has('w') ? hairInk(l.color, hair.color, skin.poil) : l.color, alpha: alpha * seen, width: l.width, glow: has('l'), cut: has('x'), hair: suit || (slot === 'barbe' && has('w')), closed: !l.width || has('o'), side, turn: slot === 'outil' ? grip : fixed ? (has('k') ? 'back' : suit ? 'suit' : 'neck') : slot === 'barbe' ? 'beard' : turn, points: points.map(put).map(slot === 'outil' ? across : (p) => p) });
      let points = alive(l, t, form.phase, level);
      if (has('e')) points = flashed(points, spark);
      add(points);
      if (has('m') && !lone) add(points.map(([a, b]) => [400 - a, b]));
    }
  }
  return out;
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
// La couleur de la flamme là où se trouve cette pièce : une matière la fait varier.
const partMiddle = (points) => points.reduce((a, b) => [a[0] + b[0] / points.length, a[1] + b[1] / points.length], [0, 0]);
const flameInk = (color, matter) => (p) => matterAt(color, matter, partMiddle(p.points)[1]);
// Sa main gauche et ce qu'elle tient : à droite de face, à gauche de dos, et devant le
// corps entre les deux.
function handTurn(points, cos, sin) {
  const x = 200 + HAND * cos - 7 * (1 - cos) + HAND_Z * sin, wide = Math.max(0.2, Math.abs(cos)) * (cos < 0 ? -1 : 1);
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
  const own = flameInk(color, form.skin.matiere);
  g.lineCap = g.lineJoin = 'round';
  for (const p of parts) for (const points of turned ? turned(p.points, p.turn, p.side) : [p.points]) {
    let ink = p.color === 'F' ? own(p) : p.color;
    if (light && !p.glow) {
      const lit = litAt(ink, light, partMiddle(points), now.pose.sag * 150);
      // Une barbe ou un costume est au pied, dans l'ombre : il garde l'essentiel de sa couleur.
      ink = p.hair ? blend(lit, ink, 0.85) : lit;
    }
    // Un outil a déjà son relief : le lieu le teinte à moitié.
    if (p.image) { paintImage(g, { ...p, points }, blend(ink, '#ffffff', 0.5), open); continue; }
    g.globalAlpha = open * p.alpha; g.beginPath();
    points.forEach(([a, b], i) => (i ? g.lineTo(a, b) : g.moveTo(a, b)));
    if (p.closed) g.closePath();
    if (p.width) { g.strokeStyle = ink; g.lineWidth = p.width; g.stroke(); } else { g.fillStyle = ink; g.fill(); }
  }
}

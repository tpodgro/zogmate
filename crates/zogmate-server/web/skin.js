// La tenue d'une flamme : ses yeux, sa bouche, ses accessoires, ses mèches et sa
// matière. Mêmes règles que `skin.rs` et `flame.rs`. Les dessins et le catalogue
// viennent de `accessoires.js`, commun à l'application. Chargé avant lobby.js.
'use strict';

// Un octet par famille, dans cet ordre ; zéro quand rien n'est choisi.
const SLOTS = ['yeux', 'bouche', 'lunettes', 'tete', 'parure', 'outil', 'meches', 'matiere', 'barbe', 'coupe'];
// Puis la couleur de la barbe : rouge, vert et bleu, trois zéros sans choix.
const BEARD_COLOR = SLOTS.length;
// `skin` : une liste, ou la même en texte. Un objet inconnu ici ne se voit pas.
function skinOf(skin) {
  const list = String(skin || '').split(',').map(Number);
  const worn = Object.fromEntries(SLOTS.map((slot, i) => [slot, list[i] > 0 && list[i] <= WARDROBE.niveaux[slot].length ? list[i] : 0]));
  return Object.assign(worn, { poil: beardColor(list) });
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
  while (next.length && !next[next.length - 1]) next.pop();
  return next;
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
function matterBase(color, matter, mood) {
  const tints = WARDROBE.teintes[matter - 1];
  return tints ? blend(color, dimmed(tints[0], mood), tints[1]) : color;
}
// Couleur du corps à la hauteur `y` de son repère.
function matterAt(color, matter, mood, y) {
  if (!matter) return color;
  const [, , tip, strong, foot, deep] = WARDROBE.teintes[matter - 1], soft = (k) => k * k * (3 - 2 * k);
  const up = blend(matterBase(color, matter, mood), dimmed(tip, mood), strong * soft(clamp((250 - y) / 210)));
  return blend(up, dimmed(foot, mood), deep * soft(clamp((y - 225) / 125)));
}
const MATTER_STOPS = [30, 80, 130, 180, 215, 250, 290, 330, 368];
function bodyFill(g, color, matter, mood) {
  if (!matter) return color;
  const fill = g.createLinearGradient(0, MATTER_STOPS[0], 0, FLAME_BASE);
  for (const y of MATTER_STOPS) fill.addColorStop((y - MATTER_STOPS[0]) / (FLAME_BASE - MATTER_STOPS[0]), matterAt(color, matter, mood, y));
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
  if (!CUT.has(id)) CUT.set(id, WARDROBE[slot][n - 1].at(-1).map(([flags, color, alpha, width, d]) => ({ flags, color, alpha, width, points: polyline(d) })));
  return CUT.get(id);
}

// Un poil teint : plus sombre ou plus clair que la couleur choisie, comme il l'était
// à côté de `base`, la première couche. Une couleur presque noire ne peut que
// s'éclaircir, une presque blanche que s'assombrir.
const lightness = (color) => { const [r, g, b] = channels(color); return (0.299 * r + 0.587 * g + 0.114 * b) / 255; };
function hairInk(color, base, chosen) {
  const own = lightness(chosen);
  let by = lightness(color) - lightness(base);
  if (own < 0.22) by = Math.abs(by); else if (own > 0.8) by = -0.5 * Math.abs(by);
  return by < 0 ? blend(chosen, '#000000', -by * 1.4) : blend(chosen, '#ffffff', by);
}
// Ce qu'un œil ou une bouche dessinés à part ajoutent au visage. `put` place un point.
function faceLayers(slot, n, add, keep, put) {
  for (const l of layersOf(slot, n)) {
    const has = (f) => l.flags.includes(f);
    if (!keep(has)) continue;
    const { points, alpha } = put(has, l.points);
    add(l.color === TINTS.ink[0] ? 'ink' : [l.color, l.alpha * alpha], l.width, l.width && has('o') ? [...points, points[0]] : points);
  }
}

// Les accessoires d'un instant. `when` : 'behind' (sous la flamme), 'under' (sous
// le visage) ou 'over'. `turn` dit comment la tête les emporte : 'ball' (posé sur
// le visage), 'rigid' (posé sur la tête) ou rien (au sol).
function skinParts(form, when, mood, { x = 0, aim = 0 } = {}, { t = 0, level: voice = 0, shout: cry = 0, shock = 0, lean = 0, pose = POSES.calm } = {}, back = false) {
  const { skin } = form, talking = mood === 'talking', shout = talking ? cry : 0, level = talking ? clamp(voice) : 0, on = clamp(t), out = [];
  const one = oneEyed(form);
  // Une écharpe et un chapeau vont à la taille de chacun.
  const wide = form.wide * (1 + pose.sag * 0.4), wave = (speed, more = 0) => Math.sin(t * speed + form.phase + more);
  for (const slot of ['matiere', 'barbe', 'parure', 'lunettes', 'tete', 'outil']) {
    if (!skin[slot]) continue;
    let layers = layersOf(slot, skin[slot]), dx = 0, dy = 0, angle = 0, about = [200, 170], size = 1, turn = 'ball', held = [0, 0], early = false;
    if (slot === 'tete') {
      // Un chapeau suit la tête, frémit avec la voix et saute quand on crie.
      turn = 'rigid'; dx = x * aim * 8;
      dy = pose.sag * 250 - aim * 9 - level * 5 - shout * (8 + 22 * Math.abs(Math.sin(t * 13))) - shock * 24;
      angle = lean * 0.25 + on * (0.018 * Math.sin(t * 1.7 + form.phase) + 0.03 * level * Math.sin(t * 9.4 + form.phase)) + 0.07 * shout * Math.sin(t * 21);
    } else if (slot === 'outil') {
      // Tenu par une main au bord du corps ; chaque outil a son geste.
      const [sway, swayAt, hit, hitAt, ox, oy, moveAt, orbit] = WARDROBE.gestes[skin.outil - 1];
      turn = ''; about = [334, 318];
      angle = on * (sway * wave(swayAt) * (1 + level) + hit * Math.max(0, wave(hitAt)) ** 6 + 0.04 * level * Math.sin(t * 8)) + 0.08 * shout * Math.sin(t * 25);
      dx = 134 * (wide - 1) + on * ox * wave(moveAt / 2); dy = pose.sag * 60 - on * oy * wave(moveAt) - 10 * shout;
      if (orbit) {
        // Il tourne autour de la flamme, et passe derrière elle.
        const a = 0.5 + t * 1.1, near = Math.sin(a);
        dx = 200 + orbit * wide * Math.cos(a) - about[0]; dy += 262 + 62 * near - about[1];
        size = 0.72 + 0.12 * near; early = near < 0; angle = -0.35;
      }
      held = [dx, dy];
    } else if (slot === 'matiere') {
      // Elle suit le corps, qui s'affaisse quand on s'endort.
      dy = 0;
    } else {
      dx = x * aim * 16; dy = pose.sag * 150 - aim * 18 - (slot === 'lunettes' ? 2 * level + 14 * shout : 4 * level + 12 * shout);
      if (slot === 'lunettes' && one && layers.some((l) => l.flags.includes('v'))) { layers = layers.filter((l) => l.flags.includes('v')).map((l) => ({ ...l, flags: l.flags.replace('m', '') })); dx += 62; size = 1.14; about = [138, 246]; }
    }
    const c = Math.cos(angle) * size, s = Math.sin(angle) * size, hair = slot === 'barbe' && skin.poil && layers.find((l) => l.flags.includes('w'));
    for (const l of layers) {
      const has = (f) => l.flags.includes(f), time = early || (has('b') && !(back && has('k'))) ? 'behind' : has('u') || slot === 'matiere' ? 'under' : 'over';
      if (time !== when || has(back ? 'f' : 'q')) continue;
      const fixed = has('s') && slot !== 'outil', broad = has('k') ? 1 + (wide - 1) * 0.4 : fixed || slot === 'tete' || slot === 'matiere' || slot === 'barbe' ? wide : 1; // Des ailes ne grandissent qu'un peu.
      // Une aile bat, une étoile flotte et scintille : voir `gen-accessoires.py`.
      const flap = has('a') ? 1 + on * (0.06 * Math.sin(t * 2.6 + form.phase) + 0.06 * level * Math.sin(t * 9)) : 1, hover = has('d') ? on * 6 * Math.sin(t * 1.7 + form.phase) : 0;
      // Une bulle monte et s'efface ; un disque tourne à plat, vu de biais.
      const [first] = l.points, climb = has('r') ? (t * 0.32 + first[0] * 0.137 + first[1] * 0.071) % 1 : 0, rise = on * climb * 64, spin = t * 1.3;
      const alpha = l.alpha * (has('c') ? 1 - on * 0.35 * (1 + Math.sin(t * 3.1 + first[0])) : 1) * (has('r') ? mixed(1, Math.sin(climb * Math.PI), on) : 1);
      const middle = slot === 'outil' ? about[0] : 200, squash = 1 - 1.375 * pose.sag;
      const put = ([p, q]) => {
        let a = middle + (p - middle) * broad * flap, b = q + hover - rise;
        if (fixed) return [a, b];
        if (slot === 'matiere') return [a, FLAME_BASE - (FLAME_BASE - b) * squash];
        if (has('h')) return [a + held[0], b + held[1]];
        a -= about[0]; b -= about[1];
        if (has('t')) [a, b] = [a * Math.cos(spin) - b * Math.sin(spin), (a * Math.sin(spin) + b * Math.cos(spin)) * 0.5];
        return [about[0] + a * c - b * s + dx, about[1] + a * s + b * c + dy];
      };
      const add = (points) => out.push({ color: hair && has('w') ? hairInk(l.color, hair.color, skin.poil) : l.color, alpha, width: l.width, glow: has('l'), closed: !l.width || has('o'), turn: fixed ? (has('k') ? 'back' : '') : turn, points: points.map(put) });
      add(l.points);
      if (has('m')) add(l.points.map(([a, b]) => [400 - a, b]));
    }
  }
  return out;
}
// Le Cyclope garde son œil sous un verre clair ; un verre opaque le cache.
function eyeHidden(skin) {
  const glass = skin.lunettes && layersOf('lunettes', skin.lunettes).find((l) => l.flags.includes('v') && !l.width);
  return !!skin.lunettes && !(glass && glass.alpha < 0.3);
}
const partPath = ({ points, closed }) => 'M' + points.map(([a, b]) => `${a.toFixed(1)} ${b.toFixed(1)}`).join('L') + (closed ? 'z' : '');
const partsSvg = (parts, color) => parts.map((p) => {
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
const flameInk = (color, matter, mood) => (p) => matterAt(color, matter, mood, partMiddle(p.points)[1]);
// Peint des accessoires dans le repère de la flamme. `turned` place un point quand
// la tête tourne.
function paintParts(g, parts, { color, light, now, form, mood }, open, turned = null) {
  const own = flameInk(color, form.skin.matiere, mood);
  g.lineCap = g.lineJoin = 'round';
  for (const p of parts) {
    const points = turned ? p.points.map((q) => turned(q, p.turn)) : p.points;
    let ink = p.color === 'F' ? own(p) : p.color;
    if (light && !p.glow) ink = litAt(ink, light, partMiddle(points), now.pose.sag * 150);
    g.globalAlpha = open * p.alpha; g.beginPath();
    points.forEach(([a, b], i) => (i ? g.lineTo(a, b) : g.moveTo(a, b)));
    if (p.closed) g.closePath();
    if (p.width) { g.strokeStyle = ink; g.lineWidth = p.width; g.stroke(); } else { g.fillStyle = ink; g.fill(); }
  }
}

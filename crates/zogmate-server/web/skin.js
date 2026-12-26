// La tenue d'une flamme : ses yeux, sa bouche, ses accessoires, ses mèches et sa
// matière. Mêmes règles que `skin.rs` et `flame.rs`. Les dessins et le catalogue
// viennent de `accessoires.js`, commun à l'application. Chargé avant lobby.js.
'use strict';

// Un octet par famille, dans cet ordre ; zéro quand rien n'est choisi.
const SLOTS = ['yeux', 'bouche', 'lunettes', 'tete', 'parure', 'outil', 'meches', 'matiere'];
// `skin` : une liste, ou la même en texte. Un objet inconnu ici ne se voit pas.
function skinOf(skin) {
  const list = String(skin || '').split(',').map(Number);
  return Object.fromEntries(SLOTS.map((slot, i) => [slot, list[i] > 0 && list[i] <= WARDROBE.niveaux[slot].length ? list[i] : 0]));
}

// Yeux : un nom, puis un œil de `FACES` par côté, ou le nom d'un dessin à part.
const EYES = () => [
  ['Billes', E_ROUND], ['Rieurs', E_LAUGH], ['Malicieux', E_SLY], ['Doux', E_SHY], ['Écarquillés', E_WOW], ['Blasés', E_COOL], ['Rêveurs', E_DREAM], ['Grognons', E_GRUMPY], ["Clin d'œil", E_ROUND, E_LAUGH],
  ['Perles', 'pearl'], ['Cœurs', 'heart'], ['Étoiles', 'star'], ['Pétillants', 'sparkle'], ['Spirales', 'spiral'], ['Félins', 'cat'], ['Cils', 'lash'],
];
// Bouches : demi-largeur, sourire, travers, ouverture au repos, et son détail.
const MOUTHS = [
  ['Sourire', [36, 1, 0, 0]], ['Grand rire', [40, 0.9, 0, 0.55]], ['En coin', [34, 0.7, 1, 0]], ['Petite', [15, 0.9, 0, 0]], ['Oh !', [13, 0, 0, 0.5]], ['Blasée', [26, 0.1, 0.7, 0]], ['Langue tirée', [34, 0.9, 0, 0], 'tongue'], ['Crocs', [42, 0.8, 0, 0], 'fangs'], ['Boudeuse', [28, -0.8, 0, 0]],
  ['Minou', [30, 0.6, 0, 0], 'cat'], ['Lapin', [36, 0.9, 0, 0], 'rabbit'], ['Toutes dents', [45, 0.9, 0, 0.5], 'grin'], ['Rouge à lèvres', [30, 0.4, 0, 0], 'lips'],
];
const LOCK_NAMES = ['Une mèche', 'Deux mèches', 'Trois mèches', 'Quatre mèches', 'Cinq mèches'];
// Matières : couleur des pointes et sa force, couleur du pied et sa force.
const MATTERS = [
  ['Dorée', '#ffe27a', 0.9, null, 0], ['Givrée', '#e4f7ff', 0.92, null, 0], ['Crépuscule', '#8b5cff', 0.9, null, 0], ['Toxique', '#a6ff4d', 0.9, null, 0], ['Nocturne', '#1d2036', 0.92, null, 0], ['Magma', '#ffd36b', 0.75, '#2b0d14', 0.92],
  ['Néon', '#25f0ff', 0.92, '#ff2fa8', 0.85], ['Abysses', '#4dffd2', 0.9, '#0a1f5c', 0.95], ['Phénix', '#fff0a0', 0.95, '#c4103a', 0.9], ['Cosmos', '#ff8be0', 0.92, '#2a1a9c', 0.95],
];
// Noms d'une famille, dans l'ordre des numéros.
const slotNames = (slot) => ({ yeux: () => EYES().map((e) => e[0]), bouche: () => MOUTHS.map((m) => m[0]), meches: () => LOCK_NAMES, matiere: () => MATTERS.map((m) => m[0]) }[slot] || (() => WARDROBE[slot].map((i) => i[0])))();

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

// Couleur du corps à la hauteur `y` de son repère.
function matterAt(color, matter, mood, y) {
  if (!matter) return color;
  const [, tip, strong, foot, deep] = MATTERS[matter - 1], soft = (k) => k * k * (3 - 2 * k);
  const up = blend(color, dimmed(tip, mood), strong * soft(clamp((250 - y) / 210)));
  return foot ? blend(up, dimmed(foot, mood), deep * soft(clamp((y - 225) / 125))) : up;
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
  if (!CUT.has(id)) CUT.set(id, WARDROBE[slot][n - 1][1].map(([flags, color, alpha, width, d]) => ({ flags, color, alpha, width, points: polyline(d) })));
  return CUT.get(id);
}

// Les accessoires d'un instant. `when` : 'behind' (sous la flamme), 'under' (sous
// le visage) ou 'over'. `turn` dit comment la tête les emporte : 'ball' (posé sur
// le visage), 'rigid' (posé sur la tête) ou rien (au sol).
function skinParts(form, when, mood, { x = 0, aim = 0 } = {}, { t = 0, level: voice = 0, shout: cry = 0, shock = 0, lean = 0, pose = POSES.calm } = {}, back = false) {
  const { skin } = form, talking = mood === 'talking', shout = talking ? cry : 0, level = talking ? clamp(voice) : 0, on = clamp(t), out = [];
  const one = !skin.yeux && FACES[form.face - 1].extra === 'one';
  // Une écharpe et un chapeau vont à la taille de chacun.
  const wide = form.wide * (1 + pose.sag * 0.4);
  for (const slot of ['parure', 'lunettes', 'tete', 'outil']) {
    if (!skin[slot]) continue;
    let layers = layersOf(slot, skin[slot]), dx = 0, dy = 0, angle = 0, about = [200, 170], size = 1, turn = 'ball';
    if (slot === 'tete') {
      // Un chapeau suit la tête, frémit avec la voix et saute quand on crie.
      turn = 'rigid'; dx = x * aim * 8;
      dy = pose.sag * 250 - aim * 9 - level * 5 - shout * (8 + 22 * Math.abs(Math.sin(t * 13))) - shock * 24;
      angle = lean * 0.25 + on * (0.018 * Math.sin(t * 1.7 + form.phase) + 0.03 * level * Math.sin(t * 9.4 + form.phase)) + 0.07 * shout * Math.sin(t * 21);
    } else if (slot === 'outil') {
      turn = ''; about = [312, 380];
      angle = on * (0.03 * Math.sin(t * 2.1 + form.phase) + 0.05 * level * Math.sin(t * 8)) + 0.08 * shout * Math.sin(t * 25);
    } else {
      dx = x * aim * 16; dy = pose.sag * 150 - aim * 18 - (slot === 'lunettes' ? 2 * level + 14 * shout : 4 * level + 12 * shout);
      if (slot === 'lunettes' && one && layers.some((l) => l.flags.includes('v'))) { layers = layers.filter((l) => l.flags.includes('v')).map((l) => ({ ...l, flags: l.flags.replace('m', '') })); dx += 62; size = 1.14; about = [138, 246]; }
    }
    const c = Math.cos(angle) * size, s = Math.sin(angle) * size;
    for (const l of layers) {
      const has = (f) => l.flags.includes(f), time = has('b') && !(back && has('k')) ? 'behind' : has('u') ? 'under' : 'over';
      if (time !== when || (back && has('f'))) continue;
      const fixed = has('s') && slot !== 'outil', broad = has('k') ? 1 + (wide - 1) * 0.4 : fixed || slot === 'tete' ? wide : 1; // Des ailes ne grandissent qu'un peu.
      // Une aile bat, une étoile flotte et scintille : voir `gen-accessoires.py`.
      const flap = has('a') ? 1 + on * (0.06 * Math.sin(t * 2.6 + form.phase) + 0.06 * level * Math.sin(t * 9)) : 1, hover = has('d') ? on * 6 * Math.sin(t * 1.7 + form.phase) : 0;
      const alpha = has('c') ? l.alpha * (1 - on * 0.35 * (1 + Math.sin(t * 3.1 + l.points[0][0]))) : l.alpha;
      const put = ([p, q]) => ((a, b) => (fixed ? [a, b] : [about[0] + (a - about[0]) * c - (b - about[1]) * s + dx, about[1] + (a - about[0]) * s + (b - about[1]) * c + dy]))(200 + (p - 200) * broad * flap, q + hover);
      const add = (points) => out.push({ color: l.color, alpha, width: l.width, glow: has('l'), closed: !l.width || has('o'), turn: fixed ? (has('k') ? 'back' : '') : turn, points: points.map(put) });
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
  const ink = p.color === 'F' ? color : p.color, soft = p.alpha < 1 ? ` opacity="${p.alpha}"` : '';
  return p.width ? `<path fill="none" stroke="${ink}" stroke-width="${p.width}" stroke-linecap="round" stroke-linejoin="round" d="${partPath(p)}"/>` : `<path fill="${ink}"${soft} d="${partPath(p)}"/>`;
}).join('');

// Une couleur sous la lumière du lieu, à cet endroit : `Light::on` de `flame.rs`.
function litAt(color, { sky, day, fx, fy, behind, warm, own }, [ax, ay], low) {
  const middle = 246 + low * 0.5, x = clamp((ax - FLAME_X) / 158, -0.94, 0.94), y = clamp((ay - middle) / (ay < middle ? 215 : 134), -0.9, 0.94), z = Math.sqrt(Math.max(0.05, 1 - x * x - y * y));
  const lit = (a, b, c) => Math.max(0, x * a + y * b + z * c), self = 0.45 * own, foot = clamp((ay - 300) / 68), part = 0.22 * (1 - own);
  const shade = mixed((0.52 + 0.64 * lit(-0.42, -0.7, 0.58)) * (0.9 + 0.14 * day), 1.04, self) * (1 - 0.2 * foot * foot * (1 - self));
  const heat = warm * (behind ? 1.5 * (1 - z) ** 1.6 * Math.max(0, x * fx + y * fy + 0.25) : 0.95 * lit(fx * 0.8, fy * 0.8, 0.45) ** 1.4), gloss = lit(-0.36, -0.52, 0.775) ** 16 * 0.17 * (0.6 + 0.4 * day);
  return '#' + channels(color).map((n, i) => { const c = n / 255, v = c * shade * mixed(1, sky[i], part) + (c * 0.55 + 0.2) * [1, 0.56, 0.24][i] * heat; return Math.round(clamp(v + Math.max(0, 1 - v) * gloss) * 255).toString(16).padStart(2, '0'); }).join('');
}
// Peint des accessoires dans le repère de la flamme. `turned` place un point quand
// la tête tourne.
function paintParts(g, parts, { color, light, now }, open, turned = null) {
  g.lineCap = g.lineJoin = 'round';
  for (const p of parts) {
    const points = turned ? p.points.map((q) => turned(q, p.turn)) : p.points;
    let ink = p.color === 'F' ? color : p.color;
    if (light && !p.glow) { const n = points.length, mid = points.reduce((a, b) => [a[0] + b[0] / n, a[1] + b[1] / n], [0, 0]); ink = litAt(ink, light, mid, now.pose.sag * 150); }
    g.globalAlpha = open * p.alpha; g.beginPath();
    points.forEach(([a, b], i) => (i ? g.lineTo(a, b) : g.moveTo(a, b)));
    if (p.closed) g.closePath();
    if (p.width) { g.strokeStyle = ink; g.lineWidth = p.width; g.stroke(); } else { g.fillStyle = ink; g.fill(); }
  }
}

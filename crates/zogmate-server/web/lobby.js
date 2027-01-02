// Les flammes et le lobby : le même contour, la même scène et les mêmes règles
// que `flame.rs` et `lobby.rs`. Chargé avant app.js, qui l'appelle.
'use strict';

// --- Contour d'une flamme --------------------------------------------------------
// Calculé à chaque image, jamais étiré ni tourné. Repère : posée sur y = 368,
// centrée sur x = 199, dans un cadre de 400.
const FLAMES = ['#ff502b', '#e8b04a', '#6db3a4', '#8fa3d9', '#d98fa6'];
const FLAME_BASE = 368, FLAME_X = 199, RAD = Math.PI / 180, TAU = Math.PI * 2;
const mixed = (a, b, k) => a + (b - a) * k;
const clamp = (x, a = 0, b = 1) => Math.max(a, Math.min(b, x));

// Mèches [x, y du bout, angle, demi-ouverture, rayon] ; creux entre deux mèches
// [x, y] ; largeur du corps. La première est réservée à la marque.
const HAIRS = [
  { name: 'Mascotte', wide: 1, locks: [[170, 27, -35, 30, 11], [278, 61, -10, 28, 13]], dips: [[244, 88]] },
  { name: 'Trident', wide: 1, locks: [[112, 66, -34, 22, 11], [212, 2, 12, 20, 12], [300, 88, 34, 24, 11]], dips: [[148, 112], [262, 116]] },
  { name: 'Vague', wide: 1.02, locks: [[112, 98, -30, 26, 10], [262, 26, 62, 24, 12]], dips: [[138, 122]] },
  { name: 'Goutte', wide: 0.95, locks: [[186, -14, -22, 17, 11]], dips: [] },
  { name: 'Couronne', wide: 1.03, locks: [[84, 108, -34, 24, 10], [150, 24, -26, 20, 12], [236, 62, -8, 24, 12], [312, 102, 26, 24, 10]], dips: [[110, 134], [204, 110], [282, 124]] },
  { name: 'Fourche', wide: 1, locks: [[122, 10, -36, 21, 12], [284, 46, 30, 24, 12]], dips: [[214, 122]] },
  { name: 'Balayée', wide: 1, locks: [[104, 42, -66, 22, 12], [218, 58, -52, 22, 12], [300, 98, -34, 24, 11]], dips: [[190, 96], [276, 122]] },
  { name: 'Brasier', wide: 1.05, locks: [[74, 130, -42, 24, 9], [122, 72, -30, 22, 11], [192, -4, -16, 19, 12], [266, 48, 8, 22, 12], [326, 114, 36, 24, 10]], dips: [[98, 146], [154, 110], [238, 98], [300, 136]] },
  { name: 'Bougie', wide: 0.88, locks: [[212, -22, 24, 16, 10], [270, 96, 28, 26, 10]], dips: [[250, 116]] },
  { name: 'Braise', wide: 1.08, locks: [[140, 60, -38, 28, 13], [244, 84, 20, 30, 12]], dips: [[204, 110]] },
];

// La flamme de quelqu'un : une même clé donne toujours la même. `choice` porte
// la silhouette et le visage, zéro pour ce que la personne n'a pas choisi ; `skin`,
// sa tenue (voir skin.js).
const FORMS = new Map();
function flameForm(key, choice = 0, skin = '') {
  const id = choice + '|' + skin + '|' + key, [shape, wanted] = splitShape(choice);
  const known = FORMS.get(id);
  if (known) return known;
  let h = 2166136261;
  for (const c of key) h = Math.imul(h ^ c.codePointAt(0), 16777619) >>> 0;
  const next = () => { h = Math.imul(h ^ (h >>> 15), 2246822519) >>> 0; h = (h ^ (h >>> 13)) >>> 0; return h / 4294967296; };
  next();
  const hair = HAIRS[shape >= 1 && shape < HAIRS.length ? shape : 1 + Math.floor(next() * 9) % 9];
  const around = (v, by) => v + (next() - 0.5) * by;
  const wide = hair.wide * (1 + (next() - 0.5) * 0.05), mirror = next() < 0.5, phase = next() * TAU;
  const locks = hair.locks.map(([x, y, a, o, r]) => [around(x, 14), around(y, 20), around(a, 12), o, r]);
  const form = { shape: HAIRS.indexOf(hair), wide, mirror, phase, locks, dips: hair.dips.map(([x, y]) => [around(x, 6), around(y, 10)]) };
  form.face = wanted >= 1 && wanted <= FACES.length ? wanted : GIVEN[Math.floor(next() * GIVEN.length) % GIVEN.length];
  form.skin = skinOf(skin);
  withCut(form);
  [form.locks, form.dips] = withLocks(form.locks, form.dips, form.skin.meches);
  [form.locks, form.dips] = underHat(form.locks, form.dips, form.skin.tete);
  if (FORMS.size > 600) FORMS.clear();
  FORMS.set(id, form);
  return form;
}

// Une pose par humeur. `tall` : la mèche la plus haute ; `others` : les autres ;
// `fold` : les bouts retombent ; `sag` : le corps s'étale ; `lively` : le repos.
const POSES = {
  calm: { tall: 1, others: 1, fold: 0, sag: 0, lively: 1 },
  mute: { tall: 0.8, others: 0.66, fold: 0.05, sag: 0.02, lively: 0.7 },
  deaf: { tall: 0.62, others: 0.62, fold: 1, sag: 0.03, lively: 0.3 },
  away: { tall: 0.42, others: 0, fold: 0.9, sag: 0.13, lively: 0.5 },
};
POSES.talking = POSES.calm;

// L'onde qui monte de la base d'une flamme vers ses pointes : lente au repos, rapide
// avec la voix.
const flameWave = (A, { t = 0, level = 0, pose = POSES.calm, shout = 0 }, y, q) => clamp(t) * (pose.lively * (0.62 * Math.sin(t * 2.3 + y * 0.017 + q + A.phase) + 0.38 * Math.sin(t * 3.7 + y * 0.029 + q * 1.7)) + (level + shout * 0.45) * 1.25 * Math.sin(t * 9.4 + y * 0.024 + q * 1.3 + A.phase));
// La demi-largeur du corps, à gauche puis à droite de x = 200. En volume, il n'ondule pas.
function flameSides(A, now, solid) {
  const sag = (now.pose || POSES.calm).sag, g = A.wide * (1 + sag * 0.4), y = 232 + sag * 120;
  return solid ? [146 * g, 146 * g] : [200 - FLAME_X + 143 * g - 3 * flameWave(A, now, y, 0), FLAME_X - 200 + 143 * g + 3 * flameWave(A, now, y, 3)];
}

function flameCurves(A, { t = 0, level = 0, pose: P = POSES.calm, life = 1, lean = 0, shock: jolt = 0, shout = 0 } = {}) {
  // Un cri pousse la voix au-delà de son maximum, et hérisse les mèches.
  const l = level + shout * 0.45, shock = jolt + shout * (0.55 + 0.35 * Math.sin(t * 21));
  const n = A.locks.length, v = clamp(life), body = 1 - (1 - clamp(v / 0.62)) ** 2, on = clamp(t), wake = on * P.lively, out = [];
  const wave = (y, q) => flameWave(A, { t, level, pose: P, shout }, y, q);
  const y0 = mixed(352, 232 + P.sag * 120, body), roof = mixed(346, 128 + P.sag * 330, body), g = A.wide * mixed(0.42, 1, body) * (1 + P.sag * 0.4);
  const G = [FLAME_X - 143 * g + wave(y0, 0) * 3, y0 + 4 + wave(y0, 2) * 4], D = [FLAME_X + 143 * g + wave(y0, 3) * 3, y0 - 6 + wave(y0, 5) * 4];
  const high = (y, h) => roof - (128 - y) * h * body;
  // Sans mèche, le dessus du corps est un dôme : hauteur et pente à cet endroit.
  const dome = (X) => { const e = clamp((X - FLAME_X) / (143 * g), -0.96, 0.96); return [(1 - Math.sqrt(1 - e * e)) * (y0 - roof) * 0.9, Math.asin(e) * (y0 - roof) / Math.max(60, 143 * g) / RAD * 0.8]; };
  let top = 0;
  for (let i = 1; i < n; i++) if (A.locks[i][1] < A.locks[top][1]) top = i;
  const tips = A.locks.map(([x, y, a, o, r], i) => {
    const side = (x - FLAME_X) / 143, q = A.phase + i * 2.4, T = 1.05 + 0.17 * ((i * 5 + 3) % 4), f = (t / T + i * 0.37 + A.phase) % 1;
    // Chaque mèche a son rythme : elle grimpe, lâche une flammèche, retombe.
    const rise = f < 0.6 ? Math.sin(f / 0.6 * Math.PI / 2) : Math.cos((f - 0.6) / 0.4 * Math.PI / 2);
    const reach = Math.min(1, 100 / Math.max(1, 128 - y));
    const breath = wake * (0.09 * Math.sin(t * 1.9 + q) + 0.06 * Math.sin(t * 3.1 + q * 2.1)) + on * l * reach * (0.12 + 0.62 * rise * (0.55 + 0.45 * Math.sin(t * 4.3 + q) ** 2));
    const grown = clamp((v - 0.42 - i * 0.06) / 0.42);
    const h = Math.max(0, ((i === top ? P.tall : P.others) + breath * mixed(0.5, 1, P.lively) + shock * 0.4) * grown), H = Math.max(0, (128 - y) * h), s = clamp(h * 1.55), b = wave(y, i * 2.1);
    const X = FLAME_X + (x - FLAME_X) * g * mixed(0.84, 1, s) + b * (4 + H * 0.105) * mixed(0.4, 1, s) + lean * H * 0.6 + P.fold * s * side * 26 + shock * side * 34, Z = dome(X);
    return { x: X, y: high(y, h) + P.fold * s * Math.abs(side) * 14 + Z[0] * (1 - s), a: mixed(Z[1], a + wave(y - 60, i * 2.1) * (13 + l * 9) + lean * 30 + P.fold * (side || 0.4) * 70, s), o: mixed(86, o, s), r: r * mixed(0.6, 1, s), s, h, H, f, q };
  });
  const dips = A.dips.map(([x, y], i) => {
    const a = tips[i], b = tips[i + 1], s = Math.min(a.s, b.s), X = FLAME_X + (x - FLAME_X) * g * mixed(0.84, 1, s) + wave(y, i * 2.1 + 1) * (5 + l * 5) + lean * 8, Z = dome(X);
    return [clamp(X, Math.min(a.x, b.x) + 6, Math.max(a.x, b.x) - 6), Z[0] * (1 - s) + Math.max(high(y, Math.min(1.05, (a.h + b.h) / 2)) + l * 20 * on + wave(y, i + 4) * 4, Math.max(a.y - dome(a.x)[0] * (1 - a.s), b.y - dome(b.x)[0] * (1 - b.s)) + 16 * s), s, Z[1] * RAD];
  });
  const u = (a) => [Math.sin(a * RAD), -Math.cos(a * RAD)], dir = (x, y) => { const d = Math.hypot(x, y) || 1; return [x / d, y / d]; };
  // Un bord : une courbe coupée en deux, dont le milieu suit l'onde.
  const T = [], half = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const edge = (P0, a, b, Q, q) => {
    const d = Math.hypot(Q[0] - P0[0], Q[1] - P0[1]), p1 = [P0[0] + a[0] * d * 0.45, P0[1] + a[1] * d * 0.45], p2 = [Q[0] - b[0] * d * 0.42, Q[1] - b[1] * d * 0.42];
    const m1 = half(P0, p1), m = half(p1, p2), m3 = half(p2, Q), q1 = half(m1, m), q2 = half(m, m3), M = half(q1, q2), z = dir(q2[0] - q1[0], q2[1] - q1[1]);
    const by = Math.min(8, d * 0.05) * wave(M[1], q), turn = wave(M[1] + 50, q) * 0.09 * clamp(d / 60), N = [-z[1] * by, z[0] * by];
    const bend = (R, s) => { const w = s * turn * Math.hypot(R[0] - M[0], R[1] - M[1]); return [R[0] + N[0] - z[1] * w, R[1] + N[1] + z[0] * w]; };
    T.push([m1, bend(q1, -1), [M[0] + N[0], M[1] + N[1]]], [bend(q2, 1), m3, Q]);
  };
  T.push([FLAME_X - 3, FLAME_BASE], [[FLAME_X - 3 - 86 * g, FLAME_BASE], [G[0], mixed(FLAME_BASE, G[1], 0.42)], G]);
  let from = G, along = [0, -1];
  tips.forEach((m, i) => {
    const u1 = u(m.a + m.o), u2 = u(m.a - m.o), c = (j) => Math.cos(j * RAD) * m.r, z = (j) => Math.sin(j * RAD) * m.r;
    const A1 = [m.x - c(m.a + m.o), m.y + m.r - z(m.a + m.o)], A2 = [m.x + c(m.a - m.o), m.y + m.r + z(m.a - m.o)], q = m.r * 4 / 3 * Math.tan((180 - 2 * m.o) / 4 * RAD), N = dips[i];
    edge(from, along, u1, A1, i * 2.1);
    T.push([[A1[0] + u1[0] * q, A1[1] + u1[1] * q], [A2[0] + u2[0] * q, A2[1] + u2[1] * q], A2]);
    edge(A2, [-u2[0], -u2[1]], N ? dir(mixed(Math.cos(N[3]), 0.28, N[2]), mixed(Math.sin(N[3]), 0.96, N[2])) : [0, 1], N ? [N[0], N[1]] : D, i * 2.1 + 0.8);
    if (N) { from = [N[0], N[1]]; along = dir(mixed(Math.cos(N[3]), 0.62, N[2]), mixed(Math.sin(N[3]), -0.78, N[2])); }
  });
  T.push([[D[0], mixed(D[1], FLAME_BASE, 0.6)], [FLAME_X - 3 + 88 * g, FLAME_BASE], [FLAME_X - 3, FLAME_BASE]]);
  out.push(T);
  // Flammèches : le bout se détache, monte et s'éteint.
  const strong = clamp((l - 0.42) * 2.4) * on * v;
  if (strong > 0.02 || (v < 1 && v > 0.55)) tips.forEach((m, i) => {
    if ((m.H < 34 && v === 1) || m.f < 0.5) return;
    const a = (m.f - 0.5) / 0.5, c = (A.locks[i][0] - FLAME_X) / 143, s = Math.sin(Math.min(1, a * 4) * Math.PI / 2) * (1 - a) ** 0.8 * (15 + Math.min(14, m.H * 0.1)) * Math.max(strong, v < 1 ? 0.7 : 0);
    if (s < 1) return;
    const x = m.x + Math.sin(m.a * RAD) * 10 + Math.sin(a * 6 + m.q) * 10 * a + c * a * 16 + lean * 40 * a, y = m.y + 8 - a * 92, w = wave(y, i) * s * 0.35;
    out.push([[x + w, y - s * 2], [[x + s * 0.2 + w * 0.6, y - s * 1.05], [x + s * 0.95, y - s * 0.6], [x + s * 0.95, y + s * 0.1]], [[x + s * 0.95, y + s * 0.7], [x + s * 0.5, y + s], [x, y + s]], [[x - s * 0.5, y + s], [x - s * 0.95, y + s * 0.7], [x - s * 0.95, y + s * 0.1]], [[x - s * 0.95, y - s * 0.6], [x - s * 0.2 + w * 0.6, y - s * 1.05], [x + w, y - s * 2]]]);
  });
  out.bones = { tips, roof, wide: g };
  if (A.mirror) for (const c of out) { c[0] = [398 - c[0][0], c[0][1]]; for (let i = 1; i < c.length; i++) c[i] = c[i].map(([x, y]) => [398 - x, y]); }
  return out;
}
const curvesPath = (curves) => curves.map((c) => `M${c[0].map((n) => n.toFixed(1)).join(' ')}` + c.slice(1).map((s) => 'C' + s.flat().map((n) => n.toFixed(1)).join(' ')).join('') + 'z').join('');
const flamePath = (form, now) => curvesPath(flameCurves(form, now));

// Les visages, comme dans `flame.rs`. Un œil : rayon (0 : il rit, fermé), part
// cachée par la paupière puis par la joue, pente, pupille. La bouche :
// demi-largeur, sourire, travers, ouverture au repos.
const E_LAUGH = [0, 0, 0, 0, 0], E_ROUND = [42, 0, 0, 0, 20], E_SLY = [44, 0.28, 0.18, 2, 19], E_SHY = [39, 0, 0, 0, 23], E_WOW = [45, 0, 0, 0, 14], E_COOL = [46, 0.37, 0, -5, 22], E_BITE = [43, 0.12, 0, 0, 18], E_DREAM = [43, 0.36, 0, 6, 20], E_GRUMPY = [43, 0.3, 0, -11, 18];
const FACES = [
  { name: 'Joyeux', eyes: [E_ROUND, E_ROUND], mouth: [36, 1, 0, 0] },
  { name: 'Rieur', eyes: [E_LAUGH, E_LAUGH], mouth: [40, 0.9, 0, 0.55] },
  { name: 'Malicieux', eyes: [E_SLY, E_SLY], mouth: [34, 0.7, 1, 0] },
  { name: 'Timide', eyes: [E_SHY, E_SHY], mouth: [15, 0.9, 0, 0], extra: 'blush' },
  { name: 'Étonné', eyes: [E_WOW, E_WOW], mouth: [13, 0, 0, 0.5] },
  { name: 'Blasé', eyes: [E_COOL, E_COOL], mouth: [26, 0.1, 0.7, 0] },
  { name: 'Taquin', eyes: [E_ROUND, E_LAUGH], mouth: [34, 0.9, 0, 0], extra: 'tongue' },
  { name: 'Cyclope', eyes: [[56, 0, 0, 0, 26]], mouth: [32, 0.9, 0, 0], extra: 'one' },
  { name: 'Croqueur', eyes: [E_BITE, E_BITE], mouth: [42, 0.8, 0, 0], extra: 'fangs' },
  { name: 'Rêveur', eyes: [E_DREAM, E_DREAM], mouth: [20, 0.8, 0, 0] },
  { name: 'Grognon', eyes: [E_GRUMPY, E_GRUMPY], mouth: [28, -0.8, 0, 0] },
];
// Ceux qu'une identité peut donner d'office : les plus gais.
const GIVEN = [1, 2, 3, 4, 5, 7, 9, 10, 1, 7];
// Silhouette et visage voyagent ensemble : quatre bits chacun, zéro sans choix.
const splitShape = (choice) => [choice & 15, choice >> 4], joinShape = (shape, face) => (shape & 15) | (face << 4);
const TINTS = { ink: ['#141518', 1], white: ['#fff', 1], tongue: ['#ff6f61', 1], blush: ['#ff4a5e', 0.38], red: ['#e2264d', 1], gold: ['#ffd34f', 1], green: ['#a8e05f', 1], plaster: ['#ffe3cf', 1], pad: ['#f3b99b', 1] };
// Une teinte du visage : par son nom, ou une couleur et son opacité.
const tintOf = (tint) => TINTS[tint] || tint;
// Ce que l'ouverture d'une barbe montre : la peau de la flamme, éclairée comme elle.
function skinInk(points, color, form, light, now) {
  const own = flameInk(color, form.skin.matiere)({ points });
  return light ? pieceLit(own, light, partMiddle(points), now.pose.sag * 150) : own;
}

// Le visage d'un instant : des formes pleines, ou des traits si `width` compte.
function flameFace(form, mood, { x = 0, y = 0, aim = 0, blink = false } = {}, { t = 0, level: voice = 0, shout: cry = 0, pose = POSES.calm, gum } = {}, solid = false) {
  const look = FACES[form.face - 1], eyes = form.skin.yeux ? EYES()[form.skin.yeux - 1].slice(1) : look.eyes, worn = form.skin.bouche ? MOUTHS[form.skin.bouche - 1] : null;
  // Des yeux choisis remplacent celui du Cyclope ; une bouche choisie, ses détails.
  const on = clamp(t), extra = worn ? worn[2] : look.extra, talking = mood === 'talking', shout = talking ? cry : 0, level = talking ? clamp(voice) : 0, one = oneEyed(form);
  let hold; // Au milieu d'une barbe, la bouche la suit au lieu de la peau.
  const mx = x * aim * 16, my0 = -aim * 18 + pose.sag * 150, parts = [], bearded = mouthInBeard(form.skin), span = (n, f) => Array.from({ length: n }, (_, i) => f(i));
  const add = (tint, width, points) => parts.push({ tint, width, hold, points: points.map(([a, b]) => [a + mx, b + my0]) });
  const high = 246 - 14 * shout, arc = (c, w, from, by) => span(11, (i) => { const k = i / 10; return [c - w + 2 * w * k, from + 4 * by * k * (1 - k)]; });
  (one ? (eyeHidden(form.skin) && mood !== 'away' ? [] : [[56, 0, 0, 0, 26]]) : [eyes[0], eyes[1] ?? eyes[0]]).forEach((e, i) => {
    const s = i ? 1 : -1, c = one ? 200 : 200 + s * 62;
    if (!one && eyesHidden(form.skin)[i]) return;
    if (mood === 'away') return add('ink', 15, arc(c, 40, high + 6, 20));
    if (mood === 'deaf') return add('ink', 16, [[c + s * 34, high - 24], [c - s * 24, high], [c + s * 34, high + 24]]);
    if (typeof e === 'number') return layeredEye(e, add, c, high, s, { x, y, t, level, shout, blink });
    const [R, LID, CHEEK, tilt, PUPIL] = e === 'lash' ? E_ROUND : e;
    if (typeof e === 'string') { drawnEye(e, add, c, high, s, { x, y, t, level, shout, blink }); if (e !== 'lash') return; }
    if (!R) return add('ink', 16, arc(c, 36, high + 12, -26 - 10 * shout));
    const wide = (talking ? 0.45 - 0.2 * level : 1) * (1 - shout), r = R * (1 + 0.05 * level + 0.1 * shout), shut = blink ? 0.12 : 1, lid = LID * wide, cheek = CHEEK * wide;
    const ball = (q, ox, oy, edge) => span(28, (n) => {
      const a = n / 28 * TAU, px = ox + Math.cos(a) * q;
      let py = oy + Math.sin(a) * q;
      if (lid > 0) py = Math.max(py, -r + 2 * r * lid + tilt * wide * px / r * s + edge);
      if (cheek > 0) py = Math.min(py, r - 2 * r * cheek - edge);
      return [c + px, high + py * shut];
    });
    add('ink', 0, ball(r, 0, 0, 0));
    const pupil = PUPIL * (1 - 0.45 * shout), far = Math.max(0, r - pupil - 5);
    add('white', 0, ball(pupil, x * far + Math.sin(t * 41) * 3 * shout, y * far * (1 - lid - cheek) + r * lid * 0.9 - r * cheek * 0.9 + Math.cos(t * 37) * 3 * shout, blink ? 60 : 0));
  });
  if (look.extra === 'blush' && mood !== 'away') for (const s of [-1, 1]) add('blush', 0, span(20, (i) => [200 + s * 98 + Math.cos(i / 20 * TAU) * 20, 298 + Math.sin(i / 20 * TAU) * 12]));
  // La bouche.
  let [w, smile, skew, open] = worn ? worn[1] : look.mouth, my = one ? 320 : 313;
  const rest = open;
  if (bearded) hold = 'lips';
  // Les poils s'ouvrent autour d'elle : on la voit sur une barbe de toutes les couleurs.
  const parting = (up, down, wide) => bearded && add('skin', 0, span(36, (i) => { const a = i / 36 * TAU, k = Math.cos(a), s = Math.sin(a); return [200 + k * (wide + 15), (s < 0 ? up(k) : down(k)) + s * 14]; }));
  // Un petit sourire reste un sourire, pas un V.
  smile *= Math.min(1, w / 32);
  if (mood === 'mute') {
    // Un pansement posé un peu de travers, comme `plaster` dans `flame.rs`.
    const plaster = (ox, oy, w, h, r) => span(24, (i) => {
      const c = Math.floor(i / 6), q = (c - 1 + i % 6 / 5) * Math.PI / 2, a = -0.1;
      const x = (c < 2 ? 1 : -1) * (w - r) + Math.cos(q) * r, y = (c % 3 ? 1 : -1) * (h - r) + Math.sin(q) * r;
      return [200 + ox + x * Math.cos(a) - y * Math.sin(a), my + 5 + oy + x * Math.sin(a) + y * Math.cos(a)];
    });
    add('ink', 0, plaster(0, 0, 47, 21, 13)); add('plaster', 0, plaster(0, 0, 42, 16, 9)); add('pad', 0, plaster(0, 0, 15, 16, 2));
    for (const x of [-28, 28]) for (const y of [-6, 6]) add('ink', 0, plaster(x, y - x * 0.1, 2.7, 2.7, 2.7));
    return parts;
  }
  if (mood === 'deaf') { const flat = () => my + 5; parting(flat, flat, 32); add('ink', 10, span(17, (i) => [168 + 4 * i, my + 5 + 6 * Math.sin(i / 16 * TAU * 1.5 + t * 3)])); return parts; }
  // Une voix ne fait pas que s'ouvrir : elle s'arrondit et s'étire aussi.
  const beat = 0.5 + 0.5 * Math.sin(t * 13 + form.phase), vowel = 0.5 + 0.5 * Math.sin(t * 5.3 + form.phase * 2);
  if (mood === 'away') { const breath = 0.5 + 0.5 * Math.sin(t * 1.6); [w, smile, skew, open] = [8 + 3 * breath, 0, 0, 0.28 + 0.16 * breath]; }
  else if (talking) {
    const said = 0.16 + level ** 0.8 * (0.42 + 0.5 * beat);
    [w, smile, skew, open] = [mixed(mixed(Math.max(26, w), 42, 0.5) * (1 - 0.38 * vowel * level), 60, shout), mixed(smile * 0.8, 0.35, shout), skew * (1 - shout), Math.max(said, rest * 0.6)];
  }
  const tall = mixed(open * 54, 66 + 6 * Math.sin(t * 27), shout) * (one ? 0.8 : 1);
  my -= 6 * shout;
  const middle = (k) => my + smile * (9 - 20 * k * k) - skew * k * 7 + (1 - Math.abs(k)) * 0.5;
  const bulge = (k) => Math.sqrt(Math.max(0, 1 - k * k)), part = 0.42 - 0.27 * Math.max(0, smile), top = (k) => middle(k) - tall * part * bulge(k), low = (k) => middle(k) + tall * (1 - part) * bulge(k);
  // Des lèvres épousent les bords de la bouche ouverte. `x` au-delà du coin le suit d'un bloc.
  const lip = (upper, [x, y]) => {
    const from = worn[1][0] + 8, k = clamp(x / from, -1, 1);
    return [200 + k * (w + 11) + x - k * from, upper ? top(k) + y * 0.8 : low(k) - 3 * bulge(k) + y * 0.75];
  };
  // Une bouche dessinée à part : ce qu'elle ajoute, sous la bouche puis par-dessus.
  const extras = (under) => worn?.[3] && mood !== 'away' && faceLayers('bouche', worn[3], t, add, (has) => !(solid && has('3')) && !has('t') && has('u') === under && !has(tall < (extra === 'grin' ? 40 : 5) ? 'g' : 'r'), (has, points, first, about) => {
    if (tall >= 5 && (has('h') || has('i'))) {
      const [a, b] = about || [], [c, d] = about ? lip(has('h'), about) : [];
      return { points: points.map((p) => (about ? [c + p[0] - a, d + p[1] - b] : lip(has('h'), p))), alpha: twinkle(has, first, t) };
    }
    const beat = has('b') ? 1 + on * 0.06 * Math.sin(t * 2.6) : 1, down = has('j') && tall >= 5 ? tall * 0.55 : 0;
    return { points: points.map(([a, b]) => [200 + a * beat, my + b * beat + down]), alpha: twinkle(has, first, t) };
  });
  const line = (f, wide, back) => span(17, (i) => { const k = (i / 8 - 1) * (back ? -1 : 1); return [200 + k * wide, f(k)]; });
  // Un contour : le bord du haut, puis celui du bas à rebours.
  const shape = (up, down, wide) => [...line(up, wide), ...line(down, wide, true).slice(1, 16)];
  // Ce qu'elle pose sur les dents du haut, qui la suivent : `gum` et `end`, leurs bords.
  const onTeeth = (wide, gum, end) => worn?.[3] && faceLayers('bouche', worn[3], t, add, (has) => has('t'), (has, points) => ({
    points: points.map(([a, b]) => { const k = a / 45; return [200 + k * wide, gum(k) + Math.max(0, end(k) - gum(k)) * b / 10]; }), alpha: twinkle(has, points, t),
  }));
  // Où tenir un objet en volume, si elle en a un.
  parts.mouth = [200 + mx, my + my0, tall < 5];
  parting(top, low, w);
  extras(true);
  // À plat, sa bulle de chewing-gum : en volume, `solidParts` la peint.
  const chewed = !solid && worn?.[3] && mood !== 'away' && gumOf(worn[3]);
  const done = () => {
    extras(false);
    if (chewed) for (const [points, ink, alpha, width] of gumShapes([200 + chewed[0], my + chewed[1]], [200 + chewed[3], my + chewed[4]], chewed[6], gum, talking, t)) add([ink, alpha], width, points);
    // En volume, `solidParts` peint le jet.
    if (worn?.[3] && !solid) for (const p of jets(worn[3], t, level + shout, ([a, b]) => [200 + a, my + b])) add([p.color, p.alpha], 0, p.points);
    return parts;
  };
  if (tall < 5) {
    if (extra === 'cat') {
      add('tongue', 0, [[190, my - 17], [210, my - 17], [200, my - 7]]);
      add('ink', 9, span(25, (i) => { const k = i / 12 - 1; return [200 + k * w, my + 13 * Math.abs(Math.sin(k * Math.PI)) - 3 * Math.abs(k)]; }));
      return done();
    }
    if (extra === 'lips') {
      const round = (k) => Math.sqrt(Math.max(0, 1 - k * k));
      add('red', 0, shape((k) => middle(k) - 13 * round(k) * (1 - 0.45 * Math.exp(-((k / 0.17) ** 2))), (k) => middle(k) + 15 * round(k), w + 6));
      add('ink', 4.5, line(middle, w * 0.9));
      return done();
    }
    if (extra === 'tongue') { const c = 200 + w * 0.35, top = middle(0.35); add('tongue', 0, [[c - 13, top], [c + 13, top], ...span(11, (i) => [c + Math.cos(i / 10 * Math.PI) * 13, top + 9 + Math.sin(i / 10 * Math.PI) * 13])]); }
    if (extra !== 'blank') add('ink', 10, line(middle, w));
    if (extra === 'fangs') for (const k of [-0.55, 0.55]) { const a = 200 + k * w, b = middle(k) + 2; add('white', 0, [[a - 7.5, b], [a + 7.5, b], [a, b + 17]]); }
    if (extra === 'rabbit') { const b = middle(0) + 1; add('ink', 0, [[183, b], [217, b], [215, b + 25], [185, b + 25]]); for (const a of [187, 201.5]) add('white', 0, [[a, b + 2], [a + 11.5, b + 2], [a + 11.5, b + 21], [a, b + 21]]); }
    return done();
  }
  if (extra === 'lips') add('red', 0, shape((k) => top(k) - 9 * bulge(k), (k) => low(k) + 11 * bulge(k), w + 14));
  add('ink', 0, shape(top, low, w + 5));
  if (mood === 'away' || tall < 16) return done();
  if (extra === 'grin' && tall < 40) {
    const upper = (k) => top(k * 0.86) + 4.5, under = (k) => Math.max(upper(k), low(k * 0.86) - 4.5);
    add('white', 0, shape(upper, under, w * 0.9));
    add('ink', 3, line((k) => (upper(k) + under(k)) / 2, w * 0.86));
    for (const k of [-0.5, 0, 0.5]) add('ink', 3, [[200 + k * w * 0.9, upper(k)], [200 + k * w * 0.9, under(k)]]);
    onTeeth(w * 0.9, upper, (k) => (upper(k) + under(k)) / 2 - 1.5);
    return done();
  }
  // La langue, posée au fond.
  const deep = (k) => low(k * 0.74) - 4.5, back = (k) => Math.min(deep(k), Math.max(deep(0) - tall * 0.36 * bulge(k), top(k * 0.74) + 4));
  add('tongue', 0, shape(back, deep, w * 0.74));
  // Les dents : deux crocs, ou une rangée quand la bouche est grande.
  if (extra === 'fangs') for (const k of [-0.5, 0.5]) { const a = 200 + k * w, b = top(k) + 3; add('white', 0, [[a - 8, b], [a + 8, b], [a, b + Math.min(20, tall * 0.36)]]); }
  else if (extra === 'rabbit') { const b = top(0) + 4, h = Math.min(24, tall * 0.42); for (const a of [186, 201]) add('white', 0, [[a, b], [a + 13, b], [a + 13, b + h], [a, b + h]]); }
  else if (tall > 30) { const h = Math.min(13, (tall - 30) * 0.5), row = (k) => top(k * 0.8) + 4.5, under = (k) => row(k) + h * Math.sqrt(bulge(k)); add('white', 0, shape(row, under, w * 0.8)); onTeeth(w * 0.8, row, under); }
  return done();
}
// Trois Z qui montent en grandissant au-dessus d'un dormeur, comme `snores` dans
// `flame.rs`. Ils viennent et s'en vont avec l'affaissement du corps.
const SNORE = '#cfd8ff';
function snores({ t = 0, pose }, open = 1) {
  const there = clamp((pose.sag - 0.04) / 0.09) * open;
  return there <= 0 ? [] : [0, 1, 2].map((i) => {
    const f = (t * 0.2 + 0.2 + i / 3) % 1, sway = f * 6 + i, x = 270 + 78 * f + 5 * Math.sin(sway), y = 160 - 140 * f, a = 0.14 + 0.12 * Math.cos(sway);
    // Il naît et disparaît en changeant de taille.
    const shown = there * clamp(f * 6) * clamp((1 - f) * 8), h = (10 + 14 * f) * shown;
    return { width: (6 + 5 * f) * shown, points: [[-0.85, -1], [0.85, -1], [-0.85, 1], [0.85, 1]].map(([p, q]) => [x + (p * Math.cos(a) - q * Math.sin(a)) * h, y + (p * Math.sin(a) + q * Math.cos(a)) * h]) };
  }).filter((z) => z.width > 0);
}
const snoreLines = (now, open) => snores(now, open).flatMap((z) => [[z.width * 2, TINTS.ink[0], facePath(z)], [z.width, SNORE, facePath(z)]]);
function paintSnores(g, now, open) {
  g.lineCap = g.lineJoin = 'round'; g.globalAlpha = 1;
  for (const [width, ink, path] of snoreLines(now, open)) { g.strokeStyle = ink; g.lineWidth = width; g.stroke(new Path2D(path)); }
}
const snoresSvg = (now) => snoreLines(now).map(([width, ink, d]) => `<path fill="none" stroke="${ink}" stroke-width="${width.toFixed(1)}" stroke-linecap="round" stroke-linejoin="round" d="${d}"/>`).join('');
// Une couche qui scintille, et un œil en couches : voir `gen-accessoires.py`.
const twinkle = (has, [[x]], t) => (has('c') ? 1 - clamp(t) * 0.35 * (1 + Math.sin(t * 3.1 + x)) : 1);
function layeredEye(n, add, c, high, s, { x, y, t, level, shout, blink }) {
  const big = 1 + 0.05 * level + 0.1 * shout, shut = blink ? 0.12 : 1, on = clamp(t);
  faceLayers('yeux', n, t, add, () => true, (has, points, first) => {
    const size = big * (has('g') ? 1 + 0.18 * level - 0.3 * shout : 1), side = has('m') ? s : 1, fall = has('y') ? (t * 0.45 + (s > 0 ? 0.5 : 0)) % 1 : 0;
    const [ox, oy] = has('p') ? [x * 9, y * 9] : [0, 0], alpha = twinkle(has, first, t) * (has('y') ? mixed(1, Math.sin(Math.min(1, fall * 1.15) * Math.PI), on) : 1);
    return { points: points.map(([a, b]) => [c + a * side * size + ox, high + (b * size + oy) * shut + on * fall * 34]), alpha };
  });
}
// Les yeux qui ont leur propre dessin.
function drawnEye(kind, add, c, high, s, { x, y, t, level, shout, blink }) {
  const big = 1 + 0.05 * level + 0.1 * shout, shut = blink ? 0.12 : 1, put = (points) => points.map(([a, b]) => [c + a * big, high + b * big * shut]);
  const oval = (rx, ry = rx, ox = 0, oy = 0, n = 28) => put(Array.from({ length: n }, (_, i) => [ox + Math.cos(i / n * TAU) * rx, oy + Math.sin(i / n * TAU) * ry]));
  if (kind === 'heart') {
    const beat = 1 + 0.07 * Math.sin(t * 5), heart = (r) => put(Array.from({ length: 32 }, (_, i) => { const a = i / 32 * TAU; return [16 * Math.sin(a) ** 3 / 16 * r * beat, -(13 * Math.cos(a) - 5 * Math.cos(2 * a) - 2 * Math.cos(3 * a) - Math.cos(4 * a)) / 16 * r * beat + r * 0.05]; }));
    add('ink', 0, heart(52)); add('red', 0, heart(40)); add('white', 0, oval(8, 6, -17 + x * 4, -15 + y * 4, 14));
  } else if (kind === 'star') {
    const star = (r) => put(Array.from({ length: 10 }, (_, i) => { const a = i / 10 * TAU - TAU / 4 + 0.1 * Math.sin(t * 2), q = i % 2 ? r * 0.56 : r; return [Math.cos(a) * q + x * 3, Math.sin(a) * q + 3 + y * 3]; }));
    add('ink', 0, star(60)); add('gold', 0, star(43));
  } else if (kind === 'cat') {
    add('ink', 0, oval(45)); add('green', 0, oval(37, 37, 0, 0, 27)); add('ink', 0, oval(7 + 9 * level + 8 * shout, 30, x * 16, y * 5, 20)); add('white', 0, oval(7, 6, -14, -17, 14));
  } else if (kind === 'spiral') {
    add('ink', 0, oval(45, 45, 0, 0, 27)); add('white', 0, oval(38, 38, 0, 0, 27));
    add('ink', 6, put(Array.from({ length: 34 }, (_, i) => { const k = i / 33, a = k * TAU * 2.3 - t * 2.4 * s; return [Math.cos(a) * (2 + 29 * k), Math.sin(a) * (2 + 29 * k)]; })));
  } else if (kind === 'sparkle') {
    add('ink', 0, oval(46, 46, 0, 0, 27)); add('white', 0, oval(16, 17, -13 + x * 7, -14 + y * 7, 18)); add('white', 0, oval(8, 8, 15 + x * 7, 14 + y * 7, 14)); add('white', 0, oval(4, 4, 19 + x * 7, -13 + y * 7, 10));
  } else if (kind === 'pearl') {
    add('ink', 0, oval(22, 23, x * 12, y * 10, 26)); add('white', 0, oval(6.5, 6.5, x * 12 - 7, y * 10 - 8, 14));
  } else if (!blink) for (const a of [-0.35, -0.75, -1.15]) add('ink', 9, put([[Math.cos(a) * 40 * s, Math.sin(a) * 40], [Math.cos(a + 0.12) * 60 * s, Math.sin(a + 0.12) * 60]]));
}
const facePath = ({ points, width }) => 'M' + points.map(([a, b]) => `${a.toFixed(1)} ${b.toFixed(1)}`).join('L') + (width ? '' : 'z');
const faceSvg = (parts) => parts.map((p) => [tintOf(p.tint), p.width, facePath(p)]).map(([[ink, alpha], width, d]) => (width ? `<path fill="none" stroke="${ink}"${alpha < 1 ? ` opacity="${alpha.toFixed(2)}"` : ''} stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" d="${d}"/>` : `<path fill="${ink}"${alpha < 1 ? ` opacity="${alpha.toFixed(2)}"` : ''} d="${d}"/>`)).join('');

const channels = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
function blend(a, b, k) {
  const [x, y] = [channels(a), channels(b)];
  return '#' + x.map((v, i) => Math.round(v + (y[i] - v) * clamp(k)).toString(16).padStart(2, '0')).join('');
}

// Une flamme au repos, en image vectorielle : pastilles, listes, tchat.
const STILLS = new Map();
let cuts = 0;
function flameSvg(key, shape, color, mood = 'calm', skin = '') {
  const id = [key, shape, color, mood, skin].join('|');
  let svg = STILLS.get(id);
  if (!svg) {
    const form = flameForm(key, shape, skin), now = { pose: POSES[mood] }, { matiere } = form.skin, parts = (when) => partsSvg(skinParts(form, when, mood, {}, now), flameInk(color, matiere));
    const fade = `matiere-${matiere}-${mood}-${color.slice(1)}`, stops = MATTER_STOPS.map((y) => `<stop offset="${((y - MATTER_STOPS[0]) / (FLAME_BASE - MATTER_STOPS[0])).toFixed(3)}" stop-color="${matterAt(color, matiere, y)}"/>`);
    // Des facettes s'arrêtent au bord de la flamme.
    const outline = flamePath(form, now), under = skinParts(form, 'under', mood, {}, now), facets = under.filter((p) => p.cut), edge = `taille-${++cuts}`, ink = flameInk(color, matiere);
    const gem = facets.length ? `<clipPath id="${edge}"><path class="body" d="${outline}"/></clipPath><g clip-path="url(#${edge})">${partsSvg(facets, ink)}</g>` : '';
    svg = '<svg viewBox="20 4 360 360" aria-hidden="true">' + (matiere ? `<linearGradient id="${fade}" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="${MATTER_STOPS[0]}" y2="${FLAME_BASE}">${stops.join('')}</linearGradient>` : '')
      + parts('behind') + `<path class="body" fill="${matiere ? `url(#${fade})` : color}" d="${outline}"/>` + gem + partsSvg(under.filter((p) => !p.cut), ink) + faceSvg(flameFace(form, mood, {}, now).map((p) => (p.tint === 'skin' ? { ...p, tint: [ink(p), 1] } : p))) + parts('over') + snoresSvg(now) + '</svg>';
    if (STILLS.size > 600) STILLS.clear();
    STILLS.set(id, svg);
  }
  return svg;
}

// --- Ce que je sais de quelqu'un ---------------------------------------------------
const levelOf = (db) => clamp((db + 46) / 36);
const shapeOf = (identity) => (S.shapes && S.shapes.get(identity)) || 0;
const skinFor = (identity) => earnedSkin(identity);
// Sa flamme dort : canal AFK, ou inactif depuis un moment sans parler.
const isAway = (u) => (!!S.afk.minutes && S.afk.channel === u.channel) || (S.asleep.has(u.id) && !S.talking.has(u.id));
const moodOf = (u) => (isAway(u) ? 'away' : u.deafened ? 'deaf' : u.muted ? 'mute' : S.talking.has(u.id) ? 'talking' : 'calm');
const voiceOf = (id) => (S.talking.has(id) ? S.levels.get(id) || 0 : null);
const still = () => !!S.settings.calm || matchMedia('(prefers-reduced-motion: reduce)').matches;

// --- Le lieu -------------------------------------------------------------------------
const PLACES = [['salon', tr('Salon')], ['toit', tr('Toit')], ['plage', tr('Plage')], ['chalet', tr('Chalet')], ['crete', tr('Crête')], ['arcade', tr('Arcade')], ['desert', tr('Désert')], ['jardin', tr('Jardin')], ['cabane', tr('Cabane')], ['orbite', tr('Orbite')], ['ocean', tr("Sous l'océan")]];
const HOURS = ['matin', 'jour', 'coucher', 'nuit'];
const RATIO = 1.5, KEEP_TOP = 0.13, KEEP_BOTTOM = 0.86, MINE = 8;
let plans = null;

// Le premier canal est au salon, celui des absents au chalet ; les autres se
// partagent le reste, sans deux voisins pareils.
function naturalPlace(id) {
  if (S.afk.channel === id) return 4;
  const rooms = [...S.channels.values()].filter((c) => !textOnly(c.id)).sort((a, b) => !!a.parent - !!b.parent || (a.position || 0) - (b.position || 0) || a.id - b.id);
  const i = rooms.findIndex((c) => c.id === id);
  return i <= 0 ? 1 : [8, 5, 6, 3, 2, 9, 7, 10, 4][(i - 1) % 9];
}
// Le lieu de ce canal s'impose-t-il à tout le monde ?
const placeLocked = (id) => !!S.lockedPlaces?.has(id);
function placeOf(id) {
  const own = S.settings.lobbyPlace || 0;
  if (own >= 1 && own <= PLACES.length && !placeLocked(id)) return own;
  // Un serveur plus récent peut avoir des lieux que cette page ne connaît pas.
  const given = S.places && S.places.get(id);
  return given && given <= PLACES.length ? given : naturalPlace(id);
}
function lobbyHour() {
  if (S.settings.lobbyLight === 1) return 14;
  if (S.settings.lobbyLight === 2) return 23;
  const now = new Date();
  return now.getHours() + now.getMinutes() / 60;
}
// Les deux images à mélanger pour cette heure, et la part de la seconde.
function lightAt(hour) {
  const steps = [[5.2, 3], [7.2, 0], [10.5, 1], [16.5, 1], [19.8, 2], [21.5, 3]];
  for (let i = 1; i < steps.length; i++) {
    const [from, a] = steps[i - 1], [to, b] = steps[i];
    if (hour >= from && hour < to) return [a, b, a === b ? 0 : Math.round((hour - from) / (to - from) * 16) / 16];
  }
  return [3, 3, 0];
}
function darkness(hour) {
  const dark = [0.45, 0, 0.55, 1], [a, b, k] = lightAt(hour);
  return dark[a] + (dark[b] - dark[a]) * k;
}
const PICTURES = new Map();
// `layer` : rien pour le décor, `sieges`, `loin` ou `feu`. `devant`, à la place
// de l'heure : ce qui passe devant l'écran.
function picture(place, hour, layer) {
  const name = `${PLACES[place - 1][0]}-${HOURS[hour] || hour}${layer ? '-' + layer : ''}`;
  let img = PICTURES.get(name);
  if (!img) {
    img = new Image();
    img.src = `lieux/${name}.webp`;
    img.onload = img.onerror = () => { lobby.stale = true; };
    PICTURES.set(name, img);
    // Trois lieux gardés, pas plus.
    if (PICTURES.size > 32) PICTURES.delete(PICTURES.keys().next().value);
  }
  return img;
}
// Chargée, ou absente : on ne l'attend plus.
const settled = (img) => img.complete;
const loaded = (img) => img.complete && img.naturalWidth > 0;

// L'image couvre toute la zone, en gardant l'écran et le premier rang.
// `up` : la vue remonte pour laisser la place à l'écran.
// Proximité d'un point du cadre, de 0 (au fond) à 1. Sans relevé, le bas est
// plus près.
function nearness(plan, x, y) {
  if (!plan.proche) return clamp((y - 0.2) / 0.8);
  const [w, h] = plan.grille, a = clamp((x - 0.5) / plan.marge + 0.5, 0, 0.9999) * w, b = clamp((y - 0.5) / plan.marge + 0.5, 0, 0.9999) * h, i = Math.floor(a), j = Math.floor(b), v = (p, q) => plan.proche[q * (w + 1) + p];
  return mixed(mixed(v(i, j), v(i + 1, j), a - i), mixed(v(i, j + 1), v(i + 1, j + 1), a - i), b - j);
}
// `look` dit où l'on regarde, de -1 à 1 : la vue glisse de ce côté, et chaque
// plan à sa vitesse. Mêmes règles que `View::cover` dans `lobby.rs`.
// `foot` : ce qu'il faut de place sous ma flamme.
function coverView(w, h, up = lobby.up, plan = plans.salon, look = [0, 0], foot = 40) {
  const width = Math.max(w, h * RATIO), tall = width / RATIO;
  const middle = (KEEP_TOP + KEEP_BOTTOM) / 2 * tall - h / 2, low = plan.sieges[MINE][1] / RATIO * width + foot - h;
  // Au besoin, on prend sur la marge de l'image.
  const g = plan.marge || 1, more = (g - 1) / 2, spare = Math.max(0, tall - h);
  const top = Math.max(clamp(middle * (1 - up), 0, spare), Math.min(low, spare + more * tall * 0.7)), left = (width - w) / 2;
  const room = (hidden, extra, most) => clamp((hidden + extra) / PAN_FRONT - 0.5, 0, most * width);
  const px = -look[0] * room(left, more * width, 0.13), py = -look[1] * (look[1] < 0 ? room(top, more * tall, 0.06) : room(tall - h - top, more * tall, 0.04));
  // Sans carte graphique, tout glisse d'un bloc.
  const flat = stage3d.broken, k = (x, y) => (flat ? PAN_BACK : mixed(PAN_BACK, PAN_FRONT, nearness(plan, x, y)));
  const still = (x, y, part = 0) => [x * width - left + px * part, y / RATIO * width - top + py * part];
  return { width, at: (x, y) => still(x, y, k(x, y)), still, left, top, tall, plan, marge: g };
}

// Plus il y a de monde, plus le cercle s'agrandit : de 0, les places du décor, à 1
// pour six personnes autour de moi, puis 2 quand le banc est plein. Sur un écran
// étroit, il s'arrête au bord. Mêmes règles que `crowd` et `seat_at` dans `lobby.rs`.
function crowdOf(others, plan, w, width) {
  const near = 0.5 - plan.sieges[2][0], far = 0.5 - plan.foule[0][2][0];
  return (clamp((others - 2) / 4) + clamp((others - 8) / 10)) * clamp((w / width / 2 - 0.045 - near) / (far - near));
}
function seatAt(plan, i, crowd) {
  const base = plan.sieges[i], [one, two] = plan.foule;
  if (!one[i] || !crowd) return base;
  return crowd < 1 ? base.map((v, n) => mixed(v, one[i][n], crowd)) : one[i].map((v, n) => mixed(v, two[i][n], crowd - 1));
}

// --- D'un lieu à l'autre --------------------------------------------------------------
// Le nouveau lieu s'ouvre depuis le feu de camp, et ce qui reste de l'ancien
// brûle par les bords. Mêmes règles que `journey.rs`.
const LASTS = 1.15, BURN = [150, 90];
const journey = { old: null, at: 0, from: 0, hole: null, char: null, fire: null };
// La dernière image de l'ancien lieu, avec ses gens.
function leavePlace(now) {
  const from = $('scene');
  if (!from.width || !from.height) return;
  const old = document.createElement('canvas');
  old.width = from.width; old.height = from.height; old.getContext('2d').drawImage(from, 0, 0);
  Object.assign(journey, { old, from: now, at: 0 });
}
// Où en est le feu : ce qu'on voit du nouveau lieu en un point, de 0 à 1.
function journeyNow(now, view, [hx, hy], w, h) {
  if (!journey.old || !journey.at) return null;
  const time = (now - journey.at) / 1000, part = clamp(time / LASTS), unit = view.width;
  const far = (dx, dy) => Math.hypot(dx, dy * (dy < 0 ? 0.8 : 1.15));
  const most = Math.max(...[[0, 0], [w, 0], [0, h], [w, h]].map(([x, y]) => far((x - hx) / unit, (y - hy) / unit)));
  const reach = part * part * (1.6 - 0.6 * part) * (most + 0.12), calm = Math.min(1, reach * 4);
  const edge = (x, y) => {
    const dx = (x - hx) / unit, dy = (y - hy) / unit;
    const tongues = 0.04 * Math.sin(dx * 21 + dy * 9 + time * 3) + 0.026 * Math.sin(dy * 19 - dx * 37 - time * 5) + 0.013 * Math.sin(dy * 71 + dx * 29 + time * 8);
    return (reach - far(dx, dy) + tongues * calm) / 0.022;
  };
  return { time, part, reach, unit, hx, hy, edge, shown: (x, y) => { const k = clamp(edge(x, y) * 0.5 + 0.5); return k * k * (3 - 2 * k); } };
}
function paintJourney(g, now, j, w, h) {
  if (!journey.old) return;
  if (!j) { g.drawImage(journey.old, 0, 0, w, h); return; }
  const [n, m] = BURN;
  for (const k of ['hole', 'char', 'fire']) if (!journey[k]) { journey[k] = document.createElement('canvas'); journey[k].width = n; journey[k].height = m; }
  const make = (k) => { const c = journey[k].getContext('2d'); return [c, c.createImageData(n, m)]; }, [hole, black, hot] = ['hole', 'char', 'fire'].map(make), bump = (e, at, wide) => Math.exp(-(((e - at) / wide) ** 2));
  for (let y = 0, i = 0; y < m; y++) for (let x = 0; x < n; x++, i += 4) {
    const e = j.edge((x + 0.5) / n * w, (y + 0.5) / m * h), k = clamp(e * 0.5 + 0.5);
    hole[1].data[i + 3] = 255 * k * k * (3 - 2 * k);
    if (e < -14 || e > 14) continue;
    const wide = bump(e, -0.4, 4.5) * 0.3, flame = bump(e, 0, 1.3), core = bump(e, 0.25, 0.5);
    black[1].data[i + 3] = 255 * bump(e, -2.6, 2.6) * 0.62 * (1 - flame);
    hot[1].data[i] = 255 * (wide + 0.95 * flame + 0.4 * core); hot[1].data[i + 1] = 255 * (0.34 * wide + 0.36 * flame + 0.55 * core); hot[1].data[i + 2] = 255 * (0.1 * wide + 0.06 * flame + 0.4 * core); hot[1].data[i + 3] = 255;
  }
  for (const [c, image] of [hole, black, hot]) c.putImageData(image, 0, 0);
  // On troue une copie : l'image d'origine sert encore.
  const { old } = journey, rest = (journey.rest ||= document.createElement('canvas'));
  if (rest.width !== old.width || rest.height !== old.height) { rest.width = old.width; rest.height = old.height; }
  const r = rest.getContext('2d');
  r.globalCompositeOperation = 'copy'; r.drawImage(old, 0, 0);
  r.globalCompositeOperation = 'destination-out'; r.drawImage(journey.hole, 0, 0, rest.width, rest.height);
  g.drawImage(rest, 0, 0, w, h);
  g.drawImage(journey.char, 0, 0, w, h);
  g.globalCompositeOperation = 'lighter'; g.drawImage(journey.fire, 0, 0, w, h); g.globalCompositeOperation = 'source-over';
  for (let i = 0; i < 44; i++) {
    const a = i * 2.399 + 0.6 * Math.sin(j.time * 2 + i), life = (j.time * (1.1 + 0.13 * (i % 5)) + i * 0.377) % 1, out = j.reach * (0.9 + 0.2 * (i * 0.618 % 1)), size = j.unit * (0.0022 + 0.0022 * (i * 0.271 % 1));
    glow(g, j.hx + Math.cos(a) * out * j.unit, j.hy + (Math.sin(a) * out * 0.95 - life * 0.07) * j.unit, size, size, '#ffb05a', Math.sin(life * Math.PI) * Math.sin(j.part * Math.PI));
  }
}

// --- L'écran du lieu -----------------------------------------------------------------
// Un meuble de l'endroit : un cadre de sa matière, deux pieds qui passent
// derrière le banc, et la lumière de l'image autour. Mêmes règles que `stand.rs`.
// `ROUND` : arrondi de l'image (`#viewer.inscene`) ; le cadre tourne autour du même centre.
const FRAME = 8, ROUND = 10, SCREEN_SIZE = 0.7, SMALLEST = 0.35, NARROWEST = 240;
const FRAMES = [['#7a5238'], ['#343842'], ['#c99a5a'], ['#91603a'], ['#74502f'], ['#241a3d', '#ff4fa3'], ['#b06a40'], ['#b23a2c'], ['#805c38'], ['#cdd6e2', '#6fe3ff'], ['#b98a44', '#6fe8dc']];
const FRONT_OF = [0.1, 0.28, 0.8, 0.36];
const inked = (color, by) => `rgb(${channels(color).map((v, i) => Math.round(clamp(v * by[i], 0, 255))).join(' ')})`;
const ambient = (night, k) => [0.56, 0.56, 0.4].map((loss) => k * (1 - loss * night));
// Hauteur du banc à cet endroit du cadre.
function benchAt(plan, x) {
  const b = plan.pied || [0.5, 0.5], at = clamp(x, 0, 0.9999) * (b.length - 1), i = Math.floor(at);
  return mixed(b[i], b[i + 1], at - i);
}
// Le bas de l'écran : au-dessus des flammes du fond, et du banc.
function floorOf(view) {
  const { plan } = view, crowns = plan.sieges.slice(0, MINE).map(([x, y, s]) => view.at(x, y)[1] - s * view.width * 0.86);
  return Math.min(view.at(0.5, benchAt(plan, 0.5))[1], ...crowns) - FRAME;
}
// Le banc, les coussins et les plantes, détourés dans le décor : ils se
// repeignent par-dessus les pieds.
function readFront(place, ground) {
  const mask = picture(place, 'devant');
  if (!loaded(mask)) return null;
  const c = document.createElement('canvas'), [x, y, w, h] = [FRONT_OF[0] * ground.width, FRONT_OF[1] * ground.height, FRONT_OF[2] * ground.width, FRONT_OF[3] * ground.height];
  c.width = Math.round(w); c.height = Math.round(h);
  const g = c.getContext('2d', { willReadFrequently: true });
  g.drawImage(mask, 0, 0, c.width, c.height);
  const pixels = g.getImageData(0, 0, c.width, c.height), d = pixels.data;
  for (let i = 0; i < d.length; i += 4) d[i + 3] = d[i];
  g.putImageData(pixels, 0, 0);
  g.globalCompositeOperation = 'source-in';
  g.drawImage(ground, x, y, w, h, 0, 0, c.width, c.height);
  return c;
}
// La lumière que jette l'image : sa couleur moyenne, jamais tout à fait noire.
const glare = { c: null, at: 0, mean: null, css: '#96a5d2' };
function screenLight(now) {
  const screen = chosenScreen();
  if (now - glare.at < 200 || screen.width < 2) return glare.css;
  glare.at = now;
  if (!glare.c) { glare.c = document.createElement('canvas'); glare.c.width = glare.c.height = 12; }
  const g = glare.c.getContext('2d', { willReadFrequently: true }), sum = [0, 0, 0];
  g.drawImage(screen, 0, 0, 12, 12);
  g.getImageData(0, 0, 12, 12).data.forEach((v, i) => { if (i % 4 < 3) sum[i % 4] += v / 144; });
  glare.mean = glare.mean ? glare.mean.map((v, i) => mixed(v, sum[i], 0.35)) : sum;
  // Par paliers : chaque teinte garde son halo tout prêt.
  const most = Math.max(1, ...glare.mean), lift = (v) => Math.round(Math.min(1, v / most * 0.75 + 0.25) * Math.min(255, 120 + most * 0.53) / 16) * 16;
  glare.css = '#' + glare.mean.map((v) => Math.min(255, lift(v)).toString(16).padStart(2, '0')).join('');
  return glare.css;
}
function paintLeg(g, view, r, x, place, night) {
  const at = (x - view.still(0, 0, PAN_BACK)[0]) / view.width, top = r.y + r.h + FRAME - 2, foot = view.at(at, benchAt(view.plan, at))[1] + 6, wide = clamp(r.w * 0.018, 5, 16);
  if (foot <= top) return;
  const by = ambient(night, 0.82), paint = g.createLinearGradient(x - wide / 2, 0, x + wide / 2, 0);
  for (const [i, k] of [[0, 0.45], [0.32, 1.12], [0.62, 0.92], [1, 0.38]]) paint.addColorStop(i, inked(FRAMES[place - 1][0], by.map((v) => v * k)));
  g.fillStyle = paint; g.fillRect(x - wide / 2, top, wide, foot - top);
  if (!lobby.front && lobby.ground) lobby.front = readFront(place, lobby.ground);
  if (!lobby.front) return;
  const m = view.marge, side = (v) => (v - 0.5) * m + 0.5, [fx, fy] = view.still(side(FRONT_OF[0]), side(FRONT_OF[1]), PAN_BACK);
  g.save(); g.beginPath(); g.rect(x - wide / 2 - 1, top + 2, wide + 2, foot - top - 1); g.clip();
  g.drawImage(lobby.front, fx, fy, FRONT_OF[2] * m * view.width, FRONT_OF[3] * m * view.width / RATIO); g.restore();
}
function paintStand(g, view, r, place, night, light, on) {
  for (const side of [-0.33, 0.33]) paintLeg(g, view, r, r.x + r.w * (0.5 + side), place, night);
  const [color, neon] = FRAMES[place - 1], by = ambient(night, 1), box = (grow, round, h = 0) => { g.beginPath(); g.roundRect(r.x - grow, r.y - grow, r.w + grow * 2, r.h + grow * 2 - h, round); };
  const shade = (blur, y, tint, times = 1) => { g.save(); g.shadowColor = tint; g.shadowBlur = blur * lobby.ratio; g.shadowOffsetY = y * lobby.ratio; g.fillStyle = inked(color, by.map((v) => v * 0.55)); box(FRAME, ROUND + FRAME); for (let i = 0; i < times; i++) g.fill(); g.restore(); };
  if (on > 0.01) {
    glow(g, r.x + r.w / 2, r.y + r.h / 2, r.w * 0.82, r.h * 0.95, light, (0.22 + 0.3 * night) * on);
    // Ce que l'image éclaire : le banc devant elle, puis le tapis. Le cadre se
    // pose dessus : une lumière coupée net ferait un trait dans le décor.
    const x = r.x + r.w / 2, y = r.y + r.h + FRAME, k = on * (0.1 + 0.22 * night);
    glow(g, x, y + view.width * 0.03, r.w * 0.8, view.width * 0.07, light, k);
    glow(g, x, y + view.width * 0.13, r.w * 0.6, view.width * 0.08, light, k * 0.7);
  }
  shade(18, 7, 'rgb(0 0 0 / .5)');
  if (neon) shade(16, 0, neon);
  g.fillStyle = inked(color, by); box(FRAME, ROUND + FRAME, 2.5); g.fill();
  if (neon) { g.strokeStyle = neon; g.lineWidth = 1.5; box(FRAME - 2.5, ROUND + FRAME - 2.5, 2.5); g.stroke(); }
  g.fillStyle = '#09090c'; box(2, ROUND + 2); g.fill();
}

// --- Peinture ------------------------------------------------------------------------
const GLOWS = new Map();
function glow(g, x, y, rx, ry, color, strength) {
  if (strength <= 0.01) return;
  let dot = GLOWS.get(color);
  if (!dot) {
    dot = document.createElement('canvas'); dot.width = dot.height = 128;
    const c = dot.getContext('2d'), r = c.createRadialGradient(64, 64, 0, 64, 64, 64), [a, b, d] = channels(color);
    r.addColorStop(0, `rgb(${a} ${b} ${d})`); r.addColorStop(0.4, `rgb(${a} ${b} ${d} / .46)`); r.addColorStop(1, `rgb(${a} ${b} ${d} / 0)`);
    c.fillStyle = r; c.fillRect(0, 0, 128, 128);
    if (GLOWS.size > 60) GLOWS.clear();
    GLOWS.set(color, dot);
  }
  g.globalCompositeOperation = 'lighter';
  g.globalAlpha = Math.min(1, strength);
  g.drawImage(dot, x - rx, y - ry, rx * 2, ry * 2);
  g.globalAlpha = 1;
  g.globalCompositeOperation = 'source-over';
}

// Le relief d'une flamme, dans son repère : le corps est un volume rond, que le
// ciel éclaire par le haut et le feu de camp par le côté. Mêmes règles que
// `Light` dans `flame.rs`.
function paintRelief(g, { sky, day, fx, fy, behind, warm, own }, low) {
  const bright = 0.9 + 0.14 * day, lit = 0.45 * own, part = 0.22 * (1 - own);
  const shade = (v) => 'rgb(' + sky.map((c) => Math.round(255 * clamp(mixed(v * bright, 1.04, lit) * mixed(1, c, part)))).join(' ') + ')';
  const cy = 246 + low, box = (fill, mode, alpha = 1) => { g.globalCompositeOperation = mode; g.globalAlpha = alpha; g.fillStyle = fill; g.fillRect(-60, -140, 520, 540); };
  const spot = (x, y, r, color, steps) => { const s = g.createRadialGradient(x, y, 0, x, y, r); for (const [at, a] of steps) s.addColorStop(at, `rgb(${color} / ${a})`); return s; };
  // L'ombre propre, douce, à l'opposé du ciel.
  const body = g.createRadialGradient(140, cy - 100, 10, 160, cy - 40, 265);
  [[0, 1.14], [0.35, 1.06], [0.62, 0.88], [0.85, 0.66], [1, 0.54]].forEach(([at, v]) => body.addColorStop(at, shade(v)));
  box(body, 'multiply');
  const foot = g.createLinearGradient(0, 300, 0, FLAME_BASE), dark = 0.2 * (1 - own);
  foot.addColorStop(0, 'rgb(0 0 0 / 0)'); foot.addColorStop(1, `rgb(0 0 0 / ${dark})`);
  box(foot, 'source-over');
  // Le feu : de face pour ceux d'en face, un liseré quand il est derrière.
  const glowing = '255 143 61';
  if (behind) {
    const rim = g.createRadialGradient(200 - fx * 46, cy + 10 - fy * 46, 96, 200 - fx * 46, cy + 10 - fy * 46, 214);
    rim.addColorStop(0, `rgb(${glowing} / 0)`); rim.addColorStop(1, `rgb(${glowing} / .8)`);
    box(rim, 'lighter', clamp(0.75 * warm));
  } else box(spot(200 + fx * 128, cy + 8 + fy * 118, 230, glowing, [[0, 0.62], [0.45, 0.26], [1, 0]]), 'lighter', clamp(warm));
  // Un reflet mat, là où la lumière du ciel frappe de face.
  box(spot(142, cy - 72, 74, '255 255 255', [[0, 0.17], [0.5, 0.07], [1, 0]]), 'source-over', 0.6 + 0.4 * day);
  g.globalCompositeOperation = 'source-over'; g.globalAlpha = 1;
}
// La couleur du décor autour de chaque siège : c'est sa lumière.
function readTones(ground, view, plan, wide, high) {
  const small = document.createElement('canvas'), W = 96, H = Math.max(1, Math.round(W * high / wide));
  small.width = W; small.height = H;
  const g = small.getContext('2d', { willReadFrequently: true });
  g.drawImage(ground, 0, 0, W, H);
  const px = g.getImageData(0, 0, W, H).data, k = W / wide;
  return plan.sieges.map(([x, y, size]) => {
    const [sx, sy] = view.at(x, y), far = size * view.width * 1.1, cx = sx, cy = sy - size * view.width * 0.6, sum = [0, 0, 0];
    let n = 0;
    for (let j = 0; j < 12; j++) for (let i = 0; i < 12; i++) {
      const ax = Math.floor((cx + (i / 5.5 - 1) * far) * k), ay = Math.floor((cy + (j / 5.5 - 1) * far) * k);
      if (ax < 0 || ay < 0 || ax >= W || ay >= H) continue;
      for (let c = 0; c < 3; c++) sum[c] += px[(ay * W + ax) * 4 + c] / 255;
      n++;
    }
    return n ? sum.map((v) => v / n) : [0.6, 0.6, 0.6];
  });
}
// L'ombre d'une flamme sur son siège.
let shadowDot = null;
function paintShadow(g, x, y, rx, ry, strength) {
  if (!shadowDot) {
    shadowDot = document.createElement('canvas'); shadowDot.width = shadowDot.height = 128;
    const c = shadowDot.getContext('2d'), r = c.createRadialGradient(64, 64, 0, 64, 64, 64);
    r.addColorStop(0, '#000'); r.addColorStop(0.55, 'rgb(0 0 0 / .72)'); r.addColorStop(1, 'rgb(0 0 0 / 0)');
    c.fillStyle = r; c.fillRect(0, 0, 128, 128);
  }
  g.globalAlpha = strength; g.drawImage(shadowDot, x - rx, y - ry, rx * 2, ry * 2); g.globalAlpha = 1;
}

// Peint une flamme dont le pied est en (x, y).
// `light` : ce qui l'éclaire là où elle est ; sans elle, la flamme reste plate.
function paintFlame(g, x, y, size, { form, now, mood, color, gaze, back, spin = 0, light }) {
  const shown = clamp(now.life * 9);
  if (!shown) return;
  const { t = 0, shout = 0 } = now, u = size / 400 * (1 + 0.38 * shout), shake = (Math.sin(t * 53) + Math.sin(t * 31) * 0.6) * shout * 7 * u;
  g.save();
  g.translate(x + shake, y); g.scale(u, u); g.translate(-200, -FLAME_BASE);
  const thin = Math.max(0.05, Math.cos(spin)), card = turnCard(back, spin);
  const open = clamp((now.life - 0.5) * 2.6), parts = (when) => {
    if (open <= 0.02) return;
    const all = skinParts(form, when, mood, gaze, now, back, spin), some = (cut) => {
      const own = all.filter((p) => !!p.cut === cut);
      if (!own.length) return;
      // Des facettes s'arrêtent au bord de la flamme.
      g.save(); if (cut) g.clip(shape);
      g.translate(200, 270); g.scale(open, open); g.translate(-200, -270);
      paintParts(g, own, { color, light, now, form, mood }, open, card); g.restore();
    };
    some(true); some(false);
  };
  // De dos, sa silhouette est le reflet de celle de face.
  const shape = new Path2D(), across = back ? -thin : thin;
  shape.addPath(new Path2D(flamePath(form, now)), new DOMMatrix([across, 0, 0, 1, 200 - 200 * across, 0]));
  parts('behind');
  g.globalAlpha = shown;
  g.fillStyle = bodyFill(g, color, form.skin.matiere);
  g.fill(shape);
  if (light) { g.save(); g.clip(shape); paintRelief(g, light, 368 * now.pose.sag * 0.35); g.restore(); }
  parts('under');
  if (!back && open > 0.02) {
    g.save(); g.translate(200, 270); g.scale(open * thin, open); g.translate(-200, -270);
    g.lineCap = g.lineJoin = 'round';
    for (const part of flameFace(form, mood, gaze, now)) {
      const { tint, width } = part, [ink, alpha] = tint === 'skin' ? [skinInk(part.points, color, form, light, now), 1] : tintOf(tint), path = new Path2D(facePath(part));
      g.globalAlpha = open * alpha;
      if (width) { g.strokeStyle = ink; g.lineWidth = width; g.stroke(path); } else { g.fillStyle = ink; g.fill(path); }
    }
    g.restore();
  }
  parts('over');
  paintSnores(g, now, open);
  g.restore();
}

// Une langue du feu, dont le pied est à l'origine.
function tongue(g, w, h, t, q) {
  const s = (k) => Math.sin(t * k + q) * w * 0.13, a = 1 + Math.sin(t * 5.3 + q) * 0.06;
  g.beginPath();
  g.moveTo(0, 4);
  g.bezierCurveTo(-w * 0.8, 4, -w * 1.05, -h * 0.18, -w * 0.86, -h * 0.34);
  g.quadraticCurveTo(-w * 0.7, -h * 0.46, -w * 0.62 + s(3.1), -h * 0.6 * (1 + Math.sin(t * 4.1 + q) * 0.12));
  g.quadraticCurveTo(-w * 0.36, -h * 0.5, -w * 0.32, -h * 0.42);
  g.quadraticCurveTo(-w * 0.2, -h * 0.7, s(2.3), -h * a);
  g.quadraticCurveTo(w * 0.3, -h * 0.72, w * 0.3, -h * 0.46);
  g.quadraticCurveTo(w * 0.46, -h * 0.5, w * 0.6 + s(3.7), -h * 0.66 * (1 + Math.sin(t * 4.7 + q + 2) * 0.12));
  g.quadraticCurveTo(w * 0.8, -h * 0.44, w * 0.9, -h * 0.3);
  g.bezierCurveTo(w * 1.04, -h * 0.14, w * 0.8, 4, 0, 4);
  g.fill();
}
// Le feu en volume : son éclat, sa hauteur, et ce qu'il occupe autour de son pied, en
// unités de la scène (de côté, au-dessus, en dessous).
const fireForce = (fire) => clamp((fire - 0.09) * 12), fireHigh = (fire) => 0.7 + 2.3 * fire;
const fireBox = ([wide, back, front], fire) => [wide * 1.12, fireHigh(fire) * 1.05 + back * 0.7, front + 0.05];
// Ses langues, du fond vers l'avant : leur pied dans le rond (de -1 à 1), et leur taille en
// parts du rond et du feu. Les mêmes que dans `feu.glsl`.
const LICKS = [[-0.46, 0.52, 0.46, 0.62], [0.48, 0.5, 0.46, 0.66], [0, 0.22, 0.62, 1], [-0.72, -0.02, 0.36, 0.46], [0.73, -0.04, 0.36, 0.42], [-0.34, -0.4, 0.46, 0.56], [0.36, -0.44, 0.44, 0.5]];
// `bed` : le rond à remplir (`foyer` dans places.json) ; sans lui, un feu étroit posé sur
// ses bûches. `own` : l'image calculée par la carte. Mêmes règles que `paint_fire` dans `lobby.rs`.
function paintFire(g, x, y, unit, fire, t, own, bed) {
  const k = unit / 75, high = fire * 170, w = 20 + fire * 44, embers = own ? 1 - fireForce(fire) : 1, flicker = 1 + 0.05 * Math.sin(t * 9) + 0.04 * Math.sin(t * 5.7), big = unit * (0.55 + fire * 0.6) * flicker;
  glow(g, x, y - high * k * 0.3, 3.4 * big, 2.5 * big, '#ff7a34', 0.1 + fire * 0.34);
  if (fire > 0.09 && own) { const [side, top, low] = fireBox(bed, fire).map((v) => v * unit); g.drawImage(own, x - side, y - top, side * 2, top + low); }
  else if (fire > 0.09) {
    const lick = (fx, fy, w, h, seed) => {
      for (const [a, c, color] of [[1, 1, '#ff502b'], [0.68, 0.68, '#ff8f3f'], [0.36, 0.38, '#ffd98a']]) {
        g.save(); g.translate(fx, fy); g.scale(k, k); g.fillStyle = color;
        tongue(g, w * a, h * c, t * (1 + a / 9), a * 5 + seed);
        g.restore();
      }
    };
    // À plat aussi, le feu va d'un bord à l'autre.
    if (bed) LICKS.forEach(([fx, fy, w, h], i) => lick(x + fx * bed[0] * unit, y - ((bed[1] - bed[2]) / 2 + fy * (bed[1] + bed[2]) / 2) * unit, w * bed[0] * 56, h * fireHigh(fire) * 68, i * 1.7));
    else lick(x, y, w, high, 0);
  }
  // Étincelles, puis braises quand le feu dort.
  const [sparks, wide, deep] = bed ? [bed[0] * 1.8, bed[0] * 1.35, (bed[1] + bed[2]) * 3.6] : [1, 1, 1];
  for (let i = 0; i < 14; i++) {
    const life = (t * (0.24 + 0.05 * (i % 4)) + i / 14) % 1, sx = (i * 37 % 60 - 30) * sparks + Math.sin(t * 1.7 + i) * 12 * life, sy = -high * 0.3 - life * (60 + fire * 190);
    const r = (1 - life) * 3.6 * Math.max(0.4, k) * Math.min(0.8, fire) * Math.sin(life * Math.PI);
    if (r > 0.2) glow(g, x + sx * k, y + sy * k, r * 2.6, r * 2.6, '#ffb066', 0.9);
    if (i < 9 && embers > 0) glow(g, x + (i - 4) * 11 * wide * k, y + (i * 5 % 4 - 1) * 4 * deep * k, 9 * k, 9 * k, '#ff502b', (0.25 + 0.45 * (0.5 + 0.5 * Math.sin(t * 1.3 + i * 2.1))) * embers);
  }
}

// Une voix se voit partout de la même façon : des points qui s'allument de bas en haut.
function paintEmbers(g, x, y, w, h, cols, rows, t, level, off) {
  const dx = w / cols, dy = h / rows, beat = Math.floor(t * 14);
  for (let i = 0; i < cols * rows; i++) {
    const col = i % cols, row = Math.floor(i / cols), at = cols > 1 ? col / (cols - 1) : 0.5;
    const tall = level * (0.42 + 0.58 * Math.exp(-((at - 0.42) ** 2) / 0.07)) * (0.62 + 0.38 * Math.sin(beat * 0.9 + col * 2.3)) * (rows + 0.6);
    const k = clamp(tall - row), lit = k > 0.1 || (!row && level > 0.03);
    g.fillStyle = lit ? blend('#ff502b', '#ffd08a', row / (rows - 0.4)) : off;
    g.beginPath(); g.arc(x + (col + 0.5) * dx, y + h - (row + 0.5) * dy, Math.min(dx, dy) * (lit ? 0.3 + 0.12 * Math.max(0.3, k) : 0.2), 0, TAU); g.fill();
  }
}

function pill(g, x, y, w, h, fill) { g.fillStyle = fill; g.beginPath(); g.roundRect(x, y, w, h, h / 2); g.fill(); }
const ICON_PATHS = new Map();
function paintIcon(g, name, x, y, size, color) {
  if (!ICON_PATHS.has(name)) ICON_PATHS.set(name, new Path2D(ICONS[name]));
  g.save(); g.translate(x - size / 2, y + size / 2); g.scale(size / 960, size / 960);
  g.fillStyle = color; g.fill(ICON_PATHS.get(name)); g.restore();
}
function clipText(g, text, room) {
  if (g.measureText(text).width <= room) return text;
  let cut = [...text];
  while (cut.length > 1 && g.measureText(cut.join('') + '…').width > room) cut.pop();
  return cut.join('') + '…';
}
// Du pied d'une flamme au milieu de son nom : il passe sous ce qui pend de sa
// tenue. Même règle que `plate_drop` dans `lobby.rs`.
const plateDrop = (form, size, sag = 0) => 21 + size * Math.max(0.06, hangOf(form.skin, sag));
// Ce qu'écrit le cartouche d'un nom, et la moitié de sa largeur.
function plateOf(g, box, name, mood, talking, muzzled, eye, aside) {
  const tight = box.w < 100, dots = talking && !tight && !aside;
  let marks = mood === 'mute' ? ['micOff'] : mood === 'deaf' ? ['headsetOff'] : mood === 'away' ? ['moon'] : muzzled ? ['micOff'] : [];
  if (aside) marks = ['whisper', ...marks];
  // Il regarde un stream : en couleur si c'est le mien.
  if (eye) marks.push('eye');
  if (tight) marks = marks.slice(0, 1);
  const extra = marks.length * 20 + (dots ? 24 : 0), pad = tight ? 8 : 12, gap = tight ? 2 : 6;
  g.font = '500 14px Rubik, sans-serif'; g.textBaseline = 'middle';
  const short = [...name].length > 18 ? [...name].slice(0, 18).join('') + '…' : name;
  const text = clipText(g, short, Math.max(16, box.w - 2 * (pad + gap) - extra)), wide = g.measureText(text).width, half = (wide + 2 * pad + extra) / 2;
  return { text, wide, half, pad, dots, marks, middle: (x) => clamp(x, box.x + half + gap, Math.max(box.x + half + gap, box.x + box.w - half - gap)) };
}
// Le nom d'une flamme, avec ses braises quand la personne parle. `y` : son milieu.
// `aside` : elle et moi nous chuchotons, tout le cartouche passe à l'orange.
function namePlate(g, box, x, y, name, mood, talking, muzzled, eye, level, t, show, aside) {
  const { text, wide, half, pad, dots, marks, middle } = plateOf(g, box, name, mood, talking, muzzled, eye, aside), cx = middle(x), cy = Math.min(y, box.y + box.h - 18);
  g.globalAlpha = show;
  pill(g, cx - half, cy - 13, half * 2, 26, aside ? '#ff502b' : 'rgb(20 21 24 / .92)');
  if (talking) { g.strokeStyle = '#ff502b'; g.lineWidth = 2; g.beginPath(); g.roundRect(cx - half - 1, cy - 14, half * 2 + 2, 28, 14); g.stroke(); }
  let left = cx - half + pad;
  g.fillStyle = aside ? '#141518' : '#fff'; g.fillText(text, left, cy + 1);
  left += wide + 6;
  if (dots) { paintEmbers(g, left, cy - 8, 16, 16, 4, 4, t, level, '#3b3c44'); left += 24; }
  for (const m of marks) { paintIcon(g, m, left + 7, cy, 15, aside ? '#141518' : m === 'moon' ? '#8fa3d9' : m !== 'eye' ? '#ffa8b8' : eye.mine ? '#ff502b' : '#c8c8c8'); left += 20; }
  g.globalAlpha = 1;
}

// Sous sa flamme, un nom peut couvrir quelqu'un : il passe alors au-dessus d'elle.
// Chacun vient avec ses deux milieux possibles, `low` et `high`, du fond vers l'avant.
// Rend 0 en dessous, 1 au-dessus, 2 un cran plus haut encore, par-dessus un autre nom ;
// `up` dit où il est déjà, pour ne pas hésiter. Même règle que `raised` dans `lobby.rs`.
const NAME_STEP = 28;
function raisedNames(list, h, screen) {
  const taken = [], common = (a, b) => Math.max(0, Math.min(a[2], b[2]) - Math.max(a[0], b[0])) * Math.max(0, Math.min(a[3], b[3]) - Math.max(a[1], b[1]));
  const plate = (n, y) => [n.cx - n.half, y - 13, n.cx + n.half, y + 13], body = (n, high) => [n.x - n.size * 0.34, n.y - n.size * high, n.x + n.size * 0.34, n.y];
  // Juste au-dessus de quelqu'un du fond, on le prendrait pour le sien.
  const hides = (n, r) => list.reduce((v, o) => v + (o === n ? 0 : common(r, body(o, o.y < n.y ? 1.2 : 0.78))), 0) + 2 * taken.reduce((v, o) => v + common(r, o), 0) + (screen ? 4 * common(r, screen) : 0);
  // Ceux de devant choisent d'abord.
  return [...list].reverse().map((n) => {
    const spots = [plate(n, Math.min(n.low, h - 18)), plate(n, n.high), plate(n, n.high - NAME_STEP)];
    let up = 0, least = Infinity;
    spots.forEach((r, i) => {
      const cost = hides(n, r) + 52 * n.half * (0.12 * i - (n.up === i ? 0.1 : 0));
      if ((!i || r[1] >= 4) && cost < least) { least = cost; up = i; }
    });
    taken.push(spots[up]);
    return up;
  }).reverse();
}

// --- La scène ---------------------------------------------------------------------------
const lobby = {
  people: new Map(), poked: new Map(), channel: 0, fire: 0.35, quiet: 0, heard: 0, heardAt: 0, last: 0, stale: true, ground: null, before: null, beforeAt: 0, key: '', spots: new Map(), up: 0, place: 0, crowd: null, grown: 0, size: 0, own: SCREEN_SIZE, against: 0, held: 0, heads: [], full: 0, whole: false, facing: false, front: null, look: [0, 0], turn: { at: [0, 0], from: null }, pointer: null, extras: {}, around: {}, wasAround: null, screen: null, tones: null, w: 0, h: 0, drawn: 0,
  // Un message écrit dans ce canal passe un instant au-dessus de la flamme. `go` : où mène un clic.
  say(id, text, go) {
    const p = this.people.get(id), line = text.split('\n')[0], short = [...line].slice(0, 48).join('');
    if (p && short.trim()) p.bubble = { text: short.length < text.trimEnd().length ? short + '…' : short, at: performance.now(), go };
  },
  // Un poke : la flamme s'anime, dans la scène comme dans les listes.
  poke(id, style = 0) {
    if (still()) return;
    this.poked.set(id, { style, at: performance.now() });
    for (const a of document.querySelectorAll(`.avatar[data-who="${id}"]`)) startleBadge(a, id);
  },
};
const chance = () => Math.random();
const ease = (v, to, rate, dt) => v + (to - v) * (1 - Math.exp(-dt * rate));
// Les animations d'un poke : nom, rareté (0 : gratuite) et durée. Même liste que
// `pokes.rs`, mêmes mouvements que `startle.rs` dans l'application.
const POKES = [["Sursaut", 0, 770], ["Tremblote", 0, 900], ["Pirouette", 1, 1000], ["Salto", 1, 950], ["Crêpe", 2, 1200], ["Ballon", 2, 1700], ["Fusée", 3, 1700], ["Coup de foudre", 3, 1300], ["Feu d'artifice", 4, 1900]], POKE_FAMILY = 33;
// Un bond en part de la taille, le plus haut dans une liste, la hauteur de la fusée,
// le moment où la foudre tombe, et du pied au milieu du corps.
const HOP = 0.3, LOW = 1.3, HIGH = 6.5, STRUCK = 0.12, MIDDLE = 0.42, REST = { style: 0, a: 0, shock: 0, lean: 0, hop: 0, top: HIGH, shift: 0, wide: 1, tall: 1, roll: 0, spin: 0 };
const part = (a, from, to) => clamp((a - from) / (to - from)), smooth = (k) => k * k * (3 - 2 * k), arc = (k) => 4 * k * (1 - k), rocket = (a) => HIGH * (part(a, 0.15, 0.45) ** 2 - part(a, 0.6, 0.88) ** 2);
// `a` : l'avancée, de 0 à 1. `hop` compte en bonds, `shift` en part de la taille.
function startleAt(style, a) {
  const { sin, cos, min, PI } = Math, left = 1 - a, s = { ...REST, style, a };
  if (style === 1) { // Tremblote.
    const force = min(1, a * 8) * left;
    s.shift = sin(a * 62) * 0.045 * force; s.roll = sin(a * 62 + 1) * 0.09 * force; s.shock = 0.6 * force;
  } else if (style === 2) { // Pirouette.
    s.spin = 4 * PI * smooth(a); s.hop = 0.7 * arc(a);
  } else if (style === 3) { // Salto.
    s.hop = 1.7 * arc(part(a, 0, 0.82)); s.roll = 2 * PI * smooth(part(a, 0.08, 0.76));
    s.tall = 1 - 0.22 * sin(part(a, 0.82, 1) * PI); s.wide = 2 - s.tall;
  } else if (style === 4) { // Crêpe : aplatie d'un coup, puis elle se déplie en rebondissant.
    const k = part(a, 0.42, 1), flat = part(a, 0, 0.1) ** 2 * cos(k * 5 * PI) * (1 - k) ** 4;
    s.tall = 1 - 0.68 * flat; s.wide = 1 + 0.62 * flat; s.shock = 0.7 * arc(k) * (1 - k);
  } else if (style === 5) { // Ballon : trois souffles, puis il se dégonfle en zigzag.
    const air = [0, 0.16, 0.32].reduce((sum, t) => sum + smooth(part(a, t, t + 0.12)), 0) / 3, k = part(a, 0.62, 1), sway = min(1, k * 6) * (1 - k);
    s.wide = 1 + 0.55 * air * (1 - k) ** 2; s.tall = 1 + 0.4 * air * (1 - k) ** 2;
    s.hop = 0.6 * smooth(part(a, 0.3, 0.6)) * (1 - k) + 1.2 * arc(k) * (1 - k);
    s.shift = sin(k * 22) * 0.16 * sway; s.roll = sin(k * 22 + 1) * 0.4 * sway;
  } else if (style === 6) { // Fusée.
    const flight = part(a, 0.15, 0.2) * (1 - part(a, 0.45, 0.6));
    s.hop = rocket(a); s.tall = 1 - 0.25 * part(a, 0, 0.15) * (1 - part(a, 0.15, 0.2)) + 0.14 * flight - 0.3 * sin(part(a, 0.88, 1) * PI);
    s.wide = 2 - s.tall; s.shift = sin(a * 95) * 0.02 * flight; s.shock = 0.8 * flight;
  } else if (style === 7) { // Coup de foudre.
    const force = a < STRUCK ? 0 : (1 - (a - STRUCK) / (1 - STRUCK)) ** 2;
    s.shock = force ** 0.5; s.shift = sin(a * 90) * 0.06 * force; s.tall = 1 - 0.32 * force ** 3; s.wide = 1 + 0.22 * force ** 3;
  } else if (style === 8) { // Feu d'artifice : elle saute de joie dessous.
    s.hop = 0.6 * arc((part(a, 0, 0.8) * 4) % 1); s.shock = 0.5 * arc(a);
  } else { // Sursaut : un bond, un petit rebond.
    s.shock = sin(min(1, a * 3.4) * PI / 2) * left ** 1.6; s.lean = sin(a * 30) * 0.7 * left ** 2; s.hop = a < 0.6 ? arc(a / 0.6) : 0.2 * arc((a - 0.6) / 0.4);
  }
  return s;
}
// L'animation commencée à cet instant, ou rien si elle est finie. `low` : pour une
// liste, où la place manque.
function startle(poke, low = false) {
  if (!poke || still()) return null;
  const a = (performance.now() - poke.at) / (POKES[poke.style] || POKES[0])[2];
  if (a >= 1) return null;
  const s = startleAt(poke.style, Math.max(0, a));
  if (low) { s.top = LOW; s.hop = Math.min(LOW, s.hop); }
  return s;
}
// Ajoute son tour à celui de la flamme : de dos la moitié du temps.
function startleTurn({ spin: more }, back = false, spin = 0) {
  if (!more) return { back, spin };
  const turn = 2 * Math.PI, angle = ((spin + (back ? Math.PI : 0) + more + Math.PI) % turn + turn) % turn - Math.PI;
  back = Math.abs(angle) > Math.PI / 2;
  spin = back ? angle - Math.PI * Math.sign(angle) : angle;
  // Bien de face ou bien de dos, malgré les arrondis.
  return { back, spin: Math.abs(spin) < 1e-4 ? 0 : spin };
}
// Déplace, bascule et étire ce que `paint` dessine d'une flamme posée en (x, y).
function startleBend(g, x, y, size, s, paint) {
  g.save();
  g.translate(x + s.shift * size, y - (s.hop * HOP + MIDDLE * s.tall) * size); g.rotate(s.roll); g.translate(0, MIDDLE * s.tall * size); g.scale(s.wide, s.tall); g.translate(-x, -y);
  paint();
  g.restore();
}
// Ce qui jaillit : place depuis le pied, rayon, couleur et force.
function startleDots({ style, a, top }) {
  const out = [], { sin, cos, PI } = Math, gold = '#ffd166';
  if (style === 6) for (let i = 0; i < 26; i++) { // La traînée de la fusée.
    const born = 0.15 + i * 0.012, k = (a - born) / 0.26;
    if (k >= 0 && k < 1) out.push([sin(i * 2.4) * (0.05 + 0.16 * k), 0.02 + 0.22 * k - Math.min(top, rocket(born)) * HOP, 0.045 + 0.05 * k, k < 0.35 ? gold : '#b8b2ac', 0.85 * (1 - k)]);
  }
  if (style === 7) { // Les étincelles de l'impact.
    const k = (a - STRUCK) / 0.4, far = 0.3 + 0.55 * (1 - (1 - k) ** 2);
    if (k >= 0 && k < 1) for (let i = 0; i < 10; i++) { const w = i * PI / 5 + 0.3; out.push([cos(w) * far, sin(w) * far * 0.8 - 0.5, 0.036 * (1 - 0.5 * k), gold, 1 - k]); }
  }
  if (style === 8) for (const [start, x, y, color] of [[0.1, -0.5, -1.15, gold], [0.28, 0.5, -1.25, '#ff6fa3'], [0.46, 0, -1.45, '#6fc3ff']]) { // Trois gerbes.
    const k = (a - start) / 0.5, full = 0.46 * (1 - (1 - k) ** 3);
    if (k >= 0 && k < 1) for (let i = 0; i < 18; i++) { const w = i * 2 * PI / 9 + start * 9, far = i < 9 ? full : full * 0.55; out.push([x + cos(w) * far, y + sin(w) * far + 0.22 * k * k, 0.042 * (1 - 0.6 * k), color, 1 - k * k]); }
  }
  return out;
}
function startlePaint(g, x, y, size, s) {
  g.save();
  g.translate(x, y); g.scale(size, size);
  for (const [dx, dy, r, color, force] of startleDots(s)) { g.globalAlpha = force; g.fillStyle = color; g.beginPath(); g.arc(dx, dy, r, 0, Math.PI * 2); g.fill(); }
  // L'éclair, de haut en bas : il clignote.
  const k = (s.a - 0.05) / 0.25;
  if (s.style === 7 && k >= 0 && k < 1) {
    const force = (1 - k * k) * (Math.floor(k * 5) === 1 ? 0.3 : 1), line = new Path2D('M.22-2.4L-.06-1.95.16-1.85-.12-1.4.1-1.3 0-.82');
    for (const [width, color, part] of [[0.13, '#ffd166', 0.35], [0.05, '#fff6d6', 1]]) { g.lineWidth = width; g.strokeStyle = color; g.globalAlpha = force * part; g.stroke(line); }
  }
  g.restore();
}
// Une flamme pokée dans une liste : son image laisse la place à un dessin animé,
// plus grand qu'elle.
function startleBadge(av, id) {
  for (const c of av.querySelectorAll('.startle')) c.remove();
  if (!startle(lobby.poked.get(id))) return;
  const canvas = document.createElement('canvas'), size = parseFloat(av.style.getPropertyValue('--size')) || 26;
  canvas.className = 'startle'; canvas.setAttribute('aria-hidden', 'true');
  av.classList.add('kindling'); av.append(canvas);
  const draw = () => {
    if (!canvas.isConnected) return;
    const s = startle(lobby.poked.get(id), true);
    if (!s) { canvas.remove(); av.classList.remove('kindling'); return; }
    paintStartled(canvas, av.dataset, size, s, S.clients.get(id));
    requestAnimationFrame(draw);
  };
  draw();
}
// `size` : le diamètre de la pastille ; la toile en fait cinq de haut et trois de large.
function paintStartled(canvas, { key, shape, color, skin }, size, s, u) {
  const dots = Math.min(2, devicePixelRatio || 1), g = canvas.getContext('2d'), w = Math.round(size * 3 * dots), h = Math.round(size * 5 * dots), mood = u ? moodOf(u) : 'calm';
  if (canvas.width !== w) { canvas.width = w; canvas.height = h; }
  g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, w, h); g.setTransform(dots, 0, 0, dots, size * dots, size * 3 * dots);
  // Le même cadre que `flameSvg`.
  const x = size * 0.497, y = size * 1.011, big = size * 1.111;
  startleBend(g, x, y, big, s, () => paintFlame(g, x, y, big, { form: flameForm(key, +shape, skin), now: { t: performance.now() / 1000 + 1, life: 1, level: 0, pose: POSES[mood], lean: s.lean, shock: s.shock }, mood, color, gaze: {}, ...startleTurn(s) }));
  startlePaint(g, x, y, big, s);
}

// Coussins et ombres : autour du feu, chaque secteur suit la présence de celui
// qui s'y assoit. Le décor ne change presque jamais : il est peint à part.
// Compose le décor et les coussins de ceux qui sont là, dans le repère de
// l'image : la vue la déplace ensuite.
function paintGround(place, light, view, plan, life, crowd, ratio) {
  const [a, b, k] = light, layers = [a, ...(k ? [b] : [])];
  if (!layers.every((h) => loaded(picture(place, h)))) return false;
  if (plan.loin && !['loin', 'feu'].flatMap((n) => layers.map((h) => picture(place, h, n))).every(settled)) return false;
  const made = document.createElement('canvas'), full = picture(place, a).naturalWidth, m = view.marge;
  const w = made.width = Math.min(full, Math.ceil(view.width * m * ratio / 160) * 160), h = made.height = Math.round(w / RATIO);
  // Entre deux heures, chaque image compte pour sa part, transparence comprise.
  const lay = (g, name) => {
    layers.forEach((hour, i) => { const img = picture(place, hour, name); if (!loaded(img)) return; g.globalCompositeOperation = i ? 'lighter' : 'source-over'; g.globalAlpha = i ? k : 1 - k; g.drawImage(img, 0, 0, w, h); });
    g.globalAlpha = 1; g.globalCompositeOperation = 'source-over';
  };
  const g = made.getContext('2d'), at = (x, y) => [((x - 0.5) / m + 0.5) * w, ((y - 0.5) / m + 0.5) * h];
  lay(g);
  const cover = document.createElement('canvas');
  cover.width = w; cover.height = h;
  const c = cover.getContext('2d');
  lay(c, 'sieges');
  const [fx, fy] = at(plan.feu[0], plan.feu[1]);
  // Chaque coussin est découpé dans son secteur, puis posé à sa place du moment.
  const around = plan.sieges.slice(0, MINE + 1).map(([x, y], i) => { const [px, py] = at(x, y); return [(Math.atan2(py - fy, px - fx) + TAU) % TAU, i]; }).sort((x, y) => x[0] - y[0]);
  const n = around.length, one = document.createElement('canvas'), o = one.getContext('2d');
  around.forEach(([angle, i], k) => {
    if (!life[i]) return;
    const [x, y, size] = plan.sieges[i], to = seatAt(plan, i, crowd), [x0, y0] = at(x - size * 0.75, y - size * 0.6), [x1, y1] = at(x + size * 0.75, y + size * 0.75), wide = x1 - x0, tall = y1 - y0;
    one.width = Math.ceil(wide); one.height = Math.ceil(tall);
    o.drawImage(cover, -x0, -y0);
    if (o.createConicGradient) {
      const before = (around[(k + n - 1) % n][0] - angle - TAU) % TAU / 2, after = (around[(k + 1) % n][0] - angle + TAU) % TAU / 2, start = angle + before - 0.03, fan = o.createConicGradient(start, fx - x0, fy - y0);
      for (const [turn, on] of [[0, 0], [0.06, 1], [after - before, 1], [after - before + 0.06, 0]]) fan.addColorStop(clamp(turn / TAU), `rgb(0 0 0 / ${on})`);
      o.globalCompositeOperation = 'destination-in';
      o.fillStyle = fan; o.fillRect(0, 0, one.width, one.height);
    }
    const [tx, ty] = at(to[0] - to[2] * 0.75, to[1] - to[2] * 0.6), grow = to[2] / size;
    g.globalAlpha = life[i]; g.drawImage(one, tx, ty, one.width * grow, one.height * grow);
  });
  g.globalAlpha = 1;
  lobby.ground = made;
  lobby.front = null;
  lobby.tones = readTones(made, { width: w / m, at }, plan, w, h);
  return true;
}
// Un plan de plus du lieu, mélangé à cette heure ; rien s'il n'en a pas.
function extraLayer(place, light, plan, name) {
  if (!plan.loin) return null;
  const [a, b, k] = light, key = [place, a, b, k, name].join(), kept = lobby.extras[name];
  if (kept && kept.key === key) return kept.image;
  const one = picture(place, a, name), two = k ? picture(place, b, name) : null;
  if (!loaded(one) || (two && !loaded(two))) return kept ? kept.image : null;
  const image = document.createElement('canvas'), g = image.getContext('2d');
  image.width = one.naturalWidth; image.height = one.naturalHeight; g.drawImage(one, 0, 0);
  if (two) { g.globalAlpha = k; g.drawImage(two, 0, 0); }
  lobby.extras[name] = { key, image };
  return image;
}
// Ce qui passe dans le ciel : nuages, oiseaux le jour, étoile filante la nuit.
function paintSky(g, x0, y0, unit, high, space, night, t) {
  // Au-dessus de l'atmosphère : ni nuages ni oiseaux, et il fait nuit à toute heure.
  if (space) night = 1;
  const at = (x, y) => [x0 + x * unit, y0 + y * high], puff = blend('#fff4e6', '#465086', night);
  for (let i = 0; i < (space ? 0 : 9); i++) {
    const x = (i * 0.381 + t * (0.0024 + 0.0003 * (i % 4))) % 1 * 1.3 - 0.15, y = 0.1 + 0.035 * (i * 7 % 6);
    for (const [dx, dy, r] of [[0, 0, 1], [0.028, 0.012, 0.8], [-0.03, 0.014, 0.7]]) glow(g, ...at(x + dx, y + dy), 0.062 * unit * r, 0.017 * unit * r, puff, 0.3 - 0.16 * night);
  }
  const k = t / 19 % 1 * 24;
  if (night > 0.7 && k < 1) for (let i = 0; i < 12; i++) {
    const back = k - i * 0.03, x = 0.15 + 0.7 * (Math.floor(t / 19) * 0.618 % 1);
    glow(g, ...at(x + back * 0.1, 0.05 + back * 0.16), unit * 0.0028, unit * 0.0028, '#ffffff', (1 - i / 12) * Math.sin(k * Math.PI));
  }
  if (night >= 0.3) return;
  g.strokeStyle = '#3a4052'; g.lineWidth = unit * 0.0012;
  for (let i = 0; i < 5; i++) {
    const [x, y] = at((t * 0.011 + 0.3) % 1 * 1.4 - 0.2 - 0.014 * i, 0.17 + 0.012 * Math.abs(i - 2) + 0.006 * Math.sin(t * 0.9 + i)), w = unit * 0.0052, flap = w * 0.8 * (0.4 + 0.6 * Math.sin(t * 7 + i * 1.3));
    g.beginPath(); g.moveTo(x - w, y - flap); g.lineTo(x, y); g.lineTo(x + w, y - flap); g.stroke();
  }
}
// --- Sous l'océan ------------------------------------------------------------------
// Ce qui vit derrière le dôme : les bêtes de `tools/gen-mer.py`, des bulles et des
// rayons. Mêmes chemins que `sea.rs`, lus dans `places.json`.
const part1 = (v) => v - Math.floor(v);
const hourly = (of, [a, b, k]) => of[a].map((v, i) => Math.round(mixed(v, of[b][i], k)));
// Les bêtes dans l'eau de cette heure : les plus lointaines s'y perdent.
function beastSheet(place, light, sea) {
  const key = [place, ...light].join(), kept = lobby.extras.betes;
  if (kept && kept.key === key) return kept.image;
  const all = picture(place, 'betes');
  if (!loaded(all)) return null;
  const image = document.createElement('canvas'), g = image.getContext('2d'), [w, h] = sea.feuille, [a, b, k] = light, day = mixed(sea.clarte[a], sea.clarte[b], k);
  image.width = w; image.height = h; g.drawImage(all, 0, 0);
  g.globalCompositeOperation = 'source-atop';
  for (const s of Object.values(sea.betes)) {
    const tall = Math.ceil(s.images / s.rang) * s.taille[1];
    if (!s.luit) { g.fillStyle = `rgb(0 0 0 / ${1 - day})`; g.fillRect(0, s.y, w, tall); }
    g.fillStyle = `rgb(${hourly(sea.eau, light).join(' ')} / ${s.voile})`; g.fillRect(0, s.y, w, tall);
  }
  lobby.extras.betes = { key, image };
  return image;
}
// Une bête, au milieu de (x, y). Entre deux images, la suivante se fond sur la première.
function putBeast(g, sheet, s, x, y, wide, way, tilt, beat) {
  const [w, h] = s.taille, tall = wide * h / w, step = beat * s.images, one = Math.floor(step) % s.images;
  g.save(); g.translate(x, y); g.rotate(tilt); g.scale(way < 0 ? -1 : 1, 1);
  for (const [n, k] of [[one, 1], [(one + 1) % s.images, step % 1]]) {
    g.globalAlpha = k;
    g.drawImage(sheet, n % s.rang * w + 0.5, s.y + Math.floor(n / s.rang) * h + 0.5, w - 1, h - 1, -wide / 2, -tall / 2, wide, tall);
  }
  g.restore();
}
function paintSea(g, frame, sea, sheet, light, t) {
  const [x0, y0, wide, high] = frame, sin = Math.sin, at = (x, y) => [x0 + x * wide, y0 + y * high];
  const push = (s, beat) => s.elan * sin((beat - 0.3) * TAU);
  paintRays(g, frame, sea, light, 7, 1, t);
  if (sheet) {
    for (const [kind, size, level, climb, secs, start, way, many, gap] of sea.passants) {
      const s = sea.betes[kind], k = part1(start + t / (secs * 1.7)) * 1.7, tilt = Math.atan(climb * high / (1.5 * wide)) * 2.5 * way;
      // Une fois passée, la bête reste un moment hors de vue.
      if (k > 1) continue;
      for (let i = 0; i < many; i++) {
        const beat = part1(t * (1 + 0.06 * (i % 5)) * s.rythme + start * 5 + i * 0.37);
        const dx = many > 1 ? (part1(i * 0.755 + 0.5) - 0.5) * gap + 0.006 * sin(t * 0.5 + i * 2.1) : 0, dy = many > 1 ? (part1(i * 0.57 + 0.5) - 0.5) * gap * 0.9 + 0.006 * sin(t * 0.7 + i * 1.3) : 0;
        const x = 1.5 * k - 0.25 + dx + push(s, beat), y = level + climb * (k - 0.5) + 0.008 * sin(t * 0.35 + start * 20) + dy;
        putBeast(g, sheet, s, ...at(way < 0 ? 1 - x : x, y), size * wide, way, tilt, beat);
      }
    }
    for (const [kind, size, x, secs, start] of sea.montants) {
      const s = sea.betes[kind], beat = part1(t * s.rythme + start * 5), sway = sin(t * 0.11 + start * 20);
      putBeast(g, sheet, s, ...at(x + 0.02 * sway, 1.05 - 1.3 * part1(start + t / secs) - push(s, beat)), size * wide, 1, 0.1 * sway, beat);
    }
  }
  const shine = hourly(sea.lueur, light).join(' ');
  sea.bulles.forEach((spring, s) => {
    for (let i = 0; i < 8; i++) {
      const k = part1(i * 0.618 + s * 0.23 + t * (0.045 + 0.006 * (i % 3))), force = 0.6 * Math.sqrt(Math.max(0, sin(k * Math.PI)));
      const [x, y] = at(spring + 0.016 * (part1(i * 0.377) - 0.5) + 0.005 * sin(k * 26 + i * 2), 0.82 - 0.86 * k), r = wide * (0.0013 + 0.0026 * part1(i * 0.73)) * (0.7 + 0.6 * k);
      g.beginPath(); g.arc(x, y, r * 0.92, 0, TAU);
      g.fillStyle = `rgb(${shine} / ${0.12 * force})`; g.fill();
      g.strokeStyle = `rgb(${shine} / ${0.75 * force})`; g.lineWidth = r * 0.25; g.stroke();
      glow(g, x - r * 0.36, y - r * 0.36, r * 0.42, r * 0.42, '#ffffff', force);
    }
  });
}
// Des rayons qui descendent de la surface et balancent avec la houle. Le même trait de
// lumière, préparé une fois par heure, est penché et étiré pour chacun.
function paintRays(g, [x0, y0, wide, high], sea, light, many, force, t) {
  const key = light.join();
  if (!lobby.extras.rai || lobby.extras.rai.key !== key) {
    const image = document.createElement('canvas'), c = image.getContext('2d'), shine = hourly(sea.lueur, light).join(' '), n = 32;
    image.width = 64; image.height = 256;
    // Il s'élargit en descendant, et s'efface sur les bords comme vers le fond.
    for (let y = 0; y < 256; y++) {
      const v = y / 256, half = n * (1 + 2.4 * v) / 3.4, k = (1 - v) ** 1.3, fan = c.createLinearGradient(n - half, 0, n + half, 0);
      fan.addColorStop(0, `rgb(${shine} / 0)`); fan.addColorStop(0.5, `rgb(${shine} / ${k})`); fan.addColorStop(1, `rgb(${shine} / 0)`);
      c.fillStyle = fan; c.fillRect(n - half, y, half * 2, 1);
    }
    lobby.extras.rai = { key, image };
  }
  g.save(); g.globalCompositeOperation = 'lighter';
  for (let i = 0; i < many; i++) {
    const top = 0.06 + 0.88 * (i + 0.5) / many + 0.025 * Math.sin(t * 0.07 + i * 1.9), lean = 0.1 + 0.035 * Math.sin(t * 0.05 + i), half = (0.016 + 0.016 * part1(i * 0.618)) * 3.4 * wide, pulse = 0.5 + 0.5 * Math.sin(t * 0.23 + i * 2.4), tall = 0.9 * high;
    g.save(); g.globalAlpha = (0.05 + 0.2 * pulse * pulse) * force;
    g.transform(1, 0, lean * wide / tall, 1, x0 + top * wide, y0 - 0.01 * high);
    g.drawImage(lobby.extras.rai.image, -half, 0, half * 2, tall); g.restore();
  }
  g.restore();
}
// Guirlandes qui scintillent, tasses qui fument, poussières dans la lumière.
function paintSmallLights(g, view, night, t) {
  const { plan, width: unit } = view;
  (plan.ampoules || []).forEach(([x, y], i) => {
    const slow = 0.5 + 0.5 * Math.sin(t * (0.7 + 0.13 * (i % 5)) + i * 2.4), r = unit * (0.016 + 0.008 * slow);
    glow(g, ...view.at(x, y), r, r, '#ffc070', (0.1 + 0.3 * slow * slow) * (0.15 + 0.85 * night));
  });
  for (const [x, y] of plan.vapeurs || []) for (let i = 0; i < 5; i++) {
    const k = (t * 0.16 + i / 5) % 1;
    glow(g, ...view.at(x + Math.sin(k * 7 + t * 0.8) * 0.004 * k, y - k * 0.055), (0.005 + 0.008 * k) * unit, (0.008 + 0.01 * k) * unit, '#fff0e0', 0.16 * Math.sin(k * Math.PI));
  }
  paintDrift(g, view, night, t);
}
// Ce qui flotte dans l'air du lieu. Mêmes mouvements que `drift` dans `lobby.rs`.
function paintDrift(g, view, night, t) {
  const { plan, width: unit } = view, sin = Math.sin;
  const petal = (x, y, rx, ry, angle) => { g.beginPath(); g.ellipse(...view.at(x, y), rx * unit, ry * unit, angle, 0, Math.PI * 2); g.fill(); };
  if (plan.air === 'neige') {
    g.fillStyle = `rgb(255 255 255 / ${0.85 - 0.25 * night})`;
    for (let i = 0; i < 110; i++) {
      const near = i % 4, r = 0.001 + 0.0004 * near;
      petal((i * 0.618 + t * 0.006) % 1 * 1.1 - 0.05 + 0.012 * sin(t * 0.8 + i * 1.7), (i * 0.377 + t * (0.022 + 0.008 * near)) % 1 * 1.1 - 0.05, r, r, 0);
    }
  } else if (plan.air === 'petales') {
    g.fillStyle = blend('#ffc6d8', '#b08cc4', night);
    for (let i = 0; i < 36; i++) {
      // En tournant, un pétale se montre de face puis par la tranche.
      const k = (i * 0.377 + t * (0.016 + 0.004 * (i % 3))) % 1, face = 0.35 + 0.65 * Math.abs(Math.cos(t * 1.3 + i));
      petal((i * 0.618 + k * 0.22) % 1 * 1.1 - 0.05 + 0.03 * sin(t * 0.5 + i * 1.7), k * 1.05 - 0.02, 0.0042, 0.0026 * face, t * (0.5 + 0.2 * (i % 3)) + i);
    }
  } else if (plan.air === 'lucioles' && night > 0.2) {
    for (let i = 0; i < 30; i++) {
      const at = view.at(0.5 + 0.47 * sin(i * 2.399 + t * 0.05) + 0.02 * sin(t * 0.7 + i), 0.3 + 0.5 * (i * 0.377 % 1) + 0.03 * sin(t * 0.45 + i * 2.1)), blink = (0.5 + 0.5 * sin(t * 0.9 + i * 1.9)) ** 3;
      glow(g, ...at, unit * 0.008, unit * 0.008, '#d8ff7a', 0.4 * blink * night);
      glow(g, ...at, unit * 0.0024, unit * 0.0024, '#d8ff7a', blink * night);
    }
  } else {
    // Le vent du large et du désert porte plus de grains, et plus vite.
    const [many, wind] = plan.air === 'poussiere' ? [40, 0.012] : [22, 0];
    for (let i = 0; i < many; i++) {
      const x = (((0.5 + 0.42 * sin(i * 2.399 + t * 0.03) + t * wind * (1 + i % 3)) % 1) + 1) % 1, edge = Math.min(1, (0.5 - Math.abs(x - 0.5)) * 12);
      glow(g, ...view.at(x, 0.62 - 0.45 * ((i * 0.377 + t * 0.008) % 1)), unit * 0.0022, unit * 0.0022, '#ffe2b8', 0.35 * (0.5 + 0.5 * sin(t * 0.6 + i * 1.9)) * edge);
    }
  }
}
// Le décor d'un instant, avec la lumière du feu qui vacille.
function paintScene(g, w, h, ratio, view, plan, place, light, night, t, fade) {
  // Le lointain et le feu changent d'heure avec le décor, pas avant lui.
  const { loin: far, feu: fire } = lobby.around, was = lobby.before && fade < 1 ? lobby.wasAround : null;
  if (far) {
    const [x0, y0, x1, y1] = plan.loin, [ax, ay] = view.still(x0, y0, PAN_FAR), [bx, by] = view.still(x1, y1, PAN_FAR);
    if (was && was.loin) { g.drawImage(was.loin, ax, ay, bx - ax, by - ay); g.globalAlpha = fade; }
    g.drawImage(far, ax, ay, bx - ax, by - ay); g.globalAlpha = 1;
    if (plan.mer) paintSea(g, [ax, ay, bx - ax, by - ay], plan.mer, beastSheet(place, light, plan.mer), light, t);
    else paintSky(g, ax, ay, bx - ax, by - ay, plan.espace, night, t);
  }
  const flicker = 0.9 + 0.06 * Math.sin(t * 9.1) * Math.sin(t * 3.3) + 0.05 * Math.sin(t * 5.7 + 1), force = Math.min(1, (0.25 + 1.1 * lobby.fire) * flicker);
  if (stage3d.ready()) {
    const layers = [];
    if (lobby.before && fade < 1) layers.push({ name: 'avant', image: lobby.before, force: 1 });
    layers.push({ name: 'decor', image: lobby.ground, force: fade });
    if (was && was.feu) layers.push({ name: 'feu-avant', image: was.feu, force: force * (1 - fade), light: true });
    if (fire) layers.push({ name: 'feu', image: fire, force: force * fade, light: true });
    stage3d.paint(w, h, ratio, view, layers);
    g.drawImage(stage3d.canvas, 0, 0, Math.round(w * ratio), Math.round(h * ratio), 0, 0, w, h);
  } else {
    const more = (view.marge - 1) / 2, [x, y] = view.at(-more, -more), wide = view.width * view.marge, tall = wide / RATIO;
    if (lobby.before && fade < 1) g.drawImage(lobby.before, x, y, wide, tall);
    g.globalAlpha = fade; g.drawImage(lobby.ground, x, y, wide, tall); g.globalAlpha = 1;
    if (fire || was) { g.globalCompositeOperation = 'lighter'; if (was && was.feu) { g.globalAlpha = force * (1 - fade); g.drawImage(was.feu, x, y, wide, tall); } g.globalAlpha = force * fade; if (fire) g.drawImage(fire, x, y, wide, tall); g.globalAlpha = 1; g.globalCompositeOperation = 'source-over'; }
  }
  paintSmallLights(g, view, night, t);
  if (plan.mer) {
    // Le dôme laisse entrer un peu de la lumière de l'eau.
    const [x0, y0] = view.at(0, -0.05), [x1, y1] = view.at(1, 0.95);
    paintRays(g, [x0, y0, x1 - x0, y1 - y0], plan.mer, light, 4, 0.45, t);
  }
}
// La vue suit à peine la souris, pour ne pas gêner, et on la fait glisser pour voir plus loin.
const SWAY = 0.06;
function turnView(dt, calm) {
  const { look, turn, pointer } = lobby, held = !!turn.from;
  let far = 0;
  for (const i of [0, 1]) {
    const goal = clamp(turn.at[i] + (pointer && !calm ? pointer[i] * SWAY : 0), -1, 1);
    look[i] = ease(look[i], goal, calm || held ? 30 : 2.5, dt);
    far = Math.max(far, Math.abs(goal - look[i]));
  }
  return far > 0.002;
}

// Une place pour chacun, jamais deux personnes sur la même. Qui est assis le
// reste ; un arrivant évite aussi, tant qu'il peut, une flamme qui s'éteint.
function seatAll(here) {
  const seats = plans.salon.sieges, view = coverView(lobby.w, lobby.h), ids = new Set(here.map((c) => c.id)), taken = new Set([MINE]), left = [];
  // Ceux qui sont restés passent avant ceux qui reviennent.
  for (const c of [...here].sort((a, b) => !!lobby.people.get(a.id)?.gone - !!lobby.people.get(b.id)?.gone)) {
    const p = lobby.people.get(c.id);
    if (c.id === S.me) { if (p) p.seat = MINE; } else if (p && p.seat < seats.length && !taken.has(p.seat)) taken.add(p.seat); else left.push(c.id);
  }
  const leaving = new Set([...lobby.people].filter(([id]) => !ids.has(id)).map(([, p]) => p.seat));
  // Sur un écran étroit, les places visibles d'abord.
  const shown = (i) => { const [x] = view.at(seats[i][0], 0); return x > 0 && x < lobby.w; };
  const found = new Map([[S.me, MINE]]);
  for (const id of left.sort((a, b) => a - b)) {
    const free = seats.map((_, i) => i).filter((i) => !taken.has(i)), quiet = free.filter((i) => !leaving.has(i));
    const seat = quiet.find(shown) ?? free.find(shown) ?? free[0] ?? seats.length, p = lobby.people.get(id);
    taken.add(seat); found.set(id, seat);
    if (p) p.seat = seat;
  }
  return found;
}

// Un cri : une voix très forte, ou bien plus forte que d'habitude chez cette
// personne, car chacun a son micro. Mêmes règles que `Cry` dans `lobby.rs`.
function hearCry(c, voice, dt) {
  c.held = ease(c.held, voice || 0, 11, dt);
  const goal = clamp(Math.max((c.held - 0.82) / 0.07, Math.min((c.held - c.usual - 0.18) / 0.1, (c.held - 0.5) / 0.08)));
  c.now = ease(c.now, goal, goal > c.now ? 14 : 3.2, dt);
  if (voice > 0.15) c.usual = ease(c.usual, clamp(voice, 0.2, 0.8), 0.22 * (1 - 0.9 * goal), dt);
}

function lobbyPeople(dt) {
  const mine = myChannel(), here = peopleIn(mine).sort((a, b) => a.id - b.id), calm = still();
  if (lobby.channel !== mine) { lobby.people.clear(); lobby.heard = 0; lobby.fire = 0.35; lobby.crowd = null; lobby.channel = mine; }
  const found = seatAll(here);
  for (const p of lobby.people.values()) p.gone = true;
  let sum = 0;
  for (const c of here) {
    let p = lobby.people.get(c.id);
    if (!p) {
      p = { seat: found.get(c.id), life: calm ? 1 : 0, level: 0, smooth: 0, spoke: -9e9, near: 0, pose: { ...POSES.calm }, turn: +lobby.facing, gx: 0, gy: 0, aim: 0, lean: 0, blink: 2 + chance() * 4, cry: { usual: 0.58, held: 0, now: 0 }, gum: newGum(), base: null, at: null, up: null, raise: 0, bubble: null };
      lobby.people.set(c.id, p);
    }
    p.gone = false;
    p.form = flameForm(c.identity, shapeOf(c.identity), skinFor(c.identity));
    p.name = c.nickname;
    p.color = badgeColor(c.nickname, lookOf(c.identity));
    p.mood = moodOf(c);
    chewGum(p.gum, p.mood === 'talking', dt);
    const voice = voiceOf(c.id);
    p.level = ease(p.level, voice === null ? 0 : 0.16 + 0.84 * voice, voice === null ? 8 : 16, dt);
    hearCry(p.cry, voice, dt);
    if (voice !== null) p.spoke = performance.now();
    sum += p.level;
  }
  lobby.quiet = sum > 0.1 ? 0 : lobby.quiet + dt;
  lobby.fire = ease(lobby.fire, !here.length ? 0 : lobby.quiet > 5 ? 0.16 : Math.min(1, 0.34 + sum * 0.24), 2.2, dt);
  // On regarde qui parle le plus fort, sans changer sans cesse.
  const loud = [...lobby.people].filter(([, p]) => p.mood === 'talking' && !p.gone).sort((a, b) => b[1].level - a[1].level)[0], now = performance.now();
  if (loud ? loud[0] !== lobby.heard && now - lobby.heardAt > 500 : lobby.heard && now - lobby.heardAt > 1500) { lobby.heard = loud ? loud[0] : 0; lobby.heardAt = now; }
  return { here, sum };
}

// Une zone à cliquer par personne : clavier, lecteur d'écran et menus.
function lobbySpot(u, x, y, w, h) {
  let b = lobby.spots.get(u.id);
  if (!b) {
    b = el('button', u.id === S.me ? 'spot mine' : 'spot'); b.type = 'button';
    if (u.id === S.me) b.onclick = (ev) => { if (ev.shiftKey) pick(u); else lobby.facing = !lobby.facing; }; else onPerson(b, u);
    b.oncontextmenu = (ev) => { ev.preventDefault(); const c = S.clients.get(u.id); if (c && (c.id !== S.me || grouped(c.id))) userMenu(c, ev); };
    $('spots').append(b);
    lobby.spots.set(u.id, b);
  }
  b.classList.toggle('picked', S.picked.has(u.id));
  const name = u.id === S.me ? tr('Te retourner') : u.nickname;
  if (b.dataset.name !== name) { b.dataset.name = name; if (u.id === S.me) b.title = name; b.setAttribute('aria-label', name); }
  const css = `left:${Math.round(x)}px;top:${Math.round(y)}px;width:${Math.round(w)}px;height:${Math.round(h)}px`;
  if (b.dataset.css !== css) { b.dataset.css = css; b.style.cssText = css; }
  b.seen = lobby.drawn;
  return b;
}

// Ce qu'on vient d'écrire au-dessus d'une flamme : un clic y mène dans le tchat.
function saidSpot(id, said, x, y, w, h) {
  const key = 's' + id;
  let b = lobby.spots.get(key);
  if (!b) { b = el('button', 'spot said'); b.type = 'button'; $('spots').append(b); lobby.spots.set(key, b); }
  b.onclick = (ev) => { ev.stopPropagation(); said.at = -Infinity; said.go(); };
  if (b.dataset.said !== said.text) { b.dataset.said = said.text; b.title = tr('Voir le message'); b.setAttribute('aria-label', `${tr('Voir le message')} : ${said.text}`); }
  const css = `left:${Math.round(x)}px;top:${Math.round(y)}px;width:${Math.round(w)}px;height:${Math.round(h)}px`;
  if (b.dataset.css !== css) { b.dataset.css = css; b.style.cssText = css; }
  b.seen = lobby.drawn;
  return b;
}

function drawLobby(stamp) {
  requestAnimationFrame(drawLobby);
  if ($('app').hidden || !S.clients.has(S.me)) return perchAlerts(0, 0);
  tuckViewer();
  $('on-air').hidden = !(S.muted && onAir());
  stirBadges(stamp);
  const stage = $('stage'), canvas = $('scene');
  if (!plans || !stage.offsetParent || !stage.clientWidth || !stage.clientHeight) return perchAlerts(0, 0);
  const band = stage.classList.contains('band');
  // Personne ne parle : la bande respire, plus lentement.
  if (stamp - lobby.drawn < (lobby.busy ? 12 : 31)) return;
  const dt = lobby.drawn ? Math.min(0.1, (stamp - lobby.drawn) / 1000) : 0, t = still() ? 0 : stamp / 1000 + 1;
  lobby.drawn = stamp;
  const ratio = Math.min(2, devicePixelRatio || 1), w = stage.clientWidth, h = stage.clientHeight;
  if (lobby.w !== w || lobby.h !== h || lobby.ratio !== ratio) { Object.assign(lobby, { w, h, ratio, stale: true, before: null }); canvas.width = Math.round(w * ratio); canvas.height = Math.round(h * ratio); }
  const { here, sum } = lobbyPeople(dt), g = canvas.getContext('2d');
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  lobby.heads = [];
  if (band) drawBand(g, here, w, h, t, dt); else drawScene(g, here, sum, w, h, ratio, t, dt);
  for (const [id, b] of lobby.spots) if (b.seen !== lobby.drawn) { b.remove(); lobby.spots.delete(id); }
  perchAlerts(w, h);
}

// Un message privé ou un poke se montre au-dessus d'une flamme de la scène : celle
// de qui me l'envoie s'il est là, sinon la mienne. Sans place pour elle, l'alerte
// reste dans son coin. Mêmes règles que `perch.rs` dans l'application.
const PERCH = { gap: 6, edge: 8, tail: 8 };
function perchSpot(x, y, wide, tall, w, h, taken) {
  const { gap, edge, tail } = PERCH;
  if (wide > w - 2 * edge || tall + tail > h - 2 * edge) return null;
  const left = clamp(x - wide / 2, edge, w - edge - wide);
  let top = clamp(y - tail - tall, edge, h - edge - tail - tall);
  for (let under; (under = taken.find((r) => left < r.left + r.wide + gap && r.left < left + wide + gap && top < r.top + r.tall + gap && r.top < top + tall + gap));) top = under.top - gap - tall;
  return top < edge ? null : { left, top, wide, tall };
}
function perchAlerts(w, h) {
  const notes = shownAlerts().filter((t) => t.dataset.alert === 'private' || t.dataset.alert === 'poke');
  if (!notes.length) return;
  const show = w && $('modal').hidden, box = show && $('stage').getBoundingClientRect(), taken = [], head = (id) => lobby.heads.find((p) => p.id === id);
  for (const t of notes) {
    const at = show && (head(+t.dataset.who.replace('d', '')) || head(S.me));
    // Posée sur la flamme qu'on vient de poker, elle cacherait l'animation : elle attend la fin.
    const waits = !!at && t.dataset.alert === 'poke' && !!startle(lobby.poked.get(at.id));
    t.classList.toggle('waits', waits);
    if (waits) continue;
    t.classList.toggle('perched', !!at);
    const spot = at && perchSpot(at.x, at.y, t.offsetWidth, t.offsetHeight, w, h, taken);
    if (!spot) { t.classList.remove('perched'); t.style.left = t.style.top = ''; continue; }
    taken.push(spot);
    t.style.left = Math.round(box.left + spot.left) + 'px'; t.style.top = Math.round(box.top + spot.top) + 'px';
    t.style.setProperty('--tip', Math.round(clamp(at.x - spot.left, 26, spot.wide - 26)) + 'px');
  }
}

// Taille de l'écran : celle que le canal donne à tous, sauf si j'ai choisi la
// mienne depuis.
function screenGoal(now) {
  const shared = S.screenSizes?.get(myChannel());
  return now < lobby.held || !shared || shared === lobby.against ? lobby.own : clamp(shared / 100, SMALLEST, 1);
}

// Le dernier message de quelqu'un, un instant au-dessus de sa flamme.
// `lift` : la place que prend son nom quand il est au-dessus d'elle.
function paintBubble(g, id, p, x, y, size, lift, w, now, dt) {
  if (p.bubble && now - p.bubble.at > 4500) p.bubble = null;
  if (!p.bubble) return false;
  g.font = '400 14px Rubik, sans-serif'; g.textBaseline = 'middle';
  const text = clipText(g, p.bubble.text, w - 48), half = g.measureText(text).width / 2 + 12, bx = clamp(x, half + 8, w - half - 8), by = Math.max(24, y - size * 1.05 - 20 - lift);
  // Sous la souris, elle ne part pas toute seule.
  if (p.bubble.go && saidSpot(id, p.bubble, bx - half, by - 15, half * 2, 30).matches(':hover, :focus-visible')) p.bubble.at += dt * 1000;
  pill(g, bx - half, by - 15, half * 2, 30, '#f4f4f6');
  g.fillStyle = '#141518'; g.fillText(text, bx - half + 12, by + 1);
  return true;
}

function drawScene(g, here, sum, w, h, ratio, t, dt) {
  const place = placeOf(myChannel()), now = performance.now(), calm = still();
  // On quitte un lieu : son image reste, puis brûle quand le suivant est prêt.
  if (lobby.place && lobby.place !== place && lobby.ground && !calm) leavePlace(now);
  lobby.place = place;
  const plan = plans[PLACES[place - 1][0]], hour = lobbyHour(), night = darkness(hour), light = lightAt(hour);
  // On regarde un partage ici : la vue remonte un peu pour lui faire de la place.
  const watched = !!S.watching && !$('viewer').hidden && $('viewer').classList.contains('inscene'), screen = chosenScreen();
  const waiting = proposed(here), sharing = waiting[0], head = w < 700 ? 60 : 20;
  // Elle monte d'un coup, quelle que soit la taille de l'écran : le décor ne
  // bouge pas quand on tire un coin. En plein écran, mes commandes flottent en bas.
  // Mon nom garde sa place en bas ; en plein écran, mes commandes y flottent aussi.
  const my = lobby.people.get(S.me), foot = (lobby.whole ? 96 : 18) + (my ? plateDrop(my.form, plan.sieges[MINE][2] * Math.max(w, h * RATIO)) : 22), top = floorOf(coverView(w, h, 1, plan, [0, 0], foot));
  const shape = watched && (S.wall.length < 2 || solo) && screen.width > 1 && screen.height > 1 ? clamp(screen.width / screen.height, 0.6, 3.6) : 16 / 9;
  // Tant qu'on ne regarde rien, l'écran reste petit et laisse le décor.
  lobby.grown = calm ? +watched : ease(lobby.grown, +watched, 9, dt);
  // Mon coin suit la souris ; chez les autres, l'écran le rejoint en douceur.
  const goal = screenGoal(now), pulling = watched && $('viewer').classList.contains('sizing'), growing = !pulling && Math.abs(goal - lobby.size) > 0.0005;
  lobby.size = calm || !lobby.size || !growing ? goal : ease(lobby.size, goal, 12, dt);
  const full = Math.min(w - 48, Math.max(110, top - head) * shape), size = mixed(Math.min(0.5, lobby.size), lobby.size, lobby.grown), wide = Math.max(full * size, Math.min(full, NARROWEST)), tall = wide / shape;
  const up = +watched, lift = Math.abs(lobby.up - up) > 0.004 || Math.abs(lobby.grown - watched) > 0.004;
  lobby.up = calm || !lift ? up : ease(lobby.up, up, 7, dt);
  const turning = !pulling && turnView(dt, calm), view = coverView(w, h, lobby.up, plan, lobby.look, foot);
  // Le cercle s'agrandit avec le monde. Les coussins et les flammes avancent du même
  // pas, d'un point au plus.
  const wider = crowdOf(here.length - 1, plan, w, view.width), spreading = !calm && lobby.crowd !== null && Math.abs(wider - lobby.crowd) > 0.003;
  lobby.crowd = spreading ? ease(lobby.crowd, wider, 3.5, dt) : wider;
  const crowd = Math.round(lobby.crowd * 96) / 96;
  // Décor.
  const life = Array(MINE + 1).fill(0);
  for (const p of lobby.people.values()) if (p.seat <= MINE) life[p.seat] = Math.max(life[p.seat], Math.round(clamp(p.life) * 16) / 16);
  const where = [place, ...light].join(), key = where + '|' + life.join() + '|' + crowd + '|' + Math.ceil(view.width * ratio / 160);
  if (lobby.stale || lobby.key !== key) {
    const old = lobby.ground, around = lobby.around;
    if (paintGround(place, light, view, plan, life, crowd, ratio)) {
      if (journey.old) { if (!journey.at) { journey.at = now; lobby.fire = 1; } } else if (old && lobby.where && lobby.where !== where && !calm) { lobby.before = old; lobby.beforeAt = now; lobby.wasAround = around; }
      lobby.around = { loin: extraLayer(place, light, plan, 'loin'), feu: extraLayer(place, light, plan, 'feu') };
      Object.assign(lobby, { key, where, stale: false });
    }
  }
  // Un lieu trop long à venir : on n'attend plus.
  if (journey.old && (journey.at ? now - journey.at > LASTS * 1000 : now - journey.from > 2500)) journey.old = null;
  const voyage = journeyNow(now, view, view.at(plan.feu[0], plan.feu[1]), w, h);
  g.fillStyle = '#2b2321'; g.fillRect(0, 0, w, h);
  const fade = lobby.before ? (now - lobby.beforeAt) / 600 : 1;
  if (fade >= 1) lobby.before = null;
  if (lobby.ground) paintScene(g, w, h, ratio, view, plan, place, light, night, t, clamp(fade));
  const go = $('scene-watch');
  go.hidden = !sharing || watched;
  lobby.screen = null;
  let looked = null, stand = null;
  if (sharing || watched) {
    // Debout derrière le banc, sans sortir de la scène.
    const half = wide / 2 + FRAME + 4, x = clamp(view.at(0.5, benchAt(plan, 0.5))[0], half, Math.max(half, w - half));
    const snap = growing ? (v) => v : Math.round, r = { x: snap(x - wide / 2), y: snap(Math.max(FRAME + 4, floorOf(view) - tall)), w: snap(wide), h: snap(tall) };
    lobby.full = full; stand = [r.x - FRAME, r.y - FRAME, r.x + r.w + FRAME, r.y + r.h + FRAME];
    if (watched) { lobby.screen = r; looked = [r.x + r.w / 2, r.y + r.h / 2]; }
    paintStand(g, view, r, place, night, watched ? screenLight(now) : glare.css, lobby.grown);
    if (sharing && !watched) {
      g.font = '400 14px Rubik, sans-serif'; g.textBaseline = 'middle'; g.fillStyle = '#c8c8c8';
      const roomy = r.h >= 90, many = waiting.length > 1, text = clipText(g, many ? tr`${waiting.length} personnes partagent leur écran` : tr`${sharing.nickname} partage son écran`, r.w - 24);
      if (roomy) g.fillText(text, x - g.measureText(text).width / 2, r.y + r.h / 2 - 24);
      layWatch(waiting, x, r.y + r.h / 2 + (roomy ? 14 : 0));
    }
  }
  layScreen();
  // Le feu, et la lumière que les voix jettent autour d'elles.
  const [fx, fy] = view.at(plan.feu[0], plan.feu[1]), unit = plan.feu[2] * view.width;
  for (const p of lobby.people.values()) {
    if (!p.at) continue;
    const [x, y] = view.at(p.at[0], p.at[1]), size = p.at[2] * view.width, k = p.near * (0.12 + 0.3 * p.smooth) * (0.45 + 0.55 * night);
    glow(g, x, y, 1.5 * size, 0.6 * size, p.color, k);
    glow(g, x, y - size * 0.35, 1.15 * size, 1.1 * size, p.color, k * 0.7);
  }
  const heard = lobby.people.get(lobby.heard);
  let voice = null;
  if (heard && heard.at) { const [x, y] = view.at(heard.at[0], heard.at[1]); voice = [x, y - heard.at[2] * view.width * 0.4]; }
  let moving = !!lobby.before || !!journey.old || lift || turning || spreading, fireDone = false;
  const names = [], drawn = [], solid = S.settings.solid !== false && stage3d.ready() && !!stage3d.flames, putFire = () => { fireDone = true; drawn.push({ fire: true }); };
  for (const [id, p] of [...lobby.people].sort((a, b) => (a[1].at ? a[1].at[1] : 0) - (b[1].at ? b[1].at[1] : 0))) {
    const seat = plan.sieges[p.seat];
    if (!seat) continue;
    const me = id === S.me, u = S.clients.get(id);
    // Un arrivant s'allume quand le nouveau lieu atteint sa place.
    const ready = !journey.old || (voyage && voyage.shown(...view.at(seat[0], seat[1])) > 0.5);
    if (calm) p.life = +!p.gone; else if (p.gone || ready || p.life > 0.5) p.life = ease(p.life, +!p.gone, 3.8, dt);
    const poked = startle(lobby.poked.get(id)), pose = poked || REST;
    if (p.life < 0.98 || poked || p.bubble) moving = true;
    p.base = p.base ? p.base.map((v, i) => ease(v, seat[i], 4.5, dt)) : [...seat];
    const spread = seatAt(plan, p.seat, crowd);
    p.at = p.base.map((v, i) => v + spread[i] - seat[i]);
    if (!fireDone && p.at[1] > plan.feu[1]) putFire();
    const [x, y] = view.at(p.at[0], p.at[1]), size = p.at[2] * view.width;
    p.smooth = ease(p.smooth, p.level, p.level > p.smooth ? 14 : 6, dt);
    p.near = ease(p.near, +(now - p.spoke < 1200), 5, dt);
    // Le volume que je laisse à cette personne raccourcit ses mèches.
    const loud = me || !u ? 1 : Math.min(1, (S.userVolume[u.identity] ?? 100) / 100), low = 1 - (1 - loud) * 0.6, goal = POSES[p.mood];
    for (const k in goal) p.pose[k] = ease(p.pose[k], goal[k] * (k === 'tall' || k === 'others' ? low : 1), 5, dt);
    p.lean = ease(p.lean, pose.lean, 16, dt);
    // Un clic sur ma flamme : un demi-tour, avec un petit saut.
    let back = false, spin = 0, hop = 0;
    if (me) {
      const goal = +lobby.facing, step = calm ? 1 : dt / 0.55;
      p.turn += clamp(goal - p.turn + step, 0, 2 * step) - step;
      const k = p.turn * p.turn * (3 - 2 * p.turn);
      back = k < 0.5; spin = Math.PI * (back ? k : k - 1); hop = Math.sin(k * Math.PI) * size * 0.07;
      if (Math.abs(spin) < 1e-6) spin = 0;
    }
    const [tx, ty] = me && lobby.facing ? [x, y - size * 0.3] : looked && !me ? looked : voice && id !== lobby.heard ? voice : [fx, fy], dx = tx - x, dy = ty - (y - size * 0.4), far = me && lobby.facing ? size : Math.hypot(dx, dy) || 1;
    p.gx = ease(p.gx, dx / far, 7, dt); p.gy = ease(p.gy, dy / far, 7, dt);
    p.aim = ease(p.aim, looked && !me ? 1 : 0, 6, dt);
    p.blink -= dt;
    if (p.blink < -0.15) p.blink = 2.2 + chance() * 4.5;
    const spot = u && !p.gone ? lobbySpot(u, x - size * 0.39, y - size * 0.895, size * 0.78, size * 0.95) : null;
    const over = spot && spot.matches(':hover');
    // La lumière du lieu à sa place, et le feu, plus fort la nuit.
    const tone = (lobby.tones && lobby.tones[p.seat]) || [0.6, 0.6, 0.6], mean = Math.max(0.02, 0.3 * tone[0] + 0.55 * tone[1] + 0.15 * tone[2]);
    const hx = fx - x, hy = fy - (y - size * 0.35), gap = Math.hypot(hx, hy) || 1, near = clamp(1 - gap / (view.width * 0.42), 0.35);
    const lamp = { sky: tone.map((c) => clamp(c / mean, 0.55, 1.6)), day: clamp((mean - 0.12) / 0.45), fx: hx / gap, fy: hy / gap, behind: y > fy, warm: near * (0.35 + 0.65 * lobby.fire) * (0.35 + 0.65 * night), own: Math.max(p.near * (0.5 + 0.5 * p.smooth), solid ? 0.3 * night : 0) };
    // Son ombre, sur le siège, du côté opposé au feu. Elle rétrécit sous un bond.
    const under = size * (1 - 0.35 * Math.min(1.6, pose.hop)), shade = [x - hx / gap * size * 0.1, y - hy / gap * size * 0.05, under * 0.5, under * 0.15, 0.42 * clamp(p.life)];
    drawn.push({ x, y: y - hop, size, shade, form: p.form, now: { t, level: calm ? 0 : p.smooth, pose: p.pose, life: p.life, lean: p.lean, shock: pose.shock, shout: calm ? 0 : p.cry.now, gum: calm ? undefined : p.gum }, mood: p.mood, color: over ? blend(p.color, '#ffffff', 0.12) : p.color, light: lamp, gaze: { x: p.gx, y: p.gy, aim: p.aim, blink: p.blink < 0 && !calm }, ...startleTurn(pose, back, spin), pose });
    names.push([id, p, x, y, size]);
  }
  if (!fireDone) putFire();
  // Le feu, calculé par la carte puis gardé : les flammes utilisent la même image.
  let camp = null;
  if (solid && stage3d.camp && lobby.fire > 0.09) {
    const [side, top, low] = fireBox(plan.foyer, lobby.fire), cw = Math.min(700, Math.ceil(side * 2 * unit * ratio)), ch = Math.min(900, Math.ceil((top + low) * unit * ratio));
    camp = lobby.camp ||= document.createElement('canvas');
    camp.width = cw; camp.height = ch;
    stage3d.campfire(cw, ch, t, fireForce(lobby.fire), plan.foyer, fireHigh(lobby.fire), [side, top, low]); camp.getContext('2d').drawImage(stage3d.canvas, 0, 0, cw, ch, 0, 0, cw, ch);
  }
  // Les flammes en volume se calculent d'un coup, puis chacune prend sa place.
  if (solid) {
    const list = drawn.filter((f) => !f.fire && f.now.life > 0.02);
    for (const f of list) { f.volume = flameVolume(f.x, f.y, f.size, f); f.shown = clamp(f.now.life * 9); }
    stage3d.volumes(list, ratio).forEach((cell, i) => { list[i].cell = cell; });
  }
  for (const f of drawn) {
    if (f.fire) { paintFire(g, fx, fy, unit, lobby.fire, t, camp, plan.foyer); continue; }
    paintShadow(g, ...f.shade);
    startleBend(g, f.x, f.y, f.size, f.pose, () => {
      if (!f.cell) { paintFlame(g, f.x, f.y, f.size, f); return; }
      paintBehind(g, f.x, f.y, f.size, f);
      const { volume: v, cell: c } = f;
      g.drawImage(stage3d.canvas, c.x, c.y, c.w, c.h, v.x + v.around[0] * v.unit, v.y - v.around[3] * v.unit, c.w / ratio, c.h / ratio);
      paintOver(g, f.x, f.y, f.size, f);
    });
    startlePaint(g, f.x, f.y, f.size, f.pose);
  }
  for (const [id, p] of lobby.people) if (p.gone && p.life <= 0.02) lobby.people.delete(id);
  // Noms et bulles, jamais cachés par un voisin.
  const box = { x: 0, y: 0, w, h }, plates = names.map(([id, p, x, y, size]) => {
    const says = [id === S.me ? tr('Toi') : p.name, p.mood, S.talking.has(id), S.muzzled.has(id), eyeOf(id)], { half, middle } = plateOf(g, box, ...says, !!S.aside?.has(id));
    return { says, x, y, size, half, cx: middle(x), low: y + plateDrop(p.form, size, p.pose.sag), high: y - size - 14, up: p.up };
  });
  const raised = raisedNames(plates, h, stand);
  names.forEach(([id, p, x, y, size], i) => {
    const { says, low, high } = plates[i], goal = raised[i];
    // Il change de côté d'un glissement ; à l'arrivée, il y est déjà.
    p.raise = calm || p.up === null || Math.abs(goal - p.raise) < 0.01 ? goal : ease(p.raise, goal, 12, dt);
    p.up = raised[i];
    if (p.raise !== goal) moving = true;
    namePlate(g, box, x, mixed(low, high, Math.min(1, p.raise)) - NAME_STEP * Math.max(0, p.raise - 1), ...says, p.smooth, t, clamp(p.life), !!S.aside?.has(id));
    // Ce qu'elle dit dans le canal reste lisible, juste sous les alertes.
    const speaks = paintBubble(g, id, p, x, y, size, NAME_STEP * p.raise, w, now, dt);
    if (!p.gone) lobby.heads.push({ id, x, y: y - size * 1.05 - NAME_STEP * p.raise - (speaks ? 38 : 0) });
  });
  if (journey.old) paintJourney(g, now, voyage, w, h);
  lobby.busy = !calm && (sum > 0.02 || moving || lobby.fire > 0.3);
  placeLabel(place, hour, night);
}

// Les partages de ce canal que je ne regarde pas, et de quoi les ouvrir.
const proposed = (here) => here.filter((c) => c.sharing && c.id !== S.me && !S.wall.includes(c.id));
function layWatch(waiting, x, y) {
  const go = $('scene-watch'), many = waiting.length > 1, css = `left:${Math.round(x)}px;top:${Math.round(y)}px`, label = many ? tr('Choisir un stream') : tr('Regarder');
  if (go.dataset.css !== css) { go.dataset.css = css; go.style.cssText = css; }
  go.dataset.id = many ? 0 : waiting[0].id;
  if (go.textContent !== label) go.textContent = label;
  go.title = many ? waiting.map((c) => c.nickname).join(', ') : tr`Partage de ${waiting[0].nickname}`;
}

// Une flamme et son nom dans sa case, sans décor.
function drawCell(g, u, x, top, foot, step, tall, size, t, dt) {
  const p = lobby.people.get(u.id);
  p.life = 1; p.at = null;
  p.smooth = ease(p.smooth, p.level, p.level > p.smooth ? 14 : 6, dt);
  const goal = POSES[p.mood];
  for (const k in goal) p.pose[k] = ease(p.pose[k], goal[k], 5, dt);
  const s = startle(lobby.poked.get(u.id), true) || REST, big = size * 1.08;
  startleBend(g, x, foot, big, s, () => paintFlame(g, x, foot, big, { form: p.form, now: { t, level: still() ? 0 : p.smooth, pose: p.pose, life: 1, lean: s.lean, shock: s.shock, shout: still() ? 0 : p.cry.now, gum: still() ? undefined : p.gum }, mood: p.mood, color: p.color, ...startleTurn(s) }));
  startlePaint(g, x, foot, big, s);
  lobbySpot(u, x - step / 2, top, step, tall);
  lobby.heads.push({ id: u.id, x, y: foot - size * 1.05 });
  // Son nom vient après toutes les flammes : aucune ne doit le cacher.
  return () => namePlate(g, { x: x - step / 2, y: top, w: step, h: tall }, x, foot + plateDrop(p.form, size, p.pose.sag), u.id === S.me ? tr('Toi') : u.nickname, p.mood, S.talking.has(u.id), S.muzzled.has(u.id), eyeOf(u.id), p.smooth, t, 1, !!S.aside?.has(u.id));
}
const inOrder = (here) => [...here].sort((a, b) => (a.id === S.me) - (b.id === S.me) || a.nickname.localeCompare(b.nickname));

// Masque la scène ou la remontre. Sans elle, le tchat prend le centre et les
// membres sa droite ; un partage ou un jeu s'ouvre à la place du tchat.
function setSceneHidden(on) {
  S.settings.sceneHidden = on; store.set('settings', S.settings);
  S.panel = slim() ? '' : 'chat';
  if (!slim()) store.set('panel', 'chat');
  S.peopleOver = false;
  applySceneHidden();
  renderPeople(); renderTabs();
}
function applySceneHidden() {
  const on = !!S.settings.sceneHidden;
  $('app').classList.toggle('bare', on);
  placeLabel.shown = '';
  // Les petites cartes du lobby restent visibles sans lui.
  $(on ? 'app' : 'stage').append($('stage-cards'));
  if (on) {
    setWhole(false);
    // Le décor ne sert plus : sa mémoire est rendue.
    journey.old = null; lobby.people.clear();
    Object.assign(lobby, { ground: null, before: null, around: {}, stale: true, screen: null });
  }
  placeViewer();
}

// La bande en une ligne, sous un partage regardé (en grille au téléphone).
function drawBand(g, here, w, h, t, dt) {
  g.clearRect(0, 0, w, h);
  $('scene-watch').hidden = true;
  lobby.screen = null;
  const list = inOrder(here), n = list.length || 1;
  const rows = clamp(Math.ceil(n / Math.max(1, Math.floor(w / 104))), 1, Math.max(1, Math.floor(h / 96))), per = Math.ceil(n / rows), step = Math.min(w / per, 130), tall = Math.min(h / rows, 130), size = Math.min(tall - 40, step * 0.8, 84);
  const plates = list.map((u, i) => {
    const row = Math.floor(i / per), inRow = Math.min(per, n - row * per), x = w / 2 + (i % per - (inRow - 1) / 2) * step;
    const top = h / 2 + (row - rows / 2) * tall;
    return drawCell(g, u, x, top, top + size + 2, step, tall, size, t, dt);
  });
  for (const plate of plates) plate();
  for (const [id, p] of lobby.people) if (p.gone) lobby.people.delete(id);
  lobby.busy = !still();
}

// Dans les listes, la flamme de qui parle suit sa voix.
let stirred = 0;
function stirBadges(stamp) {
  if (stamp - stirred < 33 || still()) return;
  stirred = stamp;
  for (const a of document.querySelectorAll('.avatar.talk[data-who]')) {
    const body = a.querySelectorAll('.body'), id = +a.dataset.who, level = Math.max(0.12, S.levels.get(id) || 0);
    if (!body.length) continue;
    a.level = ease(a.level || 0, level, 14, 0.033);
    const outline = flamePath(flameForm(a.dataset.key, +a.dataset.shape, a.dataset.skin), { t: stamp / 1000 + 1, level: a.level });
    for (const one of body) one.setAttribute('d', outline); // Le corps, et le bord de ses facettes.
  }
  paintDots(stamp / 1000);
}
// Les braises de mon micro, dans la barre du bas.
function paintDots(t) {
  const c = $('me-dots');
  if (!c.offsetParent) return;
  const ratio = Math.min(2, devicePixelRatio || 1), w = 60, h = 24, g = c.getContext('2d');
  if (c.width !== w * ratio) { c.width = w * ratio; c.height = h * ratio; }
  g.setTransform(ratio, 0, 0, ratio, 0, 0); g.clearRect(0, 0, w, h);
  paintDots.level = ease(paintDots.level || 0, S.talking.has(S.me) ? Math.max(0.12, S.levels.get(S.me) || 0) : 0, 14, 0.033);
  paintEmbers(g, 0, 0, w, h, 10, 4, t, paintDots.level, getComputedStyle(document.body).getPropertyValue('--off') || '#3b3c44');
}

// --- Lieu et lumière -----------------------------------------------------------------------
function placeLabel(place, hour, night) {
  const text = [place, Math.floor(hour * 60)].join();
  if (placeLabel.shown === text) return;
  placeLabel.shown = text;
  const clock = `${String(Math.floor(hour)).padStart(2, '0')}:${String(Math.floor(hour % 1 * 60)).padStart(2, '0')}`;
  $('scene-place').replaceChildren(icon(night > 0.5 ? 'moon' : 'sun', 17), el('b', '', clock), icon('settings', 19));
}
// Un choix parmi quelques valeurs, côte à côte.
function sceneSegments(label, now, list, pick) {
  const set = el('div', 'segments'); set.setAttribute('role', 'radiogroup'); set.setAttribute('aria-label', label);
  for (const [n, name] of list) {
    const b = el('button', now === n ? 'on' : '', name); b.type = 'button'; b.setAttribute('role', 'radio'); b.setAttribute('aria-checked', now === n);
    b.onclick = () => { pick(n); renderInfo(); };
    set.append(b);
  }
  return set;
}
// Le panneau des réglages de la scène : la lumière, le lieu et les flammes.
let placeForAll = false;
function renderScene(box) {
  const channel = myChannel(), s = S.settings, may = !!S.places && managesChannel(channel), locked = placeLocked(channel), forAll = may && (locked || placeForAll);
  const set = (key) => (v) => { s[key] = v; store.set('settings', s); placeLabel.shown = ''; }, head = (text) => el('div', 'scene-head', text);
  const now = forAll ? S.places.get(channel) || 0 : s.lobbyPlace || 0;
  const choose = (n) => { if (forAll) send({ SetPlace: { channel, place: n } }); else set('lobbyPlace')(n); renderInfo(); };
  box.append(el('div', 'info-title strong', tr('Réglages de la scène')));
  deskToggle(box, tr('Masquer la scène'), tr('Seulement chez toi : le tchat prend toute la place, les membres à sa droite'), !!s.sceneHidden, setSceneHidden);
  box.append(head(tr('Lumière')), sceneSegments(tr('Lumière'), s.lobbyLight || 0, [[0, tr('Ton heure')], [1, tr('Jour')], [2, tr('Nuit')]], set('lobbyLight')), head(tr('Lieu')));
  if (may && !locked) box.append(sceneSegments(tr('Lieu'), forAll, [[false, tr('Pour moi')], [true, tr('Pour tout le canal')]], (v) => { placeForAll = v; }));
  if (forAll && S.lockedPlaces) {
    const hint = locked ? tr('Tout le monde voit le lieu choisi ici') : tr('Tout le monde verra ce lieu, même ceux qui en ont choisi un autre');
    deskToggle(box, tr('Verrouiller la scène'), hint, locked, (on) => { placeForAll = true; send({ LockPlace: { channel, locked: on } }); });
  }
  const grid = el('div', 'places'); grid.setAttribute('role', 'radiogroup'); grid.setAttribute('aria-label', tr('Lieu'));
  const card = (n, name, picture) => {
    const b = el('button', now === n ? 'on' : ''); b.type = 'button'; b.setAttribute('role', 'radio'); b.setAttribute('aria-checked', now === n);
    if (picture) { const i = el('img'); i.src = `lieux/${picture}-mini.webp`; i.alt = ''; b.append(i); } else b.className += ' auto';
    b.append(el('span', '', name)); b.onclick = () => choose(n); grid.append(b);
  };
  card(0, forAll ? tr('Automatique') : tr('Celui du canal'));
  PLACES.forEach(([file, name], i) => card(i + 1, name, file));
  box.append(locked && !may ? el('div', 'muted small', tr('Un admin a choisi ce lieu pour tout le canal.')) : grid, head(tr('Animation')));
  deskToggle(box, tr('Flammes en 3D'), tr('Demande un peu plus à la carte graphique'), s.solid !== false, set('solid'));
  deskToggle(box, tr('Réduire les animations'), '', !!s.calm, set('calm'));
}
function openScene() { if (phone()) openPeople('scene'); else openPanel(S.panel === 'scene' ? '' : 'scene'); }

function startLobby() {
  $('scene-place').onclick = openScene;
  // La vue tourne avec la souris, ou quand on la fait glisser.
  const box = $('scene').parentElement, part = (ev) => { const r = box.getBoundingClientRect(); return [(ev.clientX - r.left) / r.width * 2 - 1, (ev.clientY - r.top) / r.height * 2 - 1]; };
  box.addEventListener('pointermove', (ev) => {
    if (ev.pointerType === 'mouse') lobby.pointer = part(ev);
    const { turn } = lobby;
    if (!turn.from) return;
    const now = part(ev);
    turn.at = turn.at.map((v, i) => clamp(v - (now[i] - turn.from[i]) * 1.4, -1, 1)); turn.from = now;
  });
  box.addEventListener('pointerleave', () => { lobby.pointer = null; });
  box.addEventListener('pointerdown', (ev) => { if (ev.target === $('scene') || ev.target === $('spots')) { lobby.turn.from = part(ev); box.setPointerCapture(ev.pointerId); } });
  for (const end of ['pointerup', 'pointercancel']) box.addEventListener(end, () => { lobby.turn.from = null; });
  box.addEventListener('dblclick', () => { lobby.turn.at = [0, 0]; });
  $('scene-place').title = tr('Réglages de la scène');
  $('scene-watch').onclick = (ev) => { const id = +$('scene-watch').dataset.id; if (id) watch(id); else { ev.stopPropagation(); openMenu(ev, stationMenu); } };
  fetch('lieux/places.json').then((r) => r.json()).then((p) => { plans = p; }).catch((e) => log('lieux :', e));
  requestAnimationFrame(drawLobby);
}

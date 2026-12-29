// Les corvées du refuge : une vingtaine de mini-jeux, chacun fini en une dizaine de
// secondes. Mêmes règles et mêmes proportions que `gui/toys.rs`. Les objets viennent de
// `tools/gen-corvees.py` ; le reste se dessine ici. Le plateau mesure 480 sur 320.
'use strict';

const BOARD_W = 480, BOARD_H = 320, BOARD_INK = '#2a1c26', CHORE_GREEN = '#7ed069', CHORE_RED = '#ff5a52';
const CHORE_TINTS = ['#ff5a35', '#f4bb45', '#35ad93', '#6cb8ff', '#f08fc0'];
const FULL_TURN = Math.PI * 2, NOTE_UPS = ['note1', 'note2', 'note3', 'note4', 'note5', 'note6'];
const CHORE_HINTS = {
  Viser: tr('Frappe quand la braise passe dans la zone verte'),
  Retenir: tr("Écoute l'ordre, puis refais-le"),
  Frotter: tr("Frotte jusqu'à ce que tout soit propre"),
  Regler: tr('Tiens les trois aiguilles dans le vert, toutes en même temps'),
  Remplir: tr('Reste appuyé, et lâche entre les deux traits'),
  Ranger: tr('Glisse chaque objet dans la caisse de sa famille'),
  Relier: tr("Relie les étoiles dans l'ordre du modèle"),
  Onde: tr("Tourne les boutons jusqu'à recouvrir l'onde dorée"),
  Brancher: tr('Relie les fils de même couleur'),
  Tuyaux: tr("Tourne les tuyaux pour amener l'eau à la sortie"),
  Attraper: tr('Attrape huit lucioles, sans toucher les guêpes'),
  Crocheter: tr("Tourne le cadran, et arrête-toi sur chaque nombre"),
  Peser: tr('Pose les bons poids pour équilibrer la balance'),
  Assembler: tr('Échange les morceaux pour refaire le dessin'),
  Paires: tr('Retourne les cartes deux par deux, et trouve les paires'),
  Horloge: tr("Tourne les deux aiguilles jusqu'à la bonne heure"),
  Suivre: tr('Garde le bouton appuyé et suis la ligne'),
  Mouliner: tr("Tourne la manivelle, et garde l'aiguille dans le vert"),
  Composer: tr('Retiens les signes, puis tape-les dans le même ordre'),
  Pointer: tr('Garde ta cible au milieu de la lunette'),
  Allumer: tr('Allume tout : chaque lanterne change aussi ses voisines'),
};
const shuffled = (n) => { const list = [...Array(n).keys()]; for (let i = n - 1; i; i--) { const j = Math.floor(Math.random() * (i + 1)); [list[i], list[j]] = [list[j], list[i]]; } return list; };
const between = (a, b) => a + (b - a) * Math.random(), below = (n) => Math.floor(Math.random() * n), some = (n, f) => [...Array(n).keys()].map(f);
const box = (g, x, y, w, h, r, fill) => { g.fillStyle = fill; g.beginPath(); g.roundRect(x, y, w, h, r); g.fill(); };
const frame = (g, x, y, w, h, r, ink) => { g.strokeStyle = ink; g.lineWidth = 3; g.beginPath(); g.roundRect(x, y, w, h, r); g.stroke(); };
const disc = (g, x, y, r, fill) => { g.fillStyle = fill; g.beginPath(); g.arc(x, y, r, 0, FULL_TURN); g.fill(); };
const hoop = (g, x, y, r, w, ink) => { g.strokeStyle = ink; g.lineWidth = w; g.beginPath(); g.arc(x, y, r, 0, FULL_TURN); g.stroke(); };
const wire = (g, points, w, ink) => { g.strokeStyle = ink; g.lineWidth = w; g.lineCap = g.lineJoin = 'round'; g.beginPath(); for (const [x, y] of points) g.lineTo(x, y); g.stroke(); };
const faint = (color, part) => color + Math.round(clamp(part) * 255).toString(16).padStart(2, '0');
const within = (p, x, y, w, h) => Math.abs(p.x - x) <= w / 2 && Math.abs(p.y - y) <= h / 2;
const wrote = (g, text, x, y, size, ink = '#fff', align = 'center') => { g.font = `800 ${size}px Rubik, system-ui, sans-serif`; g.textAlign = align; g.textBaseline = 'middle'; g.fillStyle = ink; g.fillText(text, x, y + size * 0.06); };
// Un objet de la planche, centré là.
function put(g, name, x, y, { k = 1, a = 0, alpha = 1 } = {}) {
  const sheet = parlorImage('corvees'), all = decorPlan('corvees'), at = sheet && all && all.objets && all.objets[name];
  if (!at) return;
  const w = at[2] / all.finesse * k, h = at[3] / all.finesse * k;
  g.save(); g.translate(x, y); if (a) g.rotate(a); g.globalAlpha *= alpha; g.drawImage(sheet, ...at, -w / 2, -h / 2, w, h); g.restore();
}
function ground(g, name) { const img = parlorImage('corvee-' + name); if (img) g.drawImage(img, 0, 0, BOARD_W, BOARD_H); else { g.fillStyle = BOARD_INK; g.fillRect(0, 0, BOARD_W, BOARD_H); } }
function warmChores() { decorPlan('corvees'); parlorImage('corvees'); for (const name of ['etabli', 'pierre', 'nappe', 'metal', 'bureau', 'nuit', 'jardin']) parlorImage('corvee-' + name); }
// Une plaque sombre pour ce qui s'écrit, et la rangée de points qui dit où l'on en est.
const plate = (g, x, y, w, h) => box(g, x - w / 2, y - h / 2, w, h, Math.min(14, h / 2), 'rgb(24 15 22 / .82)');
function pips(g, x, y, done, all) { plate(g, x, y, all * 20 + 14, 22); for (let n = 0; n < all; n++) disc(g, x + (n - (all - 1) / 2) * 20, y, 6.5, n < done ? CHORE_GREEN : '#5b4654'); }
function gauge(g, x, y, w, part, ink = CHORE_GREEN) { plate(g, x, y, w + 10, 20); if (part > 0.01) box(g, x - w / 2, y - 5, Math.max(10, w * part), 10, 5, ink); }
// L'écart entre deux angles, du plus court côté.
const veer = (a, b) => { const d = (b - a) % FULL_TURN; return d > Math.PI ? d - FULL_TURN : d < -Math.PI ? d + FULL_TURN : d; };
const CHORE_FAMILIES = [['pomme', 'carotte', 'pain'], ['cle', 'scie', 'ampoule'], ['bonnet', 'chaussette', 'gant']], THINGS = CHORE_FAMILIES.flat();
const SKIES = [
  [[0, 0.25], [0.2, 0.12], [0.38, 0.28], [0.55, 0.4], [0.62, 0.72], [0.92, 0.82], [1, 0.45]],
  [[0, 0.7], [0.18, 0.2], [0.42, 0.62], [0.6, 0.15], [0.8, 0.55], [1, 0.1]],
  [[0.1, 0], [0.32, 0.3], [0.5, 0.52], [0.86, 0.4], [1, 0.78], [0.6, 1], [0.22, 0.86]],
  [[0, 0.5], [0.22, 0.05], [0.5, 0.2], [0.78, 0], [1, 0.42], [0.7, 0.72], [0.4, 1]],
];
const LIQUIDS = { soupe: ['#f08a34', '#ffc27a'], huile: ['#f2c33d', '#fff0a0'], chocolat: ['#7a4326', '#c98a5a'] };
// Les ouvertures d'un tuyau : droite, bas, gauche, haut.
const SIDES = [[1, 0], [0, 1], [-1, 0], [0, -1]], choreOpens = (c) => (c.bend ? [c.turn % 4, (c.turn + 3) % 4] : [c.turn % 4, (c.turn + 2) % 4]);
const PIPE_W = 5, PIPE_H = 4, PIPE = 66, PIPE_X = 75, PIPE_Y = 28;
function flooded(s) {
  const wet = new Set(), todo = [[0, s.from, 2]];
  let out = false;
  while (todo.length) {
    const [x, y, by] = todo.pop();
    if (x === PIPE_W && y === s.to && by === 2) { out = true; continue; }
    if (x < 0 || y < 0 || x >= PIPE_W || y >= PIPE_H || wet.has(y * PIPE_W + x)) continue;
    const ways = choreOpens(s.cells[y * PIPE_W + x]);
    if (!ways.includes(by)) continue;
    wet.add(y * PIPE_W + x);
    for (const d of ways) if (d !== by) todo.push([x + SIDES[d][0], y + SIDES[d][1], (d + 2) % 4]);
  }
  return [wet, out];
}
function pipes() {
  // Un chemin de gauche à droite, puis de quoi le cacher.
  const from = below(PIPE_H), cells = Array(PIPE_W * PIPE_H).fill(null);
  let y = from, by = 2;
  for (let x = 0; x < PIPE_W; x++) {
    let next = below(PIPE_H);
    if (next === y && Math.random() < 0.6) next = (y + 1) % PIPE_H;
    while (y !== next) { const d = next > y ? 1 : 3; cells[y * PIPE_W + x] = { bend: (d + 2) % 4 !== by }; by = (d + 2) % 4; y += SIDES[d][1]; }
    cells[y * PIPE_W + x] = { bend: by !== 2 }; by = 2;
  }
  const s = { from, to: y, cells: cells.map((c) => ({ bend: c ? c.bend : Math.random() < 0.6, turn: below(4), shown: 0 })) };
  if (flooded(s)[1]) return pipes();
  for (const c of s.cells) c.shown = c.turn;
  return s;
}
const strayed = (k, seed) => [60 + 360 * (0.5 + 0.5 * Math.sin(k * 0.83 + seed * 2.1)), 60 + 190 * (0.5 + 0.5 * Math.sin(k * 1.17 + seed * 3.7 + 1))];
// La ligne à suivre, de gauche à droite.
const seam = (s, k) => [44 + 392 * k, 160 + 44 * Math.sin(k * 7.2 + s.a) + 26 * Math.sin(k * 15 + s.b)];
const shaking = (t, at) => (t - at < 0.35 ? Math.sin((t - at) * 60) * 5 * (1 - (t - at) / 0.35) : 0);

const CHORE_STARTS = {
  Viser: () => ({ hits: 0, zone: Math.random(), swing: -9 }),
  Retenir: (t) => ({ order: some(5, () => below(5)), said: 0, from: t + 0.5, lit: null, tick: -1 }),
  Frotter: () => ({ spots: null, rubbed: 0, tick: 0 }),
  Regler: () => ({ at: some(3, () => between(0.1, 0.35)), goal: some(3, () => between(0.45, 0.8)), fall: some(3, () => between(0.06, 0.1)), spin: [0, 0, 0], good: [], kept: 0 }),
  Remplir: () => ({ full: [0, 0, 0], goal: some(3, () => between(0.42, 0.86)), held: -1, ok: [false, false, false] }),
  Ranger: () => { const spots = shuffled(8); return { list: shuffled(9).slice(0, 8).map((n, i) => ({ n, home: [66 + 116 * (spots[i] % 4) + between(-14, 14), 52 + 78 * (spots[i] >> 2) + between(-8, 8)], x: 0, y: 0, in: false })).map((o) => ({ ...o, x: o.home[0], y: o.home[1] })), held: null }; },
  Relier: () => {
    const flip = Math.random() < 0.5, shape = SKIES[below(SKIES.length)].map(([x, y]) => [70 + 270 * (flip ? 1 - x : x), 62 + 150 * y]), others = [];
    while (others.length < 5) { const at = [between(40, 440), between(100, 232)]; if ([...shape, ...others].every((o) => apart(o, at) > 40)) others.push(at); }
    return { stars: shape, others, next: 1 };
  },
  Onde: () => { const goal = some(3, () => between(0.12, 0.88)); return { goal, now: goal.map((v) => (v > 0.5 ? v - between(0.3, 0.45) : v + between(0.3, 0.45))), held: -1, from: 0, ticks: [], kept: 0 }; },
  Brancher: () => ({ left: shuffled(5), right: shuffled(5), done: [], held: -1 }),
  Tuyaux: () => pipes(),
  Attraper: () => ({ got: 0, bugs: some(9, (n) => ({ bad: n >= 5, seed: Math.random() * 40, pace: between(0.75, 1.15), born: 0 })) }),
  Crocheter: () => { const code = [below(20) + 6, 0, 0]; code[1] = (code[0] + 20 + below(20)) % 60; code[2] = (code[1] + 20 + below(20)) % 60; return { code, next: 0, turn: 0, last: null, kept: 0, tick: 0 }; },
  Peser: () => { const all = [1, 2, 3, 5, 7, 11], pick = shuffled(6).slice(0, 3); return { all, load: pick.reduce((sum, i) => sum + all[i], 0), on: all.map(() => false), tilt: -1, kept: 0 }; },
  Assembler: () => { let order; do order = shuffled(9); while (order.filter((n, i) => n === i).length > 1); return { order, held: -1 }; },
  Paires: (t) => { const kinds = shuffled(9).slice(0, 5); return { cards: shuffled(10).map((n) => kinds[n >> 1]), found: [], open: [], from: t, wait: 0, turn: Array(10).fill(1) }; },
  Horloge: () => { const h = below(12), m = below(12) * 5; return { goal: [h, m], text: `${(h || 12) + (h && Math.random() < 0.5 ? 12 : 0)} h ${String(m).padStart(2, '0')}`, hands: [((h + 4 + below(5)) % 12) / 12 * FULL_TURN, ((m / 5 + 3 + below(6)) % 12) / 12 * FULL_TURN], held: -1, tick: 0 }; },
  Suivre: () => ({ a: Math.random() * FULL_TURN, b: Math.random() * FULL_TURN, k: 0, slip: -9, tick: 0 }),
  Mouliner: (t) => ({ turn: 0, last: null, pace: 0, kept: 0, tick: 0, seed: t }),
  Composer: (t) => ({ code: shuffled(9).slice(0, 5), keys: shuffled(9), said: 0, until: t + 2.6, lit: null }),
  Pointer: () => ({ seed: Math.random() * 40, at: [240, 160], kept: 0, t: 0, tick: 0 }),
  Allumer: () => { const on = Array(5).fill(true), flip = (i) => { for (const j of [i - 1, i, i + 1]) if (j >= 0 && j < 5) on[j] = !on[j]; }; for (const i of shuffled(5).slice(0, 2 + below(2))) flip(i); return on.every(Boolean) ? CHORE_STARTS.Allumer() : { on }; },
};

// Un tour de jeu : dessine, lit le pointeur, et dit « done », « missed » ou rien.
const CHORE_PLAYS = {
  Viser(g, s, p, t) {
    ground(g, 'etabli');
    const wide = 400, left = 40, y = 286, zone = 0.19 - 0.025 * s.hits, x = (k) => left + 20 + k * (wide - 40), low = s.zone * (1 - zone);
    // Elle va et vient, un peu plus vite à chaque clou.
    const k = Math.abs((t * (0.62 + 0.13 * s.hits)) % 1 * 2 - 1), blow = clamp((t - s.swing) / 0.16), into = (n) => (n < s.hits - 1 ? 1 : n === s.hits - 1 ? blow : 0);
    for (let n = 0; n < 4; n++) put(g, 'clou', 84 + 104 * n, 146 + 62 * into(n));
    put(g, 'planche', 240, 216);
    const on = Math.min(3, blow < 1 && s.hits ? s.hits - 1 : s.hits), dip = blow < 1 && s.hits ? Math.sin(blow * Math.PI * 0.5) : 0;
    put(g, 'marteau', 84 + 104 * on + 50 - 6 * dip, 74 + 62 * dip + shaking(t, s.fumble ?? -9), { a: 0.5 - 0.62 * dip });
    plate(g, 240, y, wide, 34);
    box(g, x(low), y - 13, x(low + zone) - x(low), 26, 7, CHORE_GREEN); box(g, x(low + zone / 2) - 3, y - 13, 6, 26, 3, '#d8ffc8');
    disc(g, x(k), y, 20, faint('#ff502b', 0.35)); disc(g, x(k), y, 13, '#ff502b'); disc(g, x(k), y, 6.5, GOLD);
    if (!p.pressed || blow < 1) return '';
    if (k >= low - 0.012 && k <= low + zone + 0.012) { s.zone = Math.random(); s.hits++; s.swing = t; gameEffect('marteau'); return s.hits >= 4 ? 'done' : ''; }
    s.hits = Math.max(0, s.hits - 1); s.fumble = t;
    return 'missed';
  },
  Retenir(g, s, p, t) {
    ground(g, 'etabli');
    const pace = 0.44, step = (t - s.from) / pace, shown = step >= 0 && step < 5 && step % 1 < 0.75 ? s.order[Math.floor(step)] : -1, mine = t >= s.from + 5 * pace;
    let out = '';
    // Chaque cloche sonne une fois, même deux fois de suite la même.
    const now = shown < 0 ? -1 : Math.floor(step);
    if (now >= 0 && now !== s.tick) { gameEffect(`grelot${shown + 1}`); s.lit = [shown, t]; }
    s.tick = now;
    box(g, 22, 48, 436, 16, 8, '#5a3422'); box(g, 22, 48, 436, 6, 3, '#8a5432');
    for (let n = 0; n < 5; n++) {
      const x = 64 + 88 * n, over = mine && within(p, x, 130, 84, 150), rung = s.lit && s.lit[0] === n ? t - s.lit[1] : 9, sway = rung < 0.9 ? Math.sin(rung * 22) * 0.28 * Math.exp(-rung * 4) : 0;
      if (rung < 0.35) glow(g, x, 134, 66, 72, CHORE_TINTS[n], 0.9 * (1 - rung / 0.35));
      g.save(); g.translate(x, 62); g.rotate(sway); put(g, `cloche${n + 1}`, 0, 62, { k: (over ? 1.06 : 1) * 1.05, alpha: mine || shown === n || rung < 0.4 ? 1 : 0.62 }); g.restore();
      if (over && p.pressed) {
        s.lit = [n, t]; gameEffect(`grelot${n + 1}`);
        if (s.order[s.said] === n) { if (++s.said >= 5) out = 'done'; } else { s.said = 0; s.from = t + 0.8; out = 'missed'; }
      }
    }
    pips(g, 240, 262, s.said, 5);
    return out;
  },
  Frotter(g, s, p, t, dt, kind) {
    const snow = kind === 'neige', [scene, thing, w, h, round] = { assiette: ['nappe', 'assiette', 214, 214, true], lentille: ['metal', 'lentille', 206, 206, true], vitre: ['pierre', 'vitre', 270, 220, false], neige: ['etabli', 'cour', 312, 232, false] }[kind || 'assiette'];
    if (!s.spots) {
      s.spots = [];
      for (let j = 0; j < 6; j++) for (let i = 0; i < 8; i++) {
        const u = (i + 0.5) / 8 - 0.5, v = (j + 0.5) / 6 - 0.5;
        if (!round || Math.hypot(u, v) < 0.46) s.spots.push({ x: 240 + u * w + between(-7, 7), y: 160 + v * h + between(-7, 7), r: between(21, 29), dirt: Math.random() < 0.18 ? 2 : 1 });
      }
    }
    ground(g, scene); put(g, thing, 240, 160);
    for (const one of s.spots) {
      if (p.down && one.dirt > 0 && Math.hypot(p.x - one.x, p.y - one.y) < 34) { const was = one.dirt; one.dirt -= Math.min(0.3, p.moved * 0.011); s.rubbed += p.moved * 0.4; if (was > 0.05 && one.dirt <= 0.05) one.dirt = 0; }
      if (one.dirt <= 0) continue;
      const k = Math.min(1, one.dirt), hard = one.dirt > 1, ink = snow ? (hard ? '#cfe0f2' : '#f4f9ff') : hard ? '#4d3b2c' : '#7d6a55', alpha = snow ? 0.45 + 0.5 * k : 0.2 + 0.6 * k;
      for (let i = 0; i < 4; i++) { const a = i / 4 * FULL_TURN + one.r; disc(g, one.x + Math.cos(a) * one.r * 0.5, one.y + Math.sin(a) * one.r * 0.42, one.r * (0.5 + 0.1 * (i % 3)) * Math.sqrt(k), faint(ink, alpha * 0.75)); }
    }
    if (s.rubbed > 60) { s.rubbed = 0; s.tick = (s.tick + 1) % 3; gameEffect(`frotte${s.tick + 1}`); }
    if (p.x >= 0) {
      if (p.down && !snow) for (let i = 0; i < 6; i++) disc(g, p.x + Math.sin(t * 3 + i * 2) * 42, p.y + Math.cos(t * 2.4 + i * 1.7) * 28, 3 + i % 3 * 2, 'rgb(255 255 255 / .6)');
      put(g, snow ? 'pelle' : 'eponge', p.x, p.y, { a: p.down ? Math.sin(t * 16) * 0.12 : 0 });
    }
    const left = s.spots.reduce((sum, o) => sum + o.dirt, 0) / s.spots.length;
    gauge(g, 240, 302, 180, 1 - left);
    return left < 0.02 ? 'done' : '';
  },
  Regler(g, s, p, t, dt) {
    ground(g, 'metal');
    let good = 0, out = '';
    for (let n = 0; n < 3; n++) {
      const x = 96 + 144 * n, down = p.down && within(p, x, 236, 110, 100), a = (v) => Math.PI * (0.75 + 1.5 * v), dot = (v, r) => [x + Math.cos(a(v)) * r, 104 + Math.sin(a(v)) * r];
      s.at[n] = Math.max(0, s.at[n] + (down ? 0.5 : -s.fall[n] - 0.03 * Math.sin(t * 2 + n * 2)) * Math.min(dt, 0.05));
      if (down) s.spin[n] += dt * 3.4;
      if (s.at[n] >= 1) { s.at[n] = 0.15; out = 'missed'; }
      const right = Math.abs(s.at[n] - s.goal[n]) < 0.115;
      if (right !== s.good[n]) { if (s.good[n] !== undefined && right) gameEffect('cale'); s.good[n] = right; }
      good += right;
      box(g, x - 7, 160, 14, 60, 4, '#8a5a3a'); box(g, x - 7, 160, 5, 60, 2, '#d9794a');
      put(g, 'manometre', x, 104);
      wire(g, some(13, (i) => dot(s.goal[n] - 0.115 + 0.23 * i / 12, 35)), 7, right ? CHORE_GREEN : '#58a34a');
      wire(g, [dot(s.at[n], -9), dot(s.at[n], 38)], 4.5, '#e0483a'); disc(g, x, 104, 7, '#241b2b');
      put(g, 'soupape', x, 236, { k: down ? 1.05 : 1.12, a: s.spin[n] });
    }
    s.kept = good === 3 ? s.kept + dt : Math.max(0, s.kept - dt * 0.7);
    gauge(g, 240, 300, 200, s.kept / 1.5);
    return s.kept >= 1.5 ? 'done' : out;
  },
  Remplir(g, s, p, t, dt, kind) {
    ground(g, 'nappe');
    const [ink, light] = LIQUIDS[kind || 'soupe'], band = 0.055;
    let out = '';
    if (p.pressed) s.held = [0, 1, 2].findIndex((n) => !s.ok[n] && within(p, 96 + 144 * n, 196, 112, 200));
    night.pours = p.down && s.held >= 0;
    for (let n = 0; n < 3; n++) {
      const x = 96 + 144 * n, low = 286, high = 150, y = (k) => low - k * high, down = night.pours && s.held === n;
      if (down) { s.full[n] += Math.min(dt, 0.05) * (0.3 + 0.55 * s.full[n]); if (s.full[n] > 1) { s.full[n] = 0; s.held = -1; out = 'missed'; } }
      if (s.held === n && !p.down) {
        s.held = -1;
        if (Math.abs(s.full[n] - s.goal[n]) <= band) { s.ok[n] = true; gameEffect('plein'); } else if (s.full[n] > s.goal[n]) { s.full[n] = 0; out = 'missed'; }
      }
      // Un bocal : son ombre, ce qu'il contient, son verre et ses reflets.
      g.fillStyle = 'rgb(60 20 20 / .25)'; g.beginPath(); g.ellipse(x + 4, low + 6, 48, 10, 0, 0, FULL_TURN); g.fill();
      box(g, x - 44, 126, 88, 166, 16, 'rgb(236 246 255 / .38)');
      if (s.full[n] > 0.01) {
        const top = y(s.full[n]), wave = down ? 2.5 : 0.8;
        g.save(); g.beginPath(); g.roundRect(x - 38, 130, 76, low - 130, 12); g.clip();
        g.fillStyle = ink; g.beginPath(); g.moveTo(x - 40, low + 2); for (let i = 0; i <= 12; i++) g.lineTo(x - 40 + i * 80 / 12, top + Math.sin(t * 7 + i) * wave); g.lineTo(x + 40, low + 2); g.fill();
        wire(g, some(13, (i) => [x - 40 + i * 80 / 12, top + 2 + Math.sin(t * 7 + i) * wave]), 4, light); g.restore();
      }
      frame(g, x - 44, 126, 88, 166, 16, 'rgb(255 255 255 / .85)'); box(g, x - 34, 142, 8, 118, 4, 'rgb(255 255 255 / .55)'); box(g, x - 50, 118, 100, 14, 7, s.ok[n] ? CHORE_GREEN : '#f8ead0');
      for (const edge of [-band, band]) wire(g, [[x - 42, y(s.goal[n] + edge)], [x + 42, y(s.goal[n] + edge)]], 3, s.ok[n] ? CHORE_GREEN : '#c2352b');
      if (down) { wire(g, [[x - 12, 92], [x - 12, y(s.full[n])]], 9, ink); wire(g, [[x - 14, 92], [x - 14, y(s.full[n])]], 2.5, light); }
      put(g, 'pichet', x + (down ? 40 : 30), down ? 62 : 72, { a: down ? -0.62 : 0, alpha: s.ok[n] ? 0.35 : 1, k: 0.9 });
    }
    return s.ok.every(Boolean) ? 'done' : out;
  },
  Ranger(g, s, p, t, dt) {
    ground(g, 'etabli');
    let out = '';
    if (p.pressed) { s.held = [...s.list].reverse().find((o) => !o.in && Math.hypot(p.x - o.x, p.y - o.y) < 34) || null; if (s.held) gameEffect('prend'); }
    const crate = (n) => 88 + 152 * n;
    for (let n = 0; n < 3; n++) {
      const over = s.held && within(p, crate(n), 256, 146, 110);
      put(g, 'caisse', crate(n), 256, { k: over ? 1.05 : 1 });
      disc(g, crate(n), 256, 25, '#f8ead0'); hoop(g, crate(n), 256, 25, 3, over ? CHORE_GREEN : '#5a3422'); put(g, CHORE_FAMILIES[n][0], crate(n), 256, { k: 0.68 });
    }
    if (s.held && !p.down) {
      const n = [0, 1, 2].find((n) => within(s.held, crate(n), 256, 146, 116));
      if (n !== undefined) { if (Math.floor(s.held.n / 3) === n) { s.held.in = true; gameEffect('pose'); } else out = 'missed'; }
      s.held = null;
    }
    for (const o of s.list) {
      if (o.in) continue;
      if (o === s.held) { o.x = p.x; o.y = p.y; } else { const k = 1 - Math.exp(-dt * 12); o.x += (o.home[0] - o.x) * k; o.y += (o.home[1] - o.y) * k; if (within(p, o.x, o.y, 60, 60)) put(g, THINGS[o.n], o.x, o.y, { k: 1.12 }); else put(g, THINGS[o.n], o.x, o.y); }
    }
    if (s.held) put(g, THINGS[s.held.n], s.held.x, s.held.y - 4, { k: 1.25, a: Math.sin(t * 9) * 0.08 });
    return s.list.every((o) => o.in) ? 'done' : out;
  },
  Relier(g, s, p, t) {
    ground(g, 'nuit');
    let out = '';
    const all = [...s.stars, ...s.others], near = p.down || p.pressed ? all.findIndex((o) => Math.hypot(p.x - o[0], p.y - o[1]) < 22) : -1;
    if (near >= 0 && near === s.next) { gameEffect(NOTE_UPS[Math.min(5, s.next - 1)]); s.next++; }
    else if (near >= 0 && p.pressed && near !== s.next - 1) { s.next = Math.max(1, s.next - 2); out = 'missed'; }
    const done = s.stars.slice(0, s.next);
    wire(g, done, 9, faint('#ffd58a', 0.25)); wire(g, done, 3.5, '#ffe9b0');
    if (p.down && s.next < s.stars.length) wire(g, [done.at(-1), [p.x, p.y]], 2.5, faint('#ffe9b0', 0.5));
    all.forEach(([x, y], n) => { const lit = n < s.next, last = n === s.next - 1, r = 5 + 1.2 * Math.sin(t * 3 + n * 1.7) + (last ? 2 : 0); glow(g, x, y, r * 4.5, r * 4.5, lit ? '#ffd58a' : '#a9c4ff', lit ? 0.9 : 0.55); disc(g, x, y, r, lit ? '#fff3d0' : '#e6eeff'); if (last) hoop(g, x, y, 13 + 2 * Math.sin(t * 6), 2.5, '#ffd58a'); });
    // Le modèle, sur son carton : le départ y est plus gros.
    const [mx, my, k] = [398, 262, 0.36], small = ([x, y]) => [mx + (x - 205) * k, my + (y - 137) * k];
    box(g, mx - 66, my - 44, 132, 88, 12, '#f8ead0'); frame(g, mx - 66, my - 44, 132, 88, 12, '#b98a50');
    wire(g, s.stars.map(small), 2.5, '#7a4630'); s.stars.forEach((o, n) => disc(g, ...small(o), n ? 4 : 6.5, n ? '#5a3422' : '#ff502b'));
    return s.next >= s.stars.length ? 'done' : out;
  },
  Onde(g, s, p, t, dt) {
    ground(g, 'metal'); put(g, 'ecran', 240, 104);
    const names = [tr('Vitesse'), tr('Hauteur'), tr('Décalage')], curve = (v) => some(61, (i) => [66 + 348 * i / 60, 104 + (12 + 42 * v[1]) * Math.sin(i / 60 * FULL_TURN * (1.2 + 3.4 * v[0]) + v[2] * FULL_TURN)]);
    for (let i = 1; i < 8; i++) wire(g, [[62 + 44.5 * i, 40], [62 + 44.5 * i, 168]], 1, 'rgb(94 255 180 / .13)');
    for (let i = 0; i < 3; i++) wire(g, [[62, 72 + 32 * i], [418, 72 + 32 * i]], 1, 'rgb(94 255 180 / .13)');
    if (p.pressed) { s.held = [0, 1, 2].findIndex((n) => within(p, 96 + 144 * n, 236, 120, 110)); s.from = p.x - p.y; }
    if (!p.down) s.held = -1;
    if (s.held >= 0) { const now = p.x - p.y; s.now[s.held] = clamp(s.now[s.held] + (now - s.from) / 260); s.from = now; }
    const off = s.now.map((v, n) => Math.abs(v - s.goal[n])), right = off[0] < 0.035 && off[1] < 0.07 && off[2] < 0.05;
    const goal = curve(s.goal), mine = curve(s.now);
    wire(g, goal, 7, faint('#f2b84b', 0.35)); wire(g, goal, 3, '#f2b84b'); wire(g, mine, 7, faint(right ? '#7ed069' : '#5dffc0', 0.28)); wire(g, mine, 3, right ? '#c8ffb0' : '#5dffc0');
    for (let n = 0; n < 3; n++) {
      const x = 96 + 144 * n, tick = Math.floor(s.now[n] * 24);
      if (s.ticks[n] !== undefined && s.ticks[n] !== tick) gameEffect('cran');
      s.ticks[n] = tick;
      put(g, 'bouton', x, 230, { k: s.held === n ? 1.1 : 1.02, a: (s.now[n] - 0.5) * 4.7 }); wrote(g, names[n], x, 288, 14, '#f8ead0');
    }
    s.kept = right ? s.kept + dt : 0;
    return s.kept > 0.45 ? 'done' : '';
  },
  Brancher(g, s, p, t) {
    ground(g, 'metal');
    const y = (i) => 44 + 58 * i, bow = ([ax, ay], [bx, by]) => some(21, (i) => { const k = i / 20, e = k * k * (3 - 2 * k); return [ax + (bx - ax) * k, ay + (by - ay) * e + Math.sin(k * Math.PI) * 14]; });
    const cable = (from, to, n) => { const line = bow(from, to); wire(g, line.map(([x, y]) => [x + 2, y + 5]), 13, 'rgb(0 0 0 / .28)'); wire(g, line, 13, CHORE_TINTS[n]); wire(g, line.map(([x, y]) => [x, y - 3]), 3, 'rgb(255 255 255 / .45)'); };
    let out = '';
    if (p.pressed) { s.held = [0, 1, 2, 3, 4].findIndex((i) => !s.done.includes(s.left[i]) && within(p, 60, y(i), 116, 54)); if (s.held >= 0) gameEffect('prend'); }
    for (let i = 0; i < 5; i++) { put(g, 'borne', 36, y(i)); put(g, 'borne', 444, y(i)); for (const [x, n, side] of [[36, s.left[i], 1], [444, s.right[i], -1]]) { wire(g, [[x, y(i)], [x + side * 44, y(i)]], 13, CHORE_TINTS[n]); wire(g, [[x, y(i) - 3], [x + side * 44, y(i) - 3]], 3, 'rgb(255 255 255 / .45)'); disc(g, x, y(i), 12, '#1f1722'); sign(g, [0, 2, 3, 4, 1][n], x, y(i), 6.5, 1, CHORE_TINTS[n]); } }
    for (const n of s.done) cable([80, y(s.left.indexOf(n))], [400, y(s.right.indexOf(n))], n);
    if (s.held >= 0) {
      const n = s.left[s.held], to = [0, 1, 2, 3, 4].findIndex((i) => within(p, 430, y(i), 100, 56));
      cable([80, y(s.held)], [p.x, p.y], n); disc(g, p.x, p.y, 9, '#e8ad42');
      if (!p.down) { if (to >= 0) { if (s.right[to] === n) { s.done.push(n); s.spark = [400, y(to), t]; gameEffect('etincelle'); } else { s.done.pop(); out = 'missed'; } } s.held = -1; }
    }
    if (s.spark && t - s.spark[2] < 0.3) { const k = (t - s.spark[2]) / 0.3; glow(g, s.spark[0], s.spark[1], 60, 60, '#ffe9a0', 1 - k); for (let i = 0; i < 8; i++) { const a = i / 8 * FULL_TURN; disc(g, s.spark[0] + Math.cos(a) * 46 * k, s.spark[1] + Math.sin(a) * 46 * k, 4 * (1 - k), '#fff3b0'); } }
    return s.done.length >= 5 ? 'done' : out;
  },
  Tuyaux(g, s, p, t, dt) {
    ground(g, 'pierre');
    plate(g, 240, PIPE_Y + PIPE * 2, PIPE_W * PIPE + 16, PIPE_H * PIPE + 16);
    const at = (x, y) => [PIPE_X + PIPE * (x + 0.5), PIPE_Y + PIPE * (y + 0.5)];
    if (p.pressed) { const x = Math.floor((p.x - PIPE_X) / PIPE), y = Math.floor((p.y - PIPE_Y) / PIPE); if (x >= 0 && y >= 0 && x < PIPE_W && y < PIPE_H) { s.cells[y * PIPE_W + x].turn++; gameEffect('cran'); } }
    const [wet, out] = flooded(s), water = (points) => { wire(g, points, 11, '#2f8fe0'); wire(g, points, 5, '#8fdcff'); };
    if (wet.size > (s.wet || 0)) gameEffect('choix');
    s.wet = wet.size;
    for (const [side, y] of [[0, s.from], [1, s.to]]) { const [, cy] = at(0, y), x = side ? 436 : 44; put(g, 'tuyau_droit', x, cy); if (!side || out) water([[x - 24, cy], [x + 24, cy]]); put(g, 'soupape', x + (side ? 14 : -14), cy, { k: 0.5, a: out ? t * 2 : 0 }); }
    s.cells.forEach((c, i) => {
      const [x, y] = at(i % PIPE_W, Math.floor(i / PIPE_W));
      c.shown += (c.turn - c.shown) * (1 - Math.exp(-dt * 22));
      if (within(p, x, y, PIPE, PIPE)) box(g, x - 32, y - 32, 64, 64, 9, 'rgb(255 255 255 / .1)');
      put(g, c.bend ? 'tuyau_coude' : 'tuyau_droit', x, y, { a: c.shown * Math.PI / 2 });
      if (!wet.has(i)) return;
      const [a, b] = choreOpens(c).map((d) => SIDES[d]);
      water(c.bend ? some(9, (i) => { const k = i / 8, q = 1 - k; return [x + 24 * (a[0] * q * q + b[0] * k * k), y + 24 * (a[1] * q * q + b[1] * k * k)]; }) : [[x + 24 * a[0], y + 24 * a[1]], [x + 24 * b[0], y + 24 * b[1]]]);
    });
    if (!out) { s.kept = 0; return ''; }
    s.kept = (s.kept || 0) + dt;
    return s.kept > 0.35 ? 'done' : '';
  },
  Attraper(g, s, p, t) {
    ground(g, 'jardin');
    let out = '', hit = null, best = 30;
    for (const b of s.bugs) { [b.x, b.y] = strayed(t * b.pace, b.seed); const d = Math.hypot(p.x - b.x, p.y - b.y); if (p.pressed && t - b.born > 0.4 && d < best) { best = d; hit = b; } }
    if (hit) {
      s.puff = [hit.x, hit.y, t, hit.bad];
      if (hit.bad) { s.got = Math.max(0, s.got - 2); out = 'missed'; } else { gameEffect(NOTE_UPS[Math.min(5, s.got)]); s.got++; hit.seed += 7.3 + Math.random() * 9; hit.born = t; }
    }
    for (const b of s.bugs) {
      const k = clamp((t - b.born) / 0.4), [nx] = strayed(t * b.pace + 0.05, b.seed), a = clamp((nx - b.x) * 0.12, -0.6, 0.6);
      if (!b.bad) glow(g, b.x, b.y, 46, 46, '#fff08a', (0.55 + 0.35 * Math.sin(t * 5 + b.seed)) * k);
      put(g, b.bad ? 'guepe' : 'luciole', b.x, b.y + Math.sin(t * 30 + b.seed) * 1.5, { a, k: 1.05 * k });
    }
    if (s.puff && t - s.puff[2] < 0.4) { const k = (t - s.puff[2]) / 0.4; for (let i = 0; i < 9; i++) { const a = i / 9 * FULL_TURN; disc(g, s.puff[0] + Math.cos(a) * 44 * k, s.puff[1] + Math.sin(a) * 44 * k, 5 * (1 - k), s.puff[3] ? CHORE_RED : '#fff3a0'); } }
    pips(g, 240, 300, s.got, 8);
    return s.got >= 8 ? 'done' : out;
  },
  Crocheter(g, s, p, t, dt) {
    ground(g, 'metal');
    const [cx, cy] = [160, 160], a = Math.atan2(p.y - cy, p.x - cx);
    if (p.down && !p.pressed && s.last !== null) s.turn += veer(s.last, a) * 0.6;
    s.last = p.down && Math.hypot(p.x - cx, p.y - cy) < 190 ? a : null;
    put(g, 'cadran', cx, cy, { k: 1.18, a: s.turn });
    for (let n = 0; n < 6; n++) { const q = n / 6 * FULL_TURN + s.turn - Math.PI / 2; wrote(g, n * 10, cx + Math.cos(q) * 82, cy + Math.sin(q) * 82, 17, '#f8ead0'); }
    g.fillStyle = '#ff502b'; g.beginPath(); g.moveTo(cx - 11, 14); g.lineTo(cx + 11, 14); g.lineTo(cx, 36); g.fill();
    // Le nombre sous la flèche.
    const now = (((-s.turn / FULL_TURN * 60) % 60) + 60) % 60, tick = Math.round(now), off = Math.abs(((now - s.code[s.next] + 90) % 60) - 30);
    if (tick !== s.tick) { gameEffect('cran'); s.tick = tick; }
    s.kept = off < 0.85 ? s.kept + dt : 0;
    if (s.kept > 0.5) { s.kept = 0; s.next++; gameEffect('cale'); }
    s.code.forEach((n, i) => { const y = 78 + 82 * i, ok = i < s.next, on = i === s.next; plate(g, 386, y, 120, 66); if (on) frame(g, 326, y - 33, 120, 66, 14, GOLD); wrote(g, n, 372, y, 34, ok ? CHORE_GREEN : on ? '#fff' : '#8d7a88'); if (ok) paintIcon(g, 'check', 420, y, 24, CHORE_GREEN); else if (on && s.kept > 0) { g.strokeStyle = CHORE_GREEN; g.lineWidth = 5; g.beginPath(); g.arc(420, y, 10, -Math.PI / 2, -Math.PI / 2 + s.kept / 0.5 * FULL_TURN); g.stroke(); } });
    return s.next >= 3 ? 'done' : '';
  },
  Peser(g, s, p, t, dt) {
    ground(g, 'etabli');
    const slot = (n) => 52 + 75 * n, sum = s.all.reduce((sum, w, n) => sum + (s.on[n] ? w : 0), 0);
    const [px, py] = [240, 66], goal = clamp((sum - s.load) * 0.075, -1, 1);
    s.tilt += (goal - s.tilt) * (1 - Math.exp(-dt * 5));
    const lean = s.tilt * 0.3 + Math.sin(t * 2.2) * 0.008, end = (side) => [px + side * 124 * Math.cos(lean), py + side * 124 * Math.sin(lean)];
    put(g, 'pied', px, 136, { k: 1.05 });
    const seen = [[], []];
    for (const [i, side] of [[0, -1], [1, 1]]) {
      const [x, y] = end(side), low = y + 84;
      wire(g, [[x, y], [x - 50, low]], 2.5, '#c9a05a'); wire(g, [[x, y], [x + 50, low]], 2.5, '#c9a05a');
      if (!i) put(g, 'sac', x, low - 36, { k: 1.02 });
      seen[i] = [x, low]; 
    }
    s.on.forEach((on, n) => {
      const size = 0.62 + 0.035 * s.all[n], row = s.on.slice(0, n).filter(Boolean).length, all = s.on.filter(Boolean).length;
      const [x, y] = on ? [seen[1][0] + (row - (all - 1) / 2) * Math.min(34, 104 / all), seen[1][1] - 22 * size - 4] : [slot(n), 276];
      if (!on) plate(g, slot(n), 282, 66, 62);
      put(g, 'poids', x, y, { k: on ? size * 0.85 : size + (within(p, x, y, 66, 62) ? 0.08 : 0) }); wrote(g, s.all[n], x, y + 6 * size, on ? 13 : 18, '#fff');
      if (p.pressed && within(p, x, y, on ? 32 : 68, on ? 50 : 64) && !s.hit) { s.on[n] = !on; s.hit = true; gameEffect(on ? 'prend' : 'pose'); }
    });
    s.hit = false;
    for (const [x, y] of seen) put(g, 'plateau', x, y + 8);
    wire(g, [end(-1), end(1)], 10, '#a9772a'); wire(g, [end(-1), end(1)], 5, '#f0c060'); disc(g, px, py, 10, '#e8ad42'); disc(g, px, py, 4, '#7a5520');
    s.kept = sum === s.load ? s.kept + dt : 0;
    if (s.kept > 0) glow(g, px, py, 60, 60, CHORE_GREEN, 0.7);
    return s.kept > 0.7 ? 'done' : '';
  },
  Assembler(g, s, p, t, dt, kind, chart) {
    ground(g, 'bureau');
    const size = 88, x0 = 240 - 132, y0 = 28, picture = parlorImage(chart.name), plan = chart.plan, at = (i) => [x0 + size * (i % 3 + 0.5), y0 + size * (Math.floor(i / 3) + 0.5)];
    box(g, x0 - 9, y0 - 9, 282, 282, 10, '#f3e2bd');
    const tile = (n, x, y, k) => {
      if (!picture) return;
      const unit = picture.naturalWidth / plan.taille[0], sx = (plan.feu[0] - 8.25 + 5.5 * (n % 3)) * unit, sy = (plan.feu[1] - 8.25 + 5.5 * Math.floor(n / 3)) * unit;
      g.drawImage(picture, sx, sy, 5.5 * unit, 5.5 * unit, x - size * k / 2 + 1, y - size * k / 2 + 1, size * k - 2, size * k - 2);
    };
    const over = [...Array(9).keys()].find((i) => within(p, ...at(i), size, size)) ?? -1;
    if (p.pressed && over >= 0) { s.held = over; gameEffect('prend'); }
    s.order.forEach((n, i) => { if (i !== s.held) tile(n, ...at(i), 1); if (i === over && s.held >= 0 && i !== s.held) frame(g, at(i)[0] - 43, at(i)[1] - 43, 86, 86, 4, GOLD); });
    if (s.held >= 0) {
      if (p.down) { g.save(); g.shadowColor = 'rgb(0 0 0 / .6)'; g.shadowBlur = 24; tile(s.order[s.held], p.x, p.y, 1.08); g.restore(); }
      else { if (over >= 0 && over !== s.held) { [s.order[over], s.order[s.held]] = [s.order[s.held], s.order[over]]; gameEffect('carte'); } s.held = -1; }
    }
    return s.held < 0 && s.order.every((n, i) => n === i) ? 'done' : '';
  },
  Paires(g, s, p, t, dt) {
    ground(g, 'bureau');
    let out = '';
    const show = t - s.from < 1.5;
    if (s.open.length === 2 && t > s.wait) { if (s.cards[s.open[0]] !== s.cards[s.open[1]]) gameEffect('carte'); s.open = []; }
    s.cards.forEach((n, i) => {
      const x = 72 + 84 * (i % 5), y = 94 + 132 * Math.floor(i / 5), won = s.found.includes(i), up = show || won || s.open.includes(i);
      if (p.pressed && !up && s.open.length < 2 && within(p, x, y, 78, 118)) {
        s.open.push(i); gameEffect('carte');
        if (s.open.length === 2) { const [a, b] = s.open; if (s.cards[a] === s.cards[b]) { s.found.push(a, b); s.open = []; gameEffect(NOTE_UPS[s.found.length / 2]); } else s.wait = t + 0.75; }
      }
      s.turn[i] += ((up ? 1 : -1) - s.turn[i]) * (1 - Math.exp(-dt * 14));
      const k = s.turn[i], w = Math.max(0.06, Math.abs(k)), lift = !up && within(p, x, y, 78, 118) ? 4 : 0;
      g.save(); g.translate(x, y - lift); box(g, -36 * w + 3, -50, 72 * w, 112, 10, 'rgb(0 0 0 / .3)'); g.scale(w, 1);
      if (k > 0) { box(g, -36, -56, 72, 112, 10, '#fbf0d9'); frame(g, -32, -52, 64, 104, 7, won ? CHORE_GREEN : '#e2c48e'); put(g, THINGS[n], 0, 0, { k: 1.02 }); } else { box(g, -36, -56, 72, 112, 10, '#b53a34'); frame(g, -31, -51, 62, 102, 7, '#f2b84b'); for (const [dx, dy] of [[0, -26], [-14, 0], [14, 0], [0, 26]]) disc(g, dx, dy, 7, '#f2b84b'); disc(g, 0, 0, 6, '#fbf0d9'); }
      g.restore();
    });
    return s.found.length >= 10 ? 'done' : out;
  },
  Horloge(g, s, p) {
    ground(g, 'etabli'); put(g, 'horloge', 162, 160, { k: 1.12 });
    const [cx, cy] = [162, 160], a = (Math.atan2(p.x - cx, cy - p.y) + FULL_TURN) % FULL_TURN, far = Math.hypot(p.x - cx, p.y - cy), tip = (q, r) => [cx + Math.sin(q) * r, cy - Math.cos(q) * r];
    // On prend l'aiguille la plus proche du doigt.
    if (p.pressed && far < 150) { const d = s.hands.map((h, n) => Math.min(...[0.4, 0.7, 1].map((k) => Math.hypot(p.x - tip(h, (n ? 96 : 62) * k)[0], p.y - tip(h, (n ? 96 : 62) * k)[1])))); s.held = d[0] < d[1] ? 0 : 1; gameEffect('prend'); }
    if (!p.down) s.held = -1;
    if (s.held === 1) s.hands[1] = Math.round(a / FULL_TURN * 60) % 60 / 60 * FULL_TURN; else if (s.held === 0) s.hands[0] = a;
    const tick = s.held < 0 ? s.tick : Math.round(s.hands[s.held] / FULL_TURN * 60);
    if (tick !== s.tick) { gameEffect('cran'); s.tick = tick; }
    const [h, m] = s.goal, right = [Math.abs(veer(s.hands[0], (h + m / 60) / 12 * FULL_TURN)) < 0.13, Math.abs(veer(s.hands[1], m / 60 * FULL_TURN)) < 0.06];
    [[62, 11], [96, 7]].forEach(([r, w], n) => { wire(g, [tip(s.hands[n], -14), tip(s.hands[n], r)].map(([x, y]) => [x + 2, y + 4]), w, 'rgb(60 30 10 / .25)'); wire(g, [tip(s.hands[n], -14), tip(s.hands[n], r)], w, s.held === n ? '#ff502b' : '#2a1c26'); });
    disc(g, cx, cy, 10, '#e8ad42'); disc(g, cx, cy, 4, '#7a5520');
    plate(g, 386, 120, 156, 76); wrote(g, s.text, 386, 122, 34, '#ffe0a0');
    [tr('Petite aiguille'), tr('Grande aiguille')].forEach((name, n) => { plate(g, 386, 192 + 34 * n, 156, 28); disc(g, 324, 192 + 34 * n, 6, right[n] ? CHORE_GREEN : '#5b4654'); wrote(g, name, 338, 192 + 34 * n, 13, '#f8ead0', 'left'); });
    return right[0] && right[1] && s.held < 0 ? 'done' : '';
  },
  Suivre(g, s, p, t) {
    ground(g, 'etabli'); put(g, 'tissu', 240, 160, { k: 1.06 });
    let out = '';
    const at = seam(s, s.k);
    if (p.down && t - s.slip > 0.5) {
      if (apart(at, [p.x, p.y]) < 40) { let best = s.k, d = apart(at, [p.x, p.y]); for (let k = s.k; k <= Math.min(1, s.k + 0.07); k += 0.004) { const q = apart(seam(s, k), [p.x, p.y]); if (q < d) { d = q; best = k; } } if (d > 17 && s.k > 0.01) { s.slip = t; s.k = Math.max(0, s.k - 0.16); out = 'missed'; } else if (d <= 17) s.k = best; }
      else if (s.k > 0.01 && !p.pressed) { s.slip = t; s.k = Math.max(0, s.k - 0.16); out = 'missed'; }
    }
    for (let k = s.k; k <= 1; k += 0.022) disc(g, ...seam(s, k), 3, 'rgb(255 255 255 / .75)');
    wire(g, some(60, (i) => seam(s, s.k * i / 59)), 2.5, 'rgb(20 30 60 / .5)');
    for (let k = 0; k + 0.018 < s.k; k += 0.03) { const a = seam(s, k), b = seam(s, k + 0.018); wire(g, [[a[0], a[1] + 2], [b[0], b[1] + 2]], 6, 'rgb(20 30 60 / .35)'); wire(g, [a, b], 6, '#ffd04a'); }
    disc(g, ...seam(s, 1), 9, CHORE_GREEN); disc(g, ...seam(s, 0), 6, '#ffd04a');
    const tick = Math.floor(s.k / 0.06); if (tick > s.tick) gameEffect('cran'); s.tick = tick;
    const now = seam(s, s.k), dip = p.down ? Math.sin(t * 18) * 0.12 : 0;
    if (!p.down) hoop(g, ...now, 15 + 3 * Math.sin(t * 5), 3, '#fff');
    put(g, 'aiguille', now[0] + 32, now[1] - 32, { a: dip, k: 0.95 });
    return s.k >= 0.985 ? 'done' : out;
  },
  Mouliner(g, s, p, t, dt) {
    ground(g, 'metal');
    const [cx, cy] = [156, 166], a = Math.atan2(p.y - cy, p.x - cx);
    let by = 0;
    if (p.down && !p.pressed && s.last !== null) { by = veer(s.last, a); s.turn += by; }
    s.last = p.down && Math.hypot(p.x - cx, p.y - cy) < 200 ? a : null;
    if (dt > 0) s.pace += (Math.abs(by) / dt / FULL_TURN - s.pace) * (1 - Math.exp(-dt * 5));
    const goal = 1.35 + 0.45 * Math.sin((t - s.seed) * 0.8), right = Math.abs(s.pace - goal) < 0.42, spot = (v, r) => { const q = Math.PI * (0.75 + 1.5 * clamp(v / 2.8)); return [382 + Math.cos(q) * r, 128 + Math.sin(q) * r]; };
    s.kept = clamp(s.kept + (right ? dt : -dt * 0.35), 0, 4);
    const tick = Math.floor(s.turn / 0.8); if (tick !== s.tick) { gameEffect('cran'); s.tick = tick; }
    disc(g, cx, cy + 4, 116, 'rgb(0 0 0 / .25)'); disc(g, cx, cy, 112, '#333c4b'); hoop(g, cx, cy, 104, 5, right ? CHORE_GREEN : '#59657a');
    put(g, 'manivelle', cx, cy, { a: s.turn, k: 1 });
    put(g, 'manometre', 382, 128, { k: 1.3 }); wire(g, some(13, (i) => spot(goal - 0.42 + 0.84 * i / 12, 45)), 9, right ? CHORE_GREEN : '#58a34a'); wire(g, [spot(s.pace, -12), spot(s.pace, 48)], 5, '#e0483a'); disc(g, 382, 128, 9, '#241b2b');
    gauge(g, 382, 250, 130, s.kept / 3.8);
    return s.kept >= 3.8 ? 'done' : '';
  },
  Composer(g, s, p, t) {
    ground(g, 'metal');
    const show = t < s.until;
    let out = '';
    box(g, 84, 14, 312, 74, 14, '#141f22'); frame(g, 84, 14, 312, 74, 14, '#7a8296');
    for (let n = 0; n < 5; n++) { const x = 128 + 56 * n; if (show || n < s.said) sign(g, s.code[n], x, 51, 17, show ? 1 : 0.9); else box(g, x - 14, 64, 28, 5, 2, '#41595a'); }
    if (show) box(g, 96, 80, 288 * clamp((s.until - t) / 2.6), 4, 2, GOLD);
    s.keys.forEach((n, i) => {
      const x = 240 + 84 * (i % 3 - 1), y = 132 + 72 * Math.floor(i / 3), over = !show && within(p, x, y, 78, 68), hot = s.lit && s.lit[0] === i && t - s.lit[1] < 0.15;
      put(g, 'touche', x, y + (hot || over && p.down ? 3 : 0), { k: over ? 1.03 : 0.98, alpha: show ? 0.55 : 1 }); sign(g, n, x, y - 2 + (hot ? 3 : 0), 15, show ? 0.4 : 1);
      if (!over || !p.pressed) return;
      s.lit = [i, t];
      if (s.code[s.said] === n) { gameEffect('bip'); if (++s.said >= 5) out = 'done'; } else { s.said = 0; s.until = t + 2.6; out = 'missed'; }
    });
    return out;
  },
  Pointer(g, s, p, t, dt, kind) {
    ground(g, 'nuit');
    s.t += Math.min(dt, 0.05);
    const q = s.t * 0.62 + s.seed, spot = (q) => [240 + 150 * Math.sin(q) + 34 * Math.sin(q * 2.7 + 1), kind === 'comete' || !kind ? 140 + 72 * Math.sin(q * 1.6 + 2) + 18 * Math.sin(q * 4.1) : 196 + 26 * Math.sin(q * 1.9) + 8 * Math.sin(q * 5)], [x, y] = spot(q), [bx, by] = spot(q - 0.09);
    if (kind === 'bateau') { g.fillStyle = '#16335c'; g.fillRect(0, 216, 480, 104); for (let i = 0; i < 5; i++) wire(g, some(25, (n) => [n * 20, 222 + 20 * i + 3 * Math.sin(n * 1.3 + t * 2 + i)]), 2.5, faint('#7cc4ff', 0.4 - 0.06 * i)); }
    if (kind === 'bateau' || kind === 'train') { glow(g, x, y, 70, 50, '#ffd58a', 0.35); put(g, kind, x, y + Math.sin(t * 5) * 1.5, { k: 0.72 }); if (kind === 'train') for (let i = 0; i < 5; i++) { const k = (t * 0.9 + i / 5) % 1; disc(g, x - 20 + 40 * k, y - 26 - 34 * k, 4 + 9 * k, `rgb(230 236 255 / ${0.4 * (1 - k)})`); } }
    else { for (let i = 9; i; i--) { const [tx, ty] = spot(q - i * 0.055); disc(g, tx, ty, 9 - i * 0.75, faint('#8fd0ff', 0.4 - i * 0.035)); } glow(g, x, y, 44, 44, '#bfe8ff', 1); disc(g, x, y, 8, '#fff'); }
    const goal = p.x >= 0 ? [p.x, p.y] : s.at, k = 1 - Math.exp(-dt * 4.5);
    s.at = s.at.map((v, i) => v + (goal[i] - v) * k);
    const [ax, ay] = s.at, right = Math.hypot(ax - x, ay - y) < 25;
    s.kept = clamp(s.kept + (right ? dt : -dt * 0.4), 0, 4);
    const tick = Math.floor(s.kept / 0.55); if (tick > s.tick) gameEffect('cran'); s.tick = tick;
    hoop(g, ax, ay, 420, 600, 'rgb(12 8 18 / .9)'); put(g, 'viseur', ax, ay, { k: 0.86 });
    hoop(g, ax, ay, 25, 3, right ? CHORE_GREEN : 'rgb(255 255 255 / .8)');
    for (const [dx, dy] of SIDES) wire(g, [[ax + dx * 34, ay + dy * 34], [ax + dx * 58, ay + dy * 58]], 3, right ? CHORE_GREEN : 'rgb(255 255 255 / .6)');
    gauge(g, 240, 302, 200, s.kept / 3.6);
    return s.kept >= 3.6 ? 'done' : '';
  },
  Allumer(g, s, p, t) {
    ground(g, 'pierre'); wire(g, [[0, 54], [120, 66], [240, 70], [360, 66], [480, 54]], 6, '#2a1c26');
    for (let n = 0; n < 5; n++) {
      const x = 64 + 88 * n, over = within(p, x, 150, 86, 180);
      if (s.on[n]) glow(g, x, 156, 90, 96, '#ffc85a', 0.65 + 0.08 * Math.sin(t * 9 + n * 2));
      put(g, s.on[n] ? 'lanterne_allumee' : 'lanterne_eteinte', x, 136, { k: over ? 1.12 : 1.05 });
      if (over && p.pressed) { for (const j of [n - 1, n, n + 1]) if (j >= 0 && j < 5) s.on[j] = !s.on[j]; gameEffect('etincelle'); }
    }
    pips(g, 240, 268, s.on.filter(Boolean).length, 5);
    return s.on.every(Boolean) ? 'done' : '';
  },
};
// Neuf signes, chacun sa forme et sa couleur.
function sign(g, n, x, y, r, alpha = 1, tint = '') {
  const ink = tint || ['#ff502b', '#d99a1e', '#2f9c86', '#3f86d9', '#d95a9c', '#8a5fd0', '#57a83f', '#e0483a', '#4a6a8a'][n], poly = (points) => { g.beginPath(); for (const [a, b] of points) g.lineTo(x + a * r, y + b * r); g.closePath(); g.fill(); };
  g.save(); g.globalAlpha = alpha; g.fillStyle = ink;
  if (n === 0) disc(g, x, y, r * 0.95, ink);
  else if (n === 1) poly(some(10, (i) => { const a = i / 10 * FULL_TURN - Math.PI / 2, d = i % 2 ? 0.48 : 1.12; return [Math.cos(a) * d, Math.sin(a) * d]; }));
  else if (n === 2) poly([[0, -1.05], [1.05, 0.85], [-1.05, 0.85]]);
  else if (n === 3) box(g, x - r * 0.88, y - r * 0.88, r * 1.76, r * 1.76, r * 0.2, ink);
  else if (n === 4) poly([[0, -1.15], [0.95, 0], [0, 1.15], [-0.95, 0]]);
  else if (n === 5) hoop(g, x, y, r * 0.72, r * 0.42, ink);
  else if (n === 6) { box(g, x - r * 0.26, y - r, r * 0.52, r * 2, r * 0.12, ink); box(g, x - r, y - r * 0.26, r * 2, r * 0.52, r * 0.12, ink); }
  else if (n === 7) for (const d of [-0.68, 0, 0.68]) box(g, x - r * 0.95, y + r * d - r * 0.2, r * 1.9, r * 0.4, r * 0.15, ink);
  else poly([[-0.95, -0.95], [0.95, -0.95], [-0.95, 0.95], [0.95, 0.95]]);
  g.restore();
}

// La carte d'une corvée. `finish` est appelé une fois finie, et montrée finie.
function choreCard(title, gesture, look, chart, finish, close) {
  const card = el('div', 'rf-chore'), head = el('div', 'rf-chore-head'), x = el('button', 'ghost sq'), canvas = el('canvas');
  x.type = 'button'; x.title = tr('Fermer'); x.setAttribute('aria-label', x.title); setIcon(x, 'close', 20); x.onclick = close;
  head.append(el('b', 'grow', title), x);
  canvas.setAttribute('role', 'img'); canvas.setAttribute('aria-label', CHORE_HINTS[gesture]);
  card.append(head, el('p', '', CHORE_HINTS[gesture]), canvas);
  card.setAttribute('role', 'dialog'); card.setAttribute('aria-label', title);
  const p = { x: -1, y: -1, down: false, pressed: false, moved: 0 };
  const follow = (e) => { const r = canvas.getBoundingClientRect(), nx = (e.clientX - r.left) / r.width * BOARD_W, ny = (e.clientY - r.top) / r.height * BOARD_H; if (p.x >= 0) p.moved += Math.hypot(nx - p.x, ny - p.y); p.x = nx; p.y = ny; };
  canvas.onpointerdown = (e) => { if (!e.isPrimary || e.button) return; e.preventDefault(); canvas.setPointerCapture(e.pointerId); p.x = -1; follow(e); p.down = p.pressed = true; };
  canvas.onpointermove = (e) => { if (e.isPrimary) follow(e); };
  canvas.onpointerup = canvas.onpointercancel = (e) => { if (e.isPrimary) p.down = false; };
  canvas.onpointerleave = () => { if (!p.down) p.x = p.y = -1; };
  card.tap = () => { p.pressed = true; };
  let last = performance.now() / 1000, missed = -1, done = 0;
  const state = CHORE_STARTS[gesture](last);
  const draw = (stamp) => {
    if (!canvas.isConnected) return;
    const t = stamp / 1000, dt = Math.max(0, t - last), scale = canvas.clientWidth / BOARD_W * Math.min(2, devicePixelRatio || 1), w = Math.round(BOARD_W * scale), h = Math.round(BOARD_H * scale);
    last = t;
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    const g = canvas.getContext('2d');
    g.setTransform(scale, 0, 0, scale, 0, 0); g.clearRect(0, 0, BOARD_W, BOARD_H);
    const ready = decorPlan('corvees') && parlorImage('corvees');
    const said = CHORE_PLAYS[gesture](g, state, done ? { x: -1, y: -1, moved: 0 } : p, t, ready && !done ? dt : 0, look, chart);
    p.pressed = false; p.moved = 0;
    if (said === 'missed' && !done) { missed = t; gameEffect('rate'); }
    if (said === 'done' && !done) { done = t; night.pours = false; gameEffect('corvee'); }
    if (missed > 0 && t - missed < 0.35) frame(g, 3, 3, BOARD_W - 6, BOARD_H - 6, 15, faint('#ff5a52', 1 - (t - missed) / 0.35));
    if (done) {
      const k = clamp((t - done) / 0.3), size = still() ? 1 : k < 1 ? 1 + 0.3 * Math.sin(k * Math.PI) - (1 - k) ** 2 : 1;
      g.fillStyle = `rgb(31 20 27 / ${0.75 * k})`; g.fillRect(0, 0, BOARD_W, BOARD_H);
      disc(g, BOARD_W / 2, BOARD_H / 2, 60 * Math.max(0.05, size), CHORE_GREEN); paintIcon(g, 'check', BOARD_W / 2, BOARD_H / 2, 74 * Math.max(0.05, size), DARK);
      if (t - done > 0.55) return void finish();
    }
    requestAnimationFrame(draw);
  };
  requestAnimationFrame(draw);
  return card;
}

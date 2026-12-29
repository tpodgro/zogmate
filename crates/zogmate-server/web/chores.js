// Les corvées du refuge : six petits gestes, chacun fini en quelques secondes.
// Mêmes règles et mêmes proportions que `chores.rs`.
'use strict';

const BOARD_W = 392, BOARD_H = 262, BOARD_INK = '#3a2833', CHORE_GREEN = '#7ed069';
const CHORE_TINTS = ['#ff502b', '#f2b84b', '#2f9c86', '#7cc4ff', '#f08fc0', '#8a4fd0'];
// Où une corvée se remplit sans déborder, la zone à toucher, et le temps de chaque clochette.
const FULL_LOW = 0.70, FULL_HIGH = 0.92, ZONE = 0.2, SHOW = 0.55;
const CHORE_HINTS = {
  Viser: tr('Touche quand la braise passe dans la zone, trois fois'),
  Retenir: tr("Regarde l'ordre, puis refais-le"),
  Frotter: tr("Frotte jusqu'à ce qu'il ne reste rien"),
  Regler: tr('Amène chaque curseur sur son repère'),
  Remplir: tr('Reste appuyé, et lâche entre les deux traits'),
  Trier: tr("Touche-les dans l'ordre"),
};
const shuffled = (n) => { const list = [...Array(n).keys()]; for (let i = n - 1; i; i--) { const j = Math.floor(Math.random() * (i + 1)); [list[i], list[j]] = [list[j], list[i]]; } return list; };
const CHORE_STARTS = {
  Viser: () => ({ hits: 0, zone: Math.random() }),
  Retenir: (t) => ({ order: [0, 0, 0, 0].map(() => Math.floor(Math.random() * 4)), said: 0, from: t + 0.5, lit: null }),
  Frotter: () => ({ spots: [...Array(8).keys()].map((n) => ({ x: (0.14 + 0.24 * (n % 4) + 0.1 * (Math.random() - 0.5)) * BOARD_W, y: (0.25 + 0.5 * (n >> 2) + 0.2 * (Math.random() - 0.5)) * BOARD_H, dirt: 1 })) }),
  // Au départ, chaque curseur est loin de son repère.
  Regler: () => { const goal = [0, 0, 0].map(() => 0.1 + 0.8 * Math.random()); return { goal, now: goal.map((g) => (g > 0.5 ? g - 0.4 : g + 0.4)), held: -1, ticks: [] }; },
  Remplir: () => ({ full: [0, 0, 0], held: [] }),
  Trier: () => ({ places: shuffled(6), next: 0 }),
};
const box = (g, x, y, w, h, r, fill) => { g.fillStyle = fill; g.beginPath(); g.roundRect(x, y, w, h, r); g.fill(); };
const frame = (g, x, y, w, h, r, ink) => { g.strokeStyle = ink; g.lineWidth = 3; g.beginPath(); g.roundRect(x, y, w, h, r); g.stroke(); };
const disc = (g, x, y, r, fill) => { g.fillStyle = fill; g.beginPath(); g.arc(x, y, r, 0, Math.PI * 2); g.fill(); };
const faint = (color, part) => color + Math.round(part * 255).toString(16).padStart(2, '0');
const within = (p, x, y, w, h) => Math.abs(p.x - x) <= w / 2 && Math.abs(p.y - y) <= h / 2;

// Un tour de jeu : dessine, lit le pointeur, et dit « done », « missed » ou rien.
const CHORE_PLAYS = {
  Viser(g, s, p, t) {
    const mid = BOARD_H / 2, wide = BOARD_W * 0.86, left = (BOARD_W - wide) / 2, x = (k) => left + 22 + k * (wide - 44);
    // Elle va et vient, un peu plus vite à chaque coup.
    const k = Math.abs((t * (0.75 + 0.15 * s.hits)) % 1 * 2 - 1), low = s.zone * (1 - ZONE);
    box(g, left, mid - 22, wide, 44, 22, BOARD_INK);
    box(g, x(low), mid - 22, x(low + ZONE) - x(low), 44, 8, CHORE_GREEN);
    disc(g, x(k), mid, 27, faint('#ff502b', 0.35)); disc(g, x(k), mid, 18, '#ff502b'); disc(g, x(k), mid, 9, GOLD);
    for (let n = 0; n < 3; n++) disc(g, BOARD_W * (0.42 + 0.08 * n), BOARD_H * 0.82, 9, n < s.hits ? CHORE_GREEN : BOARD_INK);
    if (!p.pressed) return '';
    if (k >= low - 0.02 && k <= low + ZONE + 0.02) { s.zone = Math.random(); gameEffect(`note${1 + 2 * s.hits}`); return ++s.hits >= 3 ? 'done' : ''; }
    s.hits = Math.max(0, s.hits - 1);
    return 'missed';
  },
  Retenir(g, s, p, t) {
    const step = (t - s.from) / SHOW, shown = step >= 0 && step < 4 && step % 1 < 0.72 ? s.order[Math.floor(step)] : -1, mine = t >= s.from + 4 * SHOW;
    let out = '';
    // Chaque clochette sonne une fois, même deux fois de suite la même.
    const now = shown < 0 ? -1 : Math.floor(step);
    if (now >= 0 && now !== s.tick) gameEffect(`grelot${shown + 1}`);
    s.tick = now;
    for (let n = 0; n < 4; n++) {
      const x = BOARD_W * (0.16 + 0.227 * n), y = BOARD_H * 0.48, over = within(p, x, y, 78, 120);
      const glows = shown === n || (s.lit && s.lit[0] === n && t - s.lit[1] < 0.25) || (mine && over && p.down), body = glows ? CHORE_TINTS[n] : faint(CHORE_TINTS[n], 0.38);
      if (glows) disc(g, x, y, 54, faint(CHORE_TINTS[n], 0.25));
      // Une clochette, d'un seul tenant : ses formes ne se voient pas l'une sous l'autre.
      g.fillStyle = body; g.beginPath(); g.arc(x, y - 6, 29, Math.PI, 0); g.lineTo(x + 29, y + 18); g.lineTo(x + 36, y + 19); g.lineTo(x + 36, y + 27); g.lineTo(x + 9, y + 27); g.arc(x, y + 27, 9, 0, Math.PI); g.lineTo(x - 36, y + 27); g.lineTo(x - 36, y + 19); g.lineTo(x - 29, y + 18); g.closePath(); g.fill();
      if (mine && over && p.pressed) {
        s.lit = [n, t]; gameEffect(`grelot${n + 1}`);
        if (s.order[s.said] === n) { s.said++; if (s.said >= 4) out = 'done'; } else { s.said = 0; s.from = t + 0.6; out = 'missed'; }
      }
    }
    for (let n = 0; n < 4; n++) disc(g, BOARD_W * (0.38 + 0.08 * n), BOARD_H * 0.87, 7, n < s.said ? CHORE_GREEN : BOARD_INK);
    return out;
  },
  Frotter(g, s, p) {
    s.spots.forEach((one, n) => {
      if (p.down && one.dirt > 0 && Math.hypot(p.x - one.x, p.y - one.y) < 42) { one.dirt -= Math.min(0.2, p.moved * 0.007); s.rubbed = (s.rubbed || 0) + p.moved; if (one.dirt <= 0.02) gameEffect('choix'); }
      if (one.dirt <= 0.02) return;
      const root = Math.sqrt(one.dirt), ash = faint('#8f8490', 0.35 + 0.65 * one.dirt);
      for (let i = 0; i < 6; i++) { const a = i / 6 * Math.PI * 2 + n; disc(g, one.x + Math.cos(a) * 17, one.y + Math.sin(a) * 12, (9 + i * 7 % 5) * root, ash); }
      disc(g, one.x, one.y, 15 * root, ash);
    });
    if (s.rubbed > 110) { s.rubbed = 0; s.tick = ((s.tick || 0) + 1) % 3; gameEffect(`frotte${s.tick + 1}`); }
    if (p.x >= 0) { g.strokeStyle = p.down ? GOLD : 'rgb(255 255 255 / .47)'; g.lineWidth = 3; g.beginPath(); g.arc(p.x, p.y, 24, 0, Math.PI * 2); g.stroke(); }
    return s.spots.every((one) => one.dirt <= 0.02) ? 'done' : '';
  },
  Regler(g, s, p) {
    const left = 34, wide = BOARD_W - 68, y = (n) => BOARD_H * (0.22 + 0.28 * n);
    if (p.pressed) s.held = [0, 1, 2].findIndex((n) => Math.abs(p.y - y(n)) < 29);
    if (!p.down) s.held = -1;
    if (s.held >= 0) s.now[s.held] = clamp((p.x - left) / wide);
    let good = 0;
    for (let n = 0; n < 3; n++) {
      const right = Math.abs(s.now[n] - s.goal[n]) < 0.035;
      good += right;
      // Un cran tous les trentièmes, et un autre bruit à la bonne place.
      const tick = right ? 100 : Math.floor(s.now[n] * 30);
      if (s.ticks[n] !== undefined && s.ticks[n] !== tick) gameEffect(right ? 'cale' : 'cran');
      s.ticks[n] = tick;
      box(g, left, y(n) - 5, wide, 10, 5, BOARD_INK);
      frame(g, left + s.goal[n] * wide - 13, y(n) - 21, 26, 42, 9, right ? CHORE_GREEN : GOLD);
      disc(g, left + s.now[n] * wide, y(n), 15, CHORE_TINTS[n]); disc(g, left + s.now[n] * wide, y(n), 6, '#fff');
    }
    return good === 3 && s.held < 0 ? 'done' : '';
  },
  Remplir(g, s, p, t, dt) {
    let good = 0, out = '';
    night.pours = false;
    s.full.forEach((_, n) => {
      const x = BOARD_W * (0.2 + 0.3 * n), y = BOARD_H / 2, low = y + 79, level = (k) => low - k * 158, down = p.down && within(p, x, y, 86, 170);
      if (down) { s.full[n] += Math.min(dt, 0.05) * 0.55; night.pours = true; }
      if (s.held[n] && !down && s.full[n] >= FULL_LOW && s.full[n] <= FULL_HIGH) gameEffect('plein');
      s.held[n] = down;
      if (s.full[n] > (down ? 1 : FULL_HIGH)) { s.full[n] = 0; out = 'missed'; }
      const right = !down && s.full[n] >= FULL_LOW;
      good += right;
      box(g, x - 43, y - 85, 86, 170, 18, BOARD_INK);
      if (s.full[n] > 0) box(g, x - 37, level(s.full[n]), 74, low - level(s.full[n]), Math.min(12, s.full[n] * 60), right ? CHORE_GREEN : '#7cc4ff');
      g.fillStyle = GOLD; for (const edge of [FULL_LOW, FULL_HIGH]) g.fillRect(x - 43, level(edge) - 1.5, 86, 3);
    });
    return good === 3 ? 'done' : out;
  },
  Trier(g, s, p) {
    let out = '';
    s.places.forEach((n, place) => {
      const x = BOARD_W * (0.2 + 0.3 * (place % 3)), y = BOARD_H * (0.28 + 0.45 * Math.floor(place / 3)), over = within(p, x, y, 76, 84), done = n < s.next;
      box(g, x - 38, y - 42, 76, 84, 20, done ? CHORE_TINTS[n] : faint(CHORE_TINTS[n], 0.45));
      if (over && !done) frame(g, x - 38, y - 42, 76, 84, 20, GOLD);
      box(g, x - 26, y - 48, 52, 12, 5, '#f6e6cc');
      g.font = '800 32px Rubik, system-ui, sans-serif'; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillStyle = '#fff'; g.fillText(n + 1, x, y + 5);
      if (!over || done || !p.pressed || out) return;
      if (n === s.next) { s.next++; gameEffect(`note${s.next}`); if (s.next >= 6) out = 'done'; } else { s.next = 0; out = 'missed'; }
    });
    return out;
  },
};

// La carte d'une corvée. `finish` est appelé une fois finie, et montrée finie.
function choreCard(title, gesture, finish, close) {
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
    const said = CHORE_PLAYS[gesture](g, state, done ? { x: -1, y: -1, moved: 0 } : p, t, dt);
    p.pressed = false; p.moved = 0;
    if (said === 'missed' && !done) { missed = t; gameEffect('rate'); }
    if (said === 'done' && !done) { done = t; night.pours = false; gameEffect('corvee'); }
    if (missed > 0 && t - missed < 0.35) frame(g, 3, 3, BOARD_W - 6, BOARD_H - 6, 15, faint('#ff5a52', 1 - (t - missed) / 0.35));
    if (done) {
      const k = clamp((t - done) / 0.3), size = still() ? 1 : k < 1 ? 1 + 0.3 * Math.sin(k * Math.PI) - (1 - k) ** 2 : 1;
      g.fillStyle = `rgb(31 20 27 / ${0.75 * k})`; g.fillRect(0, 0, BOARD_W, BOARD_H);
      disc(g, BOARD_W / 2, BOARD_H / 2, 53 * Math.max(0.05, size), CHORE_GREEN); paintIcon(g, 'check', BOARD_W / 2, BOARD_H / 2, 74 * Math.max(0.05, size), DARK);
      if (t - done > 0.55) return void finish();
    }
    requestAnimationFrame(draw);
  };
  requestAnimationFrame(draw);
  return card;
}

// Le village de « Loup-garou », vivant : son ciel, ses fumées, son feu et sa brume.
// Mêmes images et mêmes mouvements que `gui/village.rs`.
'use strict';

const VILLAGE_ART = ['ciel', 'lune', 'nuages', 'nuit', 'jour', 'lueurs', 'halo', 'devant'];
const outside = { day: 0, red: 0, last: 0, plan: null, tinted: new Map() };
const vart = (name) => parlorImage(`village-${name}`);

function warmVillage() {
  for (const name of VILLAGE_ART) vart(name);
  for (const name of ['roles', 'tetes', 'tombe']) vart(name);
  if (!outside.plan) { outside.plan = {}; fetch('jeux/village.json').then((r) => (r.ok ? r.json() : Promise.reject(r.status))).then((p) => { outside.plan = p; }).catch((e) => { outside.plan = null; log('village :', e); }); }
}
// Une image teintée, préparée une fois : le canevas ne sait pas multiplier une couleur.
function vtint(name, color) {
  const key = name + color, img = vart(name);
  if (!img) return null;
  let done = outside.tinted.get(key);
  if (!done) {
    done = document.createElement('canvas'); done.width = img.naturalWidth; done.height = img.naturalHeight;
    const g = done.getContext('2d');
    g.drawImage(img, 0, 0); g.globalCompositeOperation = 'multiply'; g.fillStyle = color; g.fillRect(0, 0, done.width, done.height);
    g.globalCompositeOperation = 'destination-in'; g.drawImage(img, 0, 0);
    outside.tinted.set(key, done);
  }
  return done;
}
function forgetOutside() { outside.tinted.clear(); outside.day = 0; outside.red = 0; outside.last = 0; }

// Le village se peint du plus loin au plus près. `day` : le jour s'est levé ; `red` : les
// Loups-garous rôdent, ou ont gagné.
function paintVillage(g, W, H, t, day, red) {
  const dt = outside.last ? Math.min(0.1, Math.max(0, t - outside.last)) : 9, calm = still();
  outside.last = t;
  const near = (from, to, secs) => (calm || dt > 1 ? to : from + clamp(to - from, -dt / secs, dt / secs));
  outside.day = near(outside.day, day ? 1 : 0, 2.6); outside.red = near(outside.red, red ? 1 : 0, 1.6);
  const d = gently(outside.day), r = gently(outside.red), n = 1 - d;
  if (calm) t = 20;
  const k = Math.max(W / 1920, H / 1200) * 1.02, w = 1920 * k, h = 1200 * k, x0 = (W - w) / 2, y0 = H - h * 0.99;
  const at = ([u, v]) => [x0 + u * w, y0 + v * h], halo = (color) => vtint('halo', color);
  const blob = (color, x, y, rad, a, tall = 1) => { const img = halo(color); if (img && a > 0.004) { g.globalAlpha = Math.min(1, a); g.drawImage(img, x - rad, y - rad * tall, rad * 2, rad * 2 * tall); } };
  const band = (name, color, y, high, speed, a, shift = 0) => {
    const img = vtint(name, color); if (!img || a <= 0.004) return;
    const wide = high * 4, from = -(((t * speed + shift * wide) % wide) + wide) % wide;
    g.globalAlpha = a; for (let x = from; x < W; x += wide) g.drawImage(img, x, y, wide + 1, high);
  };
  g.globalCompositeOperation = 'source-over'; g.globalAlpha = 1; g.fillStyle = '#0b1030'; g.fillRect(0, 0, W, H);
  const sky = vart('ciel');
  if (sky) {
    const half = sky.naturalHeight / 2;
    g.drawImage(sky, 0, 0, sky.naturalWidth, half, 0, 0, W, H);
    if (d) { g.globalAlpha = d; g.drawImage(sky, 0, half, sky.naturalWidth, half, 0, 0, W, H); }
  }
  g.globalCompositeOperation = 'lighter';
  for (let i = 0; i < 46; i++) { const a = luckOf(i, 1), b = luckOf(i, 2), s = luckOf(i, 3); blob('#dfe6ff', a * W, b * b * H * 0.42, 1.6 + 3.2 * s, n * (0.25 + 0.75 * Math.abs(Math.sin(t * (0.5 + s) + i * 2)))); }
  // La lune se couche quand le soleil se lève.
  const size = clamp(Math.min(W, H) * 0.085, 28, 74), mx = W / 2 + Math.min(W * 0.36, w * 0.26), my = H * (0.14 + 0.6 * d), sx = W / 2 - Math.min(W * 0.34, w * 0.27), sy = H * (0.14 + 0.62 * n);
  blob('#ffe0a0', mx, my, size * 4.6, 0.36 * n * (1 - r)); blob('#ff4a30', mx, my, size * 5.4, 0.62 * n * r);
  blob('#fff0c0', sx, sy, size * 6, 0.5 * d); blob('#fffbe8', sx, sy, size * 1.9, d); blob('#ffffff', sx, sy, size * 1.2, d);
  g.globalCompositeOperation = 'source-over';
  for (const [color, a] of [['#ffffff', n], ['#ff8a68', n * r]]) { const moon = a > 0.004 && vtint('lune', color); if (moon) { g.globalAlpha = a; g.drawImage(moon, mx - size, my - size, size * 2, size * 2); } }
  const deck = Math.max(H * 0.2, 90);
  band('nuages', '#7f86c8', H * 0.015, deck * 1.25, 7, 0.42 * n); band('nuages', '#ffffff', H * 0.015, deck * 1.25, 7, 0.9 * d);
  band('nuages', '#a99ad0', H * 0.15, deck, 13, 0.36 * n, 0.45); band('nuages', '#ffffff', H * 0.15, deck, 13, 0.75 * d, 0.45);
  fliers(g, W, H, t, d, r, calm);
  g.globalAlpha = 1;
  const dark = vart('nuit'), light = vart('jour'), glow = vart('lueurs');
  if (dark && d < 1) g.drawImage(dark, x0, y0, w, h);
  if (light && d) { g.globalAlpha = d; g.drawImage(light, x0, y0, w, h); }
  if (glow && n) {
    g.globalCompositeOperation = 'lighter'; const half = glow.naturalHeight / 2;
    for (const [i, a, b] of [[0, 2.3, 5.9], [1, 1.7, 4.6]]) { g.globalAlpha = n * (0.87 + 0.08 * Math.sin(t * a + i * 2) + 0.05 * Math.sin(t * b + i)); g.drawImage(glow, 0, half * i, glow.naturalWidth, half, x0, y0, w, h); }
  }
  const plan = outside.plan || {};
  // Les cheminées fument.
  g.globalCompositeOperation = 'source-over';
  (plan.fumees || []).forEach((spot, i) => {
    const [x, y] = at(spot);
    for (let q = 0; q < 7; q++) {
      const p = (t * 0.1 + q / 7 + i * 0.37) % 1, a = Math.min(1, p * 7) * (1 - p) ** 1.4, sway = Math.sin(t * 0.7 + p * 5 + i) * 0.006 * p;
      const px = x + (0.045 * p * p + sway) * w, py = y - 0.15 * p * h, rad = (0.006 + 0.022 * p) * w;
      blob('#9a98c4', px, py, rad, a * 0.34 * n); blob('#ffffff', px, py, rad, a * 0.6 * d);
    }
  });
  if (plan.feu) {
    const [x, y] = at(plan.feu);
    g.globalCompositeOperation = 'lighter';
    blob('#ff7a28', x, y - 0.02 * h, 0.075 * w, (0.42 + 0.06 * Math.sin(t * 9)) * (0.35 + 0.65 * n));
    for (let q = 0; q < 16; q++) {
      const p = (t * 1.15 + q * 0.618) % 1, side = luckOf(q, 5) - 0.5, wave = Math.sin(t * 6 + q * 2.4) * 0.003 * p;
      blob(p < 0.35 ? '#ffc860' : p < 0.7 ? '#ff8a2c' : '#e8401c', x + (side * 0.026 * (1 - p) + wave) * w, y + (0.006 - 0.075 * p) * h, 0.0155 * w * (1 - p * 0.72), 0.62 * (1 - p) ** 0.7, 1.35);
    }
    for (let q = 0; q < 9; q++) { const p = (t * 0.32 + q * 0.271) % 1; blob('#ffb050', x + (Math.sin(t * 1.3 + q * 3) * 0.018 * p + (luckOf(q, 6) - 0.5) * 0.03) * w, y - (0.03 + 0.24 * p) * h, 2.6 * (1 - p) + 0.8, 1 - p); }
  }
  g.globalCompositeOperation = 'source-over';
  band('nuages', '#b3b8f0', H * 0.56, H * 0.3, -10, 0.17 * n + 0.05 * d, 0.2); band('nuages', '#a8a4e0', H * 0.7, H * 0.36, 16, 0.2 * n + 0.04 * d, 0.7);
  // Des lucioles la nuit, des feuilles le jour.
  for (let q = 0; q < 18; q++) {
    const a = luckOf(q, 7), b = luckOf(q, 8), c = luckOf(q, 9), x = (a + 0.035 * Math.sin(t * (0.3 + c * 0.4) + q)) * W, y = (0.52 + 0.42 * b + 0.03 * Math.sin(t * (0.5 + a * 0.5) + q * 2)) * H;
    g.globalCompositeOperation = 'lighter'; const lit = Math.max(0, Math.sin(t * (0.7 + c) + q * 1.7));
    blob('#d8ff7a', x, y, 9, 0.5 * n * lit); blob('#fbffd0', x, y, 3, n * lit);
    g.globalCompositeOperation = 'source-over';
    if (d > 0.01 && q < 9) { const p = (t * (0.035 + 0.02 * c) + a) % 1, turn = t * (1 + c) + q; g.globalAlpha = d * Math.min(1, 5 * (1 - p)); g.fillStyle = ['#e8803a', '#f0b04a', '#c85a34'][q % 3]; g.beginPath(); g.ellipse(((b + p * 0.35) % 1) * W + Math.sin(turn) * 16, p * H, 5.5, 1.2 + 2.4 * Math.abs(Math.sin(turn)), turn, 0, 7); g.fill(); }
  }
  // Les branches, tout près.
  const high = H * 1.04, broad = high / 2, away = Math.max(0, broad * 0.62 - W * 0.17);
  for (const [color, a] of [['#3d4a86', 1], ['#e6f0dc', d]]) {
    const img = a > 0.004 && vtint('devant', color); if (!img) continue;
    for (const side of [1, -1]) {
      g.save(); g.globalAlpha = a;
      if (side < 0) { g.translate(W, 0); g.scale(-1, 1); }
      g.translate(-away - 8 + Math.sin(t * 0.55 + side) * 4, -H * 0.02 + Math.sin(t * 0.4 + side * 2) * 3); g.rotate(Math.sin(t * 0.5 + side) * 0.006);
      g.drawImage(img, 0, 0, broad, high); g.restore();
    }
  }
  // De l'ombre sous les textes, et la peur quand les loups sortent.
  g.globalAlpha = 1;
  const top = g.createLinearGradient(0, 0, 0, H);
  top.addColorStop(0, `rgb(8 8 30 / ${0.5 - 0.2 * d})`); for (const stop of [0.3, 0.72]) top.addColorStop(stop, `rgb(8 8 30 / ${0.16 - 0.11 * d})`); top.addColorStop(1, 'rgb(8 8 30 / .6)');
  g.fillStyle = top; g.fillRect(0, 0, W, H);
  if (r > 0.004) {
    const beat = 0.34 + 0.08 * Math.sin(t * 1.8), edge = g.createRadialGradient(W / 2, H / 2, Math.min(W, H) * 0.3, W / 2, H / 2, Math.hypot(W, H) * 0.56);
    edge.addColorStop(0, 'rgb(150 10 20 / 0)'); edge.addColorStop(1, `rgb(150 10 20 / ${beat * r})`); g.fillStyle = edge; g.fillRect(0, 0, W, H);
  }
}
const gently = (x) => x * x * (3 - 2 * x);
// Toujours le même tirage pour la même chose.
const luckOf = (i, salt) => { const v = Math.sin(i * 127.1 + salt * 311.7) * 43758.5453; return v - Math.floor(v); };

// Des oiseaux le jour, des chauves-souris la nuit.
function fliers(g, W, H, t, d, r, calm) {
  if (calm) return;
  const flock = (count, color, a, size, speed, flap) => {
    if (a < 0.01) return;
    g.globalAlpha = a; g.strokeStyle = g.fillStyle = color; g.lineCap = 'round';
    for (let i = 0; i < count; i++) {
      const p = (t * speed * (0.8 + 0.4 * luckOf(i, 11)) + luckOf(i, 12)) % 1.3 - 0.15, x = (i % 2 ? 1 - p : p) * W, y = (0.08 + 0.22 * luckOf(i, 13) + 0.025 * Math.sin(t * 0.8 + i * 3)) * H, s = size * (0.7 + 0.6 * luckOf(i, 14)), up = Math.sin(t * flap + i * 2);
      g.beginPath();
      if (color === '#0c0a20') { g.moveTo(x, y); g.quadraticCurveTo(x - s * 0.5, y - s * 0.7 * up - s * 0.2, x - s, y - s * 0.35 * up); g.quadraticCurveTo(x - s * 0.55, y - s * 0.1 * up + s * 0.12, x, y + s * 0.3); g.quadraticCurveTo(x + s * 0.55, y - s * 0.1 * up + s * 0.12, x + s, y - s * 0.35 * up); g.quadraticCurveTo(x + s * 0.5, y - s * 0.7 * up - s * 0.2, x, y); g.fill(); }
      else { g.lineWidth = 1.8; g.moveTo(x - s, y - s * 0.4 * up); g.quadraticCurveTo(x - s * 0.4, y - s * 0.35, x, y); g.quadraticCurveTo(x + s * 0.4, y - s * 0.35, x + s, y - s * 0.4 * up); g.stroke(); }
    }
  };
  flock(5, '#2d4a68', d * 0.8, 10, 0.022, 6); flock(4 , '#0c0a20', (1 - d) * (0.55 + 0.4 * r), 13, 0.05, 13);
}

// Une tombe et sa bougie, posées au bas de la case ; `k` : elle sort de terre.
function paintGrave(g, x, y, size, k = 1) {
  const img = vart('tombe'); if (!img) return;
  const s = size * 1.02, up = gently(k);
  g.save(); g.beginPath(); g.rect(x - s, y - s * 1.2, s * 2, s * 1.24); g.clip();
  g.globalAlpha = Math.min(1, k * 4); g.drawImage(img, x - s / 2, y - s * 0.97 + (1 - up) * s * 0.8, s, s); g.restore();
}

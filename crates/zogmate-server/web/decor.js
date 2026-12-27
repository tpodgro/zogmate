// Les deux décors de Gribouille : l'atelier où l'on choisit son mot, et le podium de la fin, que le
// poker partage. Les images viennent de `jeux/` ; les flammes, les mots et les confettis se posent dessus.
'use strict';

const PLUM = '#241019', SHEET_PAINTS = ['#ff502b', '#f2b84b', '#2f9c86'], CONFETTI = ['#ff502b', '#f2b84b', '#2f9c86', '#7cc4ff', '#f08fc0', '#fff3df'];
const decor = { plans: {}, hot: [0, 0, 0] };

function decorPlan(name) {
  if (decor.plans[name] === undefined) {
    decor.plans[name] = null;
    fetch(`jeux/${name}.json`).then((r) => (r.ok ? r.json() : Promise.reject(r.status))).then((p) => { decor.plans[name] = p; }).catch((e) => { delete decor.plans[name]; log('décor :', e); });
  }
  return decor.plans[name];
}
// Les décors se chargent pendant qu'on attend les joueurs.
function warmDecor(...names) {
  for (const name of names) { decorPlan(name); parlorImage(name); parlorImage(name + '-feu'); }
}

// L'image posée dans la zone. `at` : un point de l'image, de 0 à 1.
const decorView = (left, top, wide, high) => ({ left, top, wide, high, at: ([u, v]) => [left + u * wide, top + v * high] });
// Les noms s'écrivent au pied des marches.
const NAMES = 0.772;
// Le podium entre le titre et ce qui est écrit dessous, sans jamais couper les gagnants.
function podiumView(w, h, [iw, ih]) {
  const ratio = iw / ih, high = Math.min(Math.max(h, w / ratio), w / 0.5 / ratio, Math.max(150, h - 216) / 0.5, Math.max(150, h - 146) / NAMES), wide = high * ratio;
  return decorView((w - wide) / 2, Math.min(0, h - 146 - high * NAMES), wide, high);
}
// L'atelier : à l'étroit, on s'approche des trois feuilles.
function atelierView(w, h, [iw, ih]) {
  const ratio = iw / ih, wide = Math.max(w, h * ratio) * mixed(1.27, 1, clamp((w - 420) / 240));
  return decorView((w - wide) / 2, 0, wide, wide / ratio);
}

function paintDecor(g, W, H, name, view, plan, time) {
  const ground = parlorImage(name), light = parlorImage(name + '-feu');
  g.fillStyle = PLUM; g.fillRect(0, 0, W, H);
  if (!ground) return;
  paintRoom(g, view, ground);
  if (light) { g.globalCompositeOperation = 'lighter'; g.globalAlpha = 0.45 + 0.12 * Math.sin(time * 7.3) * Math.sin(time * 2.9); paintRoom(g, view, light); g.globalAlpha = 1; g.globalCompositeOperation = 'source-over'; }
  plan.ampoules.forEach((at, n) => { const size = view.wide * 0.019; glow(g, ...view.at(at), size, size, '#ffc070', 0.35 + 0.3 * Math.max(0, Math.sin(time * 3.1 - n * 0.9))); });
  // Là où l'image s'arrête avant la zone, elle se fond dans le noir.
  const fade = (x0, y0, x1, y1) => { const k = g.createLinearGradient(x0, y0, x1, y1); k.addColorStop(0, PLUM); k.addColorStop(1, PLUM + '00'); g.fillStyle = k; g.fillRect(Math.min(x0, x1), Math.min(y0, y1), Math.abs(x1 - x0) || W, Math.abs(y1 - y0) || H); };
  const right = view.left + view.wide, low = view.top + view.high, soft = view.wide * 0.08;
  if (view.left > 0.5) { fade(view.left - 1, 0, view.left + soft, 0); fade(right + 1, 0, right - soft, 0); }
  if (low < H - 0.5) fade(0, low + 1, 0, low - soft);
}
// `foot` : là où la flamme est posée. `size` : sa hauteur.
const standing = (seat, [x, y], size, looks, more) => ({ seat, r: size * 0.42, flame: [x, y - size * 0.42 * FOOT], looks, asleep: !G.table.seats[seat].here, ...more });

function paintPodium(g, W, H, ratio, view, plan, time, age) {
  const order = G.table.stage.Over, unit = plan.marches[0][2] * view.wide;
  const all = [1, 2, 0].filter((n) => order[n] !== undefined).map((n) => {
    // Le troisième arrive d'abord, le premier en dernier.
    const k = still() ? 1 : clamp((age - 0.25 * (2 - n)) / 0.55), [x, y] = view.at(plan.marches[n]);
    const hop = still() || k < 1 || n ? 0 : Math.abs(Math.sin(time * 3.4)) * unit * 0.16, drop = (1 - k * k) * unit * 5;
    return { k, n, ...standing(order[n], [x, y - drop - hop], unit * [3.7, 3, 2.75][n], n ? view.at([0.5, 0.36]) : [W / 2, H * 2], n ? {} : { cheer: 0.3 + 0.25 * Math.sin(time * 5) }) };
  });
  if (all.length) glow(g, ...view.at([plan.marches[0][0], 0.42]), unit * 3.2, unit * 3.2, GOLD, 0.4);
  seatFlames(all, { room: { feu: [0.5, 1] }, at: view.at }, time, ratio);
  for (const c of all) if (c.k > 0) paintSeated(g, c.paint, ratio);
  if (still()) return;
  // Les confettis tombent sans fin, plus nombreux au début.
  const piece = clamp(unit * 0.13, 4, 9);
  for (let i = 0; i < 90; i++) {
    const a = (i * 0.61803) % 1, b = (i * 0.41421) % 1, fall = time * (0.07 + b * 0.07) + a * 7 + b;
    if (i > 45 && age > 7) break;
    const x = ((b * 7.3 + a) % 1) * W + Math.sin(time * 1.3 + i) * 14, y = (fall % 1) * (H + 40) - 20;
    g.save(); g.translate(x, y); g.rotate(time * (1 + b * 2) + i); g.scale(1, Math.cos(time * (2 + a * 3) + i)); g.fillStyle = CONFETTI[i % CONFETTI.length]; g.fillRect(-piece / 2, -piece / 3, piece, piece * 0.66); g.restore();
  }
}

// Une feuille : `u` de gauche à droite et `v` de haut en bas, de 0 à 1.
const onSheet = (view, [a, b, c, d], u, v) => view.at([0, 1].map((n) => mixed(mixed(a[n], b[n], u), mixed(d[n], c[n], u), v)));
function paintAtelier(g, W, H, ratio, view, plan, time) {
  const d = G.table.stage.Draw, mine = G.table.me === d.artist, unit = plan.place[2] * view.wide, { hot } = decor;
  const buttons = mine ? G.nodes.over.querySelectorAll('.sk-choice') : [];
  let looks = mine ? view.at([0.5, 0.3]) : view.at([0.5 + 0.3 * Math.sin(time * 0.9), 0.33]);
  plan.feuilles.forEach((sheet, n) => {
    const b = buttons[n], on = b && b.matches(':hover, :focus-visible');
    hot[n] = still() ? Number(!!on) : clamp(hot[n] + (on ? 0.16 : -0.12));
    if (on) looks = onSheet(view, sheet, 0.5, 0.5);
    if (hot[n] > 0) {
      // La peinture monte depuis le bas de la feuille.
      const top = mixed(0.9, 0.15, 1 - (1 - hot[n]) ** 3); g.fillStyle = SHEET_PAINTS[n]; g.beginPath();
      for (let i = 0; i <= 24; i++) g.lineTo(...onSheet(view, sheet, i / 24, top + 0.018 * Math.sin(i * 0.8 + time * 4 + n)));
      g.lineTo(...onSheet(view, sheet, 1, 1)); g.lineTo(...onSheet(view, sheet, 0, 1)); g.fill();
    }
    if (!mine) {
      const size = view.wide * 0.1;
      g.save(); g.translate(...onSheet(view, sheet, 0.5, 0.5)); g.rotate((still() ? 0 : Math.sin(time * 2 + n * 2) * 0.08)); g.font = bold(size); g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillStyle = SHEET_PAINTS[n]; g.fillText('?', 0, 0); g.restore();
    }
  });
  const who = standing(d.artist, view.at(plan.place), unit * 3.9, looks);
  seatFlames([who], { room: { feu: [0.5, 1] }, at: view.at }, time, ratio);
  paintSeated(g, who.paint, ratio);
}

// Le titre, les mots et leurs boutons, posés sur l'atelier.
function placeChoices(view, plan, W) {
  G.nodes.over.querySelector('h3').style.fontSize = `${clamp(W / 25, 13.5, 23)}px`;
  const g = document.createElement('canvas').getContext('2d');
  G.nodes.over.querySelectorAll('.sk-choice').forEach((b, n) => {
    const sheet = plan.feuilles[n], [ax, ay] = onSheet(view, sheet, 0, 0), [bx, by] = onSheet(view, sheet, 1, 0), [dx, dy] = onSheet(view, sheet, 0, 1), [cx, cy] = onSheet(view, sheet, 0.5, 0.5);
    const wide = Math.hypot(bx - ax, by - ay), high = Math.hypot(dx - ax, dy - ay);
    // Le plus grand possible, sans couper un mot.
    let size = clamp(wide * 0.17, 13, 34);
    for (; size > 9; size--) {
      g.font = bold(size);
      const words = b.textContent.split(/\s+/), longest = Math.max(...words.map((w) => g.measureText(w).width));
      if (longest <= wide * 0.88 && Math.ceil(g.measureText(b.textContent).width / (wide * 0.8)) * size * 1.15 < high * 0.66) break;
    }
    Object.assign(b.style, { left: `${cx - wide / 2}px`, top: `${cy - high / 2}px`, width: `${wide}px`, height: `${high}px`, rotate: `${Math.atan2(by - ay, bx - ax)}rad`, fontSize: `${size}px`, visibility: 'visible' });
  });
}
// Le nom de chacun, au pied de sa marche.
function placeNames(view, plan, W) {
  G.nodes.body.querySelectorAll('.podium-name').forEach((one) => {
    const n = Number(one.dataset.place), step = plan.marches[n], wide = Math.min((plan.marches[2][0] - plan.marches[1][0]) * view.wide / 2 - 6, 190);
    const [x, y] = view.at([step[0], NAMES]);
    Object.assign(one.style, { left: `${clamp(x, wide / 2, W - wide / 2)}px`, top: `${y}px`, width: `${wide}px`, visibility: 'visible' });
  });
}

// Fait vivre un décor tant que sa toile est à l'écran.
function runDecor(name) {
  const canvas = el('canvas', 'decor'), born = performance.now();
  canvas.setAttribute('aria-hidden', 'true');
  let last = 0, laid = '', seen = 0;
  // Le texte a été refait : il faut le reposer.
  canvas.addEventListener('lay', () => { laid = ''; });
  const frame = (stamp) => {
    if (!canvas.isConnected || !G.table || !G.nodes) return;
    requestAnimationFrame(frame);
    const W = canvas.clientWidth, H = canvas.clientHeight, plan = decorPlan(name);
    if (!W || !H || !plan || stamp - last < (still() ? 150 : 31)) return;
    last = stamp;
    if (!seen && (parlorImage(name) || stamp - born > 3000)) seen = stamp;
    const ratio = Math.min(2, devicePixelRatio || 1), w = Math.round(W * ratio), h = Math.round(H * ratio);
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    const g = canvas.getContext('2d'), podium = name === 'podium', view = (podium ? podiumView : atelierView)(W, H, plan.taille), time = still() ? 0 : stamp / 1000;
    g.setTransform(ratio, 0, 0, ratio, 0, 0); g.imageSmoothingQuality = 'high';
    paintDecor(g, W, H, name, view, plan, time);
    if (podium) paintPodium(g, W, H, ratio, view, plan, time, seen ? (stamp - seen) / 1000 : 0);
    else paintAtelier(g, W, H, ratio, view, plan, time);
    if (laid !== `${W} ${H}`) { laid = `${W} ${H}`; if (podium) placeNames(view, plan, W); else placeChoices(view, plan, W); }
  };
  requestAnimationFrame(frame);
  return canvas;
}

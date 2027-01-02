// La table de poker : la salle en volume, les flammes assises autour, les cartes
// et les jetons. Mêmes places et mêmes règles que `parlor.rs` et `poker.rs`.
'use strict';

const HIDDEN_CARD = 255;
const SUIT_NAMES = ['♠', '♥', '♦', '♣'];
const HANDS = [tr('Carte haute'), tr('Paire'), tr('Double paire'), tr('Brelan'), tr('Suite'), tr('Couleur'), tr('Full'), tr('Carré'), tr('Quinte flush'), tr('Quinte flush royale')];
const HEIGHTS = LANG === 'en' ? ['2', '3', '4', '5', '6', '7', '8', '9', '10', 'J', 'Q', 'K', 'A'] : ['2', '3', '4', '5', '6', '7', '8', '9', '10', 'V', 'D', 'R', 'A'];
const cardName = (c) => (c === HIDDEN_CARD ? tr('Carte cachée') : HEIGHTS[c >> 2] + ' ' + SUIT_NAMES[c % 4]);

// Hauteur du tapis, relevé des cartes posées, et du milieu d'une flamme à son pied.
const FELT = 1.33, TILT = 0.22, FOOT = 0.98, FLAME_SIZE = 1 / 0.42;
const GOLD = '#ffb45c', DARK = '#141518', PLATE = '#171012';
// La planche des cartes : une case de 240 × 340, dont 5 de vide autour de la carte.
const CELL_W = 240, CELL_H = 340, CARD_HIGH = CELL_H / CELL_W, CELL_GROW = 240 / 230;
const DEALER = 5, CHIPS = [[1000, 4], [500, 1], [100, 0], [50, 3], [10, 2]];

// Rayon d'un spectateur sur les gradins, plus petit que celui d'un joueur.
const GUEST = 0.5;
const parlor = { plan: null, others: null, gradins: null, guests: [], images: new Map(), drawn: 0, running: false, seen: new Map(), table: null };

// Les salles, dans l'ordre du protocole (49) ; la première a ses images sans nom. Une salle
// que cette page ne connaît pas encore ressemble au salon.
const ROOM_KEYS = ['', 'plage', 'toit', 'station', 'coffre'];
const ROOM_NAMES = [tr('Le salon'), tr('La plage'), tr('Le toit'), tr('La station'), tr('Le coffre-fort')];
const roomName = (n) => ROOM_NAMES[n] || ROOM_NAMES[0];
function roomFiles(n = G.room) {
  const key = ROOM_KEYS[n] ? ROOM_KEYS[n] + '-' : '';
  return { small: `salle-${key}mini`, ground: (size) => `salle-${key}${size}`, stands: (size) => `gradins-${key}${size}` };
}
// Ce que la salle a de différent : son feu, ses lueurs, leur couleur et celle de l'ombre du bas.
const roomLook = () => (parlor.others && parlor.others[ROOM_KEYS[G.room]]) || { halo: '#ffb866', ombre: '#241216' };
// Les salles au choix, chacune en petit avec son nom.
function roomChoice() {
  const row = el('div', 'game-rooms'); row.setAttribute('role', 'group'); row.setAttribute('aria-label', tr('Salle'));
  ROOM_KEYS.forEach((_, n) => {
    const b = el('button', G.room === n ? 'on' : ''), view = el('i'); b.type = 'button'; b.setAttribute('aria-pressed', G.room === n);
    view.style.backgroundImage = `url(jeux/${roomFiles(n).small}.webp)`; b.append(view, el('span', '', roomName(n)));
    b.onclick = () => { if (G.room !== n) act({ Room: n }); }; row.append(b);
  });
  return row;
}

// Une image de la salle, demandée la première fois qu'on en a besoin.
function parlorImage(name, then = null) {
  let img = parlor.images.get(name);
  if (!img) { img = new Image(); img.src = `jeux/${name}.webp`; parlor.images.set(name, img); }
  if (loaded(img)) return img;
  if (then) img.addEventListener('load', then, { once: true });
  return null;
}
function parlorPlan() {
  if (!parlor.plan) { parlor.plan = {}; fetch('jeux/salle.json').then((r) => (r.ok ? r.json() : Promise.reject(r.status))).then((p) => { parlor.plan = p; }).catch((e) => { parlor.plan = null; log('salle de poker :', e); }); }
  if (!parlor.gradins) { parlor.gradins = {}; fetch('jeux/gradins.json').then((r) => (r.ok ? r.json() : Promise.reject(r.status))).then((p) => { parlor.gradins = p; }).catch((e) => { log('gradins :', e); }); }
  if (!parlor.others) { parlor.others = {}; fetch('jeux/salles.json').then((r) => (r.ok ? r.json() : Promise.reject(r.status))).then((p) => { parlor.others = p; }).catch((e) => { log('salles :', e); }); }
  return parlor.plan;
}

// La salle se charge pendant qu'on attend les joueurs.
function warmParlor() {
  parlorPlan();
  const room = $('game'), size = room.clientWidth < room.clientHeight * 1.25 ? 'haut' : 'large', files = roomFiles(), name = files.ground(size);
  for (const one of [name, name + '-feu', files.stands(size), 'cartes', 'jetons']) parlorImage(one);
}

// Où s'assoient les autres, selon leur nombre : toujours en face et bien répartis.
const SEATING = [[], [4], [3, 5], [2, 4, 6], [2, 3, 5, 6], [2, 3, 4, 5, 6], [1, 2, 3, 5, 6, 7], [1, 2, 3, 4, 5, 6, 7], [0, 1, 2, 3, 4, 5, 6, 7]];

// La salle posée dans la zone : elle la couvre, sans jamais couper les joueurs.
function parlorView(w, h, room) {
  const ratio = room.taille[0] / room.taille[1], [sw, sh] = room.utile;
  const wide = Math.min(Math.max(w, h * ratio), w / sw, h / sh * ratio), high = wide / ratio, left = (w - wide) * 0.5, top = Math.min(0, h - high) * 0.6;
  const at = ([x, y, z]) => { const [u, v, k] = room.vue.map((r) => r[0] * x + r[1] * y + r[2] * z + r[3]); return [left + u / k * wide, top + v / k * high]; };
  return { room, left, top, wide, high, at, felt: ([x, y]) => at([x, y, FELT]), unit: ([x, y, z]) => at([x + 0.5, y, z])[0] - at([x - 0.5, y, z])[0] };
}
const paintRoom = (g, view, img) => g.drawImage(img, view.left, view.top, view.wide, view.high);
// Le contour de la table : elle se repeint devant ceux qui sont assis derrière.
function tableEdge(view) {
  const [a, b, z] = view.room.table, r = Math.min(a, b), long = Math.abs(a - b), edge = new Path2D();
  for (let n = 0; n < 96; n++) {
    const sin = Math.sin(n / 96 * Math.PI * 2), cos = Math.cos(n / 96 * Math.PI * 2);
    edge.lineTo(...view.at([r * cos + (a > b ? long * (Math.sign(cos) || 1) : 0), r * sin + (a > b ? 0 : long * (Math.sign(sin) || 1)), z]));
  }
  edge.closePath();
  return edge;
}

// --- Cartes et jetons -----------------------------------------------------------------------------
function cardCell(c) {
  if (c === HIDDEN_CARD) return [12, 4];
  const rank = c >> 2, suit = c % 4;
  return LANG === 'en' && rank >= 9 && rank <= 11 ? [suit * 3 + rank - 9, 4] : [rank, suit];
}
// `to` donne l'endroit de chaque point, de -0,5 à 0,5 sur la largeur et la hauteur.
function paintCard(g, c, lit, to) {
  const a = to(-0.5, -0.5), b = to(0.5, -0.5), d = to(-0.5, 0.5), e = to(0.5, 0.5), o = to(0, 0);
  const x = [(b[0] - a[0] + e[0] - d[0]) / 2, (b[1] - a[1] + e[1] - d[1]) / 2], y = [(d[0] - a[0] + e[0] - b[0]) / 2, (d[1] - a[1] + e[1] - b[1]) / 2];
  // Une unité vaut la largeur de la carte, dans les deux sens.
  const put = (dy = 0) => g.transform(x[0], x[1], y[0] / CARD_HIGH, y[1] / CARD_HIGH, o[0], o[1] + dy);
  const shape = (grow, fill, dy) => { g.save(); put(dy); g.fillStyle = fill; g.beginPath(); g.roundRect(-0.5 - grow / 2, -CARD_HIGH / 2 - grow / 2, 1 + grow, CARD_HIGH + grow, 0.142 + grow / 2); g.fill(); g.restore(); };
  shape(0.03, 'rgb(0 0 0 / .31)', y[1] * 0.045);
  if (lit) shape(0.13, GOLD);
  const sheet = parlorImage('cartes');
  if (!sheet) return shape(0, '#fff6e9');
  const [col, row] = cardCell(c), w = CELL_GROW, h = CARD_HIGH * CELL_GROW;
  g.save(); put(); g.drawImage(sheet, col * CELL_W, row * CELL_H, CELL_W, CELL_H, -w / 2, -h / 2, w, h); g.restore();
}
function heldCard(g, [cx, cy], w, angle, c, lit) {
  const sin = Math.sin(angle), cos = Math.cos(angle);
  paintCard(g, c, lit, (u, v) => { const x = u * w, y = v * w * CARD_HIGH; return [cx + x * cos - y * sin, cy + x * sin + y * cos]; });
}
// Posée sur la table, un peu relevée vers nous par `tilt`.
function laidCard(g, view, [x, y, z], w, angle, tilt, c, lit) {
  const sin = Math.sin(angle), cos = Math.cos(angle), up = Math.sin(tilt), flat = Math.cos(tilt), h = w * CARD_HIGH;
  paintCard(g, c, lit, (u, v) => { const dx = u * w * cos - v * h * sin, dy = u * w * sin + v * h * cos; return view.at([x + dx, y - dy * flat, z + (h / 2 - dy) * up]); });
}
function paintChip(g, x, y, r, which) {
  const img = parlorImage('jetons');
  if (img) g.drawImage(img, which * img.naturalWidth / 6, 0, img.naturalWidth / 6, img.naturalHeight, x - r * 1.06, y - r * 0.795, r * 2.12, r * 1.59);
}
// Les jetons qui font cette somme : des piles d'au plus cinq, trois au plus.
function chipPiles(n) {
  const all = [];
  for (const [value, which] of CHIPS) { all.push(...Array(Math.min(9, Math.floor(n / value))).fill(which)); n %= value; }
  if (!all.length) all.push(2);
  return [0, 5, 10].map((i) => all.slice(i, i + 5)).filter((p) => p.length);
}
function paintStacks(g, [x, y], r, n) {
  const piles = chipPiles(n), wide = r * 2.08, left = x - wide * (piles.length - 1) / 2;
  piles.forEach((pile, i) => {
    const px = left + i * wide;
    g.fillStyle = 'rgb(0 0 0 / .27)'; g.beginPath(); g.ellipse(px + r * 0.18, y + r * 0.22, r * 1.15, r * 0.7, 0, 0, Math.PI * 2); g.fill();
    // Une pile faite à la main n'est jamais bien droite.
    pile.forEach((which, k) => paintChip(g, px + ((k * 7 + i * 3) % 5 - 2) * r * 0.025, y - k * r * 0.245, r, which));
  });
}
const bold = (size) => `700 ${size}px Rubik, system-ui, sans-serif`;
// Un texte centré dans une pastille, gardé dans la zone.
function paintTag(g, w, x, y, text, size, fill, ink, pad = size, [low, top] = [0, w]) {
  g.font = bold(size); g.textBaseline = 'middle';
  const half = g.measureText(text).width / 2 + pad / 2, cx = Math.max(half + 4, Math.min(w - half - 4, Math.max(low + half, Math.min(top - half, x)))), high = size * 1.55;
  pill(g, cx - half, y - high / 2, half * 2, high, fill);
  g.fillStyle = ink; g.textAlign = 'center'; g.fillText(text, cx, y + size * 0.06); g.textAlign = 'left';
}
// Où se posent les cinq cartes de la table.
function tableauBox(view) {
  const [cw, gap, y] = view.room.tableau, wide = cw * 2.5 + gap * 2, high = cw * CARD_HIGH, sin = Math.sin(TILT), cos = Math.cos(TILT);
  return [...view.at([-wide, y + high * cos / 2, FELT + high * sin]), ...view.at([wide, y - high * cos / 2, FELT])];
}
// `board` : des cartes sont posées. Rend de quoi écrire la somme, par-dessus tous les jetons.
function paintBet(g, w, view, at, n, big, board = false) {
  const unit = view.unit([0, 0, FELT]), k = big ? 1.15 : 1, r = clamp(unit * 0.19, 6.5, 17) * k, size = clamp(unit * 0.2, 11.5, 17) * k;
  const tag = (x, y) => () => paintTag(g, w, x, y, amount(n), size, 'rgb(23 16 18 / .82)', '#fff');
  if (!big) {
    paintStacks(g, at, r, n);
    // Dessous, il cacherait une carte de la table : au-dessus des jetons.
    g.font = bold(size);
    const under = at[1] + r * 0.75 + size * 0.75, half = (g.measureText(amount(n)).width + size) / 2, [x0, y0, x1, y1] = tableauBox(view), hides = board && at[0] + half > x0 && at[0] - half < x1 && under + size * 0.78 > y0 && under - size * 0.78 < y1;
    return tag(at[0], hides ? at[1] - r * (0.8 + 0.245 * 4) - size * 0.8 : under);
  }
  // Le pot écrit sa somme à côté : dessous, il y a les cartes.
  g.font = bold(size);
  const chips = chipPiles(n).length * r * 1.04, half = (g.measureText(amount(n)).width + size) / 2;
  paintStacks(g, [at[0] - half - 2, at[1]], r, n);
  return tag(at[0] + chips + 2, at[1] - r * 0.2);
}
// --- La table -------------------------------------------------------------------------------------
// De 0 à 1 depuis la première fois qu'on voit cette carte ou cette mise.
function parlorSeen(key, secs, now) {
  if (still()) return 1;
  if (!parlor.seen.has(key)) parlor.seen.set(key, now);
  return 1 - (1 - clamp((now - parlor.seen.get(key)) / secs / 1000)) ** 3;
}
// Une carte en vol, du paquet à sa place : elle passe au-dessus de la table.
const flight = (from, to, k) => to.map((v, i) => mixed(from[i], v, k) + (i === 2 ? Math.sin(k * Math.PI) * 0.8 : 0));

// Les flammes de la table, calculées d'un coup par la carte graphique.
function seatFlames(chairs, view, t, ratio) {
  const fire = view.at(view.room.feu), list = [];
  cheerSpots(chairs.filter((c) => !c.guest));
  for (const c of chairs) {
    const seat = c.guest ? { identity: c.guest.identity, name: c.guest.nickname } : G.table.seats[c.seat], u = c.guest || (seat && personHere(seat.identity)); if (!seat) continue;
    const cheer = c.cheer !== undefined && !!u && !c.asleep, mood = c.asleep || (!u && !isRobot(seat)) ? 'away' : !u ? 'calm' : cheer ? 'talking' : moodOf(u), level = still() || !u ? 0 : cheer ? c.cheer : S.levels.get(u.id) || 0, size = c.r * FLAME_SIZE, seed = (hashName(seat.identity) % 997) / 997;
    const [jx, jy] = tossJolt(seat.identity), x = c.flame[0] + jx * c.r, y = c.flame[1] + c.r * (FOOT + jy), my = y - size * 0.4, dir = ([a, b]) => { const n = Math.hypot(a - x, b - my) || 1; return [(a - x) / n, (b - my) / n]; };
    const [gx, gy] = dir(c.looks), [fx, fy] = dir(fire), voice = mood === 'talking' ? 0.16 + 0.84 * level : 0;
    c.paint = {
      x, y, size, mood, form: flameForm(seat.identity, shapeOf(seat.identity), skinFor(seat.identity)), color: badgeColor(seat.name, lookOf(seat.identity)),
      now: { t: t + seed * 9, level: voice, pose: POSES[mood], life: 1, lean: 0, shock: 0, shout: 0, gum: still() ? undefined : gumAt('poker-' + seat.identity, mood === 'talking') },
      gaze: { x: gx, y: gy, aim: 0, blink: !still() && (t + seed * 5) % (3 + seed * 3) < 0.15 }, back: false, spin: 0, shown: 1,
      light: { sky: [1.12, 0.97, 0.9], day: 0.55, fx, fy, behind: fire[1] > my, warm: 0.45, own: 0.25 + 0.4 * Math.min(1, voice) },
    };
    list.push(c.paint);
  }
  if (S.settings.solid === false || !stage3d.ready() || !stage3d.flames) return;
  for (const f of list) f.volume = flameVolume(f.x, f.y, f.size, f);
  stage3d.volumes(list, ratio).forEach((cell, i) => { list[i].cell = cell; });
}
// --- Les gradins ----------------------------------------------------------------------------------
// Une image par salle, celle de gauche ; celle de droite est son reflet (`tools/gen-gradins.py`).
function paintBleachers(g, view, size) {
  const img = parlorImage(roomFiles().stands(size)), plan = parlor.gradins[size];
  if (!img || !plan) return;
  const [x0, y0, x1, y1] = plan.cadre, w = (x1 - x0) * view.wide, h = (y1 - y0) * view.high, y = view.top + y0 * view.high;
  g.drawImage(img, view.left + x0 * view.wide, y, w, h);
  g.save(); g.translate(view.left + (1 - x0) * view.wide, y); g.scale(-1, 1); g.drawImage(img, 0, 0, w, h); g.restore();
}
// Les places, un côté puis l'autre, les meilleures d'abord ; le rang du fond se peint en premier.
// Une place libre n'a pas de `guest`.
function bleacherSeats(view, size, looks, now) {
  const plan = parlor.gradins[size]; if (!plan) return [];
  return plan.places.flatMap(([x, y, z], i) => [[i * 2, [x, y, z]], [i * 2 + 1, [-x, y, z]]]).sort((a, b) => b[1][1] - a[1][1]).map(([n, at]) => {
    const guest = S.clients.get(G.bench[n]) || null, foot = view.at(at), full = view.unit(at) * GUEST, r = full * (guest ? 0.05 + 0.95 * parlorSeen(`gradin ${guest.id}`, 0.4, now) : 1);
    return { guest, foot, r, flame: [foot[0], foot[1] - r * FOOT], looks };
  });
}
// Le nom d'un spectateur sous la souris, et les coussins libres pour qui veut s'asseoir.
function aimBleachers(canvas) {
  const under = (ev) => {
    const r = canvas.getBoundingClientRect(), x = ev.clientX - r.left, y = ev.clientY - r.top, [px, py] = [(c) => c.foot[0] - x, (c) => (c.guest ? c.flame[1] : c.foot[1]) - y];
    if ([...cheers.spots.values()].some((s) => Math.hypot(s.x - x, s.y - y) < s.r)) return null;
    return parlor.guests.findLast((c) => (c.guest || maySit()) && Math.abs(px(c)) < c.r && Math.abs(py(c)) < c.r * (c.guest ? 1.1 : 0.7)) || null;
  };
  canvas.addEventListener('pointermove', (ev) => {
    const on = under(ev); if (!on) return;
    canvas.style.cursor = on.guest ? '' : 'pointer'; canvas.title = on.guest ? on.guest.nickname : tr("S'asseoir avec les spectateurs");
  });
  canvas.addEventListener('click', (ev) => { const on = under(ev); if (on && !on.guest) act({ Watch: true }); });
}

function paintSeated(g, f, ratio) {
  if (!f) return;
  paintShadow(g, f.x, f.y, f.size * 0.5, f.size * 0.15, 0.45);
  if (!f.cell) return paintFlame(g, f.x, f.y, f.size, f);
  const { volume: v, cell: c } = f;
  paintBehind(g, f.x, f.y, f.size, f);
  g.drawImage(stage3d.canvas, c.x, c.y, c.w, c.h, v.x + v.around[0] * v.unit, v.y - v.around[3] * v.unit, c.w / ratio, c.h / ratio);
  paintOver(g, f.x, f.y, f.size, f);
}

// Ce que quelqu'un vient de faire, ou de gagner.
// `within` : ce qu'il ne dépasse pas, pour ne pas cacher un voisin.
function paintSaid(g, w, x, y, h, v, within) {
  const quiet = 'rgb(23 16 18 / .85)';
  if (h.won > 0) return paintTag(g, w, x, y, (h.rank !== null && v.best.length ? HANDS[h.rank] + '  ' : '') + '+' + amount(h.won), 12.5, GOLD, DARK, 18, within);
  if (v.over && h.rank !== null && h.status !== 'Folded') return paintTag(g, w, x, y, HANDS[h.rank], 12.5, quiet, '#fff', 18, within);
  if (!h.last || h.status === 'Out' || v.over) return;
  if (h.last.Raise !== undefined) paintTag(g, w, x, y, tr`Relance à ${amount(h.last.Raise)}`, 12.5, '#ff502b', DARK, 18, within);
  else paintTag(g, w, x, y, { Fold: tr('Se couche'), Check: tr('Parole'), Call: tr('Suit') }[h.last], 12.5, quiet, '#fff', 18, within);
}
// Ce qu'on écrit à la place des jetons de quelqu'un qui n'en a plus.
const outText = (i) => (G.felt && G.felt.coming[i] > 0 ? tr('Prochain coup') : inCash() ? tr('Sans jetons') : G.felt && G.felt.entries[i] === 0 ? tr('Arrive') : tr('Éliminé'));
const handOut = (h) => h.status === 'Folded' || h.status === 'Out';

function paintTable(g, W, H, ratio, room, stamp) {
  const t = G.table, v = t.stage.Poker, me = t.me !== null && v.hands[t.me] ? t.me : null, narrow = W < 640, tall = room === parlor.plan.haut;
  const foot = me === null ? 10 : W < 780 ? 128 : 84, view = parlorView(W, H - foot * (tall ? 0.75 : 0.25), room), time = still() ? 0 : stamp / 1000;
  const size = tall ? 'haut' : 'large', name = roomFiles().ground(size), look = roomLook(), ground = parlorImage(name), light = parlorImage(name + '-feu');
  g.fillStyle = look.ombre; g.fillRect(0, 0, W, H);
  // Le feu éclaire toute la pièce, et vacille.
  const warm = 0.62 + 0.12 * Math.sin(time * 9.1) * Math.sin(time * 3.3) + 0.08 * Math.sin(time * 5.7);
  const warmed = () => { if (!light) return; g.globalCompositeOperation = 'lighter'; g.globalAlpha = warm; paintRoom(g, view, light); g.globalAlpha = 1; g.globalCompositeOperation = 'source-over'; };
  if (ground) {
    paintRoom(g, view, ground);
    const fire = look.feu || room.feu; paintFire(g, ...view.at(fire), view.unit(fire), 0.62, time, null);
    warmed();
    // Après le feu : son éclat ne connaît pas les gradins, et y dessinerait ce qu'ils cachent.
    paintBleachers(g, view, size);
    (look.lueurs || room.lueurs).forEach((at, n) => { const size = view.unit(at) * 0.55; glow(g, ...view.at(at), size, size, look.halo, 0.3 + 0.1 * Math.sin(time * 2.3 + n * 1.7)); });
  }
  const count = v.hands.length, places = SEATING[count - (me !== null)] || SEATING[8], first = me === null ? 0 : me + 1;
  const chairs = places.map((place, k) => {
    const at = room.places[place].siege, r = clamp(view.unit(at) * 0.72, 17, 90), [x, y] = view.at(at), seat = (first + k) % count, h = v.hands[seat];
    // Assis de l'autre côté : la table cache ses pieds.
    return { seat, place, r, flame: [x, y - r * FOOT], far: place >= 3 && place <= 5, out: handOut(h), asleep: handOut(h) || h.away };
  });
  const pot = view.felt(room.pot);
  // On regarde celui qui joue, ou le tapis quand c'est son tour.
  for (const c of chairs) { const o = c.seat === v.turn ? null : chairs.find((o) => o.seat === v.turn); c.looks = o ? o.flame : pot; }
  // Ma flamme, à gauche de mes cartes.
  const mw = clamp(H * 0.118, 58, 96), high = mw * CARD_HIGH, mine = [W / 2, H - foot - high / 2 + 2], mr = mw * (narrow ? 0.38 : 0.46);
  const self = me === null ? null : { seat: me, r: mr, flame: [mine[0] - mw * 1.05 - mr - 12, mine[1] + (narrow ? high / 2 - mr : high * 0.12)], looks: pot, asleep: v.hands[me].away };
  const actor = chairs.find((o) => o.seat === v.turn), guests = parlor.guests = bleacherSeats(view, size, actor ? actor.flame : pot, stamp), sat = guests.filter((c) => c.guest);
  seatFlames([...sat, ...chairs, ...(self ? [self] : [])], view, time, ratio);
  const flame = (c) => {
    if (v.over && v.hands[c.seat].won > 0) glow(g, ...c.flame, c.r * 3.2, c.r * 3.2, GOLD, 0.55);
    paintSeated(g, c.paint, ratio);
  };
  // Les spectateurs, derrière tous les joueurs.
  for (const c of sat) paintSeated(g, c.paint, ratio);
  for (const c of chairs) if (c.far) flame(c);
  if (ground) { g.save(); g.clip(tableEdge(view)); paintRoom(g, view, ground); warmed(); g.restore(); }
  paintFuse(g, view, time);
  for (const c of chairs) if (!c.far) flame(c);

  // Les cartes des autres, puis celles de la table.
  const [cw, gap, line] = room.tableau, deck = room.paquet;
  for (const c of chairs) {
    const h = v.hands[c.seat];
    // Éliminé à l'instant : ses cartes restent le temps de voir pourquoi.
    if (c.out && !(v.over && h.status === 'Out')) continue;
    const shown = h.cards.length > 0 && h.cards[0] !== HIDDEN_CARD, w = cw * (shown ? 0.94 : 0.66), [x, y] = room.places[c.place].cartes;
    h.cards.forEach((face, n) => {
      const side = n * 2 - 1, k = parlorSeen(`${v.number} main ${c.seat} ${n}`, 0.36, stamp);
      laidCard(g, view, flight(deck, [x + side * w * (shown ? 0.42 : 0.3), y, FELT + n * 0.02], k), w, -side * 0.09 + (1 - k) * 1.2, shown ? 0.4 : TILT, face, v.over && h.won > 0 && v.best.includes(face));
    });
  }
  v.board.forEach((c, n) => {
    const k = parlorSeen(`${v.number} tableau ${n}`, 0.38, stamp), best = v.over && v.best.includes(c);
    laidCard(g, view, flight(deck, [(n - 2) * (cw + gap), line, FELT + (best ? 0.16 : 0)], k), cw, (1 - k) * 0.9, TILT, c, best);
  });
  const sums = [];
  if (v.pot > 0 && !v.over) sums.push(paintBet(g, W, view, pot, v.pot, true));
  // Les mises glissent du joueur vers le tapis, ou du pot vers le gagnant.
  for (const [i, n] of [...chairs.map((c) => [c.seat, c.place]), ...(self ? [[me, 0]] : [])]) {
    const h = v.hands[i], place = room.places[n], spot = view.felt(place.mise);
    if (v.button === i) paintChip(g, ...view.felt(place.bouton), clamp(view.unit([0, 0, FELT]) * 0.18, 7, 16), DEALER);
    const won = h.won > 0, sum = won ? h.won : v.over ? 0 : h.bet; if (!sum) continue;
    const from = won ? pot : view.felt(place.cartes), to = won ? view.felt(place.cartes) : spot, k = parlorSeen(`${v.number} jetons ${v.board.length} ${i} ${won ? 'gain' : sum}`, won ? 0.9 : 0.34, stamp);
    // Le gain rejoint son joueur, puis laisse voir les cartes.
    if (!won || k < 0.99) sums.push(paintBet(g, W, view, to.map((s, j) => mixed(from[j], s, k)), sum, won, v.board.length > 0));
  }
  for (const write of sums) write();
  const tags = chairs.map((c) => paintPlate(g, W, c, v, tall));
  for (const tag of tags) tag();
  if (self) paintMine(g, W, H, view, foot, self, { mine, mw, high }, flame, stamp);
}

// Son nom et ses jetons ; rend de quoi écrire, par-dessus, ce qu'il vient de faire.
function paintPlate(g, W, c, v, tall) {
  const h = v.hands[c.seat], turn = v.turn === c.seat, size = clamp(c.r * 0.38, 11.5, 15), w = size * 7.4, high = size * 2.9, up = c.far ? -1 : 1;
  // En face, il est au-dessus de la flamme : la table est dessous.
  const x = clamp(c.flame[0], w / 2 + 4, W - w / 2 - 4), y = Math.max(4 + high / 2 + size * 1.9, c.flame[1] + up * (c.r * (c.far ? 1.45 : 1.02) + high / 2));
  g.fillStyle = turn ? GOLD : 'rgb(23 16 18 / .9)'; g.beginPath(); g.roundRect(x - w / 2, y - high / 2, w, high, size); g.fill();
  g.globalAlpha = c.out && !turn ? 0.55 : 1; g.font = bold(size); g.textBaseline = 'middle'; g.textAlign = 'center';
  const line = (text, ink, dy) => { const cut = clipText(g, text, w - size); g.fillStyle = turn ? DARK : ink; g.fillText(cut, x, y + dy); };
  line(seatName(c.seat), '#fff', -size * 0.5);
  line(h.status === 'Out' ? outText(c.seat) : h.away ? tr('Absent') : h.status === 'AllIn' && !h.chips ? tr('Tapis') : amount(h.chips), GOLD, size * 0.64);
  g.globalAlpha = 1; g.textAlign = 'left';
  const within = c.place === 3 ? [0, x + w / 2] : c.place === 5 ? [x - w / 2, W] : !tall ? undefined : c.place < 3 ? [0, c.flame[0] - c.r * 1.1] : [c.flame[0] + c.r * 1.1, W];
  // Dans la salle en hauteur, le voisin du dessus est trop près : on l'écrit à côté.
  return c.far ? () => paintSaid(g, W, x, y - high / 2 - size * 0.95, h, v, within) : tall ? () => paintSaid(g, W, c.flame[0], c.flame[1], h, v, within) : () => paintSaid(g, W, c.flame[0], c.flame[1] - c.r * 1.5, h, v);
}

// Mes deux cartes, en main, devant la table.
function paintMine(g, W, H, view, foot, self, { mine: [x, y], mw, high }, flame, stamp) {
  const v = G.table.stage.Poker, h = v.hands[self.seat], gone = h.status === 'Folded' || (h.status === 'Out' && !v.over);
  // Le bas s'assombrit sous mes boutons.
  const low = Math.min(H, view.top + view.high), rise = Math.min(H - foot, low) - 70, shade = g.createLinearGradient(0, rise, 0, low);
  const dusk = roomLook().ombre; shade.addColorStop(0, dusk + '00'); shade.addColorStop(1, dusk + (low < H ? '' : 'db'));
  g.fillStyle = shade; g.fillRect(0, rise, W, H - rise);
  const from = view.at(view.room.paquet);
  h.cards.forEach((c, n) => {
    const side = n * 2 - 1, k = parlorSeen(`${v.number} main ${self.seat} ${n}`, 0.4, stamp), to = [x + side * mw * 0.47, y + (gone ? mw * 0.2 : 0)];
    heldCard(g, to.map((s, j) => mixed(from[j], s, k)), mw * (0.5 + 0.5 * k), side * 0.07 + 1 - k, c, v.over && h.won > 0 && v.best.includes(c));
  });
  if (h.status === 'Folded' && h.cards.length) { g.fillStyle = dusk + 'a8'; g.beginPath(); g.roundRect(x - mw * 1.06, y + mw * 0.2 - high * 0.54, mw * 2.12, high * 1.08, mw * 0.16); g.fill(); }
  flame(self);
  // Mes jetons, et ce que valent mes cartes.
  const left = x + mw * 1.05 + 10, top = y + (W < 640 ? high / 2 - (h.rank === null ? 16 : 38) : high * 0.02), chips = h.status === 'Out' ? outText(self.seat) : h.status === 'AllIn' && !h.chips ? tr('Tapis') : amount(h.chips), rank = h.rank === null ? '' : HANDS[h.rank];
  const big = `800 ${W < 420 ? 17 : 20}px Rubik, system-ui, sans-serif`, small = bold(W < 420 ? 12.5 : 14);
  g.textBaseline = 'middle';
  g.font = big; const wide = g.measureText(chips).width + 34; g.font = small;
  g.fillStyle = 'rgb(23 16 18 / .82)'; g.beginPath(); g.roundRect(left, top - 18, Math.max(wide, rank ? g.measureText(rank).width : 0) + 24, rank ? 56 : 34, 14); g.fill();
  paintChip(g, left + 23, top, 12, 0);
  if (rank) { g.fillStyle = GOLD; g.fillText(rank, left + 12, top + 24); }
  g.font = big; g.fillStyle = '#fff'; g.fillText(chips, left + 41, top + 1);
  if (h.won > 0) paintSaid(g, W, x, y - high * 0.5 - 18, h, v);
}

function drawParlor(stamp) {
  const canvas = G.nodes && G.nodes.body.querySelector('.pk-room');
  if (!canvas || !G.table || !G.shown || stageOf(G.table) !== 'Poker') { parlor.running = false; return; }
  requestAnimationFrame(drawParlor);
  const W = canvas.clientWidth, H = canvas.clientHeight, plan = parlorPlan();
  // Trente images par seconde suffisent au feu ; sans animation, on suit la partie.
  if (!W || !H || !plan || !plan.large || stamp - parlor.drawn < (still() ? 150 : 31)) return;
  parlor.drawn = stamp;
  const ratio = Math.min(2, devicePixelRatio || 1), w = Math.round(W * ratio), h = Math.round(H * ratio);
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
  const g = canvas.getContext('2d');
  g.setTransform(ratio, 0, 0, ratio, 0, 0); g.imageSmoothingQuality = 'high';
  paintTable(g, W, H, ratio, W < H * 1.25 ? plan.haut : plan.large, stamp);
}
function renderPoker() {
  const t = G.table, v = t.stage.Poker, { body } = G.nodes, me = t.me !== null && v.hands[t.me] ? t.me : null;
  // Mes boutons restent en place tant que c'est le même tour : la glissière aussi.
  let room = body.querySelector('.pk-room');
  if (!room) { body.textContent = ''; room = el('canvas', 'pk-room'); room.setAttribute('role', 'img'); body.append(room, el('div', 'pk-moves')); aimTosses(room); aimBleachers(room); }
  // Ce que dit la table, pour qui ne la voit pas.
  const said = [me === null ? [] : v.hands[me].cards, v.board].filter((c) => c.length).map((c) => c.map(cardName).join(', '));
  room.setAttribute('aria-label', [GAME_NAMES.Poker, ...said, `${tr('Pot')} ${amount(v.pot)}`].join('. '));
  const current = `${v.number} `;
  for (const key of parlor.seen.keys()) if (!key.startsWith(current)) parlor.seen.delete(key);
  if (!parlor.running) { parlor.running = true; requestAnimationFrame(drawParlor); }
  renderMoves(v, me, body.clientWidth < 940);
  renderHands();
  tickGame();
}
// --- Le coup choisi d'avance -------------------------------------------------------------------------
// Il part tout seul quand mon tour arrive, s'il vaut encore. Mêmes règles que `premove.rs`.
// `Follow` : parole, ou suivre ce qui est demandé maintenant ; `Any` : suivre toute mise.
const EARLY = 300; // au début de mon tour, un clic visait encore un choix d'avance
// Ce qu'il me faudrait ajouter pour suivre, même hors de mon tour.
function owedBy(v, me) {
  if (v.turn === me) return v.call;
  // Une grosse blinde à tapis peut valoir moins que ce qu'il faut suivre.
  const h = v.hands[me], most = Math.max(v.board.length ? 0 : v.blinds[1], ...v.hands.map((o) => o.bet));
  return Math.min(h.chips, Math.max(0, most - h.bet));
}
function preOffers(v, me) {
  const h = v.hands[me];
  if (v.turn === null || v.turn === me || v.over || h.away || h.status !== 'Playing') return [];
  const owed = owedBy(v, me);
  // J'ai déjà joué : mon tour ne revient que si quelqu'un relance.
  if (h.last && !owed) return ['Fold', 'Any'];
  const rival = v.hands.some((o, i) => i !== me && o.status === 'Playing');
  return ['Fold', 'Follow', 'Any', ...(rival && h.chips > owed ? ['Raise'] : [])];
}
const makePre = (wish, v, me) => ({ wish, number: v.number, street: v.board.length, owed: owedBy(v, me) });
// Une carte de plus l'annule, et une mise de plus aussi, sauf pour qui se couche ou suit tout.
function preStands(pre, v, me) {
  const h = v.hands[me];
  return pre.number === v.number && pre.street === v.board.length && !v.over && !h.away && h.status === 'Playing' && (pre.wish === 'Fold' || pre.wish === 'Any' || owedBy(v, me) === pre.owed);
}
// Mon tour est là : le coup à jouer, `Confirm`, ou rien si le choix ne vaut plus.
function settlePre(pre, v, me) {
  if (!preStands(pre, v, me)) return null;
  if (pre.wish === 'Fold') return v.call ? 'Fold' : 'Confirm';
  if (pre.wish === 'Raise') return v.raise[1] ? { Raise: v.raise[0] } : null;
  return v.call ? 'Call' : 'Check';
}
function renderPre(box, v, me, offers) {
  const h = v.hands[me], owed = owedBy(v, me), row = el('div', 'pk-pre');
  const labels = {
    Fold: tr('Se coucher'), Any: tr('Suivre toute mise'), Raise: v.hands.some((o) => o.bet) ? tr('Relance min') : tr('Mise min'),
    Follow: !owed ? tr('Parole') : owed >= h.chips ? tr`Suivre à tapis : ${amount(owed)}` : tr`Suivre ${amount(owed)}`,
  };
  for (const wish of offers) {
    const on = !!G.pre && G.pre.wish === wish, b = el('button', on ? 'on' : '', labels[wish]);
    b.type = 'button'; b.dataset.wish = wish; b.setAttribute('role', 'checkbox'); b.setAttribute('aria-checked', on);
    // Le même une seconde fois : je change d'avis.
    b.onclick = () => { G.pre = on ? null : makePre(wish, v, me); renderPoker(); const again = document.querySelector(`.pk-pre [data-wish="${wish}"]`); if (again) again.focus(); };
    row.append(b);
  }
  box.append(row);
}
// Le plus gros nombre rond (1, 2, 5, 10, 20…) qui ne dépasse pas ce que vaut un pixel du curseur.
function roundStake(range, width) {
  const pixel = range / Math.max(1, width);
  let step = 1;
  for (let ten = 1; ten <= pixel; ten *= 10) for (const k of [1, 2, 5]) if (k * ten <= pixel) step = k * ten;
  return step;
}
// Un bouton qui recommence tant qu'on reste appuyé.
function holdButton(label, tip, act) {
  const b = el('button', 'pk-one', label);
  let timer = 0;
  const stop = () => { clearTimeout(timer); timer = 0; };
  const again = () => { if (!b.isConnected) return stop(); act(); timer = setTimeout(again, 45); };
  b.type = 'button'; b.title = tip; b.setAttribute('aria-label', tip);
  b.onpointerdown = (e) => { if (e.button) return; stop(); act(); timer = setTimeout(again, 400); };
  b.onpointerup = b.onpointerleave = b.onpointercancel = stop;
  b.oncontextmenu = (e) => e.preventDefault();
  // Au clavier, le clic vient sans pointeur.
  b.onclick = (e) => { if (!e.detail) act(); };
  return b;
}
function renderMoves(v, me, narrow) {
  const box = G.nodes.body.querySelector('.pk-moves'), h = me === null ? null : v.hands[me], mine = me !== null && v.turn === me;
  const enters = me === null && !G.far && !!G.felt && G.felt.rebuy === 'Open';
  const [min, max] = v.raise, offers = me === null || (G.felt && G.felt.leaving) ? [] : preOffers(v, me);
  const key = mine && !h.away ? `${v.number} ${v.board.length} ${v.call} ${min} ${narrow} ${G.confirm}` : offers.length ? `avance ${v.number} ${offers} ${owedBy(v, me)} ${v.hands.some((o) => o.bet)} ${G.pre && G.pre.wish} ${narrow}` : '';
  if (key && G.raise.key === key && box.childElementCount) return;
  if (!key || G.raise.key !== key) G.raise = { key, to: min };
  box.textContent = ''; box.className = 'pk-moves' + (narrow ? ' narrow' : ''); box.hidden = me === null && !enters;
  if (me === null) {
    // Un tournoi se rejoint en cours de route tant qu'on peut s'y recaver.
    if (!enters) return;
    if (stakeOf(G.table)) box.append(el('p', '', tr("Tu peux rejoindre la partie depuis l'application.")));
    else { const b = el('button', 'primary', tr('Rejoindre la partie')); b.type = 'button'; b.onclick = () => act('Join'); box.append(b); }
    return;
  }
  const note = (text) => box.append(el('p', '', text));
  const button = (row, label, cls, what) => { const b = el('button', cls, label); b.type = 'button'; if (what) b.onclick = () => { if (tableAge() >= EARLY) act({ Play: typeof what === 'function' ? what() : what }); }; row.append(b); return b; };
  const felt = G.felt || {};
  if (felt.may_show) return void button(box, tr('Montrer ma main'), 'primary').addEventListener('click', () => act('Show'));
  if (felt.leaving) return note(tr('Tu quittes la table à la fin du coup.'));
  if (h.status === 'Out') {
    if (felt.coming && felt.coming[me] > 0) return note(tr('Tu joues au prochain coup.'));
    if (inCash()) return note(tr("Les jetons se prennent depuis l'application."));
    if (felt.rebuy === 'Open' && !stakeOf(G.table)) return void button(box, tr('Se recaver'), 'primary').addEventListener('click', () => act('Rebuy'));
    if (felt.rebuy === 'Open') return note(tr("Tu peux te recaver depuis l'application."));
    return note(tr('Tu es éliminé. Tu peux regarder la suite.'));
  }
  if (felt.last_call) return note(tr('On attend une dernière recave avant de finir.'));
  if (h.away) return void button(box, tr('Je suis de retour'), 'primary', 'Check');
  if (offers.length) return renderPre(box, v, me, offers);
  if (!mine) { if (v.turn !== null) note(tr`C'est à ${seatName(v.turn)} de jouer`); else if (h.status === 'Folded') note(tr("Tu t'es couché.")); return; }
  const row = el('div', 'pk-buttons');
  if (G.confirm) {
    const ask = el('p', 'pk-ask', tr('Parole est gratuite : te coucher quand même ?')); ask.setAttribute('role', 'alert');
    button(row, tr('Me coucher'), '', 'Fold'); button(row, tr('Parole'), 'primary', 'Check');
    button(row, tr('Autre choix'), '').onclick = () => { if (tableAge() >= EARLY) { G.confirm = false; renderPoker(); } };
    if (narrow) box.append(ask, row); else { row.prepend(ask); box.append(row); }
    return;
  }
  button(row, tr('Se coucher'), '', 'Fold');
  button(row, !v.call ? tr('Parole') : v.call >= h.chips ? tr`Suivre à tapis : ${amount(v.call)}` : tr`Suivre ${amount(v.call)}`, 'primary', v.call ? 'Call' : 'Check');
  if (max > 0) {
    const more = button(row, '', '', () => ({ Raise: G.raise.to })), pick = el('div', 'pk-raise'), slider = el('input'), typed = el('input');
    slider.type = 'range'; slider.min = min; slider.max = max; slider.step = 1; slider.setAttribute('aria-label', tr('Relance'));
    // Le montant se lit et s'écrit dans un champ à part : rien d'autre ne change de largeur.
    typed.type = 'text'; typed.inputMode = 'numeric'; typed.className = 'pk-sum'; typed.maxLength = 12; typed.autocomplete = 'off'; typed.setAttribute('aria-label', tr('Montant de la relance'));
    // Les trois noms sont posés l'un sur l'autre : le bouton garde la largeur du plus long.
    const names = [tr('Tapis'), tr('Miser'), tr('Relancer')].map((name) => el('span', '', name)); more.classList.add('pk-more'); more.append(...names);
    const quick = [[tr('Pot'), v.pot + v.call * 2 + h.bet], [tr('Tapis'), max]].map(([label, to]) => { const b = el('button', '', label), at = Math.max(min, Math.min(max, to)); b.type = 'button'; b.onclick = () => set(at); return [b, at]; });
    const set = (to) => {
      G.raise.to = to; slider.value = to;
      if (document.activeElement !== typed) typed.value = amount(to);
      const at = to === max ? 0 : v.call === 0 && h.bet === 0 ? 1 : 2;
      names.forEach((n, i) => { n.classList.toggle('on', i === at); n.setAttribute('aria-hidden', i !== at); });
      for (const [b, at] of quick) b.classList.toggle('on', at === to);
    };
    const add = (n) => set(Math.max(min, Math.min(max, G.raise.to + n)));
    // Tiré, le curseur donne des nombres ronds, jamais plus gros que ce que vaut un pixel : la poignée
    // reste sous le doigt. La molette, les flèches, « − » et « + » vont de 1 en 1.
    slider.oninput = () => { const to = +slider.value, step = roundStake(max - min, slider.clientWidth); set(to >= max ? max : to <= min ? min : Math.max(min, Math.min(max, Math.round(to / step) * step))); };
    slider.onkeydown = (e) => { const way = { ArrowLeft: -1, ArrowDown: -1, ArrowRight: 1, ArrowUp: 1 }[e.key]; if (way) { e.preventDefault(); add(way); } };
    wheelSteps(slider, add);
    const less = holdButton('−', tr('Un de moins (reste appuyé pour continuer)'), () => add(-1)), plus = holdButton('+', tr('Un de plus (reste appuyé pour continuer)'), () => add(1));
    // Pendant l'écriture, le montant est gardé dans les bornes sans toucher au texte.
    typed.oninput = () => { const to = parseInt(typed.value.replace(/\D/g, ''), 10); if (to) set(Math.max(min, Math.min(max, to))); };
    typed.onfocus = () => typed.select();
    typed.onblur = () => { typed.value = amount(G.raise.to); };
    typed.onkeydown = (e) => { if (e.key === 'Enter') { e.preventDefault(); typed.blur(); more.focus(); } };
    pick.append(slider, less, typed, plus, ...quick.map(([b]) => b)); set(min);
    if (narrow) box.append(pick, row); else { row.append(pick); box.append(row); }
  } else box.append(row);
}

// --- L'historique des mains ------------------------------------------------------------------------
// Ce qui a changé entre deux vues de la table. Mêmes règles que `hands.rs`.
function noteHand(before, now) {
  const me = G.table.me, last = G.hands[G.hands.length - 1], seen = (h) => h.cards.length > 0 && h.cards[0] !== HIDDEN_CARD;
  if (before && before.number !== now.number) before = null;
  if (!last || last.number !== now.number || !now.over && last.shown.some((s) => s.won)) {
    G.hands.push({ number: now.number, blinds: now.blinds, at: new Date().toLocaleTimeString(LOCALE, { hour: '2-digit', minute: '2-digit' }), mine: [], rank: null, lines: [] });
    if (G.hands.length > 100) G.hands.shift();
  }
  const hand = G.hands[G.hands.length - 1], { lines } = hand, own = me === null ? null : now.hands[me];
  Object.assign(hand, { board: now.board, best: now.best }, own && { mine: own.cards, rank: own.rank });
  // Les gagnants, et ceux qui ont montré leurs cartes.
  hand.shown = now.hands.map((h, i) => ({ name: seatName(i), mine: i === me, cards: h.cards, open: seen(h), rank: h.rank, won: h.won })).filter((s) => s.won > 0 || !s.mine && s.open);
  if (!before) return;
  now.hands.forEach((is, i) => {
    const was = before.hands[i], who = seatName(i); if (!was) return;
    if (is.status === 'AllIn' && was.status === 'Playing') lines.push({ who, text: tr`Tapis : ${amount(was.bet + was.chips)}`, cls: 'hot' });
    else if (is.status === 'Folded' && was.status !== 'Folded') lines.push({ who, text: tr('Se couche'), cls: 'muted' });
    else if (is.last && before.turn === i && now.turn !== i) lines.push(is.last.Raise !== undefined ? { who, text: tr`Relance à ${amount(is.last.Raise)}`, cls: 'hot' } : { who, text: is.last === 'Call' ? tr('Suit') : tr('Parole') });
  });
  if (now.board.length > before.board.length) lines.push({ street: { 3: 'Flop', 4: 'Turn' }[now.board.length] || 'River', cards: now.board.slice(before.board.length) });
}
// Une carte écrite ; `best` : les cinq gagnantes, entourées.
const writtenCard = (c, best = []) => el('i', (c === HIDDEN_CARD ? 'back' : c % 4 === 1 || c % 4 === 2 ? 'red' : '') + (best.includes(c) ? ' lit' : ''), c === HIDDEN_CARD ? '' : cardName(c));
// Des cartes, ce qu'elles sont au-dessus, et ce qu'elles valent dessous.
function handGroup(name, won, cards, room, best, under) {
  const box = el('div'), head = el('span'), row = el('div');
  head.append(el('b', won ? '' : 'muted', name)); if (won) head.append(' ', el('b', 'green', tr`gagne ${amount(won)}`));
  for (let n = 0; n < room; n++) row.append(n < cards.length ? writtenCard(cards[n], best) : el('i', 'free'));
  box.append(head, row); if (under) box.append(el('small', '', under));
  return box;
}
function handCard(h) {
  const card = el('article'), head = el('h4'), top = el('div', 'top'), rank = (r) => (r === null ? '' : HANDS[r]);
  head.append(el('b', '', h.at), ' ', tr`Main ${h.number}, blindes ${h.blinds[0]} / ${h.blinds[1]}`);
  top.append(handGroup(tr('Table'), 0, h.board, 5, h.best, ''));
  const won = h.shown.filter((s) => s.won > 0), lost = h.shown.filter((s) => !s.won);
  for (const s of won) top.append(handGroup(s.mine ? tr('Toi') : s.name, s.won, s.cards, 2, h.best, s.open ? rank(s.rank) : tr('Sans montrer')));
  if (h.mine.length && !won.some((s) => s.mine)) top.append(handGroup(tr('Tes cartes'), 0, h.mine, 2, [], rank(h.rank)));
  card.append(head, top);
  // Une ligne par tour : son nom, ses cartes, puis les gestes de chacun.
  let line = null;
  const street = (name, cards = []) => { line = el('p'); line.append(el('b', 'muted', name), ...cards.flatMap((c) => [' ', writtenCard(c)])); card.append(line); };
  const said = (who, text, cls) => { const one = el('span', cls || ''); one.append(el('b', '', who), ' ', text); line.append(' ', one); };
  for (const l of h.lines) {
    if (l.street) { street(l.street, l.cards); continue; }
    if (!line) street(tr('Préflop'));
    said(l.who, l.text, l.cls);
  }
  if (lost.length) street(tr('Abattage'));
  for (const s of lost) { said(s.name, rank(s.rank)); line.append(...s.cards.flatMap((c) => [' ', writtenCard(c)])); }
  return card;
}
function renderHands() {
  const n = G.nodes; if (!n) return;
  let box = n.body.querySelector('.pk-hands');
  if (!G.history || n.stage !== 'Poker') { if (box) box.remove(); return; }
  if (!box) {
    box = el('section', 'pk-hands'); box.setAttribute('aria-label', tr('Historique des mains'));
    const head = el('header'), close = el('button', 'ghost sq'), list = el('div'); close.type = 'button'; close.title = tr('Fermer'); close.setAttribute('aria-label', close.title);
    setIcon(close, 'close', 16); close.onclick = () => { G.history = false; renderHands(); };
    head.append(el('b', 'grow', tr('Historique des mains')), close); list.setAttribute('role', 'log'); box.append(head, list); n.body.append(box);
  }
  const list = box.lastChild, key = JSON.stringify(G.hands);
  if (list.dataset.key === key) return;
  // À l'ouverture et à chaque nouveau coup, on repart tout en bas.
  const last = String((G.hands[G.hands.length - 1] || {}).number), low = list.dataset.last !== last || list.scrollHeight - list.scrollTop - list.clientHeight < 60, top = list.scrollTop;
  list.dataset.key = key; list.dataset.last = last; list.textContent = '';
  if (!G.hands.length) list.append(el('p', 'muted', tr("Les coups joués s'affichent ici.")));
  for (const h of G.hands) list.append(handCard(h));
  list.scrollTop = low ? list.scrollHeight : top;
}

// --- Les règles de la partie -------------------------------------------------------------------------
const BLINDS = [[10, 20], [15, 30], [25, 50], [50, 100], [75, 150], [100, 200], [150, 300], [200, 400], [300, 600], [500, 1000], [750, 1500], [1000, 2000], [2000, 4000], [4000, 8000]];
function pokerRules() {
  const t = G.table, s = setupOf(t), felt = G.felt || { house: { rebuy: 0, cash: 0 }, level: 0, nets: [] }, { cash, rebuy } = felt.house;
  modal((card, close) => {
    card.classList.add('pk-rules'); card.dataset.game = 'Poker';
    const facts = (title, rows) => { const box = el('dl'); for (const [k, v, on] of rows) { const row = el('div', on ? 'on' : ''); row.append(el('dt', '', k), el('dd', '', v)); box.append(row); } card.append(el('h3', '', title), box); };
    card.append(el('h2', '', tr('Règles de la partie')));
    if (cash) {
      facts(tr('Cashgame'), [[tr('Blindes, fixes'), `${cash} / ${cash * 2}`], [tr("Pour s'asseoir"), tr`${amount(cash * 40)} à ${amount(cash * 400)} Sparks`], [tr("Valeur d'un jeton"), tr('1 Spark')], [tr('Temps pour jouer'), `${s.seconds} s`]]);
      card.append(el('p', 'muted', tr('Chacun arrive, se recave et repart quand il veut, avec ses jetons. Arriver en cours de partie coûte une grosse blinde.')));
      const nets = felt.nets.map(([id, n]) => [t.seats.find((x) => x.identity === id), n]).filter(([seat]) => seat).sort((a, b) => b[1] - a[1]);
      if (nets.length) facts(tr('Depuis son arrivée'), nets.map(([seat, n]) => [seat.name, (n > 0 ? '+' : '−') + amount(Math.abs(n))]));
    } else {
      const won = s.stake ? [...prizesOf(t).map((n, i) => [i ? tr`Pour la place ${i + 1}` : tr('Pour le vainqueur'), tr`${amount(n)} Sparks`]), [tr('Mise de chacun'), tr`${amount(s.stake)} Sparks`]] : [[tr('Mise'), tr('Gratuit')]];
      facts(tr("Ce qu'on gagne"), [...won, [tr('Jetons de départ'), amount(1500)], [tr('Recave'), rebuy ? tr`Jusqu'au niveau ${rebuy}` : tr('Non')], [tr('Temps pour jouer'), `${s.seconds} s`]]);
      card.append(el('p', 'muted', s.stake && G.winners > 1 ? tr`Les derniers en jeu se partagent le pot : ${splitText(G.winners)}. Il y a toujours moins de gagnants que de joueurs.` : tr('Le dernier en jeu emporte tout.')));
      const level = stageOf(t) === 'Poker' ? Math.min(felt.level, BLINDS.length - 1) : -1;
      facts(tr('Blindes'), [[tr('Elles montent toutes les'), tr`${s.level} min`], ...BLINDS.map(([a, b], i) => [tr`Niveau ${i + 1}`, `${amount(a)} / ${amount(b)}`, i === level])]);
    }
    const end = el('div', 'row ending'), ok = el('button', 'primary', tr('Fermer')); ok.type = 'button'; ok.onclick = close; end.append(ok); card.append(end);
  });
}

// Sur la carte du jeu : le roi de cœur, la dame de trèfle, l'as de pique et des jetons.
function pokerArt(canvas) {
  if (!parlorImage('cartes', () => pokerArt(canvas)) || !parlorImage('jetons', () => pokerArt(canvas))) return;
  const g = canvas.getContext('2d');
  g.setTransform(3, 0, 0, 3, 450, 267); g.clearRect(-150, -89, 300, 150); g.imageSmoothingQuality = 'high';
  for (const [x, y, angle, c] of [[-50, 8, -0.22, 45], [50, 8, 0.22, 43], [0, -4, 0, 48]]) heldCard(g, [x, y], 68, angle, c, false);
  for (const [x, n] of [[-122, 1660], [122, 780]]) paintStacks(g, [x, 34], 13, n);
}

// --- Quand mon temps s'achève ------------------------------------------------------------------------
// Comme dans l'application (`gui/nudge.rs`), sauf qu'une page ne peut pas passer devant les autres
// fenêtres : son onglet affiche le décompte.
const nudge = { rung: false, title: null };
const nudgeOptions = () => ({ seconds: 10, front: true, count: true, shake: true, sound: true, ...S.settings.pokerNudge });
// Millisecondes avant la fin où l'on prévient. Sur un tour court, pas avant d'en avoir laissé passer le tiers.
const nudgeFrom = (total) => Math.min(nudgeOptions().seconds * 1000, Math.floor(total / 3) * 2);
function myPokerTurn() {
  const t = G.table; if (!t || paused() || t.me === null || stageOf(t) !== 'Poker') return false;
  const v = t.stage.Poker, hand = v.hands[t.me];
  return v.turn === t.me && !!hand && !hand.away;
}
const nudgeLeft = () => { const left = myPokerTurn() ? timeLeft() : 0; return left <= nudgeFrom(G.table ? G.table.total : 0) ? left : 0; };
function nudgeTick() {
  const mine = myPokerTurn(), left = nudgeLeft(), o = nudgeOptions();
  if (!mine || timeLeft() > nudgeFrom(G.table.total) + 1000) nudge.rung = false;
  if (left && !nudge.rung) {
    nudge.rung = true;
    if (o.sound) beep('gameturn');
    if (o.front) { window.focus(); if (!G.shown) showGame(); }
    if (o.shake) {
      const push = Array.from({ length: 15 }, (_, i) => { const t = i / 20, k = 12 * (1 - t / 0.7); return { translate: `${Math.sin(t * 95) * k}px ${Math.cos(t * 71) * k * 0.6}px` }; });
      move($('app'), [{ translate: '0 0' }, ...push, { translate: '0 0' }], 700, 'linear');
      if (navigator.vibrate) navigator.vibrate([120, 60, 120]);
    }
  }
  // L'onglet reprend son titre, sauf si un autre l'a remplacé entre-temps.
  const title = left && o.front && document.hidden ? tr`${Math.ceil(left / 1000)} s pour jouer` : null;
  if (nudge.title && document.title === nudge.title[1] && title !== nudge.title[1]) { document.title = nudge.title[0]; nudge.title = null; }
  if (title && document.title !== title) { nudge.title = [document.title, title]; document.title = title; }
}
// --- La mèche : elle brûle autour de la table pendant tout mon tour, et arrive devant moi quand mon temps est fini. Même dessin
// que `fuse.rs`.
// Le bord de la table, en partant de devant moi : des points à l'écran, et la distance parcourue.
function railPath(view) {
  const [a, b, z] = view.room.table, d = 0.36, r = Math.min(a, b) - d, long = Math.abs(a - b), pts = [];
  for (let n = 0; n <= 240; n++) {
    const t = -Math.PI / 2 + n / 240 * Math.PI * 2, cos = Math.cos(t), sin = Math.sin(t), end = n === 0 || n === 240;
    pts.push([r * cos + (a > b && !end ? long * Math.sign(cos) : 0), r * sin + (a > b ? 0 : long * (Math.sign(sin) || 1)), z + 0.06]);
  }
  const at = [0]; for (let n = 1; n < pts.length; n++) at.push(at[n - 1] + Math.hypot(pts[n][0] - pts[n - 1][0], pts[n][1] - pts[n - 1][1]));
  const all = at.at(-1);
  return (k) => { const to = clamp(k) * all; let n = 1; while (n < at.length - 1 && at[n] < to) n++; const f = (to - at[n - 1]) / (at[n] - at[n - 1] || 1); return view.at(pts[n].map((v, j) => mixed(pts[n - 1][j], v, f))); };
}
// Une langue de feu : elle suit une colonne qui penche et ondule, la pointe en retard sur le pied.
function fuseTongue(g, x, y, tall, wide, lean, t, color) {
  const left = [], right = [];
  for (let n = 0; n <= 16; n++) {
    const s = n / 16, sway = (Math.sin(t * 10 - s * 5) * 0.15 + Math.sin(t * 16.7 - s * 8 + 1) * 0.07) * s;
    const cx = x + tall * (lean * s ** 1.5 + sway), cy = y - tall * s * (1 - 0.22 * Math.abs(lean) * s);
    const w = wide * Math.sqrt(Math.min(1, s / 0.2 + 0.03)) * (1 - s) ** 0.8 * (1 + 0.12 * Math.sin(t * 13 - s * 9));
    left.push([cx - w, cy]); right.unshift([cx + w, cy + w * lean * 0.5]);
  }
  g.beginPath(); for (const at of [...left, ...right]) g.lineTo(...at); g.closePath(); g.fillStyle = color; g.fill();
}
function paintFuse(g, view, time) {
  const total = G.table.total, burning = myPokerTurn() ? Math.min(timeLeft(), total) : 0; if (!burning || !nudgeOptions().count) return;
  const left = burning / total, secs = Math.ceil(burning / 1000), hot = secs <= 3, ink = hot ? '#ff502b' : GOLD;
  if (still()) time = 0.6;
  const path = railPath(view), unit = view.unit([0, -3, FELT]), [a, b] = view.room.table, gap = a > b ? 0.14 : 0.13, COUNT = a > b ? 0.105 : 0.088;
  const tip = gap + (1 - 2 * gap) * left, end = 1 - gap, [x, y] = path(tip);
  const line = (from, to, wide, color, alpha) => {
    if (to <= from) return;
    g.beginPath(); const steps = Math.max(2, Math.ceil((to - from) * 160)); for (let n = 0; n <= steps; n++) g.lineTo(...path(from + (to - from) * n / steps));
    g.strokeStyle = color; g.globalAlpha = alpha; g.lineWidth = wide * unit; g.stroke(); g.globalAlpha = 1;
  };
  g.save(); g.lineCap = g.lineJoin = 'round';
  // Un mince cordon doré, et sa cendre derrière.
  line(tip, end, 0.05, '#170c0c', 0.45); line(gap, tip, 0.05, ink, 1); line(gap, tip, 0.016, '#fff0d0', 0.7);
  // Ce qui vient de brûler refroidit.
  for (let n = 0; n < 9; n++) {
    const at = tip + (n + 0.5) * 0.003; if (at > end) break;
    glow(g, ...path(at), unit * 0.07, unit * 0.05, '#ff502b', (1 - n / 9) * (0.6 + 0.3 * Math.sin(time * 7 + n * 2.3)));
  }
  // Une flammèche, couchée à l'opposé de sa course.
  const slope = (k) => { const [a, b] = path(k - 0.012), [c, d] = path(k + 0.012), run = Math.hypot(c - a, d - b) || 1; return [(c - a) / run, (d - b) / run]; };
  const back = slope(tip)[0], lean = back * 0.8 + 0.2 * Math.sin(time * 3.1), tall = unit * 0.27 * (1 + 0.16 * Math.sin(time * 8.3) + 0.1 * Math.sin(time * 13.1)), wide = unit * 0.055;
  glow(g, x, y, unit * 0.42, unit * 0.32, '#ff8f3f', 0.34);
  fuseTongue(g, x, y + unit * 0.02, tall, wide, lean, time, '#ff8f3f');
  fuseTongue(g, x, y + unit * 0.02, tall * 0.6, wide * 0.55, lean, time, '#ffe09a');
  // Quelques étincelles giclent du point qui brûle.
  for (let n = 0; n < (still() ? 0 : 7); n++) {
    const go = time * (1.3 + n % 3 * 0.35) + n / 7, turn = Math.floor(go), life = go - turn, odd = Math.sin(turn * 78.2 + n * 37.7), up = Math.abs(Math.cos(turn * 41.3 + n * 11.1)), r = unit * 0.04 * (1.2 - life);
    glow(g, x + unit * life * (back * 0.35 + odd * 0.4), y + unit * (0.45 * life * life - (up * 0.55 + 0.15) * life), r, r, '#ffe09a', 1 - life);
  }
  glow(g, x, y, unit * 0.11, unit * 0.09, '#fff0d0', 0.95);
  // Dans la salle en hauteur, le bord tourne trop vite pour que les secondes le suivent : elles restent droites.
  paintBlazing(g, path(COUNT), a > b ? slope(COUNT) : [1, 0], unit, burning, total, time);
  g.restore();
}

// --- Les chiffres de feu ---
// Le trait de chaque chiffre, haut de 1 et centré : des points, ou des arcs [x, y, rayons, d'un angle à l'autre].
const EMBER = 0.1, FIRE_W = 78, FIRE_H = 84, FIRE_CELL = 0.021, FIRE_TOP = -0.62;
const TRAITS = [
  [[['arc', 0, 0.5, 0.2, 0.4, 0, 360]]],
  [[[-0.17, 0.25], [0.04, 0.1], [0.04, 0.9]]],
  [[['arc', 0, 0.31, 0.2, 0.21, -170, 35], [-0.2, 0.9], [0.22, 0.9]]],
  [[['arc', -0.02, 0.29, 0.19, 0.19, -150, 90]], [['arc', -0.02, 0.69, 0.22, 0.21, -90, 150]]],
  [[[0.1, 0.9], [0.1, 0.1], [-0.23, 0.66], [0.24, 0.66]]],
  [[[0.18, 0.1], [-0.15, 0.1], [-0.17, 0.46], ['arc', 0, 0.65, 0.21, 0.25, -115, 145]]],
  [[['arc', 0, 0.67, 0.2, 0.23, 0, 360]], [[0.12, 0.1], [-0.1, 0.34], [-0.2, 0.66]]],
  [[[-0.2, 0.1], [0.21, 0.1], [-0.06, 0.9]]],
  [[['arc', 0, 0.29, 0.17, 0.19, 0, 360]], [['arc', 0, 0.69, 0.21, 0.21, 0, 360]]],
  [[['arc', 0, 0.33, 0.2, 0.23, 0, 360]], [[-0.12, 0.9], [0.1, 0.66], [0.2, 0.34]]],
];
const fireShapes = new Map();
// À quelle distance du trait de ce nombre se trouve chaque case.
function fireShape(n) {
  if (fireShapes.has(n)) return fireShapes.get(n);
  const digits = [...String(n)], lines = [];
  digits.forEach((d, i) => { for (const trait of TRAITS[d]) {
    const at = []; for (const p of trait) {
      if (p[0] !== 'arc') { at.push(p); continue; }
      for (let k = 0; k <= 18; k++) { const a = (p[5] + (p[6] - p[5]) * k / 18) * Math.PI / 180; at.push([p[1] + p[3] * Math.cos(a), p[2] + p[4] * Math.sin(a)]); }
    }
    lines.push(at.map(([x, y]) => [x + (i - (digits.length - 1) / 2) * 0.56, y]));
  } });
  const far = new Float32Array(FIRE_W * FIRE_H);
  for (let k = 0; k < far.length; k++) {
    const x = (k % FIRE_W - (FIRE_W - 1) / 2) * FIRE_CELL, y = FIRE_TOP + Math.floor(k / FIRE_W) * FIRE_CELL; let best = 9;
    for (const at of lines) for (let m = 1; m < at.length; m++) {
      const [ax, ay] = at[m - 1], dx = at[m][0] - ax, dy = at[m][1] - ay, u = clamp(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1));
      best = Math.min(best, Math.hypot(x - ax - dx * u, y - ay - dy * u));
    }
    far[k] = best;
  }
  fireShapes.set(n, far); return far;
}
const fireHash = (i, j) => { const v = Math.sin(i * 127.1 + j * 311.7) * 43758.5453; return v - Math.floor(v); };
function fireNoise(x, y) {
  const i = Math.floor(x), j = Math.floor(y), a = x - i, b = y - j, u = a * a * (3 - 2 * a), v = b * b * (3 - 2 * b);
  return mixed(mixed(fireHash(i, j), fireHash(i + 1, j), u), mixed(fireHash(i, j + 1), fireHash(i + 1, j + 1), u), v);
}
// Le nombre est une flamme : à chaque seconde, elle enfle et prend la forme du suivant. Elle grandit vers la fin.
function paintBlazing(g, [x, y], [ax, ay], unit, burning, from, time) {
  const secs = Math.ceil(burning / 1000), into = secs * 1000 - burning, first = secs * 1000 >= from, turn = still() || first ? 1 : clamp(into / 480), k = turn * turn * (3 - 2 * turn);
  const now = fireShape(secs), old = fireShape(first ? secs : secs + 1), swell = Math.sin(Math.PI * k), heat = 1 - burning / from, birth = still() ? 1 : clamp((from - burning) / 400);
  const thick = EMBER * (0.25 + 0.75 * birth) + 0.022 * swell, wild = 0.024 + 0.012 * heat + 0.03 * swell, reach = 0.042 + 0.02 * heat + 0.012 * swell;
  const far = (col, row) => { const c = Math.max(0, Math.min(FIRE_W - 1.001, col)), r = Math.max(0, Math.min(FIRE_H - 1.001, row)), i = c | 0, j = r | 0, a = c - i, b = r - j, m = j * FIRE_W + i;
    const read = (s) => (s[m] * (1 - a) + s[m + 1] * a) * (1 - b) + (s[m + FIRE_W] * (1 - a) + s[m + FIRE_W + 1] * a) * b; return k >= 1 ? read(now) : read(old) * (1 - k) + read(now) * k; };
  const pic = paintBlazing.pic ||= Object.assign(document.createElement('canvas'), { width: FIRE_W, height: FIRE_H }), c = pic.getContext('2d'), out = c.createImageData(FIRE_W, FIRE_H), px = out.data;
  for (let row = 0; row < FIRE_H; row++) for (let col = 0; col < FIRE_W; col++) {
    const u = (col - (FIRE_W - 1) / 2) * FIRE_CELL, v = FIRE_TOP + row * FIRE_CELL;
    const sway = (Math.sin(v * 7 + time * 8 + u * 3) * 0.6 + Math.sin(v * 15 + time * 13 - u * 6) * 0.4) * wild, lick = fireNoise(u * 11 + 40, v * 4 + time * 4.2), body = thick - far(col + sway / FIRE_CELL, row);
    let hot = body;
    // Ce qui brûle plus bas monte jusqu'ici, en s'amincissant ; moins dans le chiffre, qui reste lisible.
    const cost = (0.004 + 0.022 * lick) * (1 + 1.6 * clamp(v * 4));
    for (let n = 1; n <= 10; n++) hot = Math.max(hot, thick - n * cost - far(col + sway * (1 + n * 0.4) / FIRE_CELL, row + n * reach / FIRE_CELL));
    if (hot <= 0) continue;
    const red = clamp(hot / 0.018), amber = clamp((Math.max(body, hot - 0.03) - 0.012) / 0.035), core = clamp((body - 0.02 - 0.045 * lick - 0.022 * clamp(1 - v)) / 0.04), at = (row * FIRE_W + col) * 4;
    for (let n = 0; n < 3; n++) px[at + n] = mixed(mixed([240, 62, 28][n], [255, 143, 48][n], amber), [255, 236, 170][n], core);
    px[at + 3] = 255 * red;
  }
  c.putImageData(out, 0, 0);
  const high = clamp(unit * 0.74, 24, 72), cell = FIRE_CELL * high;
  glow(g, x, y - high * 0.1, high * 1.3, high * 1.05, '#ff7a34', (0.26 + 0.16 * heat + 0.12 * swell + 0.04 * Math.sin(time * 9)) * birth);
  g.save(); g.translate(x, y); g.transform(ax, ay, 0, 1, 0, 0);
  g.drawImage(pic, -FIRE_W / 2 * cell, (FIRE_TOP - 0.62) * high, FIRE_W * cell, FIRE_H * cell);
  g.restore();
}
function nudgeMenu() {
  const box = el('div', 'nudge-menu'), set = (change) => { S.settings.pokerNudge = { ...nudgeOptions(), ...change }; store.set('settings', S.settings); };
  const pills = el('div', 'pills'); pills.setAttribute('role', 'group'); pills.setAttribute('aria-label', tr('Me prévenir à'));
  for (const n of [5, 10, 15]) {
    const b = el('button', '', n + ' s'), on = n === nudgeOptions().seconds; b.type = 'button'; b.classList.toggle('on', on); b.setAttribute('aria-pressed', on);
    b.onclick = (e) => { e.stopPropagation(); set({ seconds: n }); for (const other of pills.children) { other.classList.toggle('on', other === b); other.setAttribute('aria-pressed', other === b); } };
    pills.append(b);
  }
  const ask = el('div', 'desk-row'); ask.append(el('span', 'grow', tr('Me prévenir à')), pills);
  const choice = (key, label, hint) => {
    const row = el('label', 'desk-row'), text = el('span', 'grow'), input = el('input', 'switch');
    input.type = 'checkbox'; input.checked = nudgeOptions()[key]; input.setAttribute('role', 'switch'); input.onchange = () => set({ [key]: input.checked });
    text.append(el('div', '', label), el('div', 'muted small', hint));
    row.append(text, input); return row;
  };
  box.append(
    el('div', 'menu-head', tr('Pendant mon tour')), choice('count', tr('Allumer une mèche autour de la table'), tr('Avec les secondes qui restent')),
    el('div', 'menu-head', tr("Quand mon temps s'achève")), ask,
    choice('front', tr('Revenir à la table'), tr("Dans un autre onglet, son titre affiche les secondes : un navigateur ne laisse pas une page passer devant.")),
    choice('sound', tr('Jouer un son'), tr('Celui de « À moi de jouer »')),
    choice('shake', tr('Faire trembler la fenêtre'), tr('Comme pour un poke')),
  );
  return box;
}

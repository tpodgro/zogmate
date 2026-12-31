// Lancer un objet sur un joueur : il vole d'une flamme à l'autre, puis s'écrase, rebondit ou se
// renverse. Comme dans l'application (`gui/tosses.rs`), avec la même liste que `games.rs`.
'use strict';

// Ce qui arrive quand l'objet touche ; `Splat` : sa couleur, et celle de son cœur ; `Gift` : ce qui s'en échappe.
const THROWS = {
  '🍌': ['Slip'], '🍅': ['Splat', '#e23b2e', '#b3211c'], '🥚': ['Splat', '#fff6e0', '#ffc233'], '🥧': ['Splat', '#ffeccb', '#d99a55'],
  '💩': ['Splat', '#7a4a2b', '#5a3420'], '🐟': ['Bounce'], '🧦': ['Bounce'], '🪣': ['Pour'], '💣': ['Boom'],
  '🌹': ['Gift', '🌸'], '💋': ['Gift', '💖'], '🍺': ['Gift', '✨'],
};
const TOSS_SOUNDS = { Splat: 'splash', Slip: 'choc', Bounce: 'choc', Pour: 'eau', Boom: 'boum', Gift: 'tendre' };
// Où il touche, en rayons depuis le milieu de la flamme.
const TOSS_HITS = { Slip: -0.85, Pour: -1.3 };
const THROW_EVERY = 15000, TOSS_FLIGHT = 0.7, TOSS_AFTER = 1.9, TOSS_MOST = 16;
const tosses = { live: [], sent: -THROW_EVERY, canvas: null, running: false };

// --- Choisir l'objet et le joueur -------------------------------------------------------------------
const mayThrow = (t) => !!t && S.protocol >= 45 && t.me !== null && mayHere(R.REACT) && mayCheer(t) && !pokerLost(t, t.me) && tossTargets(t).length > 0;
// Cette place a perdu au poker : comme `Table::lost`, dans `games.rs`.
function pokerLost(t, seat) {
  if (t.stage.Over) return 'Poker' in t.setup && t.stage.Over[0] !== seat;
  const hand = t.stage.Poker && t.stage.Poker.hands[seat], f = G.felt;
  if (!hand || hand.status !== 'Out') return false;
  return !(f && (f.coming[seat] > 0 || (!inCash() && f.entries[seat] === 0)));
}

function tossTargets(t) {
  const v = t.stage.Refuge || t.stage.Wolves, gone = v && v.phase !== 'Over' ? v.gone || v.dead : [];
  return t.seats.map((s, i) => i).filter((i) => i !== t.me && t.seats[i].here && !gone.includes(i) && !pokerLost(t, i));
}
function throwAt(seat, item) {
  if (performance.now() - tosses.sent < THROW_EVERY) return;
  tosses.sent = performance.now();
  send({ Throw: { seat, item } });
}
function tossGrid(pick) {
  const box = el('div'), grid = el('div', 'cheer-grid'), wait = el('div', 'toss-title'), left = () => THROW_EVERY - (performance.now() - tosses.sent);
  for (const e of Object.keys(THROWS)) { const one = el('button', '', e); one.type = 'button'; one.disabled = left() > 0; one.onclick = () => pick(e); grid.append(one); }
  box.append(wait, grid);
  const tick = () => {
    const ms = left();
    wait.hidden = ms <= 0;
    if (ms <= 0) { for (const b of grid.children) b.disabled = false; return; }
    wait.textContent = tr`Prochain objet dans ${Math.ceil(ms / 1000)} s`;
    setTimeout(() => { if (box.isConnected) tick(); }, ms % 1000 + 5);
  };
  tick();
  return box;
}
// Sous les réactions : un objet, puis sur qui. À deux, la cible est toute trouvée.
function tossMenu(menu) {
  const who = el('div', 'toss-who');
  menu.append(el('div', 'toss-title', tr('Lancer un objet')), tossGrid((item) => {
    const all = G.table ? tossTargets(G.table) : [];
    if (all.length < 2) { closeMenu(); if (all.length) throwAt(all[0], item); return; }
    who.textContent = '';
    who.append(el('div', 'toss-title', `${item} ${tr('Sur qui ?')}`));
    for (const i of all) { const b = el('button', 'clip', seatName(i)); b.type = 'button'; b.onclick = () => { closeMenu(); throwAt(i, item); }; who.append(b); }
    // Le menu a grandi : il reste dans la page.
    menu.style.top = `${Math.max(8, Math.min(menu.offsetTop, innerHeight - menu.offsetHeight - 8))}px`;
  }), who);
}
// Au poker, un clic sur la flamme d'un joueur propose les objets, un clic droit d'ignorer les siens.
function aimTosses(canvas) {
  const someone = (t) => t.seats.map((s, i) => i).filter((i) => i !== t.me && !t.seats[i].identity.startsWith('robot:'));
  const under = (ev, among = mayThrow(G.table) ? tossTargets(G.table) : []) => {
    const r = canvas.getBoundingClientRect(), x = ev.clientX - r.left, y = ev.clientY - r.top;
    const seat = among.find((i) => { const s = cheers.spots.get(i); return s && Math.hypot(s.x - x, s.y - y) < s.r; });
    return seat === undefined ? null : { seat, left: r.left, top: r.top };
  };
  canvas.addEventListener('pointermove', (ev) => {
    const on = under(ev);
    canvas.style.cursor = on ? 'pointer' : ''; canvas.title = on ? tr`Lancer un objet sur ${seatName(on.seat)}` : '';
  });
  canvas.addEventListener('contextmenu', (ev) => {
    const on = G.table && under(ev, someone(G.table));
    if (!on) return;
    ev.preventDefault();
    const { identity, name } = G.table.seats[on.seat];
    openMenu(ev, (m) => { m.title(name); m.sep(); ignoreItem(m, identity, name); });
  });
  canvas.addEventListener('click', (ev) => {
    const on = under(ev);
    if (!on) return;
    const s = cheers.spots.get(on.seat), box = new DOMRect(on.left + s.x - s.r, on.top + s.y - s.r, s.r * 2, s.r * 2);
    openPicker({ stopPropagation: () => ev.stopPropagation(), currentTarget: { getBoundingClientRect: () => box } }, (menu) => {
      menu.append(el('div', 'toss-title', tr`Lancer un objet sur ${seatName(on.seat)}`), tossGrid((item) => { closeMenu(); throwAt(on.seat, item); }));
    });
  });
}

// La ligne d'un menu qui ignore les objets de quelqu'un, chez moi seulement.
function ignoreItem(m, identity, name) {
  const on = blocks({ identity }, 'tosses');
  m.item(tr('Ignorer ses objets'), () => setBlock(identity, name, { tosses: !on }), { checked: on, icon: 'block' }).title = tr("Pendant les jeux, tu ne verras ni n'entendras plus ce que cette personne lance");
}

// --- Le vol et le choc ------------------------------------------------------------------------------
function onThrown({ from, to, item }) {
  const a = G.table && G.table.seats[from], b = G.table && G.table.seats[to];
  if (!a || !b || blocks(a, 'tosses')) return;
  if (tosses.live.length >= TOSS_MOST) tosses.live.shift();
  tosses.live.push({ from: a.identity, to: b.identity, item, crash: THROWS[item] || ['Bounce'], at: performance.now(), landed: false });
  gameEffect('lance');
  if (!tosses.running) { tosses.running = true; requestAnimationFrame(drawTosses); }
}
const tossAge = (t) => (performance.now() - t.at) / 1000;
// De combien la flamme de quelqu'un recule sous le choc, en rayons.
function tossJolt(identity) {
  let x = 0, y = 0;
  if (still()) return [x, y];
  for (const t of tosses.live) {
    const age = tossAge(t) - TOSS_FLIGHT;
    if (t.to !== identity || t.crash[0] === 'Gift' || age < 0 || age > 0.8) continue;
    const k = Math.exp(-age * 6);
    x += Math.sin(age * 34) * 0.24 * k; y += 0.06 * k;
  }
  return [x, y];
}
function drawTosses() {
  tosses.live = G.table ? tosses.live.filter((t) => tossAge(t) < TOSS_FLIGHT + TOSS_AFTER) : [];
  const canvas = tosses.canvas || (tosses.canvas = el('canvas', 'tosses')), box = $('game');
  tosses.running = tosses.live.length > 0;
  if (!tosses.running) { canvas.remove(); return; }
  requestAnimationFrame(drawTosses);
  if (!G.shown || !G.nodes) return;
  canvas.setAttribute('aria-hidden', 'true');
  // Le cadre se vide quand le jeu change d'étape : la toile y revient.
  if (canvas.parentNode !== box) box.append(canvas);
  const frame = box.getBoundingClientRect(), ratio = Math.min(2, devicePixelRatio || 1), w = Math.round(frame.width * ratio), h = Math.round(frame.height * ratio);
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
  const g = canvas.getContext('2d'), top = G.nodes.body.getBoundingClientRect().top - frame.top;
  g.setTransform(ratio, 0, 0, ratio, 0, 0); g.clearRect(0, 0, frame.width, frame.height);
  g.save(); g.beginPath(); g.rect(0, top, frame.width, frame.height - top); g.clip();
  let line = 0;
  for (const t of tosses.live) {
    const [from, to] = [t.from, t.to].map((who) => G.table.seats.findIndex((s) => s.identity === who));
    if (from < 0 || to < 0) continue;
    const age = tossAge(t), calm = still();
    if (!t.landed && (calm || age >= TOSS_FLIGHT)) { t.landed = true; gameEffect(TOSS_SOUNDS[t.crash[0]]); }
    const spot = cheerSpot(to, frame);
    // Sa flamme n'est pas à l'écran : on dit qui lance quoi sur qui.
    if (!spot) { paintTag(g, frame.width, frame.width / 2, top + 25 + 40 * line++, `${t.item}  ${seatName(from)} → ${seatName(to)}`, 14, 'rgb(23 16 18 / .85)', '#fff'); continue; }
    const side = clamp(spot.r * 1.35, 28, 76), hit = [spot.x, spot.y + (TOSS_HITS[t.crash[0]] ?? -0.1) * spot.r];
    if (calm) { tossEmoji(g, t.item, ...hit, side, 0); continue; }
    const start = cheerSpot(from, frame) || { x: frame.width / 2, y: top }, way = hit[0] < start.x ? -1 : 1;
    if (age >= TOSS_FLIGHT) { landToss(g, t, spot, hit, side, way, age - TOSS_FLIGHT); continue; }
    const k = age / TOSS_FLIGHT, high = clamp(Math.hypot(hit[0] - start.x, hit[1] - start.y) * 0.3, 30, 140);
    tossEmoji(g, t.item, mixed(start.x, hit[0], k), mixed(start.y, hit[1], k) - Math.sin(k * Math.PI) * high, side * (0.6 + 0.4 * k), (k - 1) * Math.PI * 2 * way);
  }
  g.restore();
}
function tossEmoji(g, e, x, y, side, turn) {
  if (side < 1) return;
  g.save(); g.translate(x, y); g.rotate(turn);
  g.font = `${side * 0.84}px "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif`;
  g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillStyle = '#fff'; g.fillText(e, 0, side * 0.05);
  g.restore();
}
// De 0 à 1 entre deux instants, en freinant, en dépassant un peu, et un hasard toujours le même pour `n`.
const tossPart = (t, from, to) => clamp((t - from) / (to - from));
const tossGlide = (k) => 1 - (1 - clamp(k)) ** 3;
const tossBounce = (k) => { const b = clamp(k) - 1; return Math.max(0, 1 + 2.4 * b ** 3 + 1.4 * b ** 2); };
const tossChance = (n) => { const v = Math.sin(n * 12.9898 + 4.1) * 43758.547; return v - Math.floor(v); };
// Ce qu'on voit `t` secondes après le choc.
function landToss(g, { item, crash: [kind, main, heart] }, { x: cx, y: cy, r }, [x, y], side, way, t) {
  const leaves = 1 - tossPart(t, TOSS_AFTER - 0.35, TOSS_AFTER) ** 2, dot = (px, py, size, ink) => { if (size < 0.3) return; g.fillStyle = ink; g.beginPath(); g.arc(px, py, size, 0, Math.PI * 2); g.fill(); };
  const knock = () => {
    const k = tossPart(t, 0, 0.3); if (k >= 1) return;
    g.strokeStyle = GOLD; g.lineWidth = r * 0.1 * (1 - k);
    for (let n = 0; n < 7; n++) { const a = Math.PI * 2 * n / 7 - Math.PI / 2, from = r * (0.5 + 0.5 * k), to = from + r * 0.3; g.beginPath(); g.moveTo(x + Math.cos(a) * from, y + Math.sin(a) * from); g.lineTo(x + Math.cos(a) * to, y + Math.sin(a) * to); g.stroke(); }
  };
  if (kind === 'Splat') {
    const grown = tossBounce(t / 0.2) * leaves;
    for (let n = 0; n < 9; n++) {
      const k = tossPart(t, 0, 0.5), a = Math.PI * 2 * (n + tossChance(n)) / 9, far = r * (0.6 + 0.9 * tossChance(n + 20)) * tossGlide(k);
      dot(x + Math.cos(a) * far, y + Math.sin(a) * far + r * 0.9 * k * k, r * 0.13 * (1 - k), main);
    }
    for (let n = 0; n < 4; n++) {
      const px = x + (n - 1.5) * r * 0.27, from = y + r * 0.2, long = r * (0.35 + 0.55 * tossChance(n + 7)) * tossGlide(tossPart(t, 0.15, 1.5)), to = from + (r * 0.15 + long) * grown, wide = r * 0.13 * grown;
      g.strokeStyle = main; g.lineWidth = wide * 1.7; g.beginPath(); g.moveTo(px, from); g.lineTo(px, to); g.stroke(); dot(px, to, wide, main);
    }
    for (let n = 0; n < 8; n++) { const a = Math.PI * 2 * n / 8 + 0.3; dot(x + Math.cos(a) * r * 0.42 * grown, y + Math.sin(a) * r * 0.42 * grown, r * (0.16 + 0.13 * tossChance(n + 40)) * grown, main); }
    dot(x, y, r * 0.47 * grown, main); dot(x + r * 0.05, y + r * 0.03, r * 0.24 * grown, heart); dot(x - r * 0.2, y - r * 0.24, r * 0.07 * grown, 'rgb(255 255 255 / .55)');
  } else if (kind === 'Slip') {
    knock();
    const u = tossPart(t, 1.1, TOSS_AFTER) ** 2;
    tossEmoji(g, item, x + way * r * 1.2 * u, y + r * 1.9 * u, side * leaves, Math.sin(t * 9) * 0.3 * Math.exp(-t * 2.5) + way * u * 2.2);
  } else if (kind === 'Bounce') {
    knock();
    tossEmoji(g, item, x - way * r * 2 * t, y + r * (-3.4 * t + 5.2 * t * t), side * (1 - tossPart(t, 0.7, 1)), -way * t * 9);
  } else if (kind === 'Pour') {
    for (let n = 0; n < 22; n++) { const k = (t - 0.12 - n * 0.045) / 0.45; if (k >= 0 && k < 1) dot(x + way * r * 0.2 + (tossChance(n) - 0.5) * r * (0.5 + k), y + r * (0.25 + 2 * k * k), r * (0.09 + 0.1 * tossChance(n + 9)), '#4db4f5'); }
    // La vapeur.
    for (let n = 0; n < 7; n++) { const k = (t - 0.5 - n * 0.09) / 0.8; if (k >= 0 && k < 1) dot(cx + (tossChance(n + 60) - 0.5) * r * 1.5, cy - r * (0.2 + 1.3 * k), r * (0.14 + 0.26 * k), `rgb(255 255 255 / ${0.4 * (1 - k)})`); }
    tossEmoji(g, item, x, y, side * (1 - tossPart(t, 1.2, 1.5)), way * 2.5 * tossGlide(t / 0.3));
  } else if (kind === 'Boom') {
    for (let n = 0; n < 9; n++) {
      const k = tossGlide(t / 1.3), a = Math.PI * 2 * (n + 0.6 * tossChance(n)) / 9, far = r * (0.3 + 0.95 * k), grey = Math.round(70 + 60 * tossChance(n + 3));
      dot(cx + Math.cos(a) * far, cy + Math.sin(a) * far - r * 0.6 * tossPart(t, 0, 1.6), r * (0.25 + 0.25 * k), `rgb(${grey} ${grey} ${grey} / ${0.75 * (1 - tossPart(t, 0.4, 1.6))})`);
    }
    const flash = 1 - tossPart(t, 0, 0.22);
    dot(cx, cy, r * (1 + 0.9 * (1 - flash)), `rgb(255 224 138 / ${0.8 * flash})`);
    tossEmoji(g, '💥', cx, cy, r * 2.3 * tossBounce(t / 0.2) * (1 - tossPart(t, 0.4, 0.65)), 0);
  } else {
    tossEmoji(g, item, x, y, side * 0.92 * (1 + 0.09 * Math.max(0, Math.sin(t * 9))) * leaves, 0);
    for (let n = 0; n < 6; n++) { const k = (t - n * 0.16) / 0.95; if (k >= 0 && k < 1) tossEmoji(g, main, cx + r * ((n - 2.5) * 0.36 + 0.12 * Math.sin(k * 7 + n)), cy - r * (0.35 + 1.3 * k), side * 0.42 * Math.sin(k * Math.PI), 0); }
  }
}

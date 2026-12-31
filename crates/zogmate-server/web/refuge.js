// « Qui a soufflé ? » : la nuit au refuge, vue d'en haut, puis la réunion autour du
// feu. Mêmes règles et mêmes proportions que `refuge.rs` et `chart.rs`.
'use strict';

const NIGHT_SPEED = 4.4, GIRTH = 0.3, SIGHT = 7, KEEN_SIGHT = 8.5, DIM_SIGHT = 2.6, HAND_REACH = 1.5, BREATH = 1.7, NOTICE = 2.6;
const NIGHT_INK = '#140c13', NIGHT_PLATE = 'rgb(21 14 18 / .9)', DANGER = '#ff5a52', FLUE_INKS = ['#7cc4ff', '#f08fc0', '#7ed069'];
const night = { leap: null, at: [0, 0], sent: null, sentAt: 0, heading: [0, 1], moving: false, others: new Map(), ashes: [], sight: 0, map: false, doing: false, choice: undefined, keys: new Set(), goal: null, running: false, last: 0 };
// Corvées écrites dans la liste.
const LISTED = 6;
const refugeOn = () => !!G.table && G.shown && stageOf(G.table) === 'Refuge';
const nightView = () => G.table.stage.Refuge;
const gone = (v, i) => i !== null && v.gone.includes(i);
const blows = (v, i) => i !== null && v.blowers.includes(i);
// Les cartes. Celle de la partie voyage au-dessus du nombre de Souffleurs.
const NIGHT_PLACES = ['refuge', 'phare', 'gare'], PLACE_NAMES = { refuge: tr('Le refuge'), phare: tr('Le phare'), gare: tr('La gare de nuit') };
const nightPlace = (s) => NIGHT_PLACES[s.blowers >> 4] || 'refuge', nightHere = () => nightPlace(setupOf(G.table));
const plan = () => decorPlan(nightHere());
const apart = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const deed = (what) => act({ Refuge: what });
const xy = (o) => [o.x, o.y];
function warmRefuge() { plan(); parlorImage(nightHere()); parlorImage(nightHere() + '-mini'); warmChores(); }

// --- La carte : mêmes calculs que `chart.rs` ----------------------------------------------------
const cell = (x, y) => { const row = plan().cases[y]; return (row && row[x]) || '#'; };
function stands([x, y], girth = GIRTH) {
  for (let cy = Math.floor(y - girth); cy <= Math.floor(y + girth); cy++) for (let cx = Math.floor(x - girth); cx <= Math.floor(x + girth); cx++) {
    if (cell(cx, cy) !== '.' && Math.hypot(clamp(x, cx, cx + 1) - x, clamp(y, cy, cy + 1) - y) < girth) return false;
  }
  return true;
}
// Avance en glissant le long de ce qui bloque, et contourne les coins.
function walkBy(from, by) {
  const steps = Math.max(1, Math.ceil(Math.hypot(...by) / 0.1)), dx = by[0] / steps, dy = by[1] / steps, long = Math.hypot(dx, dy), h = Math.abs(dx) > 1e-4, v = Math.abs(dy) > 1e-4, straight = !h || !v;
  const tries = [[dx, dy]];
  if (h) tries.push([dx, 0]);
  if (v) tries.push([0, dy]);
  if (straight && h) tries.push([dx * 0.5, long * 0.7], [dx * 0.5, -long * 0.7]);
  if (straight && v) tries.push([long * 0.7, dy * 0.5], [-long * 0.7, dy * 0.5]);
  let at = from;
  for (let n = 0; n < steps; n++) {
    const open = tries.find(([x, y]) => stands([at[0] + x, at[1] + y]));
    if (!open) break;
    at = [at[0] + open[0], at[1] + open[1]];
  }
  return at;
}
// Longueur libre avant un mur, et si ce mur est au-dessus : on en voit alors la façade.
function ray([x, y], [dx, dy], most) {
  let cx = Math.floor(x), cy = Math.floor(y);
  const axis = (v, d) => (Math.abs(d) < 1e-6 ? [0, Infinity, Infinity] : [Math.sign(d), (d > 0 ? Math.floor(v) + 1 - v : v - Math.floor(v)) / Math.abs(d), 1 / Math.abs(d)]);
  let [sx, tx, ex] = axis(x, dx), [sy, ty, ey] = axis(y, dy);
  for (;;) {
    const t = Math.min(tx, ty), side = tx < ty;
    if (t >= most) return [most, false];
    if (side) { cx += sx; tx += ex; } else { cy += sy; ty += ey; }
    if (cell(cx, cy) === '#') return [t, !side && sy < 0];
  }
}
function sees(a, b, most) {
  const long = apart(a, b);
  return long <= most && (long < 0.01 || ray(a, [(b[0] - a[0]) / long, (b[1] - a[1]) / long], long)[0] >= long);
}
const roomAt = ([x, y]) => { const r = plan().pieces.find((r) => x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h); return r ? tr(r.nom) : ''; };
// Ce que ma lumière atteint, en cases : un contour autour de moi.
function litShape(at, sight) {
  const angles = [];
  for (let n = 0; n < 160; n++) angles.push(n / 160 * Math.PI * 2);
  for (let cy = Math.ceil(at[1] - sight); cy <= at[1] + sight; cy++) for (let cx = Math.ceil(at[0] - sight); cx <= at[0] + sight; cx++) {
    const walls = [[cx - 1, cy - 1], [cx, cy - 1], [cx - 1, cy], [cx, cy]].filter(([x, y]) => cell(x, y) === '#').length;
    if (walls !== 1 && walls !== 3) continue;
    const a = (Math.atan2(cy - at[1], cx - at[0]) + Math.PI * 2) % (Math.PI * 2);
    angles.push(a - 0.0006, a, a + 0.0006);
  }
  return angles.sort((a, b) => a - b).map((a) => {
    const dir = [Math.cos(a), Math.sin(a)], [free, above] = ray(at, dir, sight), end = Math.min(sight, free + (above ? Math.min(sight, 1.02 / Math.max(0.12, Math.abs(dir[1]))) : 0.12));
    return [at[0] + dir[0] * end, at[1] + dir[1] * end];
  });
}

// --- Ce que dit le serveur ------------------------------------------------------------------------
function onSteps({ me, leap, seen, ashes }) {
  const at = ([x, y]) => [x / 100, y / 100];
  if (night.leap !== leap) { night.leap = leap; night.at = at(me); night.sent = null; }
  const before = night.others;
  night.others = new Map(seen.map(([i, spot]) => { const to = at(spot), old = before.get(i); return [i, { at: old && apart(old.at, to) < 2.5 ? old.at : to, to }]; }));
  night.ashes = ashes.map(([i, spot]) => [i, at(spot)]);
}
function forgetNight() { Object.assign(night, { leap: null, sent: null, others: new Map(), ashes: [], sight: 0, map: false, doing: false, choice: undefined, goal: null }); night.keys.clear(); }
// Ce que cette nouvelle change. Rend la notification qui m'appelle, s'il y en a une.
function refugeNews(now, then, me) {
  if (!then || then.phase !== now.phase) {
    night.doing = night.map = false; night.choice = undefined;
    return { Roles: 'gameturn', Meeting: 'gamenew', Verdict: 'gamefound', Over: 'gameover' }[now.phase] || '';
  }
  if (gone(now, me) && !gone(then, me)) { night.doing = false; return 'gameover'; }
  return now.trouble && !then.trouble ? 'gameturn' : '';
}
function refugeState(v) {
  return { Roles: tr('La nuit tombe'), Night: tr`Corvées : ${v.done} sur ${v.total}`, Meeting: tr('Réunion autour du feu'), Verdict: tr('Le vote est fini'), Over: tr('La partie est finie') }[v.phase];
}
const VOICE_HINTS = { Near: tr("On n'entend que les flammes proches de soi"), Meetings: tr("Silence jusqu'à la prochaine réunion"), Always: tr("Tout le monde s'entend, sauf les flammes éteintes") };
// Les règles, pour qui n'y a jamais joué.
function refugeRules() {
  const fold = el('details', 'game-setup rf-rules');
  fold.append(el('summary', '', tr('Comment jouer')));
  for (const text of [
    tr('Les flammes gagnent en finissant toutes les corvées, ou en chassant tous les Souffleurs.'),
    tr('Les Souffleurs gagnent quand ils sont aussi nombreux que les flammes, ou si la tempête éteint le grand feu.'),
    tr('Tu trouves des cendres ? Signale-les : tout le monde se réunit, parle et vote. La cloche près du feu réunit aussi, une fois par personne.'),
    tr("Une flamme éteinte finit ses corvées, mais les autres ne l'entendent plus."),
    phone() ? tr("On se déplace en gardant le doigt appuyé là où l'on veut aller.") : tr('On se déplace avec ZQSD, WASD ou les flèches, ou en gardant le clic appuyé. E pour agir, R pour signaler, M pour la carte.'),
  ]) fold.append(el('p', '', text));
  return fold;
}
const blowersFor = (s, players) => clamp((s.blowers & 15) || (players >= 8 ? 2 : 1), 1, Math.max(1, Math.floor((players - 1) / 3)));
const choresEach = (s) => s.chores || 10;
const breathFor = (s, players) => s.breath || (players <= 6 ? 75 : players <= 8 ? 60 : 50);

// --- L'écran : une toile pour les flammes et la carte, et ce qui s'écrit autour ---------------------
function renderRefuge() {
  const t = G.table, v = nightView(), n = G.nodes, { body } = n;
  if (n.phase !== v.phase) {
    n.phase = v.phase; n.said = {}; body.textContent = ''; body.className = 'game-body refuge ' + v.phase.toLowerCase(); body.style.backgroundImage = v.phase === 'Night' ? '' : `linear-gradient(rgb(20 12 19 / .72), rgb(20 12 19 / .72)), url(jeux/${nightHere()}-mini.webp)`;
    n.room = el('canvas', 'rf-room'); n.room.setAttribute('aria-hidden', 'true');
    body.append(n.room); n.faces = [];
    if (v.phase === 'Night') buildNight(n, body);
  }
  if (v.phase === 'Roles') renderRoles(t, v, n);
  else if (v.phase === 'Night') renderNight(t, v, n);
  else if (v.phase === 'Over') renderDawn(t, v, n);
  else renderMeeting(t, v, n);
  if (!night.running) { night.running = true; night.last = performance.now(); requestAnimationFrame(drawRefuge); }
  tickGame();
}
// Un texte ne se refait que s'il change : les boutons gardent leur place et leur focus.
function once(key, value, fn) { const n = G.nodes, now = JSON.stringify(value); if (n.said[key] === now) return; n.said[key] = now; fn(); }

function drawRefuge(stamp) {
  if (!refugeOn() || !G.nodes || !G.nodes.room) { night.running = false; night.keys.clear(); night.goal = null; return; }
  requestAnimationFrame(drawRefuge);
  const canvas = G.nodes.room, W = canvas.clientWidth, H = canvas.clientHeight, v = nightView(), dt = clamp((stamp - night.last) / 1000, 0, 0.1);
  if (!W || !H || !plan() || !plan().cases || (v.phase !== 'Night' && stamp - night.last < (still() ? 150 : 31))) return;
  night.last = stamp;
  const ratio = Math.min(2, devicePixelRatio || 1), w = Math.round(W * ratio), h = Math.round(H * ratio);
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
  const g = canvas.getContext('2d'), time = still() ? 0 : stamp / 1000;
  g.setTransform(ratio, 0, 0, ratio, 0, 0); g.imageSmoothingQuality = 'high';
  if (v.phase === 'Night') paintNight(g, W, H, ratio, v, time, dt);
  else { g.clearRect(0, 0, W, H); paintFaces(g, W, H, ratio, time); }
}
// Les flammes des cartes et des rangées : chacune se pose au bas de sa case.
function paintFaces(g, W, H, ratio, time) {
  const home = G.nodes.room.getBoundingClientRect(), all = [];
  for (const { node, seat, out, fell } of G.nodes.faces) {
    const r = node.getBoundingClientRect(), x = r.left - home.left + r.width / 2, y = r.bottom - home.top, size = Math.min(r.height, r.width * 1.15);
    // Au village, une tombe sort de terre là où quelqu'un vient de tomber.
    const rises = fell ? clamp((performance.now() - fell) / 1000 - 1.1) : 1;
    if (wolvesOn() && (out || fell && rises)) paintGrave(g, x, y, size, rises);
    else if (out) paintAshes(g, [x, y - size * 0.24], size * 0.62, seat, 0);
    else all.push(standing(seat, [x, y], size, [x, y + size * 2]));
  }
  seatFlames(all, { room: { feu: [0, 0] }, at: () => [W / 2, H * 1.5] }, time, ratio);
  for (const c of all) paintSeated(g, c.paint, ratio);
}
function face(seat, out = false, fell = 0) { const node = el('div', 'rf-face'); G.nodes.faces.push({ node, seat, out, fell }); return node; }

// --- La nuit ------------------------------------------------------------------------------------------
function buildNight(n, body) {
  n.room.classList.add('live');
  n.list = el('div', 'rf-list'); n.alert = el('div', 'rf-alert'); n.alert.setAttribute('role', 'status'); n.deeds = el('div', 'rf-deeds'); n.chart = el('div', 'rf-chart'); n.chart.hidden = true;
  n.mapButton = el('button', 'rf-map ghost sq'); n.mapButton.type = 'button'; n.mapButton.title = tr('Le plan (M)'); n.mapButton.setAttribute('aria-label', n.mapButton.title); setIcon(n.mapButton, 'place', 24); n.mapButton.onclick = toggleMap;
  body.append(n.list, n.alert, n.deeds, n.mapButton, n.chart);
  const aim = (e) => { const r = n.room.getBoundingClientRect(); night.goal = [e.clientX - r.left - r.width / 2, e.clientY - r.top - r.height / 2]; };
  n.room.onpointerdown = (e) => { if (!e.isPrimary || e.button || G.table.me === null) return; e.preventDefault(); if (document.activeElement !== document.body) document.activeElement.blur(); n.room.setPointerCapture(e.pointerId); closeChore(); if (night.map) toggleMap(); aim(e); };
  n.room.onpointermove = (e) => { if (e.isPrimary && night.goal) aim(e); };
  n.room.onpointerup = n.room.onpointercancel = () => { night.goal = null; };
}
function renderNight(t, v, n) {
  const me = t.me, blower = blows(v, me), out = gone(v, me), left = v.chores.filter((c) => !c[1]).length;
  n.list.hidden = n.mapButton.hidden = n.deeds.hidden = me === null;
  if (me === null) return;
  if (night.doing !== false && night.doing !== 'lantern' && !v.chores.some(([c, done]) => c === night.doing && !done)) closeChore();
  if (night.doing === 'lantern' && v.trouble !== 'Gust') closeChore();
  if (!plan() || !plan().corvees) { setTimeout(() => { if (refugeOn() && G.nodes === n) renderRefuge(); }, 200); return; }
  once('list', [v.done, v.total, v.chores, blower, out], () => {
    n.list.textContent = '';
    const bar = el('div', 'rf-bar'), full = el('i'), list = el('ul');
    full.style.width = `${Math.max(3, v.done / Math.max(1, v.total) * 100)}%`; bar.append(full);
    // Ce qui reste à faire d'abord ; le reste se compte.
    const todo = [...v.chores].sort((a, b) => a[1] - b[1]), more = todo.slice(LISTED).filter((c) => !c[1]).length;
    for (const [c, done] of todo.slice(0, LISTED)) { const chore = plan().corvees[c], li = el('li', done ? 'done' : ''); li.append(el('span', 'grow clip', `${tr(chore.nom)} · ${roomAt(xy(chore))}`)); if (done) li.append(icon('check', 15)); list.append(li); }
    if (more) list.append(el('li', '', tr`et ${more} autres`));
    n.list.append(bar, el('b', 'short', tr`Tes corvées : ${left}`), el('b', blower ? 'danger' : '', blower ? tr('Fais semblant, sans te faire voir :') : tr('Tes corvées :')), list);
    n.list.classList.toggle('blower', blower);
  });
}
function toggleMap() {
  if (!refugeOn() || !G.nodes.chart) return;
  night.map = !night.map; G.nodes.chart.hidden = !night.map; gameEffect('plan');
  if (night.map) closeChore();
}
function closeChore() { night.doing = false; night.pours = false; if (G.nodes && G.nodes.card) { G.nodes.card.remove(); G.nodes.card = null; if (G.nodes.phase === 'Night') gameEffect('ferme'); } }
function openChore(which) {
  closeChore();
  if (night.map) toggleMap();
  const chore = which === 'lantern' ? { nom: 'Rallumer les lanternes', geste: 'Allumer' } : plan().corvees[which];
  night.doing = which; gameEffect('ouvre');
  G.nodes.card = choreCard(tr(chore.nom), chore.geste, chore.decor, { name: nightHere(), plan: plan() }, () => { closeChore(); deed(which === 'lantern' ? 'Relight' : { Chore: which }); }, closeChore);
  G.nodes.body.append(G.nodes.card);
}
// Mes pas : le clavier, ou le doigt gardé vers où aller.
const WAYS = { arrowleft: [-1, 0], a: [-1, 0], q: [-1, 0], arrowright: [1, 0], d: [1, 0], arrowup: [0, -1], w: [0, -1], z: [0, -1], arrowdown: [0, 1], s: [0, 1] };
function stepNight(v, unit, dt) {
  const down = [...night.keys].map((k) => WAYS[k]), pull = (i) => Math.sign(Math.max(0, ...down.map((d) => d[i])) + Math.min(0, ...down.map((d) => d[i])));
  let by = [pull(0), pull(1)];
  if (night.goal && Math.hypot(...night.goal) > unit * 0.25) by = night.goal;
  const long = Math.hypot(...by);
  night.moving = long > 0 && v.flue === null && night.leap !== null;
  if (night.moving) {
    if (night.doing !== false) closeChore();
    night.heading = by.map((d) => d / long);
    const step = night.heading.map((d) => d * NIGHT_SPEED * dt), [w, h] = plan().taille;
    night.at = gone(v, G.table.me) ? [clamp(night.at[0] + step[0], 0.5, w - 0.5), clamp(night.at[1] + step[1], 0.5, h - 0.5)] : walkBy(night.at, step);
  }
  const spot = night.at.map((d) => Math.round(d * 100)), now = performance.now();
  if (night.leap !== null && (!night.sent || (now - night.sentAt >= 90 && (spot[0] !== night.sent[0] || spot[1] !== night.sent[1])))) { night.sent = spot; night.sentAt = now; deed({ Walk: { at: spot, leap: night.leap } }); }
}
const nightKeys = (e) => refugeOn() && !paused() && nightView().phase === 'Night' && G.table.me !== null && !typing() && $('modal').hidden && !e.ctrlKey && !e.metaKey && !e.altKey;
addEventListener('keydown', (e) => {
  if (!nightKeys(e)) return;
  const key = e.key.toLowerCase();
  if (WAYS[key]) { night.keys.add(key); e.preventDefault(); return; }
  if (e.repeat) return;
  if (night.doing !== false && (key === 'escape' || key === ' ')) { e.preventDefault(); if (key === ' ') G.nodes.card.tap(); else closeChore(); return; }
  if (key === 'm') return toggleMap();
  const b = [...G.nodes.deeds.children].find((b) => b.dataset.key === key);
  if (b) { e.preventDefault(); if (b.disabled) gameEffect('desole'); else b.click(); }
});
addEventListener('keyup', (e) => { night.keys.delete(e.key.toLowerCase()); });
addEventListener('pointerdown', () => { night.pressed = true; }, true);
for (const end of ['pointerup', 'pointercancel']) addEventListener(end, () => { night.pressed = false; setTimeout(() => { if (refugeOn() && G.nodes) renderRefuge(); }); }, true);
addEventListener('blur', () => { night.pressed = false; night.keys.clear(); night.goal = null; });

// Ce que je peux faire ici et maintenant : [icône, texte, touche, action, attente, couleur].
function nightDeeds(v) {
  const p = plan(), me = G.table.me, ghost = gone(v, me), near = (at) => apart(night.at, at) <= HAND_REACH, age = tableAge(), secs = (ms) => Math.ceil(Math.max(0, ms - age) / 1000), out = [];
  if (v.flue !== null) {
    const net = p.cheminees[v.flue].reseau, ways = p.cheminees.map((f, i) => [f, i]).filter(([f, i]) => f.reseau === net && i !== v.flue);
    return [['leave', tr('Sortir'), 'c', { Flue: null }, 0, 'gold'], ...ways.map(([f, i], n) => ['home', roomAt(xy(f)), String(n + 1), { Flue: i }, 0, 'danger'])];
  }
  const shutter = p.volets.findIndex(near), storm = v.trouble === 'Storm';
  const chore = v.chores.filter((c) => !c[1]).map(([c]) => [c, apart(night.at, xy(p.corvees[c]))]).filter((c) => c[1] <= HAND_REACH).sort((a, b) => a[1] - b[1])[0];
  if (storm && !ghost && shutter >= 0) out.push(v.held[shutter] ? ['bolt', tr('Lâcher'), 'e', { Hold: null }, 0, 'gold'] : ['bolt', tr('Tenir le volet'), 'e', { Hold: shutter }, 0, 'gold']);
  else if (v.trouble === 'Gust' && !ghost && near(p.lanterne)) out.push(['sun', tr('Rallumer'), 'e', { open: 'lantern' }, 0, 'gold']);
  else if (chore) out.push(['tool', tr('Corvée'), 'e', { open: chore[0] }, 0, 'gold']);
  else if (v.bell && !storm && !ghost && near(p.cloche)) out.push(['megaphone', tr('Sonner'), 'e', 'Bell', 0, 'gold']);
  else out.push(['tool', tr('Agir'), 'e', null, 0, 'gold']);
  if (ghost) return out;
  const ash = night.ashes.find(([, at]) => sees(night.at, at, NOTICE));
  out.push(['megaphone', tr('Signaler'), 'r', ash ? { Report: ash[0] } : null, 0, 'orange']);
  if (!blows(v, me)) return out;
  const prey = [...night.others].filter(([i, o]) => !blows(v, i) && !gone(v, i) && sees(night.at, o.at, BREATH)).sort((a, b) => apart(night.at, a[1].at) - apart(night.at, b[1].at))[0], flue = p.cheminees.findIndex((f) => near(xy(f)));
  out.push(['skull', tr('Souffler'), 'f', prey ? { Blow: prey[0] } : null, secs(v.breath), 'danger'], ['home', tr('Cheminée'), 'c', flue >= 0 ? { Flue: flue } : null, 0, 'danger']);
  for (const [trick, glyph, label, key] of [['Gust', 'snow', tr('Bourrasque'), '1'], ['Storm', 'bolt', tr('Tempête'), '2']]) out.push([glyph, label, key, v.trouble ? null : { Trick: trick }, secs(v.trick), 'danger']);
  return out;
}
function renderDeeds(v) {
  const n = G.nodes, list = night.doing === false ? nightDeeds(v) : [];
  once('deeds', list.map((d) => d.slice(0, 3)), () => {
    n.deeds.textContent = ''; n.said.states = '';
    for (const [glyph, label, key] of list) {
      const b = el('button', 'rf-deed'); b.type = 'button'; b.dataset.key = key;
      b.append(el('i'), el('span', '', label)); b.firstChild.append(icon(glyph, 34), el('b')); if (!phone()) b.append(el('kbd', '', key.toUpperCase())); n.deeds.append(b);
    }
  });
  once('states', list, () => list.forEach(([, , , what, wait, tint], k) => {
    const b = n.deeds.children[k], on = !!what && !wait;
    b.disabled = !on; b.className = 'rf-deed ' + (on ? tint : ''); b.classList.toggle('waits', wait > 0); b.querySelector('b').textContent = wait || '';
    b.onclick = () => { if (what && what.open !== undefined) openChore(what.open); else if (what) deed(what); };
  }));
}

function paintNight(g, W, H, ratio, v, time, dt) {
  const n = G.nodes, me = G.table.me, p = plan(), ghost = gone(v, me), blower = blows(v, me), [mw, mh] = p.taille, room = parlorImage(nightHere());
  // Qui regarde voit tout le refuge.
  const unit = me === null ? Math.min(W / mw, H / mh) : Math.max(Math.min(W, H) / 13.5, Math.max(W, H) / 24, phone() ? 34 : 0);
  if (me !== null && !paused()) stepNight(v, unit, dt);
  for (const o of night.others.values()) { const k = 1 - Math.exp(-dt * 14); o.at = o.at.map((d, i) => d + (o.to[i] - d) * k); }
  const eye = me === null ? [mw / 2, mh / 2] : night.at, see = ([x, y]) => [W / 2 + (x - eye[0]) * unit, H / 2 + (y - eye[1]) * unit], [ox, oy] = see([0, 0]);
  const sight = blower ? KEEN_SIGHT : v.trouble === 'Gust' ? DIM_SIGHT : SIGHT;
  night.sight = night.sight ? night.sight + (sight - night.sight) * (1 - Math.exp(-dt * 5)) : sight;
  g.fillStyle = NIGHT_INK; g.fillRect(0, 0, W, H);
  if (room) g.drawImage(room, ox, oy, mw * unit, mh * unit);
  // Le grand feu grandit avec les corvées.
  const part = v.done / Math.max(1, v.total), [fx, fy] = see(p.feu);
  glow(g, fx, fy, 5.4 * unit * (0.7 + 0.5 * part), 4.2 * unit * (0.7 + 0.5 * part), '#ff502b', 0.35 + 0.2 * part);
  paintFire(g, fx, fy + 0.15 * unit, unit * 1.15, 0.28 + 0.5 * part, time, null);
  if (me !== null) paintMarks(g, see, unit, v, ghost, time);
  for (const [i, at] of night.ashes) paintAshes(g, see(at), unit, i, time);
  if (me !== null && !ghost) paintDark(g, W, H, see, unit);
  paintWalkers(g, W, H, ratio, see, unit, v, ghost, time);
  if (me !== null) paintGuides(g, W, H, see, v);
  if (me !== null) renderDeeds(v);
  const secs = v.trouble === 'Storm' ? Math.ceil(Math.max(0, v.storm - tableAge()) / 1000) : 0;
  once('alert', [v.trouble, secs, ghost], () => {
    n.alert.textContent = '';
    if (ghost) n.alert.append(el('p', '', tr("Tu es éteint : finis tes corvées. Seules les flammes éteintes t'entendent.")));
    if (v.trouble === 'Gust') n.alert.append(el('p', 'danger', blower ? tr("Bourrasque : les flammes n'y voient plus rien") : tr`Bourrasque ! Rallume les lanternes : ${roomAt(p.lanterne)}`));
    if (v.trouble === 'Storm') n.alert.append(el('p', 'danger', tr`Tempête ! Tenez les deux volets en même temps (${roomAt(p.volets[0])}, ${roomAt(p.volets[1])}) : ${secs} s`));
  });
  if (night.map) renderMap(v, blower, W, H);
}
// Ce qui m'attend : corvées, lanternes et volets.
function paintMarks(g, see, unit, v, ghost, time) {
  const beat = 0.5 + 0.5 * Math.sin(time * 3.2), p = plan();
  const mark = (at, ink, glyph) => { const [x, y] = see(at), r = unit * (0.42 + 0.05 * beat) * 1.6, up = y - unit * (0.95 + 0.06 * beat); glow(g, x, y, r, r * 0.79, ink, 0.55); disc(g, x, up, unit * 0.3, ink); paintIcon(g, glyph, x, up, unit * 0.36, DARK); };
  for (const [c, done] of v.chores) if (!done) mark(xy(p.corvees[c]), GOLD, 'tool');
  if (ghost) return;
  if (v.trouble === 'Gust') mark(p.lanterne, DANGER, 'sun');
  if (v.trouble === 'Storm') p.volets.forEach((at, i) => mark(at, v.held[i] ? CHORE_GREEN : DANGER, 'bolt'));
}
// Un tas de cendres, et des braises à la couleur de celui qui brûlait là.
function paintAshes(g, [x, y], unit, seat, time) {
  const one = G.table.seats[seat], color = one ? badgeColor(one.name, lookOf(one.identity)) : '#ff502b';
  for (const [dx, dy, r, ink] of [[0, 0, 0.34, '#4a434c'], [-0.3, 0.07, 0.2, '#37313a'], [0.3, 0.08, 0.22, '#37313a'], [0.05, -0.14, 0.22, '#6b626d'], [-0.16, 0.02, 0.08, color], [0.12, -0.08, 0.1, color], [0.24, 0.1, 0.06, color]]) disc(g, x + dx * unit, y + dy * unit, r * unit, ink);
  if (time) for (let n = 0; n < 3; n++) { const k = (time * 0.45 + n / 3) % 1; disc(g, x + Math.sin((time + n * 2) * 1.6) * 0.12 * unit, y - (0.2 + k * 0.9) * unit, (0.08 + 0.14 * k) * unit, `rgb(255 255 255 / ${0.27 * (1 - k)})`); }
}
// La nuit autour de moi : elle s'arrête où porte ma lumière, et derrière les murs.
function paintDark(g, W, H, see, unit) {
  const veil = night.veil || (night.veil = document.createElement('canvas')), k = 0.5, w = Math.ceil(W * k), h = Math.ceil(H * k), c = veil.getContext('2d');
  if (veil.width !== w || veil.height !== h) { veil.width = w; veil.height = h; }
  c.setTransform(1, 0, 0, 1, 0, 0); c.globalCompositeOperation = 'copy'; c.fillStyle = 'rgb(20 12 19 / .93)'; c.fillRect(0, 0, w, h);
  c.setTransform(k, 0, 0, k, 0, 0); c.globalCompositeOperation = 'destination-out';
  const [x, y] = see(night.at), r = night.sight * unit, light = c.createRadialGradient(x, y, 0, x, y, r);
  for (let n = 0; n <= 8; n++) { const q = n / 8; light.addColorStop(0.55 + 0.45 * q, `rgb(0 0 0 / ${1 - q * q * (3 - 2 * q)})`); }
  c.fillStyle = light; c.beginPath(); for (const at of litShape(night.at, night.sight)) c.lineTo(...see(at)); c.closePath(); c.fill();
  g.drawImage(veil, 0, 0, w / k, h / k);
}
// Une flamme éteinte : une volute pâle, avec ses yeux.
function paintSmoke(g, [x, y], size, color, time) {
  const sway = Math.sin(time * 1.7) * size * 0.04;
  g.save(); g.translate(x + sway, y); g.globalAlpha = 0.45; g.fillStyle = blend(color, '#dde4f2', 0.65); tongue(g, size * 0.32, size * 0.95, time, 5); g.restore();
  for (const side of [-1, 1]) disc(g, x + sway + side * size * 0.12, y - size * 0.36, size * 0.045, 'rgb(20 21 24 / .7)');
}
// Les flammes, de la plus lointaine à la plus proche.
function paintWalkers(g, W, H, ratio, see, unit, v, ghost, time) {
  const me = G.table.me, size = 1.45 * unit, list = [...night.others].map(([seat, o]) => { const by = [o.to[0] - o.at[0], o.to[1] - o.at[1]]; return { seat, at: o.at, by, moving: Math.hypot(...by) > 0.06 }; });
  if (me !== null && night.leap !== null) {
    if (v.flue !== null) {
      // Deux yeux dans le noir du foyer.
      const f = plan().cheminees[v.flue], [x, y] = see([f.x, Math.floor(f.y) - 0.2]);
      for (const side of [-1, 1]) disc(g, x + side * 0.14 * unit, y, unit * 0.07, GOLD);
    } else list.push({ seat: me, at: night.at, by: night.heading, moving: night.moving });
  }
  list.sort((a, b) => a.at[1] - b.at[1]);
  const lit = [];
  for (const o of list) {
    o.foot = see(o.at);
    if (!G.table.seats[o.seat] || gone(v, o.seat) || (ghost && o.seat === me)) continue;
    const hop = o.moving && !still() ? Math.abs(Math.sin(time * 11 + o.seat)) * size * 0.07 : 0, [x, y] = o.foot, long = Math.hypot(o.by[0], o.by[1] * 0.7);
    o.chair = standing(o.seat, [x, y - hop], size, long > 0.01 ? [x + o.by[0] / long * size * 3, y - size * 0.4 + o.by[1] * 0.7 / long * size * 3] : [x, y + size * 2]);
    lit.push(o.chair);
  }
  seatFlames(lit, { room: { feu: plan().feu }, at: see }, time, ratio);
  for (const o of list) {
    const seat = G.table.seats[o.seat]; if (!seat) continue;
    if (o.chair) paintSeated(g, o.chair.paint, ratio); else paintSmoke(g, o.foot, size, badgeColor(seat.name, lookOf(seat.identity)), time + o.seat);
    g.font = bold(12.5);
    paintTag(g, W, o.foot[0], o.foot[1] + unit * 0.3, clipText(g, seat.name, Math.max(24, unit * 3)), 12.5, 'rgb(21 14 18 / .76)', blows(v, o.seat) ? DANGER : '#fff', 12);
  }
}
// Des flèches au bord de l'écran vers ce qui m'attend plus loin.
function paintGuides(g, W, H, see, v) {
  const p = plan(), hw = W / 2 - 30, hh = H / 2 - 34;
  const point = (at, ink, big) => {
    const [x, y] = see(at), dx = x - W / 2, dy = y - H / 2, k = Math.min(hw / Math.abs(dx || 1e-3), hh / Math.abs(dy || 1e-3)); if (k >= 1) return;
    g.save(); g.translate(W / 2 + dx * k, H / 2 + dy * k); g.rotate(Math.atan2(dy, dx)); g.beginPath(); g.moveTo(big, 0); g.lineTo(-big * 0.6, big * 0.75); g.lineTo(-big * 0.6, -big * 0.75); g.closePath(); g.fillStyle = ink; g.fill(); g.strokeStyle = NIGHT_INK; g.lineWidth = 1.5; g.stroke(); g.restore();
  };
  for (const [c, done] of v.chores) if (!done) point(xy(p.corvees[c]), 'rgb(255 180 92 / .75)', 8);
  if (v.trouble === 'Gust') point(p.lanterne, DANGER, 14);
  if (v.trouble === 'Storm') for (const at of p.volets) point(at, DANGER, 14);
}
// Le plan du refuge, par-dessus.
function renderMap(v, blower, W, H) {
  const n = G.nodes, p = plan(), [mw, mh] = p.taille, wide = Math.min(W - 28, (H - 120) * mw / mh);
  once('map', [v.chores, v.trouble, blower, Math.round(wide)], () => {
    n.chart.textContent = '';
    const sheet = el('div', 'rf-sheet'), put = (node, [x, y]) => { node.style.left = `${x / mw * 100}%`; node.style.top = `${y / mh * 100}%`; sheet.append(node); }, dot = (at, cls, ink) => { const d = el('i', cls); if (ink) d.style.background = ink; put(d, at); return d; };
    sheet.style.width = `${wide}px`; sheet.style.aspectRatio = `${mw} / ${mh}`; sheet.style.backgroundImage = `linear-gradient(rgb(20 12 19 / .38), rgb(20 12 19 / .38)), url(jeux/${nightHere()}.webp)`; sheet.style.fontSize = `${clamp(wide / mw * 1.1, 8, 16)}px`;
    for (const r of p.pieces) put(el('b', '', tr(r.nom)), [r.x + r.w / 2, r.y + r.h - 0.9]);
    for (const [c, done] of v.chores) if (!done) dot(xy(p.corvees[c]), '', GOLD);
    if (blower) for (const f of p.cheminees) dot(xy(f), 'small', FLUE_INKS[f.reseau]);
    if (v.trouble === 'Gust') dot(p.lanterne, 'big', DANGER);
    if (v.trouble === 'Storm') for (const at of p.volets) dot(at, 'big', DANGER);
    n.here = dot(night.at, 'big', '#fff');
    n.chart.append(sheet, el('p', '', blower ? tr('En blanc, toi. Les cheminées de même couleur communiquent.') : tr('En blanc, toi. En jaune, tes corvées.')));
  });
  n.here.style.left = `${night.at[0] / mw * 100}%`; n.here.style.top = `${night.at[1] / mh * 100}%`;
}

// --- Autour du feu ---------------------------------------------------------------------------------------
function faceRow(who, v) {
  const row = el('div', 'rf-row');
  row.style.setProperty('--n', Math.max(1, who.length));
  for (const i of who) { const one = el('div', 'rf-one' + (blows(v, i) ? ' danger' : '') + (v.phase === 'Over' && gone(v, i) ? ' out' : '')); one.append(face(i), el('b', 'clip', seatName(i))); row.append(one); }
  return row;
}
function renderRoles(t, v, n) {
  once('roles', [v.blowers, t.me, t.seats.length], () => {
    const blower = blows(v, t.me), page = el('div', 'rf-page');
    n.body.querySelector('.rf-page')?.remove(); n.faces = [];
    const title = t.me === null ? tr('La nuit tombe') : blower ? tr('Tu es Souffleur') : tr('Tu es une flamme');
    const text = t.me === null ? tr('Tu regardes cette partie.') : blower ? tr('Éteins les autres sans te faire voir. Les cheminées te cachent.') : v.count === 1 ? tr("Un Souffleur se cache parmi vous. Fais tes corvées et ouvre l'œil.") : tr`${v.count} Souffleurs se cachent parmi vous. Fais tes corvées et ouvre l'œil.`;
    // Les Souffleurs se reconnaissent ; une flamme voit tout le monde.
    page.append(el('h2', blower ? 'danger' : 'gold', title), el('p', 'rf-note', text), el('p', '', VOICE_HINTS[setupOf(t).voices]), faceRow(blower ? v.blowers : t.seats.map((_, i) => i), v));
    n.body.prepend(page);
    move(page, [{ opacity: 0, scale: 0.94 }, { opacity: 1, scale: 1 }], 600);
  });
  warmRefuge();
}
function renderMeeting(t, v, n) {
  // Un clic en cours : la page attend qu'il finisse, sinon le bouton disparaîtrait sous le doigt.
  if (night.pressed && n.body.querySelector('.rf-page.meet')) return;
  const me = t.me, verdict = v.phase === 'Verdict', voted = me !== null && v.voted.includes(me), out = me === null || gone(v, me), may = !verdict && !voted && !out;
  once('meeting', [v, night.choice, t.seats.map((s) => [s.name, s.here])], () => {
    const focus = document.activeElement?.dataset?.seat, page = el('div', 'rf-page meet'), grid = el('div', 'rf-votes'), name = (i) => seatName(i);
    n.body.querySelector('.rf-page')?.remove(); n.faces = [];
    const title = verdict ? (v.chased === null ? tr("Personne n'est chassé") : v.was_blower === null ? tr`${name(v.chased)} quitte le refuge` : v.was_blower ? tr`${name(v.chased)} soufflait !` : tr`${name(v.chased)} ne soufflait pas…`)
      : v.found !== null ? tr`${name(v.caller)} a trouvé les cendres de ${name(v.found)}` : tr`${name(v.caller)} a sonné la cloche`;
    const sub = verdict ? tr('Les voix de chacun sont sous les noms') : me === null ? tr('Tu regardes cette partie.') : out ? tr('Tu es éteint : tu écoutes, mais tu ne votes plus.') : voted ? tr('Tu as voté. On attend les autres.') : tr("Qui a soufflé ? Parlez-en, puis choisis quelqu'un.");
    page.append(el('h2', '', title), el('p', '', sub));
    t.seats.forEach((seat, i) => {
      const dead = gone(v, i) && v.chased !== i, card = el(may && !dead ? 'button' : 'div', 'rf-vote' + (dead ? ' out' : '') + (night.choice === i || v.chased === i ? ' on' : '')), foot = el('span', '');
      card.dataset.seat = i;
      if (card.tagName === 'BUTTON') { card.type = 'button'; card.setAttribute('aria-pressed', night.choice === i); card.onclick = () => { night.choice = i; gameEffect('choix'); renderRefuge(); }; }
      if (verdict) for (const [from, to] of v.ballots) { if (to === i) { const a = gameFace(from, 20); a.title = name(from); foot.append(a); } }
      if (!verdict) { foot.textContent = dead ? tr('Éteint') : v.voted.includes(i) ? tr('A voté') : ''; foot.className = dead ? '' : 'green'; }
      card.append(face(i, dead), el('b', 'clip' + (blows(v, i) ? ' danger' : ''), seat.name), foot);
      if (v.caller === i && !verdict) card.append(icon('megaphone', 17, 'rf-caller'));
      grid.append(card);
    });
    page.append(grid);
    if (may) {
      const row = el('div', 'rf-choose'), yes = el('button', 'primary', night.choice === undefined ? tr("Choisis quelqu'un") : tr`Chasser ${name(night.choice)}`), no = el('button', '', tr('Ne chasser personne'));
      yes.type = no.type = 'button'; yes.disabled = night.choice === undefined; yes.onclick = () => deed({ Vote: night.choice }); no.onclick = () => deed({ Vote: null });
      row.append(yes, no); page.append(row);
    }
    n.body.prepend(page);
    if (focus !== undefined) page.querySelector(`[data-seat="${focus}"]`)?.focus({ preventScroll: true });
  });
  // Autant de colonnes qu'il faut pour les cartes les plus grandes.
  const grid = n.body.querySelector('.rf-votes'), W = grid.clientWidth, H = grid.clientHeight, count = t.seats.length, gap = 10;
  let best = [0, 1, 0, 0];
  for (let cols = 1; cols <= count; cols++) {
    const rows = Math.ceil(count / cols), w = Math.min(230, (W - gap * (cols - 1)) / cols), h = Math.min(190, (H - gap * (rows - 1)) / rows), good = Math.min(w, h * 1.15);
    if (good >= best[0]) best = [good, cols, w, h];
  }
  // Un pixel de moins : l'arrondi ne renvoie pas la dernière carte à la ligne.
  grid.style.setProperty('--w', `${best[2] - 1}px`); grid.style.setProperty('--h', `${best[3]}px`);
}

// --- Le matin -----------------------------------------------------------------------------------------------
function renderDawn(t, v, n) {
  once('dawn', [v.ending, v.blowers, v.gone, hosting(), potText(t), t.seats.map((s) => s.name)], () => {
    const won = v.ending === 'Chores' || v.ending === 'Chased', page = el('div', 'rf-page'), all = t.seats.map((_, i) => i);
    n.body.querySelector('.rf-page')?.remove(); n.faces = [];
    const why = { Chores: tr("Toutes les corvées sont faites : le grand feu tiendra jusqu'au matin."), Chased: tr('Plus aucun Souffleur dans le refuge.'), Outnumbered: tr('Il ne reste plus assez de flammes pour leur résister.'), Storm: tr("Personne n'a tenu les volets : la tempête a éteint le grand feu.") }[v.ending];
    page.append(el('h2', won ? 'gold' : 'danger', won ? tr('Les flammes gagnent !') : tr('Les Souffleurs gagnent !')), el('p', 'rf-note', `${why} ${potText(t)}`.trim()));
    // Les gagnants d'abord.
    const rows = [[tr('Souffleurs'), 'danger', all.filter((i) => blows(v, i))], [tr('Flammes'), 'gold', all.filter((i) => !blows(v, i))]];
    if (won) rows.reverse();
    for (const [label, cls, who] of rows) page.append(el('h3', cls, label), faceRow(who, v));
    if (hosting()) { const b = el('button', 'primary big with-icon'); b.type = 'button'; b.append(icon('refresh', 20), tr('Rejouer')); b.onclick = () => act('Again'); page.append(b); }
    else page.append(el('p', '', tr('Le gérant de la partie peut en relancer une.')));
    n.body.prepend(page);
  });
}

// Sur la carte du jeu : la grande salle, trois flammes, et celle qui souffle dans l'ombre.
function refugeArt(canvas) {
  const g = canvas.getContext('2d');
  g.setTransform(3, 0, 0, 3, 450, 225);
  const one = (x, y, r, ink, eyes) => {
    g.save(); g.translate(x, y + r); g.fillStyle = ink; tongue(g, r * 0.95, r * 2.7, 1, x); g.restore();
    for (const side of [-1, 1]) disc(g, x + side * r * 0.36, y + r * 0.12, r * 0.14, eyes);
  };
  for (const [x, y, ink] of [[-74, 18, '#f2b84b'], [-34, 34, '#2f9c86'], [32, 32, '#7cc4ff']]) one(x, y, 19, ink, DARK);
  one(80, 14, 23, '#2a1a2e', DANGER);
}

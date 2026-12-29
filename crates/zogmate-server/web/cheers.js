// Les réactions pendant les jeux : un émoji au-dessus de la flamme d'un joueur, une à la fois par
// personne. Les mêmes que dans l'application (`gui/cheers.rs`), et la même liste que `games.rs`.
'use strict';

const CHEERS = ['😂', '😍', '😮', '😱', '😭', '😡', '🤔', '🙄', '👏', '👍', '👎', '🎉'];
const CHEER_EVERY = 2000, CHEER_SHOWN = 3000;
// `live` : la bulle de chacun, par identité. `spots` : où une toile vient de peindre chaque place.
const cheers = { live: new Map(), spots: new Map(), layer: null, sent: -CHEER_EVERY, running: false };

// Appelé par les toiles, à chaque image.
function cheerSpots(chairs) {
  cheers.spots.clear();
  for (const c of chairs) cheers.spots.set(c.seat, { x: c.flame[0], y: c.flame[1], r: c.r, beside: c.place !== undefined });
}

// Une réaction en pleine nuit dirait qui est là : au refuge, on ne réagit qu'en réunion,
// entre vivants, ou une fois le jour levé. Au village, le jour seulement.
function mayCheer(t) {
  const w = t.stage.Wolves;
  if (w) return w.phase === 'Over' || (!hamletNight(w) && !w.dead.includes(t.me));
  const v = t.stage.Refuge;
  return !v || v.phase === 'Over' || ((v.phase === 'Meeting' || v.phase === 'Verdict') && !v.gone.includes(t.me));
}

// Le bouton du bandeau. Il se refait souvent : le délai se lit sur l'heure de ma dernière réaction.
function cheerButton() {
  const b = el('button', 'ghost sq cheer-button'), tip = tr('Réagir au-dessus de ta flamme'), left = CHEER_EVERY - (performance.now() - cheers.sent);
  b.type = 'button'; b.title = tip; b.setAttribute('aria-label', tip); setIcon(b, 'react', 20);
  if (left > 0) {
    b.disabled = true; b.classList.add('cooling'); b.style.setProperty('--since', `${left - CHEER_EVERY}ms`);
    b.insertAdjacentHTML('beforeend', '<svg viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="17" pathLength="100"/></svg>');
    setTimeout(() => { if (b.isConnected) b.replaceWith(cheerButton()); }, left);
  }
  b.onclick = (ev) => openPicker(ev, (menu) => {
    const grid = el('div', 'cheer-grid');
    for (const e of CHEERS) { const one = el('button', '', e); one.type = 'button'; one.onclick = () => { closeMenu(); cheer(e); }; grid.append(one); }
    menu.append(grid);
    if (mayThrow(G.table)) tossMenu(menu);
  });
  return b;
}
function cheer(emoji) {
  if (performance.now() - cheers.sent < CHEER_EVERY) return;
  cheers.sent = performance.now();
  send({ Cheer: emoji });
  const b = document.querySelector('.cheer-button');
  if (b) b.replaceWith(cheerButton());
  // On était peut-être en train de deviner.
  if (G.nodes && G.nodes.guess && !touchInput) G.nodes.guess.focus({ preventScroll: true });
}

function onCheered({ seat, emoji }) {
  const who = G.table && G.table.seats[seat];
  if (!who) return;
  const old = cheers.live.get(who.identity), node = el('div', 'cheer');
  if (old) old.node.remove();
  node.append(el('span', 'e', emoji), el('b', 'clip', who.name));
  node.setAttribute('role', 'img'); node.setAttribute('aria-label', tr`${who.name} réagit : ${emoji}`);
  cheers.live.set(who.identity, { node, end: performance.now() + CHEER_SHOWN });
  layCheers();
  if (!cheers.running) { cheers.running = true; requestAnimationFrame(followCheers); }
}
function followCheers() {
  const now = performance.now();
  for (const [identity, c] of cheers.live) if (now >= c.end || !G.table) { c.node.remove(); cheers.live.delete(identity); }
  layCheers();
  cheers.running = cheers.live.size > 0;
  if (cheers.running) requestAnimationFrame(followCheers);
  else if (cheers.layer) cheers.layer.remove();
}

// Où est la flamme de cette place, dans le cadre du jeu ; rien si on ne la voit pas.
function cheerSpot(seat, frame) {
  const face = G.nodes.body.querySelector(`[data-seat="${seat}"] :is(.avatar, .rf-face)`);
  if (face) {
    const r = face.getBoundingClientRect(), list = face.closest('.sk-people, .game-body').getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
    if (!r.width || x < list.left || x > list.right || y < list.top || y > list.bottom) return null;
    return { x: x - frame.left, y: y - frame.top, r: Math.min(r.width, r.height) / 2 };
  }
  const canvas = G.nodes.body.querySelector('.pk-room, .game-body > .decor'), spot = cheers.spots.get(seat);
  if (!canvas || !spot) return null;
  const r = canvas.getBoundingClientRect();
  return { ...spot, x: spot.x + r.left - frame.left, y: spot.y + r.top - frame.top };
}
function layCheers() {
  if (!cheers.live.size || !G.table || !G.shown || !G.nodes) return;
  // Le cadre se vide quand le jeu change d'étape : la couche y revient.
  const box = $('game'), layer = cheers.layer || (cheers.layer = el('div', 'cheers'));
  if (layer.parentNode !== box) box.append(layer);
  const frame = box.getBoundingClientRect(), top = G.nodes.body.getBoundingClientRect().top - frame.top;
  let line = 0;
  for (const [identity, { node }] of cheers.live) {
    const seat = G.table.seats.findIndex((s) => s.identity === identity), spot = seat < 0 ? null : cheerSpot(seat, frame);
    if (node.parentNode !== layer) layer.append(node);
    node.hidden = seat < 0;
    // Sa flamme n'est pas à l'écran : on dit qui réagit, en haut du jeu.
    node.classList.toggle('named', !spot);
    if (!spot) { node.style.cssText = `left:${frame.width / 2}px;top:${top + 25 + 40 * line++}px`; continue; }
    // Une bulle peut mordre un peu sur le bandeau, pour laisser voir le visage.
    const half = clamp(spot.r * 0.62, 15, 30), [dx, dy] = spot.beside ? [spot.r * 0.8 + half * 0.5, -spot.r * 0.75 - half * 0.3] : [0, -spot.r * 1.05 - half * 0.75], edge = half + 3;
    const x = clamp(spot.x + dx, edge, frame.width - edge), y = Math.max(top - 12 + edge, spot.y + dy);
    node.style.cssText = `left:${x}px;top:${y}px;--half:${half}px;--toward:${Math.atan2(spot.y - y, spot.x - x)}rad`;
  }
}

// Les jeux d'un canal : proposer une partie, l'attendre, y jouer. Les mêmes
// tables que dans l'application (`gui/games.rs`, `sketch.rs`, `poker.rs`), avec
// les mêmes proportions. On ne mise des Sparks que depuis l'application.
'use strict';

const G = {
  // Parties ouvertes sur le serveur (`null` : il ne connaît pas les jeux) et celle de mon canal.
  briefs: null, table: null, at: 0, shown: false,
  said: [], raise: { key: '', to: 0 }, words: null, wordsOpen: false, dealt: new Set(), nodes: null, turn: '',
  tool: 'brush', ink: 1, width: 12,
};
// « Poker » reste tel quel : traduit, il deviendrait l'action de poker quelqu'un.
const GAME_NAMES = { Draw: tr('Gribouille'), Poker: 'Poker' };
const GAME_ICONS = { Draw: 'brush', Poker: 'cards' };
const GAME_PITCH = {
  Draw: tr('Chacun dessine un mot à son tour. Les autres le devinent, le plus vite possible.'),
  Poker: tr("Texas hold'em, jusqu'au dernier joueur. Gratuit, ou en misant des Sparks."),
};
const act = (what) => send({ Game: what });
const kindOf = (t) => Object.keys(t.setup)[0];
const setupOf = (t) => t.setup[kindOf(t)];
const stageOf = (t) => (typeof t.stage === 'string' ? t.stage : Object.keys(t.stage)[0]);
const stakeOf = (t) => setupOf(t).stake || 0;
const seatName = (i) => (G.table.seats[i] || {}).name || '';
const hosting = () => !!G.table && G.table.host === S.identity;
const playable = () => !!G.briefs && S.afk.channel !== myChannel();
const gameIn = (id) => (G.briefs || []).find((b) => b.channel === id);
// Un nombre avec ses séparateurs.
const amount = (n) => String(n).replace(/\B(?=(\d{3})+$)/g, '\u202f');

// --- La feuille : des numéros de couleur, un par point ------------------------------------------
// Chaque trait se calcule en nombres entiers, exactement comme dans `sketch.rs` :
// tout le monde voit le même dessin, et un remplissage s'arrête aux mêmes bords.
const SHEET_W = 1200, SHEET_H = 900, MAX_POINTS = 256, PACE = 60;
const SHEET_INKS = [
  0xffffff, 0x141518, 0x6d6f7a, 0xc6c6cf, 0x8a4b2a, 0xe0a070, 0xffd9b8, 0xd9263a, 0xff502b, 0xf2b84b,
  0xffe45c, 0x2f8f4e, 0x7ed069, 0x6db3a4, 0x1f6fd6, 0x7cc4ff, 0x2b2f8f, 0x8a4fd0, 0xf08fc0, 0x7a1f3d,
];
const PEN_WIDTHS = [5, 12, 24, 44, 80];
const cssInk = (i) => '#' + SHEET_INKS[i].toString(16).padStart(6, '0');
class Sheet {
  constructor() {
    this.pixels = new Uint8Array(SHEET_W * SHEET_H);
    this.strokes = [];
    this.blank();
  }
  blank() { this.pixels.fill(0); this.end = null; this.dirty = [0, 0, SHEET_W, SHEET_H]; }
  clear() { this.strokes = []; this.blank(); }
  add(ink) {
    if (ink !== 'Undo' && ink !== 'Clear') { this.paint(ink); this.strokes.push(ink); return; }
    if (ink === 'Clear') this.strokes = [];
    else while (this.strokes.length) { const last = this.strokes.pop(); if (!last.Line || last.Line.start) break; }
    this.blank();
    for (const one of this.strokes) this.paint(one);
  }
  touch(x0, y0, x1, y1) {
    const d = this.dirty;
    this.dirty = d ? [Math.min(d[0], x0), Math.min(d[1], y0), Math.max(d[2], x1), Math.max(d[3], y1)] : [x0, y0, x1, y1];
  }
  paint({ Line, Fill }) {
    if (Fill) { this.end = null; this.fill(Fill.at[0], Fill.at[1], Fill.ink); return; }
    if (Line.start) this.end = null;
    for (const to of Line.points) { this.capsule(this.end || to, to, Line.width, Line.ink); this.end = to; }
  }
  // Tous les points à moins d'une demi-largeur du segment.
  capsule([ax, ay], [bx, by], width, ink) {
    const reach = (width >> 1) + 1, wide = width * width, dx = bx - ax, dy = by - ay, long = dx * dx + dy * dy;
    const x0 = Math.max(0, Math.min(ax, bx) - reach), y0 = Math.max(0, Math.min(ay, by) - reach);
    const x1 = Math.min(SHEET_W, Math.max(ax, bx) + reach + 1), y1 = Math.min(SHEET_H, Math.max(ay, by) + reach + 1);
    for (let y = y0; y < y1; y++) {
      const row = y * SHEET_W, py = y - ay;
      for (let x = x0; x < x1; x++) {
        const px = x - ax, along = px * dx + py * dy;
        let inside;
        if (along <= 0) inside = 4 * (px * px + py * py) <= wide;
        else if (along >= long) { const qx = x - bx, qy = y - by; inside = 4 * (qx * qx + qy * qy) <= wide; }
        else { const off = px * dy - py * dx; inside = 4 * off * off <= wide * long; }
        if (inside) this.pixels[row + x] = ink;
      }
    }
    this.touch(x0, y0, x1, y1);
  }
  // Remplit tout ce qui se touche et a la même couleur.
  fill(x, y, ink) {
    const px = this.pixels, old = px[y * SHEET_W + x];
    if (old === ink) return;
    const todo = [[x, y]];
    while (todo.length) {
      const [sx, sy] = todo.pop(), row = sy * SHEET_W;
      if (px[row + sx] !== old) continue;
      let from = sx, to = sx + 1;
      while (from > 0 && px[row + from - 1] === old) from--;
      while (to < SHEET_W && px[row + to] === old) to++;
      px.fill(ink, row + from, row + to);
      this.touch(from, sy, to, sy + 1);
      for (const next of [sy - 1, sy + 1]) {
        if (next < 0 || next >= SHEET_H) continue;
        let before = false;
        for (let at = from; at < to; at++) {
          const here = px[next * SHEET_W + at] === old;
          if (here && !before) todo.push([at, next]);
          before = here;
        }
      }
    }
  }
  // Repeint ce qui a changé sur le canevas.
  show(canvas) {
    if (!this.dirty) return;
    const [x0, y0, x1, y1] = this.dirty, w = x1 - x0, h = y1 - y0;
    this.dirty = null;
    if (w <= 0 || h <= 0) return;
    const image = new ImageData(w, h), out = new Uint32Array(image.data.buffer);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) out[y * w + x] = SHEET_TINTS[this.pixels[(y + y0) * SHEET_W + x + x0]];
    canvas.getContext('2d').putImageData(image, x0, y0);
  }
}
// Rouge, vert, bleu, opaque, dans l'ordre des octets de l'image.
const SHEET_TINTS = new Uint32Array(new Uint8Array(SHEET_INKS.flatMap((c) => [c >> 16, (c >> 8) & 255, c & 255, 255])).buffer);
const sheet = new Sheet();

// --- Ce que dit le serveur ------------------------------------------------------------------------
function onGames(list) {
  G.briefs = list;
  renderTree(); renderGame();
}
function onInked({ fresh, strokes }) {
  if (fresh) sheet.clear();
  for (const ink of strokes) sheet.add(ink);
  if (G.nodes && G.nodes.canvas) { sheet.show(G.nodes.canvas); G.nodes.hint.hidden = !!sheet.strokes.length; }
}
function noteGuess(line) { G.said.push(line); if (G.said.length > 200) G.said.shift(); renderGuesses(); }
function onSaid(v) {
  if (!G.table) return;
  if (v.Found) { beep('friend'); noteGuess({ found: seatName(v.Found.seat) }); }
  else if (v.Near) noteGuess({ near: v.Near.text });
  else if (v.Guess) { const seat = G.table.seats[v.Guess.seat]; if (seat) noteGuess({ name: seat.name, identity: seat.identity, text: v.Guess.text, secret: v.Guess.secret }); }
}
function onTable(table) {
  const before = G.table;
  G.table = table; G.at = performance.now();
  if (!table) { G.shown = false; G.words = null; G.nodes = null; renderGame(); return; }
  const seated = table.me !== null, now = stageOf(table), then = before ? stageOf(before) : '';
  if (!before || before.id !== table.id) { G.said = []; sheet.clear(); G.nodes = null; G.dealt = new Set(); G.raise = { key: '', to: 0 }; }
  if (!before) { G.shown = seated; if (!seated) beep('share'); }
  if (seated && (!before || before.me === null || (then === 'Waiting' && now !== 'Waiting'))) { G.shown = true; if (phone() && !atHome()) setNav(true); }
  if (now === 'Draw') {
    const d = table.stage.Draw, old = then === 'Draw' ? before.stage.Draw : null;
    if (!old || old.phase !== d.phase || old.artist !== d.artist || old.round !== d.round) {
      if (d.phase === 'Choosing') { sheet.clear(); if (table.me === d.artist) beep('mention'); }
      if (d.phase === 'Reveal') noteGuess({ word: d.word });
    }
  } else if (now === 'Poker') {
    const p = table.stage.Poker, old = then === 'Poker' ? before.stage.Poker.turn : null;
    if (p.turn !== null && p.turn === table.me && old !== p.turn) beep('message');
  } else if (now === 'Over' && (then === 'Draw' || then === 'Poker')) beep('connect');
  renderGame();
}
// La connexion s'arrête, ou reprend sur un serveur qui dira où on en est.
function dropGames() { G.briefs = null; onTable(null); }

// --- Proposer, revenir, quitter ------------------------------------------------------------------
function openGames() {
  if (G.table) { G.shown = true; if (phone()) { showTree(false); setNav(true); } renderGame(); return; }
  modal((card, close) => {
    card.classList.add('game-choice');
    card.append(el('h2', '', tr('À quoi on joue ?')), el('p', 'muted', tr("La partie s'ouvre dans ton canal et tu la gères. Tu règles tout avant de commencer.")));
    const row = el('div', 'game-cards');
    for (const kind of ['Draw', 'Poker']) {
      const b = el('button', 'game-card'); b.type = 'button';
      b.append(gameArt(kind), el('b', '', GAME_NAMES[kind]), el('span', '', GAME_PITCH[kind]));
      b.onclick = () => {
        close();
        act({ Open: kind === 'Draw' ? { Draw: { rounds: 3, seconds: 80, english: LANG === 'en', words: [], only_mine: false } } : { Poker: { stake: 0, seconds: 30, level: 4 } } });
      };
      row.append(b);
    }
    const end = el('div', 'row ending'), no = el('button', '', tr('Annuler')); no.type = 'button'; no.onclick = close;
    end.append(no); card.append(row, end);
  });
}
function hideGame() { G.shown = false; renderGame(); }
// Une question avant ce qui ne se rattrape pas.
function askGame(question, what) {
  dialog(question, (card, done) => { done(tr('Oui'), () => act(what)); });
}

// --- Le cadre : le bandeau, puis la table -----------------------------------------------------------
function renderGame() {
  const t = G.table, on = !!t && G.shown, box = $('game');
  $('btn-game').hidden = !playable();
  $('btn-game').title = t ? tr('Voir la partie') : tr('Jouer à un jeu');
  $('app').classList.toggle('gaming', on);
  box.hidden = !on;
  const banner = $('game-banner');
  banner.hidden = !t || on;
  if (t && !on) {
    const kind = kindOf(t), host = t.seats.find((s) => s.identity === t.host);
    banner.textContent = '';
    const text = t.me === null && stageOf(t) === 'Waiting' ? tr`${host ? host.name : ''} propose une partie : ${GAME_NAMES[kind]}` : tr`Partie en cours : ${GAME_NAMES[kind]}`;
    const b = el('button', '', t.me === null ? tr('Voir la partie') : tr('Revenir au jeu')); b.type = 'button'; b.onclick = openGames;
    banner.append(icon(GAME_ICONS[kind], 20), el('span', 'grow clip', text), b);
  }
  if (!on) { box.textContent = ''; G.nodes = null; return; }
  const stage = stageOf(t);
  if (!G.nodes || G.nodes.stage !== stage || !G.nodes.body.isConnected) {
    box.textContent = '';
    const strip = el('header', 'game-strip'), body = el('div', 'game-body ' + stage.toLowerCase());
    box.append(strip, body);
    G.nodes = { stage, strip, body };
  }
  renderStrip();
  if (stage === 'Waiting') renderWaiting();
  else if (stage === 'Draw') renderSketch();
  else if (stage === 'Poker') renderPoker();
  else renderOver();
}
const timeLeft = () => Math.max(0, G.table.left - (performance.now() - G.at));
function renderStrip() {
  const t = G.table, stage = stageOf(t), { strip } = G.nodes, kind = kindOf(t);
  strip.textContent = '';
  const names = el('div', 'game-names clip');
  names.append(el('b', 'clip', GAME_NAMES[kind]), el('span', 'clip'));
  G.nodes.sub = names.lastChild;
  strip.append(icon(GAME_ICONS[kind], 24, 'accent'), names);
  const word = el('div', 'game-word');
  strip.append(word);
  if (stage === 'Draw' && t.stage.Draw.phase === 'Drawing') {
    // Une case par lettre.
    const shown = [...t.stage.Draw.word];
    word.style.setProperty('--n', shown.reduce((n, c) => n + (c === ' ' ? 0.6 : 1), 0));
    word.setAttribute('aria-label', shown.join(' '));
    for (const c of shown) word.append(el('i', c === ' ' ? 'gap' : c === '_' || /[\p{L}\p{N}]/u.test(c) ? 'letter' : '', c === '_' ? '' : c.toUpperCase()));
  }
  G.nodes.clock = null;
  if (t.total > 0 && stage !== 'Poker') {
    const clock = el('div', 'game-clock');
    clock.innerHTML = '<svg viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="17"/><circle class="k" cx="20" cy="20" r="17" pathLength="100"/></svg><b></b>';
    strip.append(clock); G.nodes.clock = clock;
  }
  const tool = (glyph, tip, fn) => { const b = el('button', 'ghost sq'); b.type = 'button'; b.title = tip; b.setAttribute('aria-label', tip); setIcon(b, glyph, 20); b.onclick = fn; strip.append(b); };
  if (t.me !== null) {
    tool('leave', tr('Quitter la partie'), () => (stage === 'Waiting' ? act('Leave') : askGame(stage === 'Poker' && stakeOf(t) > 0 ? tr('Quitter la partie ? Ta mise sera perdue.') : tr('Quitter la partie ?'), 'Leave')));
  }
  if (hosting() || managesChannel(t.channel)) tool('close', tr('Fermer la partie'), () => askGame(tr('Fermer la partie pour tout le monde ?'), 'Close'));
  tool('minimize', tr('Revoir le lobby, la partie continue'), hideGame);
  tickGame();
}
// Ce qui suit l'horloge, entre deux nouvelles du serveur.
function tickGame() {
  const t = G.table, n = G.nodes;
  if (!t || !n || !G.shown) return;
  const left = timeLeft(), k = t.total ? left / t.total : 0, stage = stageOf(t);
  if (n.clock) {
    const secs = Math.ceil(left / 1000), label = n.clock.lastChild;
    n.clock.querySelector('.k').style.strokeDasharray = `${k * 100} 100`;
    n.clock.classList.toggle('hurry', secs <= 10);
    if (label.textContent !== String(secs)) { label.textContent = secs; if (secs <= 10) pop(n.clock, 1.18, 300); }
  }
  let sub = '';
  if (stage === 'Waiting') sub = tr('On attend les joueurs');
  else if (stage === 'Over') sub = tr('La partie est finie');
  else if (stage === 'Draw') sub = tr`Manche ${t.stage.Draw.round} sur ${setupOf(t).rounds}`;
  else {
    const p = t.stage.Poker, up = Math.max(0, p.raise_in - (performance.now() - G.at)), secs = Math.floor(up / 1000), [small, big] = p.blinds;
    sub = up ? tr`Blindes ${small} / ${big}, elles montent dans ${`${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`}` : tr`Blindes ${small} / ${big}, elles montent au prochain coup`;
    const ring = n.body.querySelector('.pk-ring');
    if (ring) { ring.querySelector('.k').style.strokeDasharray = `${k * 100} 100`; ring.classList.toggle('hurry', k < 0.25); }
  }
  if (n.sub.textContent !== sub) n.sub.textContent = sub;
}
setInterval(() => { if (!document.hidden) tickGame(); }, 200);

// La flamme d'un joueur, avec son humeur et sa voix s'il est là.
function gameFace(i, size, asleep = false) {
  const seat = G.table.seats[i], u = personHere(seat.identity);
  const a = avatar(seat.name, size, seat.identity, asleep ? null : u);
  if (asleep || !seat.here) a.classList.add('away');
  return a;
}

// --- La salle d'attente -------------------------------------------------------------------------
function renderWaiting() {
  const t = G.table, { body } = G.nodes, kind = kindOf(t), stake = stakeOf(t), host = hosting(), most = kind === 'Draw' ? 12 : 8;
  const writing = body.contains(document.activeElement) && document.activeElement.tagName === 'TEXTAREA' ? [document.activeElement.selectionStart, document.activeElement.selectionEnd] : null;
  const scroll = body.scrollTop;
  body.textContent = '';
  const page = el('div', 'game-page');
  page.append(gameArt(kind), el('p', 'muted', GAME_PITCH[kind]), el('h3', '', tr`Joueurs (${t.seats.length} sur ${most})`));
  const chairs = el('div', 'game-chairs');
  t.seats.forEach((seat, i) => {
    const c = el('div', 'game-chair');
    c.append(gameFace(i, 52), el('b', 'clip', seat.name));
    if (seat.identity === t.host) c.append(icon('star', 16, 'gold game-host', tr('Gère la partie')));
    if (stake) c.append(el('span', seat.paid ? 'paid' : 'muted', seat.paid ? tr('Mise déposée') : tr('Sans mise')));
    if (host && seat.identity !== S.identity) {
      const b = el('button', 'ghost sq game-remove'); b.type = 'button'; b.title = tr('Enlever de la partie'); b.setAttribute('aria-label', `${b.title} : ${seat.name}`);
      setIcon(b, 'close', 15); b.onclick = () => act({ Remove: seat.identity }); c.append(b);
    }
    chairs.append(c);
  });
  if (t.seats.length < most) {
    const free = el(t.me === null && !stake ? 'button' : 'div', 'game-chair free');
    if (free.tagName === 'BUTTON') { free.type = 'button'; free.title = tr('Rejoindre la partie'); free.setAttribute('aria-label', free.title); free.onclick = () => act('Join'); }
    free.append(icon('add', 24)); chairs.append(free);
  }
  page.append(chairs);
  const main = (label, on, fn) => { const b = el('button', 'primary big', label); b.type = 'button'; b.disabled = !on; b.onclick = fn; page.append(b); };
  const note = (text) => page.append(el('p', 'muted', text));
  const here = t.seats.filter((s) => s.here), missing = here.filter((s) => !s.paid).length;
  if (stake && (t.me === null || !t.seats[t.me].paid)) note(tr("Cette partie se joue avec des Sparks : la mise se dépose depuis l'application. Ici, tu peux la regarder."));
  else if (t.me === null) { const full = t.seats.length >= most; main(full ? tr('La table est pleine') : tr('Rejoindre la partie'), !full, () => act('Join')); }
  else if (!host) { const boss = t.seats.find((s) => s.identity === t.host); note(tr`${boss ? boss.name : ''} lancera la partie quand tout le monde sera prêt.`); }
  if (host) {
    if (!stake) main(tr('Commencer'), here.length >= 2, () => act('Start'));
    if (here.length < 2) note(tr('Il faut être au moins deux. Tout le canal voit ta partie et peut la rejoindre.'));
    else if (stake && missing) note(tr('On commence quand chacun a déposé sa mise.'));
    page.append(gameSetup(t, kind));
  } else {
    const s = setupOf(t), tags = el('div', 'game-tags');
    const all = kind === 'Draw'
      ? [tr`${s.rounds} manches`, tr`${s.seconds} s par dessin`, s.english ? tr('Mots en anglais') : tr('Mots en français'), t.custom ? tr`${t.custom} mots ajoutés` : '']
      : [stake ? tr`Mise : ${stake} Sparks` : tr('Gratuit'), tr`${s.seconds} s pour jouer`, tr`Blindes toutes les ${s.level} min`];
    for (const text of all) if (text) tags.append(el('span', '', text));
    page.append(tags);
  }
  body.append(page);
  body.scrollTop = scroll;
  if (writing) { const area = body.querySelector('textarea'); if (area) { area.focus(); area.setSelectionRange(...writing); } }
}
function gameSetup(t, kind) {
  const s = setupOf(t), box = el('div', 'game-setup');
  const change = (more) => act({ Setup: { [kind]: { ...s, ...more } } });
  const pills = (label, hint, key, choices) => {
    const row = el('div', 'game-pills'); row.setAttribute('role', 'group'); row.setAttribute('aria-label', label);
    for (const [value, text] of choices) {
      const b = el('button', s[key] === value ? 'on' : '', text); b.type = 'button'; b.setAttribute('aria-pressed', s[key] === value);
      b.onclick = () => change({ [key]: value }); row.append(b);
    }
    box.append(el('b', '', label)); if (hint) box.append(el('span', 'muted small', hint)); box.append(row);
  };
  const secs = (list) => list.map((n) => [n, `${n} s`]);
  if (kind === 'Draw') {
    pills(tr('Manches'), tr('Chacun dessine une fois par manche'), 'rounds', [2, 3, 5, 8].map((n) => [n, String(n)]));
    pills(tr('Temps pour dessiner'), '', 'seconds', secs([60, 80, 120, 180]));
    pills(tr('Langue des mots'), '', 'english', [[false, 'Français'], [true, 'English']]);
    const fold = el('details'), area = el('textarea'); fold.open = G.wordsOpen; fold.ontoggle = () => { G.wordsOpen = fold.open; };
    area.rows = 3; area.placeholder = tr('Séparés par des virgules : raclette, Bob en vacances, le chat de Zoé'); area.setAttribute('aria-label', tr('Ajouter mes mots'));
    area.value = G.words ?? s.words.join(', ');
    area.oninput = () => { G.words = area.value; };
    area.onchange = () => change({ words: area.value.split(/[,;\n]/).map((w) => w.trim()).filter(Boolean).slice(0, 200) });
    const only = el('label', 'check'), tick = el('input'); tick.type = 'checkbox'; tick.checked = s.only_mine; tick.disabled = s.words.length < 10; tick.onchange = () => change({ only_mine: tick.checked });
    only.append(tick, tr("Ne jouer qu'avec mes mots"));
    fold.append(el('summary', '', tr('Ajouter mes mots')), area, only, el('span', 'muted small', tr('À partir de dix mots')));
    box.append(fold);
  } else {
    pills(tr('Temps pour jouer'), '', 'seconds', secs([15, 30, 60]));
    pills(tr('Partie'), tr`Les blindes montent toutes les ${s.level} minutes`, 'level', [[2, tr('Courte')], [4, tr('Normale')], [8, tr('Longue')]]);
  }
  return box;
}

// --- Gribouille ----------------------------------------------------------------------------------
const drawingNow = () => !!G.table && stageOf(G.table) === 'Draw' && G.table.stage.Draw.phase === 'Drawing' && G.table.me === G.table.stage.Draw.artist;
// Du premier au dernier ; à égalité, le même rang.
function ranking() {
  const { seats } = G.table, order = seats.map((_, i) => i).filter((i) => seats[i].here || seats[i].score > 0).sort((a, b) => seats[b].score - seats[a].score), out = [];
  order.forEach((i, n) => { const last = out[n - 1]; out.push([last && seats[last[1]].score === seats[i].score ? last[0] : n + 1, i]); });
  return out;
}
function renderSketch() {
  const t = G.table, d = t.stage.Draw, n = G.nodes, mine = t.me === d.artist, drawing = drawingNow();
  if (!n.canvas) buildSketch();
  // Les joueurs.
  n.people.textContent = '';
  for (const [rank, i] of ranking()) {
    const seat = t.seats[i], found = d.found.includes(i), p = el('div', 'sk-player' + (found ? ' found' : '') + (i === t.me ? ' me' : '')), text = el('div', 'grow clip');
    text.append(el('b', 'clip', seat.name), el('span', '', tr`${seat.score} points`));
    p.title = seat.name; p.append(gameFace(i, 34), text, el('em', '', String(seat.score)));
    if (i === d.artist) p.append(icon('brush', 20, 'accent')); else if (found) p.append(icon('check', 20, 'green')); else if (seat.score > 0) p.append(el('i', '', String(rank)));
    n.people.append(p);
  }
  // Par-dessus la feuille : le choix du mot, l'attente ou la réponse.
  const over = n.over, key = `${d.phase} ${d.round} ${d.artist}`;
  if (n.overKey !== key) {
    n.overKey = key; over.textContent = ''; over.className = 'sk-over'; over.hidden = d.phase === 'Drawing';
    if (d.phase === 'Choosing') {
      over.classList.add('veiled');
      if (mine) {
        over.append(el('h3', '', tr('À toi de dessiner ! Choisis ton mot')));
        d.choices.forEach((word, i) => { const b = el('button', 'sk-choice', word); b.type = 'button'; b.onclick = () => act({ Pick: i }); over.append(b); });
      } else over.append(gameFace(d.artist, 92), el('h3', '', tr`${seatName(d.artist)} choisit un mot`));
    } else if (d.phase === 'Reveal') {
      const card = el('div', 'sk-reveal');
      card.append(el('span', '', tr('Le mot était')), el('b', 'word', d.word));
      if (!d.gains.length) card.append(el('p', '', tr("Personne n'a trouvé.")));
      for (const [i, points] of [...d.gains].sort((a, b) => b[1] - a[1]).slice(0, 6)) {
        const row = el('div'); row.append(gameFace(i, 24), el('b', 'grow clip', seatName(i)), el('em', '', `+${points}`)); card.append(row);
      }
      over.append(card); move(card, [{ opacity: 0, translate: '0 24px' }, { opacity: 1, translate: '0 0' }], 350);
    }
  }
  n.tools.hidden = !drawing;
  n.wrap.classList.toggle('drawing', drawing);
  n.hint.hidden = !drawing || !!sheet.strokes.length;
  if (!drawing) pen.stop();
  if (n.form) {
    const knows = mine || d.found.includes(t.me);
    n.guess.placeholder = knows && d.phase === 'Drawing' ? tr('En secret') : tr('Ta proposition');
    const turn = `${key}`;
    if (G.turn !== turn) { G.turn = turn; if (d.phase === 'Drawing' && !knows && !phone() && (document.activeElement === document.body || n.body.contains(document.activeElement))) n.guess.focus({ preventScroll: true }); }
  }
  laySketch();
  sheet.show(n.canvas);
}
function buildSketch() {
  const n = G.nodes, { body } = n;
  n.people = el('div', 'sk-people'); n.wrap = el('div', 'sk-sheet'); n.canvas = el('canvas'); n.canvas.width = SHEET_W; n.canvas.height = SHEET_H;
  n.canvas.setAttribute('role', 'img'); n.canvas.setAttribute('aria-label', GAME_NAMES.Draw);
  n.hint = el('p', 'sk-hint', tr('Dessine ici, sans lettres ni chiffres')); n.tip = el('i', 'sk-tip'); n.over = el('div', 'sk-over');
  n.wrap.append(n.canvas, n.hint, n.over); body.append(n.people, n.wrap);
  document.querySelector('.sk-tip')?.remove(); n.wrap.append(n.tip);
  n.tools = buildTools(); n.talk = el('div', 'sk-talk'); n.lines = el('div', 'sk-lines'); n.lines.setAttribute('role', 'log'); n.talk.append(n.lines);
  if (G.table.me !== null) {
    n.form = el('form'); n.guess = el('input'); n.guess.maxLength = 60; n.guess.autocomplete = 'off'; n.guess.enterKeyHint = 'send'; n.guess.setAttribute('aria-label', tr('Ta proposition'));
    n.form.append(n.guess); n.talk.append(n.form);
    n.form.onsubmit = (e) => { e.preventDefault(); const text = n.guess.value.trim(); n.guess.value = ''; if (text) act({ Guess: text }); };
    // Le clavier du téléphone prend la place de la barre du bas.
    n.guess.onfocus = () => { clearTimeout(typingTimer); document.documentElement.classList.toggle('typing', phone()); };
    n.guess.onblur = () => { typingTimer = setTimeout(() => document.documentElement.classList.remove('typing'), 250); };
  }
  body.append(n.tools, n.talk);
  sheet.dirty = [0, 0, SHEET_W, SHEET_H];
  watchPen(n.canvas);
  renderGuesses();
}
// Trois colonnes, ou tout empilé : la feuille prend ce qu'elle peut, en gardant ses proportions.
function laySketch() {
  const n = G.nodes, box = n.body, W = box.clientWidth - 28, H = box.clientHeight - 14, wide = W >= 700, gap = 12, put = (node, x, y, w, h) => { node.style.cssText = `left:${x + 14}px;top:${y}px;width:${w}px;height:${h}px`; };
  box.classList.toggle('wide', wide);
  const left = wide ? Math.min(172, W * 0.22) : 0, right = wide ? Math.min(300, Math.max(180, W * 0.2)) : 0, room = W - (wide ? left + right + gap * 2 : 0);
  box.classList.toggle('snug', room < 500);
  n.tools.style.cssText = `left:14px;top:0;width:${room}px`;
  // Le dessinateur, à l'étroit : la feuille d'abord, sans les joueurs ni le champ.
  const tight = !wide && !n.tools.hidden, least = tight ? 62 : 130;
  n.people.hidden = tight; if (n.form) n.form.hidden = tight;
  const tools = n.tools.hidden ? 0 : n.tools.offsetHeight + 8, strip = wide || tight ? 0 : 64;
  const tall = wide ? H - tools : Math.max(120, H - strip - tools - least - gap), w = Math.min(room, tall * 4 / 3), h = w * 0.75, x = wide ? left + gap + (room - w) / 2 : (W - w) / 2;
  put(n.wrap, x, strip, w, h);
  n.tools.style.left = (wide ? left + gap : 0) + 14 + 'px'; n.tools.style.top = strip + h + 8 + 'px';
  if (wide) { put(n.people, 0, 0, x - gap, H); put(n.talk, x + w + gap, 0, W - x - w - gap, H); } else { put(n.people, 0, 0, W, 58); const top = strip + h + tools + gap; put(n.talk, 0, top, W, Math.max(56, H - top)); }
}
function renderGuesses() {
  const n = G.nodes;
  if (!n || !n.lines) return;
  const list = n.lines, low = list.scrollHeight - list.scrollTop - list.clientHeight < 60 || !list.childElementCount;
  list.textContent = '';
  if (!G.said.length) list.append(el('p', 'muted', tr("Les propositions s'affichent ici.")));
  for (const l of G.said) {
    const p = el('p');
    if (l.found !== undefined) { p.className = 'found'; p.textContent = tr`${l.found} a trouvé !`; }
    else if (l.near !== undefined) { p.className = 'near'; p.textContent = tr`« ${l.near} » : tu y es presque !`; }
    else if (l.word !== undefined) { p.className = 'word'; p.textContent = tr`Le mot était : ${l.word}`; }
    else { const who = el('b', '', l.name); who.style.color = nameColor(l.name, lookOf(l.identity)); p.append(who, ' ' + l.text); if (l.secret) p.className = 'secret'; }
    list.append(p);
  }
  if (low) list.scrollTop = list.scrollHeight;
}
function buildTools() {
  const box = el('div', 'sk-tools'), group = (cls) => { const g = el('div', cls); box.append(g); return g; };
  const button = (g, tip, fn, content) => { const b = el('button', 'ghost'); b.type = 'button'; b.title = tip; b.setAttribute('aria-label', tip); b.append(content); b.onclick = () => { fn(); mark(); }; g.append(b); return b; };
  const marks = [], mark = () => { for (const [b, on] of marks) { b.classList.toggle('on', on()); b.setAttribute('aria-pressed', on()); } };
  const pens = group('sk-pens');
  for (const [tool, glyph, tip] of [['brush', 'brush', tr('Pinceau')], ['fill', 'fill', tr('Remplir')]]) marks.push([button(pens, tip, () => { G.tool = tool; }, icon(glyph, 22)), () => G.tool === tool]);
  // Deux rangées de dix couleurs ; la première est la gomme.
  const inks = group('sk-inks');
  SHEET_INKS.forEach((_, i) => { const dot = el('i'); dot.style.background = cssInk(i); marks.push([button(inks, i ? tr('Couleur du pinceau') : tr('Blanc : la gomme'), () => { G.ink = i; }, dot), () => G.ink === i]); });
  const widths = group('sk-widths');
  PEN_WIDTHS.forEach((w, i) => { const dot = el('i'), size = [5, 8, 12, 17, 22][i]; dot.style.width = dot.style.height = size + 'px'; marks.push([button(widths, tr('Épaisseur du trait'), () => { G.width = w; G.tool = 'brush'; }, dot), () => G.width === w]); });
  const undo = group('sk-undo');
  button(undo, tr('Annuler le dernier trait (Ctrl+Z)'), () => pen.put(['Undo']), icon('undo', 22));
  button(undo, tr('Effacer toute la feuille'), () => pen.put(['Clear']), icon('delete', 22));
  mark();
  return box;
}
// Mon trait : dessiné chez moi tout de suite, envoyé par petits morceaux.
const pen = {
  points: [], start: true, down: false, timer: 0,
  cut() {
    clearTimeout(this.timer); this.timer = 0;
    if (!this.points.length) return;
    const points = this.points; this.points = [];
    const start = this.start; this.start = false;
    this.put([{ Line: { start, ink: G.ink, width: G.width, points } }]);
  },
  put(strokes) {
    if (!drawingNow()) return;
    for (const ink of strokes) sheet.add(ink);
    act({ Ink: strokes });
    if (G.nodes && G.nodes.canvas) { sheet.show(G.nodes.canvas); G.nodes.hint.hidden = !!sheet.strokes.length; }
  },
  stop() { this.points = []; this.down = false; clearTimeout(this.timer); this.timer = 0; },
};
function watchPen(canvas) {
  const at = (e) => {
    const r = canvas.getBoundingClientRect(), keep = (v, max) => Math.max(0, Math.min(max - 1, Math.floor(v)));
    return [keep((e.clientX - r.left) / r.width * SHEET_W, SHEET_W), keep((e.clientY - r.top) / r.height * SHEET_H, SHEET_H)];
  };
  canvas.onpointerdown = (e) => {
    if (e.button !== 0 || !e.isPrimary || !drawingNow()) return;
    e.preventDefault();
    if (document.activeElement && document.activeElement !== document.body) document.activeElement.blur();
    if (G.tool === 'fill') { pen.put([{ Fill: { ink: G.ink, at: at(e) } }]); return; }
    canvas.setPointerCapture(e.pointerId);
    pen.down = pen.start = true; pen.points = [at(e)]; pen.cut();
  };
  const tip = G.nodes.tip;
  canvas.onpointermove = (e) => {
    // Le bout du pinceau, à sa taille.
    tip.hidden = e.pointerType === 'touch' || !drawingNow() || G.tool !== 'brush';
    if (!tip.hidden) { const r = canvas.getBoundingClientRect(), size = Math.max(5, G.width * r.width / SHEET_W); tip.style.cssText = `left:${e.clientX - r.left}px;top:${e.clientY - r.top}px;width:${size}px;height:${size}px`; }
    if (!pen.down || !e.isPrimary) return;
    const all = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
    for (const one of all.length ? all : [e]) {
      const p = at(one), last = pen.points[pen.points.length - 1];
      if (!last || last[0] !== p[0] || last[1] !== p[1]) pen.points.push(p);
      if (pen.points.length >= MAX_POINTS) pen.cut();
    }
    if (!pen.timer) pen.timer = setTimeout(() => pen.cut(), PACE);
  };
  canvas.onpointerleave = () => { tip.hidden = true; };
  canvas.onpointerup = canvas.onpointercancel = (e) => { if (e.isPrimary && pen.down) { pen.down = false; pen.cut(); } };
  tip.hidden = true;
}
addEventListener('keydown', (e) => { if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === 'z' && G.shown && drawingNow() && !typing()) { e.preventDefault(); pen.put(['Undo']); } });

// --- Le poker -------------------------------------------------------------------------------------
const HANDS = [tr('Carte haute'), tr('Paire'), tr('Double paire'), tr('Brelan'), tr('Suite'), tr('Couleur'), tr('Full'), tr('Carré'), tr('Quinte flush'), tr('Quinte flush royale')];
const HEIGHTS = LANG === 'en' ? ['2', '3', '4', '5', '6', '7', '8', '9', '10', 'J', 'Q', 'K', 'A'] : ['2', '3', '4', '5', '6', '7', '8', '9', '10', 'V', 'D', 'R', 'A'];
const HIDDEN_CARD = 255;
// Pique, cœur, carreau, trèfle, dans un carré de côté 1.
const SUITS = [
  '<circle cx="-.225" cy=".1" r=".245"/><circle cx=".225" cy=".1" r=".245"/><path d="M-.42-.05 0-.52 .42-.05 0 .16ZM0 .05 .17 .5H-.17Z"/>',
  '<circle cx="-.235" cy="-.17" r=".27"/><circle cx=".235" cy="-.17" r=".27"/><path d="M-.44 0 0-.19 .44 0 0 .5Z"/>',
  '<path d="M0-.52 .39 0 0 .52-.39 0Z"/>',
  '<circle cy="-.26" r=".235"/><circle cx="-.255" cy=".1" r=".235"/><circle cx=".255" cy=".1" r=".235"/><circle r=".14"/><path d="M0 0 .17 .5H-.17Z"/>',
];
const SUIT_NAMES = ['♠', '♥', '♦', '♣'];
function cardSvg(c) {
  if (c === HIDDEN_CARD) return `<rect width="100" height="142" rx="15" fill="#fffaf3"/><rect x="7" y="7" width="86" height="128" rx="10" fill="#ff502b"/><path transform="translate(26 95) scale(.05)" fill="#ffb45c" d="${ICONS.fire}"/>`;
  const ink = c % 4 === 1 || c % 4 === 2 ? '#d9263a' : '#141518', h = HEIGHTS[c >> 2];
  return `<rect width="100" height="142" rx="15" fill="#fffaf3"/><text x="${h.length > 1 ? 34 : 27}" y="45" text-anchor="middle" font-size="44" font-weight="800" fill="${ink}"${h.length > 1 ? ' letter-spacing="-3"' : ''}>${h}</text><g transform="translate(62 95) scale(60)" fill="${ink}">${SUITS[c % 4]}</g>`;
}
const chipSvg = (color) => {
  let marks = '';
  for (let n = 0; n < 6; n++) marks += `<path d="M7 0H9.8" transform="rotate(${n * 60})"/>`;
  return `<circle r="10" cy="1.4" fill="#0004"/><circle r="10" fill="${color}"/><g fill="none" stroke="#fffaf3" stroke-width="2.6">${marks}</g><circle r="6" fill="none" stroke="#fffaf3"/>`;
};
const chip = (size, color = '#ff502b') => { const s = el('span', 'pk-chip'); s.innerHTML = `<svg viewBox="-10 -10 20 21.4" width="${size}" height="${size}" aria-hidden="true">${chipSvg(color)}</svg>`; return s; };
function renderPoker() {
  const t = G.table, v = t.stage.Poker, { body } = G.nodes, me = t.me !== null && v.hands[t.me] ? t.me : null;
  const W = body.clientWidth, H = body.clientHeight, narrow = W < 640;
  // Mes boutons restent en place tant que c'est le même tour : la glissière aussi.
  let felt = body.querySelector('.pk-felt-box');
  if (!felt) { body.textContent = ''; felt = el('div', 'pk-felt-box'); body.append(felt, el('div', 'pk-moves')); }
  felt.textContent = '';
  const foot = me === null ? 16 : narrow ? 128 : 84, hand = me === null ? 46 : 70, sideRoom = narrow ? 52 : 84;
  const place = (node, x, y, cls = '') => { if (cls) node.className += ' ' + cls; node.style.left = x + 'px'; node.style.top = y + 'px'; felt.append(node); return node; };
  const roomH = H - 66 - foot - hand, roomW = W - sideRoom * 2, high = Math.max(150, Math.min(440, roomH)), wide = Math.max(200, Math.min(roomW, high * 2.3));
  const cx = W / 2, cy = 66 + roomH / 2, tight = wide < 420;
  const cloth = place(el('div', 'pk-felt'), cx, cy); cloth.style.width = wide + 'px'; cloth.style.height = high + 'px'; cloth.style.setProperty('--r', high / 2 + 'px'); cloth.style.setProperty('--in', high * 0.09 + 'px');
  const dealt = new Set();
  // Une carte vient du paquet la première fois qu'on la voit.
  const cardAt = (c, x, y, w, lean, lit, key) => {
    const node = el('span', 'pk-card' + (lit ? ' lit' : '')); node.style.width = w + 'px'; node.style.rotate = lean + 'rad';
    node.innerHTML = `<svg viewBox="0 0 100 142">${cardSvg(c)}</svg>`;
    node.setAttribute('role', 'img'); node.setAttribute('aria-label', c === HIDDEN_CARD ? tr('Carte cachée') : HEIGHTS[c >> 2] + ' ' + SUIT_NAMES[c % 4]);
    place(node, x, y);
    const id = `${v.number} ${key}`; dealt.add(id);
    if (!G.dealt.has(id)) move(node, [{ transform: `translate(${cx - x}px, ${cy - high / 2 - y}px)`, opacity: 0.4 }, { transform: 'none', opacity: 1 }], 320);
    return node;
  };
  const stack = (n, x, y, big) => { const s = el('span', 'pk-stack' + (big ? ' big' : '')); s.append(chip(big ? 20 : 15), amount(n)); return place(s, x, y); };
  const dealer = (x, y) => place(el('span', 'pk-dealer', 'D'), x, y);
  const said = (i, x, y) => {
    const h = v.hands[i]; let text = '', cls = '';
    if (h.won > 0) { text = (h.rank !== null && v.best.length ? HANDS[h.rank] + '  ' : '') + '+' + amount(h.won); cls = 'won'; }
    else if (v.over && h.rank !== null && h.status !== 'Folded') text = HANDS[h.rank];
    else if (h.last && h.status !== 'Out' && !v.over) { if (h.last.Raise !== undefined) { text = tr`Relance à ${amount(h.last.Raise)}`; cls = 'raise'; } else text = { Fold: tr('Se couche'), Check: tr('Parole'), Call: tr('Suit') }[h.last]; }
    if (text) place(el('span', 'pk-said ' + cls, text), x, y);
  };
  const ring = () => { const r = el('span', 'pk-ring'); r.innerHTML = '<svg viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="18"/><circle class="k" cx="20" cy="20" r="18" pathLength="100"/></svg>'; return r; };
  // Le tableau et le pot.
  const w = Math.max(30, Math.min(62, wide * 0.105, high * 0.24)), my = cy + high * 0.04;
  for (let n = 0; n < 5; n++) {
    const x = cx + (n - 2) * w * 1.16, c = v.board[n];
    if (c === undefined) { place(el('span', 'pk-empty'), x, my).style.width = w + 'px'; continue; }
    const best = v.over && v.best.includes(c);
    cardAt(c, x, my - (best ? w * 0.14 : 0), w, 0, best, 'b' + n);
  }
  if (v.pot > 0) stack(v.pot, cx, my - w * 0.71 - (tight ? 17 : 27), !tight);
  // Les autres joueurs, autour d'un rectangle arrondi.
  const count = v.hands.length, soft = (z) => Math.sign(z) * Math.abs(z) ** 0.78;
  for (let k = 0; k < count; k++) {
    const i = ((me ?? 0) + k) % count; if (i === me) continue;
    const h = v.hands[i], angle = Math.PI / 2 + Math.PI * 2 * (k + (me === null ? 0.5 : 0)) / count;
    const x = cx + soft(Math.cos(angle)) * (wide / 2 + 12), y = cy + soft(Math.sin(angle)) * (high / 2 + 12), side = x <= cx + 1 ? 1 : -1;
    const out = h.status === 'Folded' || h.status === 'Out', turn = v.turn === i;
    // Éliminé à l'instant : ses cartes restent le temps de voir pourquoi.
    if (!out || (v.over && h.status === 'Out')) {
      const cw = h.cards.length && h.cards[0] !== HIDDEN_CARD ? 36 : 26;
      h.cards.forEach((c, n) => cardAt(c, x + side * (39 + n * cw * 0.62), y - 8, cw, side * (n * 0.16 - 0.04), v.over && h.won > 0 && v.best.includes(c), `${i} ${n}`));
    }
    const seat = place(el('div', 'pk-seat' + (out ? ' out' : '') + (turn ? ' turn' : '')), x, y);
    seat.append(gameFace(i, 50, out || h.away)); if (turn) seat.append(ring());
    const plate = el('div', 'pk-plate' + (tight ? ' tight' : ''));
    plate.append(el('b', 'clip', seatName(i)), el('span', '', h.status === 'Out' ? tr('Éliminé') : h.away ? tr('Absent') : h.status === 'AllIn' ? tr('Tapis') : amount(h.chips)));
    seat.append(plate);
    said(i, x, y - 40);
    if (h.bet > 0 && !v.over) { if (tight && y < cy && Math.abs(x - cx) < 60) stack(h.bet, x + side * 76, y + 45); else if (tight && y < cy) stack(h.bet, x + side * 16, y + 79); else if (tight) stack(h.bet, x + side * 58, y + 26); else stack(h.bet, x + (cx - x) * 0.4, y + (cy - y) * 0.4 + 12); }
    if (v.button === i) { if (tight) dealer(x - side * 25, y - 18); else dealer(x + (cx - x) * 0.2 - side * 24, y + (cy - y) * 0.2 + 22); }
  }
  // Mes deux cartes, en grand, au bord du tapis.
  if (me !== null) {
    const h = v.hands[me], mw = 62, y = cy + high / 2 + 12, gone = h.status === 'Folded' || (h.status === 'Out' && !v.over);
    h.cards.forEach((c, n) => { const s = n * 2 - 1, node = cardAt(c, cx + s * mw * 0.44, y + (gone ? 14 : 0), mw, s * 0.06, v.over && h.won > 0 && v.best.includes(c), `${me} ${n}`); if (gone) node.classList.add('gone'); });
    const seat = place(el('div', 'pk-seat mine'), cx - mw - 46, y + 14); seat.append(gameFace(me, 52, h.away)); if (v.turn === me) seat.append(ring());
    const mineChips = place(el('div', 'pk-chips'), cx + mw + 18, y), line = el('b');
    line.append(chip(18), h.status === 'Out' ? tr('Éliminé') : h.status === 'AllIn' ? tr('Tapis') : amount(h.chips)); mineChips.append(line);
    if (h.rank !== null) mineChips.append(el('span', '', HANDS[h.rank]));
    if (h.bet > 0 && !v.over) stack(h.bet, cx, y - mw * 0.71 - 17); else if (h.won > 0) said(me, cx, y - mw * 0.71 - 22);
    if (v.button === me) dealer(cx - mw - 6, y - 22);
  }
  G.dealt = dealt;
  renderMoves(v, me, narrow);
  tickGame();
}
function renderMoves(v, me, narrow) {
  const box = G.nodes.body.querySelector('.pk-moves'), h = me === null ? null : v.hands[me], mine = me !== null && v.turn === me;
  const [min, max] = v.raise, key = mine && !h.away ? `${v.number} ${v.board.length} ${v.call} ${min} ${narrow}` : '';
  if (key && G.raise.key === key && box.childElementCount) return;
  if (!key || G.raise.key !== key) G.raise = { key, to: min };
  box.textContent = ''; box.className = 'pk-moves' + (narrow ? ' narrow' : ''); box.hidden = me === null;
  if (me === null) return;
  const note = (text) => box.append(el('p', '', text));
  const button = (row, label, cls, what) => { const b = el('button', cls, label); b.type = 'button'; b.onclick = () => act({ Play: typeof what === 'function' ? what() : what }); row.append(b); return b; };
  if (h.status === 'Out') return note(tr('Tu es éliminé. Tu peux regarder la suite.'));
  if (h.away) return void button(box, tr('Je suis de retour'), 'primary', 'Check');
  if (!mine) { if (v.turn !== null) note(tr`C'est à ${seatName(v.turn)} de jouer`); else if (h.status === 'Folded') note(tr("Tu t'es couché.")); return; }
  const row = el('div', 'pk-buttons');
  button(row, tr('Se coucher'), '', 'Fold');
  button(row, !v.call ? tr('Parole') : v.call >= h.chips ? tr`Suivre à tapis : ${amount(v.call)}` : tr`Suivre ${amount(v.call)}`, 'primary', v.call ? 'Call' : 'Check');
  if (max > 0) {
    const more = button(row, '', '', () => ({ Raise: G.raise.to })), pick = el('div', 'pk-raise'), slider = el('input'), step = Math.max(1, v.blinds[1]);
    slider.type = 'range'; slider.min = min; slider.max = max; slider.step = 1; slider.setAttribute('aria-label', tr('Relance'));
    const quick = [[tr('Pot'), v.pot + v.call * 2 + h.bet], [tr('Tapis'), max]].map(([label, to]) => { const b = el('button', '', label), at = Math.max(min, Math.min(max, to)); b.type = 'button'; b.onclick = () => set(at); return [b, at]; });
    const set = (to) => {
      G.raise.to = to; slider.value = to;
      more.textContent = to === max ? tr('Tapis') : v.call === 0 && h.bet === 0 ? tr`Miser ${amount(to)}` : tr`Relancer à ${amount(to)}`;
      for (const [b, at] of quick) b.classList.toggle('on', at === to);
    };
    slider.oninput = () => { const to = +slider.value; set(to >= max ? max : Math.max(min, Math.min(max, Math.floor(to / step) * step))); };
    pick.append(slider, ...quick.map(([b]) => b)); set(min);
    if (narrow) box.append(pick, row); else { row.append(pick); box.append(row); }
  } else box.append(row);
}

// --- La fin ------------------------------------------------------------------------------------------
function renderOver() {
  const t = G.table, { body } = G.nodes, order = t.stage.Over, kind = kindOf(t), pot = stakeOf(t) * t.seats.filter((s) => s.paid).length;
  const first = !body.childElementCount;
  body.textContent = '';
  if (!order.length) return;
  body.append(el('h2', '', order[0] === t.me ? tr('Tu gagnes la partie !') : tr`${seatName(order[0])} gagne la partie !`));
  if (pot) body.append(el('p', 'pot', tr`Pot : ${pot} Sparks`));
  const steps = el('div', 'podium');
  for (const place of [1, 0, 2]) {
    const i = order[place]; if (i === undefined) { steps.append(el('div')); continue; }
    const one = el('div', 'podium-one p' + (place + 1)), step = el('div', 'podium-step');
    step.append(el('b', '', String(place + 1))); if (kind === 'Draw') step.append(el('span', '', tr`${t.seats[i].score} points`));
    one.append(gameFace(i, [88, 68, 60][place]), el('strong', 'clip', seatName(i)), step); steps.append(one);
    if (first) { const run = step.animate && !still() && step.animate([{ height: '0px' }, {}], { duration: 540, delay: 130 * (2 - place), easing: GLIDE, fill: 'backwards' }); if (run) run.onfinish = () => run.cancel(); }
  }
  body.append(steps);
  if (order.length > 3) body.append(el('p', 'rest', order.slice(3).map((i, n) => `${n + 4}. ${seatName(i)}${kind === 'Draw' ? ` (${t.seats[i].score})` : ''}`).join('   ')));
  if (hosting()) { const b = el('button', 'primary big with-icon', ''); b.type = 'button'; b.append(icon('refresh', 20), tr('Rejouer')); b.onclick = () => act('Again'); body.append(b); }
  else body.append(el('p', '', tr('Le gérant de la partie peut en relancer une.')));
}

// --- Le dessin de chaque jeu ---------------------------------------------------------------------
function gameArt(kind) {
  const box = el('div', 'game-art ' + kind.toLowerCase());
  if (kind === 'Poker') {
    const card = (x, y, turn, c) => `<g transform="translate(${x} ${y}) rotate(${turn}) scale(.58) translate(-50 -71)">${cardSvg(c)}</g>`, chipAt = (x, y, color) => `<g transform="translate(${x} ${y}) scale(1.3)">${chipSvg(color)}</g>`;
    box.innerHTML = `<svg viewBox="-150 -75 300 150" aria-hidden="true"><rect x="-240" y="-55" width="480" height="230" rx="115" fill="none" stroke="#2f7863" stroke-width="2"/>${card(-44, 16, -14, 48)}${card(0, 6, 0, 49)}${card(44, 16, 14, 47)}${chipAt(-104, 44, '#ff502b')}${chipAt(-88, 56, '#f2b84b')}${chipAt(102, 48, '#7cc4ff')}</svg>`;
  } else {
    const stroke = (d, color, w = 5) => `<path d="${d}" fill="none" stroke="${color}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
    box.innerHTML = `<svg viewBox="-150 -75 300 150" aria-hidden="true"><rect x="-90" y="-53" width="190" height="118" rx="12" fill="#c98f2a"/><rect x="-95" y="-59" width="190" height="118" rx="12" fill="#fff"/><path transform="translate(-34 45) scale(.071)" fill="#ffb45c" d="${ICONS.fire}"/>${stroke('M0-52C8-34 34-18 35 10 36 32 20 42 0 42S-36 32-35 10C-34-18-8-34 0-52Z', '#ff502b')}${stroke('M-11 6V13M11 6V13', '#141518')}${stroke('M-8 24 0 29 8 24', '#141518', 4)}${stroke('M-78 40-66 34-56 42-44 35', '#1f6fd6')}${stroke('M52-34 62-44 72-34 82-44', '#2f8f4e')}</svg>`;
  }
  return box;
}

setIcon($('btn-game'), 'gamepad', 22);
$('btn-game').onclick = openGames;
new ResizeObserver(() => { if (!G.table || !G.shown || !G.nodes) return; const s = G.nodes.stage; if (s === 'Draw') laySketch(); else if (s === 'Poker') renderPoker(); }).observe($('game'));

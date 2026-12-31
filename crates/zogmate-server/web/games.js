// Les jeux d'un canal : proposer une partie, l'attendre, y jouer. Les mêmes
// tables que dans l'application (`gui/games.rs`, `sketch.rs`, `poker.rs`, `refuge.rs`, `wolves.rs`), avec
// les mêmes proportions. On ne mise des Sparks que depuis l'application.
'use strict';

const G = {
  // Parties ouvertes sur le serveur (`null` : il ne connaît pas les jeux) et celle de mon canal.
  briefs: null, table: null, at: 0, shown: false,
  said: [], raise: { key: '', to: 0 }, words: null, length: null, wordsOpen: false, nodes: null, turn: '',
  tool: 'brush', ink: 1, width: 12,
  // Le reste d'une table de poker (recaves, cashgame), et l'historique des mains.
  felt: null, hands: [], history: false,
  // La salle de ce poker : le serveur la dit juste avant sa table (protocole 49).
  room: 0,
  // Places payées de ce tournoi, dites elles aussi juste avant (protocole 50).
  winners: 1,
  // La mise d'un jeu hors poker, et ses gagnants une fois la partie finie (protocole 52).
  bet: { stake: 0, winners: null },
  // Mon coup de poker choisi d'avance, et s'il faut confirmer que je me couche.
  pre: null, confirm: false,
  // La pause et son vote, leur arrivée, et l'état d'avant tant que la table n'a pas suivi.
  recess: null, recessAt: 0, recessOld: null,
  // Les spectateurs assis, dans l'ordre d'arrivée.
  stands: [], bench: [],
  // Cette table est celle d'un autre canal, que je regarde sans y être ; et celle que j'ai demandé à voir.
  far: false, asked: null,
};
// « Poker » reste tel quel : traduit, il deviendrait l'action de poker quelqu'un.
const GAME_NAMES = { Draw: tr('Gribouille'), Poker: 'Poker', Refuge: tr('Qui a soufflé ?'), Wolves: tr('Loup-garou') };
const GAME_ICONS = { Draw: 'brush', Poker: 'cards', Refuge: 'moon', Wolves: 'paw' };
const GAME_PITCH = {
  Draw: tr('Chacun dessine un mot à son tour. Les autres le devinent, le plus vite possible.'),
  Poker: tr("Texas hold'em, en tournoi ou en cashgame. Gratuit, ou en misant des Sparks."),
  Refuge: tr('Un Souffleur se cache parmi les flammes et les éteint, une à une : démasquez-le.'),
  Wolves: tr("La nuit, les Loups-garous dévorent quelqu'un. Le jour, le village débat et vote."),
};
const GAME_STARTS = {
  Draw: { rounds: 3, seconds: 80, english: LANG === 'en', words: [], only_mine: false },
  Poker: { stake: 0, seconds: 30, level: 4 },
  Refuge: { blowers: 0, chores: 0, talk: 90, breath: 0, voices: 'Near', reveal: true },
  Wolves: { wolves: 0, seer: true, witch: true, hunter: true, cupid: true, girl: true, mayor: true, reveal: true, talk: 120 },
};
const GAME_LEAST = { Draw: 2, Poker: 2, Refuge: 4, Wolves: 5 }, GAME_MOST = { Draw: 12, Poker: 8, Refuge: 12, Wolves: 18 };
const act = (what) => send({ Game: what });
const kindOf = (t) => Object.keys(t.setup)[0];
const setupOf = (t) => t.setup[kindOf(t)];
const stageOf = (t) => (typeof t.stage === 'string' ? t.stage : Object.keys(t.stage)[0]);
const stakeOf = (t) => (kindOf(t) === 'Poker' ? setupOf(t).stake : G.bet.stake) || 0;
const inCash = () => !!G.felt && G.felt.house.cash > 0;
// Mises déposées pour ce tournoi, recaves comprises.
const entriesOf = (t) => t.seats.reduce((n, s, i) => n + (s.paid ? Math.max(1, (G.felt && G.felt.entries[i]) || 1) : 0), 0);
// Le partage du pot selon les places payées, comme `PRIZES` et `prizes` dans `zogmate-proto`.
const PRIZES = [[100], [65, 35], [50, 30, 20], [40, 30, 20, 10]];
const splitText = (places) => `${PRIZES[places - 1].join(' / ')} %`;
const winnersLabel = (n) => (n > 1 ? tr`Les ${n} premiers` : tr('Le 1er'));
function prizesOf(t) {
  const pot = stakeOf(t) * entriesOf(t);
  if (!pot) return [];
  const paid = t.seats.filter((s) => s.paid).length, places = Math.max(1, Math.min(G.winners, paid - 1, PRIZES.length));
  const won = PRIZES[places - 1].map((part) => Math.floor(pot * part / 100));
  won[0] += pot - won.reduce((sum, n) => sum + n, 0);
  return won;
}
// Ce que gagne chacun, par place à la table : le classement au poker, sinon des parts égales comme `even` dans `zogmate-proto`.
function gainsOf(t, order = []) {
  if (kindOf(t) === 'Poker') return new Map(prizesOf(t).map((n, place) => [order[place], n]));
  const pot = stakeOf(t) * entriesOf(t), names = G.bet.winners || [], n = names.length;
  return new Map(names.map((id, k) => [t.seats.findIndex((s) => s.identity === id), Math.floor(pot / n) + (k < pot % n ? 1 : 0)]));
}
// Ce que devient le pot, à la fin.
function potText(t) {
  const pot = stakeOf(t) * entriesOf(t);
  if (!pot) return '';
  return kindOf(t) !== 'Poker' && G.bet.winners && !G.bet.winners.length ? tr('Chacun retrouve sa mise.') : tr`Pot : ${pot} Sparks`;
}
// Les jetons d'une place, avec ceux qui arrivent.
const stackOf = (t, i) => (stageOf(t) === 'Poker' ? t.stage.Poker.hands[i].chips : 0) + (G.felt ? G.felt.coming[i] || 0 : 0);
const seatName = (i) => (G.table.seats[i] || {}).name || '';
const hosting = () => !!G.table && !G.far && G.table.host === S.identity;
const playable = () => !!G.briefs && S.afk.channel !== myChannel();
const gameIn = (id) => (G.briefs || []).find((b) => b.channel === id);
// Regarder d'ici la partie d'un autre canal (protocole 46) : comme un partage d'écran, il faut pouvoir y entrer.
const mayWatchGame = (id) => S.protocol >= 46 && id !== myChannel() && !!gameIn(id) && mayWatch(id);
function showGame() { G.shown = true; if (phone()) { showTree(false); setNav(true); } renderGame(); }
function watchGame(id) {
  if (G.far && G.table && G.table.channel === id) return showGame();
  if (G.table && G.table.me !== null) return toast(tr("Quitte d'abord ta partie."), { error: true, go: openGames });
  G.asked = id; send({ WatchGame: id });
}
function unwatchGame() { G.asked = null; send({ WatchGame: null }); hideGame(); }
// Un nombre avec ses séparateurs.
const amount = (n) => String(n).replace(/\B(?=(\d{3})+$)/g, '\u202f');

// Durée d'un tour de Gribouille, écrite à la main puis affichée : comme `read_turn` et
// `turn_label` dans `zogmate-proto`.
const TURN = [10, 900];
function readTurn(text) {
  let total = 0, rest = text.trim().toLowerCase().replaceAll(',', '.');
  while (rest) {
    const m = /^([\d.]+)\s*(\D*)/.exec(rest);
    if (!m || !Number.isFinite(Number(m[1]))) return null;
    const unit = m[2].trim().replace(/\.+$/, '');
    if (/^(m|mn|mins?|minutes?|:)$/.test(unit)) total += m[1] * 60;
    else if (/^(|s|secs?|secondes?|seconds?)$/.test(unit)) total += Number(m[1]);
    else return null;
    rest = rest.slice(m[0].length);
  }
  return total > 0 ? Math.max(TURN[0], Math.min(TURN[1], Math.round(total))) : null;
}
const turnLabel = (n) => (n < 120 ? `${n} s` : `${Math.floor(n / 60)} min${n % 60 ? ` ${String(n % 60).padStart(2, '0')}` : ''}`);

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
  if (v.Found) { gameNews('gamefound', v.Found.seat === G.table.me ? 'trouve_moi' : 'trouve'); alertGame('gamefound', tr`${seatName(v.Found.seat)} a trouvé le mot`); noteGuess({ found: seatName(v.Found.seat) }); }
  else if (v.Near) { gameEffect('presque'); noteGuess({ near: v.Near.text }); }
  else if (v.Guess) { const seat = G.table.seats[v.Guess.seat]; if (seat) noteGuess({ name: seat.name, identity: seat.identity, text: v.Guess.text, secret: v.Guess.secret }); }
}
// Inutile quand la partie est sous les yeux.
function alertGame(kind, text) { if (!G.shown && !G.far) alertOf(kind, '', text, { go: openGames }); }
const hostName = (t) => (t.seats.find((s) => s.identity === t.host) || { name: '' }).name;
function onTable(table, felt = null) {
  let before = G.table, chosen = null;
  const feltBefore = G.felt, wasFar = G.far;
  G.far = !!table && table.channel !== myChannel();
  G.felt = felt; if (!table) { G.room = 0; G.winners = 1; G.bet = { stake: 0, winners: null }; }
  G.table = table; G.at = performance.now();
  // Une nouvelle partie part d'une carte vide.
  if (table && before && stageOf(before) === 'Refuge' && stageOf(table) !== 'Refuge') forgetNight();
  // La table d'un autre canal : rien ne continue de l'une à l'autre.
  if (table && before && before.channel !== table.channel) { before = null; G.shown = false; }
  if (!table) { dropAlerts((d) => d.alert.startsWith('game')); G.recess = G.recessOld = null; G.stands = []; G.bench = []; G.pre = null; G.confirm = false; G.shown = false; G.words = G.length = null; G.nodes = null; renderGame(); return; }
  const seated = table.me !== null, now = stageOf(table), then = before ? stageOf(before) : '';
  const game = GAME_NAMES[kindOf(table)];
  let news = null;
  if (!before || before.id !== table.id) { G.said = []; sheet.clear(); forgetNight(); forgetVillage(); G.nodes = null; G.raise = { key: '', to: 0 }; G.hands = []; G.pre = null; G.confirm = false; }
  if (!before) {
    const asked = G.asked === table.channel; G.asked = null;
    G.shown = seated || asked;
    if (asked && phone()) { showTree(false); setNav(true); }
    // Revenu de la partie d'un autre canal, le bandeau suffit.
    if (!seated && !G.far && !wasFar) { beep('gamenew'); news = ['gamenew', now === 'Waiting' ? tr`${hostName(table)} propose une partie : ${game}` : tr`Partie en cours : ${game}`]; }
  }
  if (seated && (!before || before.me === null || (then === 'Waiting' && now !== 'Waiting'))) { G.shown = true; if (phone() && !atHome()) setNav(true); }
  let call = ''; // ce qui m'appelle : une notification, ou le bruitage du jeu à sa place
  if (now === 'Draw') {
    const d = table.stage.Draw, old = then === 'Draw' ? before.stage.Draw : null;
    if (!old || old.phase !== d.phase || old.artist !== d.artist || old.round !== d.round) {
      if (d.phase === 'Choosing') { sheet.clear(); if (table.me === d.artist) { call = 'gamedraw'; news = ['gamedraw', tr`${game} : à toi de dessiner`]; } }
      if (d.phase === 'Reveal') noteGuess({ word: d.word });
    }
  } else if (now === 'Poker') {
    const p = table.stage.Poker, old = then === 'Poker' ? before.stage.Poker.turn : null;
    noteHand(then === 'Poker' ? before.stage.Poker : null, p);
    if (p.turn !== null && p.turn === table.me && old !== p.turn) { call = 'gameturn'; news = ['gameturn', tr`${game} : à toi de jouer`]; }
    const me = table.me !== null && p.hands[table.me] ? table.me : null;
    if (me === null || p.turn !== me) { G.confirm = false; if (G.pre && (me === null || !preStands(G.pre, p, me))) G.pre = null; }
    else if (G.pre && !paused()) {
      const does = settlePre(G.pre, p, me); G.pre = null;
      if (does === 'Confirm') { G.confirm = true; news = ['gameturn', tr('Poker : parole est gratuite, te coucher quand même ?')]; }
      // Rien à me demander : ça ne sonne pas.
      else if (does) { chosen = does; call = ''; news = null; }
    }
  } else if (now === 'Refuge') {
    const v = table.stage.Refuge;
    call = refugeNews(table.stage.Refuge, then === 'Refuge' ? before.stage.Refuge : null, table.me);
    if (call && (v.phase === 'Roles' || v.phase === 'Meeting')) news = ['gameturn', refugeState(v)];
    if (call && v.phase === 'Over') news = ['gameover', tr`Partie terminée : ${game}`];
  } else if (now === 'Wolves') {
    const v = table.stage.Wolves;
    call = wolvesNews(v, then === 'Wolves' ? before.stage.Wolves : null);
    if (call === 'gameturn' && seated) news = ['gameturn', v.phase === 'Roles' ? wolvesState(v) : tr`${game} : à toi de jouer`];
    if (call === 'gameover') news = ['gameover', tr`Partie terminée : ${game}`];
  } else if (now === 'Over' && (then === 'Draw' || then === 'Poker')) { call = 'gameover'; news = ['gameover', tr`Partie terminée : ${game}`]; }
  const cues = before && before.id === table.id ? heardBetween(before, feltBefore, table, felt).filter((c) => !chosen || c !== 'a_toi') : [];
  if (chosen) act({ Play: chosen });
  if (call && (!G.far || G.shown)) gameCall(call, cues.length > 0);
  gameEffect(...cues);
  // Mon tour est passé, ou la partie a commencé : on ne l'annonce plus.
  const turn = (now === 'Refuge' && seated && ['Roles', 'Meeting'].includes(table.stage.Refuge.phase)) || (now === 'Wolves' && table.stage.Wolves.may) || now === 'Poker' && table.stage.Poker.turn !== null && table.stage.Poker.turn === table.me;
  const draw = now === 'Draw' && table.stage.Draw.phase === 'Choosing' && table.stage.Draw.artist === table.me;
  dropAlerts(({ alert, who }) => who !== 'pause' && ((alert === 'gamenew' && (seated || now !== 'Waiting')) || (alert === 'gameturn' && !turn) || (alert === 'gamedraw' && !draw)));
  if (news) alertGame(...news);
  tellRecess();
  renderGame();
}
// La connexion s'arrête, ou reprend sur un serveur qui dira où on en est.
function dropGames() { G.briefs = null; onTable(null); }

// --- Proposer, revenir, quitter ------------------------------------------------------------------
function openGames() {
  // Le bouton parle de mon canal.
  if (G.far) { unwatchGame(); if (gameIn(myChannel())) { G.asked = myChannel(); return; } }
  else if (G.table) return showGame();
  modal((card, close) => {
    card.classList.add('game-choice');
    card.append(el('h2', '', tr('À quoi on joue ?')), el('p', 'muted', tr("La partie s'ouvre dans ton canal et tu la gères. Tu règles tout avant de commencer.")));
    const row = el('div', 'game-cards');
    // Le refuge est venu avec le protocole 35, le village avec le 43.
    for (const kind of ['Draw', 'Poker', ...(S.protocol >= 35 ? ['Refuge'] : []), ...(S.protocol >= 43 ? ['Wolves'] : [])]) {
      const b = el('button', 'game-card'); b.type = 'button'; b.dataset.game = kind;
      b.append(gameArt(kind), el('b', '', GAME_NAMES[kind]), el('span', '', GAME_PITCH[kind]));
      b.onclick = () => { close(); act({ Open: { [kind]: GAME_STARTS[kind] } }); };
      row.append(b);
    }
    const end = el('div', 'row ending'), no = el('button', '', tr('Annuler')); no.type = 'button'; no.onclick = close;
    end.append(no); card.append(row, end);
  });
}
function hideGame() { G.shown = false; renderGame(); }
// Une question avant ce qui ne se rattrape pas.
function askGame(question, what) {
  dialog(question, (card, done) => { card.dataset.game = kindOf(G.table); done(tr('Oui'), () => act(what)); });
}

// --- Le cadre : le bandeau, puis la table -----------------------------------------------------------
function renderGame() {
  const t = G.table, on = !!t && G.shown, box = $('game');
  $('btn-game').hidden = !playable();
  $('btn-game').title = t && !G.far ? tr('Voir la partie') : tr('Jouer à un jeu');
  $('app').classList.toggle('gaming', on);
  box.hidden = !on;
  renderCentre(); layCheers();
  const banner = $('game-banner');
  banner.hidden = !t || on;
  if (t && !on) {
    const kind = kindOf(t), host = t.seats.find((s) => s.identity === t.host);
    banner.textContent = '';
    const text = G.far ? tr`Tu regardes ${GAME_NAMES[kind]} dans ${channelName(t.channel)}` : t.me === null && stageOf(t) === 'Waiting' ? tr`${host ? host.name : ''} propose une partie : ${GAME_NAMES[kind]}` : tr`Partie en cours : ${GAME_NAMES[kind]}`;
    const b = el('button', '', t.me === null ? tr('Voir la partie') : tr('Revenir au jeu')); b.type = 'button'; b.onclick = showGame;
    banner.append(icon(GAME_ICONS[kind], 20), el('span', 'grow clip', text), b);
  }
  if (!on) { box.textContent = ''; G.nodes = null; return; }
  box.dataset.game = kindOf(t);
  const stage = stageOf(t);
  if (!G.nodes || G.nodes.stage !== stage || !G.nodes.body.isConnected) {
    box.textContent = '';
    const strip = el('header', 'game-strip'), body = el('div', 'game-body ' + stage.toLowerCase());
    box.append(strip, body);
    G.nodes = { stage, strip, body };
  }
  renderStrip();
  renderRecess();
  renderDrill();
  if (stage !== 'Waiting') renderStands();
  if (stage === 'Waiting') renderWaiting();
  else if (stage === 'Draw') renderSketch();
  else if (stage === 'Poker') renderPoker();
  else if (stage === 'Refuge') renderRefuge();
  else if (stage === 'Wolves') renderWolves();
  else renderOver();
}
// Millisecondes depuis cette vue de la table. Rien ne passe pendant une pause.
const tableAge = () => (paused() ? 0 : performance.now() - G.at);
const timeLeft = () => Math.max(0, G.table.left - tableAge());
function renderStrip() {
  const t = G.table, stage = stageOf(t), { strip } = G.nodes, kind = kindOf(t);
  strip.textContent = '';
  const names = el('div', 'game-names clip');
  names.append(el('b', 'clip', G.far ? `${GAME_NAMES[kind]} · ${channelName(t.channel)}` : GAME_NAMES[kind]), el('span', 'clip'));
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
  if (t.me !== null && mayHere(R.REACT) && mayCheer(t)) strip.append(cheerButton());
  const tool = (glyph, tip, fn) => { const b = el('button', 'ghost sq'); b.type = 'button'; b.title = tip; b.setAttribute('aria-label', tip); setIcon(b, glyph, 20); b.onclick = fn; strip.append(b); };
  if (mayPause() && !paused()) {
    tool('pause', hosting() ? tr('Mettre la partie en pause') : tr('Proposer une pause aux joueurs'), () => act({ Pause: true }));
    // Un vote à la fois ; le gérant, lui, peut trancher.
    strip.lastChild.disabled = !hosting() && !!G.recess.ballot;
  }
  if (t.me !== null) {
    tool('leave', tr('Quitter la partie'), () => (stage === 'Waiting' || ((stage === 'Refuge' || stage === 'Wolves') && t.stage[stage].phase === 'Over') ? act('Leave') : askGame(inCash() ? tr('Quitter la table ? Tu repars avec tes jetons, ce coup-ci est abandonné.') : stage !== 'Over' && stakeOf(t) > 0 ? tr('Quitter la partie ? Ta mise sera perdue.') : tr('Quitter la partie ?'), 'Leave')));
  }
  if (!G.far && mayDrill()) { tool('tool', tr('Mode test'), () => { G.drill = !G.drill; renderGame(); }); strip.lastChild.setAttribute('aria-pressed', !!G.drill); }
  if (G.far) tool('join', tr('Entrer dans le canal'), () => joinGameChannel());
  // À l'étroit, le son rejoint les options : le nom du jeu garde sa place.
  const tight = kind === 'Poker' && strip.clientWidth < 600;
  if (kind === 'Poker') { tool('info', tr('Règles de la partie'), pokerRules); tool('recent', tr('Historique des mains'), () => { G.history = !G.history; renderHands(); }); tool('tune', tr('Options du poker'), (e) => openMenu(e, (m) => { if (tight) m.node(gameVolumeRow()); m.node(nudgeMenu()); })); }
  if (!tight) tool(gameVolume() > 0 ? 'volume' : 'volumeOff', tr('Son du jeu'), (e) => openMenu(e, (m) => m.node(gameVolumeRow())));
  tool('minimize', tr('Revoir le lobby, la partie continue'), hideGame);
  // La croix tout à droite, réduire juste avant, comme sur une fenêtre.
  if (G.far) tool('close', tr('Arrêter de regarder'), unwatchGame);
  else if (hosting() || managesChannel(t.channel)) tool('close', tr('Fermer la partie'), () => askGame(kind !== 'Poker' && stakeOf(t) > 0 && stage !== 'Waiting' && !G.bet.winners ? tr('Fermer la partie pour tout le monde ? Chacun retrouvera sa mise.') : tr('Fermer la partie pour tout le monde ?'), 'Close'));
  tickGame();
}
const joinGameChannel = () => { const c = S.channels.get(G.table.channel); if (c) joinChannel(c); };
// Le son du jeu : l'icône le coupe ou le remet, le curseur règle son volume.
function gameVolumeRow() {
  const row = el('div', 'slider'), mute = el('button', 'ghost sq'), vol = el('input'), shown = el('span', 'muted small');
  const draw = () => {
    const now = gameVolume(), tip = now > 0 ? tr('Couper le son du jeu') : tr('Remettre le son du jeu');
    vol.value = now; shown.textContent = now + ' %';
    setIcon(mute, now > 0 ? 'volume' : 'volumeOff', 18);
    mute.classList.toggle('off', now === 0); mute.title = tip; mute.setAttribute('aria-label', tip);
    renderStrip();
  };
  mute.type = 'button'; vol.type = 'range'; vol.min = 0; vol.max = 100;
  vol.title = tr('Volume du jeu, pour toi seulement'); vol.setAttribute('aria-label', tr('Volume du jeu, pour toi seulement'));
  vol.oninput = () => { setGameVolume(+vol.value); draw(); };
  // Réglé : on fait entendre ce que ça donne.
  vol.onchange = () => gameEffect('rejoint');
  mute.onclick = (e) => { e.stopPropagation(); setGameVolume(gameVolume() > 0 ? 0 : Math.max(20, S.settings.gameVolume ?? 100)); draw(); gameEffect('rejoint'); };
  draw();
  row.append(mute, vol, shown);
  return row;
}
// Ce qui suit l'horloge, entre deux nouvelles du serveur.
function tickGame() {
  const t = G.table, n = G.nodes;
  if (!t || !n || !G.shown) return;
  const left = timeLeft(), k = t.total ? left / t.total : 0, stage = stageOf(t);
  const secs = Math.ceil(left / 1000);
  if (n.clock) {
    const label = n.clock.lastChild;
    n.clock.querySelector('.k').style.strokeDasharray = `${k * 100} 100`;
    n.clock.classList.toggle('hurry', secs <= 10);
    if (label.textContent !== String(secs)) { label.textContent = secs; if (secs <= 10) pop(n.clock, 1.18, 300); }
  }
  let sub = '';
  if (stage === 'Waiting') sub = tr('On attend les joueurs');
  else if (stage === 'Over') sub = tr('La partie est finie');
  else if (stage === 'Draw') sub = tr`Manche ${t.stage.Draw.round} sur ${setupOf(t).rounds}`;
  else if (stage === 'Refuge') sub = refugeState(t.stage.Refuge);
  else if (stage === 'Wolves') sub = wolvesState(t.stage.Wolves);
  else {
    const p = t.stage.Poker, up = Math.max(0, p.raise_in - tableAge()), secs = Math.floor(up / 1000), [small, big] = p.blinds;
    sub = inCash() ? tr`Cashgame, blindes ${small} / ${big}` : up ? tr`Blindes ${small} / ${big}, elles montent dans ${`${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`}` : tr`Blindes ${small} / ${big}, elles montent au prochain coup`;
  }
  if (n.sub.textContent !== sub) n.sub.textContent = sub;
  tickRecess();
}
// L'horloge s'entend. Celle du poker s'entend même quand on regarde ailleurs : c'est là
// qu'on oublie de jouer.
function tickTimer() {
  const t = G.table;
  if (!t || paused()) return;
  const secs = Math.ceil(timeLeft() / 1000), before = G.ticked;
  if (secs === before) return;
  G.ticked = secs;
  const name = timerSound(t, before, secs);
  if (name && (stageOf(t) === 'Poker' || (G.shown && !document.hidden))) playEffects(kindOf(t), [name]);
}
setInterval(() => { tickTimer(); nudgeTick(); if (!document.hidden) tickGame(); }, 200);

// --- La pause -------------------------------------------------------------------------------------
// Comme dans l'application (`gui/recess.rs`) : le gérant décide, un autre joueur propose et on vote.
// Le serveur envoie `Recess` juste avant chaque table, s'il connaît la pause (protocole 39).
const paused = () => !!G.recess && !!G.recess.paused;
const gameRuns = (t) => { const stage = stageOf(t); return stage === 'Draw' || stage === 'Poker' || ((stage === 'Refuge' || stage === 'Wolves') && t.stage[stage].phase !== 'Over'); };
const mayPause = () => !!G.recess && gameRuns(G.table) && (G.table.me !== null || hosting());
const ballotText = (b) => (b.pause ? tr`${b.by} propose une pause` : tr`${b.by} propose de reprendre la partie`);
const pausedText = (p) => (p.voted ? tr`Pause proposée par ${p.by}, et votée` : tr`${p.by} a mis la partie en pause`);
function onRecess(now) {
  G.recessOld = G.recessOld || G.recess || { paused: null, ballot: null };
  G.recess = now; G.recessAt = performance.now();
}
// Prévient de ce qui vient de changer, une fois la table arrivée.
function tellRecess() {
  const old = G.recessOld, now = G.recess;
  G.recessOld = null;
  if (!old) return;
  if (!now.ballot || now.ballot.mine !== null) dropAlerts((d) => d.who === 'pause');
  if (now.paused && !old.paused) { pen.stop(); night.keys.clear(); night.goal = null; night.pressed = false; if (refugeOn() && night.doing !== false) closeChore(); }
  if (G.table.me === null || !gameRuns(G.table)) return;
  const tell = (text) => { if (!G.shown) alertOf('gameturn', 'pause', text, { go: openGames }); };
  if (now.paused && !old.paused) tell(pausedText(now.paused));
  else if (!now.paused && old.paused) { beep('gameturn'); tell(tr('La partie reprend')); }
  else if (now.ballot && !old.ballot && now.ballot.mine === null) { beep('gameturn'); tell(ballotText(now.ballot)); }
  else if (!now.ballot && old.ballot) toast(old.ballot.pause ? tr('La pause est refusée : la partie continue.') : tr('La reprise est refusée : la pause continue.'), { go: openGames });
}
// L'écran de pause cache le jeu : personne n'étudie son dessin ni ses cartes pendant ce temps.
function renderRecess() {
  const n = G.nodes, box = $('game'), r = G.recess, off = paused();
  n.body.inert = off;
  if (!off && n.rest) { n.rest.remove(); n.rest = null; }
  if (off) {
    const rest = el('div', 'game-rest'), faces = el('div', 'faces');
    G.table.seats.forEach((_, i) => { const f = el('div'); f.dataset.seat = i; f.append(gameFace(i, 46, true)); faces.append(f); });
    rest.append(faces, el('h2', '', tr('Partie en pause')), el('p', '', pausedText(r.paused)), el('p', 'muted since'));
    if (mayPause()) {
      const b = el('button', 'primary big with-icon'); b.type = 'button';
      b.append(icon('play', 20), hosting() ? tr('Reprendre la partie') : tr('Proposer de reprendre'));
      b.disabled = !hosting() && !!r.ballot; b.onclick = () => act({ Pause: false });
      rest.append(b);
      if (!hosting()) rest.append(el('p', 'muted small', tr('Le gérant peut aussi reprendre la partie quand il veut.')));
    }
    if (n.rest) n.rest.replaceWith(rest); else box.append(rest);
    n.rest = rest;
  }
  if (n.ballot) { n.ballot.remove(); n.ballot = null; }
  if (r && r.ballot) {
    const b = r.ballot, card = el('div', 'game-ballot'); card.setAttribute('role', 'status');
    card.append(el('b', '', ballotText(b)), el('span', 'muted small count'));
    if (b.mine !== null) card.append(el('span', 'muted small', b.mine ? tr('Tu as voté oui.') : tr('Tu as voté non.')));
    else if (G.table.me !== null) {
      const row = el('div', 'row');
      for (const yes of [true, false]) { const v = el('button', yes ? 'primary' : '', yes ? tr('Oui') : tr('Non')); v.type = 'button'; v.onclick = () => act({ Ballot: yes }); row.append(v); }
      card.append(row);
    }
    box.append(card); n.ballot = card;
  }
  tickRecess();
}
function tickRecess() {
  const n = G.nodes, r = G.recess, age = performance.now() - G.recessAt;
  // Le bandeau se refait avant l'écran de pause : celui-ci peut dater de la table d'avant.
  if (n.rest && paused()) { const s = Math.floor((r.paused.since + age) / 1000); n.rest.querySelector('.since').textContent = tr`Depuis ${`${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`}`; }
  if (n.ballot && r && r.ballot) { const b = r.ballot; n.ballot.querySelector('.count').textContent = `${tr`${b.yes} pour, ${b.no} contre, sur ${b.voters} joueurs`} · ${Math.ceil(Math.max(0, b.left - age) / 1000)} s`; }
}

// --- Le mode test ---------------------------------------------------------------------------------
// Comme dans l'application (`gui/drill.rs`) : tout gérant peut s'entraîner avec des robots, et le compte
// administrateur de Zogmate déclenche ce qu'il veut voir. Depuis le protocole 42.
const CREW = 6, DRILLS = ['Refuge', 'Wolves'];
const isRobot = (seat) => seat.identity.startsWith('robot:');
const robotsIn = (t) => t.seats.filter(isRobot).length;
const tester = () => !!S.proofs.get(S.identity)?.all;
const mayDrill = () => S.protocol >= 42 && hosting() && tester() && DRILLS.includes(kindOf(G.table)) && gameRuns(G.table) && robotsIn(G.table) > 0;
const tryOut = (what) => act({ Test: what });
// Seul dans la salle d'attente : des robots complètent la table.
function crewChoice(t, kind, page) {
  if (S.protocol < 42 || !DRILLS.includes(kind)) return;
  const now = robotsIn(t);
  if (!now && t.seats.length < GAME_LEAST[kind]) {
    const b = el('button', 'link', tr("S'entraîner avec des robots")); b.type = 'button'; b.onclick = () => tryOut({ Robots: CREW });
    page.append(b);
    return;
  }
  if (!now) return;
  const box = el('div', 'game-setup'), row = el('div', 'game-pills'); row.setAttribute('role', 'group'); row.setAttribute('aria-label', tr('Robots'));
  for (const n of [...new Set([0, 3, CREW, 11, now])].sort((a, b) => a - b)) {
    const b = el('button', n === now ? 'on' : '', String(n)); b.type = 'button'; b.setAttribute('aria-pressed', n === now); b.onclick = () => tryOut({ Robots: n }); row.append(b);
  }
  box.append(el('b', '', `${tr('Entraînement')} · ${tr('Robots')}`), el('span', 'muted small', tr("Ils tiennent les places libres. Une partie avec des robots ne rapporte ni Sparks ni étoiles.")), row);
  page.append(box);
}
// Ce que le gérant déclenche, sur le côté du jeu.
function renderDrill() {
  const n = G.nodes, t = G.table;
  if (!G.drill || !mayDrill() || paused()) { if (n.drill) { n.drill.remove(); n.drill = null; } return; }
  const kind = kindOf(t), v = t.stage[kind], me = t.me, still = t.seats.some((s) => isRobot(s) && !s.here);
  const key = JSON.stringify(kind === 'Wolves' ? [me, v.role, still] : [v.phase, v.trouble, me, blows(v, me), gone(v, me), still]);
  // Les boutons ne se refont que s'ils changent : un clic en cours arrive toujours.
  if (n.drill && n.drill.dataset.key === key) return;
  const box = el('div', 'game-drill'); box.dataset.key = key;
  const line = (title, list) => {
    const row = el('div', 'row wrap');
    for (const [label, on, what] of list) { const b = el('button', '', label); b.type = 'button'; b.disabled = !on; b.onclick = () => tryOut(what); row.append(b); }
    box.append(el('b', '', title), row);
  };
  const does = (what) => ({ [kind]: what }), rest = () => line(tr('Robots'), [[still ? tr('Relancer les robots') : tr('Arrêter les robots'), true, { Freeze: !still }]]);
  if (kind === 'Wolves') {
    if (me !== null) line(tr('Changer de carte'), WOLF_ROLES.map((r) => [WOLF_NAMES[r], v.role !== r, does({ Role: r })]));
    line(tr('La partie'), [[tr('Passer à la suite'), true, does('Skip')]]);
    rest();
    line(tr('Voir une fin'), [['Village', tr('Le village gagne !')], ['Wolves', tr('Les Loups-garous gagnent !')], ['Lovers', tr('Les amoureux gagnent !')], ['Nobody', tr('Personne ne gagne')]].map(([end, label]) => [label, true, does({ End: end })]));
  } else {
    const night = v.phase === 'Night', calm = night && !v.trouble, blower = blows(v, me), out = gone(v, me);
    if (me !== null) line(tr('Toi'), [[blower ? tr('Devenir une flamme') : tr('Devenir Souffleur'), true, does({ Blower: !blower })], [out ? tr('Me rallumer') : tr("M'éteindre"), night, does({ Out: !out })], [tr('Souffle prêt'), blower, does('Ready')]]);
    line(tr('Pendant la nuit'), [[tr('Bourrasque'), calm, does({ Trick: 'Gust' })], [tr('Tempête'), calm, does({ Trick: 'Storm' })], [tr('Réunion'), night, does('Meet')], [tr('Passer à la suite'), !night, does('Skip')]]);
    rest();
    line(tr('Voir une fin'), [['Chores', tr('Corvées finies')], ['Chased', tr('Souffleurs chassés')], ['Outnumbered', tr('Flammes trop peu nombreuses')], ['Storm', tr('Feu éteint par la tempête')]].map(([end, label]) => [label, true, does({ End: end })]));
  }
  if (n.drill) n.drill.replaceWith(box); else $('game').append(box);
  n.drill = box;
}

// La flamme d'un joueur, avec son humeur et sa voix s'il est là.
function gameFace(i, size, asleep = false) {
  const seat = G.table.seats[i], u = personHere(seat.identity);
  const a = avatar(seat.name, size, seat.identity, asleep ? null : u);
  if (asleep || !seat.here) a.classList.add('away');
  return a;
}

// --- Les spectateurs ---------------------------------------------------------------------------
// Comme dans l'application (`gui/stands.rs`) : ceux qui regardent sans jouer s'assoient dans une
// tribune à part, dans la salle d'attente puis dans une bande sous le jeu (protocole 44, et 47 d'un autre canal).
// Au poker, ils sont aussi dans la salle, sur des gradins : chacun y garde sa place, `G.bench`.
const BENCH = 12;
function onStands(all) { G.stands = all; settleBench(G.bench, all); renderStands(); }
// Qui était assis ne bouge pas ; les autres prennent la première place libre, et ceux du
// fond en trop avancent dès qu'il y en a une.
function settleBench(bench, all) {
  bench.length = Math.min(bench.length, BENCH);
  bench.forEach((id, i) => { if (!all.includes(id)) bench[i] = null; });
  for (const id of all) if (!bench.includes(id)) { const free = bench.indexOf(null); if (free < 0) bench.push(id); else bench[free] = id; }
}
const onlookers = () => G.stands.map((id) => S.clients.get(id)).filter(Boolean);
const knowsStands = () => S.protocol >= (G.far ? 47 : 44);
const maySit = () => knowsStands() && G.table.me === null && !G.stands.includes(S.me);
const mayRise = () => knowsStands() && G.table.me === null && G.stands.includes(S.me);
function standButton() {
  const sit = maySit(), b = el('button', 'stand-act', sit ? tr("S'asseoir") : tr('Se lever'));
  b.type = 'button'; b.title = sit ? tr("S'asseoir avec les spectateurs") : tr('Quitter les spectateurs');
  b.onclick = () => act({ Watch: sit });
  return b;
}
function renderStands() {
  const n = G.nodes;
  if (!G.table || !G.shown || !n) return;
  // Toujours là, même vide : le jeu et la page gardent leur taille quand quelqu'un s'assoit ou se lève.
  const all = onlookers(), waiting = stageOf(G.table) === 'Waiting', old = n.stands, nobody = () => el('b', 'nobody', tr("Personne n'est assis"));
  const focused = n.stands && n.stands.contains(document.activeElement);
  if (!knowsStands() || (waiting && !n.standsAt)) { if (old) { old.remove(); n.stands = null; } return; }
  const box = el('section', waiting ? 'game-stands' : 'game-band');
  const face = (u, size) => { const a = avatar(u.nickname, size, u.identity, u); a.title = u.nickname; return a; };
  const count = tr`Spectateurs (${all.length})`;
  if (waiting) {
    const head = el('div', 'stands-head'), bench = el('div', 'stands-bench');
    head.append(el('h3', '', count));
    if (mayRise()) head.append(standButton());
    for (const u of all) { const one = el('div', 'stand'); one.append(face(u, 42), el('b', 'clip', u.nickname)); bench.append(one); }
    if (maySit()) { const b = standButton(), label = b.textContent; b.className = 'stand free'; b.textContent = ''; b.append(icon('add', 20), el('b', 'clip', label)); bench.append(b); }
    if (!all.length && !maySit()) bench.append(nobody());
    box.append(head, bench); if (old && old.parentNode === n.standsAt) old.replaceWith(box); else { if (old) old.remove(); n.standsAt.append(box); }
  } else {
    const row = el('div', 'band-faces');
    for (const u of all) row.append(face(u, 30));
    box.append(icon('eye', 20), all.length ? el('b', '', count) : nobody(), row);
    if (maySit() || mayRise()) box.append(standButton());
    // À la place de l'ancienne, d'un coup, sans revenir au début de la file.
    const past = old && old.querySelector('.band-faces'), at = past ? past.scrollLeft : 0;
    if (old && old.parentNode === $('game')) old.replaceWith(box); else { if (old) old.remove(); $('game').append(box); }
    row.scrollLeft = at;
  }
  n.stands = box;
  if (focused) { const b = box.querySelector('button'); if (b) b.focus(); }
}

// --- La salle d'attente -------------------------------------------------------------------------
function renderWaiting() {
  const t = G.table, { body } = G.nodes, kind = kindOf(t), stake = stakeOf(t), cash = inCash(), host = hosting(), most = GAME_MOST[kind], least = GAME_LEAST[kind];
  const writing = body.contains(document.activeElement) && document.activeElement.matches('textarea, .game-length') ? [document.activeElement.selectionStart, document.activeElement.selectionEnd] : null;
  const field = writing && document.activeElement.tagName === 'TEXTAREA' ? 'textarea' : '.game-length', scroll = body.scrollTop;
  body.textContent = '';
  const page = el('div', 'game-page');
  if (kind === 'Refuge') warmRefuge(); else if (kind === 'Wolves') warmVillage(); else { if (kind === 'Poker') warmParlor(); else warmDecor('atelier'); warmDecor('podium'); }
  const art = gameArt(kind);
  if (kind === 'Refuge') art.style.backgroundImage = `url(jeux/${nightHere()}-mini.webp)`;
  if (kind === 'Poker') art.style.backgroundImage = `url(jeux/${roomFiles().small}.webp)`;
  page.append(art, el('p', 'muted', GAME_PITCH[kind]), el('h3', '', tr`Joueurs (${t.seats.length} sur ${most})`));
  const chairs = el('div', 'game-chairs');
  t.seats.forEach((seat, i) => {
    const c = el('div', 'game-chair'); c.dataset.seat = i;
    c.append(gameFace(i, 52), el('b', 'clip', seat.name));
    if (seat.identity === t.host) c.append(icon('star', 16, 'gold game-host', tr('Gère la partie')));
    if (cash) c.append(el('span', seat.paid ? 'paid' : 'muted', seat.paid ? tr`${amount(stackOf(t, i))} jetons` : tr('Sans jetons')));
    else if (stake) c.append(el('span', seat.paid ? 'paid' : 'muted', seat.paid ? tr('Mise déposée') : tr('Sans mise')));
    if (host && seat.identity !== S.identity) {
      const b = el('button', 'ghost sq game-remove'); b.type = 'button'; b.title = tr('Enlever de la partie'); b.setAttribute('aria-label', `${b.title} : ${seat.name}`);
      setIcon(b, 'close', 15); b.onclick = () => act({ Remove: seat.identity }); c.append(b);
    }
    chairs.append(c);
  });
  if (t.seats.length < most) {
    const free = el(t.me === null && !G.far && !stake && !cash ? 'button' : 'div', 'game-chair free');
    if (free.tagName === 'BUTTON') { free.type = 'button'; free.title = tr('Rejoindre la partie'); free.setAttribute('aria-label', free.title); free.onclick = () => act('Join'); }
    free.append(icon('add', 24)); chairs.append(free);
  }
  page.append(chairs);
  const main = (label, on, fn) => { const b = el('button', 'primary big', label); b.type = 'button'; b.disabled = !on; b.onclick = fn; page.append(b); };
  const note = (text) => page.append(el('p', 'muted', text));
  const here = t.seats.filter((s) => s.here), missing = here.filter((s) => !s.paid).length;
  if (G.far) { main(tr('Entrer dans le canal'), true, joinGameChannel); note(tr("Tu regardes d'un autre canal. Pour jouer, entre dans celui de la partie.")); }
  else if (cash) note(tr("Le cashgame se joue avec des Sparks : les jetons se prennent depuis l'application. Ici, tu peux le regarder."));
  else if (stake && (t.me === null || !t.seats[t.me].paid)) note(tr("Cette partie se joue avec des Sparks : la mise se dépose depuis l'application. Ici, tu peux la regarder."));
  else if (t.me === null) { const full = t.seats.length >= most; main(full ? tr('La table est pleine') : tr('Rejoindre la partie'), !full, () => act('Join')); }
  else if (!host) { const boss = t.seats.find((s) => s.identity === t.host); note(tr`${boss ? boss.name : ''} lancera la partie quand tout le monde sera prêt.`); }
  G.nodes.standsAt = el('div', 'stands-at'); page.append(G.nodes.standsAt);
  if (host) {
    if (cash) main(tr('Commencer'), t.seats.filter((s) => s.here && s.paid).length >= 2, () => act('Start'));
    else if (!stake) main(tr('Commencer'), here.length >= least, () => act('Start'));
    if (here.length < least && least > 2) note(tr`Il faut être au moins ${least}. Tout le canal voit ta partie et peut la rejoindre.`);
    else if (here.length < least) note(tr('Il faut être au moins deux. Tout le canal voit ta partie et peut la rejoindre.'));
    else if (stake && missing) note(tr('On commence quand chacun a déposé sa mise.'));
    if (!stake) crewChoice(t, kind, page); // les robots ne misent pas
    page.append(gameSetup(t, kind));
  } else {
    const s = setupOf(t), tags = el('div', 'game-tags');
    const all = kind === 'Draw'
      ? [tr`${s.rounds} manches`, tr`${turnLabel(s.seconds)} par dessin`, s.english ? tr('Mots en anglais') : tr('Mots en français'), t.custom ? tr`${t.custom} mots ajoutés` : '']
      : cash ? [G.room ? roomName(G.room) : '', tr('Cashgame'), tr`Blindes ${G.felt.house.cash} / ${G.felt.house.cash * 2}`, tr`${s.seconds} s pour jouer`]
      : kind === 'Refuge' ? [PLACE_NAMES[nightPlace(s)], { Near: tr('Voix de près'), Meetings: tr('Voix aux réunions'), Always: tr('Voix toujours ouvertes') }[s.voices], tr`Souffleurs : ${blowersFor(s, Math.max(4, t.seats.length))}`, tr`${choresEach(s)} corvées chacun`, tr`${s.talk} s pour voter`]
      : kind === 'Wolves' ? [castText(villageCast(s, Math.max(least, t.seats.length)), Math.max(least, t.seats.length)), s.mayor ? tr('Avec un maire') : '', s.reveal ? '' : tr('Rôles secrets'), tr`${turnLabel(s.talk)} de débat`]
      : [G.room ? roomName(G.room) : '', G.felt && G.felt.house.rebuy ? tr`Recave jusqu'au niveau ${G.felt.house.rebuy}` : '', stake ? tr`Mise : ${stake} Sparks` : tr('Gratuit'), stake && G.winners > 1 ? winnersLabel(G.winners) : '', tr`${s.seconds} s pour jouer`, tr`Blindes toutes les ${s.level} min`];
    if (stake && kind !== 'Poker') all.unshift(tr`Mise : ${stake} Sparks`);
    for (const text of all) if (text) tags.append(el('span', '', text));
    page.append(tags);
  }
  if (kind === 'Refuge') page.append(refugeRules());
  if (kind === 'Wolves') page.append(wolvesRules());
  body.append(page);
  renderStands();
  body.scrollTop = scroll;
  if (writing) { const area = body.querySelector(field); if (area) { area.focus(); area.setSelectionRange(...writing); } }
}
function gameSetup(t, kind) {
  const s = setupOf(t), box = el('div', 'game-setup');
  const change = (more) => act({ Setup: { [kind]: { ...s, ...more } } });
  const pills = (label, hint, key, choices, now = s[key], pick = (value) => change({ [key]: value })) => {
    const row = el('div', 'game-pills'); row.setAttribute('role', 'group'); row.setAttribute('aria-label', label);
    for (const [value, text] of choices) {
      const b = el('button', now === value ? 'on' : '', text); b.type = 'button'; b.setAttribute('aria-pressed', now === value);
      b.onclick = () => pick(value); row.append(b);
    }
    box.append(el('b', '', label)); if (hint) box.append(el('span', 'muted small', hint)); box.append(row);
    return row;
  };
  const secs = (list) => list.map((n) => [n, `${n} s`]);
  if (kind === 'Draw') {
    pills(tr('Manches'), tr('Chacun dessine une fois par manche'), 'rounds', [2, 3, 5, 8].map((n) => [n, String(n)]));
    const times = [60, 80, 120, 180], row = pills(tr('Temps pour dessiner et deviner'), tr('Ou écris ta durée, de 10 s à 15 min'), 'seconds', times.map((n) => [n, turnLabel(n)]));
    const length = el('input', 'game-length'), shown = times.includes(s.seconds) ? '' : turnLabel(s.seconds);
    length.maxLength = 16; length.autocomplete = 'off'; length.enterKeyHint = 'done'; length.placeholder = tr('Ex. : 2 min 30'); length.setAttribute('aria-label', tr('Temps pour dessiner et deviner'));
    length.value = G.length ?? shown;
    length.oninput = () => { G.length = length.value; };
    // Ce qui ne se lit pas s'efface : la durée d'avant revient.
    length.onchange = () => { const n = readTurn(length.value); G.length = null; length.value = shown; if (n) change({ seconds: n }); };
    length.onkeydown = (e) => { if (e.key === 'Enter') length.blur(); };
    row.append(length);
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
  } else if (kind === 'Refuge') {
    const plain = (list) => list.map((n) => [n, String(n)]);
    // Un serveur d'avant les cartes ne connaît que le refuge.
    if (S.protocol >= 42) pills(tr('Carte'), '', '', NIGHT_PLACES.map((name) => [name, PLACE_NAMES[name]]), nightPlace(s), (name) => change({ blowers: (s.blowers & 15) | NIGHT_PLACES.indexOf(name) << 4 }));
    pills(tr('Voix'), VOICE_HINTS[s.voices], 'voices', [['Near', tr('De près')], ['Meetings', tr('Aux réunions')], ['Always', tr('Toujours')]]);
    pills(tr('Souffleurs'), tr("Jamais plus d'un pour trois flammes"), 'blowers', [[0, tr`Auto (${blowersFor({ blowers: 0 }, Math.max(4, t.seats.length))})`], ...plain([1, 2, 3])], s.blowers & 15, (n) => change({ blowers: (s.blowers & ~15) | n }));
    pills(tr('Corvées par flamme'), tr('Plus il y en a, plus la partie dure'), 'chores', [[0, tr`Auto (${choresEach({})})`], ...plain([5, 8])]);
    pills(tr('Temps pour voter'), '', 'talk', secs([45, 90, 150]));
    pills(tr('Entre deux souffles'), '', 'breath', [[0, tr`Auto (${breathFor({}, Math.max(4, t.seats.length))} s)`], ...secs([25, 40, 90])]);
    pills(tr('Révéler les rôles'), tr('Après un vote, dit si la personne chassée soufflait'), 'reveal', [[true, tr('Oui')], [false, tr('Non')]]);
  } else if (kind === 'Wolves') wolvesSetup(t, s, box, pills, change);
  else {
    if (S.protocol >= 49) box.append(el('b', '', tr('Salle')), roomChoice());
    pills(tr('Temps pour jouer'), '', 'seconds', secs([15, 30, 60]));
    if (inCash()) return box;
    if (S.protocol >= 50 && s.stake) {
      const n = G.winners;
      pills(tr('Places payées'), n > 1 ? tr`Le pot se partage : ${splitText(n)}. Il y a toujours moins de gagnants que de joueurs.` : tr('Le gagnant emporte tout.'), '', PRIZES.map((_, i) => [i + 1, winnersLabel(i + 1)]), n, (v) => act({ Winners: v }));
    }
    pills(tr('Partie'), tr`Les blindes montent toutes les ${s.level} minutes`, 'level', [[2, tr('Courte')], [4, tr('Normale')], [8, tr('Longue')]]);
    if (G.felt) {
      const n = G.felt.house.rebuy;
      pills(tr('Recave'), n ? tr`On peut remettre sa mise, ou rejoindre la partie, pendant les ${n * s.level} premières minutes environ` : tr('Éliminé, on ne revient pas.'), '', [[0, tr('Non')], ...[2, 4, 6].map((v) => [v, tr`${v} niveaux`])], n, (rebuy) => act({ House: { ...G.felt.house, rebuy } }));
    }
  }
  return box;
}

// --- Gribouille ----------------------------------------------------------------------------------
const drawingNow = () => !!G.table && !paused() && stageOf(G.table) === 'Draw' && G.table.stage.Draw.phase === 'Drawing' && G.table.me === G.table.stage.Draw.artist;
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
    text.append(el('b', 'clip', seat.name), el('span', '', tr`${seat.score} points`)); p.dataset.seat = i;
    p.title = seat.name; p.append(gameFace(i, 34), text, el('em', '', String(seat.score)));
    if (i === d.artist) p.append(icon('brush', 20, 'accent')); else if (found) p.append(icon('check', 20, 'green')); else if (seat.score > 0) p.append(el('i', '', String(rank)));
    n.people.append(p);
  }
  // Par-dessus la feuille : le choix du mot, l'attente ou la réponse.
  const over = n.over, key = `${d.phase} ${d.round} ${d.artist}`;
  if (n.overKey !== key) {
    n.overKey = key; over.textContent = ''; over.className = 'sk-over'; over.hidden = d.phase === 'Drawing';
    if (d.phase === 'Choosing') {
      over.classList.add('atelier'); over.append(runDecor('atelier'));
      if (mine) {
        over.append(el('h3', '', tr('À toi de dessiner ! Choisis ton mot')));
        d.choices.forEach((word, i) => { const b = el('button', 'sk-choice'), text = el('div'); b.type = 'button'; word.split(/\s+/).forEach((part, n) => text.append(n ? ' ' : '', el('span', '', part))); b.append(text); b.onclick = () => act({ Pick: i }); over.append(b); });
      } else over.append(el('h3', '', tr`${seatName(d.artist)} choisit un mot`));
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
  const n = G.nodes, box = n.body, W = box.clientWidth - 28, H = box.clientHeight - 24, wide = W >= 860 || (W >= 700 && W > H * 1.25), gap = 12, put = (node, x, y, w, h) => { node.style.cssText = `left:${x + 14}px;top:${y + 10}px;width:${w}px;height:${h}px`; };
  box.classList.toggle('wide', wide);
  const left = wide ? Math.min(172, W * 0.22) : 0, right = wide ? Math.min(300, Math.max(180, W * 0.2)) : 0, room = W - (wide ? left + right + gap * 2 : 0);
  box.classList.toggle('snug', room < 500);
  n.tools.style.cssText = `left:14px;top:0;width:${room}px`;
  // Le dessinateur, à l'étroit : la feuille d'abord, sans les joueurs ni le champ.
  const tight = !wide && !n.tools.hidden && H < 640, least = tight ? 62 : 130;
  n.people.hidden = tight; if (n.form) n.form.hidden = tight;
  const tools = n.tools.hidden ? 0 : n.tools.offsetHeight + 8, strip = wide || tight ? 0 : 64;
  const tall = wide ? H - tools : Math.max(120, H - strip - tools - least - gap), w = Math.min(room, tall * 4 / 3), h = w * 0.75, x = wide ? left + gap + (room - w) / 2 : (W - w) / 2;
  put(n.wrap, x, strip, w, h);
  n.tools.style.left = (wide ? left + gap : 0) + 14 + 'px'; n.tools.style.top = strip + h + 18 + 'px';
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
    else { const who = el('b', '', l.name); who.style.color = nameColor(l.name, lookOf(l.identity), gameIsLight(kindOf(G.table))); p.append(who, ' ' + l.text); if (l.secret) p.className = 'secret'; }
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
    if (strokes.some((s) => s.Fill)) gameEffect('remplit'); else if (strokes.includes('Clear')) gameEffect('efface');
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

// --- La fin ------------------------------------------------------------------------------------------
function renderOver() {
  const t = G.table, { body } = G.nodes, order = t.stage.Over, kind = kindOf(t), pot = potText(t);
  // Un seul gagnant : le pot, sous le titre, dit déjà tout.
  const gains = gainsOf(t, order), prize = (place) => (gains.size > 1 && gains.get(order[place]) ? tr`${amount(gains.get(order[place]))} Sparks` : '');
  const tied = kind === 'Draw' && gains.size > 1;
  if (!order.length) { body.textContent = ''; return; }
  // Le décor reste en place : lui seul sait où en sont les flammes.
  let scene = body.querySelector('.decor');
  if (!scene) { body.textContent = ''; scene = runDecor('podium'); body.append(scene); }
  while (scene.nextSibling) scene.nextSibling.remove();
  const head = el('div', 'over-head'), foot = el('div', 'over-foot'), names = el('ol', 'podium-names');
  head.append(el('h2', '', tied ? (gains.has(t.me) ? tr('Égalité ! Tu partages le pot.') : tr`Égalité ! ${gains.size} joueurs se partagent le pot.`) : order[0] === t.me ? tr('Tu gagnes la partie !') : tr`${seatName(order[0])} gagne la partie !`));
  if (pot) head.append(el('p', 'pot', pot));
  order.slice(0, 3).forEach((i, place) => {
    const one = el('li', 'podium-name'); one.dataset.place = place;
    one.append(el('b', 'clip', seatName(i))); if (kind === 'Draw') one.append(el('span', '', tr`${t.seats[i].score} points`)); else if (prize(place)) one.append(el('span', '', prize(place)));
    names.append(one);
  });
  if (order.length > 3) foot.append(el('p', 'rest', order.slice(3).map((i, n) => `${n + 4}. ${seatName(i)}${kind === 'Draw' ? ` (${t.seats[i].score})` : prize(n + 3) ? ` (${prize(n + 3)})` : ''}`).join('   ')));
  if (hosting()) { const b = el('button', 'primary big with-icon', ''); b.type = 'button'; b.append(icon('refresh', 20), tr('Rejouer')); b.onclick = () => act('Again'); foot.append(b); }
  else foot.append(el('p', '', tr('Le gérant de la partie peut en relancer une.')));
  body.append(head, names, foot);
  scene.dispatchEvent(new Event('lay'));
}

// --- Le dessin de chaque jeu ---------------------------------------------------------------------
function gameArt(kind) {
  const box = el('div', 'game-art ' + kind.toLowerCase());
  if (kind === 'Poker') {
    const canvas = el('canvas'); canvas.width = 900; canvas.height = 450; box.append(canvas); pokerArt(canvas);
  } else if (kind === 'Refuge') {
    const canvas = el('canvas'); canvas.width = 900; canvas.height = 450; box.append(canvas); refugeArt(canvas);
  } else if (kind === 'Wolves') {
    for (const role of ['Seer', 'Wolf', 'Witch']) box.append(roleCard(role));
  } else {
    const stroke = (d, color, w = 5) => `<path d="${d}" fill="none" stroke="${color}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
    box.innerHTML = `<svg viewBox="-150 -75 300 150" aria-hidden="true"><rect class="under" x="-90" y="-53" width="190" height="118" rx="12"/><rect class="paper" x="-95" y="-59" width="190" height="118" rx="12"/><path transform="translate(-34 45) scale(.071)" fill="#ffb45c" d="${ICONS.fire}"/>${stroke('M0-52C8-34 34-18 35 10 36 32 20 42 0 42S-36 32-35 10C-34-18-8-34 0-52Z', '#ff502b')}${stroke('M-11 6V13M11 6V13', '#141518')}${stroke('M-8 24 0 29 8 24', '#141518', 4)}${stroke('M-78 40-66 34-56 42-44 35', '#1f6fd6')}${stroke('M52-34 62-44 72-34 82-44', '#2f8f4e')}</svg>`;
  }
  return box;
}

setIcon($('btn-game'), 'gamepad', 22);
$('btn-game').onclick = openGames;
new ResizeObserver(() => { if (!G.table || !G.shown || !G.nodes) return; const s = G.nodes.stage; if (s === 'Draw') laySketch(); else if (s === 'Poker') renderPoker(); else if (s === 'Refuge') renderRefuge(); else if (s === 'Wolves') renderWolves(); }).observe($('game'));

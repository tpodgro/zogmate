// Le style de chaque jeu (`assets/jeux/styles.json`, lu aussi par `styles.rs`) : ses
// couleurs prennent la place de celles du thème sous `data-game`, et ses bruitages
// suivent ce qui change à la table, comme `gui/cues.rs`.
'use strict';

// Les mêmes rôles que les couleurs du thème, et ceux qui s'en déduisent.
const GAME_VARS = {
  rail: ['rail', 'field'], panel: ['panel', 'float'], chat: ['chat', 'on-ink'], raised: ['raised'], hover: ['hover', 'strongest', 'off'],
  line: ['line'], text: ['text'], strong: ['strong', 'on'], dim: ['dim'], accent: ['accent-text', 'focus'],
  green: ['green-text'], red: ['red'], gold: ['gold'], edge: ['edge'], strip: ['strip'],
};
function motifImage({ couleur, trait, pas: [w, h], formes }) {
  // Ce qui dépasse d'un côté revient de l'autre.
  const lines = formes.map((points) => `<polyline points="${points.join(' ')}"/>`).join('');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><g fill="none" stroke="${couleur}" stroke-width="${trait}" stroke-linejoin="round">${lines}</g></svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg)}")`;
}
{
  const sheet = document.createElement('style');
  const rule = (where, kind, style) => {
    const vars = Object.entries(style.couleurs).flatMap(([name, color]) => GAME_VARS[name].map((v) => `--${v}: ${color}`));
    const title = style.police === 'title' ? 'Rubik' : `Zogmate-${style.police}, Rubik`;
    vars.push(`--title: ${title}, system-ui, sans-serif`, `--motif: ${motifImage(style.motif)}`, `color-scheme: ${style.sombre ? 'dark' : 'light'}`);
    return `${where}[data-game="${kind}"] { ${vars.join('; ')}; }`;
  };
  // Un jeu clair a sa version sombre (`nuit`), quand la page l'est.
  sheet.textContent = Object.entries(GAME_STYLES).flatMap(([kind, style]) => {
    const { nuit } = style, day = rule('', kind, style);
    return nuit ? [day, rule('body[data-theme="zogmate"] ', kind, { ...style, sombre: true, couleurs: nuit.couleurs, motif: { ...style.motif, couleur: nuit.motif } })] : [day];
  }).join('\n');
  document.head.append(sheet);
}
const gameIsLight = (kind) => !GAME_STYLES[kind].sombre && !(GAME_STYLES[kind].nuit && !isLight());

// --- Les bruitages ---------------------------------------------------------------------------------
const EFFECT_PEAK = 0.26, effectBuffers = {};
// Les murs renvoient le son, de plus en plus sourd (`echo` dans `styles.rs`).
function echoSound(dry, [wet, size], rate) {
  const tail = Math.floor(0.45 * size * rate), out = new Float32Array(dry.length + tail);
  out.set(dry);
  const source = out.slice();
  for (const ms of [29.7, 37.1, 41.1, 53.3]) {
    const line = new Float32Array(Math.floor((ms * size / 1000) * rate));
    for (let i = 0, at = 0, dull = 0; i < out.length; i++) {
      const back = line[at];
      dull += 0.35 * (back - dull);
      line[at] = source[i] + dull * 0.72;
      at = (at + 1) % line.length;
      out[i] += back * wet * Math.min(1, (out.length - i) / tail);
    }
  }
  return out;
}
// Un bruitage de ce jeu, ou celui du poker : ses objets lancés servent partout.
// Les bruitages des objets lancés : les mêmes partout, calculés même si le jeu est enregistré.
const TOSSED = ['lance', 'splash', 'choc', 'eau', 'boum', 'tendre'];
const effectOf = (kind, name) => GAME_STYLES[kind].sons[name] || GAME_STYLES.Poker.sons[name];
function renderEffect(kind, name, rate) {
  const { salle } = GAME_STYLES[kind], { force, couches } = effectOf(kind, name), out = echoSound(renderSound(couches, rate), salle, rate);
  let peak = 1e-6;
  for (const v of out) peak = Math.max(peak, Math.abs(v));
  const gain = EFFECT_PEAK * force / peak;
  return out.map((v) => v * gain);
}
// Leur volume, en pour cent. Coupés, il attend qu'on les remette.
const gameVolume = () => (S.settings.gameSounds === false ? 0 : S.settings.gameVolume ?? 100);
function setGameVolume(volume) {
  setPref('gameSounds', volume > 0);
  if (volume > 0) setPref('gameVolume', volume);
}
// Seuls les coupent le son coupé et le volume du jeu : les réglages des notifications
// n'y peuvent rien.
const effectsHeard = () => !!audio && gameVolume() > 0 && !S.deafened;
// Un jeu enregistré (`tools/gen-sons.py`) a tous ses sons dans un fichier. Il se charge
// quand on arrive devant la partie. Le décodage peut le décaler de quelques millièmes :
// un son bref part un peu avant sa place, dans le silence ; une boucle, un peu après.
const tapes = {}, TAPE_EARLY = 0.02, TAPE_INSIDE = 0.1;
function loadTape(kind) {
  const name = GAME_STYLES[kind].enregistrement;
  if (!audio || !name || tapes[kind]) return;
  tapes[kind] = {};
  fetch(`jeux/${name}.mp3`).then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(r.status)))).then((b) => audio.decodeAudioData(b))
    .then((data) => { tapes[kind] = { data, ...GAME_TAPES[name] }; })
    .catch((e) => { log('sons :', e); setTimeout(() => { delete tapes[kind]; }, 5000); });
}
// Des bruitages l'un après l'autre, chacun un peu avant la fin du précédent. `level` :
// plus ou moins fort, de loin ou à peine.
function playEffects(kind, names, level = 1) {
  if (!names.length || !effectsHeard()) return;
  const recorded = !!GAME_STYLES[kind].enregistrement && !names.every((n) => TOSSED.includes(n)), tape = tapes[kind];
  if (recorded && !(tape && tape.data)) return loadTape(kind);
  let at = audio.currentTime;
  const loud = audio.createGain();
  loud.gain.value = gameVolume() / 100 * level; loud.connect(exit);
  for (const name of names) {
    const src = audio.createBufferSource();
    src.connect(loud);
    if (recorded) {
      const [from, long, then] = tape.brefs[name];
      src.buffer = tape.data; src.start(at, from - TAPE_EARLY, long + TAPE_EARLY + 0.03);
      at += then;
      continue;
    }
    const { couches } = effectOf(kind, name), key = `${kind} ${name}`;
    if (!effectBuffers[key]) {
      const data = renderEffect(kind, name, audio.sampleRate);
      effectBuffers[key] = audio.createBuffer(1, data.length, audio.sampleRate);
      effectBuffers[key].copyToChannel(data, 0);
    }
    src.buffer = effectBuffers[key]; src.start(at);
    at += Math.min(0.6 * Math.max(...couches.map((l) => l[3] + l[4])), 420) / 1000;
  }
}
// Les fonds qu'on entend maintenant, et leur force. Les autres s'effacent, puis s'arrêtent.
const beds = new Map();
function setBeds(kind, wanted) {
  const tape = tapes[kind];
  if (!audio || !tape || !tape.data) return;
  const full = effectsHeard() ? gameVolume() / 100 : 0;
  for (const [name, level] of Object.entries(wanted)) {
    if (level <= 0 || !full || beds.has(name)) continue;
    const src = audio.createBufferSource(), gain = audio.createGain(), [from, long] = tape.fonds[name];
    src.buffer = tape.data; src.loop = true; src.loopStart = from + TAPE_INSIDE; src.loopEnd = from + TAPE_INSIDE + long;
    gain.gain.value = 0; src.connect(gain).connect(exit); src.start(0, src.loopStart);
    beds.set(name, { src, gain, goal: 0, quiet: 0 });
  }
  for (const [name, b] of beds) {
    const goal = (wanted[name] || 0) * full;
    if (Math.abs(goal - b.goal) > 0.004 || (goal === 0) !== (b.goal === 0)) { b.goal = goal; b.gain.gain.setTargetAtTime(goal, audio.currentTime, 0.33); }
    if (goal > 0) b.quiet = 0;
    else if (!b.quiet) b.quiet = audio.currentTime;
    else if (audio.currentTime - b.quiet > 2.5) { b.src.stop(); beds.delete(name); }
  }
}
// Un bruitage du jeu, si on a la partie sous les yeux.
const gameEffect = (...names) => { if (G.table && G.shown) playEffects(kindOf(G.table), names); };
function gameNews(notice, effect) { gameCall(notice, true); gameEffect(effect); }
// Une notification de la partie. Le bruitage qui dit la même chose (`told`) prend la
// place de son bip, mais une voix parle en plus de lui. Qui a coupé le jeu et l'a sous
// les yeux n'entend plus rien ; dans une autre fenêtre, elle le prévient encore.
function gameCall(notice, told) {
  const replaced = told && noticeWay(notice) !== 'voice' && effectsHeard();
  const muted = gameVolume() === 0 && !document.hidden && document.hasFocus();
  if (!G.table || !G.shown || !(replaced || muted)) beep(notice);
}

// --- Ce qui vient de se passer à la table ------------------------------------------------------------
// Les dernières secondes s'entendent.
const LAST_SECONDS = 5;
// Au poker, le timer part plus tôt : dix secondes avant la fin, ou à la moitié du temps
// quand il est court.
const TIMER_SECONDS = 10;
// Son battement double tout à la fin.
const URGENT_SECONDS = 2;
// Ce qu'on entend en passant d'une vue à l'autre, dans l'ordre.
function heardBetween(before, then, now, felt) {
  const was = stageOf(before), is = stageOf(now), { me } = now, out = [], brought = (f) => (f ? f.brought : 0);
  if (was === 'Waiting' && is !== 'Waiting') out.push('debut');
  if (is === 'Waiting') {
    if (was !== 'Waiting') return out;
    const more = now.seats.length - before.seats.length, paid = (t) => t.seats.filter((s) => s.paid).length;
    if (more) out.push(more > 0 ? 'rejoint' : 'quitte');
    if (kindOf(now) === 'Poker' && (paid(now) > paid(before) || brought(felt) > brought(then))) out.push('jetons');
  } else if (is === 'Over') {
    if (was !== 'Over') out.push(me !== null && now.stage.Over[0] === me ? 'victoire' : 'fin');
  } else if (is === 'Draw') drawCues(was === 'Draw' ? before.stage.Draw : null, now.stage.Draw, me, out);
  else if (is === 'Poker' && was === 'Poker') {
    const coming = (f) => (f ? f.coming.reduce((a, b) => a + b, 0) : 0);
    if (brought(felt) > brought(then) || coming(felt) > coming(then)) out.push('jetons');
    pokerCues(before.stage.Poker, now.stage.Poker, me, out);
  } else if (is === 'Poker') { out.push('distribue'); if (me !== null && now.stage.Poker.turn === me) out.push('a_toi'); }
  else if (is === 'Refuge') nightCues(was === 'Refuge' ? before.stage.Refuge : null, now.stage.Refuge, me, out);
  else if (is === 'Wolves') wolfCues(was === 'Wolves' ? before.stage.Wolves : null, now.stage.Wolves, me, out);
  return out;
}
function nightCues(before, now, me, out) {
  const mine = (all) => me !== null && all.includes(me);
  if (!before || before.phase !== now.phase) {
    if (now.phase === 'Roles' && me !== null) out.push(mine(now.blowers) ? 'souffleur' : 'flamme');
    else if (now.phase === 'Meeting') out.push(now.found !== null ? 'cendres' : 'cloche');
    else if (now.phase === 'Verdict') {
      // Un roulement, puis ce qu'on apprend.
      out.push('verdict');
      if (now.chased === null) out.push('personne'); else if (now.was_blower !== null) out.push(now.was_blower ? 'demasque' : 'innocent');
    }
    else if (now.phase === 'Over') out.push(me !== null && ['Chores', 'Chased'].includes(now.ending) !== mine(now.blowers) ? 'victoire' : 'fin');
  } else if (now.phase === 'Night') {
    if (mine(now.gone) && !mine(before.gone)) { out.push('eteinte'); return; }
    // Mon délai repart : je viens de souffler quelqu'un.
    if (mine(before.blowers) && now.breath > before.breath + 1000) out.push('souffle');
    if (now.flue !== before.flue) out.push('conduit');
    // Une corvée finie s'entend déjà dans sa carte (`chores.js`).
    if (now.trouble && !before.trouble) out.push(now.trouble === 'Storm' ? 'tempete' : 'bourrasque');
    if (!now.trouble && before.trouble) out.push('rallume');
    const held = (v) => v.held.filter(Boolean).length;
    if (now.trouble === 'Storm' && before.trouble === 'Storm' && held(now) !== held(before)) out.push(held(now) > held(before) ? 'volet' : 'lache');
  } else if (now.phase === 'Meeting' && now.voted.length > before.voted.length) out.push('vote');
}
function drawCues(before, now, me, out) {
  if (!before || before.round !== now.round || before.artist !== now.artist || before.phase !== now.phase) {
    out.push(now.phase === 'Choosing' ? (me === now.artist ? 'a_toi' : 'choisit') : now.phase === 'Drawing' ? 'crayon' : now.gains.length ? 'reponse' : 'personne');
    return;
  }
  // Une lettre s'est dévoilée. Quand je trouve, c'est tout le mot.
  const blanks = (d) => d.word.split('_').length;
  if (now.phase === 'Drawing' && !now.found.includes(me) && blanks(now) < blanks(before)) out.push('indice');
}
function pokerCues(before, now, me, out) {
  const mine = (v) => me !== null && v.turn === me;
  if (now.number !== before.number) {
    if (now.blinds[0] > before.blinds[0]) out.push('blindes');
    out.push('distribue');
    if (mine(now)) out.push('a_toi');
    return;
  }
  // Ce que vient de faire celui dont c'était le tour.
  if (before.turn !== null && (now.turn !== before.turn || now.over)) {
    const was = before.hands[before.turn], is = now.hands[before.turn];
    if (was && is) {
      if (is.status === 'Folded' && was.status !== 'Folded') out.push('couche');
      else if (is.status === 'AllIn' && was.status === 'Playing') out.push('tapis');
      else if (is.last && is.last !== 'Fold') out.push(is.last.Raise !== undefined ? 'relance' : is.last === 'Call' ? 'suit' : 'parole');
    }
  }
  const more = now.board.length - before.board.length, open = (h) => h.cards.length > 0 && h.cards[0] !== 255;
  if (more > 0) out.push(more >= 3 ? 'flop' : 'carte');
  if (now.hands.some((h, i) => i !== me && before.hands[i] && open(h) && !open(before.hands[i]))) out.push('montre');
  if (now.over && !before.over) out.push(me !== null && now.hands[me] && now.hands[me].won > 0 ? 'gagne' : 'ramasse');
  const gone = (v) => me !== null && !!v.hands[me] && v.hands[me].status === 'Out';
  if (gone(now) && !gone(before)) out.push('elimine');
  if (mine(now) && !mine(before)) out.push('a_toi');
}
// Le temps presse-t-il pour moi : qui dessine ou devine, qui doit jouer.
function hurries(t) {
  const stage = stageOf(t);
  if (stage === 'Refuge') { const v = t.stage.Refuge; return v.phase === 'Meeting' && t.me !== null && !v.gone.includes(t.me) && !v.voted.includes(t.me); }
  if (stage === 'Wolves') { const v = t.stage.Wolves; return v.may && !['Roles', 'Debate'].includes(v.phase); }
  return stage === 'Draw' ? t.stage.Draw.phase === 'Drawing' : stage === 'Poker' && t.me !== null && t.stage.Poker.turn === t.me;
}
// Ce que fait entendre l'horloge quand il ne reste plus que `secs` secondes, après `before`.
function timerSound(t, before, secs) {
  if (secs < 1 || !hurries(t)) return null;
  if (stageOf(t) !== 'Poker') return secs <= LAST_SECONDS ? 'tic' : null;
  const from = Math.min(TIMER_SECONDS, Math.floor(t.total / 2000));
  if (secs > from) return null;
  if (before > from) return 'chrono';
  return secs <= URGENT_SECONDS ? 'urgence' : secs <= LAST_SECONDS ? 'presse' : 'tic';
}

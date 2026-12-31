// « Loup-garou » : le village la nuit puis le jour, une carte par joueur, et ce que chacun
// peut y faire. Mêmes textes et mêmes écrans que `gui/wolves.rs`.
'use strict';

// Dans l'ordre des images de `village-roles.webp`, puis le dos des cartes.
const WOLF_ROLES = ['Villager', 'Wolf', 'Seer', 'Witch', 'Hunter', 'Cupid', 'Girl'];
const WOLF_SPECIAL = { Seer: 'seer', Witch: 'witch', Hunter: 'hunter', Cupid: 'cupid', Girl: 'girl' };
const WOLF_NAMES = { Villager: tr('Villageois'), Wolf: tr('Loup-garou'), Seer: tr('Voyante'), Witch: tr('Sorcière'), Hunter: tr('Chasseur'), Cupid: tr('Cupidon'), Girl: tr('Petite fille') };
const WOLF_TITLES = { Villager: tr('Tu es Villageois'), Wolf: tr('Tu es Loup-garou'), Seer: tr('Tu es la Voyante'), Witch: tr('Tu es la Sorcière'), Hunter: tr('Tu es le Chasseur'), Cupid: tr('Tu es Cupidon'), Girl: tr('Tu es la Petite fille') };
const WOLF_HINTS = {
  Villager: tr('Tu dors la nuit. Le jour, écoute bien et démasque les Loups-garous.'),
  Wolf: tr("Chaque nuit, dévore quelqu'un avec ta meute. Le jour, fais semblant de rien."),
  Seer: tr("Chaque nuit, tu découvres la carte de quelqu'un."),
  Witch: tr("Tu as deux potions, une seule fois chacune : l'une sauve, l'autre tue."),
  Hunter: tr("Si tu meurs, tu emportes quelqu'un avec toi."),
  Cupid: tr("La première nuit, tu unis deux amoureux. Si l'un meurt, l'autre aussi."),
  Girl: tr('Tu peux entrouvrir les yeux pendant que les Loups-garous choisissent.'),
};
const WOLF_CALLS = { Cupid: tr('Cupidon se réveille'), Lovers: tr('Les amoureux se reconnaissent'), Seer: tr('La Voyante se réveille'), Wolves: tr('Les Loups-garous se réveillent'), Witch: tr('La Sorcière se réveille') };
const WOLF_NIGHTS = ['Roles', 'Cupid', 'Lovers', 'Seer', 'Wolves', 'Witch'];
const hamlet = { picks: [], step: '', running: false, last: 0, turned: '', fell: ['', 0] };

const wolvesOn = () => !!G.table && G.shown && stageOf(G.table) === 'Wolves';
const hamletNight = (v) => WOLF_NIGHTS.includes(v.phase);
const perished = (v, i) => i !== null && v.dead.includes(i);
const cardOf = (v, i) => (v.known.find((k) => k[0] === i) || [])[1] || null;
const inLove = (v, i) => !!v.lovers && v.lovers.includes(i);
const wolfDeed = (what) => act({ Wolves: what });
function forgetVillage() { hamlet.picks = []; hamlet.step = hamlet.turned = ''; forgetOutside(); }

// Comme `wolves_for` et `cast` dans `zogmate-proto/src/wolves.rs`.
const wolvesFor = (s, n) => clamp(s.wolves || (n >= 16 ? 4 : n >= 12 ? 3 : n >= 7 ? 2 : 1), 1, Math.max(1, Math.floor((n - 1) / 3)));
function villageCast(s, n) {
  const wolves = wolvesFor(s, n), kept = Object.keys(WOLF_SPECIAL).filter((r) => s[WOLF_SPECIAL[r]]).slice(0, Math.max(0, n - wolves - 1));
  return { wolves, kept, plain: n - wolves - kept.length };
}

// Ce que cette nouvelle change. Rend la notification qui m'appelle, s'il y en a une.
function wolvesNews(now, then) {
  if (then && then.phase === now.phase && then.day === now.day) return '';
  if (['Roles', 'News', 'Over'].includes(now.phase)) return { Roles: 'gameturn', News: 'gamenew', Over: 'gameover' }[now.phase];
  return now.may ? 'gameturn' : '';
}
function wolvesState(v) {
  return v.phase === 'Over' ? tr('La partie est finie') : v.phase === 'Roles' ? tr('La nuit tombe sur le village') : hamletNight(v) ? tr`Nuit ${v.day}` : tr`Jour ${v.day}`;
}
function wolfCues(before, now, me, out) {
  if (before && before.phase === now.phase && before.day === now.day) {
    if (['Election', 'Vote'].includes(now.phase) && now.voted.length > before.voted.length) out.push('vote');
    return;
  }
  const night = hamletNight(now);
  if (night && now.phase !== 'Roles' && (!before || before.phase === 'Roles' || !hamletNight(before))) out.push('nuit');
  if (now.phase === 'Roles') { if (me !== null) out.push('carte'); }
  else if (now.phase === 'Wolves') out.push('loups');
  else if (night) { if (now.may) out.push('reveil'); }
  else if (now.phase === 'News') out.push(now.news.some((n) => n[1] === 'Shot') ? 'tir' : now.news.length ? 'mort' : 'aube');
  else if (now.phase === 'Over') out.push(me !== null && now.winners.includes(me) ? 'victoire' : 'fin');
  else { const cue = { Election: 'cloche', Vote: 'cloche', Elected: 'maire', Verdict: 'verdict', Hunter: 'mort' }[now.phase]; if (cue) out.push(cue); }
}

// Les règles, pour qui n'y a jamais joué.
function wolvesRules() {
  const fold = el('details', 'game-setup rf-rules');
  fold.append(el('summary', '', tr('Comment jouer')));
  for (const text of [
    tr('Des Loups-garous se cachent dans le village. Chaque nuit, ils choisissent ensemble une victime. Chaque jour, le village débat et vote pour éliminer un suspect.'),
    tr("Le village gagne quand il ne reste plus de Loups-garous. Eux gagnent quand il ne reste plus personne d'autre."),
    tr("La nuit, les micros se coupent tout seuls. Seuls les Loups-garous s'entendent entre eux."),
    tr('Les morts voient tout et parlent entre eux, mais les vivants ne les entendent plus.'),
    tr("Le maire a deux voix. S'il meurt, il choisit qui le remplace."),
    tr('Si les deux amoureux sont de camps opposés, ils gagnent en restant les deux derniers en vie.'),
  ]) fold.append(el('p', '', text));
  const list = el('div', 'vl-roles');
  for (const role of WOLF_ROLES) { const one = el('div'); one.append(roleFace(role), el('b', '', WOLF_NAMES[role]), el('span', '', WOLF_HINTS[role])); list.append(one); }
  fold.append(list);
  return fold;
}
function roleCard(role, cls = '') {
  const node = el('i', `vl-card ${cls}`), n = role ? WOLF_ROLES.indexOf(role) : WOLF_ROLES.length;
  node.style.backgroundPosition = `${n % 4 / 3 * 100}% ${Math.floor(n / 4) * 100}%`;
  if (role) { node.setAttribute('role', 'img'); node.setAttribute('aria-label', WOLF_NAMES[role]); node.title = WOLF_NAMES[role]; }
  return node;
}
// Le visage d'un rôle, en médaillon : une carte entière serait illisible en petit.
function roleFace(role, cls = '') {
  const node = el('i', `vl-face ${cls}`);
  node.style.backgroundPositionX = `${WOLF_ROLES.indexOf(role) / (WOLF_ROLES.length - 1) * 100}%`;
  node.setAttribute('role', 'img'); node.setAttribute('aria-label', WOLF_NAMES[role]); node.title = WOLF_NAMES[role];
  return node;
}
// Une grande carte, qui se retourne la première fois qu'on la voit.
function bigCard(role) {
  const box = el('div', 'vl-big'), turn = el('div', 'vl-turn'), front = roleCard(role, 'front'), key = `${hamlet.step} ${role}`;
  front.append(el('b', '', WOLF_NAMES[role]), el('i', 'shine')); turn.append(roleCard(null, 'back'), front); box.append(turn);
  if (hamlet.turned !== key) { hamlet.turned = key; if (!still()) box.classList.add('flips'); }
  return box;
}
// Les réglages : les Loups-garous, les rôles à cocher, puis le jour.
function wolvesSetup(t, s, box, pills, change) {
  const n = Math.max(GAME_LEAST.Wolves, t.seats.length), cast = villageCast(s, n), yes = [[true, tr('Oui')], [false, tr('Non')]];
  pills(tr('Loups-garous'), tr("Jamais plus d'un pour deux autres joueurs"), 'wolves', [[0, tr`Auto (${wolvesFor({ wolves: 0 }, n)})`], ...[1, 2, 3, 4, 5].map((k) => [k, String(k)])]);
  const row = el('div', 'vl-pick'); row.setAttribute('role', 'group'); row.setAttribute('aria-label', tr('Rôles'));
  for (const [role, key] of Object.entries(WOLF_SPECIAL)) {
    const b = el('button', s[key] ? 'on' : ''); b.type = 'button'; b.title = WOLF_HINTS[role]; b.setAttribute('aria-pressed', s[key]);
    b.append(roleCard(role), el('span', '', WOLF_NAMES[role])); b.onclick = () => change({ [key]: !s[key] }); row.append(b);
  }
  box.append(el('b', '', tr('Rôles')), el('span', 'muted small', castText(cast, n)), row);
  pills(tr('Élire un maire'), tr('Sa voix compte double'), 'mayor', yes);
  pills(tr('Révéler les rôles'), tr('Montre la carte de qui meurt'), 'reveal', yes);
  pills(tr('Temps de débat'), tr('Le village peut voter plus tôt'), 'talk', [60, 120, 180, 300].map((k) => [k, turnLabel(k)]));
}
const castText = ({ wolves, kept, plain }, n) => tr`À ${n} joueurs : ${[tr`${wolves} × Loup-garou`, ...kept.map((r) => WOLF_NAMES[r]), tr`${plain} × Villageois`].join(', ')}`;

// --- L'écran -------------------------------------------------------------------------------------------
function renderWolves() {
  const t = G.table, v = t.stage.Wolves, n = G.nodes, { body } = n, step = `${t.id} ${v.phase} ${v.day}`;
  if (hamlet.step !== step) { hamlet.step = step; hamlet.picks = []; }
  hamlet.picks = hamlet.picks.filter((i) => !perished(v, i));
  if (!n.room) {
    n.said = {}; body.textContent = ''; n.faces = [];
    n.back = el('canvas', 'rf-room'); n.room = el('canvas', 'rf-room');
    for (const c of [n.back, n.room]) { c.setAttribute('aria-hidden', 'true'); body.append(c); }
    warmVillage();
  }
  const day = !hamletNight(v) && !(v.phase === 'Over' && v.ending !== 'Village' && v.ending !== 'Lovers');
  body.className = `game-body refuge village ${day ? 'day' : 'dark'}`;
  hamlet.day = day; hamlet.red = v.phase === 'Wolves' || v.phase === 'Over' && v.ending === 'Wolves';
  // Un clic en cours : la page attend qu'il finisse, sinon le bouton disparaîtrait sous le doigt.
  if (night.pressed && body.querySelector('.rf-page')) return;
  once('page', [v, hamlet.picks, t.me, hosting(), t.seats.map((s) => [s.name, s.here])], () => {
    const old = body.querySelector('.rf-page'), fresh = n.step !== step, focus = document.activeElement?.dataset?.seat, scroll = old ? old.scrollTop : 0;
    n.step = step; n.faces = [];
    const page = v.phase === 'Roles' ? rolesPage(t, v) : v.phase === 'Over' ? endPage(t, v) : scenePage(t, v);
    if (old) old.replaceWith(page); else n.back.after(page);
    page.scrollTop = scroll;
    if (fresh) move(page, [{ opacity: 0, scale: 0.96 }, { opacity: 1, scale: 1 }], 420);
    if (focus !== undefined) page.querySelector(`[data-seat="${focus}"]`)?.focus({ preventScroll: true });
  });
  layVillage();
  if (!hamlet.running) { hamlet.running = true; requestAnimationFrame(drawVillage); }
  tickGame();
}
function drawVillage(stamp) {
  if (!wolvesOn() || !G.nodes || !G.nodes.room) { hamlet.running = false; return; }
  requestAnimationFrame(drawVillage);
  const canvas = G.nodes.room, W = canvas.clientWidth, H = canvas.clientHeight;
  if (!W || !H || stamp - hamlet.last < (still() ? 150 : 31)) return;
  hamlet.last = stamp;
  const ratio = Math.min(2, devicePixelRatio || 1), w = Math.round(W * ratio), h = Math.round(H * ratio);
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
  const g = canvas.getContext('2d');
  g.setTransform(ratio, 0, 0, ratio, 0, 0); g.imageSmoothingQuality = 'high'; g.clearRect(0, 0, W, H);
  // Le décor n'a pas besoin de toute la finesse de l'écran.
  const back = G.nodes.back, fine = Math.min(ratio, 1.5), bw = Math.round(W * fine), bh = Math.round(H * fine);
  if (back.width !== bw || back.height !== bh) { back.width = bw; back.height = bh; }
  const b = back.getContext('2d'); b.setTransform(fine, 0, 0, fine, 0, 0);
  paintVillage(b, W, H, stamp / 1000, hamlet.day, hamlet.red);
  paintFaces(g, W, H, ratio, still() ? 0 : stamp / 1000);
}
// Autant de colonnes qu'il faut pour les cartes les plus grandes.
function layVillage() {
  const grid = G.nodes.body.querySelector('.rf-votes'); if (!grid) return;
  const W = grid.clientWidth, H = grid.clientHeight, count = grid.childElementCount, gap = 10;
  let best = [0, 1, 0, 0];
  for (let cols = 1; cols <= count; cols++) {
    const rows = Math.ceil(count / cols), w = Math.min(230, (W - gap * (cols - 1)) / cols), h = Math.min(210, (H - gap * (rows - 1)) / rows), good = Math.min(w, h * 1.15);
    if (good >= best[0]) best = [good, cols, w, h];
  }
  // Un pixel de moins : l'arrondi ne renvoie pas la dernière carte à la ligne.
  grid.style.setProperty('--w', `${best[2] - 1}px`); grid.style.setProperty('--h', `${best[3]}px`);
}
for (const end of ['pointerup', 'pointercancel']) addEventListener(end, () => setTimeout(() => { if (wolvesOn() && G.nodes) renderWolves(); }), true);

const wolfButton = (label, what, main = true, on = true) => { const b = el('button', main ? 'primary' : '', label); b.type = 'button'; b.disabled = !on; b.onclick = () => wolfDeed(what); return b; };

function rolesPage(t, v) {
  const page = el('div', 'rf-page vl-page'), pack = v.known.filter(([i, r]) => r === 'Wolf' && i !== t.me).map((k) => k[0]);
  if (t.me === null || !v.role) { page.append(el('h2', '', tr('La nuit tombe sur le village')), el('p', 'rf-note', tr('Chacun découvre son rôle.')), bigCard('Villager')); return page; }
  page.append(el('h2', v.role === 'Wolf' ? 'danger' : 'gold', WOLF_TITLES[v.role]), bigCard(v.role), el('p', 'rf-note', WOLF_HINTS[v.role]));
  if (pack.length) page.append(el('p', '', tr`Ta meute : ${pack.map(seatName).join(', ')}`));
  if (v.may) { const row = el('div', 'rf-choose'); row.append(wolfButton(tr("J'ai lu ma carte"), 'Ready')); page.append(row); }
  else page.append(el('p', '', tr('On attend que tout le monde ait lu la sienne.')));
  return page;
}

// Ce qui se joue : un titre, une aide, qui l'on peut choisir et les boutons.
function wolfScene(t, v) {
  const me = t.me, [a, b] = hamlet.picks, name = seatName, out = me === null || (perished(v, me) && v.acting !== me), mine = v.acting === me;
  const pick = (what, label, none) => wolfButton(a === undefined ? none || tr("Choisis quelqu'un") : label(name(a)), a === undefined ? null : what(a), true, a !== undefined);
  const watch = me === null ? tr('Tu regardes cette partie.') : out ? tr('Tu es mort : tu vois tout, mais tu ne joues plus.') : '';
  const others = (i) => i !== me;
  switch (v.phase) {
    case 'Cupid': if (v.may) return { title: tr('Cupidon, choisis deux amoureux'), sub: tr("Si l'un meurt, l'autre aussi. Tu peux te choisir."), count: 2, can: () => true, row: [wolfButton(b === undefined ? tr('Choisis deux personnes') : tr`Unir ${name(a)} et ${name(b)}`, { Pair: [a, b] }, true, b !== undefined)] }; break;
    case 'Lovers': if (!out && inLove(v, me)) { const other = v.lovers.find((i) => i !== me); return { title: tr`Vous êtes amoureux, ${name(other)} et toi`, sub: tr("Si l'un de vous meurt, l'autre aussi. Vous êtes seuls à vous entendre."), only: v.lovers }; } break;
    case 'Seer':
      if (v.shown !== null) { const role = cardOf(v, v.shown); return { title: `${name(v.shown)} : ${WOLF_NAMES[role]}`, sub: tr('Garde-le pour toi, ou pas.'), card: role }; }
      if (v.may) return { title: tr('Voyante, quelle carte veux-tu voir ?'), sub: tr('Toi seul la verras.'), count: 1, can: (i) => others(i) && !cardOf(v, i), row: [pick((i) => ({ See: i }), (who) => tr`Voir la carte de ${who}`)] };
      break;
    case 'Wolves':
      if (!out && v.role === 'Wolf') return { title: tr('Loups-garous, choisissez votre victime'), sub: v.known.filter(([i, r]) => r === 'Wolf' && !perished(v, i)).length > 1 ? tr("Mettez-vous d'accord : vous êtes seuls à vous entendre.") : tr("Tu peux changer d'avis jusqu'au dernier moment."), can: (i) => cardOf(v, i) !== 'Wolf', now: (i) => wolfDeed({ Mark: i }), on: (i) => v.marks.some(([from, to]) => from === me && to === i) };
      if (!out && v.role === 'Girl') {
        const seen = v.glimpse;
        if (seen && seen.Wolf !== undefined) return { title: tr`Tu as reconnu ${name(seen.Wolf)}`, sub: tr('Loup-garou ! Referme vite les yeux.'), only: [seen.Wolf] };
        if (seen) return { title: seen === 'Caught' ? tr("Les Loups-garous t'ont vue !") : tr("Il fait trop noir, tu n'as rien vu"), sub: seen === 'Caught' ? tr('Ils savent maintenant qui tu es.') : tr('Tu refermes les yeux.'), card: 'Girl' };
        return { title: tr('Les Loups-garous se réveillent'), sub: tr("Une chance sur trois d'en reconnaître un, une sur six qu'ils te voient."), card: 'Girl', row: [wolfButton(tr('Entrouvrir les yeux'), 'Spy')] };
      }
      break;
    case 'Witch':
      if (v.may) {
        const row = [];
        if (v.heal && v.victim !== null) row.push(wolfButton(tr`Sauver ${name(v.victim)}`, 'Heal'));
        if (v.poison) row.push(wolfButton(a === undefined ? tr('Empoisonner…') : tr`Empoisonner ${name(a)}`, { Poison: a }, false, a !== undefined));
        row.push(wolfButton(tr('Me rendormir'), 'Sleep', false));
        return { title: v.healed ? tr`${name(v.victim)} est hors de danger` : v.victim !== null ? tr`Cette nuit, les Loups-garous dévorent ${name(v.victim)}` : v.heal ? tr("Cette nuit, personne n'est attaqué") : tr('Sorcière, il te reste une potion'), sub: v.poison ? tr("Touche quelqu'un pour l'empoisonner, ou rendors-toi.") : tr("Chaque potion ne sert qu'une fois."), count: v.poison ? 1 : 0, can: others, row, hot: v.healed ? null : v.victim };
      }
      break;
    case 'News': {
      const lines = v.news.map(([i, fate]) => ({ Night: tr`${name(i)} n'a pas passé la nuit`, Vote: tr`Le village élimine ${name(i)}`, Shot: tr`Le Chasseur emporte ${name(i)}`, Grief: tr`${name(i)} meurt de chagrin`, Left: tr`${name(i)} a quitté le village` }[fate]));
      return { title: lines.length ? lines.join('. ') : tr("Personne n'est mort cette nuit"), sub: watch || (lines.length ? '' : tr('Le village se réveille au complet.')), only: v.news.map((x) => x[0]), card: lines.length ? null : 'Villager' };
    }
    case 'Election': return { title: tr('Élisez votre maire'), sub: watch || (v.may ? tr('Sa voix comptera double à chaque vote.') : tr('Tu as voté. On attend les autres.')), count: v.may ? 1 : 0, can: () => true, row: v.may ? [pick((i) => ({ Vote: i }), (who) => tr`Voter pour ${who}`), wolfButton(tr('Voter blanc'), { Vote: null }, false)] : [] };
    case 'Elected': return { title: tr`${name(v.mayor)} devient maire`, sub: tr('Sa voix compte double.'), only: [v.mayor], votes: v.ballots.length > 0 };
    case 'Debate': {
      const alive = t.seats.filter((s, i) => !perished(v, i) && s.here).length;
      return { title: tr('Le village débat'), sub: watch || (v.may ? tr('Qui est Loup-garou ? Parlez-en, puis passez au vote.') : tr('On vote dès que plus de la moitié du village est prête.')), row: v.may ? [wolfButton(tr`Passer au vote (${v.voted.length} sur ${alive})`, 'Ready')] : [], ready: true };
    }
    case 'Vote': return { title: tr('Qui faut-il éliminer ?'), sub: watch || (v.may ? tr('À égalité, personne ne meurt.') : tr('Tu as voté. On attend les autres.')), count: v.may ? 1 : 0, can: others, row: v.may ? [pick((i) => ({ Vote: i }), (who) => tr`Voter contre ${who}`), wolfButton(tr('Voter blanc'), { Vote: null }, false)] : [] };
    case 'Verdict': {
      const role = v.chased === null ? null : cardOf(v, v.chased);
      return { title: v.chased === null ? tr("Personne n'est éliminé") : role ? tr`Le village élimine ${name(v.chased)} : ${WOLF_NAMES[role]}` : tr`Le village élimine ${name(v.chased)}`, sub: tr('Les voix de chacun sont sous les noms'), votes: true, hot: v.chased };
    }
    case 'Hunter': return mine ? { title: tr('Chasseur, qui emportes-tu ?'), sub: tr('Il te reste une dernière flèche.'), count: 1, can: () => true, row: [pick((i) => ({ Shoot: i }), (who) => tr`Tirer sur ${who}`), wolfButton(tr('Ne pas tirer'), { Shoot: null }, false)] } : { title: tr`${name(v.acting)} était le Chasseur`, sub: tr('Une dernière flèche va partir…'), hot: v.acting };
    case 'Heir': return mine ? { title: tr('Qui sera maire après toi ?'), sub: tr('Sa voix comptera double à chaque vote.'), count: 1, can: () => true, row: [pick((i) => ({ Heir: i }), (who) => tr`Nommer ${who}`)] } : { title: tr`${name(v.acting)} choisit qui sera maire`, sub: watch, hot: v.acting };
  }
  // La nuit, sans rien à faire : on dort. Les morts, eux, voient tout le village.
  if (out && me !== null) return { title: WOLF_CALLS[v.phase], sub: watch };
  return { title: tr('Le village dort'), sub: me === null ? watch : tr('Ferme les yeux et attends le matin.'), call: WOLF_CALLS[v.phase], sleep: true };
}
function scenePage(t, v) {
  const s = wolfScene(t, v), page = el('div', 'rf-page meet vl-page');
  page.append(el('h2', '', s.title)); if (s.sub) page.append(el('p', '', s.sub));
  if (s.sleep) { page.classList.add('sleep'); page.append(el('p', 'vl-call', s.call)); if (t.me !== null && v.role) page.append(myCard(t, v)); }
  else if (s.card && !s.only?.length) page.append(bigCard(s.card));
  else {
    const grid = el('div', 'rf-votes');
    t.seats.forEach((seat, i) => { if (!s.only || s.only.includes(i)) grid.append(villager(t, v, s, seat, i)); });
    page.append(grid);
  }
  if (s.row && s.row.length) { const row = el('div', 'rf-choose'); row.append(...s.row); page.append(row); }
  return page;
}
// Mon rôle, pour qui l'aurait oublié en dormant.
function myCard(t, v) {
  const chip = el('div', 'vl-me'); chip.title = WOLF_HINTS[v.role];
  chip.append(roleFace(v.role), el('span', '', WOLF_NAMES[v.role]));
  if (inLove(v, t.me)) chip.append(icon('heart', 16, 'vl-love', tr('Amoureux')));
  return chip;
}
function villager(t, v, s, seat, i) {
  const dead = perished(v, i), fresh = s.only || s.hot === i, may = (s.count || s.now) && !dead && s.can(i), chosen = hamlet.picks.includes(i) || !!(s.on && s.on(i));
  const card = el(may ? 'button' : 'div', 'rf-vote' + (dead && !fresh ? ' out' : '') + (chosen || s.hot === i ? ' on' : '')), foot = el('span', ''), role = cardOf(v, i);
  card.dataset.seat = i;
  if (may) {
    card.type = 'button'; card.setAttribute('aria-pressed', chosen);
    card.onclick = () => {
      if (s.now) return s.now(i);
      hamlet.picks = hamlet.picks.includes(i) ? hamlet.picks.filter((p) => p !== i) : [...hamlet.picks, i].slice(-s.count);
      renderWolves();
    };
  }
  const faces = v.marks.length ? v.marks : s.votes ? v.ballots : [];
  for (const [from, to] of faces) if (to === i) { const a = gameFace(from, 20); a.title = seatName(from); foot.append(a); }
  if (foot.childElementCount > 5) foot.classList.add('tight');
  if (!faces.length) {
    if (dead) foot.textContent = role ? WOLF_NAMES[role] : tr('Mort');
    else if (v.voted.includes(i)) { foot.textContent = s.ready ? tr('Prêt à voter') : tr('A voté'); foot.className = 'green'; }
    else if (role && i !== t.me) foot.textContent = WOLF_NAMES[role];
  }
  // Qui vient de mourir tombe sous nos yeux, puis sa tombe sort de terre.
  const fate = v.phase === 'News' && (v.news.find((x) => x[0] === i) || [])[1];
  if (fate && hamlet.fell[0] !== hamlet.step) hamlet.fell = [hamlet.step, performance.now()];
  if (fate) { card.classList.add('fell'); if (fate === 'Night') card.append(claws()); }
  card.append(face(i, dead && !fresh, fate ? still() ? 1 : hamlet.fell[1] : 0), el('b', 'clip' + (role === 'Wolf' ? ' danger' : ''), seat.name), foot);
  if (role) card.append(roleFace(role, 'mini'));
  const marks = el('div', 'vl-marks');
  if (v.mayor === i) marks.append(icon('crown', 18, 'gold', tr('Maire')));
  if (inLove(v, i)) marks.append(icon('heart', 17, 'vl-love', tr('Amoureux')));
  card.append(marks);
  return card;
}

// Trois coups de griffe.
function claws() {
  const node = el('div', 'vl-claws'); node.setAttribute('aria-hidden', 'true');
  node.innerHTML = `<svg viewBox="0 0 100 100" preserveAspectRatio="none">${[18, 42, 66].map((x) => `<path d="M${x + 14} 6Q${x + 12} 50 ${x - 6} 94Q${x + 3} 52 ${x + 14} 6Z"/>`).join('')}</svg>`;
  return node;
}

// --- La fin --------------------------------------------------------------------------------------------
function endPage(t, v) {
  const page = el('div', 'rf-page meet vl-page vl-end'), won = v.ending === 'Village' || v.ending === 'Lovers';
  const [title, why] = {
    Village: [tr('Le village gagne !'), tr('Plus aucun Loup-garou ne rôde.')], Wolves: [tr('Les Loups-garous gagnent !'), tr('Le village ne peut plus leur résister.')],
    Lovers: [tr('Les amoureux gagnent !'), tr('Seuls au monde, et de camps opposés.')], Nobody: [tr('Personne ne gagne'), tr('Il ne reste plus personne au village.')],
  }[v.ending];
  page.append(el('h2', won ? 'gold' : 'danger', title), el('p', '', `${why} ${potText(t)}`.trim()));
  const grid = el('div', 'rf-votes'), order = t.seats.map((_, i) => i).sort((a, b) => v.winners.includes(b) - v.winners.includes(a));
  for (const i of order) {
    const role = cardOf(v, i), card = el('div', 'rf-vote' + (v.winners.includes(i) ? ' won' : '')), marks = el('div', 'vl-marks'); card.dataset.seat = i;
    card.append(face(i, perished(v, i) && !v.winners.includes(i)), el('b', 'clip' + (role === 'Wolf' ? ' danger' : ''), seatName(i)), el('span', '', WOLF_NAMES[role] || ''));
    if (role) card.append(roleFace(role, 'mini'));
    if (v.winners.includes(i)) marks.append(icon('trophy', 18, 'gold', tr('A gagné')));
    if (inLove(v, i)) marks.append(icon('heart', 17, 'vl-love', tr('Amoureux')));
    card.append(marks); grid.append(card);
  }
  page.append(grid);
  if (hosting()) { const b = el('button', 'primary big with-icon'); b.type = 'button'; b.append(icon('refresh', 20), tr('Rejouer')); b.onclick = () => act('Again'); page.append(b); }
  else page.append(el('p', '', tr('Le gérant de la partie peut en relancer une.')));
  return page;
}

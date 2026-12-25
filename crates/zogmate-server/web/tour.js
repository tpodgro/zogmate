'use strict';
// La visite guidée : une bulle montre chaque partie du lobby. Une petite carte
// la propose une fois ; elle ne démarre que si on la demande.

const tour = { step: 0, veil: null, before: null };

// Les étapes : ce qu'on éclaire, le titre, le texte. Sur téléphone, celle du
// partage d'écran saute.
function tourSteps() {
  const hand = phone(), other = [...document.querySelectorAll('#spots .spot')].find((b) => b.dataset.name !== tr('Toi'));
  return [
    [$('stage'), tr('Le lobby'), tr("Chaque flamme est une personne. Quand elle s'anime, elle parle.")],
    [hand ? $('dock-mic') : $('app').querySelector('footer'), tr('Ta voix'), tr("Coupe ton micro ou le son d'un clic. Ta flamme bouge quand on t'entend.")],
    [hand ? $('btn-tree') : $('tree'), tr('Les canaux'), tr("Chaque canal est une pièce. Clique pour y entrer : on s'entend entre personnes du même canal.")],
    [other || $('stage'), tr('Les autres'), tr("Clique sur quelqu'un pour régler son volume, lui chuchoter ou lui écrire.")],
    ...(hand || $('btn-share').hidden ? [] : [[$('btn-share'), tr('Ton écran'), tr("Montre un jeu ou tout ton écran. La bande s'installe devant pour regarder.")]]),
    [hand ? $('dock-chat') : $('app').classList.contains('no-panel') ? $('btn-panel') : $('panel'), tr('Le tchat'), tr('Messages, membres et infos du canal sont ici. Ferme-le, une pastille compte les nouveaux messages.')],
  ];
}
const tourSeen = () => store.set('toured', true);

function startTour() {
  tourSeen();
  $('tour-offer')?.remove();
  closeMenu(); closeCard();
  if (phone()) { showTree(false); setNav(true); } else if ($('app').classList.contains('reading')) return;
  tour.step = 0;
  tour.before = document.activeElement;
  const veil = el('div', 'tour'), bubble = el('div', 'tour-step');
  bubble.setAttribute('role', 'dialog'); bubble.setAttribute('aria-live', 'polite');
  veil.append(el('div', 'tour-hole'), bubble);
  tour.veil?.remove();
  tour.veil = veil;
  document.body.append(veil);
  showStep();
}
function endTour() {
  tour.veil?.remove();
  tour.veil = null;
  tour.before?.focus?.({ preventScroll: true });
}
function moveTour(by) {
  const next = tour.step + by;
  if (next >= tourSteps().length) return endTour();
  tour.step = Math.max(0, next);
  showStep();
}
function showStep() {
  const steps = tourSteps(), [, title, text] = steps[tour.step], last = tour.step === steps.length - 1, bubble = tour.veil.lastChild;
  const head = el('h3', '', title), dots = el('div', 'tour-dots'), foot = el('div', 'row');
  head.append(el('small', '', tr`${tour.step + 1} sur ${steps.length}`));
  steps.forEach((_, i) => dots.append(el('i', i === tour.step ? 'here' : i < tour.step ? 'done' : '')));
  const button = (label, cls, fn) => { const b = el('button', cls, label); b.type = 'button'; b.onclick = fn; foot.append(b); return b; };
  button(last ? tr('Fermer') : tr('Passer'), 'skip', endTour);
  if (tour.step) button(tr('Précédent'), 'back', () => moveTour(-1));
  const go = button(last ? tr('Terminer') : tr('Suivant'), 'primary', () => moveTour(1));
  bubble.setAttribute('aria-label', title);
  bubble.replaceChildren(head, el('p', '', text), dots, foot);
  placeTour();
  go.focus({ preventScroll: true });
}
// La bulle se pose à côté de ce qu'elle montre, toujours dans la page ; sur
// téléphone elle reste en bas, sauf si ce qu'on montre y est.
function placeTour() {
  if (!tour.veil) return;
  const [node] = tourSteps()[tour.step], r = node.getBoundingClientRect(), W = innerWidth, H = innerHeight, gap = 18;
  const x = Math.max(4, r.left - 6), y = Math.max(4, r.top - 6), w = Math.min(W - 4, r.right + 6) - x, h = Math.min(H - 4, r.bottom + 6) - y;
  const [hole, bubble] = tour.veil.children, bw = bubble.offsetWidth, bh = bubble.offsetHeight;
  Object.assign(hole.style, { left: x + 'px', top: y + 'px', width: w + 'px', height: h + 'px' });
  const between = (v, low, high) => Math.max(low, Math.min(high, v));
  const beside = between(y + h / 2 - bh / 2, 12, H - bh - 12), above = between(x + w / 2 - bw / 2, 12, W - bw - 12);
  let at;
  if (phone()) at = [12, y + h / 2 > H / 2 && y > bh + 26 ? y - bh - 14 : H - bh - 12];
  else if (x + w + gap + bw < W - 12) at = [x + w + gap, beside];
  else if (x - gap - bw > 12) at = [x - gap - bw, beside];
  else if (y + h + gap + bh < H - 12) at = [above, y + h + gap];
  else if (y - gap - bh > 12) at = [above, y - gap - bh];
  else at = [above, between(y + h - bh - 24, 12, H - bh - 12)];
  bubble.style.left = at[0] + 'px'; bubble.style.top = at[1] + 'px';
}
addEventListener('resize', placeTour);
document.addEventListener('keydown', (e) => {
  if (!tour.veil) return;
  const go = { ArrowRight: () => moveTour(1), ArrowLeft: () => moveTour(-1), Escape: endTour }[e.key];
  if (go) { e.preventDefault(); e.stopPropagation(); go(); }
}, true);

// Une petite carte dans le lobby : un visage, une question, deux réponses.
function stageCard(id, title, text, main, go, later) {
  const me = S.clients.get(S.me), box = el('div', 'stage-card'), line = el('div', 'row'), words = el('div', 'grow'), foot = el('div', 'row');
  box.id = id;
  words.append(el('b', '', title), el('div', 'muted', text));
  line.append(avatar(me ? me.nickname : '', 44, me && me.identity), words);
  for (const [label, cls, fn] of [[tr('Plus tard'), 'ghost', later], [main, 'primary', go]]) {
    const b = el('button', cls, label); b.type = 'button';
    b.onclick = () => { box.remove(); fn(); };
    foot.append(b);
  }
  box.append(line, foot);
  $('stage-cards').append(box);
}
// Une carte à la fois : le micro d'abord, la visite ensuite.
const offering = setInterval(() => {
  if (store.get('toured', false)) return clearInterval(offering);
  if (tour.veil || $('app').hidden || !$('modal').hidden || !S.clients.has(S.me) || !$('stage').offsetParent || $('stage-cards').firstChild || (mic && !S.settings.micChecked)) return;
  stageCard('tour-offer', tr('Envie de faire le tour ?'), phone() ? tr('Une minute, cinq étapes.') : tr('Une minute, six étapes.'), tr('Faire la visite'), startTour, tourSeen);
}, 1500);

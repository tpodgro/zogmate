// Les mouvements de l'interface, les mêmes que `motion.rs`. Chacun répond à une
// question : mon clic a-t-il compté, qui arrive, où est parti mon message ? Ils
// se taisent avec « Réduire les animations ». Chargé avant app.js, qui l'appelle.
'use strict';

// Changement d'état ; déplacement, compteur qui naît ; une flamme qui prend, qui
// s'éteint. Le survol et l'appui (120 ms) sont dans style.css.
const NORMAL = 220, AMPLE = 450, KINDLE = 550, FADE_OUT = 340;
// Ce qui arrive rebondit un peu ; ce qui se déplace ou s'en va freine.
const SPRING = 'cubic-bezier(.3, 1.5, .5, 1)', GLIDE = 'cubic-bezier(.2, .8, .2, 1)';

// Le réglage vaut aussi pour les mouvements de style.css.
function tellCalm() { document.documentElement.classList.toggle('calm', still()); }

// Les listes sont redessinées en entier : un mouvement a donc un nom et une heure
// de départ, et reprend où il en était sur le nouvel élément.
const started = new Map();
function kick(name) {
  if (still()) return;
  if (started.size > 200) for (const [k, at] of started) if (performance.now() - at > 5000) started.delete(k);
  started.set(name, performance.now());
}
const since = (name) => (started.has(name) ? performance.now() - started.get(name) : Infinity);
function resume(name, node, frames, ms, easing = GLIDE, more = {}) {
  const at = since(name);
  if (!node || at >= ms || still()) return null;
  const run = node.animate(frames, { duration: ms, easing, ...more });
  run.currentTime = at;
  return run;
}
function move(node, frames, ms, easing = GLIDE) { return node && !still() ? node.animate(frames, { duration: ms, easing }) : null; }

const pop = (node, by = 1.3, ms = AMPLE) => move(node, [{ scale: 1 }, { scale: by, offset: 0.35 }, { scale: 1 }], ms, 'ease-out');
// Un « non » de la tête : ce qui était tapé reste.
const shake = (node) => move(node, [0, 7, -6, 4, -3, 1, 0].map((x) => ({ translate: x + 'px 0' })), 360, 'ease-out');
// L'icône d'un bouton qui change d'état.
const flipped = (button) => move(button.querySelector('.ic svg'), [{ scale: 0.6 }, { scale: 1 }], NORMAL, SPRING);

// Le fond de ce qui est choisi glisse depuis l'ancien choix. `before` se lit avant
// de redessiner la liste, `after` une fois qu'elle est refaite.
const slides = new Map();
function chosen(list, selector) {
  const node = list.querySelector(selector);
  return node && { key: node.dataset.slide, box: node.getBoundingClientRect() };
}
function slide(list, selector, before) {
  const node = list.querySelector(selector), name = 'choix-' + list.id;
  if (!node) return;
  if (before && before.key !== node.dataset.slide && before.box.width) { slides.set(name, before.box); kick(name); }
  if (since(name) >= NORMAL) return;
  const from = slides.get(name), to = node.getBoundingClientRect();
  resume(name, node, [
    { translate: `${from.left - to.left}px ${from.top - to.top}px`, width: from.width + 'px', height: from.height + 'px' },
    { translate: '0 0', width: to.width + 'px', height: to.height + 'px' },
  ], NORMAL, GLIDE, { pseudoElement: '::before' });
}

// Un compteur : il naît, puis gonfle à chaque nouvelle valeur.
const counts = new Map();
function counted(name, node, n) {
  const old = counts.get(name) || 0;
  counts.set(name, n);
  if (n > old) kick('compte-' + name);
  if (!node || !n) return;
  if (n === 1) resume('compte-' + name, node, [{ scale: 0 }, { scale: 1 }], AMPLE, SPRING);
  else resume('compte-' + name, node, [{ scale: 1 }, { scale: 1.3, offset: 0.35 }, { scale: 1 }], AMPLE, 'ease-out');
}

// Une flamme qui prend (`dir` 1) ou qui s'éteint (-1), à la place de son image. Le
// contour est recalculé à chaque image : elle n'est jamais étirée.
function kindle(av, mood, dir, name, ms, late = 0) {
  if (since(name) >= ms || still()) return;
  const { key, shape, color, skin } = av.dataset, form = flameForm(key, +shape, skin);
  const canvas = el('canvas', 'kindle'), g = canvas.getContext('2d'), size = parseFloat(av.style.getPropertyValue('--size')) || 26, dots = Math.min(2, devicePixelRatio || 1);
  // De la place autour : une mèche dépasse du cadre.
  const edge = size * 0.25;
  canvas.width = canvas.height = Math.round(size * 1.5 * dots);
  canvas.setAttribute('aria-hidden', 'true');
  av.classList.add('kindling');
  av.append(canvas);
  const draw = () => {
    const at = since(name);
    if (at >= ms) { if (dir > 0) { canvas.remove(); av.classList.remove('kindling'); } return; }
    const k = clamp((at / ms - late) / (1 - late)), life = dir > 0 ? 1 - (1 - k) ** 3 : 1 - k;
    g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, canvas.width, canvas.height); g.setTransform(dots, 0, 0, dots, edge * dots, edge * dots);
    // Le même cadre que `flameSvg`.
    paintFlame(g, size * 0.497, size * 1.011, size * 1.111, { form, now: { t: 0, life: Math.max(0.02, life), level: 0, pose: POSES[mood] }, mood, color: dimmed(color, mood), gaze: {} });
    if (canvas.isConnected) requestAnimationFrame(draw);
  };
  draw();
  requestAnimationFrame(draw);
}

// Qui arrive dans un canal : sa ligne s'ouvre, puis sa flamme prend.
const arrived = (id) => kick('arrive-' + id);
function arrival(line, id, mood) {
  const name = 'arrive-' + id;
  if (since(name) >= KINDLE) return;
  resume(name, line, [{ height: 0, opacity: 0 }, { height: '36px', opacity: 0, offset: 0.35 }, { height: '36px', opacity: 1 }], KINDLE);
  kindle(line.querySelector('.avatar'), mood, 1, name, KINDLE, 0.15);
}
// Qui est parti : sa flamme s'éteint, et sa place se referme.
const leaving = new Map();
function departed(c) {
  if (still()) return;
  const name = 'part-' + c.id;
  leaving.set(c.id, { ...c });
  kick(name);
  setTimeout(() => {
    if (since(name) < FADE_OUT) return; // reparti entre-temps
    leaving.delete(c.id);
    for (const n of document.querySelectorAll(`.user.gone[data-gone="${c.id}"]`)) n.remove();
  }, FADE_OUT + 20);
}
function goneRow(c) {
  const line = el('div', 'user gone'), av = avatar(c.nickname, 26, c.identity), name = 'part-' + c.id;
  line.dataset.gone = c.id;
  line.setAttribute('aria-hidden', 'true');
  line.append(av, el('span', 'name grow clip', c.nickname));
  resume(name, line, [{ height: '36px', opacity: 1 }, { height: '36px', opacity: 0.6, offset: 0.45 }, { height: 0, opacity: 0 }], FADE_OUT, GLIDE, { fill: 'forwards' });
  kindle(av, 'calm', -1, name, FADE_OUT);
  return line;
}

// Un message arrive : il monte à sa place.
const landed = (row) => move(row, [{ translate: '0 12px', opacity: 0 }, { translate: '0 0', opacity: 1 }], NORMAL);
// Le mien part : la flèche s'envole du bouton, la suivante remonte.
function flown(button) {
  move(button.querySelector('.ic'), [
    { translate: '0 0', scale: 1, color: 'var(--accent)', easing: 'ease-in' },
    { translate: '0 -20px', scale: 0, color: 'var(--accent)', offset: 0.4 },
    { translate: '0 14px', scale: 0, color: 'var(--dim)', offset: 0.41, easing: SPRING },
    { translate: '0 0', scale: 1, color: 'var(--dim)' },
  ], AMPLE, 'linear');
}
// Une réaction de plus : l'emoji rebondit, le nombre le suit.
function reacted(button) {
  pop(button.querySelector('.e'), 1.42);
  move(button.querySelector('.n'), [{ translate: '0 7px' }, { translate: '0 0' }], AMPLE);
}

// « Copier » répond sur place : une coche et « Copié », à la même largeur.
function confirmCopy(button) {
  clearTimeout(button.back);
  const old = button.was || [...button.childNodes];
  button.was = old;
  button.style.width = button.style.width || button.offsetWidth + 'px';
  button.style.paddingInline = '4px';
  const mark = icon('check', 17);
  button.replaceChildren(mark, ' ' + tr('Copié'));
  move(mark, [{ scale: 0.3 }, { scale: 1 }], NORMAL, SPRING);
  $('announce').textContent = tr('Copié');
  button.back = setTimeout(() => {
    button.replaceChildren(...old);
    button.style.width = button.style.paddingInline = '';
    button.was = null;
  }, 1700);
}

// La mascotte, pour une page vide : ce n'est personne.
function mascot(size) {
  const face = el('span', 'mascot'), hair = HAIRS[0], now = { pose: POSES.calm };
  const form = { shape: 0, wide: hair.wide, mirror: false, phase: 0, locks: hair.locks, dips: hair.dips, face: 1, skin: skinOf('') };
  face.style.setProperty('--size', size + 'px');
  face.innerHTML = `<svg viewBox="20 4 360 360" aria-hidden="true"><path fill="${FLAMES[0]}" d="${flamePath(form, now)}"/>${faceSvg(flameFace(form, 'calm', {}, now))}</svg>`;
  return face;
}

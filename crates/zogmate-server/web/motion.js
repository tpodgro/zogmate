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
  if (since(name) >= SLIDE) return;
  const from = slides.get(name), to = node.getBoundingClientRect();
  resume(name, node, trail(from, to, radiusOf(node), seedOf(name)), SLIDE, 'linear', { pseudoElement: '::before' });
}

// Le feu dans les éléments, comme `blaze.rs` : le bord d'un aplat qui monte ou qui
// glisse a le contour d'une flamme, le temps du mouvement. Au repos, il ne reste
// qu'une forme simple.
const RISE = 300, SINK = 200, BREATH = 420, SLIDE = 300, FUSE = 340, STEPS = 16;
const seedOf = (text) => { let n = 7; for (const c of text) n = (n * 31 + c.charCodeAt(0)) % 97; return n; };
const radiusOf = (node) => parseFloat(getComputedStyle(node).borderTopLeftRadius) || 0;
// Des mèches côte à côte, de 0 à 1. À `thin` 1 elles se touchent, au-delà elles se
// détachent.
function tongues(s, seed, t, thin) {
  const one = (i) => {
    const rough = (k) => Math.sin((i + seed) * k) / 2 + 0.5;
    const tip = i + 0.5 + 0.22 * (rough(91.7) - 0.5) + 0.06 * Math.sin(t * 9 + i * 2.1);
    const far = Math.min(1, Math.abs(s - tip) / (0.62 + 0.18 * rough(23.9)));
    return (0.42 + 0.58 * rough(47.3)) * (0.5 + 0.5 * Math.cos(Math.PI * far)) ** (1.35 * thin);
  };
  const i = Math.floor(s);
  return Math.min(1, (one(i - 1) ** 5 + one(i) ** 5 + one(i + 1) ** 5) ** 0.2);
}
// La pointe d'une mèche s'enroule du même côté que ses voisines.
const curl = (fire, lick, step) => fire ** 1.7 * Math.min(lick * 0.62, step * 0.42);
// De combien un coin arrondi rentre, à `s` du début d'un bord.
function inset(s, long, radius) {
  const into = radius - Math.min(s, long - s);
  return into <= 0 ? 0 : radius - Math.sqrt(Math.max(0, radius * radius - into * into));
}
const outlined = (points) => `path("M${points.map(([x, y]) => x.toFixed(1) + ' ' + y.toFixed(1)).join('L')}Z")`;

// Un aplat rempli de 0 à 1 par un feu parti de `from`, le long du bord bas.
function filled(wide, tall, k, from, seed) {
  const step = wide / Math.max(1.6, wide / clamp(tall * 0.85, 26, 70)), count = Math.min(120, Math.ceil(wide / 2));
  const lick = clamp(tall * 0.75, 6, 34) * Math.sin(Math.PI * k) ** 0.7, spread = 0.45 * Math.min(1, wide / 90);
  const top = [];
  for (let i = 0; i <= count; i++) {
    const s = wide * i / count, here = clamp((k - spread * Math.abs(s / wide - from)) / (1 - spread));
    const fire = tongues(s / step, seed, here, 1) * Math.min(1, here * 6);
    top.push([clamp(s + curl(fire, lick, step), 0, wide), tall - Math.min(tall, here * (tall + 1) + fire * lick)]);
  }
  return outlined([[0, tall], ...top, [wide, tall]]);
}
// Les images de ce feu, de `a` à `b`.
function burning(node, a, b, from) {
  const wide = node.offsetWidth, tall = node.offsetHeight, seed = seedOf(node.id || node.textContent);
  return Array.from({ length: STEPS + 1 }, (_, i) => ({ clipPath: filled(wide, tall, a + (b - a) * i / STEPS, from, seed) }));
}

// Un fond qui va de `from` à `to` en laissant une traînée de feu derrière lui.
// L'aplat déborde par une ombre, que le contour recoupe.
function trail(from, to, radius, seed, color = 'var(--raised)') {
  const dx = to.left - from.left + (to.width - from.width) / 2, dy = to.top - from.top + (to.height - from.height) / 2, far = Math.hypot(dx, dy);
  const flat = Math.abs(dx) > Math.abs(dy), frames = [], mix = (a, b, k) => a + (b - a) * k;
  for (let n = 0; n <= STEPS; n++) {
    const t = n / STEPS, k = 1 - (1 - t) ** 3, wide = mix(from.width, to.width, k), tall = mix(from.height, to.height, k);
    const [long, deep] = flat ? [tall, wide] : [wide, tall], round = Math.min(radius, long / 2, deep / 2), step = Math.max(15, long / 3.4);
    const lick = Math.min(26, far * 0.6) * (1 - t) ** 0.8 * Math.min(1, t * 7), tail = [], front = [];
    for (let i = 0; i <= 72; i++) {
      // Plus de points dans les coins.
      const s = long * (0.5 - 0.5 * Math.cos(Math.PI * i / 72)), taper = Math.min(1, Math.min(s, long - s) / (round + 1));
      const fire = tongues(s / step, seed, t, 2.6) * Math.sqrt(taper), edge = inset(s, long, round);
      tail.push([clamp(s + curl(fire, lick * 1.3, step) * taper, 0, long), edge - fire * lick]);
      front.unshift([s, deep - edge]);
    }
    const back = (flat ? dx : dy) > 0;
    const points = [...tail, ...front].map(([s, h]) => { const at = back ? h : deep - h; return flat ? [at, s] : [s, at]; });
    frames.push({ translate: `${mix(from.left - to.left, 0, k)}px ${mix(from.top - to.top, 0, k)}px`, width: wide + 'px', height: tall + 'px', borderRadius: 0, boxShadow: '0 0 0 30px ' + color, clipPath: outlined(points) });
  }
  return frames;
}

// La couleur de fond d'avant et celle vers laquelle la feuille de style va.
function repainted(node) {
  const style = getComputedStyle(node), old = style.backgroundColor;
  node.style.transition = 'none';
  const next = style.backgroundColor;
  node.style.transition = '';
  return [old, next];
}
// Le bouton survolé : où le feu a pris, et sa couleur.
const lit = new WeakMap();
const burnable = (node) => node && !node.disabled && !node.matches('.link, [role=tab]') && !still()
  && (node.classList.contains('lit') || getComputedStyle(node, '::before').content === 'none');
function douse(node) { lit.delete(node); node.classList.remove('lit', 'sliding'); }
function ignite(node, on, x, from) {
  const last = lit.get(node), run = last && last.run, going = run && run.playState === 'running';
  if (going) { last.k = run.effect.getComputedTiming().progress * (last.b - last.a) + last.a; run.cancel(); last.hold.cancel(); }
  const [old, next] = repainted(node), box = node.getBoundingClientRect();
  const now = on ? { at: clamp((x - box.left) / (box.width || 1)), color: next, rest: going ? last.rest : old } : { ...last };
  if (now.color === now.rest || !box.width) { douse(node); return; }
  const a = going ? last.k : on ? 0 : 1, b = on ? 1 : 0, ms = Math.max(60, (on ? RISE : SINK) * Math.abs(b - a));
  node.style.setProperty('--burn', now.color);
  node.classList.add('lit');
  node.classList.toggle('sliding', !!from);
  const span = from ? SLIDE : ms;
  now.run = node.animate(from ? trail(from, box, radiusOf(node), 5, now.color) : burning(node, a, b, now.at), { duration: span, pseudoElement: '::before' });
  now.hold = node.animate([{ backgroundColor: now.rest }, { backgroundColor: now.rest }], span);
  Object.assign(now, { a, b });
  lit.set(node, now);
  now.run.onfinish = () => { if (lit.get(node) === now) node.classList.remove('lit', 'sliding'); };
}
const outer = (e) => { const b = e.target.closest && e.target.closest('button'); return b && !b.contains(e.relatedTarget) ? b : null; };
const menuOf = (node) => node && node.closest && node.closest('.menu');
document.addEventListener('pointerover', (e) => {
  const b = outer(e);
  if (!b || e.pointerType !== 'mouse' || !burnable(b)) return;
  // Dans un menu, un seul fond passe d'une ligne à l'autre.
  const menu = menuOf(b), last = menu && menu.last;
  const near = last && last !== b && last.isConnected && performance.now() - menu.left < 120 && last.offsetWidth === b.offsetWidth;
  if (menu) menu.last = b;
  ignite(b, true, e.clientX, near ? last.getBoundingClientRect() : null);
}, { passive: true });
document.addEventListener('pointerout', (e) => {
  const b = outer(e);
  if (!b || e.pointerType !== 'mouse') return;
  const menu = menuOf(b);
  if (menu) menu.left = performance.now();
  const last = lit.get(b);
  if (!last) return;
  // Le fond part vers la ligne voisine : celle-ci n'en garde rien.
  if (menu && menuOf(e.relatedTarget) === menu) { last.run.cancel(); last.hold.cancel(); repainted(b); douse(b); return; }
  ignite(b, false);
}, { passive: true });

// Le clic a compté : un souffle clair traverse le bouton, une fois.
document.addEventListener('click', (e) => {
  const b = e.target.closest && e.target.closest('button');
  if (!b || !burnable(b) || !b.offsetWidth || getComputedStyle(b, '::after').content !== 'none') return;
  const box = b.getBoundingClientRect(), at = e.detail ? clamp((e.clientX - box.left) / box.width) : 0.5;
  b.classList.add('breath');
  const frames = burning(b, 0, 0.999, at).map((f, i) => ({ ...f, opacity: 0.22 * (1 - i / STEPS) ** 0.8 }));
  const run = b.animate(frames, { duration: BREATH, pseudoElement: '::after' });
  run.onfinish = run.oncancel = () => b.classList.remove('breath');
}, { capture: true, passive: true });

// Un champ s'allume depuis l'endroit du clic : le trait court des deux côtés, comme
// une mèche, une petite flamme à chaque bout.
let touched = null;
document.addEventListener('pointerdown', (e) => { touched = { x: e.clientX, y: e.clientY, at: performance.now() }; }, { capture: true, passive: true });
document.addEventListener('focusin', (e) => {
  if (still() || !e.target.matches('textarea, select, input:not([type=checkbox], [type=radio], [type=range], [type=color], [type=file])')) return;
  const frame = e.target.closest('#composer, .pk-search') || e.target;
  if (!frame.contains(e.relatedTarget)) fuse(frame);
});
function fuse(frame) {
  const box = frame.getBoundingClientRect(), wide = box.width - 2, tall = box.height - 2;
  if (wide < 8 || tall < 8) return;
  const click = touched && performance.now() - touched.at < 400 && touched.x >= box.left && touched.x <= box.right && touched.y >= box.top && touched.y <= box.bottom;
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', 'fuse');
  svg.setAttribute('aria-hidden', 'true');
  svg.style.cssText = `width:${box.width}px;height:${box.height}px`;
  svg.innerHTML = '<rect fill="none"/><path class="line"/><path class="head"/><path class="head"/>';
  const [rect, line, one, two] = svg.children, radius = Math.max(0, radiusOf(frame) - 1);
  for (const [k, v] of Object.entries({ x: 1, y: 1, width: wide, height: tall, rx: Math.min(radius, wide / 2, tall / 2) })) rect.setAttribute(k, v);
  document.body.append(svg);
  const full = rect.getTotalLength(), count = Math.max(24, Math.ceil(full / 3)), points = Array.from({ length: count }, (_, i) => rect.getPointAtLength(full * i / count));
  const from = click ? { x: touched.x - box.left, y: tall } : { x: 0, y: tall / 2 };
  const near = (p) => (p.x - from.x) ** 2 + (p.y - from.y) ** 2, start = points.reduce((best, p, i) => (near(p) < near(points[best]) ? i : best), 0);
  const at = (i) => points[(((start + i) % count) + count) % count];
  // Le cadre ordinaire attend que le trait soit refermé.
  const hold = frame.animate([{ boxShadow: 'none' }, { boxShadow: 'none' }], FUSE), begun = performance.now();
  const draw = () => {
    const t = clamp((performance.now() - begun) / FUSE), k = t * t * (3 - 2 * t), half = Math.round(k * count / 2);
    if (t >= 1 || !frame.isConnected || !frame.contains(document.activeElement)) { svg.remove(); hold.cancel(); return; }
    // Le champ peut bouger : la page défile, ou le clavier s'ouvre.
    const now = frame.getBoundingClientRect();
    svg.style.translate = now.left + 'px ' + now.top + 'px';
    let d = '';
    for (let i = -half; i <= half; i++) d += (d ? 'L' : 'M') + at(i).x.toFixed(1) + ' ' + at(i).y.toFixed(1);
    line.setAttribute('d', d);
    const small = Math.min(1, k * 8) * Math.min(1, (1 - k) * 4);
    for (const [head, side] of [[one, -1], [two, 1]]) {
      const p = at(half * side), q = at((half - 3) * side), gap = Math.hypot(q.x - p.x, q.y - p.y) || 1;
      head.setAttribute('d', droplet(p.x, p.y, 2.3 * small, (q.x - p.x) / gap * 6 * small, ((q.y - p.y) / gap * 6 - 7) * small));
    }
    requestAnimationFrame(draw);
  };
  draw();
}
// Une petite flamme : un rond dont un côté s'étire en pointe vers (`tx`, `ty`).
function droplet(x, y, radius, tx, ty) {
  const long = Math.hypot(tx, ty), way = Math.atan2(ty, tx), points = [];
  for (let i = 0; i < 40; i++) {
    const a = (i / 40 - 0.5) * 2 * Math.PI, far = a < 0 ? -a / 1.35 : a / 0.85;
    const out = radius + long * (1 - clamp(Math.sqrt(far * far + 0.004) - 0.05)) ** 2.4;
    points.push((x + Math.cos(way + a) * out).toFixed(1) + ' ' + (y + Math.sin(way + a) * out).toFixed(1));
  }
  return 'M' + points.join('L') + 'Z';
}

// La poignée d'un interrupteur devient une flamme le temps de sa course.
document.addEventListener('change', (e) => {
  const s = e.target;
  if (!s.matches('input.switch') || still()) return;
  const on = s.checked, frames = [];
  for (let i = 0; i <= STEPS; i++) {
    const t = i / STEPS, k = on ? t : 1 - t, burn = Math.sin(Math.PI * t) ** 0.8;
    // Freine à l'arrivée ; la pointe traîne derrière.
    const x = 22 * (on ? 1 - (1 - t) ** 3 : (1 - t) ** 3);
    frames.push({ transform: `translateX(${x}px)`, backgroundColor: `color-mix(in srgb, #ff502b ${Math.round(k * 100)}%, var(--dim))`, borderRadius: 0, boxShadow: `0 0 0 12px color-mix(in srgb, #ff502b ${Math.round(k * 100)}%, var(--dim))`,
      clipPath: `path("${droplet(11.5, 11.5, 11.5, (on ? -9 : 9) * burn, -5 * burn)}")` });
  }
  s.animate(frames, { duration: SLIDE, pseudoElement: '::before' });
  s.animate(frames.map(({ transform }) => ({ transform })), { duration: SLIDE, pseudoElement: '::after' });
});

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

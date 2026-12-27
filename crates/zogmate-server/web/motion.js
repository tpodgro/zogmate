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
const RISE = 320, SINK = 240, FLARE = 420, SLIDE = 300, FUSE = 340, STEPS = 16;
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

// Un fond qui va de `from` à `to` en laissant une traînée de feu derrière lui.
// L'aplat déborde par une ombre, que le contour recoupe.
function trail(from, to, radius, seed, color = 'var(--raised)') {
  const dx = to.left - from.left + (to.width - from.width) / 2, dy = to.top - from.top + (to.height - from.height) / 2, far = Math.hypot(dx, dy);
  const flat = Math.abs(dx) > Math.abs(dy), frames = [], mix = (a, b, k) => a + (b - a) * k;
  for (let n = 0; n <= STEPS; n++) {
    const t = n / STEPS, k = 1 - (1 - t) ** 3, wide = mix(from.width, to.width, k), tall = mix(from.height, to.height, k);
    const [long, deep] = flat ? [tall, wide] : [wide, tall], round = Math.min(radius, long / 2, deep / 2), step = Math.max(15, long / 3.4);
    const lick = Math.min(11, far * 0.3) * (1 - t) ** 0.8 * Math.min(1, t * 7), tail = [], front = [];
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

// Le contour d'un bouton survolé se déforme : il monte en flamme vers la souris et la
// suit. Chaque mèche : sa place par rapport à la souris, sa hauteur, sa largeur de
// chaque côté, de combien sa pointe s'enroule, puis la hauteur et la largeur de la
// bosse d'où elle sort. Elles restent basses : un frémissement du bord, pas un brasier.
const LOCKS = [[0, 5, 20, 15, 2.2, 2, 30], [32, 1.5, 15, 13, 0.5, 0.8, 18], [-36, 1, 17, 14, 0.3, 0.6, 20]], ABOVE = 40;
function lifted(s, heat, u, t) {
  let up = 0, bend = 0;
  LOCKS.forEach(([place, tall, left, right, curls, hill, wide], i) => {
    const beat = 0.86 + 0.14 * Math.sin(t * (3.1 + 0.6 * i) + i * 2.3), d = s - (heat + place * u + Math.sin(t * 1.7 + place) * 1.2 * u);
    const far = Math.abs(d) / ((d < 0 ? left : right) * u * 1.25);
    up += hill * beat * u * Math.exp(-((d / (wide * u)) ** 2));
    if (far >= 1) return;
    // La pointe est ronde, comme celle de la mascotte.
    const f = (1 - clamp((Math.sqrt(far * far + 0.012) - 0.11) / 0.896)) ** 1.6;
    up += tall * beat * u * f;
    bend = Math.max(bend, curls * u * f ** 2.2 * (1 + 0.35 * Math.sin(t * 2.3 + place)));
  });
  return [up, bend];
}
// Le tracé, dans une boîte qui dépasse le bouton de `ABOVE` par le haut.
function flaming(wide, tall, radius, heat, grown, t) {
  const round = Math.min(radius, wide / 2, tall / 2), edge = Math.min(round * 0.9, wide / 2), at = clamp(heat, edge, wide - edge);
  const u = clamp(tall / 38, 0.85, 1.15) * Math.min(0.8, 0.48 + wide / 200), count = Math.min(260, Math.ceil(wide)), top = [], foot = [];
  for (let i = 0; i <= count; i++) {
    // Plus de points dans les coins.
    const s = wide * (0.5 - 0.5 * Math.cos(Math.PI * i / count)), low = inset(s, wide, round), q = clamp(Math.min(s, wide - s) / Math.max(1, round * 0.75));
    // Rien ne dépasse sur les côtés : la place du bouton reste la sienne.
    const side = q * q * (3 - 2 * q) * grown, [up, bend] = lifted(s, at, u, t), wave = 0.4 * u * (1 + Math.sin(s / 19 + t * 2.4));
    top.push([clamp(s + bend * side, 0, wide), ABOVE + low - (up + wave) * side]);
    foot.unshift([s, ABOVE + tall - low]);
  }
  return outlined([...top, ...foot]);
}
const burners = new Map(), mouse = { x: 0, at: 0 };
let burning = 0;
// Les cases d'une grille et les lignes d'une liste gardent un survol simple.
const burnable = (node) => !node.disabled && !still() && node.offsetHeight <= 90 && !node.closest('.link, [role=tab], .menu, .segments, #desk-nav, .mentions')
  && (burners.has(node) || getComputedStyle(node, '::before').content === 'none');
const outer = (e) => { const b = e.target.closest && e.target.closest('button'); return b && !b.contains(e.relatedTarget) ? b : null; };
document.addEventListener('pointerover', (e) => {
  const b = outer(e);
  if (!b || e.pointerType !== 'mouse' || !burnable(b)) return;
  const f = burners.get(b) || { k: 0, t: 0, flare: -Infinity, radius: radiusOf(b) };
  Object.assign(mouse, { x: e.clientX, at: performance.now() });
  if (f.k < 0.1) f.x = e.clientX - b.getBoundingClientRect().left;
  f.on = true;
  burners.set(b, f);
  if (!burning) { burning = performance.now(); requestAnimationFrame(burn); }
}, { passive: true });
document.addEventListener('pointermove', (e) => { Object.assign(mouse, { x: e.clientX, at: performance.now() }); }, { passive: true });
document.addEventListener('pointerout', (e) => { const f = burners.get(outer(e)); if (f) f.on = false; }, { passive: true });
// Un clic le fait flamber.
document.addEventListener('click', (e) => { const f = burners.get(e.target.closest && e.target.closest('button')); if (f) f.flare = performance.now(); }, { capture: true, passive: true });
function burn() {
  const now = performance.now(), dt = Math.min(50, now - burning);
  // Une souris oubliée sur un bouton : la flamme ralentit, puis se pose.
  const awake = clamp((3000 - (now - mouse.at)) / 1000);
  burning = now;
  for (const [b, f] of burners) {
    const box = b.getBoundingClientRect(), on = f.on && !b.disabled;
    f.k = clamp(f.k + dt / (on ? RISE : -SINK));
    if (f.k <= 0 || !box.width || !b.isConnected || still()) { burners.delete(b); b.classList.remove('lit'); b.style.removeProperty('--fire'); continue; }
    if (on && f.k >= 1 && !awake && now - f.flare > FLARE) continue;
    if (on) f.x += (mouse.x - box.left - f.x) * (1 - Math.exp(-0.014 * dt));
    const flare = clamp((now - f.flare) / FLARE), grown = f.k * f.k * (3 - 2 * f.k) + 0.1 * Math.sin(Math.PI * f.k) + 0.35 * Math.sin(Math.PI * flare);
    b.style.setProperty('--fire', flaming(b.offsetWidth, b.offsetHeight, f.radius, f.x, grown, f.t += dt * awake / 1000));
    b.classList.add('lit');
  }
  if (burners.size) requestAnimationFrame(burn); else burning = 0;
}

// Dans un menu, un seul fond passe d'une ligne à l'autre.
document.addEventListener('pointerover', (e) => {
  const b = outer(e), menu = b && b.closest('.menu');
  if (!menu || e.pointerType !== 'mouse' || b.disabled) return;
  const last = menu.last;
  menu.last = b;
  if (still() || !last || last === b || !last.isConnected || performance.now() - menu.left > 120 || last.offsetWidth !== b.offsetWidth || getComputedStyle(b, '::before').content !== 'none') return;
  b.style.transition = 'none';
  const color = getComputedStyle(b).backgroundColor, rest = getComputedStyle(last).backgroundColor;
  b.style.transition = '';
  if (color === rest) return;
  b.style.setProperty('--burn', color);
  b.classList.add('sliding');
  const run = b.animate(trail(last.getBoundingClientRect(), b.getBoundingClientRect(), radiusOf(b), 5, color), { duration: SLIDE, pseudoElement: '::before' });
  const hold = b.animate([{ backgroundColor: 'transparent' }, { backgroundColor: 'transparent' }], SLIDE);
  b.slid = () => { b.slid = null; b.classList.remove('sliding'); run.cancel(); hold.cancel(); };
  run.onfinish = b.slid;
}, { passive: true });
document.addEventListener('pointerout', (e) => {
  const b = outer(e), menu = b && b.closest('.menu');
  if (!menu) return;
  menu.left = performance.now();
  if (b.slid) b.slid();
}, { passive: true });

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

// La braise d'un interrupteur prend feu dans style.css ; en chemin, sa pointe traîne
// derrière elle.
document.addEventListener('change', (e) => {
  const s = e.target;
  if (!s.matches('input.switch') || still()) return;
  const on = s.checked, back = on ? -0.45 : 0.45, look = getComputedStyle(s);
  const lean = (path) => path.replace(/(-?[\d.]+) (-?[\d.]+)/g, (_, x, y) => `${(+x + back * Math.max(0, 18 - y)).toFixed(1)} ${y}`);
  for (const [pseudoElement, off, burning] of [['::before', '--ember', '--flame'], ['::after', '--spark', '--heart']]) {
    const [cold, hot] = [off, burning].map((name) => look.getPropertyValue(name).trim());
    // Le cœur prend en dernier, et s'éteint en premier.
    const small = pseudoElement === '::after' ? cold : lean(hot);
    s.animate([{ clipPath: on ? cold : hot }, { offset: 0.45, clipPath: small, easing: SPRING }, { clipPath: on ? hot : cold }], { duration: SLIDE, pseudoElement });
  }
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

// Le feu du site : le lobby de la version web, avec une bande imaginaire à la
// place du serveur. `site-lobby.py` met les fichiers de l'application au-dessus.

const CADRE = document.getElementById('feu'), TOILE = document.getElementById('scene');
// Les lieux montrés, et l'heure qu'il y fait.
const LIEUX = { salon: 23, toit: 23, plage: 19.8, chalet: 23 };
const VIF = matchMedia('(prefers-reduced-motion: reduce)');
const anglais = () => document.documentElement.lang === 'en';
let arret = false, heure = LIEUX.salon, boucle = 0, vu = false, parti = false, parleur = 0, fin = 0;

// Une tenue : le nom d'un pack, ou ses objets dans l'ordre de `SLOTS`.
const habit = (tenue) => { const pack = PACKS.find((p) => p.name === tenue); return pack ? pack.skin.join() : tenue; };
// Nom, couleur, silhouette et visage, tenue, réplique.
const BANDE = [
  [1, 'Thomas', '#d98fa6', [2, 1], 'Céleste'],
  [2, 'Samir', '#ff502b', [9, 6], 'Viking', "Pardon, j'étais en muet.", 'Sorry, I was muted.'],
  [3, 'Axel', '#6db3a4', [6, 2], 'Gamer', 'On est bien, ici.', 'Nice and warm here.'],
  [4, 'Lucas', '#d98fa6', [5, 3], 'Samouraï', 'On lance une partie ?', 'Shall we play?'],
  [5, 'Léna', '#e8b04a', [8, 7], 'Fée des fleurs', 'Salut ! Assieds-toi.', 'Hi! Have a seat.'],
  [6, 'Chloé', '#6db3a4', [1, 1], 'Pop star', "Je t'entends bien.", 'I can hear you fine.'],
  [7, 'Clara', '#8fa3d9', [3, 4], 'Sorcier', 'Me revoilà.', "I'm back."],
];
// Sur un écran étroit, une personne de moins : les noms ne se touchent pas.
for (const [id, nickname, , , skin] of BANDE) if (id !== 6 || CADRE.clientWidth > 600) S.clients.set(id, { id, nickname, identity: nickname, channel: 1, muted: id === 2, deafened: false, skin: habit(skin) });
S.shapes = new Map(BANDE.map(([, nom, , [forme, visage]]) => [nom, joinShape(forme, visage)]));
lobbyHour = () => heure;
placeLabel = () => {};

function parler(id, dit) {
  S.talking.clear();
  parleur = id;
  S.talking.add(id);
  const [, , , , , fr, en] = BANDE[id - 1];
  if (dit && fr) lobby.say(id, anglais() ? en : fr);
}
function onPerson(b, u) { b.addEventListener('click', () => { parler(u.id, true); fin = performance.now() + 3500; }); }
const voix = (t) => Math.min(1, 0.2 + 0.7 * Math.abs(Math.sin(t * 9.1) * Math.sin(t * 3.7)) ** 0.7);

function image(ms) {
  boucle = 0;
  if (!vu || document.hidden) return;
  const calme = still();
  // Au calme, une image suffit, et une autre à chaque fichier qui arrive.
  if (!calme || lobby.stale || !lobby.ground || !stage3d.flames || !stage3d.camp || ![...PICTURES.values()].every(loaded)) boucle = requestAnimationFrame(image);
  if (!plans || ms - lobby.drawn < 15) return;
  if (!calme && ms > fin) {
    const autres = [...S.clients.keys()].filter((id) => id > 2 && id !== parleur);
    parler(autres[Math.floor(chance() * autres.length)], false);
    fin = ms + 2600 + chance() * 2000;
  }
  if (calme) S.talking.clear();
  S.levels.set(parleur, voix(ms / 1000));
  const w = CADRE.clientWidth, h = CADRE.clientHeight, ratio = Math.min(1.5, devicePixelRatio || 1), dt = lobby.drawn ? Math.min(0.1, (ms - lobby.drawn) / 1000) : 0;
  lobby.drawn = ms;
  if (lobby.w !== w || lobby.h !== h) {
    Object.assign(lobby, { w, h, ratio, stale: true, before: null });
    TOILE.width = Math.round(w * ratio); TOILE.height = Math.round(h * ratio);
  }
  const { here, sum } = lobbyPeople(dt), g = TOILE.getContext('2d');
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  drawScene(g, here, sum, w, h, ratio, calme ? 0 : ms / 1000 + 1, dt);
  if (lobby.ground && !parti) { parti = true; CADRE.classList.add('vivant'); }
}
const relancer = () => { if (!boucle) boucle = requestAnimationFrame(image); };

new IntersectionObserver(([e]) => { vu = e.isIntersecting; relancer(); }, { rootMargin: '200px' }).observe(CADRE);
document.addEventListener('visibilitychange', relancer);
new ResizeObserver(relancer).observe(CADRE);
CADRE.addEventListener('pointermove', (ev) => {
  if (ev.pointerType !== 'mouse') return;
  const r = CADRE.getBoundingClientRect();
  lobby.pointer = [(ev.clientX - r.left) / r.width * 2 - 1, (ev.clientY - r.top) / r.height * 2 - 1];
});
CADRE.addEventListener('pointerleave', () => { lobby.pointer = null; });

// Changer de lieu : ses images n'arrivent qu'à ce moment-là.
for (const b of document.querySelectorAll('#lieux button')) b.addEventListener('click', () => {
  for (const o of document.querySelectorAll('#lieux button')) o.setAttribute('aria-pressed', o === b);
  S.settings.lobbyPlace = 1 + PLACES.findIndex(([nom]) => nom === b.dataset.lieu);
  heure = LIEUX[b.dataset.lieu];
  lobby.stale = true;
  relancer();
});
const pause = document.getElementById('pause');
function regler() { pause.hidden = VIF.matches; S.settings.calm = arret; lobby.stale = true; relancer(); }
pause.addEventListener('click', () => { arret = !arret; pause.setAttribute('aria-pressed', arret); regler(); });
VIF.addEventListener('change', regler);
new MutationObserver(() => { lobby.stale = true; relancer(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
regler();
fetch('lobby/places.json').then((r) => r.json()).then((p) => { plans = p; relancer(); });

// Les grandes flammes : la bande devant la fenêtre de l'accueil, et sur le bord du
// pied de page. Même moteur que le lobby, sans décor. Une image attend dessous.
// Qui, sa couleur, ses tenues, son socle (en part de la largeur et de la hauteur), sa
// taille. À l'accueil, sans barbe : elle pendrait sur la fenêtre.
// La toile déborde de son cadre (`.bande` dans style.css) : aucun objet n'est coupé.
const DEBORD = 1.24;
const TROUPES = {
  une: { feu: [0.5, 1.6], gens: [
    ['Braise', '#8fa3d9', [2, 3], ['0,0,0,19,8,13', 'Sirène', 'Cosmonaute', 'Dragon'], 0.1, 0.985, 0.185, [0.19, 0.985, 0.3]], ['Bord', '#e8b04a', [9, 7], ['Kawaii', 'Ninja', 'Cinéma', 'Cupidon'], 0.797, 0.985, 0.115, [0.5, 0.985, 0.22]],
    ['Bleu', '#6db3a4', [6, 2], ['Licorne', 'Phénix', 'Céleste', 'Gamer'], 0.907, 0.985, 0.165, [0.78, 0.985, 0.28]]] },
  pied: { feu: [0.5, 0.9], gens: [
    ['P1', '#8fa3d9', [2, 1], ['Sorcier'], 0.13, 0.965, 0.17], ['P2', '#e8b04a', [5, 3], ['Pop star'], 0.29, 0.965, 0.21], ['P3', '#d98fa6', [4, 2], ['Princesse'], 0.46, 0.965, 0.25],
    ['P4', '#ff502b', [8, 7], ['Dragon'], 0.64, 0.965, 0.27], ['P5', '#6db3a4', [3, 9], ['Pirate'], 0.8, 0.965, 0.2], ['P6', '#d98fa6', [9, 4], ['Minou'], 0.925, 0.965, 0.15]] },
};
// Une flamme prête à peindre : ses tenues, et ce qui bouge en elle.
const figurant = (cle, color, [f, v], tenues) => ({ color, formes: tenues.map((t) => flameForm(cle, joinShape(f, v), habit(t))), porte: 0, tour: 0, voix: 0, gx: 0, gy: 0.1, clin: 1 + chance() * 4 });
// Un tour sur elle-même, et la tenue change quand on la voit de dos.
const TOUR = 0.9;
function virevolter(p, dt, changer) {
  if (!p.tour) return 0;
  const avant = p.tour;
  p.tour = Math.max(0, p.tour - dt / TOUR);
  if (avant > 0.5 && p.tour <= 0.5) changer();
  const k = 1 - p.tour, a = TAU * k * k * (3 - 2 * k);
  return p.tour ? (a > Math.PI ? a - TAU : a) : 0;
}
// Le regard glisse vers un point, et l'œil cligne.
function regarder(p, dx, dy, dt, calme) {
  p.gx = calme ? 0 : ease(p.gx, dx, 6, dt); p.gy = calme ? 0.1 : ease(p.gy, dy, 6, dt);
  p.clin -= dt; if (p.clin < -0.14) p.clin = 2 + chance() * 4.5;
}
// Ce que `volumes`, `paintBehind` et `paintOver` attendent d'une flamme. `hx`, `hy` : vers le feu.
function pose(p, x, y, size, t, { parle = false, spin = 0, hx = 0, hy = 1, calme = false } = {}) {
  const f = { x, y, size, form: p.formes[p.porte], mood: parle ? 'talking' : 'calm', color: p.color, now: { t, level: p.voix, pose: POSES.calm, life: 1, lean: 0, shock: 0, shout: 0 }, light: { sky: [1.05, 0.98, 0.95], day: 0.62, fx: hx, fy: hy, behind: false, warm: 0.42, own: 0.24 + 0.25 * p.voix }, gaze: { x: p.gx, y: p.gy, aim: 0, blink: p.clin < 0 && !calme }, back: false, spin, shown: 1 };
  f.volume = flameVolume(x, y, size, f);
  return f;
}
function peindre(g, liste, ratio) {
  const cases = stage3d.volumes(liste, ratio);
  liste.forEach((f, i) => {
    const v = f.volume, c = cases[i];
    paintShadow(g, f.x, f.y, f.size * 0.42, f.size * 0.07, 0.4);
    paintBehind(g, f.x, f.y, f.size, f);
    g.drawImage(stage3d.canvas, c.x, c.y, c.w, c.h, v.x + v.around[0] * v.unit, v.y - v.around[3] * v.unit, c.w / ratio, c.h / ratio);
    paintOver(g, f.x, f.y, f.size, f);
  });
}
let souris = null, dernier = 0;
addEventListener('pointermove', (ev) => { if (ev.pointerType === 'mouse') souris = [ev.clientX, ev.clientY]; }, { passive: true });
const troupes = [...document.querySelectorAll('canvas[data-troupe]')].map((toile) => {
  const { feu, gens } = TROUPES[toile.dataset.troupe];
  const t = { toile, feu, vue: false, pret: false, parleur: 0, fin: 0, mue: 0, tours: 0, gens: gens.map(([cle, color, forme, tenues, x, y, taille, etroit]) => Object.assign(figurant(cle, color, forme, tenues), { x, y, taille, large: [x, y, taille], etroit })) };
  new IntersectionObserver(([e]) => { t.vue = e.isIntersecting; animer(); }).observe(toile);
  new ResizeObserver(() => { t.vieux = true; animer(); }).observe(toile);
  return t;
});
function dessinerTroupe(o, ms, dt, calme) {
  const { toile, feu } = o, w = toile.clientWidth / DEBORD, h = toile.clientHeight / DEBORD, bx = w * (DEBORD - 1) / 2, by = h * (DEBORD - 1) / 2, ratio = Math.min(1.5, devicePixelRatio || 1, 1900 / toile.clientWidth), r = toile.parentNode.getBoundingClientRect();
  if (!w || !stage3d.ready() || !stage3d.flames) return;
  const W = Math.round(toile.clientWidth * ratio), H = Math.round(toile.clientHeight * ratio), g = toile.getContext('2d');
  if (toile.width !== W || toile.height !== H) { toile.width = W; toile.height = H; }
  g.setTransform(ratio, 0, 0, ratio, bx * ratio, by * ratio); g.clearRect(-bx, -by, w + 2 * bx, h + 2 * by);
  if (ms > o.fin) { o.parleur = Math.floor(chance() * o.gens.length); o.fin = ms + 2400 + chance() * 2200; }
  // De temps en temps, l'une d'elles change de tenue.
  if (!o.mue) o.mue = ms + 4200;
  if (!calme && ms > o.mue) { const p = o.gens[o.tours++ % o.gens.length]; if (p.formes.length > 1) p.tour = 1; o.mue = ms + 3600; }
  // Sur un écran étroit, la rangée se resserre.
  for (const p of o.gens) [p.x, p.y, p.taille] = innerWidth <= 700 && p.etroit || p.large;
  const liste = o.gens.map((p, i) => {
    const x = p.x * w, y = p.y * h, size = p.taille * w, parle = !calme && i === o.parleur && ms < o.fin - 700;
    p.voix = calme ? 0 : ease(p.voix, parle ? voix(ms / 1000) : 0, 12, dt);
    // Elles suivent la souris du regard ; sinon, celle qui parle.
    const dit = o.gens[o.parleur], but = souris ? [souris[0] - r.left, souris[1] - r.top] : i === o.parleur ? [w / 2, h * 0.7] : [dit.x * w, dit.y * h - dit.taille * w * 0.4];
    const dx = but[0] - x, dy = but[1] - (y - size * 0.4), loin = Math.max(size * 0.8, Math.hypot(dx, dy));
    regarder(p, dx / loin, dy / loin, dt, calme);
    const spin = virevolter(p, dt, () => { p.porte = (p.porte + 1) % p.formes.length; });
    const hx = feu[0] * w - x, hy = feu[1] * h - (y - size * 0.35), n = Math.hypot(hx, hy) || 1;
    return pose(p, x, y, size, calme ? 0 : ms / 1000 + 1, { parle, spin, hx: hx / n, hy: hy / n, calme });
  });
  peindre(g, liste, ratio);
  if (!o.pret) { o.pret = true; toile.parentNode.classList.add('vivant'); }
}
let tour = 0;
function animer() { if (!tour) tour = requestAnimationFrame(tourner); }
function tourner(ms) {
  tour = 0;
  const vues = [...troupes, cabine].filter((o) => o.vue), calme = still();
  if (!vues.length || document.hidden || stage3d.broken) return;
  if (!calme || !stage3d.flames) animer();
  // Trente images par seconde suffisent à ces grandes flammes.
  if (ms - dernier < 30 && !calme) return;
  const dt = Math.min(0.1, (ms - dernier) / 1000);
  dernier = ms;
  for (const o of vues) (o === cabine ? dessinerCabine : dessinerTroupe)(o, ms, dt, calme);
}
document.addEventListener('visibilitychange', animer);
VIF.addEventListener('change', animer);
pause.addEventListener('click', animer);

// Les petites flammes de la page.
for (const e of document.querySelectorAll('.fl[data-de]')) {
  const [, nom, couleur, [forme, visage], tenue] = BANDE.find((p) => p[1] === e.dataset.de);
  e.innerHTML = flameSvg(nom, joinShape(forme, visage), couleur, 'calm', habit(tenue));
}

// La cabine d'essayage : une grande flamme, et toutes les tenues complètes à côté.
const TEINTES = [...FLAMES, '#8a5cf0'];
// Les plus parlantes d'abord ; les autres suivent dans l'ordre du catalogue.
const VEDETTES = ['Dragon', 'Samouraï', 'Licorne', 'Céleste', 'Pirate', 'Sirène', 'Viking', 'Kawaii', 'Phénix', 'Cosmonaute', 'Fée des fleurs', 'Gamer', 'Pharaon', 'Pop star', 'Sorcier', 'Kraken', 'Singularité', 'Princesse', 'Mariachi', 'Tempête'];
const TENUES = [...PACKS].sort((a, b) => (VEDETTES.indexOf(a.name) + 1 || 99) - (VEDETTES.indexOf(b.name) + 1 || 99));
const CORPS = (i) => [1 + i * 4 % 9, 1 + (i * 2 + 6) % 9];
const podium = document.getElementById('podium'), rayon = document.getElementById('tenues'), nomTenue = document.getElementById('tenue-nom'), objets = document.getElementById('tenue-objets'), couleurs = document.getElementById('couleurs');
const cabine = { toile: podium.querySelector('canvas'), vue: false, suite: 0, libre: true, main: 0, tire: null, choix: null, prochain: null, ...figurant('essai', TEINTES[0], [2, 7], ['0']) };
// Un objet : son nom et sa rareté.
const objetsDe = (skin) => SLOTS.flatMap((slot, i) => (skin[i] ? [[slotNames(slot)[skin[i] - 1], WARDROBE.niveaux[slot][skin[i] - 1]]] : []));
function etiquette() {
  const { nom, skin } = cabine.choix;
  nomTenue.textContent = nom ? tr(nom) : anglais() ? 'Your own mix' : 'Ton mélange';
  objets.replaceChildren(...objetsDe(skin).map(([quoi, rang]) => {
    const li = el('li'), [rarete, teinte] = WARDROBE.raretes[rang];
    li.style.setProperty('--rang', teinte);
    li.append(el('b', '', tr(quoi)), el('span', '', tr(rarete)));
    return li;
  }));
  for (const b of rayon.children) b.setAttribute('aria-pressed', b.dataset.nom === nom);
}
function porter() {
  const { skin, corps } = cabine.prochain;
  cabine.formes = [flameForm('essai', joinShape(...corps), skin.join())];
  cabine.prochain = null;
  if (stage3d.broken) aPlat();
}
// Sans WebGL, la même flamme en dessin.
function aPlat() { podium.querySelector('.plat').innerHTML = flameSvg('essai', joinShape(...cabine.choix.corps), cabine.color, 'calm', cabine.choix.skin.join()); }
function choisir(nom, skin, corps) {
  cabine.choix = cabine.prochain = { nom, skin, corps };
  etiquette();
  if (still() || stage3d.broken || !cabine.vue) porter(); else cabine.tour = 1;
  animer();
}
const essayer = (i) => choisir(TENUES[i].name, TENUES[i].skin, CORPS(i));
function teindre(i) {
  cabine.color = TEINTES[i];
  [...couleurs.children].forEach((b, j) => b.setAttribute('aria-pressed', i === j));
  if (stage3d.broken) aPlat();
  animer();
}
function dessinerCabine(o, ms, dt, calme) {
  const { toile } = o, w = toile.clientWidth, h = toile.clientHeight, ratio = Math.min(2, devicePixelRatio || 1);
  if (!stage3d.ready()) { if (stage3d.broken) aPlat(); return; }
  if (!w || !stage3d.flames) return;
  const W = Math.round(w * ratio), H = Math.round(h * ratio), g = toile.getContext('2d');
  if (toile.width !== W || toile.height !== H) { toile.width = W; toile.height = H; }
  g.setTransform(ratio, 0, 0, ratio, 0, 0); g.clearRect(0, 0, w, h);
  // Elle défile toute seule jusqu'au premier choix.
  if (!o.suite) o.suite = ms + 3400;
  if (o.libre && !calme && ms > o.suite) { o.suite = ms + 3400; o.rang = ((o.rang || 0) + 1) % TENUES.length; essayer(o.rang); }
  const size = Math.min(w * 0.58, h * 0.66), x = w / 2, y = h * 0.84, r = toile.getBoundingClientRect();
  const dx = souris ? souris[0] - r.left - x : 0, dy = souris ? souris[1] - r.top - (y - size * 0.4) : 0, loin = Math.max(size * 0.8, Math.hypot(dx, dy));
  regarder(o, dx / loin, dy / loin, dt, calme);
  if (!o.tire) o.main = ease(o.main, 0, 4, dt);
  let spin = virevolter(o, dt, porter) + o.main;
  spin = Math.atan2(Math.sin(spin), Math.cos(spin));
  if (Math.abs(spin) < 1e-3) spin = 0;
  peindre(g, [pose(o, x, y, size, calme ? 0 : ms / 1000 + 1, { spin, calme })], ratio);
}
// Tirer dessus la fait tourner.
cabine.toile.addEventListener('pointerdown', (ev) => { cabine.tire = [ev.pointerId, ev.clientX, cabine.main]; cabine.libre = false; cabine.toile.setPointerCapture(ev.pointerId); });
cabine.toile.addEventListener('pointermove', (ev) => { if (cabine.tire?.[0] === ev.pointerId) { cabine.main = cabine.tire[2] + (ev.clientX - cabine.tire[1]) / 90; animer(); } });
for (const fini of ['pointerup', 'pointercancel']) cabine.toile.addEventListener(fini, () => { cabine.tire = null; cabine.main = Math.atan2(Math.sin(cabine.main), Math.cos(cabine.main)); });

// Une tenue par bouton. Leurs images se peignent une fois, quelques-unes à la fois,
// quand le rayon approche de l'écran.
rayon.replaceChildren(...TENUES.map(({ name }, i) => {
  const b = el('button'), toile = el('canvas');
  b.type = 'button'; b.dataset.nom = name;
  b.append(toile, el('span', '', tr(name)));
  b.addEventListener('click', () => { cabine.libre = false; essayer(i); });
  return b;
}));
function vignettes(de = 0) {
  const plat = !stage3d.ready() && stage3d.broken, planche = toolSheet('repos');
  if (!plat && (!stage3d.flames || !loaded(planche))) { setTimeout(vignettes, 120); return; }
  if (plat && !de) aPlat();
  for (let i = de; i < Math.min(de + 6, TENUES.length); i++) {
    const b = rayon.children[i], toile = b.firstChild, { skin } = TENUES[i], corps = CORPS(i), color = TEINTES[i % 5];
    if (plat) { const p = el('i'); p.innerHTML = flameSvg('v' + i, joinShape(...corps), color, 'calm', skin.join()); toile.replaceWith(p); continue; }
    const ratio = Math.min(2, devicePixelRatio || 1), w = toile.clientWidth, h = toile.clientHeight, g = toile.getContext('2d');
    toile.width = Math.round(w * ratio); toile.height = Math.round(h * ratio);
    g.setTransform(ratio, 0, 0, ratio, 0, 0);
    peindre(g, [pose(figurant('v' + i, color, corps, [skin.join()]), w * 0.5, h * 0.86, w * 0.68, 0, { calme: true })], ratio);
  }
  if (de + 6 < TENUES.length) requestAnimationFrame(() => vignettes(de + 6));
}
new IntersectionObserver((vus, moi) => { if (vus.some((e) => e.isIntersecting)) { moi.disconnect(); vignettes(); } }, { rootMargin: '500px' }).observe(rayon);
new IntersectionObserver(([e]) => { cabine.vue = e.isIntersecting; animer(); }).observe(podium);
new ResizeObserver(animer).observe(podium);

couleurs.replaceChildren(...TEINTES.map((c, i) => {
  const b = el('button');
  b.type = 'button'; b.style.background = c;
  b.addEventListener('click', () => { cabine.libre = false; teindre(i); });
  return b;
}));
const tirage = (n) => Math.floor(chance() * n);
document.getElementById('essai-hasard').addEventListener('click', () => {
  const skin = Array(SLOTS.length).fill(0);
  for (const slot of ['yeux', 'bouche', 'lunettes', 'tete', 'parure', 'outil', 'matiere', 'barbe'].sort(() => chance() - 0.5).slice(0, 4)) {
    const choix = WARDROBE.niveaux[slot].map((_, i) => i + 1).filter((n) => !WARDROBE.retires[slot]?.includes(n));
    skin[SLOTS.indexOf(slot)] = choix[tirage(choix.length)];
  }
  cabine.libre = false;
  teindre(tirage(TEINTES.length));
  choisir('', skin, [1 + tirage(HAIRS.length - 1), 1 + tirage(FACES.length)]);
});
// Les noms suivent la langue de la page.
function nommer() {
  [...rayon.children].forEach((b, i) => { b.lastChild.textContent = tr(TENUES[i].name); });
  [...couleurs.children].forEach((b, i) => { b.setAttribute('aria-label', (anglais() ? 'Colour ' : 'Couleur ') + (i + 1)); });
  etiquette();
}
essayer(0); teindre(0); nommer();
new MutationObserver(nommer).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });

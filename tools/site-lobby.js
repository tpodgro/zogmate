// Le feu du site : le lobby de la version web, avec une bande imaginaire à la
// place du serveur. `site-lobby.py` met les fichiers de l'application au-dessus.

const CADRE = document.getElementById('feu'), TOILE = document.getElementById('scene');
// Les lieux montrés, et l'heure qu'il y fait.
const LIEUX = { salon: 23, toit: 23, plage: 19.8, chalet: 23 };
const VIF = matchMedia('(prefers-reduced-motion: reduce)');
const anglais = () => document.documentElement.lang === 'en';
let arret = false, heure = LIEUX.salon, boucle = 0, vu = false, parti = false, parleur = 0, fin = 0;

// Nom, couleur, silhouette et visage, tenue (dans l'ordre de `SLOTS`), réplique.
const BANDE = [
  [1, 'Thomas', '#d98fa6', [2, 1], '0,0,0,0,11'],
  [2, 'Samir', '#ff502b', [9, 6], '0,0,2', "Pardon, j'étais en muet.", 'Sorry, I was muted.'],
  [3, 'Axel', '#6db3a4', [6, 2], '0,0,0,2', 'On est bien, ici.', 'Nice and warm here.'],
  [4, 'Lucas', '#d98fa6', [5, 3], '0,0,0,0,0,4', 'On lance une partie ?', 'Shall we play?'],
  [5, 'Léna', '#e8b04a', [8, 7], '0,0,0,3', 'Salut ! Assieds-toi.', 'Hi! Have a seat.'],
  [6, 'Chloé', '#6db3a4', [1, 1], '0,0,5', "Je t'entends bien.", 'I can hear you fine.'],
  [7, 'Clara', '#8fa3d9', [3, 4], '0,0,0,0,13', 'Me revoilà.', "I'm back."],
];
// Sur un écran étroit, une personne de moins : les noms ne se touchent pas.
for (const [id, nickname, , , skin] of BANDE) if (id !== 6 || CADRE.clientWidth > 600) S.clients.set(id, { id, nickname, identity: nickname, channel: 1, muted: id === 2, deafened: false, skin });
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
// Qui, son socle (en part de la largeur et de la hauteur), sa taille, sa tenue.
// La toile déborde de son cadre (`.bande` dans style.css) : aucun objet n'est coupé.
const DEBORD = 1.24;
const TROUPES = {
  une: { feu: [0.5, 1.6], gens: [
    ['Braise', '#8fa3d9', [2, 3], '0,0,2', 0.1, 0.985, 0.185, [0.19, 0.985, 0.3]], ['Bord', '#e8b04a', [9, 7], '0,0,0,2', 0.797, 0.985, 0.115, [0.5, 0.985, 0.22]],
    ['Bleu', '#6db3a4', [6, 2], '0,0,0,9,0,4', 0.907, 0.985, 0.165, [0.78, 0.985, 0.28]]] },
  pied: { feu: [0.5, 0.9], gens: [
    ['P1', '#8fa3d9', [2, 1], '0,0,0,10', 0.13, 0.965, 0.17], ['P2', '#e8b04a', [5, 3], '0,0,3', 0.29, 0.965, 0.21], ['P3', '#d98fa6', [4, 2], '0,0,0,0,13', 0.46, 0.965, 0.25],
    ['P4', '#ff502b', [8, 7], '0,0,0,3', 0.64, 0.965, 0.27], ['P5', '#6db3a4', [3, 9], '0,0,0,0,0,8', 0.8, 0.965, 0.2], ['P6', '#d98fa6', [9, 4], '0,0,0,2', 0.925, 0.965, 0.15]] },
};
let souris = null, dernier = 0;
addEventListener('pointermove', (ev) => { if (ev.pointerType === 'mouse') souris = [ev.clientX, ev.clientY]; }, { passive: true });
const troupes = [...document.querySelectorAll('canvas[data-troupe]')].map((toile) => {
  const { feu, gens } = TROUPES[toile.dataset.troupe];
  const t = { toile, feu, vue: false, pret: false, parleur: 0, fin: 0, gens: gens.map(([cle, color, [f, v], tenue, x, y, taille, etroit]) => ({ color, x, y, taille, large: [x, y, taille], etroit, form: flameForm(cle, joinShape(f, v), tenue), voix: 0, gx: 0, gy: 0.1, clin: 1 + chance() * 4 })) };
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
  // Sur un écran étroit, la rangée se resserre.
  for (const p of o.gens) [p.x, p.y, p.taille] = innerWidth <= 700 && p.etroit || p.large;
  const liste = o.gens.map((p, i) => {
    const x = p.x * w, y = p.y * h, size = p.taille * w, parle = !calme && i === o.parleur && ms < o.fin - 700, mood = parle ? 'talking' : 'calm';
    p.voix = calme ? 0 : ease(p.voix, parle ? voix(ms / 1000) : 0, 12, dt);
    // Elles suivent la souris du regard ; sinon, celle qui parle.
    const dit = o.gens[o.parleur], but = souris ? [souris[0] - r.left, souris[1] - r.top] : i === o.parleur ? [w / 2, h * 0.7] : [dit.x * w, dit.y * h - dit.taille * w * 0.4];
    const dx = but[0] - x, dy = but[1] - (y - size * 0.4), loin = Math.max(size * 0.8, Math.hypot(dx, dy));
    p.gx = calme ? 0 : ease(p.gx, dx / loin, 6, dt); p.gy = calme ? 0.1 : ease(p.gy, dy / loin, 6, dt);
    p.clin -= dt; if (p.clin < -0.14) p.clin = 2 + chance() * 4.5;
    const hx = feu[0] * w - x, hy = feu[1] * h - (y - size * 0.35), n = Math.hypot(hx, hy) || 1;
    const f = { x, y, size, form: p.form, mood, color: p.color, now: { t: calme ? 0 : ms / 1000 + 1, level: p.voix, pose: POSES.calm, life: 1, lean: 0, shock: 0, shout: 0 }, light: { sky: [1.05, 0.98, 0.95], day: 0.62, fx: hx / n, fy: hy / n, behind: false, warm: 0.42, own: 0.24 + 0.25 * p.voix }, gaze: { x: p.gx, y: p.gy, aim: 0, blink: p.clin < 0 && !calme }, back: false, shown: 1 };
    f.volume = flameVolume(x, y, size, f);
    return f;
  });
  const cases = stage3d.volumes(liste, ratio);
  liste.forEach((f, i) => {
    const v = f.volume, c = cases[i];
    paintShadow(g, f.x, f.y, f.size * 0.42, f.size * 0.07, 0.4);
    paintBehind(g, f.x, f.y, f.size, f);
    g.drawImage(stage3d.canvas, c.x, c.y, c.w, c.h, v.x + v.around[0] * v.unit, v.y - v.around[3] * v.unit, c.w / ratio, c.h / ratio);
    paintOver(g, f.x, f.y, f.size, f);
  });
  if (!o.pret) { o.pret = true; toile.parentNode.classList.add('vivant'); }
}
let tour = 0;
function animer() { if (!tour) tour = requestAnimationFrame(tourner); }
function tourner(ms) {
  tour = 0;
  const vues = troupes.filter((o) => o.vue), calme = still();
  if (!vues.length || document.hidden || stage3d.broken) return;
  if (!calme || !stage3d.flames) animer();
  // Trente images par seconde suffisent à ces grandes flammes.
  if (ms - dernier < 30 && !calme) return;
  const dt = Math.min(0.1, (ms - dernier) / 1000);
  dernier = ms;
  for (const o of vues) dessinerTroupe(o, ms, dt, calme);
}
document.addEventListener('visibilitychange', animer);
VIF.addEventListener('change', animer);
pause.addEventListener('click', animer);

// Les petites flammes de la page.
for (const e of document.querySelectorAll('.fl[data-de]')) {
  const [, nom, couleur, [forme, visage], tenue] = BANDE.find((p) => p[1] === e.dataset.de);
  e.innerHTML = flameSvg(nom, joinShape(forme, visage), couleur, 'calm', tenue);
}
// L'essayage : une flamme au hasard, avec au plus trois objets.
const essai = document.getElementById('essai'), quoi = document.getElementById('essai-quoi');
function essayer(tenue, couleur, forme, visage) {
  essai.innerHTML = flameSvg('essai', joinShape(forme, visage), couleur, 'calm', tenue.join());
}
const tirage = (n) => Math.floor(chance() * n);
document.getElementById('essai-hasard').addEventListener('click', () => {
  const tenue = Array(SLOTS.length).fill(0);
  for (const famille of ['lunettes', 'tete', 'parure', 'outil', 'matiere'].sort(() => chance() - 0.5).slice(0, 3)) tenue[SLOTS.indexOf(famille)] = 1 + tirage(WARDROBE.niveaux[famille].length);
  essayer(tenue, FLAMES[tirage(FLAMES.length)], 1 + tirage(HAIRS.length - 1), 1 + tirage(FACES.length));
});
essayer([0, 0, 7, 3, 4, 0, 0, 0], '#ff502b', 2, 3);

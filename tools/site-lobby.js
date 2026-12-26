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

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
  [4, 'Lucas', '#d98fa6', [5, 3], 'Vampire', 'On lance une partie ?', 'Shall we play?'],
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
    ['Braise', '#8fa3d9', [2, 1], ['Dragon', 'Vampire', 'Ange'], 0.035, 0.985, 0.105, [0.14, 0.985, 0.17]], ['Bord', '#e8b04a', [9, 7], ['Gamer', 'Cupidon', 'Sirène'], 0.175, 0.985, 0.105, [0.38, 0.985, 0.17]],
    ['Bleu', '#d98fa6', [6, 1], ['Féerique', 'Fée des fleurs', 'Minou'], 0.825, 0.985, 0.105, [0.62, 0.985, 0.17]], ['Feu', '#6db3a4', [4, 2], ['Phénix', 'Céleste', 'Tempête'], 0.965, 0.985, 0.105, [0.86, 0.985, 0.17]]] },
  pied: { feu: [0.5, 0.9], gens: [
    ['P1', '#8fa3d9', [2, 1], ['Cosmonaute'], 0.1, 0.965, 0.15], ['P2', '#e8b04a', [5, 2], ['Sirène'], 0.3, 0.965, 0.15], ['P3', '#ff502b', [4, 7], ['Royal'], 0.5, 0.965, 0.15],
    ['P4', '#6db3a4', [8, 1], ['Vampire'], 0.7, 0.965, 0.15], ['P5', '#d98fa6', [3, 1], ['Kawaii'], 0.9, 0.965, 0.15]] },
};
// Une flamme prête à peindre : ses tenues, et ce qui bouge en elle.
const figurant = (cle, color, [f, v], tenues) => ({ color, formes: tenues.map((t) => flameForm(cle, joinShape(f, v), habit(t))), porte: 0, tour: 0, voix: 0, gx: 0, gy: 0.1, clin: 1 + chance() * 4 });
// Elle s'éteint, change de tenue, et se rallume. Rend sa vie, de 0 à 1.
const MUE = 0.8;
function muer(p, dt, changer) {
  if (!p.tour) return 1;
  const avant = p.tour;
  p.tour = Math.max(0, p.tour - dt / MUE);
  if (avant > 0.5 && p.tour <= 0.5) changer();
  const k = Math.abs(p.tour - 0.5) * 2;
  return p.tour ? k * k * (3 - 2 * k) : 1;
}
// Le regard glisse vers un point, et l'œil cligne.
function regarder(p, dx, dy, dt, calme) {
  p.gx = calme ? 0 : ease(p.gx, dx, 6, dt); p.gy = calme ? 0.1 : ease(p.gy, dy, 6, dt);
  p.clin -= dt; if (p.clin < -0.14) p.clin = 2 + chance() * 4.5;
}
// Ce que `volumes`, `paintBehind` et `paintOver` attendent d'une flamme. `hx`, `hy` : vers le feu.
function pose(p, x, y, size, t, { parle = false, spin = 0, vie = 1, hx = 0, hy = 1, calme = false } = {}) {
  const f = { x, y, size, form: p.formes[p.porte], mood: parle ? 'talking' : 'calm', color: p.color, now: { t, level: p.voix, pose: POSES.calm, life: vie, lean: 0, shock: 0, shout: 0, gum: calme ? undefined : gumAt(p, parle) }, light: { sky: [1.05, 0.98, 0.95], day: 0.62, fx: hx, fy: hy, behind: false, warm: 0.42, own: 0.24 + 0.25 * p.voix }, gaze: { x: p.gx, y: p.gy, aim: 0, blink: p.clin < 0 && !calme }, back: false, spin, shown: 1 };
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
    const vie = muer(p, dt, () => { p.porte = (p.porte + 1) % p.formes.length; });
    const hx = feu[0] * w - x, hy = feu[1] * h - (y - size * 0.35), n = Math.hypot(hx, hy) || 1;
    return pose(p, x, y, size, calme ? 0 : ms / 1000 + 1, { parle, vie, hx: hx / n, hy: hy / n, calme });
  });
  peindre(g, liste, ratio);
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
  e.innerHTML = flameSvg(nom, joinShape(forme, visage), couleur, 'calm', habit(tenue));
}

// La garde-robe : celle des réglages de Zogmate (`wardrobePage`), avec la carte et
// les prix de l'application Windows.
const atelier = document.getElementById('garde');
Object.assign(S, { wardrobe: true });
const mayWear = () => true, sendShape = () => {}, sendSkin = () => {};
// Une flamme à deux yeux, sans rien : `porte` est validé, `essai` ne l'est pas encore.
const garde = { vue: false, libre: true, rang: 0, porte: null, sous: null, essai: { shape: joinShape(9, 7), skin: [], color: FLAMES[1], sous: [] } };
garde.porte = garde.essai;
const store = { get: (quoi, sinon) => garde.essai[quoi] ?? sinon, set: (quoi, valeur) => { garde.essai = { ...garde.essai, [quoi]: valeur, ...(quoi === 'skin' && { sous: garde.sous }) }; } };
// Les prix de `rules.rs` : un par rareté, et 30 % de moins pour un pack.
const PRIX = [0, 100, 250, 600, 1200, 3000];
function prix(b, famille, nom, rang) {
  const pack = famille === 'Packs' && PACKS.find((p) => p.name === nom);
  let cout = PRIX[rang] || 0;
  if (pack) cout = Math.floor((SLOTS.reduce((n, slot, i) => n + (pack.skin[i] ? PRIX[WARDROBE.niveaux[slot][pack.skin[i] - 1]] || 0 : 0), 0) * 70 + 500) / 1000) * 10;
  if (cout) b.append(el('em', '', cout));
}
function teintes() {
  const g = el('div', 'teinte'), rang = el('div', 'flames'), { color } = garde.essai;
  const teindre = (c) => { store.set('color', c); drawDesk(); };
  for (const c of FLAMES) {
    const b = el('button', c === color ? 'on' : '');
    b.type = 'button'; b.style.background = c; b.setAttribute('aria-label', `${tr('Ma flamme')} ${c}`); b.setAttribute('aria-pressed', c === color);
    b.onclick = () => teindre(c);
    rang.append(b);
  }
  const own = el('label', 'own'), more = el('label', 'more', tr('Couleur personnalisée')), input = el('input');
  own.hidden = FLAMES.includes(color); own.style.background = color;
  input.type = 'color'; input.id = own.htmlFor = 'flame-color'; input.value = color; input.setAttribute('aria-label', tr('Couleur personnalisée'));
  input.onchange = () => teindre(input.value);
  more.append(input); rang.append(own, more);
  g.append(el('h4', '', tr('Ma flamme')), el('p', '', tr('Sa couleur est aussi celle de ton pseudo.')), rang);
  return g;
}
// Tout se redessine à chaque choix, comme dans l'application : le rayon garde sa place.
function drawDesk() {
  garde.sous = null;
  const avant = atelier.querySelector('.stock'), [haut, gauche] = avant ? [avant.scrollTop, avant.firstElementChild?.nextElementSibling?.scrollLeft || 0] : [0, 0];
  const tenu = atelier.contains(document.activeElement) ? [...atelier.querySelectorAll('button')].indexOf(document.activeElement) : -1;
  atelier.replaceChildren();
  wardrobePage(atelier, S.clients.get(S.me), tr('Toi'), garde.essai.color);
  const [carte, cherche, onglets, stock] = atelier.children, cote = carte.querySelector('.side'), droite = el('div', 'droite');
  const essai = ['shape', 'skin', 'color'].some((k) => String(garde.essai[k]) !== String(garde.porte[k]));
  const annuler = deskButton(tr('Annuler'), '', () => { garde.essai = garde.porte; drawDesk(); }), valider = deskButton(tr('Valider'), '', () => { garde.porte = garde.essai; drawDesk(); }, 'primary');
  annuler.disabled = valider.disabled = !essai;
  cote.prepend(annuler, valider);
  cote.before(el('strong', '', tr('Toi')), el('p', '', tr(essai ? "À l'essai : valide pour la porter" : 'Ta tenue du moment')));
  stock.className = 'stock';
  droite.append(teintes(), cherche, onglets, stock);
  atelier.append(droite);
  // Une autre famille s'ouvre en haut.
  onglets.addEventListener('click', () => { stock.scrollTop = 0; });
  stock.scrollTop = haut;
  const rang = stock.querySelector('.shapes');
  if (rang) rang.scrollLeft = gauche;
  if (tenu >= 0) atelier.querySelectorAll('button')[tenu]?.focus({ preventScroll: true });
}
// Jusqu'au premier geste, elle passe d'une tenue à l'autre.
const VEDETTES = ['Dragon', 'Licorne', 'Phénix', 'Cosmonaute', 'Sirène', 'Gamer', 'Céleste', 'Pirate', 'Fée des fleurs', 'Royal'];
function defiler() {
  if (!garde.libre || !garde.vue || document.hidden || (still() && garde.rang)) return;
  garde.essai = garde.porte = { ...garde.porte, skin: wearingPack([], PACKS.find((p) => p.name === VEDETTES[garde.rang % VEDETTES.length])) };
  garde.rang++; chosenAt = performance.now() / 1000;
  drawDesk();
}
for (const geste of ['pointerdown', 'focusin', 'wheel']) atelier.addEventListener(geste, () => { garde.libre = false; }, { passive: true });
new IntersectionObserver(([e]) => { garde.vue = e.isIntersecting; if (!garde.rang) defiler(); }).observe(atelier);
setInterval(defiler, 3600);
drawDesk();
new MutationObserver(drawDesk).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });

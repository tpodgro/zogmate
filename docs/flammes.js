// Les flammes du site : contour recalculé à chaque image par flamme.js, le
// composant de l'identité. Rien n'est étiré, tourné ni déplacé.
import { adn, trace, enSVG, POSES, melange } from './flamme.js';

const ENCRE = '#141518';
// clé, coiffure, couleur
const GENS = {
  thomas: ['Thomas', 2, '#D98FA6'], chloe: ['Chloé', 1, '#6DB3A4'], clara: ['Clara', 3, '#8FA3D9'],
  lucas: ['Lucas', 5, '#D98FA6'], lena: ['Léna', 8, '#E8B04A'], samir: ['Samir', 9, '#FF502B'],
  axel: ['Axel', 6, '#6DB3A4'], emma: ['Emma', 4, '#D98FA6'], noe: ['Noé', 7, '#8FA3D9'],
  tim: ['Tim', 6, '#E8B04A'], marque: ['Zogmate', 0, ENCRE]
};
// Les sept places du Salon, en pour cent de l'image : x, y de la base, largeur.
const PLACES = [
  ['samir', 44.85, 40.5, 9.1, 'mic'], ['axel', 55.15, 40.5, 9.1], ['lucas', 32, 46.3, 9.8], ['lena', 68, 46.3, 9.8],
  ['chloe', 23.3, 68.5, 12.3], ['clara', 76.7, 68.5, 12.3, 'son'], ['thomas', 50, 88.7, 14.6]
];
const DIT = {
  fr: { lucas: 'On lance une partie ?', samir: 'Pardon, j\'étais en muet.', axel: 'On est bien, ici.', lena: 'Salut ! Assieds-toi.', chloe: 'Je t\'entends bien.', clara: 'Me revoilà.', thomas: 'C\'est toi.' },
  en: { lucas: 'Shall we play?', samir: 'Sorry, I was muted.', axel: 'Nice and warm here.', lena: 'Hi! Have a seat.', chloe: 'I can hear you fine.', clara: 'I\'m back.', thomas: 'That\'s you.' }
};
const calme = matchMedia('(prefers-reduced-motion: reduce)');
let arret = false;

function yeux(etat, encre) {
  const blanc = encre === ENCRE ? '#fff' : ENCRE;
  const trait = d => `<path d="${d}" fill="none" stroke="${encre}" stroke-width="17" stroke-linecap="round" stroke-linejoin="round"/>`;
  return [-1, 1].map(s => {
    const x = 200 + s * 62, t = -s * 5;
    if (etat === 'mic') return trait(`M${x - 46} 263H${x + 46}`);
    if (etat === 'afk') return trait(`M${x - 46} 262q46 44 92 0`);
    if (etat === 'son') return trait(s < 0 ? 'M104 236l58 26-58 26' : 'M296 236l-58 26 58 26');
    if (etat === 'parle') return `<circle cx="${x}" cy="258" r="46" fill="${encre}"/><circle cx="${x}" cy="258" r="23" fill="${blanc}"/>`;
    return `<path d="M${x - 46} ${234 - t}L${x + 46} ${234 + t}C${x + 46} 307.6 ${x - 46} 307.6 ${x - 46} ${234 - t}z" fill="${encre}"/>` +
      `<path d="M${x - 23} ${232 - t * .5}L${x + 23} ${232 + t * .5}C${x + 23} 282 ${x - 23} 282 ${x - 23} ${232 - t * .5}z" fill="${blanc}"/>`;
  }).join('');
}

// Les braises : une grille de points qui s'allume de bas en haut avec la voix.
const chaud = k => {
  const c = Math.max(0, Math.min(1, k)), m = (a, b) => Math.round(a + (b - a) * c);
  return `rgb(${m(255, 255)},${m(80, 208)},${m(43, 138)})`;
};
function semer(svg) {
  const c = +svg.dataset.c, l = +svg.dataset.l;
  svg.setAttribute('viewBox', `0 0 ${c * 5} ${l * 5}`);
  svg.innerHTML = Array.from({ length: c * l }, (_, i) =>
    `<circle cx="${(i % c + .5) * 5}" cy="${(l - (i / c | 0) - .5) * 5}" r="1" fill="#3B3C44"/>`).join('');
}
function souffler(svg, t, v, coupe) {
  const c = +svg.dataset.c, l = +svg.dataset.l, q = Math.floor(t * 14);
  if (svg._q === q) return;
  svg._q = q;
  for (let i = 0; i < svg.children.length; i++) {
    const x = c > 1 ? i % c / (c - 1) : .5, y = i / c | 0;
    const h = v * (.42 + .58 * Math.exp(-((x - .42) ** 2) / .07)) * (.62 + .38 * Math.sin(q * .9 + (i % c) * 2.3)) * (l + .6);
    const k = Math.max(0, Math.min(1, h - y)), vif = !coupe && (k > .1 || y === 0 && v > .03);
    svg.children[i].setAttribute('fill', vif ? chaud(y / (l - .4)) : coupe && y === 0 ? '#FF5C7A' : '#3B3C44');
    svg.children[i].setAttribute('r', (5 * (vif ? .3 + .12 * Math.max(k, .3) : .2)).toFixed(2));
  }
}
const voix = (t, g) => Math.min(1, .17 + .88 * Math.abs(Math.sin(t * 9.1 + g * 9) * Math.sin(t * 3.7 + g * 5)) ** .7 * (.65 + .35 * Math.sin(t * 1.3 + g * 3)));

const flammes = [];
function naitre(el) {
  const [cle, coiffure, couleur] = GENS[el.dataset.qui];
  const f = { el, forme: adn(cle, coiffure), etat: el.dataset.etat, niveau: 0, g: flammes.length * .37 + .2, vue: false,
    encre: couleur === ENCRE ? '#FF502B' : ENCRE, dos: 'dos' in el.dataset, braises: el.querySelector('.braises') };
  f.pose = f.de = POSES[f.etat]; f.passe = 1;
  el.insertAdjacentHTML('afterbegin', `<svg viewBox="20 0 360 380" aria-hidden="true"><path fill="${couleur}"/><g></g></svg>`);
  f.trait = el.querySelector('path'); f.yeux = el.querySelector('g');
  if (f.braises) semer(f.braises);
  flammes.push(f);
  changer(f, f.etat);
  dessiner(f, 0, 0);
  return f;
}
function changer(f, etat) {
  if (POSES[etat] !== POSES[f.etat]) { f.de = f.pose; f.passe = 0; }
  f.etat = etat;
  f.el.dataset.etat = etat;
  if (!f.dos) f.yeux.innerHTML = yeux(etat, f.encre);
  if (calme.matches || arret) { f.passe = 1; dessiner(f, 0, 0); }
}
function dessiner(f, t, dt) {
  const cible = f.etat === 'parle' && t ? voix(t, f.g) : 0;
  f.niveau += (cible - f.niveau) * (1 - Math.exp(-dt / (cible > f.niveau ? .07 : .17)));
  f.passe = Math.min(1, f.passe + dt / .35);
  f.pose = melange(f.de, POSES[f.etat], f.passe * f.passe * (3 - 2 * f.passe));
  f.trait.setAttribute('d', enSVG(trace(f.forme, t, { niveau: f.niveau, pose: f.pose })));
  if (f.braises) souffler(f.braises, t, f.niveau, f.etat === 'mic' || f.etat === 'son');
}

// Le cercle autour du feu : une personne parle à la fois, et un clic donne la parole.
const feu = document.getElementById('feu'), sol = feu.querySelector('.sol'), cercle = [];
let parleur = null, bulle = null, fin = 0;
function parler(f, dit) {
  if (parleur && parleur !== f) changer(parleur, 'ok');
  if (bulle) { bulle.remove(); bulle = null; }
  parleur = f;
  changer(f, 'parle');
  if (dit) {
    bulle = document.createElement('i');
    bulle.className = 'dit';
    bulle.textContent = DIT[document.documentElement.lang === 'en' ? 'en' : 'fr'][f.el.dataset.qui];
    f.el.append(bulle);
  }
}
const nommer = () => cercle.forEach(f => {
  const en = document.documentElement.lang === 'en', toi = f.dos;
  const nom = toi ? (en ? 'You' : 'Toi') : GENS[f.el.dataset.qui][0];
  f.el.querySelector('b').textContent = nom;
  f.el.setAttribute('aria-label', toi ? (en ? 'You: talk' : 'Toi : parler') : (en ? 'Let ' + nom + ' talk' : 'Donner la parole à ' + nom));
});
PLACES.slice().sort((a, b) => a[2] - b[2]).forEach(([qui, x, y, c, etat]) => {
  const b = document.createElement('button');
  b.type = 'button'; b.className = 'fl siege'; b.dataset.qui = qui; b.dataset.etat = etat || 'ok';
  if (qui === 'thomas') b.dataset.dos = '';
  b.style.cssText = `--x:${x};--c:${c};top:${y}%`;
  b.innerHTML = '<span class="plaque"><b></b><svg class="braises" data-c="4" data-l="4" aria-hidden="true"></svg>' +
    ['micro', 'casque'].map(n => `<svg class="coupe ${n}" aria-hidden="true"><use href="img/icones.svg#${n}_coupe"/></svg>`).join('') + '</span>';
  sol.append(b);
  const f = naitre(b);
  cercle.push(f);
  b.addEventListener('click', () => { parler(f, true); fin = performance.now() / 1000 + 3.5; });
});
nommer();
new MutationObserver(nommer).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });

document.querySelectorAll('.fl:not(.siege)').forEach(naitre);
const spectre = document.querySelector('.tuiles .braises');
semer(spectre);

// Le logo : sa flamme ondule doucement, et s'anime comme une voix au survol.
// À l'arrêt, elle reprend le tracé validé, celui du fichier.
const logos = [...document.querySelectorAll('.logo')].map(el => {
  const l = { el, trait: el.querySelector('.logo-flamme'), forme: adn('Zogmate', 0), niveau: 0, vue: false, survol: false };
  l.fixe = l.trait.getAttribute('d');
  el.addEventListener('pointerenter', () => { l.survol = true; });
  el.addEventListener('pointerleave', () => { l.survol = false; });
  return l;
});
function onduler(l, t, dt) {
  const cible = l.survol ? voix(t, .3) : 0;
  l.niveau += (cible - l.niveau) * (1 - Math.exp(-dt / (cible > l.niveau ? .07 : .17)));
  l.trait.setAttribute('d', enSVG(trace(l.forme, t, { niveau: l.niveau })));
}

const oeil = new IntersectionObserver(l => l.forEach(e => {
  if (e.target === spectre) spectre._vu = e.isIntersecting;
  else [...flammes, ...logos].find(f => f.el === e.target).vue = e.isIntersecting;
}));
flammes.forEach(f => oeil.observe(f.el));
logos.forEach(l => oeil.observe(l.el));
oeil.observe(spectre);

let avant = 0, boucle = 0;
function image(ms) {
  const t = ms / 1000, dt = Math.min(.1, t - avant);
  avant = t;
  if (t > fin) {
    const libres = cercle.filter(f => f !== parleur && f.etat === 'ok' && !f.dos);
    if (libres.length) parler(libres[Math.floor(Math.random() * libres.length)], false);
    fin = t + 2.6 + Math.random() * 2;
  }
  flammes.forEach(f => { if (f.vue) dessiner(f, t, dt); });
  logos.forEach(l => { if (l.vue) onduler(l, t, dt); });
  if (spectre._vu) souffler(spectre, t, voix(t, .5), false);
  boucle = requestAnimationFrame(image);
}
const pause = document.getElementById('pause');
function regler() {
  cancelAnimationFrame(boucle);
  pause.hidden = calme.matches;
  if (calme.matches || arret) {
    flammes.forEach(f => { f.niveau = 0; dessiner(f, 0, 0); });
    logos.forEach(l => l.trait.setAttribute('d', l.fixe));
    spectre._q = null;
    souffler(spectre, 1.3, .8, false);
  } else boucle = requestAnimationFrame(image);
}
pause.addEventListener('click', () => {
  arret = !arret;
  pause.setAttribute('aria-pressed', arret);
  regler();
});
calme.addEventListener('change', regler);
regler();

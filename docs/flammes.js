// Les flammes du site : contour recalculé à chaque image par flamme.js, le
// composant de l'identité. Rien n'est étiré, tourné ni déplacé.
import { adn, trace, enSVG, POSES, melange } from './flamme.js';

const ENCRE = '#141518';
// clé, coiffure, couleur
const GENS = { marque: ['Zogmate', 0, ENCRE] };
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

document.querySelectorAll('.fl[data-qui]').forEach(naitre);
// L'accueil seul a le spectre et le bouton de pause.
const spectre = document.getElementById('spectre');
if (spectre) semer(spectre);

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
if (spectre) oeil.observe(spectre);

let avant = 0, boucle = 0;
function image(ms) {
  const t = ms / 1000, dt = Math.min(.1, t - avant);
  avant = t;
  flammes.forEach(f => { if (f.vue) dessiner(f, t, dt); });
  logos.forEach(l => { if (l.vue) onduler(l, t, dt); });
  if (spectre?._vu) souffler(spectre, t, voix(t, .5), false);
  boucle = requestAnimationFrame(image);
}
const pause = document.getElementById('pause');
function regler() {
  cancelAnimationFrame(boucle);
  if (calme.matches || arret) {
    flammes.forEach(f => { f.niveau = 0; dessiner(f, 0, 0); });
    logos.forEach(l => l.trait.setAttribute('d', l.fixe));
    if (spectre) { spectre._q = null; souffler(spectre, 1.3, .8, false); }
  } else boucle = requestAnimationFrame(image);
}
pause?.addEventListener('click', () => { arret = !arret; regler(); });
calme.addEventListener('change', regler);
regler();

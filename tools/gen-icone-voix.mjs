// Dessine l'icône de Zogmate quand on parle : assets/icone-voix.png.
//
// Quatre forces de voix, de gauche à droite. En haut l'icône entière, pour la
// zone de notification et la barre des tâches ; en bas la pastille posée sur le
// bouton de la barre des tâches quand Windows garde l'icône d'origine (épinglé,
// ou installé par le Store). Le contour est celui du site, docs/flamme.js.
//
//     NODE_PATH=$(npm root -g) node tools/gen-icone-voix.mjs
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const at = (path) => fileURLToPath(new URL(`../${path}`, import.meta.url));
const code = readFileSync(at('docs/flamme.js'), 'utf8');
const { adn, trace, enSVG, POSES } = await import(`data:text/javascript,${encodeURIComponent(code)}`);

const SIZE = 128, INK = '#141518', ORANGE = '#FF502B';
const FLAMES = ['#FFB52E', '#FFCB47', '#FFE07A', '#FFF3B8'];
const TALL = [0.8, 1.05, 1.28, 1.5];
const WIDE = [0.74, 0.77, 0.8, 0.83];
const DISCS = [84, 116, 148, 180];

const eye = (x) => `<circle cx="${x}" cy="258" r="46" fill="${INK}"/><circle cx="${x}" cy="258" r="22" fill="#fff"/>`;
const svg = (x, y, inside) => `<svg x="${x * SIZE}" y="${y * SIZE}" width="${SIZE}" height="${SIZE}" viewBox="0 0 400 400">${inside}</svg>`;
const icon = (n) => {
  const form = enSVG(trace(adn('zogmate', 0), 0, { pose: { ...POSES.ok, grande: TALL[n], autres: TALL[n] * 0.95 } }));
  const k = WIDE[n];
  return svg(n, 0, `<rect width="400" height="400" rx="92" fill="${ORANGE}"/>`
    + `<g transform="translate(${200 - 199 * k} ${352 - 368 * k}) scale(${k})"><path d="${form}" fill="${FLAMES[n]}"/>${eye(138)}${eye(262)}</g>`);
};
const disc = (n) => svg(n, 1, `<circle cx="200" cy="200" r="${DISCS[n]}" fill="${FLAMES[n]}" stroke="${INK}" stroke-width="36"/>`);
const all = FLAMES.map((_, n) => icon(n) + disc(n)).join('');

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 4 * SIZE, height: 2 * SIZE } });
await page.setContent(`<body style="margin:0"><svg style="display:block" width="${4 * SIZE}" height="${2 * SIZE}">${all}</svg>`);
await page.screenshot({ path: at('assets/icone-voix.png'), omitBackground: true });
await browser.close();

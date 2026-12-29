// Dessine le village de « Loup-garou » et les cartes de ses rôles, dans `assets/jeux/`.
//
//   node tools/gen-village.mjs
//
// Il faut Playwright et son Chromium : tout est dessiné en SVG puis photographié.
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const OUT = fileURLToPath(new URL('../assets/jeux/', import.meta.url));

// Toujours le même tirage : relancer l'outil redonne les mêmes images.
let state = 7;
const rand = (a = 0, b = 1) => { state = (state * 16807) % 2147483647; return a + (b - a) * (state / 2147483647); };

// --- Le village -------------------------------------------------------------------
const W = 1600, H = 1000;
const NIGHT = {
  sky: ['#0b1030', '#1d2350', '#46366b'], orb: '#ffeec4', halo: '#ffe2a0', at: [1190, 215], r: 92, stars: true,
  hills: ['#2c2a5a', '#211f48', '#171636'], wall: ['#2b2448', '#352a50', '#241e40'], roof: ['#15122c', '#1b1534', '#120f27'],
  window: '#ffc35a', glow: 0.75, ground: ['#1b1838', '#0f0d22'], path: '#2b2548', tree: ['#14132f', '#0d0c22'], mist: '#8d83c9',
};
const DAY = {
  sky: ['#5fb2e0', '#a9d8ea', '#ffe3b8'], orb: '#fff6d8', halo: '#fff0b8', at: [330, 250], r: 80, stars: false,
  hills: ['#9cc6b4', '#6faa8a', '#4a8a68'], wall: ['#f3e2c4', '#ecd2ac', '#f7ead2'], roof: ['#b5543a', '#9c4632', '#c4653f'],
  window: '#5a7d92', glow: 0, ground: ['#7fb26b', '#4f8a55'], path: '#dcc395', tree: ['#3a7a58', '#2c6449'], mist: '#ffffff',
};
function hill(y, wave, color) {
  let d = `M0 ${H}V${y}`;
  for (let x = 0; x <= W; x += 100) d += `L${x} ${y + Math.sin(x / 210 + y) * wave + Math.sin(x / 90 + y * 2) * wave * 0.3}`;
  return `<path d="${d}V${H}Z" fill="${color}"/>`;
}
const pine = (x, y, s, color) => `<g transform="translate(${x} ${y}) scale(${s})" fill="${color}"><rect x="-5" y="-14" width="10" height="16"/><path d="M0-150-30-92-17-96-42-50-24-55-54-8Q0 6 54-8L24-55 42-50 17-96 30-92Z"/></g>`;
function house(x, y, w, h, p, n) {
  const wall = p.wall[n % 3], roof = p.roof[n % 3], over = w * 0.13, top = y - h, peak = top - w * 0.62, out = [];
  out.push(`<rect x="${x + w * 0.68}" y="${peak + w * 0.12}" width="${w * 0.13}" height="${w * 0.4}" fill="${roof}"/>`);
  out.push(`<rect x="${x}" y="${top - 4}" width="${w}" height="${h + 4}" fill="${wall}"/><path d="M${x} ${top}L${x + w / 2} ${peak + 12}L${x + w} ${top}Z" fill="${wall}"/>`);
  // Des colombages.
  out.push(`<g stroke="${roof}" stroke-width="${w * 0.035}" opacity=".6"><path d="M${x} ${top}H${x + w}M${x + w / 2} ${top}V${peak + 20}M${x + 3} ${y}V${top}M${x + w - 3} ${y}V${top}"/></g>`);
  out.push(`<path d="M${x - over} ${top + w * 0.08}L${x + w / 2} ${peak}L${x + w + over} ${top + w * 0.08}" fill="none" stroke="${roof}" stroke-width="${w * 0.12}" stroke-linejoin="round" stroke-linecap="round"/>`);
  const pane = (px, py, s) => (p.glow ? `<circle cx="${px + s / 2}" cy="${py + s / 2}" r="${s * 2.1}" fill="url(#lamp)"/>` : '') + `<rect x="${px}" y="${py}" width="${s}" height="${s * 1.15}" rx="${s * 0.12}" fill="${p.window}"/><path d="M${px + s / 2} ${py}v${s * 1.15}M${px} ${py + s * 0.56}h${s}" stroke="${roof}" stroke-width="${s * 0.12}"/>`;
  out.push(pane(x + w * 0.14, top + h * 0.22, w * 0.2), pane(x + w * 0.66, top + h * 0.22, w * 0.2));
  if (n % 2) out.push(pane(x + w * 0.41, top - w * 0.24, w * 0.16));
  out.push(`<path d="M${x + w * 0.39} ${y}v${-h * 0.42}a${w * 0.11} ${w * 0.11} 0 0 1 ${w * 0.22} 0v${h * 0.42}Z" fill="${roof}"/>`);
  return out.join('');
}
function village(p) {
  state = 7;
  const out = [], [ox, oy] = p.at;
  out.push(`<defs><linearGradient id="sky" x2="0" y2="1"><stop stop-color="${p.sky[0]}"/><stop offset=".45" stop-color="${p.sky[1]}"/><stop offset=".8" stop-color="${p.sky[2]}"/></linearGradient>
    <linearGradient id="ground" x2="0" y2="1"><stop stop-color="${p.ground[0]}"/><stop offset="1" stop-color="${p.ground[1]}"/></linearGradient>
    <radialGradient id="halo"><stop stop-color="${p.halo}" stop-opacity=".55"/><stop offset=".35" stop-color="${p.halo}" stop-opacity=".2"/><stop offset="1" stop-color="${p.halo}" stop-opacity="0"/></radialGradient>
    <radialGradient id="lamp"><stop stop-color="#ffb347" stop-opacity="${p.glow}"/><stop offset="1" stop-color="#ffb347" stop-opacity="0"/></radialGradient></defs>
    <rect width="${W}" height="${H}" fill="url(#sky)"/>`);
  if (p.stars) for (let n = 0; n < 130; n++) out.push(`<circle cx="${rand(0, W)}" cy="${rand(0, 520)}" r="${rand(0.8, 2.6)}" fill="#fff" opacity="${rand(0.25, 0.9)}"/>`);
  out.push(`<circle cx="${ox}" cy="${oy}" r="${p.r * 4.6}" fill="url(#halo)"/><circle cx="${ox}" cy="${oy}" r="${p.r}" fill="${p.orb}"/>`);
  if (p.stars) for (const [x, y, r] of [[-32, -24, 19], [26, 12, 25], [-14, 42, 13], [38, -40, 10], [-54, 18, 9]]) out.push(`<circle cx="${ox + x}" cy="${oy + y}" r="${r}" fill="#e6cf97" opacity=".55"/>`);
  for (const [x, y, s] of [[260, 170, 1], [780, 120, 0.7], [1420, 330, 0.9]]) out.push(`<g transform="translate(${x} ${y}) scale(${s})" fill="${p.mist}" opacity="${p.stars ? 0.1 : 0.75}"><ellipse rx="130" ry="24"/><ellipse cx="-35" cy="-20" rx="55" ry="30"/><ellipse cx="32" cy="-26" rx="66" ry="36"/></g>`);
  out.push(hill(560, 46, p.hills[0]), hill(625, 34, p.hills[1]));
  for (let x = -20; x < W + 40; x += rand(38, 66)) out.push(pine(x, 668 + rand(-14, 14), rand(0.5, 0.85), p.hills[2]));
  out.push(hill(668, 14, p.hills[2]));
  // Le clocher, puis les maisons.
  out.push(`<rect x="752" y="440" width="92" height="300" fill="${p.wall[1]}"/><path d="M734 452 798 290 862 452Z" fill="${p.roof[0]}"/><path d="M798 252v46M784 268h28" stroke="${p.roof[0]}" stroke-width="7"/><path d="M780 540v-36a18 18 0 0 1 36 0v36Z" fill="${p.glow ? p.window : p.roof[1]}"/>`);
  let n = 0;
  for (const [x, y, w, h] of [[70, 742, 118, 92], [236, 726, 104, 84], [420, 738, 122, 96], [590, 728, 108, 90], [894, 730, 112, 90], [1056, 740, 124, 96], [1240, 726, 104, 86], [1396, 742, 126, 96]]) out.push(house(x, y, w, h, p, n++));
  out.push(`<path d="M0 ${H}V742Q400 706 800 722T1600 742V${H}Z" fill="url(#ground)"/><path d="M742 726Q700 830 430 ${H}H1170Q900 830 858 726Z" fill="${p.path}" opacity=".85"/>`);
  for (const [x, y, s] of [[-6, 860, 2.1], [128, 960, 2.7], [1612, 850, 2.1], [1486, 964, 2.8], [286, 1010, 1.7], [1330, 1016, 1.8]]) out.push(pine(x, y, s, p.tree[s > 2 ? 1 : 0]));
  out.push(`<g fill="${p.mist}" opacity="${p.stars ? 0.07 : 0.16}"><ellipse cx="420" cy="760" rx="560" ry="26"/><ellipse cx="1240" cy="786" rx="520" ry="24"/></g>`);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="100%" height="100%" preserveAspectRatio="xMidYMid slice">${out.join('')}</svg>`;
}

// --- Les cartes : une flamme par rôle -------------------------------------------------
const CW = 360, CH = 440;
const BODY = 'M0-122C20-80 82-44 84 24 86 78 48 102 0 102S-86 78-84 24C-82-44-20-80 0-122Z';
function flame(id, light, dark, eyes = '#1a1423') {
  return `<defs><radialGradient id="b${id}" cy=".72" r=".75"><stop stop-color="${light}"/><stop offset="1" stop-color="${dark}"/></radialGradient></defs>
    <ellipse cy="106" rx="74" ry="13" fill="#000" opacity=".28"/><path d="${BODY}" fill="url(#b${id})"/>
    <path d="M0-20C10 8 42 24 40 58 38 84 20 94 0 94S-38 84-40 58C-42 24-10 8 0-20Z" fill="#fff" opacity=".16"/>
    <g fill="${eyes}"><ellipse cx="-28" cy="18" rx="9.5" ry="13"/><ellipse cx="28" cy="18" rx="9.5" ry="13"/></g><g fill="#fff"><circle cx="-24" cy="13" r="3.6"/><circle cx="32" cy="13" r="3.6"/></g>`;
}
const smile = (y = 44, w = 13) => `<path d="M${-w} ${y}Q0 ${y + 13} ${w} ${y}" fill="none" stroke="#1a1423" stroke-width="5" stroke-linecap="round"/>`;
const cheeks = '<g fill="#ff6a5a" opacity=".45"><ellipse cx="-50" cy="38" rx="11" ry="7"/><ellipse cx="50" cy="38" rx="11" ry="7"/></g>';
const heart = (x, y, s, ink = '#ff5b7f') => `<path transform="translate(${x} ${y}) scale(${s})" d="M0 9C-14 0-11-11-5-11-2-11 0-8 0-6 0-8 2-11 5-11 11-11 14 0 0 9Z" fill="${ink}"/>`;
const ROLES = {
  Villager: ['#5e8f4e', '#2d5236', () => `${flame(0, '#ffcf7a', '#f08a34')}${cheeks}${smile()}
    <path d="M-108-44Q0-14 108-44 92-70 58-72 50-124 0-126-50-124-58-72-92-70-108-44Z" fill="#e9c469"/><path d="M-58-72Q0-52 58-72L56-84Q0-64-56-84Z" fill="#b5483a"/><g stroke="#c79b3f" stroke-width="3" fill="none"><path d="M-36-116Q-42-96-42-84M0-124V-78M36-116Q42-96 42-84M-84-54-66-64M84-54 66-64"/></g>
    <g transform="translate(98 52) rotate(14)"><path d="M0 60V-46" stroke="#8a5a34" stroke-width="9" stroke-linecap="round"/><path d="M-20-88V-58Q-20-44 0-44T20-58V-88M0-90V-46" fill="none" stroke="#c9ccd6" stroke-width="7" stroke-linecap="round"/></g>`],
  Wolf: ['#7a2740', '#2c1230', () => `<path d="M78 62Q142 66 132 0 118 26 78 24Z" fill="#4c4a63"/><path d="M-76-34-92-128-18-88ZM76-34 92-128 18-88Z" fill="#55536e"/><path d="M-70-54-80-104-38-80ZM70-54 80-104 38-80Z" fill="#c98a9c"/>${flame(1, '#8d8ba8', '#46445e', '#ffd23f')}
    <g fill="#1a1423"><ellipse cx="-28" cy="19" rx="3.6" ry="10"/><ellipse cx="28" cy="19" rx="3.6" ry="10"/></g><path d="M-48-6-14 6M48-6 14 6" stroke="#2f2d44" stroke-width="8" stroke-linecap="round"/>
    <ellipse cy="52" rx="38" ry="27" fill="#c9c7da"/><path d="M-11 34H11Q9 46 0 47-9 46-11 34Z" fill="#1a1423"/><path d="M-26 56Q0 72 26 56" fill="#5b1626" stroke="#1a1423" stroke-width="4"/><path d="M-20 58-14 74-8 62ZM20 58 14 74 8 62Z" fill="#fff"/><path d="M-84 60-104 78-82 80-92 98-66 92M84 60 104 78 82 80 92 98 66 92" fill="#46445e"/>`],
  Seer: ['#6a4bb0', '#2b1f5e', () => `<path d="M0-140C70-138 108-70 104 40L92 104H-92L-104 40C-108-70-70-138 0-140Z" fill="#8b5bd6"/><path d="M0-140C70-138 108-70 104 40L92 104H70Q92 0 0-86-92 0-70 104H-92L-104 40C-108-70-70-138 0-140Z" fill="#6a3fb5"/>${flame(2, '#ffd9f0', '#d87fc8')}${cheeks}
    <path d="M-62-46Q0-84 62-46" fill="none" stroke="#ffd35c" stroke-width="7"/><circle cy="-66" r="10" fill="#5ff0e0" stroke="#ffd35c" stroke-width="4"/>
    <circle cy="80" r="40" fill="#8fe9ff" opacity=".92"/><circle cy="80" r="40" fill="none" stroke="#e6fbff" stroke-width="4"/><path d="M-22 80Q0 58 22 80 0 102-22 80Z" fill="#fff"/><circle cy="80" r="9" fill="#4a2f8f"/><path d="M-30 118H30L22 104H-22Z" fill="#ffd35c"/>
    <g fill="#ffe89a"><path d="M-126-60l5 12 12 5-12 5-5 12-5-12-12-5 12-5ZM128-14l4 10 10 4-10 4-4 10-4-10-10-4 10-4Z"/></g>`],
  Witch: ['#2f7f6c', '#14363f', () => `${flame(3, '#c3f07a', '#5fae4b')}<path d="M-34 0-16 5M34 0 16 5" stroke="#1a1423" stroke-width="5" stroke-linecap="round"/><path d="M-14 46Q4 58 18 42" fill="none" stroke="#1a1423" stroke-width="5" stroke-linecap="round"/>
    <path d="M-104-34Q0-2 104-34 88-58 54-60 40-120 62-168 14-154-6-124-40-90-54-60-88-58-104-34Z" fill="#3b2a5e"/><path d="M-54-60Q0-40 54-60L50-78Q0-58-49-76Z" fill="#ff8a3c"/><rect x="-14" y="-74" width="28" height="22" rx="4" fill="none" stroke="#ffd35c" stroke-width="6"/>
    <g transform="translate(-100 62) rotate(-8)"><path d="M-9-36V-16Q-28-4-28 16-28 38 0 38T28 16Q28-4 9-16V-36Z" fill="#ffffff55" stroke="#eafff5" stroke-width="4"/><path d="M-25 10H25Q28 35 0 35T-25 10Z" fill="#48e08a"/><rect x="-12" y="-46" width="24" height="12" rx="4" fill="#a8743f"/></g>
    <g transform="translate(102 62) rotate(8)"><path d="M-9-36V-16Q-28-4-28 16-28 38 0 38T28 16Q28-4 9-16V-36Z" fill="#ffffff55" stroke="#f3eaff" stroke-width="4"/><path d="M-26 6H26Q30 35 0 35T-26 6Z" fill="#b04bf0"/><rect x="-12" y="-46" width="24" height="12" rx="4" fill="#a8743f"/></g>`],
  Hunter: ['#a8662f', '#46291c', () => `${flame(4, '#ffb36b', '#dd5b2c')}${smile(46, 10)}
    <path d="M-18 38Q0 28 18 38 30 44 38 36 30 54 14 50 0 44-14 50-30 54-38 36-30 44-18 38Z" fill="#5a2f1c"/>
    <path d="M-92-42Q0-22 92-42 74-62 54-64 46-110 6-106-10-118-34-104-52-92-54-64-74-62-92-42Z" fill="#3f7a4b"/><path d="M-54-64Q0-48 54-64L52-76Q0-60-53-76Z" fill="#274f33"/><path d="M40-72Q58-134 96-140 88-96 46-68Z" fill="#e8483f"/>
    <g transform="translate(108 54) rotate(12)"><path d="M0 62V-60" stroke="#6d4527" stroke-width="13" stroke-linecap="round"/><path d="M-46-24Q-34-62 0-62T46-24" fill="none" stroke="#c98a4b" stroke-width="9" stroke-linecap="round"/><path d="M-46-24 0 4 46-24" fill="none" stroke="#fff3df" stroke-width="3"/><path d="M0 4V-72" stroke="#dfe3ee" stroke-width="5"/><path d="M0-92-10-70H10Z" fill="#dfe3ee"/></g>`],
  Cupid: ['#e0708f', '#6e2a55', () => `<g fill="#fff" stroke="#f3c9d8" stroke-width="4"><path d="M-66 30Q-150 34-154-38-132-20-118-26-140-44-130-70-96-40-62-18Z"/><path d="M66 30Q150 34 154-38 132-20 118-26 140-44 130-70 96-40 62-18Z"/></g>${flame(5, '#ffd3c2', '#ff7d86')}${cheeks}${smile()}
    <ellipse cy="-134" rx="44" ry="12" fill="none" stroke="#ffe07a" stroke-width="8"/>
    <g transform="translate(-4 106) rotate(-14) scale(.92)"><path d="M-58 0Q0-52 58 0" fill="none" stroke="#b5743a" stroke-width="9" stroke-linecap="round"/><path d="M-58 0H58" stroke="#fff6e6" stroke-width="3"/><path d="M0 22V-38" stroke="#ffe07a" stroke-width="5"/>${heart(0, -44, 1.1, '#e02d58')}</g>${heart(-112, -104, 1.5)}${heart(116, -112, 1.1)}`],
  Girl: ['#3f8fc0', '#1c3a66', () => `<g fill="#b5622f"><path d="M-70-30Q-128-28-122 34-118 64-98 78-104 40-70 24ZM70-30Q128-28 122 34 118 64 98 78 104 40 70 24Z"/></g><g fill="#ff5b7f"><path d="M-104-22l-20-14v28ZM-104-22l20-14v28ZM104-22l-20-14v28ZM104-22l20-14v28Z"/></g>${flame(6, '#ffe39a', '#ffab4a')}${cheeks}
    <path d="M-80-16Q-66-84 0-104 66-84 80-16 40-56 6-52-38-54-80-16Z" fill="#c9703a"/><ellipse cy="52" rx="7" ry="9" fill="#1a1423"/>
    <g fill="#ffc774" stroke="#d9772b" stroke-width="3.5"><g transform="translate(-30 26) rotate(6)"><rect x="-25" y="-30" width="15" height="40" rx="7.5"/><rect x="-7.5" y="-36" width="15" height="44" rx="7.5"/><rect x="10" y="-30" width="15" height="40" rx="7.5"/><rect x="-26" y="-4" width="52" height="30" rx="14"/></g><g transform="translate(42 66) rotate(-14)"><rect x="-25" y="-30" width="15" height="40" rx="7.5"/><rect x="-7.5" y="-36" width="15" height="44" rx="7.5"/><rect x="10" y="-30" width="15" height="40" rx="7.5"/><rect x="-26" y="-4" width="52" height="30" rx="14"/></g></g>`],
};
function card([light, dark, draw], n) {
  const rays = Array.from({ length: 12 }, (_, i) => `<path d="M0 0-26-400 26-400Z" transform="rotate(${i * 30 + 15})"/>`).join('');
  return `<g transform="translate(${n * CW})"><defs><clipPath id="c${n}"><rect x="8" y="8" width="${CW - 16}" height="${CH - 16}" rx="34"/></clipPath><radialGradient id="g${n}" cy=".52" r=".72"><stop stop-color="${light}"/><stop offset="1" stop-color="${dark}"/></radialGradient></defs>
    <g clip-path="url(#c${n})"><rect width="${CW}" height="${CH}" fill="url(#g${n})"/><g transform="translate(${CW / 2} 236)" fill="#fff" opacity=".05">${rays}</g>
    <path d="M0 ${CH}V356Q90 328 180 338T360 350V${CH}Z" fill="${dark}"/>
    <g transform="translate(${CW / 2} 248)">${draw()}</g></g>
    <rect x="12" y="12" width="${CW - 24}" height="${CH - 24}" rx="31" fill="none" stroke="#ffe2a0" stroke-width="8"/><rect x="24" y="24" width="${CW - 48}" height="${CH - 48}" rx="22" fill="none" stroke="#ffe2a0" stroke-width="2" opacity=".55"/></g>`;
}
const cards = `<svg xmlns="http://www.w3.org/2000/svg" width="${CW * 7}" height="${CH}">${Object.values(ROLES).map(card).join('')}</svg>`;

const browser = await chromium.launch();
const page = await browser.newPage();
async function shoot(name, svg, w, h, quality) {
  // Le navigateur sait aussi écrire en WebP, transparence comprise.
  const data = await page.evaluate(async ([svg, w, h, quality]) => {
    const image = new Image();
    image.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg.replace('width="100%" height="100%"', `width="${w}" height="${h}"`));
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = w; canvas.height = h; canvas.getContext('2d').drawImage(image, 0, 0, w, h);
    return canvas.toDataURL('image/webp', quality).split(',')[1];
  }, [svg, w, h, quality]);
  const bytes = Buffer.from(data, 'base64');
  writeFileSync(OUT + name, bytes);
  console.log(name, `${w}x${h}`, `${Math.round(bytes.length / 1024)} Ko`);
}
await shoot('village-nuit.webp', village(NIGHT), W, H, 0.86);
await shoot('village-jour.webp', village(DAY), W, H, 0.86);
await shoot('village-mini.webp', village(NIGHT), 640, 400, 0.84);
await shoot('village-roles.webp', cards, CW * 7, CH, 0.9);
await browser.close();

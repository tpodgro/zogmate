// Ce qu'on entend du refuge sans que rien ne se passe à la table : le vent, le feu, la
// pièce où l'on est, et les pas de ceux qu'on voit. Comme `gui/murmur.rs`.
'use strict';

const HUMS = { Observatoire: 'observatoire', Cuisine: 'cuisine', Serre: 'serre', Atelier: 'atelier', Chaufferie: 'chaufferie' };
const FLOORS = { Serre: 'terre', Chaufferie: 'pierre', 'Réserve': 'pierre', 'Bûcher': 'pierre' };
const MY_STEPS = 0.55, THEIR_STEPS = 0.4, STEP_EARS = 8;
const fades = (d, near, away) => clamp(1 - (d - near) / (away - near));
const roomOf = ([x, y]) => plan().pieces.find((r) => x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h);
// Les fonds de cette vue. `at` : où je suis ; personne, je regarde de haut.
function nightBeds(v, at, ghost) {
  if (v.phase === 'Roles') return { nuit: 1, feu: 0.5 };
  if (v.phase === 'Meeting' || v.phase === 'Verdict') return { reunion: 0.8, feu: 0.6 };
  if (v.phase === 'Over') return { nuit: 0.5, feu: 0.9 };
  // Le feu grandit avec les corvées.
  const near = at ? fades(apart(at, plan().feu), 2, 13) : 0.5, out = { feu: near * near * (0.65 + 0.35 * v.done / Math.max(1, v.total)) };
  if (at) for (const r of plan().pieces) {
    if (HUMS[r.nom]) out[HUMS[r.nom]] = fades(Math.hypot(Math.max(r.x - at[0], at[0] - r.x - r.w, 0), Math.max(r.y - at[1], at[1] - r.y - r.h, 0)), 0, 4) ** 2;
  }
  if (v.trouble === 'Storm') out.tempete_fond = 1;
  else if (v.trouble === 'Gust') Object.assign(out, { bourrasque_fond: 1, nuit: 0.4 });
  else out.nuit = 1;
  // Éteint, ou caché dans un conduit, le monde s'éloigne.
  const part = ghost ? 0.45 : v.flue !== null ? 0.4 : 1;
  for (const name in out) out[name] *= part;
  if (ghost) out.fantome = 1;
  return out;
}
// Combien de fois cette flamme a touché le sol : le même rebond qu'à l'écran.
const landings = (secs, seat) => Math.floor((secs * 11 + seat) / Math.PI);
const nightSteps = new Map();
function stepSounds(v, secs) {
  const { me } = G.table, walks = [...night.others].filter(([, o]) => apart(o.at, o.to) > 0.06).map(([i, o]) => [i, o.at]);
  if (night.moving) walks.push([me, night.at]);
  const all = walks.filter(([i]) => !v.gone.includes(i));
  for (const i of nightSteps.keys()) if (!all.some((w) => w[0] === i)) nightSteps.delete(i);
  for (const [i, at] of all) {
    const n = landings(secs, i), level = i === me ? MY_STEPS : THEIR_STEPS * fades(apart(night.at, at), 1, STEP_EARS);
    if (nightSteps.get(i) === n) continue;
    nightSteps.set(i, n);
    if (level > 0.02) playEffects('Refuge', [`pas_${FLOORS[(roomOf(at) || {}).nom] || 'bois'}${((n + i) % 4) + 1}`], level);
  }
}
// Mon souffle revient, et les dernières secondes de la tempête s'entendent.
let nightWaits = [0, 0];
function countDown(v) {
  const { me } = G.table, secs = (ms) => Math.ceil(Math.max(0, ms - tableAge()) / 1000), now = [secs(v.breath), v.trouble === 'Storm' ? secs(v.storm) : 0], [breath, storm] = nightWaits;
  nightWaits = now;
  if (blows(v, me) && !gone(v, me) && breath > 0 && now[0] === 0) gameEffect('pret');
  if (now[1] >= 1 && now[1] <= 10 && now[1] !== storm) gameEffect('tic');
}
function murmur() {
  const t = G.table;
  if (!t || !G.shown || kindOf(t) !== 'Refuge') return setBeds('Refuge', {});
  loadTape('Refuge');
  if (paused()) return setBeds('Refuge', { nuit: 0.5 });
  if (stageOf(t) !== 'Refuge') return setBeds('Refuge', { nuit: 0.6, feu: 0.7 });
  if (!plan() || !plan().cases) return;
  const v = nightView(), walking = v.phase === 'Night' && t.me !== null;
  const beds = nightBeds(v, t.me === null ? null : night.at, gone(v, t.me));
  if (night.pours && night.doing !== false) beds.remplit = 1;
  setBeds('Refuge', beds);
  if (v.phase === 'Night') countDown(v);
  // Les mêmes secondes que le dessin : un pas s'entend quand il touche le sol.
  if (walking) stepSounds(v, performance.now() / 1000);
}
setInterval(murmur, 40);

// Le panel. Tout texte reçu passe par `el`, jamais par du HTML : une note de
// code cadeau ne peut rien exécuter ici.
'use strict';

const $ = (id) => document.getElementById(id);

// Un élément, ses propriétés, puis son contenu (textes ou éléments).
function el(tag, props, ...kids) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (k in node && k !== 'list') node[k] = v; else node.setAttribute(k, v);
  }
  node.append(...kids.flat().filter((k) => k !== null && k !== undefined && k !== false));
  return node;
}
function svg(tag, props, ...kids) {
  const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [k, v] of Object.entries(props || {})) node.setAttribute(k, v);
  node.append(...kids);
  return node;
}

const DAY = 86400;
const TIERS = { alpha: 'Alpha', vip: 'VIP', ambassadeur: 'Ambassadeur', moderateur: 'Modérateur', admin: 'Admin' };
const GIFTS = { alpha: '500 Sparks', vip: '1 000 Sparks', ambassadeur: '2 000 Sparks', moderateur: '3 500 Sparks', admin: 'tous les objets' };
const prize = (c) => (c.tier ? TIERS[c.tier] : count(c.amount, 'Spark', 'Sparks'));
const codeOf = (c) => (c.tier ? `code ${TIERS[c.tier]}` : `code de ${prize(c)}`);
const capital = (text) => text[0].toUpperCase() + text.slice(1);
const ERRORS = {
  refused: 'Clé ou code refusé. Prends le code affiché maintenant sur ton téléphone. Après cinq codes faux avec la bonne clé, la porte se ferme une heure.',
  too_many: "Trop d'essais. Attends un quart d'heure.",
  wrong_code: "Ce n'est pas le bon code. S'il a déjà servi, attends le suivant.",
  registre_down: "Le registre des Sparks ne répond pas. Sur le VPS : sudo systemctl status zogmate-registre",
  registre_old: 'Le registre des Sparks est trop ancien pour le panel. Mets-le à jour avec son script install-registre.sh.',
  registre_key: 'Le registre refuse le panel. Relance install-admin.sh sur le VPS.',
  bad_request: "Le registre n'a pas accepté cette demande. Vérifie ce que tu as saisi.",
  already_owned: 'Cette personne a déjà cet objet.',
  unknown_item: 'Cet objet est introuvable.',
  unknown_feedback: 'Ce feedback est introuvable : son auteur a peut-être effacé son compte.',
  unknown_picture: "Cette capture n'est plus gardée.",
  unknown_code: 'Ce code est introuvable.',
  name_taken: 'Ce nom est déjà pris. O et 0, I, L et 1, U et V comptent comme la même lettre.',
  has_creator_code: 'Cette personne a déjà un code créateur ouvert. Ferme-le avant.',
  not_opened: "Ce compte n'existe pas.",
  unavailable: "Le registre n'a pas pu enregistrer. Le disque du VPS est peut-être plein.",
  too_big: 'Ce texte est trop long.',
  bad_reply: 'Écris une réponse, de 10 000 caractères au plus.',
  mail_refused: "La boîte mail refuse l'adresse ou le mot de passe. S'il a changé, relance install-admin.sh sur le VPS avec --courrier.",
  mail_down: 'La boîte mail ne répond pas. Réessaie dans un instant.',
  mail_missing: "Ce message n'est plus là : il a peut-être été rangé ailleurs.",
  mail_too_big: 'Ce message est trop lourd pour le panel. Ouvre-le sur le site de ta messagerie.',
  mail_nobody: "Ce message n'a pas d'adresse à qui répondre.",
  no_offers: "L'outil qui prête des serveurs n'est pas installé. Relance install-admin.sh sur le VPS.",
  offers_down: "L'outil qui prête des serveurs ne répond pas. Sur le VPS : journalctl -u 'zogmate-offrir@*'",
  unknown_offer: "Cette demande n'attend plus de réponse : elle a été retirée, ou déjà traitée.",
  network: 'Le panel ne répond pas. Vérifie ta connexion.',
};
const TOPICS = { idea: 'Idée', bug: 'Problème', other: 'Autre' };
// L'état d'un feedback : l'onglet, le bouton qui y mène, et ce qui se dit ensuite.
const STATUSES = {
  new: ['À lire'],
  accepted: ['Acceptés', 'Accepter', 'Feedback accepté'],
  done: ['Traités', 'Marquer traité', 'Feedback traité'],
  ignored: ['Ignorés', 'Ignorer', 'Feedback ignoré'],
};
// Même barème que `rules.rs` : ce qu'un feedback arrivé là a rapporté en tout.
const WORTH = { ignored: 0, accepted: 50, done: 150 };
const number = (n) => n.toLocaleString('fr-FR');
const count = (n, one, many) => `${number(n)} ${n > 1 ? many : one}`;
const date = (t) => new Date(t * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'short', year: 'numeric' });
const moment = (t) => new Date(t * 1000).toLocaleString('fr-FR', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
// Les jours du registre sont comptés en temps universel.
// L'heure d'ici à laquelle le jour du registre change.
const midnight = () => new Date(Math.ceil(Date.now() / 1000 / DAY) * DAY * 1000).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' });
const dayName = (d) => new Date(d * DAY * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'short', timeZone: 'UTC' });

class Refusal extends Error {
  constructor(code, detail) { super(detail || ERRORS[code] || `Refusé (${code}).`); this.code = code; }
}
async function post(path, body) {
  let answer, value;
  try {
    answer = await fetch(path, { method: 'POST', body: JSON.stringify(body || {}), headers: { 'Content-Type': 'application/json' } });
    value = await answer.json();
  } catch { throw new Refusal('network'); }
  if (answer.ok) return value;
  if (value.error === 'signed_out') showDoor();
  throw new Refusal(value.error, value.detail);
}
// Une demande qui change quelque chose peut réclamer un nouveau code du téléphone.
async function vouched(path, body) {
  try { return await post(path, body); } catch (e) {
    if (e.code !== 'confirm' || !await confirmPhone()) throw e.code === 'confirm' ? new Refusal('cancelled') : e;
    return post(path, body);
  }
}
// Un ordre au registre.
const ask = (order) => vouched('/api/registre', order);

let quiet;
function say(text) {
  $('annonce').textContent = text;
  $('annonce').hidden = false;
  clearTimeout(quiet);
  quiet = setTimeout(() => { $('annonce').hidden = true; }, 5000);
}

// Ouvre le dialogue et attend sa fermeture. `build` reçoit la fonction qui ferme.
function dialog(build) {
  const box = $('dialogue');
  return new Promise((done) => {
    let result = null;
    box.replaceChildren(build((value) => { result = value; box.close(); }));
    box.onclose = () => { box.replaceChildren(); done(result); };
    box.showModal();
  });
}
function confirmPhone() {
  return dialog((close) => {
    const code = el('input', { className: 'chiffres', inputMode: 'numeric', autocomplete: 'one-time-code', maxLength: 7, required: true });
    const wrong = el('p', { className: 'erreur', role: 'alert' });
    const form = el('form', {}, el('h2', {}, 'Confirme avec ton téléphone'),
      el('p', { className: 'aide' }, 'Un nouveau code est demandé dix minutes après le précédent.'),
      el('label', {}, 'Code du téléphone', code), wrong,
      el('div', { className: 'fin' }, el('button', { type: 'button', className: 'discret', onclick: () => close(false) }, 'Annuler'), el('button', { className: 'principal' }, 'Confirmer')));
    form.onsubmit = async (e) => {
      e.preventDefault();
      try { await post('/api/confirmer', { code: code.value }); close(true); } catch (err) {
        if (err.code === 'signed_out') return close(false);
        wrong.textContent = err.message; code.select();
      }
    };
    return form;
  });
}
const sure = (title, text, verb) => dialog((close) => el('div', { className: 'pile' }, el('h2', {}, title), el('p', {}, text),
  el('div', { className: 'fin' }, el('button', { className: 'discret', onclick: () => close(false) }, 'Garder'), el('button', { className: 'danger', onclick: () => close(true) }, verb))));

// Lance une action depuis un bouton, et montre son refus.
async function run(button, action) {
  button.disabled = true;
  try { return await action(); } catch (e) {
    if (e.code !== 'cancelled' && e.code !== 'signed_out') say(e.message);
    if (!(e instanceof Refusal)) console.error(e);
  } finally { button.disabled = false; }
}
const button = (text, className, action) => {
  const b = el('button', { type: 'button', className }, text);
  b.onclick = () => run(b, action);
  return b;
};
function form(props, action, ...kids) {
  const f = el('form', props, ...kids);
  f.onsubmit = (e) => { e.preventDefault(); run(f.querySelector('button:not([type=button])'), action); };
  return f;
}
const head = (title, text) => el('header', { className: 'entete' }, el('h1', {}, title), el('p', { className: 'discret-texte' }, text));
const card = (title, ...kids) => el('section', { className: 'carte' }, el('h2', {}, title), ...kids);

// --- Vue d'ensemble

function chart(days) {
  const [W, H] = [900, 180];
  const top = Math.max(1, ...days.map(([, t]) => t.earned));
  const step = W / days.length;
  const bubble = el('div', { className: 'bulle', hidden: true });
  const drawing = svg('svg', { viewBox: `0 0 ${W} ${H}`, preserveAspectRatio: 'none', role: 'img', 'aria-label': 'Sparks gagnés par jour, détaillés dans le tableau' });
  days.forEach(([d, t], i) => {
    const h = t.earned ? Math.max(3, t.earned / top * (H - 4)) : 0;
    const show = () => {
      bubble.replaceChildren(el('b', {}, count(t.earned, 'Spark gagné', 'Sparks gagnés')), `${dayName(d)}, ${number(t.spent)} dépensés`);
      bubble.style.left = `${Math.min(88, Math.max(12, (i + 0.5) / days.length * 100))}%`;
      bubble.hidden = false;
    };
    const zone = svg('rect', { class: 'prise', x: i * step, y: 0, width: step, height: H });
    zone.onpointerenter = show;
    zone.onpointerleave = () => { bubble.hidden = true; };
    if (h) drawing.append(svg('path', { class: 'barre', d: `M${i * step + 4} ${H}v${4 - h}q0 -4 4 -4h${step - 16}q4 0 4 4v${h - 4}z` }));
    drawing.append(zone);
  });
  drawing.append(svg('line', { class: 'axe', x1: 0, x2: W, y1: H, y2: H, 'vector-effect': 'non-scaling-stroke' }));
  const table = el('table', {}, el('thead', {}, el('tr', {}, ['Jour', 'Gagnés', 'Dépensés', 'Arrivées'].map((t) => el('th', {}, t)))),
    el('tbody', {}, [...days].reverse().map(([d, t]) => el('tr', {}, [dayName(d), number(t.earned), number(t.spent), number(t.opened)].map((v) => el('td', {}, v))))));
  return [el('div', { className: 'graphe' }, drawing, bubble),
    el('div', { className: 'reperes' }, el('span', {}, dayName(days[0][0])), el('span', {}, `Maximum : ${number(top)}`), el('span', {}, "Aujourd'hui")),
    el('details', {}, el('summary', {}, 'Voir les chiffres'), table)];
}

async function pageOverview() {
  const services = await post('/api/services');
  const state = card('Sur ce VPS', el('ul', { className: 'lignes serre' }, services.map((s) => el('li', {}, el('span', {}, s.name),
    s.up ? el('span', { className: 'etat bon' }, 'En marche') : el('span', { className: 'etat mal' }, `Rien sur le port ${s.port}`)))));
  let parts;
  try {
    const o = await ask('overview');
    const key = (n, label, more) => el('div', { className: 'chiffre' }, el('b', {}, number(n)), el('span', {}, label), more && el('span', { className: 'aide' }, more));
    const arrived = o.days.reduce((n, [, t]) => n + t.opened, 0);
    const any = o.days.some(([, t]) => t.earned);
    parts = [
      el('div', { className: 'chiffres-cles' }, key(o.accounts, 'Comptes Sparks', `${number(arrived)} en 30 jours`), key(o.active, 'Actifs cette semaine', 'Au moins un vocal récompensé'),
        key(o.held, 'Sparks en poche', 'Pas encore dépensés'), key(o.items, 'Objets débloqués', 'Par achat ou par cadeau')),
      o.servers && card('Serveurs allumés', el('div', { className: 'chiffres-cles' }, key(o.servers.pc + o.servers.vps, 'En ce moment', 'Vus depuis moins de 11 minutes'),
        key(o.servers.pc, 'Sur un PC', "Dans l'application, ou sous Windows et macOS"), key(o.servers.vps, 'Sur un VPS', 'Programme serveur sous Linux')),
      el('p', { className: 'aide' }, "Seulement les serveurs à jour dont l'hébergeur n'a pas coupé le compte.")),
      card('Sparks gagnés en 30 jours', any ? chart(o.days) : el('p', { className: 'aide' }, "Personne n'a encore gagné de Sparks sur cette période.")),
      card('Avantages reçus par un code', o.tiers.length ? el('div', { className: 'rang' }, o.tiers.map(([t, n]) => el('span', { className: 'etat' }, `${TIERS[t]} : ${number(n)}`))) : el('p', { className: 'aide' }, "Aucun code n'a encore servi.")),
    ];
  } catch (e) {
    if (e.code === 'signed_out') throw e;
    parts = [el('p', { className: 'carte erreur' }, e.message)];
  }
  return [head("Vue d'ensemble", 'Les comptes sont ceux des personnes qui ont activé les Sparks. Zogmate ne compte pas les autres.'), ...parts, state];
}

// --- Codes cadeaux

function codeState(c) {
  if (c.revoked) return ['Annulé', 'mal'];
  if (c.until && c.until <= Date.now() / 1000) return ['Expiré', ''];
  if (c.used >= c.uses) return ['Épuisé', ''];
  return ['Valable', 'bon'];
}
function showCode(code, made) {
  return dialog((close) => el('div', { className: 'pile' }, el('h2', {}, `${capital(codeOf(made))} créé`), el('p', { className: 'code' }, code),
    el('p', {}, "Copie-le maintenant : il ne sera plus jamais affiché. La personne l'entre dans Réglages, Sparks, Code cadeau."),
    el('div', { className: 'fin' }, el('button', { className: 'discret', onclick: () => close() }, 'Fermer'),
      button('Copier le code', 'principal', async () => { await navigator.clipboard.writeText(code); say('Code copié.'); }))));
}
async function showRedeemers(c) {
  const who = await ask({ redeemers: c.id });
  const go = await dialog((close) => el('div', { className: 'pile' }, el('h2', {}, `${capital(codeOf(c))}${c.note ? `, ${c.note}` : ''}`),
    who.length ? el('ul', { className: 'lignes serre' }, who.map((w) => el('li', {}, el('span', {}, el('strong', {}, `#${w.tag}`), ' ', el('time', {}, moment(w.at))),
      el('button', { className: 'petit', onclick: () => close(w.id) }, 'Voir le compte')))) : el('p', {}, "Personne ne s'en est encore servi."),
    el('div', { className: 'fin' }, el('button', { className: 'discret', onclick: () => close() }, 'Fermer'))));
  if (go) { wanted = go; location.hash = 'comptes'; }
}
async function pageCodes() {
  const codes = await ask('list');
  const tier = el('select', {}, Object.entries(TIERS).map(([k, name]) => el('option', { value: k }, `${name} : ${GIFTS[k]}`)), el('option', { value: 'custom' }, 'Personnalisé'));
  const amount = el('input', { type: 'number', min: 1, max: 100000, placeholder: '750' });
  const amountField = el('label', { hidden: true }, 'Sparks par personne', amount);
  const uses = el('input', { type: 'number', min: 1, max: 10000, value: 1, required: true });
  const days = el('input', { type: 'number', min: 1, max: 3650, placeholder: 'Sans limite' });
  const note = el('input', { maxLength: 120, placeholder: 'Pour qui, pour quoi' });
  tier.onchange = () => { const one = tier.value === 'admin'; uses.disabled = one; if (one) uses.value = 1; const custom = tier.value === 'custom'; amountField.hidden = !custom; amount.required = custom; if (custom) amount.focus(); };
  const make = form({ className: 'carte' }, async () => {
    const until = days.value ? Math.floor(Date.now() / 1000) + days.value * DAY : null;
    const rest = { uses: Number(uses.value), until, note: note.value.trim() };
    const gift = tier.value === 'custom' ? { amount: Number(amount.value) } : { tier: tier.value };
    const made = await ask(gift.tier ? { make: { ...gift, ...rest } } : { make_gift: { ...gift, ...rest } });
    await showCode(made.code, gift);
    await open();
  }, el('h2', {}, 'Créer un code'),
  el('div', { className: 'grille' }, el('label', {}, 'Avantage', tier), amountField, el('label', {}, 'Personnes', uses), el('label', {}, 'Jours de validité', days), el('label', {}, 'Note', note)),
  el('p', { className: 'aide' }, "Un code Admin débloque tout et sert à une seule personne. Un code personnalisé s'ajoute aux autres avantages, une fois par personne. Aucun code ne donne de droits sur un serveur."),
  el('div', {}, el('button', { className: 'principal' }, 'Créer le code')));

  // Les valables d'abord.
  codes.sort((a, b) => (codeState(b)[0] === 'Valable') - (codeState(a)[0] === 'Valable') || a.note.localeCompare(b.note));
  const rows = codes.map((c) => {
    const [state, look] = codeState(c);
    const revoke = async () => {
      if (!await sure(`Annuler le ${codeOf(c)} ?`, "Plus personne ne pourra s'en servir. Ce qui a déjà été reçu reste.", 'Annuler le code')) return;
      await ask({ revoke: c.id });
      say('Code annulé.');
      await open();
    };
    return el('li', {}, el('div', {}, el('strong', {}, prize(c)), c.note && `, ${c.note}`, el('div', { className: 'aide' }, `Servi ${number(c.used)} fois sur ${number(c.uses)}`, c.until && `, jusqu'au ${date(c.until)}`, `, n° ${c.id}`)),
      el('span', { className: `etat ${look}` }, state),
      c.used > 0 && button('Qui ?', 'petit', () => showRedeemers(c)),
      state === 'Valable' && button('Annuler', 'petit', revoke));
  });
  return [head('Codes cadeaux', 'Le registre ne garde que leur empreinte : un code perdu se remplace, il ne se retrouve pas.'), make,
    card('Codes créés', rows.length ? el('ul', { className: 'lignes' }, rows) : el('p', { className: 'aide' }, 'Aucun code pour le moment.'))];
}

// --- Codes créateur

// Même barème que `rules.rs`.
const CREATOR = 150;
const DOORS = { open: ['Ouvert', 'bon'], closed: ['Fermé', ''], stopped: ['Arrêté', 'mal'] };
const percent = (part, all) => (all ? `${number(Math.round(part / all * 1000) / 10)} %` : '–');
const linkOf = (c) => `https://zogmate.com/?code=${c.name}`;
const other = (m) => m.joined - m.store - m.direct;
// Les colonnes du suivi : leur nom, et le chiffre d'un mois.
const TRACKED = [
  ['Visites', (r) => r.clicks.visit], ['Clics Store', (r) => r.clicks.store], ['Clics installeur', (r) => r.clicks.direct], ['Clics navigateur', (r) => r.clicks.browser],
  ['Inscrits', (r) => r.all.joined], ['par le Store', (r) => r.all.store], ["par l'installeur", (r) => r.all.direct], ['autrement', (r) => other(r.all)],
  ['Restés 3 jours', (r) => r.all.stayed], ['Sparks au créateur', (r) => r.all.creator], ['Sparks aux nouveaux', (r) => r.all.welcome],
];
const totalOf = (c, of) => c.months.reduce((sum, r) => sum + of(r), 0);
const monthName = (r) => new Date(Date.UTC(r.year, r.month - 1, 1)).toLocaleDateString('fr-FR', { month: 'short', year: 'numeric', timeZone: 'UTC' });

// Un fichier que les tableurs français ouvrent tel quel.
function exportCreators(all) {
  const rows = [['Code', 'Tag', 'Mois', ...TRACKED.map(([name]) => name)], ...all.flatMap((c) => c.months.map((r) => [c.name, c.tag && `#${c.tag}`, `${r.year}-${String(r.month).padStart(2, '0')}`, ...TRACKED.map(([, of]) => of(r))]))];
  const url = URL.createObjectURL(new Blob([`\ufeff${rows.map((r) => r.join(';')).join('\r\n')}\r\n`], { type: 'text/csv' }));
  el('a', { href: url, download: 'codes-createurs.csv' }).click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
function creatorCard(c, item) {
  const [visits, joined, stayed] = [0, 4, 8].map((i) => totalOf(c, TRACKED[i][1]));
  const clicks = [1, 2, 3].reduce((sum, i) => sum + totalOf(c, TRACKED[i][1]), 0);
  const set = async (door, monthly, done) => { await ask({ set_creator: { name: c.name, door, monthly } }); say(done); await open(); };
  const most = el('input', { type: 'number', min: 0, max: 10000, required: true, value: c.monthly });
  const step = (name, n, before) => el('div', {}, el('b', {}, number(n)), el('span', {}, name), before && el('small', {}, before));
  const stop = async () => { if (await sure(`Arrêter les versements de ${c.name} ?`, "Ni le créateur, ni les nouveaux ne touchent plus rien. Si tu rouvres le code, les gains en attente seront versés au prochain vocal de chacun.", 'Arrêter')) await set('stopped', c.monthly, 'Versements arrêtés.'); };
  return el('article', { className: 'carte' },
    el('div', { className: 'rang entre' }, el('h2', {}, c.name), el('span', { className: `etat ${DOORS[c.door][1]}` }, DOORS[c.door][0])),
    el('p', { className: 'aide' }, c.tag ? `#${c.tag}` : 'Compte effacé', `, créé le ${date(c.made)}, offre « ${item} »`),
    el('div', { className: 'etapes' }, step('visites du lien', visits), step('clics pour installer ou essayer', clicks, `${percent(clicks, visits)} des visites`),
      step('inscrits avec le code', joined, `${percent(joined, visits)} des visites`), step('restés 3 jours', stayed, `${percent(stayed, joined)} des inscrits`), step('actifs cette semaine', c.active)),
    c.months.length > 0 && el('div', { className: 'tableau', tabIndex: 0, role: 'region', 'aria-label': `Suivi de ${c.name} par mois` }, el('table', {},
      el('thead', {}, el('tr', {}, el('th', { scope: 'col' }, 'Mois'), TRACKED.map(([name]) => el('th', { scope: 'col' }, name)))),
      el('tbody', {}, [...c.months].reverse().map((r) => el('tr', {}, el('th', { scope: 'row' }, monthName(r)), TRACKED.map(([, of]) => el('td', {}, number(of(r))))))),
      el('tfoot', {}, el('tr', {}, el('th', { scope: 'row' }, 'Total'), TRACKED.map(([, of]) => el('td', {}, number(totalOf(c, of)))))))),
    form({ className: 'rang bas' }, () => set(c.door, Number(most.value), 'Maximum changé.'), el('label', {}, 'Nouveaux récompensés par mois', most), el('button', {}, 'Changer')),
    el('div', { className: 'rang' }, c.door === 'open' && button('Copier le lien', 'petit principal', async () => { await navigator.clipboard.writeText(linkOf(c)); say('Lien copié.'); }),
      c.tag && button('Voir le compte', 'petit', () => { wanted = c.id; location.hash = 'comptes'; }),
      c.door !== 'open' && c.tag && button('Rouvrir', 'petit', () => set('open', c.monthly, 'Code rouvert.')),
      c.door === 'open' && button('Fermer aux nouveaux', 'petit', () => set('closed', c.monthly, 'Code fermé aux nouveaux.')),
      c.door !== 'stopped' && button('Arrêter les versements', 'petit', stop)));
}
async function pageCreators() {
  const all = await ask('creators');
  const { name, family, prices } = await loadShop();
  // Seuls les objets Peu commun : ce sont les moins chers.
  const cheap = Math.min(...prices.map(([, price]) => price).filter(Boolean));
  const gifts = prices.filter(([i, price]) => price === cheap && !name(i).startsWith('Objet inconnu'));
  const families = [...new Set(gifts.map(([i]) => family(i)))];
  const item = el('select', { required: true }, families.map((f) => el('optgroup', { label: f }, gifts.filter(([i]) => family(i) === f).map(([i]) => el('option', { value: JSON.stringify(i) }, name(i))))));
  const code = el('input', { required: true, minLength: 3, maxLength: 16, pattern: '[A-Za-z0-9]+', autocomplete: 'off', placeholder: 'TOMAZKI', title: 'De 3 à 16 lettres sans accent ou chiffres' });
  const who = el('input', { required: true, maxLength: 64, autocomplete: 'off', placeholder: '#8ZAWF' });
  const most = el('input', { type: 'number', min: 0, max: 10000, required: true, value: 100 });
  const make = form({ className: 'carte' }, async () => {
    const found = await ask({ find: who.value });
    if (!found.length) throw new Refusal('not_opened');
    if (found.length > 1) return say('Plusieurs comptes ont ce tag : utilise le code de parrainage de cette personne.');
    await ask({ make_creator: { name: code.value, id: found[0].id, item: JSON.parse(item.value), monthly: Number(most.value) } });
    say(`Code ${code.value.toUpperCase()} créé.`);
    await open();
  }, el('h2', {}, 'Créer un code créateur'),
  el('div', { className: 'grille' }, el('label', {}, 'Nom du code', code), el('label', {}, 'Tag ou code de parrainage du créateur', who), el('label', {}, 'Objet offert aux nouveaux', item), el('label', {}, 'Nouveaux récompensés par mois', most)),
  el('p', { className: 'aide' }, `Un nouveau reçoit l'objet tout de suite, puis ${CREATOR} Sparks après 3 jours de vocal. Le créateur gagne alors ${CREATOR} Sparks, jusqu'au maximum du mois.`),
  el('div', {}, el('button', { className: 'principal' }, 'Créer le code')));
  all.sort((a, b) => (b.door === 'open') - (a.door === 'open') || b.made - a.made);
  return [head('Codes créateur', 'Des chiffres seulement : personne ne voit qui s’est inscrit.'), make,
    ...(all.length ? all.map((c) => creatorCard(c, name(c.item))) : [el('p', { className: 'carte aide' }, 'Aucun code créateur pour le moment.')]),
    all.length > 0 && card('Lire ces chiffres', el('p', { className: 'aide' }, "Une même personne compte une fois par jour. Un inscrit est quelqu'un qui a tapé le code dans l'application : qui installe Zogmate sans le taper, ou reste dans le navigateur, n'y figure pas. Les installations du Store venues de chaque lien sont dans le Partner Center, rapport Acquisitions, par identifiant de campagne."),
      el('div', {}, button('Exporter en CSV', '', async () => exportCreators(all))))].filter(Boolean);
}

// --- Comptes

let wanted = '';
// Relu à chaque recherche : un panel resté ouvert voit les objets d'une nouvelle version.
async function loadShop() {
  // Les noms sont ceux de l'application : le panel les sert, le registre dit les prix.
  const [{ items, packs }, prices] = await Promise.all([fetch('/objets.json').then((r) => r.json()), ask('prices')]);
  const known = new Map(items.map(([item, ...names]) => [item.join(), names]));
  const name = (item) => (known.get(item.join()) || [`Objet inconnu ${item.join('-')}`])[0];
  const family = (item) => (known.get(item.join()) || [])[1] || 'Autres objets';
  return { name, family, prices, packs };
}
// Un texte tel qu'on le cherche : sans accents, ni majuscules, ni ponctuation.
const plain = (text) => text.toLowerCase().replace(/œ/g, 'oe').normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^a-z0-9]+/g, ' ').trim();
// Les objets du compte et ceux qu'on peut lui offrir, avec une recherche pour les deux.
function itemsCard(s, { name, family, prices, packs }, change) {
  const owned = new Set(s.items.map(String));
  // Chaque objet trouvable : ses mots, et la ligne à montrer ou à cacher.
  const findable = [];
  const seen = (words, node) => { findable.push([plain(words), node]); return node; };
  const words = (item) => `${name(item)} ${family(item)}`;
  const mine = s.items.map((i) => seen(words(i), el('li', {}, el('span', {}, name(i), el('small', {}, family(i))), button('Reprendre', '', async () => {
    if (await sure(`Reprendre « ${name(i)} » à #${s.tag} ?`, "Son prix n'est pas remboursé. L'objet disparaît quand son application contacte de nouveau le registre. Une application modifiée pourrait continuer à le montrer.", "Reprendre l'objet")) await change({ take: { id: s.id, item: i } }, 'Objet repris.');
  }))));
  const left = prices.filter(([i, price]) => price > 0 && !owned.has(String(i)));
  let chosen = null;
  const give = el('button', { className: 'principal', disabled: true }, "Offrir l'objet");
  // Ce qui s'offre : l'ordre au registre, et le nom à dire.
  const choose = (gift) => { chosen = gift; give.disabled = !gift; give.textContent = gift ? `Offrir ${gift.name}` : "Offrir l'objet"; };
  const choice = (gift, found, title, side) => {
    const radio = el('input', { type: 'radio', name: `offrir-${s.id}` });
    radio.onchange = () => choose(gift);
    return seen(found, el('label', {}, radio, el('span', {}, title), el('small', {}, side)));
  };
  // Un pack n'apporte que ce qui manque ; sans rien à apporter, il ne s'offre pas.
  const offered = new Set(left.map(([i]) => String(i)));
  const whole = packs.flatMap(([title, items], at) => {
    const missing = items.filter((i) => offered.has(String(i)));
    const inside = el('small', { className: 'contenu' }, missing.map(name).join(', '));
    return missing.length ? [choice({ order: { give_pack: { id: s.id, pack: at + 1 } }, name: `le pack « ${title} »` }, `${title} packs`, [title, inside], count(missing.length, 'objet', 'objets'))] : [];
  });
  const group = (title, rows) => el('div', { className: 'famille' }, el('h3', {}, title), rows);
  const groups = [...new Set(left.map(([i]) => family(i)))].map((f) => group(f, left.filter(([i]) => family(i) === f).map(([i, price]) =>
    choice({ order: { give: { id: s.id, item: i } }, name: `« ${name(i)} »` }, words(i), name(i), count(price, 'Spark', 'Sparks')))));
  if (whole.length) groups.unshift(group('Packs', whole));
  const owns = el('ul', { className: 'objets', hidden: !mine.length }, mine);
  const nothing = el('p', { className: 'aide', role: 'status' });
  const field = el('input', { type: 'search', maxLength: 64, autocomplete: 'off', placeholder: 'Manga, couronne, ailes de feu…' });
  field.oninput = () => {
    const asked = plain(field.value).split(' ');
    let found = 0;
    for (const [text, node] of findable) { node.hidden = !asked.every((w) => text.includes(w)); if (!node.hidden) found += 1; }
    for (const g of groups) {
      g.hidden = !g.querySelector('label:not([hidden])');
      // Un objet qu'on ne voit plus ne s'offre pas.
      const hidden = g.querySelector('label[hidden] input:checked');
      if (hidden) { hidden.checked = false; choose(null); }
    }
    owns.hidden = !owns.querySelector('li:not([hidden])');
    nothing.textContent = found ? '' : "Rien à ce nom. Les objets gratuits et les packs déjà complets ne sont pas dans la liste.";
  };
  field.onkeydown = (e) => { if (e.key === 'Enter') e.preventDefault(); };
  return card(`Objets débloqués : ${number(s.items.length)}`, s.tier === 'admin' && el('p', { className: 'aide' }, 'Avec Admin, tous les objets sont débloqués. Voici ceux qui resteraient sans cet avantage.'),
    findable.length > 0 && el('label', {}, 'Chercher un objet ou un pack par son nom', field), nothing,
    owns,
    left.length > 0 && form({ className: 'offrir' }, () => change(chosen.order, `${capital(chosen.name)} offert.`), el('div', { className: 'choix', role: 'radiogroup', 'aria-label': 'Objet ou pack à offrir' }, groups), give));
}
// L'envoi d'un seul compte : ce que la personne a choisi, et le plafond fixé ici.
function limitCard(s, change) {
  const own = s.send_limit !== null;
  const state = own ? 'Plafond fixé ici' : s.chosen !== null ? 'Choisie par cette personne' : 'Limite de départ';
  const today = Math.floor(Date.now() / 1000 / DAY);
  const sent = s.sent[0] === today ? s.sent[1] : 0;
  const field = el('input', { type: 'number', min: 0, max: 100000, required: true, value: own ? s.send_limit : s.limit });
  return form({ className: 'carte' }, () => change({ set_send_limit: { id: s.id, limit: Number(field.value) } }, 'Plafond fixé pour ce compte.'),
    el('div', { className: 'rang entre' }, el('h2', {}, "Limite d'envoi"), el('span', { className: 'etat' }, state)),
    el('p', {}, `${count(sent, 'Spark envoyé', 'Sparks envoyés')} aujourd'hui sur ${number(s.limit)}.`),
    el('div', { className: 'rang bas' }, el('label', {}, 'Plafond par jour', field), el('button', {}, 'Fixer ce plafond'),
      own && button('Retirer le plafond', 'discret', () => change({ set_send_limit: { id: s.id, limit: null } }, 'Cette personne choisit de nouveau sa limite.'))),
    el('p', { className: 'aide' }, "Chacun choisit sa limite dans Zogmate. Avec un plafond, cette personne ne peut pas choisir plus. Avec 0, elle ne peut plus rien envoyer."));
}
// Les limites de tout le monde.
function limitsCard(limits, changed) {
  const field = (value) => el('input', { type: 'number', min: 0, max: 100000, required: true, value });
  const [send, receive] = [field(limits.send), field(limits.receive)];
  return form({ className: 'carte' }, async () => {
    changed(await ask({ set_limits: { send: Number(send.value), receive: Number(receive.value) } }));
    say('Limites changées pour tout le monde.');
  }, el('h2', {}, 'Limites de dons pour tout le monde'),
  el('div', { className: 'grille' }, el('label', {}, 'Envoyés par jour, au départ', send), el('label', {}, 'Reçus par jour, au plus', receive), el('button', {}, 'Changer pour tous')),
  el('p', { className: 'aide' }, `Les compteurs repartent de zéro à ${midnight()}. Chacun change sa limite d'envoi dans Zogmate, la première case ne vaut que pour qui n'a rien choisi. La seconde s'impose à tous : baisse-la si quelqu'un ouvre plusieurs comptes pour réunir leurs Sparks sur un seul.`));
}
function sheet(s, goods, limits, replace) {
  const change = async (order, done) => { replace(await ask(order)); say(done); };
  const amount = el('input', { type: 'number', min: 1, max: 100000, required: true });
  const sign = el('select', {}, el('option', { value: 1 }, 'Ajouter'), el('option', { value: -1 }, 'Enlever'));
  const note = el('input', { maxLength: 120, placeholder: 'Pour t’en souvenir' });
  const facts = [`Sparks activés le ${date(s.opened)}`, `code de parrainage ${s.sponsor_code}`, s.sponsored && "a un parrain", count(s.sponsorships, 'parrainage récompensé', 'parrainages récompensés')];
  return [
    el('section', { className: 'carte' }, el('div', { className: 'rang entre' }, el('h2', {}, `#${s.tag}`), s.tier && el('span', { className: 'etat' }, TIERS[s.tier])),
      el('div', { className: 'solde' }, el('img', { src: '/spark.png', alt: '' }), el('div', {}, el('b', {}, count(s.balance, 'Spark', 'Sparks')), el('span', { className: 'aide' }, facts.filter(Boolean).join(', ')))),
      s.tier && el('div', {}, button(`Retirer ${TIERS[s.tier]}`, 'petit', async () => {
        if (await sure(`Retirer ${TIERS[s.tier]} à #${s.tag} ?`, 'Les Sparks déjà reçus restent : corrige le solde si tu veux les reprendre. Si le code est encore valable, annule-le aussi, sinon il pourra resservir.', `Retirer ${TIERS[s.tier]}`)) await change({ clear_tier: s.id }, 'Avantage retiré.');
      }))),
    form({ className: 'carte' }, () => change({ adjust: { id: s.id, change: sign.value * amount.value, note: note.value.trim() } }, 'Solde corrigé.'),
      el('h2', {}, 'Corriger le solde'), el('div', { className: 'grille' }, el('label', {}, 'Action', sign), el('label', {}, 'Sparks', amount), el('label', {}, 'Raison', note), el('button', {}, 'Corriger le solde')),
      s.corrections.length > 0 && el('ul', { className: 'lignes serre' }, [...s.corrections].reverse().map((c) => el('li', {}, el('span', {}, el('strong', {}, `${c.change > 0 ? '+' : '−'}${number(Math.abs(c.change))}`), c.note && ` ${c.note}`), el('time', {}, moment(c.at)))))),
    limits && limitCard(s, change),
    itemsCard(s, goods, change),
  ].filter(Boolean);
}
async function pageAccounts() {
  // Demandé d'abord : sans session, on revient à la porte.
  let goods = await loadShop();
  // Un registre d'avant ces limites laisse le reste de la page marcher.
  let limits = null;
  try { limits = await ask('limits'); } catch (e) { if (e.code !== 'registre_old') throw e; }
  const field = el('input', { type: 'search', maxLength: 64, required: true, autocomplete: 'off', placeholder: '#8ZAWF', value: '' });
  const results = el('div', {});
  // Les comptes affichés, à redessiner quand la limite de tous change.
  let shown = [];
  const search = async (asked) => {
    const [found, fresh] = await Promise.all([ask({ find: asked }), loadShop()]);
    goods = fresh;
    shown = [];
    results.replaceChildren(...(found.length ? found.map((s) => {
      const box = el('div', {});
      let last = s;
      const show = (fresh) => { last = fresh; box.replaceChildren(...sheet(fresh, goods, limits, show)); };
      show(s);
      shown.push(() => show(last));
      return box;
    }) : [el('p', { className: 'carte' }, "Aucun compte. Vérifie le tag, ou demande à la personne si elle a activé les Sparks : sans ça, le registre ne la connaît pas.")]));
  };
  if (wanted) { const id = wanted; wanted = ''; await search(id); }
  return [head('Comptes', 'Le registre ne connaît ni les pseudos, ni les messages, ni les serveurs.'),
    form({ className: 'carte' }, () => search(field.value), el('div', { className: 'rang bas' }, el('label', {}, 'Tag ou code de parrainage', field), el('button', { className: 'principal' }, 'Chercher')),
      el('p', { className: 'aide' }, 'Le tag est derrière le pseudo dans Zogmate. Le code de parrainage est dans Réglages, Sparks.')), results,
    limits && limitsCard(limits, (now) => { limits = now; shown.forEach((redraw) => redraw()); })].filter(Boolean);
}

// --- Feedback

let shelf = 'new';
// La capture n'arrive que sur demande, puis s'ouvre en grand d'un clic.
function feedbackPicture(f) {
  const show = button('Voir la capture', 'petit', async () => {
    const { jpeg } = await ask({ picture: f.n });
    const image = () => el('img', { src: `data:image/jpeg;base64,${jpeg}`, alt: `Capture jointe au feedback n° ${f.n}` });
    const large = button('', 'capture', () => dialog((close) => {
      $('dialogue').className = 'large';
      return el('div', { className: 'pile' }, image(), el('div', { className: 'fin' }, button('Fermer', 'discret', () => close())));
    }).finally(() => { $('dialogue').className = ''; }));
    large.setAttribute('aria-label', 'Agrandir la capture');
    large.append(image());
    show.replaceWith(large);
    large.focus();
  });
  return show;
}
function feedbackCard(f) {
  const move = (status) => {
    const gain = Math.max(0, WORTH[status] - f.paid);
    const [, verb, done] = STATUSES[status];
    const main = status === (f.status === 'accepted' ? 'done' : 'accepted');
    return button(gain ? `${verb} (+${gain})` : verb, main ? 'petit principal' : 'petit', async () => {
      const now = await ask({ judge: { n: f.n, status } });
      say(now.paid > f.paid ? `${done} : ${count(now.paid - f.paid, 'Spark versé', 'Sparks versés')} à ${author(f)}.` : `${done}.`);
      await open();
    });
  };
  // Un feedback traité est clos : il n'y a plus rien à décider.
  const next = f.status === 'done' ? [] : ['accepted', 'done', 'ignored'].filter((s) => s !== f.status);
  return el('article', { className: 'carte' },
    el('div', { className: 'rang' }, el('span', { className: 'etat' }, TOPICS[f.topic]), el('strong', {}, author(f)),
      el('span', { className: 'aide' }, `${moment(f.at)}, version ${f.version || 'inconnue'}, n° ${f.n}`),
      f.paid > 0 && el('span', { className: 'etat bon' }, `+${number(f.paid)} Sparks`)),
    el('p', { className: 'propos' }, f.text),
    f.picture && el('div', {}, feedbackPicture(f)),
    el('div', { className: 'rang' }, next.map(move),
      button('Voir le compte', 'petit discret', () => { wanted = f.id; location.hash = 'comptes'; })));
}
// Les feedbacks d'avant la 0.42 n'ont pas de pseudo.
const author = (f) => `${f.name || ''}#${f.tag}`;
// Les personnes qui aident le plus. Un registre d'avant ce classement ne l'envoie pas.
function topCard(top) {
  const columns = [['Envoyés', (p) => p.sent], ['Retenus', (p) => p.kept], ['Traités', (p) => p.done], ['Sparks versés', (p) => p.paid]];
  return card('Top utilisateurs feedback',
    el('p', { className: 'aide' }, 'Classés par feedbacks retenus (acceptés ou traités), puis traités, puis envoyés.'),
    el('div', { className: 'tableau', tabIndex: 0, role: 'region', 'aria-label': 'Top utilisateurs feedback' }, el('table', {},
      el('thead', {}, el('tr', {}, ['Compte', ...columns.map(([name]) => name)].map((name) => el('th', { scope: 'col' }, name)))),
      el('tbody', {}, top.map((p, i) => el('tr', {},
        el('th', { scope: 'row' }, `${i + 1}. `, button(author(p), 'petit discret', () => { wanted = p.id; location.hash = 'comptes'; })),
        columns.map(([, of]) => el('td', {}, number(of(p))))))))));
}
async function pageFeedback() {
  const { counts, list, top = [] } = await ask({ feedbacks: shelf === 'top' ? 'new' : shelf });
  const names = Object.entries(STATUSES).map(([key, [name]]) => [key, `${name} : ${number(counts[key] || 0)}`]);
  if (top.length) names.push(['top', 'Top utilisateurs']);
  else if (shelf === 'top') shelf = 'new';
  const tabs = names.map(([key, name]) => {
    const tab = button(name, 'petit', async () => { shelf = key; await open(); });
    tab.setAttribute('aria-pressed', key === shelf);
    return tab;
  });
  const hidden = (counts[shelf] || 0) - list.length;
  return [head('Feedback', `Accepter verse ${WORTH.accepted} Sparks, marquer traité en verse ${WORTH.done - WORTH.accepted} de plus. Ignorer ne verse rien. Chaque gain n'est versé qu'une fois, et changer d'avis ne reprend rien.`),
    el('div', { className: 'rang onglets', role: 'group', 'aria-label': 'État des feedbacks' }, tabs),
    ...(shelf === 'top' ? [topCard(top)] : list.length ? list.map(feedbackCard) : [el('p', { className: 'carte aide' }, shelf === 'new' ? 'Rien de nouveau à lire.' : 'Aucun feedback ici.')]),
    shelf !== 'top' && hidden > 0 && el('p', { className: 'aide' }, `Les ${number(list.length)} plus récents sont affichés, ${number(hidden)} de plus sont gardés.`)].filter(Boolean);
}

// --- Emails

const FOLDERS = { inbox: 'Reçus', feedback: 'Copies de feedbacks', sent: 'Envoyés', archive: 'Archives', junk: 'Indésirables', trash: 'Corbeille' };
let folder = 'inbox';
const size = (n) => (n < 1e6 ? `${number(Math.max(1, Math.round(n / 1e3)))} Ko` : `${number(Math.round(n / 1e5) / 10)} Mo`);
// Les adresses web d'un message, cliquables et montrées en entier : on voit où elles mènent.
function linked(text) {
  return text.split(/(https?:\/\/[^\s<>"]+)/).map((part, i) => {
    if (i % 2 === 0) return part;
    const [, url, rest] = part.match(/^(.*?)([.,;:!?)\]]*)$/s);
    return [el('a', { href: url, target: '_blank', rel: 'noopener noreferrer' }, url), rest];
  }).flat();
}
// Range un message, dit où il est passé, et propose de revenir en arrière.
function sorter(m, uid, back) {
  const go = (text, to, done) => button(text, 'petit', async () => {
    await post('/api/courrier/ranger', { folder, uid, to });
    say(done);
    await back();
  });
  return [
    folder !== 'inbox' && folder !== 'sent' && folder !== 'feedback' && go('Remettre dans Reçus', 'inbox', 'Message remis dans Reçus.'),
    folder !== 'archive' && go('Archiver', 'archive', 'Message archivé.'),
    folder !== 'sent' && go('Marquer non lu', 'unread', 'Message marqué non lu.'),
    folder !== 'trash' && go('Mettre à la corbeille', 'trash', 'Message mis à la corbeille.'),
  ];
}
function fileButton(f, uid, n) {
  const name = f.name || `piece-${n + 1}`;
  return button(`${name} (${size(f.size)})`, 'petit', async () => {
    const { data } = await post('/api/courrier/piece', { folder, uid, n });
    const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
    // Sans type : le navigateur l'enregistre, il ne l'ouvre pas ici.
    const url = URL.createObjectURL(new Blob([bytes], { type: 'application/octet-stream' }));
    el('a', { href: url, download: name }).click();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  });
}
async function openLetter(uid) {
  const mine = turn;
  const m = await post('/api/courrier/lire', { folder, uid });
  // Une autre page s'est ouverte entre-temps.
  if (mine !== turn) return;
  const back = async () => { await open(); $('page').focus(); };
  const text = el('textarea', { rows: 8, maxLength: 10000, required: true });
  const answer = m.reply_to && form({ className: 'carte' }, async () => {
    const { to } = await vouched('/api/courrier/repondre', { folder, uid, text: text.value });
    say(`Réponse envoyée à ${to}.`);
    await back();
  }, el('h2', {}, 'Répondre'), el('label', {}, `À ${m.reply_to}`, text),
  m.reply_to.toLowerCase() !== m.address.toLowerCase() && el('p', { className: 'aide' }, `Attention, ce message demande une réponse à une autre adresse que la sienne (${m.address}).`),
  el('div', {}, el('button', { className: 'principal' }, 'Envoyer la réponse')));
  $('page').replaceChildren(...[
    el('div', { className: 'onglets' }, button('Retour à la liste', 'petit', back)),
    el('article', { className: 'carte' }, el('h1', { className: 'objet' }, m.subject || 'Sans objet'),
      el('div', {}, el('strong', {}, m.name || m.address), m.name && ` ${m.address}`,
        el('p', { className: 'aide' }, [m.at && moment(m.at), m.to.length && `à ${m.to.join(', ')}`, m.cc.length && `copie à ${m.cc.join(', ')}`].filter(Boolean).join(', '))),
      el('p', { className: 'propos' }, m.text ? linked(m.text) : 'Ce message ne contient pas de texte.'),
      m.cut && el('p', { className: 'aide' }, 'La suite de ce message est trop longue pour être affichée ici.'),
      m.files.length > 0 && el('div', { className: 'rang' }, m.files.map((f, n) => fileButton(f, uid, n))),
      el('div', { className: 'rang' }, folder === 'feedback' && el('a', { className: 'bouton', href: '#feedback' }, 'Traiter dans Feedback'), sorter(m, uid, back))),
    answer].filter(Boolean));
  scrollTo(0, 0);
  $('page').focus();
}
function letterRow(m) {
  const who = m.name || m.address || 'Inconnu';
  const row = button('', `message${m.seen || folder === 'sent' ? '' : ' nouveau'}`, () => openLetter(m.uid));
  row.append(...[el('span', { className: 'qui' }, folder === 'sent' ? `À ${who}` : who), el('span', { className: 'sujet' }, m.subject || 'Sans objet'),
    m.answered && el('span', { className: 'etat bon' }, 'Répondu'), !m.seen && folder !== 'sent' && el('span', { className: 'etat' }, 'Non lu'), m.at && el('time', {}, moment(m.at))].filter(Boolean));
  return el('li', {}, row);
}
async function pageMail() {
  const title = (text) => head('Emails', text);
  let first;
  try { first = await post('/api/courrier', { folder }); } catch (e) {
    if (e.code === 'signed_out') throw e;
    if (e.code !== 'no_mail') return [title('La boîte mail de Zogmate.'), folderTabs(), el('p', { className: 'carte erreur' }, e.message)];
    return [title('Lis les emails reçus et réponds-y depuis le panel.'), card("La boîte mail n'est pas encore reliée",
      el('p', {}, "Sur le VPS, dans le dossier du panel, relance l'installation avec --courrier. Elle demande le mot de passe de la boîte, vérifie qu'il marche, puis le garde sur le VPS."),
      el('p', { className: 'code petit' }, `sudo sh ./install-admin.sh ${location.host} --courrier`))];
  }
  const list = el('ul', { className: 'messages' }, first.list.map(letterRow));
  const more = button('Voir plus', '', async () => {
    const next = await post('/api/courrier', { folder, skip: list.children.length });
    list.append(...next.list.map(letterRow));
    more.hidden = !next.list.length || list.children.length >= next.total;
  });
  more.hidden = first.list.length >= first.total;
  const unread = folder !== 'sent' && first.unread ? `, ${count(first.unread, 'non lu', 'non lus')}` : '';
  return [title(`${first.address} : ${count(first.total, 'message', 'messages')}${unread} dans ce dossier.`), folderTabs(),
    first.list.length ? list : el('p', { className: 'carte aide' }, 'Aucun message ici.'), more];
}
function folderTabs() {
  return el('div', { className: 'rang onglets', role: 'group', 'aria-label': 'Dossier' }, Object.entries(FOLDERS).map(([key, name]) => {
    const tab = button(name, 'petit', async () => { folder = key; await open(); });
    tab.setAttribute('aria-pressed', key === folder);
    return tab;
  }));
}

// --- Serveurs offerts

const RUNNING = { active: ['En marche', 'bon'], inactive: ['Coupé', ''], activating: ['Redémarre', 'mal'], failed: ['En panne', 'mal'] };
// Le panel est sur admin.zogmate.com : ses serveurs offerts sont sous zogmate.com.
const DOMAIN = location.hostname.split('.').slice(1).join('.') || 'zogmate.com';
const copier = (text) => button('Copier', 'petit', async () => { await navigator.clipboard.writeText(text); say('Copié.'); });
// La ligne DNS qui mène à un serveur, avec des noms complets : elle se colle telle
// quelle. Le formulaire SRV d'Infomaniak ne sait pas viser un sous-domaine.
function showDns(o) {
  const line = `_zogmate._udp.${o.id}.${DOMAIN}. 3600 IN SRV 0 0 ${o.port} ${DOMAIN}.`;
  return dialog((close) => el('div', { className: 'pile' }, el('h2', {}, `${o.id}.${DOMAIN}`),
    el('p', {}, 'Facultatif, car le groupe entre déjà avec le nom du serveur. Pour cette adresse plus courte :'),
    el('ol', {}, el('li', {}, `Chez Infomaniak, ouvre ${DOMAIN}, « Zone DNS », puis « Vue avancée ».`),
      el('li', {}, 'Ajoute cette ligne à la fin, sans toucher aux autres, puis enregistre.')),
    el('p', { className: 'code petit propos' }, line),
    el('p', { className: 'aide' }, "L'adresse marche souvent en quelques minutes, sans port à taper. Si le serveur est supprimé, retire la ligne."),
    el('div', { className: 'fin' }, el('button', { className: 'discret', onclick: () => close() }, 'Fermer'),
      button('Copier', 'principal', async () => { await navigator.clipboard.writeText(line); say('Copié.'); }))));
}
// Ce que l'outil répond : le nom et la clé du serveur, à transmettre au groupe.
function showOffer(title, answer, id) {
  const text = answer.split('groupe :\n').pop().split('\n').map((l) => l.trim().replace(/ +: /, ' : ')).join('\n') + `\nAdresse courte : ${id}.${DOMAIN}`;
  return dialog((close) => el('div', { className: 'pile' }, el('h2', {}, title), el('p', { className: 'code petit propos' }, text),
    text.includes('Clé') && el('p', {}, "La clé fait de la première personne qui s'en sert l'administrateur du serveur. Ne l'envoie qu'à elle."),
    el('div', { className: 'fin' }, el('button', { className: 'discret', onclick: () => close() }, 'Fermer'),
      button('Copier', 'principal', async () => { await navigator.clipboard.writeText(text); say('Copié.'); }))));
}
// Plus ou moins de monde en même temps sur un serveur déjà créé.
async function changePlaces(o) {
  const field = el('input', { type: 'number', min: 1, max: 1000, value: o.places, required: true });
  const places = await dialog((close) => el('form', { className: 'pile', onsubmit: (e) => { e.preventDefault(); close(Number(field.value)); } },
    el('h2', {}, `Places de « ${o.name} »`),
    el('label', {}, 'Personnes connectées en même temps', field),
    o.state !== 'inactive' && el('p', { className: 'aide' }, 'Le serveur redémarre pour en tenir compte : le groupe est coupé quelques secondes.'),
    el('div', { className: 'fin' }, el('button', { type: 'button', className: 'discret', onclick: () => close() }, 'Annuler'),
      el('button', { className: 'principal' }, 'Enregistrer'))));
  if (!places || places === o.places) return;
  await vouched('/api/offerts', { places: { id: o.id, places } });
  say('Places enregistrées.');
  await open();
}
function offerRow(o) {
  const [state, look] = RUNNING[o.state] || [o.state, 'mal'];
  const act = async (order, done) => { await vouched('/api/offerts', order); say(done); await open(); };
  return el('li', {}, el('div', {}, el('strong', {}, o.name), el('div', { className: 'aide' },
    `${o.id}, port ${o.port}, ${count(o.places, 'place', 'places')}. Disque : ${number(o.disk_max_mb)} Mo au plus. Mémoire : ${number(o.memory_mb)} Mo. Envoyé depuis son démarrage : ${number(o.sent_mb)} Mo.`)),
  el('span', { className: `etat ${look}` }, state),
  el('div', { className: 'rang actions' }, button('Places', 'petit', () => changePlaces(o)),
  button('Adresse', 'petit', () => showDns(o)),
  button('Relancer', 'petit', async () => {
    const { text } = await vouched('/api/offerts', { restart: o.id });
    await showOffer(`« ${o.name} » est relancé`, text, o.id);
    await open();
  }),
  o.state !== 'inactive' && button('Couper', 'petit', async () => {
    if (await sure(`Couper « ${o.name} » ?`, 'Tout le monde est déconnecté. Rien ne s’efface : « Relancer » le remet en marche.', 'Couper')) await act({ stop: o.id }, 'Serveur coupé.');
  }),
  button('Supprimer', 'petit', async () => {
    if (await sure(`Supprimer « ${o.name} » ?`, 'Il disparaît pour tout le groupe. Ses données restent 30 jours sur le VPS, puis s’effacent.', 'Supprimer')) await act({ delete: o.id }, 'Serveur supprimé.');
  })));
}
// Les demandes venues de l'application, et combien on en accepte.
function requestsCard(desk, fill) {
  const places = el('input', { type: 'number', min: 0, max: 20, value: desk.places, required: true });
  const waiting = desk.asks.filter((a) => a.standing === 'waiting');
  const row = (a) => el('li', {}, el('div', {}, el('strong', {}, a.wish.name), `, ${count(a.wish.people, 'personne', 'personnes')}`,
    el('p', { className: 'propos' }, a.wish.about), el('div', { className: 'aide' }, `${a.wish.nickname}, le ${moment(a.at)}`)),
  button('Accepter', 'petit', () => fill(a)),
  button('Refuser', 'petit', async () => {
    if (!await sure(`Refuser « ${a.wish.name} » ?`, "L'application le lui dira. Cette personne pourra refaire une demande.", 'Refuser')) return;
    await ask({ refuse_offer: a.n });
    say('Demande refusée.');
    await open();
  }));
  return card('Demandes', form({ className: 'rang bas' }, async () => {
    await ask({ set_places: Number(places.value) });
    say('Places enregistrées.');
    await open();
  }, el('label', {}, 'Places ouvertes aux demandes', places), el('button', {}, 'Enregistrer')),
  el('p', { className: 'aide' }, desk.places ? `${count(desk.left, 'place restante', 'places restantes')}. L'application propose un serveur offert tant qu'il en reste.` : "À 0, l'offre est fermée : l'application ne la montre pas."),
  waiting.length ? el('ul', { className: 'lignes' }, waiting.map(row)) : el('p', { className: 'aide' }, 'Aucune demande en attente.'));
}
// Où en est un alias, comme le registre le dit : un mot, ou un mot et ses détails.
function aliasState(standing) {
  const [key, more] = typeof standing === 'string' ? [standing, {}] : Object.entries(standing)[0];
  if (key === 'active') return ['Ouvert', 'bon'];
  if (key === 'waiting') return ['En attente', ''];
  return key === 'quiet' ? [`Trop calme, suspendu dans ${more.days} j`, 'mal'] : [`Suspendu, libéré dans ${more.days} j`, 'mal'];
}
function aliasCard(all) {
  const row = (a) => {
    const [state, look] = aliasState(a.standing);
    return el('li', {}, el('div', {}, el('strong', {}, a.name), el('div', { className: 'aide' }, `Serveur ${a.server.slice(0, 12)}`)),
      el('span', { className: `etat ${look}` }, state),
      state === 'En attente' && button('Ouvrir maintenant', 'petit', async () => {
        await ask({ open_alias: a.name });
        say(`L'alias « ${a.name} » est ouvert.`);
        await open();
      }));
  };
  return card('Alias des serveurs', all.length ? el('ul', { className: 'lignes' }, all.map(row)) : el('p', { className: 'aide' }, 'Aucun alias demandé pour le moment.'),
    el('p', { className: 'aide' }, "Un alias s'ouvre après une semaine, sauf si tu l'ouvres ici ou si tu l'as choisi toi-même dans l'application avec ton compte Admin."));
}
async function pageOffers() {
  const all = await post('/api/offerts', 'list');
  let desk, trouble, aliases = [];
  try { desk = await ask('offers'); aliases = await ask('aliases'); } catch (e) {
    if (e.code === 'signed_out') throw e;
    trouble = el('p', { className: 'carte erreur' }, e.message);
  }
  // La demande à laquelle le formulaire répond.
  let answered = null;
  const amount = (value, max) => el('input', { type: 'number', min: 1, max, value, required: true });
  const name = el('input', { maxLength: 40, required: true, placeholder: 'Les potes' });
  const id = el('input', { maxLength: 24, required: true, pattern: '[a-z0-9]([a-z0-9\\-]*[a-z0-9])?', title: 'Lettres minuscules, chiffres et tirets', autocapitalize: 'none', placeholder: 'les-potes' });
  let typed = false;
  id.oninput = () => { typed = id.value !== ''; };
  name.oninput = () => { if (!typed) id.value = plain(name.value).replaceAll(' ', '-').slice(0, 24).replace(/-$/, ''); };
  const [places, file, disk, rate] = [amount(20, 200), amount(25, 1000), amount(1024, 50000), amount(50, 1000)];
  const title = el('h2', {}, 'Prêter un serveur');
  const fill = (a) => {
    answered = a;
    title.textContent = `Répondre à ${a.wish.nickname}`;
    name.value = a.wish.name;
    typed = false;
    name.oninput();
    places.value = Math.max(20, Math.min(50, a.wish.people));
    make.scrollIntoView({ block: 'center' });
    id.focus();
  };
  const make = form({ className: 'carte' }, async () => {
    const [n, f, d, r] = [places, file, disk, rate].map((i) => Number(i.value));
    const create = { create: { id: id.value, name: name.value, places: n, file_mb: f, disk_mb: d, rate_mbps: r } };
    const { text, told } = await (answered ? vouched('/api/offerts/accepter', { n: answered.n, create }) : vouched('/api/offerts', create));
    if (told) {
      say(`« ${name.value} » est prêt : l'application de ${answered.wish.nickname} le lui dit.`);
      const made = (await post('/api/offerts', 'list')).find((o) => o.id === id.value);
      if (made) await showDns(made);
      return open();
    }
    if (told === false) say("Le serveur est créé, mais l'application n'a pas pu être prévenue. Envoie-lui le nom et la clé.");
    await showOffer(`« ${name.value} » est prêt`, text, id.value);
    const made = (await post('/api/offerts', 'list')).find((o) => o.id === id.value);
    if (made) await showDns(made);
    await open();
  }, title,
  el('div', { className: 'grille' }, el('label', {}, 'Nom du serveur', name), el('label', {}, 'Identifiant', id), el('label', {}, 'Places', places),
    el('label', {}, 'Fichier, en Mo', file), el('label', {}, 'Disque, en Mo', disk), el('label', {}, 'Débit, en Mbit/s', rate)),
  el('p', { className: 'aide' }, "Son administrateur règle tout le reste, mais ne dépasse jamais ces plafonds. L'identifiant devient son adresse : les-potes donne les-potes." + DOMAIN + '.'),
  el('div', {}, el('button', { className: 'principal' }, 'Créer le serveur')));
  return [head('Serveurs offerts', 'Chaque groupe a son serveur sur ton VPS, isolé des autres et du reste de la machine.'), desk ? requestsCard(desk, fill) : trouble, make,
    card('Serveurs en place', all.length ? el('ul', { className: 'lignes' }, all.map(offerRow)) : el('p', { className: 'aide' }, 'Aucun serveur offert pour le moment.')), desk && aliasCard(aliases)];
}

// --- Historique

const KINDS = { all: 'Tout', sparks: 'Sparks', items: 'Cosmétiques', codes: 'Codes et avantages', feedback: 'Feedback', mail: 'Emails', servers: 'Serveurs', limits: 'Limites' };
const PAGE = 50;
async function pageHistory() {
  const all = await post('/api/historique');
  let [kind, most] = ['all', PAGE];
  const list = el('div', {});
  const field = el('input', { type: 'search', maxLength: 120, autocomplete: 'off', placeholder: '#8ZAWF, Viking, concours…' });
  const row = (l) => {
    const [, tag, done] = l.what.match(/^#(\S+) : (.*)$/s) || [null, null, l.what];
    return el('li', {}, el('span', {}, tag && el('strong', {}, `#${tag}`), tag && ' ', done),
      tag && button('Voir le compte', 'petit discret', () => { wanted = `#${tag}`; location.hash = 'comptes'; }),
      el('time', {}, new Date(l.at * 1000).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' })));
  };
  const draw = () => {
    const asked = plain(field.value).split(' ');
    const found = all.filter((l) => (kind === 'all' || l.kind === kind) && asked.every((w) => plain(l.what).includes(w)));
    const days = new Map();
    for (const l of found.slice(0, most)) days.set(date(l.at), [...(days.get(date(l.at)) || []), l]);
    list.replaceChildren(...[...days].map(([day, lines]) => card(day, el('ul', { className: 'lignes serre' }, lines.map(row)))));
    if (!found.length) list.append(el('p', { className: 'carte aide', role: 'status' }, all.length ? 'Aucune action ne correspond.' : 'Aucune action pour le moment.'));
    if (found.length > most) list.append(button(`Voir plus (${number(found.length - most)})`, '', () => { most += PAGE; draw(); }));
  };
  const tabs = Object.entries(KINDS).map(([key, name]) => {
    const tab = button(name, 'petit', () => {
      [kind, most] = [key, PAGE];
      for (const t of tabs) t.setAttribute('aria-pressed', t === tab);
      draw();
    });
    tab.setAttribute('aria-pressed', key === kind);
    return tab;
  });
  field.oninput = () => { most = PAGE; draw(); };
  draw();
  return [head('Historique', 'Tout ce que tu as fait depuis ce panel, du plus récent au plus ancien. Les connexions sont dans Sécurité.'),
    el('div', { className: 'rang onglets', role: 'group', 'aria-label': "Sorte d'action" }, tabs),
    el('div', { className: 'carte' }, el('label', {}, 'Chercher un tag, un objet ou une note', field)), list];
}

// --- Sécurité

async function pageSecurity() {
  const s = await post('/api/securite');
  const everywhere = button('Fermer toutes les sessions', '', async () => { await post('/api/sortir-partout'); showDoor(); });
  return [head('Sécurité', 'Une session se ferme après 30 minutes sans activité, et au plus tard au bout de 12 heures.'),
    card('Accès', el('p', {}, count(s.sessions, 'session ouverte', 'sessions ouvertes'), ', celle-ci comprise. ', s.refused ? `${count(s.refused, 'connexion refusée', 'connexions refusées')} depuis le démarrage du panel, la dernière le ${moment(s.last_refused)}.` : 'Aucune connexion refusée depuis le démarrage du panel.'),
      el('div', {}, everywhere), el('p', { className: 'aide' }, 'Téléphone ou clé perdus ? Relance install-admin.sh sur le VPS avec --nouvel-acces : l’ancien accès cesse aussitôt de marcher.')),
    card('Connexions', el('ul', { className: 'lignes serre' }, s.journal.map((l) => el('li', {}, el('span', {}, l.what), el('time', {}, moment(l.at))))))];
}

// --- Navigation

const PAGES = { vue: pageOverview, codes: pageCodes, createurs: pageCreators, comptes: pageAccounts, feedback: pageFeedback, emails: pageMail, serveurs: pageOffers, historique: pageHistory, securite: pageSecurity };
let turn = 0;
async function open() {
  const asked = location.hash.slice(1);
  const key = Object.hasOwn(PAGES, asked) ? asked : 'vue';
  const mine = ++turn;
  let content;
  try { content = await PAGES[key](); } catch (e) {
    if (e.code === 'signed_out') return;
    if (!(e instanceof Refusal)) console.error(e);
    content = [el('p', { className: 'carte erreur' }, e.message)];
  }
  if (mine !== turn) return;
  for (const a of document.querySelectorAll('nav a')) {
    if (a.hash === `#${key}`) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current');
  }
  $('porte').hidden = true;
  $('panel').hidden = false;
  $('page').replaceChildren(...content);
  // Sur un téléphone, la barre défile jusqu'à la page ouverte.
  document.querySelector('nav a[aria-current]').scrollIntoView({ block: 'nearest', inline: 'center' });
}
function showDoor() {
  turn++;
  if ($('dialogue').open) $('dialogue').close();
  $('page').replaceChildren();
  $('panel').hidden = true;
  $('porte').hidden = false;
  $('cle').focus();
}
addEventListener('hashchange', async () => { await open(); $('page').focus(); scrollTo(0, 0); });
$('sortir').onclick = () => run($('sortir'), async () => { await post('/api/sortir'); showDoor(); });
$('entrer').onsubmit = async (e) => {
  e.preventDefault();
  const wrong = e.target.querySelector('.erreur');
  const go = e.target.querySelector('button');
  wrong.textContent = '';
  go.disabled = true;
  try {
    await post('/api/entrer', { key: $('cle').value, code: $('code').value });
    e.target.reset();
    await open();
  } catch (err) { wrong.textContent = err.message; $('code').select(); } finally { go.disabled = false; }
};
open();

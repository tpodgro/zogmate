// Fenêtres de réglages : les miens, ceux du serveur et ceux d'un canal. Une
// colonne de rubriques, une page, et une barre pour enregistrer d'un coup.
// Partage les variables de `app.js`, chargé avant.

// --- Droits, dans l'ordre où ils se règlent (comme `rules.rs`) ----------------
const RIGHTS = [
  [tr('Voix et écran'), [
    [R.ENTER, tr('Entrer dans les canaux'), tr('Sans ce droit, seulement là où on est invité')],
    [R.SPEAK, tr('Parler'), tr('Être entendu dans son canal')],
    [R.SHARE, tr('Partager son écran'), ''],
    [R.WATCH, tr("Regarder les partages d'écran"), ''],
    [R.WHISPER, tr('Chuchoter'), tr("Parler à une seule personne, où qu'elle soit")],
    [R.LISTEN, tr('Écouter un canal ouvert'), tr('Entendre un canal en écoute ouverte sans y entrer')],
  ]],
  [tr('Tchat'), [
    [R.WRITE, tr('Écrire dans les canaux'), ''],
    [R.GLOBAL, tr('Écrire dans Global'), tr("L'onglet lu par tout le serveur")],
    [R.PRIVATE, tr('Envoyer des messages privés'), ''],
    [R.UPLOAD, tr('Envoyer des fichiers'), tr('Images, GIF, vidéos, sons, documents')],
    [R.LINKS, tr('Envoyer des liens'), tr('Pratique à retirer contre la publicité')],
    [R.REACT, tr('Réagir aux messages'), ''],
    [R.CARDS, tr('Créer des sondages et des évènements'), ''],
    [R.POKE, tr('Poker'), tr("Attirer l'attention de quelqu'un")],
    [R.NICKNAME, tr('Changer de pseudo'), tr('Sans se reconnecter')],
  ]],
  [tr('Canaux'), [
    [R.CREATE, tr('Créer un canal temporaire'), tr("Il disparaît quand il est vide. Qui le crée en est l'administrateur")],
    [R.TEMPORARY, tr('Régler les canaux temporaires des autres'), tr('Les modifier et les supprimer')],
    [R.CHANNELS, tr('Gérer tous les canaux'), tr('Créer, régler, déplacer et supprimer les canaux permanents où son rôle peut entrer')],
    [R.NO_LOCK, tr('Ignorer les verrous'), tr('Entrer dans un canal verrouillé ou privé, et le voir')],
    [R.NO_PASSWORD, tr('Ignorer les mots de passe'), tr('Entrer dans un canal protégé sans le donner')],
    [R.NO_LIMIT, tr('Ignorer les limites de places'), tr('Entrer dans un canal plein')],
    [R.NO_SILENCE, tr('Écrire là où les messages sont interdits'), ''],
  ]],
  [tr('Modération'), [
    [R.DELETE, tr('Supprimer les messages des autres'), tr('Chacun peut toujours supprimer les siens')],
    [R.PIN, tr('Épingler des messages'), ''],
    [R.MUZZLE, tr('Rendre muet'), tr("Plus personne n'entend la personne, sur tout le serveur. Demande la force d'expulsion")],
    [R.MOVE, tr('Déplacer des personnes'), tr('Vers un canal où son rôle peut entrer')],
    [R.KICK, tr('Expulser'), tr('La personne peut revenir')],
    [R.BAN, tr('Bannir'), tr('Et lever les bannissements')],
  ]],
  [tr('Administration'), [
    [R.SERVER, tr('Régler le serveur'), tr('Nom, image, accueil, mot de passe et limites, mais pas les rôles')],
    [R.ROLES, tr('Donner des rôles'), tr("Seulement des rôles qui n'ont pas plus de droits que le sien")],
  ]],
];

// Ceux qui passent outre ce qui ferme un canal.
const BYPASS = R.NO_LOCK | R.NO_PASSWORD | R.NO_LIMIT;

// --- La fenêtre ----------------------------------------------------------------
// { title, sections, tab, page(box, tab), dirty(), ready(), save(), cancel() }
let desk = null;
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const copyOf = (x) => JSON.parse(JSON.stringify(x));

function openDesk(d) {
  modal((card, close) => {
    desk = d;
    d.close = close;
    card.classList.add('desk');
    // Au téléphone, on choisit d'abord une rubrique.
    card.classList.toggle('at-nav', phone() && !d.direct);
    d.nav = el('nav', 'desk-nav'); d.main = el('section', 'desk-main');
    d.foot = el('div', 'desk-foot'); d.body = el('div', 'desk-body'); d.head = el('header');
    d.main.append(d.head, d.body, d.foot);
    card.append(d.nav, d.main);
    drawDesk();
  });
}
function drawDesk(keepScroll) {
  const d = desk;
  if (!d) return;
  const sections = d.sections().filter((s) => s[1].length), pages = sections.flatMap((s) => s[1]);
  const page = pages.find((p) => p[0] === d.tab) || pages[0];
  if (!page) return d.close();
  d.tab = page[0];
  const card = d.main.parentElement, at = d.body.scrollTop;
  const shut = () => { const x = el('button', 'ghost sq desk-close'); x.type = 'button'; x.title = tr('Fermer (Échap)'); x.setAttribute('aria-label', x.title); setIcon(x, 'close', 20); x.onclick = d.close; return x; };
  const top = el('div', 'desk-title'); top.append(el('div', 'strong clip grow', d.title), shut());
  d.nav.id = 'desk-nav';
  if (d.list) d.nav.firstChild.replaceWith(top);
  else { d.nav.append(top); if (d.words) deskSearch(d); d.nav.append(d.list = el('div', 'desk-list')); }
  deskNav();
  const back = el('button', 'ghost sq desk-back'), text = el('div', 'grow clip');
  back.type = 'button'; back.title = tr('Toutes les rubriques'); back.setAttribute('aria-label', back.title); setIcon(back, 'back', 22);
  back.onclick = () => card.classList.add('at-nav');
  text.append(el('h2', '', page[2]), el('div', 'muted small', page[3]));
  d.head.replaceChildren(back, text, shut());
  d.body.replaceChildren();
  d.page(d.body, d.tab);
  d.body.scrollTop = keepScroll ? at : 0;
  deskFoot();
}
// --- Chercher un réglage ----------------------------------------------------------
function deskSearch(d) {
  const input = d.search = searchBox(d.nav, tr('Chercher un réglage'), deskNav);
  // Un réglage a pu apparaître ou changer depuis la dernière fois.
  input.onfocus = () => { d.index = null; };
  input.onkeydown = (e) => {
    if (e.key === 'Enter' && input.value.trim() && d.found[0]) { e.preventDefault(); input.blur(); deskShow(d, d.found[0]); }
    // Échap vide d'abord la recherche ; la fenêtre se ferme au suivant.
    if (e.key === 'Escape' && input.value) { e.preventDefault(); e.stopPropagation(); input.value = ''; deskNav(); }
  };
}
const searchWords = (text) => text.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replace(/œ/g, 'oe').match(/[\p{L}\p{N}]+/gu) || [];
// Petits mots qu'on tape sans qu'ils disent ce qu'on cherche.
const SMALL_WORDS = new Set('a au aux d de des du en et l la le les ma mes mon the of my to un une'.split(' '));
// Les lignes et les titres d'une page, dans l'ordre où elle les montre.
function deskLines(box) {
  const lines = [];
  let group = '';
  for (const node of box.querySelectorAll('h3, summary, .desk-row')) {
    const row = node.classList.contains('desk-row');
    // Un titre sans ligne dessous est lui-même un réglage : Thème, À propos de moi…
    if (node.tagName === 'H3') { group = node.textContent; if (node.nextElementSibling?.classList.contains('desk-box')) continue; }
    const label = row ? node.querySelector(':scope > .grow > div').textContent : node.textContent;
    // Dans un volet, le nom du volet dit mieux où l'on est.
    const fold = row && node.closest('details');
    lines.push({ node, label, group: fold ? fold.querySelector('summary').textContent : row ? group : '' });
  }
  return lines;
}
// Chaque page est dessinée à part, sans être montrée : tout ce qu'elle contient se
// trouve, sans liste à tenir à jour.
function deskIndex(d) {
  const all = [];
  for (const [section, pages] of d.sections()) for (const [tab, glyph, label, hint] of pages) {
    all.push({ tab, glyph, label, place: section, words: searchWords(`${hint} ${section}`) });
    const box = el('div');
    d.page(box, tab);
    deskLines(box).forEach((line, at) => {
      const place = line.group && line.group !== line.label ? `${label} · ${line.group}` : label;
      all.push({ tab, glyph, label: line.label, place, at, words: searchWords(`${place} ${d.words[line.label] || ''}`) });
    });
  }
  return all;
}
// Les mots de la recherche, au pluriel ou au singulier, sans les petits s'il y en a d'autres.
function wantedWords(query) {
  const typed = searchWords(query), some = typed.filter((w) => !SMALL_WORDS.has(w));
  return (some.length ? some : typed).map((w) => (w.length > 4 ? w.replace(/[sx]$/, '') : w));
}
const allWithin = (wanted, list) => wanted.every((w) => list.some((x) => x.startsWith(w)));
// Ceux qui correspondent, le plus proche d'abord.
function deskFind(query, all) {
  const wanted = wantedWords(query);
  if (!wanted.length) return [];
  const rank = (entry) => {
    const label = searchWords(entry.label);
    if (allWithin(wanted, label)) return label[0].startsWith(wanted[0]) ? 0 : 1;
    return allWithin(wanted, [...label, ...entry.words]) ? 2 : 3;
  };
  return all.map((entry) => [rank(entry), entry]).filter(([n]) => n < 3).sort((a, b) => a[0] - b[0]).map(([, entry]) => entry);
}
function deskResults(d) {
  d.found = deskFind(d.search.value, d.index ||= deskIndex(d));
  for (const entry of d.found) {
    const b = el('button', 'desk-found'), text = el('span', 'grow'); b.type = 'button';
    text.append(el('span', '', entry.label), el('small', 'muted', entry.place));
    b.append(icon(entry.glyph, 18), text);
    b.onclick = () => deskShow(d, entry);
    d.list.append(b);
  }
  if (!d.found.length) d.list.append(el('div', 'muted small desk-note desk-none', tr('Aucun réglage trouvé. Essaie un autre mot.')));
}
// Ouvre la page à la bonne ligne, éclairée un instant.
function deskShow(d, entry) {
  d.tab = entry.tab; d.opened();
  d.main.parentElement.classList.remove('at-nav');
  drawDesk();
  if (entry.at === undefined) return;
  const lines = deskLines(d.body), line = lines[entry.at]?.label === entry.label ? lines[entry.at] : lines.find((l) => l.label === entry.label);
  if (!line) return;
  const fold = line.node.closest('details');
  if (fold) fold.open = true;
  const show = () => { line.node.scrollIntoView({ block: 'center' }); line.node.classList.add('sought'); };
  // La liste des micros arrive un peu après sa page.
  if (line.node.hidden) setTimeout(show, 250); else show();
}
// Les rubriques, ou ce qu'on y cherche.
function deskNav() {
  const d = desk, card = d.main.parentElement, was = chosen(d.nav, 'button.on');
  d.list.replaceChildren();
  if (d.search && d.search.value.trim()) return deskResults(d);
  for (const [name, list] of d.sections().filter((s) => s[1].length)) {
    d.list.append(el('div', 'desk-group', name));
    for (const [id, glyph, label] of list) {
      const b = el('button', id === d.tab ? 'on' : ''); b.type = 'button'; b.dataset.slide = id;
      b.append(icon(glyph, 18), el('span', 'grow clip', label), icon('next', 18, 'desk-next'));
      b.onclick = () => { d.tab = id; d.opened(); card.classList.remove('at-nav'); drawDesk(); };
      d.list.append(b);
    }
  }
  slide(d.nav, 'button.on', was);
}
// La barre du bas n'apparaît que s'il y a quelque chose à enregistrer.
function deskFoot() {
  const d = desk;
  if (!d) return;
  const dirty = d.dirty();
  $('modal').dataset.locked = dirty ? '1' : '0';
  d.foot.hidden = !dirty;
  if (!dirty) return;
  const no = el('button', 'ghost', tr('Annuler')), yes = el('button', 'primary', tr('Enregistrer'));
  no.type = yes.type = 'button';
  no.onclick = () => { d.cancel(); drawDesk(true); };
  yes.disabled = !d.ready();
  yes.onclick = () => { d.save(); drawDesk(true); };
  d.foot.replaceChildren(el('span', 'muted grow', tr('Modifications non enregistrées')), no, yes);
}
// Le serveur vient de changer quelque chose que cette page montre.
function deskNews(...tabs) { if (desk && tabs.includes(desk.tab)) drawDesk(true); }

// --- Éléments d'une page --------------------------------------------------------
function deskGroup(box, title) {
  if (title) box.append(el('h3', '', title));
  const g = el('div', 'desk-box');
  box.append(g);
  return g;
}
function deskRow(box, label, hint, control, opts = {}) {
  const row = el(opts.tag || 'div', 'desk-row' + (opts.off ? ' off' : '') + (opts.wide ? ' wide' : '')), text = el('div', 'grow');
  if (opts.icon) { const i = icon(opts.icon, 19); if (opts.tint) i.style.color = opts.tint; row.append(i); }
  text.append(el('div', '', label));
  if (hint) text.append(el('div', 'muted small', hint));
  row.append(text);
  if (control) row.append(control);
  box.append(row);
  return row;
}
function deskToggle(box, label, hint, on, fn, opts = {}) {
  const input = el('input', 'switch'); input.type = 'checkbox'; input.checked = on; input.disabled = !!opts.off;
  input.setAttribute('role', 'switch');
  input.onchange = () => { fn(input.checked); if (opts.redraw) drawDesk(true); else deskFoot(); };
  deskRow(box, label, hint, input, { ...opts, tag: 'label' });
  return input;
}
function deskPick(box, label, hint, options, value, fn) {
  const set = el('div', 'segments'); set.setAttribute('role', 'radiogroup'); set.setAttribute('aria-label', label);
  for (const [v, name] of options) {
    const b = el('button', v === value ? 'on' : '', name); b.type = 'button';
    b.setAttribute('role', 'radio'); b.setAttribute('aria-checked', String(v === value));
    b.onclick = () => {
      for (const x of set.children) { x.classList.toggle('on', x === b); x.setAttribute('aria-checked', String(x === b)); }
      fn(v); deskFoot();
    };
    set.append(b);
  }
  return deskRow(box, label, hint, set, { wide: true });
}
function deskSlide(box, label, hint, value, [min, max], unit, fn, step = 1) {
  const wrap = el('div', 'slide'), input = el('input'), shown = el('span', 'muted', `${value}${unit}`);
  input.type = 'range'; input.min = min; input.max = max; input.step = step; input.value = value; input.setAttribute('aria-label', label);
  input.oninput = () => { shown.textContent = `${input.value}${unit}`; fn(+input.value); deskFoot(); };
  wrap.append(shown, input);
  deskRow(box, label, hint, wrap, { wide: true });
}
function deskNumber(box, label, hint, value, [min, max], unit, empty, fn) {
  const wrap = el('div', 'slide'), input = el('input'), side = el('span', 'muted');
  input.type = 'number'; input.min = min; input.max = max; input.value = value; input.inputMode = 'numeric'; input.setAttribute('aria-label', label);
  const show = () => { side.textContent = +input.value === 0 && empty ? empty : unit; };
  input.oninput = () => { fn(Math.max(min, Math.min(max, Math.round(+input.value) || 0))); show(); deskFoot(); };
  show();
  wrap.append(side, input);
  deskRow(box, label, hint, wrap);
  return input;
}
function deskText(box, title, hint, value, limit, rows, placeholder, fn) {
  if (title) box.append(el('h3', '', title));
  if (hint) box.append(el('div', 'muted small', hint));
  const input = el(rows > 1 ? 'textarea' : 'input'); if (rows > 1) input.rows = rows;
  input.maxLength = limit; input.value = value; input.placeholder = placeholder; if (title) input.setAttribute('aria-label', title);
  input.oninput = () => { fn(input.value); deskFoot(); };
  const f = emojiField(input);
  box.append(f);
  return input;
}
const deskNote = (box, text) => box.append(el('div', 'muted small desk-note', text));
function deskButton(label, glyph, fn, cls = '') {
  const b = el('button', 'with-icon ' + cls); b.type = 'button';
  if (glyph) b.append(icon(glyph, 16));
  b.append(label);
  b.onclick = fn;
  return b;
}

// Personnes qu'on peut ajouter à une liste : connectées, amis, puis équipe.
function deskPeople() {
  const list = new Map();
  const add = (identity, name) => { if (/^[0-9a-f]{64}$/i.test(identity) && !list.has(identity)) list.set(identity, { identity, name }); };
  for (const c of S.clients.values()) add(c.identity, c.nickname);
  for (const s of S.staff || []) add(s.person.identity, s.person.name);
  for (const [identity, f] of Object.entries(S.friends)) add(identity, (f && f.name) || '?');
  return [...list.values()].sort((a, b) => a.name.localeCompare(b.name));
}
function personMenu(ev, from, chosen) {
  ev.stopPropagation();
  const r = ev.currentTarget.getBoundingClientRect();
  openMenu({ clientX: r.left, clientY: r.bottom + 4 }, (m) => {
    const search = el('input'), list = el('div');
    search.placeholder = tr("Chercher quelqu'un"); search.setAttribute('aria-label', search.placeholder); search.style.width = '100%';
    const show = () => {
      const wanted = search.value.trim().toLowerCase();
      list.replaceChildren();
      for (const p of from.filter((x) => x.name.toLowerCase().includes(wanted))) {
        const b = el('button'); b.type = 'button';
        b.append(avatar(p.name, 22, p.identity), el('span', 'grow clip', p.name), el('span', 'muted small', '#' + tagOf(p.identity)));
        b.onclick = () => { closeMenu(); chosen(p); };
        list.append(b);
      }
      if (!list.childElementCount) list.append(el('div', 'muted small desk-note', tr('Personne à ajouter parmi les connectés et tes amis.')));
    };
    search.oninput = show;
    show();
    m.node(search); m.node(list);
    if (!touchInput) setTimeout(() => search.focus(), 0);
  });
}
const whereIs = (identity) => `#${tagOf(identity)} · ${personHere(identity) ? tr('Connecté') : tr('Absent')}`;
function deskPersons(box, list, add, empty, redraw = () => drawDesk(true)) {
  const g = deskGroup(box);
  list.forEach((p, i) => {
    const x = el('button', 'ghost sq'); x.type = 'button'; x.title = tr('Retirer'); x.setAttribute('aria-label', tr`Retirer ${p.name}`); setIcon(x, 'close', 17);
    x.onclick = () => { list.splice(i, 1); redraw(); };
    deskRow(g, (personHere(p.identity) || {}).nickname || p.name, whereIs(p.identity), x, { icon: 'person' });
  });
  const free = deskPeople().filter((p) => p.identity !== S.identity && !list.some((q) => q.identity === p.identity));
  deskRow(g, list.length ? tr("Ajouter quelqu'un") : tr("Personne pour l'instant"), list.length ? '' : empty,
    deskButton(add, 'personAdd', (ev) => personMenu(ev, free, (p) => { list.push(p); redraw(); })));
}
function roleChips(box, order, current, fn) {
  const row = el('div', 'row role-chips');
  for (const [key, name, color] of order) {
    const b = el('button', key === current ? 'on' : ''); b.type = 'button'; b.style.setProperty('--role', color);
    b.append(el('i'), name);
    b.onclick = () => { fn(key); drawDesk(); };
    row.append(b);
  }
  box.append(row);
  return row;
}

// --- Réglages du serveur ---------------------------------------------------------
let deskTab = 'identity';
function openServerDesk(tab) {
  deskTab = tab || 'identity';
  if (may(R.SERVER)) send('GetSettings'); else showServerDesk(null);
}
function showServerDesk(settings) {
  if (desk && desk.kind === 'server') return;
  const lists = () => ({
    settings, banner: S.banner ? { image: S.banner.image, link: S.banner.link } : null, roles: S.customRoles, icons: Object.fromEntries(S.roleIcons),
    afk: { minutes: S.afk.minutes || 30, on: S.afk.minutes > 0 && S.channels.has(S.afk.channel), channel: S.channels.has(S.afk.channel) ? S.afk.channel : null },
    kick: { minutes: S.idleKick || 60, on: S.idleKick > 0 }, pokes: S.pokeLimit,
    alias: S.alias && S.alias.able ? S.alias.name || '' : null,
    entry: S.guards ? Object.fromEntries(S.entryPowers) : null,
    rights: Object.fromEntries(fine() ? roleOrder().map((k) => [k, rightsOf(k)]) : []),
  });
  const d = {
    kind: 'server', title: S.serverName, tab: deskTab, direct: deskTab !== 'identity', role: 0, was: copyOf(lists()), now: copyOf(lists()),
    sections: () => [
      [tr('Serveur'), settings ? [
        ['identity', 'server', tr('Identité'), tr('Le nom et les images du serveur')],
        ['welcome', 'mood', tr('Accueil'), tr('Ce que voit une personne qui arrive')],
        ['limits', 'lock', tr('Accès et limites'), tr('Mot de passe, places et taille des fichiers')],
        ...(S.social ? [['idle', 'recent', tr('Inactivité'), tr('Que faire des personnes qui ne sont plus là')]] : []),
      ] : []],
      [tr('Personnes'), [
        ...(myRank() === 2 && settings ? [['roles', 'shield', tr('Rôles et droits'), tr('Ce que chaque rôle peut faire')]] : []),
        ...(fine() && may(R.ROLES) ? [['staff', 'people', tr('Qui a quel rôle'), tr("Toute l'équipe, même absente")]] : []),
        ...(may(R.BAN) ? [['bans', 'block', tr('Bannissements'), tr('Les personnes qui ne peuvent plus revenir')]] : []),
      ]],
      [tr('Canaux'), fine() && may(R.CHANNELS) ? [['channels', 'volume', tr('Accès aux canaux'), tr("Qui entre où, en un coup d'œil")]] : []],
    ],
    opened() { if (d.tab === 'staff') send('GetStaff'); if (d.tab === 'bans') send('ListBans'); },
    dirty: () => !same(d.now, d.was),
    ready: () => (!d.now.settings || !!d.now.settings.name.trim()) && linkOk(d.now.banner) && aliasOk(d.now.alias),
    cancel() { d.now = copyOf(d.was); if (!SERVER_ROLES(d).some((r) => r[0] === d.role)) d.role = 0; },
    save() { saveServer(d); d.was = copyOf(d.now); d.title = d.now.settings.name; toast(tr('Réglages du serveur enregistrés.')); },
    page: (box, tab) => SERVER_PAGES[tab](box, d.now, d),
  };
  openDesk(d);
  d.opened();
}
// Limites de pokes proposées, pour soi comme pour le serveur, avec celle déjà réglée.
function pokeLimits(now) {
  const all = [[1, '1'], [3, '3'], [5, '5'], [10, '10'], [0, tr('Sans limite')]];
  if (now != null && !all.some(([n]) => n === now)) all.push([now, String(now)]);
  return all;
}
const sendPokeLimit = () => { if (S.pokeLimit != null) send({ LimitPokes: S.settings.pokeLimit ?? null }); };
// --- Alias du serveur (protocole 53) ---
const aliasOk = (a) => !a || !a.trim() || (/^[a-z0-9][a-z0-9-]{1,22}[a-z0-9]$/i.test(a.trim()) && /[a-z]/i.test(a) && !/^localhost$/i.test(a.trim()));
function aliasHint(typed) {
  const a = typed.trim().toLowerCase();
  if (!a) return tr('Un nom court à taper pour entrer, comme « zogma »');
  if (!aliasOk(a)) return tr('3 à 24 lettres sans accent, chiffres ou tirets');
  if (!S.alias || a !== S.alias.name) return tr("Il s'ouvre après une semaine en ligne, avec au moins 3 personnes passées");
  const at = S.alias.standing;
  if (!at) return tr('Demande en cours…');
  if (at === 'active') return tr('Il suffit de le taper pour entrer');
  // 151 heures, comme `HOURS` dans zogmate-proto.
  if (at.waiting) return at.waiting.hours < 151 ? tr`Réservé. Il s'ouvre après ${151} h en ligne sur une semaine (${at.waiting.hours} h pour l'instant)` : tr("Réservé. Il s'ouvre dès que 3 personnes sont passées dans la semaine");
  if (at.quiet) return tr`Ton serveur est trop calme : alias suspendu dans ${at.quiet.days} j`;
  if (at.suspended) return tr`Suspendu, et libéré dans ${at.suspended.days} j. Il revient dès que 3 personnes passent dans la semaine`;
  if (at === 'taken') return tr('Déjà pris par un autre serveur : choisis-en un autre');
  if (at === 'too_many') return tr("Trop d'alias demandés depuis ta connexion");
  return tr("Ce nom n'est pas accepté : choisis-en un autre");
}
function aliasChanged() {
  const hint = $('alias-hint');
  if (hint && desk && desk.kind === 'server') hint.textContent = aliasHint(desk.now.alias || '');
}
const linkOk = (b) => !b || !b.link.trim() || /^https?:\/\/[^\s]+$/.test(b.link.trim());
const sentBanner = (b) => (b ? { file: b.image.id, link: b.link.trim() } : null);
function saveServer(d) {
  const { now, was } = d;
  if (!same(now.settings, was.settings)) send({ UpdateSettings: now.settings });
  if (now.alias !== was.alias) send({ SetAlias: (now.alias || '').trim() || null });
  if (!same(now.banner, was.banner)) send({ SetServerBanner: { banner: sentBanner(now.banner) } });
  if (!same(now.roles, was.roles)) send({ SetCustomRoles: { roles: now.roles } });
  if (!same(now.icons, was.icons)) send({ SetRoleIcons: Object.entries(now.icons).map(([k, i]) => [+k, i]) });
  if (!same(now.afk, was.afk)) send({ SetAfk: { minutes: now.afk.on ? now.afk.minutes : 0, channel: now.afk.channel } });
  if (!same(now.kick, was.kick)) send({ SetIdleKick: now.kick.on ? now.kick.minutes : 0 });
  if (now.pokes !== was.pokes) send({ SetPokeLimit: now.pokes });
  if (!same(now.rights, was.rights)) send({ SetRoleRights: Object.entries(now.rights).map(([k, r]) => [+k, r]) });
  if (now.entry && !same(now.entry, was.entry)) send({ SetEntryPowers: Object.entries(now.entry).map(([k, p]) => [+k, p]) });
}
// Les rôles du brouillon, du plus au moins important : [numéro, nom, couleur].
function SERVER_ROLES(d) {
  const { settings, roles } = d.now, all = [];
  for (const [key, base] of [[2, ''], [1, 'Moderator'], [0, 'Member']]) {
    for (const r of roles.filter((x) => x.base === base)) all.push([r.id, td(r.style.name), hex(r.style.color)]);
    const style = settings && settings.roles[key];
    if (style) all.push([key, td(style.name), hex(style.color)]);
  }
  return all;
}
const SERVER_PAGES = {
  identity(box, now) {
    const s = now.settings, g = deskGroup(box), name = el('input');
    name.maxLength = 48; name.value = s.name; name.setAttribute('aria-label', tr('Nom du serveur'));
    name.oninput = () => { s.name = name.value; deskFoot(); };
    deskRow(g, tr('Nom du serveur'), '', name, { wide: true });
    if (now.alias != null) {
      const alias = el('input');
      alias.maxLength = 24; alias.value = now.alias; alias.placeholder = tr('aucun'); alias.autocapitalize = 'off'; alias.spellcheck = false; alias.setAttribute('aria-label', tr('Alias'));
      deskRow(g, tr('Alias'), aliasHint(now.alias), alias, { wide: true }).querySelector('.muted').id = 'alias-hint';
      alias.oninput = () => { now.alias = alias.value; aliasChanged(); deskFoot(); };
    }
    const face = deskGroup(box, tr('Image du serveur')), line = el('div', 'desk-media'), view = el('span', 'desk-icon'), side = el('div');
    if (s.icon) { const img = el('img'); img.alt = ''; img.src = `${api(`file/${s.icon}`)}?t=${S.token}`; view.append(img); } else view.textContent = initials(s.name);
    const file = el('input'), row = el('div', 'row'); file.type = 'file'; file.accept = 'image/*'; file.hidden = true;
    const pick = deskButton(s.icon ? tr("Changer l'image") : tr('Choisir une image'), 'imageAdd', () => file.click());
    file.onchange = async () => {
      const f = file.files[0]; file.value = '';
      if (!f) return;
      pick.disabled = true;
      try { s.icon = (await postFile(await squareIcon(f))).id; } catch (e) { toast(tr`Image refusée : ${td(e.message || e)}`, { error: true }); }
      drawDesk(true);
    };
    row.append(pick, file);
    if (s.icon) row.append(deskButton(tr('Retirer'), 'delete', () => { s.icon = null; drawDesk(true); }, 'danger'));
    side.append(el('div', 'muted small', tr('Affichée dans la barre des serveurs, à la place des initiales.')), row);
    line.append(view, side); face.append(line);
    const b = deskGroup(box, tr('Bannière du serveur')), inside = el('div', 'desk-media column');
    inside.append(el('div', 'muted small', tr('Affichée au-dessus de la liste des canaux et dans la discussion Global.')));
    bannerEditor(inside, now.banner, (v) => { now.banner = v; deskFoot(); });
    b.append(inside);
  },
  welcome(box, { settings: s }) {
    deskText(box, tr("Message d'accueil"), '', s.motd, 500, 3, tr('Affiché à chaque personne qui arrive'), (v) => { s.motd = v; });
    deskText(box, tr('Règlement'), tr("À accepter avant d'entrer. Laisse vide pour ne rien demander."), s.rules, 4000, 11, '', (v) => { s.rules = v; });
  },
  limits(box, now) {
    const s = now.settings;
    const g = deskGroup(box), pw = el('input');
    pw.maxLength = 128; pw.placeholder = tr('aucun'); pw.value = s.password || ''; pw.autocomplete = 'off'; pw.setAttribute('aria-label', tr('Mot de passe du serveur'));
    pw.oninput = () => { s.password = pw.value || null; deskFoot(); };
    deskRow(g, tr('Mot de passe du serveur'), tr('Demandé à chaque nouvelle personne. Vide : le serveur est ouvert à tous.'), pw, { wide: true });
    deskNumber(g, tr('Nombre de places'), '', s.max_clients, [0, 10000], '', tr('illimité'), (v) => { s.max_clients = v; });
    deskNumber(g, tr("Taille maximale d'un fichier"), '', s.max_file_mb, [0, 100000], tr('Mo'), tr('illimitée'), (v) => { s.max_file_mb = v; });
    // Absent d'un serveur d'avant le protocole 38.
    if (S.pokeLimit == null) return;
    const p = deskGroup(box, tr('Pokes'));
    deskPick(p, tr('Pokes par minute, au plus'), tr("D'une personne à une autre"), pokeLimits(now.pokes), now.pokes, (n) => { now.pokes = n; });
    deskNote(box, tr("Chacun peut choisir une autre limite pour les pokes qu'il reçoit."));
  },
  idle(box, { afk, kick }) {
    const g = deskGroup(box), to = el('select');
    deskToggle(g, tr('Déplacer les personnes inactives'), tr('Vers le canal de ton choix'), afk.on, (on) => { afk.on = on; }, { redraw: true });
    deskNumber(g, tr('Après'), '', afk.minutes, [1, 1440], tr("min d'inactivité"), '', (v) => { afk.minutes = v; }).disabled = !afk.on;
    const add = (value, label) => { const o = el('option', '', label); o.value = value; to.append(o); };
    const list = [...S.channels.values()].filter((c) => c.permanent && !textOnly(c.id)).sort(byPosition);
    if (!list.some((c) => c.name === 'AFK')) add('', tr('Nouveau canal « AFK »'));
    for (const c of list) add(c.id, c.name);
    if (afk.on && !afk.channel) afk.channel = (list.find((c) => c.name === 'AFK') || {}).id || null;
    to.value = afk.channel || ''; to.disabled = !afk.on; to.setAttribute('aria-label', tr('Vers le canal'));
    to.onchange = () => { afk.channel = +to.value || null; deskFoot(); };
    deskRow(g, tr('Vers le canal'), '', to);
    // Absent d'un serveur d'avant le protocole 26.
    if (S.idleKick != null) {
      const k = deskGroup(box);
      deskToggle(k, tr('Déconnecter les personnes inactives'), tr('Elles peuvent revenir quand elles veulent'), kick.on, (on) => { kick.on = on; }, { redraw: true });
      deskNumber(k, tr('Après'), '', kick.minutes, [1, 1440], tr("min d'inactivité"), '', (v) => { kick.minutes = v; }).disabled = !kick.on;
    }
    deskNote(box, tr("Est inactif qui ne parle pas, n'écrit pas et ne touche ni à son clavier ni à sa souris. Une personne qui partage son écran ou regarde un stream n'est jamais concernée."));
  },
  roles(box, now, d) {
    const s = now.settings, custom = now.roles.find((r) => r.id === d.role), key = d.role;
    const chips = roleChips(box, SERVER_ROLES(d), key, (k) => { d.role = k; });
    const base = custom ? custom.base : ['Member', 'Moderator', 'Admin'][key], rank = ROLE_RANK[base];
    const style = custom ? custom.style : s.roles[key], perms = custom ? custom.perms : key === 1 ? s.moderator : s.member;
    if (S.social) {
      const more = deskButton(tr('Nouveau rôle'), 'add', () => {
        let id = 10; while (now.roles.some((r) => r.id === id)) id++;
        const from = key === 2 ? { style: s.roles[1], perms: s.moderator } : { style, perms };
        now.roles.push(copyOf({ id, base: rank ? 'Moderator' : 'Member', style: { ...from.style, name: [...tr`${from.style.name} (copie)`].slice(0, 24).join('') }, perms: from.perms }));
        if (fine()) now.rights[id] = now.rights[key === 2 ? 1 : key];
        if (now.entry) now.entry[id] = now.entry[key === 2 ? 1 : key] ?? ENTRY_POWER;
        const from2 = now.icons[key === 2 ? 1 : key]; if (from2) now.icons[id] = from2;
        d.role = id; drawDesk();
      });
      more.title = tr('Copie du rôle affiché, à renommer et à régler');
      more.disabled = now.roles.length >= 20;
      chips.append(more);
    }
    const about = custom ? (rank ? tr('Rôle ajouté, rangé avec les modérateurs') : tr('Rôle ajouté, rangé avec les membres')) : [tr('Rôle de base, donné à tout le monde'), tr('Aide à la modération'), tr('Tous les droits')][key];
    const head = deskGroup(box), name = el('input'), color = el('input'), side = el('div', 'role-head');
    name.maxLength = 24; name.value = style.name; name.setAttribute('aria-label', tr('Nom du rôle'));
    const label = chips.children[SERVER_ROLES(d).findIndex((r) => r[0] === key)];
    name.oninput = () => { style.name = name.value; label.lastChild.textContent = name.value; deskFoot(); };
    color.type = 'color'; color.value = hex(style.color); color.title = tr('Couleur du rôle'); color.setAttribute('aria-label', color.title);
    color.oninput = () => { style.color = parseInt(color.value.slice(1), 16); label.style.setProperty('--role', color.value); deskFoot(); };
    side.append(name, color);
    if (S.looks) {
      const b = el('button', 'role-pick'), staff = custom ? rank > 0 : key > 0;
      b.type = 'button'; b.title = tr("Choisir l'icône du rôle"); b.setAttribute('aria-label', b.title);
      b.append(roleBadge(now.icons[key], key, staff, 19, readable(style.color), '') || icon('add', 17, 'dim'));
      b.onclick = (ev) => openPicker(ev, (menu) => rolePicker(menu, key, staff, readable(style.color), (chosen) => {
        if (chosen) now.icons[key] = chosen; else delete now.icons[key];
        closeMenu(); drawDesk(true);
      }));
      side.append(b);
    }
    if (custom) {
      const x = el('button', 'ghost sq danger'); x.type = 'button'; x.title = tr('Supprimer ce rôle'); x.setAttribute('aria-label', x.title); setIcon(x, 'delete', 18);
      x.onclick = () => { now.roles = now.roles.filter((r) => r !== custom); delete now.rights[key]; if (now.entry) delete now.entry[key]; delete now.icons[key]; d.role = rank; drawDesk(); };
      side.append(x);
    }
    deskRow(head, tr('Nom et couleur'), about, side, { wide: true });
    if (key === 2) return deskNote(box, tr('Un administrateur a tous les droits, entre dans tous les canaux et reste intouchable.'));
    const mine = () => (key in now.rights ? now.rights[key] : baseRights(rank, perms));
    for (const [title, list] of RIGHTS) {
      const shown = list.filter(([bit]) => (fine() || bit & LEGACY) && (now.entry || bit !== R.NO_LOCK));
      if (!shown.length) continue;
      const g = deskGroup(box, title);
      for (const [bit, name2, hint] of shown) {
        deskToggle(g, name2, hint, !!(mine() & bit), (on) => {
          const next = on ? mine() | bit : mine() & ~bit;
          if (fine()) now.rights[key] = next;
          for (const [f, b] of Object.entries(PERM_BITS)) perms[f] = !!(next & b);
        }, { redraw: !!(bit & (R.KICK | R.BAN | R.MOVE | R.MUZZLE | BYPASS)) });
      }
    }
    const p = deskGroup(box, tr('Force et protection'));
    for (const [need, name2, hint, f] of [[0, tr('Protection'), tr("Force qu'il faut dépasser pour agir sur ce rôle"), 'protection'], [R.KICK | R.MUZZLE, tr("Force d'expulsion"), '', 'kick_power'], [R.BAN, tr('Force de bannissement'), '', 'ban_power'], [R.MOVE, tr('Force de déplacement'), '', 'move_power']]) {
      if (!need || mine() & need) deskSlide(p, name2, hint, perms[f], [0, 100], '', (v) => { perms[f] = v; if (f === 'protection') style.protection = v; });
    }
    if (now.entry && mine() & BYPASS) deskSlide(p, tr("Force d'entrée"), tr('Doit dépasser la protection du canal pour ignorer ce qui le ferme'), now.entry[key] ?? ENTRY_POWER, [0, 100], '', (v) => { now.entry[key] = v; });
    if (mine() & R.BAN) deskNumber(p, tr("Durée maximale d'un bannissement"), tr('0 : sans limite, bannissement définitif compris'), perms.max_ban_hours, [0, 87600], tr('h'), tr('sans limite'), (v) => { perms.max_ban_hours = v; });
    deskNote(box, tr('Un rôle agit sur ceux dont la protection est plus basse que sa force. Avec une force de 50, un modérateur agit sur les membres (0) mais pas sur un autre modérateur (50).'));
    if (fine()) deskNote(box, tr('Un canal peut changer ces droits chez lui : clic droit sur le canal, « Régler le canal ».'));
  },
  staff(box) {
    if (!S.staff) return deskNote(box, tr('Chargement…'));
    const g = deskGroup(box), set = (identity, role) => send({ AssignIdentity: { identity, role } });
    for (const s of S.staff) {
      const pick = el('select'); pick.setAttribute('aria-label', tr`Rôle de ${s.person.name}`);
      for (const key of roleOrder()) {
        if (key !== s.role && !mayAssign(key)) continue;
        const o = el('option', '', roleName(key)); o.value = key; pick.append(o);
      }
      pick.value = s.role; pick.style.color = roleColor(s.role);
      pick.disabled = s.person.identity === S.identity || !mayAssign(s.role);
      pick.onchange = () => set(s.person.identity, +pick.value);
      deskRow(g, (personHere(s.person.identity) || {}).nickname || s.person.name, whereIs(s.person.identity), pick, { icon: 'shield', tint: roleColor(s.role) });
    }
    const first = roleOrder().reverse().find((k) => k && mayAssign(k));
    const others = deskPeople().filter((p) => personHere(p.identity) && !S.staff.some((s) => s.person.identity === p.identity));
    const b = deskButton(tr('Choisir…'), 'personAdd', (ev) => personMenu(ev, others, (p) => set(p.identity, first)));
    b.disabled = !first;
    deskRow(g, tr("Donner un rôle à quelqu'un"), tr('Il commence par le rôle juste au-dessus de membre, à changer ensuite ici'), b);
    deskNote(box, tr('Tous les autres ont le rôle de base. Le changement est immédiat.'));
  },
  bans(box) {
    if (!S.bans) return deskNote(box, tr('Chargement…'));
    if (!S.bans.length) return deskNote(box, tr("Personne n'est banni."));
    banRows(deskGroup(box), S.bans, (ban, index) => { if (bansFromChannels()) send({ LiftBan: ban }); else { send({ Unban: { index } }); send('ListBans'); } });
  },
  channels(box) {
    const g = deskGroup(box);
    for (const c of [...S.channels.values()].sort((a, b) => (a.parent || 0) - (b.parent || 0) || byPosition(a, b))) {
      const b = deskButton(tr('Régler…'), '', () => openChannelDesk(c, 'access'));
      b.disabled = !managesChannel(c.id);
      deskRow(g, c.name, accessSummary(c), b, { icon: textOnly(c.id) ? 'tag' : 'volume', tint: lockOf(c.id) ? 'var(--gold)' : '' });
    }
  },
};
// Les personnes bannies, avec de quoi lever chaque bannissement.
function banRows(g, bans, lift) {
  bans.forEach((b, i) => {
    const until = b.until ? tr`jusqu'au ${new Date(b.until * 1000).toLocaleString([], { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' })}` : tr('définitif');
    deskRow(g, b.nickname || b.ip || '?', tr`${td(b.reason) || tr('sans motif')}, par ${b.by} (${until})`, deskButton(tr('Lever'), '', () => lift(b, i)), { icon: 'block', tint: 'var(--red)' });
  });
}
// Image carrée, assez petite pour une barre de serveurs.
async function squareIcon(f) {
  let bmp;
  try { bmp = await createImageBitmap(f); } catch { throw new Error(tr("ce fichier n'est pas une image lisible")); }
  const side = Math.min(bmp.width, bmp.height), canvas = el('canvas');
  canvas.width = canvas.height = Math.min(256, side);
  canvas.getContext('2d').drawImage(bmp, (bmp.width - side) / 2, (bmp.height - side) / 2, side, side, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise((done) => canvas.toBlob(done, 'image/png'));
  return new File([blob], 'icone.png', { type: 'image/png' });
}
// Les rôles qui ignorent quelque chose dans un canal de cette protection.
function overriders(guard) {
  const names = [];
  for (const key of roleOrder()) {
    if (key === 2) continue;
    const what = [[R.NO_LOCK, tr('verrou')], [R.NO_PASSWORD, tr('mot de passe')], [R.NO_LIMIT, tr('limite de places')]].filter(([right]) => overrides(key, guard, right));
    if (what.length) names.push(`${roleName(key)} (${what.map((w) => w[1]).join(', ')})`);
  }
  return names.length ? tr`Passent outre ici : ${names.join(' ; ')}.` : tr('Aucun rôle ne passe outre ici, sauf les administrateurs.');
}
// Qui entre dans un canal, en une ligne.
function accessSummary(c) {
  const lock = lockOf(c.id), a = S.access.get(c.id), facts = [];
  if (isHidden(c.id)) facts.push(tr('Invisible pour les autres'));
  facts.push(!lock ? tr('Ouvert à tous') : lock.length ? tr`Privé : ${lock.map(roleName).join(', ')}` : tr('Privé, sur invitation'));
  if (c.has_password) facts.push(tr('mot de passe'));
  if (a && a.admins.length) facts.push(tr`administré par ${a.admins.map((p) => p.name).join(', ')}`);
  if (a && a.guests.length) facts.push(tr`${a.guests.length} invité${a.guests.length > 1 ? 's' : ''}`);
  if (a && a.rules.length) facts.push(tr('droits modifiés'));
  return facts.join(' · ');
}

// --- Réglages d'un canal -----------------------------------------------------------
function openChannelDesk(c, tab) {
  const extra = S.extras.get(c.id) || {};
  const room = {
    name: c.name, topic: c.topic || '', about: S.abouts.get(c.id) || '', password: null, limit: c.max_clients || 0,
    text_only: !!extra.text_only, banner: extra.banner ? { image: extra.banner.image, link: extra.banner.link } : null,
    rule: S.channelRules.get(c.id) || { channel: c.id, quiet: false, lock: null }, hidden: isHidden(c.id), whispers: !S.noWhispers || !S.noWhispers.has(c.id), guard: S.guards ? guardOf(c.id) : null,
    silence: { channel: c.id, text: silenceOf(c.id).text, voice: silenceOf(c.id).voice },
    open: S.openChannels.has(c.id), access: { ...(S.access.get(c.id) || NO_ACCESS), banned: [] }, // Les bannis ont leur propre liste, tenue par le serveur.
  };
  const d = {
    kind: 'channel', channel: c.id, title: c.name, tab: tab || 'general', direct: !!tab, role: 0, was: copyOf(room), now: copyOf(room), deleting: false, banning: null,
    sections: () => [
      [tr('Canal'), [
        ['general', textOnly(c.id) ? 'tag' : 'volume', tr('Général'), tr('Nom, sujet et description')],
        ...(fine() || manages() ? [['look', 'banner', tr('Bannière'), tr('Une image en haut de la discussion')]] : []),
        ...(S.social ? [['habits', 'tune', tr('Ambiance'), tr('Ce qui est permis à tous ici')]] : []),
      ]],
      [tr('Accès'), [
        ['access', 'lock', tr('Qui peut entrer'), tr('Ouvert à tous, ou réservé à certains')],
        ...(fine() ? [['rights', 'shield', tr('Droits des rôles'), tr('Ce que chaque rôle peut faire dans ce canal')], ['bosses', 'crown', tr('Administrateurs'), tr('Ils règlent ce canal, et seulement lui')]] : []),
      ]],
    ],
    opened() { if (bansFromChannels()) send({ ListChannelBans: { channel: c.id } }); },
    dirty: () => !same(d.now, d.was),
    ready: () => !!d.now.name.trim() && linkOk(d.now.banner),
    cancel() { d.now = copyOf(d.was); },
    save() { saveChannel(d); d.now.password = null; d.was = copyOf(d.now); d.title = d.now.name; toast(tr('Réglages du canal enregistrés.')); },
    page: (box, t) => CHANNEL_PAGES[t](box, d.now, d),
  };
  openDesk(d);
  d.opened();
}
function saveChannel({ channel, now, was }) {
  const base = (r) => [r.name, r.topic, r.password, r.limit];
  if (!same(base(now), base(was))) {
    send({ EditChannel: { channel, name: now.name.trim(), topic: now.topic.trim(), password: now.password || null, keep_password: now.password === null, max_clients: now.limit || null } });
  }
  if (now.about !== was.about) send({ SetChannelAbout: { channel, about: now.about.trim() } });
  // Les invités avant le verrou : personne ne reste dehors entre les deux.
  if (!same(now.access, was.access)) send({ SetChannelAccess: { channel, access: now.access } });
  if (!same(now.rule, was.rule)) send({ SetChannelRule: now.rule });
  // Rouvert à tous, il n'est déjà plus privé.
  if (now.hidden !== was.hidden && now.rule.lock) send({ HideChannel: { channel, hidden: now.hidden } });
  if (now.guard !== was.guard) send({ SetChannelGuard: { channel, guard: now.guard } });
  if (now.whispers !== was.whispers) send({ SetChannelWhispers: { channel, allowed: now.whispers } });
  if (!same(now.silence, was.silence)) send({ SetChannelSilence: now.silence });
  if (now.open !== was.open) send({ SetOpenListen: { channel, open: now.open } });
  if (now.text_only !== was.text_only || !same(now.banner, was.banner)) send({ SetChannelExtra: { channel, text_only: now.text_only, banner: sentBanner(now.banner) } });
}
const CHANNEL_PAGES = {
  general(box, now, d) {
    deskText(box, tr('Nom'), '', now.name, 40, 1, '', (v) => { now.name = v; });
    deskText(box, tr('Sujet'), '', now.topic, 200, 1, tr('Une phrase, affichée au survol du canal'), (v) => { now.topic = v; });
    if (S.social) deskText(box, tr('Description'), tr('Affichée dans le panneau « i », à droite de la discussion.'), now.about, 10000, 5, '', (v) => { now.about = v; });
    const c = S.channels.get(d.channel) || {}, g = deskGroup(box);
    if (!now.text_only) deskNumber(g, tr('Nombre de places'), '', now.limit, [0, 9999], '', tr('illimité'), (v) => { now.limit = v; });
    if (c.permanent && manages()) deskToggle(g, tr('Canal textuel'), tr("On y écrit sans y entrer. Les personnes présentes sont ramenées dans le canal d'accueil."), now.text_only, (on) => { now.text_only = on; }, { redraw: true });
    if (manages() || !c.permanent) {
      deskRow(g, tr('Supprimer ce canal'), tr("Avec sa discussion. C'est définitif."), deskButton(d.deleting ? tr('Confirmer la suppression') : tr('Supprimer…'), 'delete', () => {
        if (d.deleting) { send({ DeleteChannel: { channel: d.channel } }); d.close(); } else { d.deleting = true; drawDesk(true); }
      }, 'danger'));
    }
    if (!g.childElementCount) g.remove();
  },
  look(box, now) {
    const g = deskGroup(box), inside = el('div', 'desk-media column');
    bannerEditor(inside, now.banner, (v) => { now.banner = v; deskFoot(); });
    g.append(inside);
    deskNote(box, tr('Une image de présentation, affichée en haut de la discussion et dans le panneau « i ».'));
  },
  habits(box, now) {
    const g = deskGroup(box);
    deskToggle(g, tr('Ne pas déranger'), S.noWhispers ? tr('Impossible de poker les personnes de ce canal ou de leur chuchoter, sauf entre elles') : tr('Impossible de poker les personnes de ce canal, sauf entre elles'), now.rule.quiet, (on) => { now.rule.quiet = on; }, { redraw: true });
    // « Ne pas déranger » les refuse déjà.
    if (S.noWhispers && !now.text_only && !now.rule.quiet) deskToggle(g, tr('Chuchotements'), tr("Depuis un autre canal, on peut chuchoter aux personnes de celui-ci, même s'il est privé. Celui qui chuchote n'apprend pas si elles sont là."), now.whispers, (on) => { now.whispers = on; });
    deskToggle(g, tr('Messages interdits'), TEXT_OFF_TIP, now.silence.text, (on) => { now.silence.text = on; });
    if (now.text_only) return;
    deskToggle(g, tr('Voix interdite'), tr("Personne n'est entendu dans ce canal. Le son des partages d'écran et les chuchotements passent."), now.silence.voice, (on) => { now.silence.voice = on; });
    deskToggle(g, tr('Écoute ouverte'), tr('Tout le monde peut écouter ce canal depuis un autre canal, sans le rejoindre (pratique pendant un stream).'), now.open, (on) => { now.open = on; });
  },
  access(box, now, d) {
    const home = isHome(d.channel), lock = now.rule.lock;
    if (home) deskNote(box, tr("C'est le canal d'accueil : tout le monde y arrive en se connectant, il reste donc ouvert."));
    else if (S.social) {
      const kinds = el('div', 'choices');
      for (const [closed, glyph, title, sub] of [[false, 'global', tr('Ouvert'), tr('Tout le monde peut entrer')], [true, 'locked', tr('Privé'), tr('Seulement qui tu choisis')]]) {
        const b = el('button', 'choice' + (closed === !!lock ? ' on' : '')), t = el('span', 'clip'); b.type = 'button';
        t.append(el('div', 'strong', title), el('div', 'muted small', sub));
        b.append(icon(glyph, 24), t);
        b.onclick = () => {
          if (closed === !!lock) return;
          now.rule.lock = closed ? [] : null; now.hidden = closed && !!S.hidden;
          // Ceux qui y sont déjà restent, sauf si on les retire.
          if (!closed) now.access.guests = copyOf(d.was.access.guests);
          else if (fine()) for (const u of S.clients.values()) if (u.channel === d.channel && u.id !== S.me && !inList([...now.access.admins, ...now.access.guests], u.identity)) now.access.guests.push({ identity: u.identity, name: u.nickname });
          drawDesk(true);
        };
        kinds.append(b);
      }
      box.append(kinds);
    }
    if (lock && S.hidden) deskToggle(deskGroup(box), tr('Invisible pour les autres'), tr("Ils ne voient ni le canal, ni ceux qui y sont, qui leur semblent déconnectés. Ceux qui n'y ont pas droit en sortent."), now.hidden, (on) => { now.hidden = on; }, { redraw: true });
    if (lock) {
      const g = deskGroup(box, tr('Rôles qui entrent'));
      for (const key of roleOrder()) {
        const admin = key === 2;
        deskToggle(g, roleName(key), admin ? tr('Entre toujours') : '', admin || lock.includes(key), (on) => {
          now.rule.lock = now.rule.lock.filter((k) => k !== key).concat(on ? [key] : []).sort((a, b) => a - b);
        }, { off: admin, icon: 'shield', tint: roleColor(key) });
      }
      if (!now.hidden) deskNote(box, tr('Les personnes déjà dans le canal y restent.'));
    }
    if (fine() && !home) {
      box.append(el('h3', '', tr('Personnes invitées')));
      deskPersons(box, now.access.guests, tr('Inviter'), tr('Une personne invitée entre toujours, quel que soit son rôle, sans mot de passe'));
    }
    const c = S.channels.get(d.channel) || {}, g = deskGroup(box, tr('Mot de passe'));
    if (now.password !== null) {
      const input = el('input'); input.type = 'password'; input.autocomplete = 'new-password'; input.value = now.password; input.setAttribute('aria-label', tr('Nouveau mot de passe'));
      input.oninput = () => { now.password = input.value; deskFoot(); };
      deskRow(g, tr('Nouveau mot de passe'), tr('Laisse vide pour ne plus en demander'), input, { wide: true });
    } else {
      deskRow(g, c.has_password ? tr('Ce canal est protégé') : tr('Aucun mot de passe'), tr('Demandé une fois à chaque personne qui entre'),
        deskButton(c.has_password ? tr('Changer ou retirer') : tr('En mettre un'), '', () => { now.password = ''; drawDesk(true); }));
    }
    if (now.guard !== null) {
      const p = deskGroup(box, tr('Force et protection')), note = el('div', 'muted small desk-note', overriders(now.guard));
      deskSlide(p, tr('Protection du canal'), tr("Force d'entrée à dépasser pour ignorer le verrou, le mot de passe ou la limite"), now.guard, [0, 100], '', (v) => { now.guard = v; note.textContent = overriders(v); });
      box.append(note);
    }
    if (bansFromChannels() && !home) {
      const bans = S.channelBans.get(d.channel) || [], b = deskGroup(box, tr('Personnes bannies de ce canal'));
      banRows(b, bans, (ban) => send({ UnbanFromChannel: { channel: d.channel, identity: ban.identity } }));
      const free = deskPeople().filter((p) => p.identity !== S.identity && !S.botIds.has(p.identity) && !bans.some((x) => x.identity === p.identity));
      const p = d.banning;
      if (!p) {
        deskRow(b, bans.length ? tr("Bannir quelqu'un d'autre") : tr("Personne pour l'instant"), bans.length ? '' : tr("Une personne bannie n'entre pas, même invitée"),
          deskButton(tr('Bannir…'), 'block', (ev) => personMenu(ev, free, (chosen) => { d.banning = chosen; drawDesk(true); })));
      } else {
        // Ici plutôt que dans une boîte, qui fermerait les réglages en cours.
        const form = el('div', 'desk-media column'), time = banTime(), reason = el('input'), l = el('label', '', tr('Motif')), end = el('div', 'row ending');
        reason.maxLength = 200; l.append(emojiField(reason));
        const done = () => { d.banning = null; drawDesk(true); };
        end.append(deskButton(tr('Annuler'), '', done), deskButton(tr`Bannir ${p.name}`, 'block', () => { send({ BanFromChannel: { channel: d.channel, person: p, reason: reason.value, seconds: time.seconds() } }); done(); }, 'danger'));
        form.append(el('b', '', tr`Bannir ${p.name} de « ${channelName(d.channel)} »`), l, time.row, end);
        b.append(form);
      }
    }
  },
  rights(box, now, d) {
    const order = roleOrder().filter((k) => k !== 2);
    if (!order.includes(d.role)) d.role = 0;
    roleChips(box, order.map((k) => [k, roleName(k), roleColor(k)]), d.role, (k) => { d.role = k; });
    deskNote(box, tr('« Comme ailleurs » suit les droits du rôle sur le serveur.'));
    const usual = rightsOf(d.role), rule = () => now.access.rules.find((r) => r.role === d.role) || { role: d.role, allow: 0, deny: 0 };
    for (const [title, list] of RIGHTS) {
      const shown = list.filter(([bit]) => bit & IN_CHANNEL);
      if (!shown.length) continue;
      const g = deskGroup(box, title);
      for (const [bit, label] of shown) {
        const r = rule(), state = r.allow & bit ? 1 : r.deny & bit ? -1 : 0;
        deskPick(g, label, usual & bit ? tr('Ailleurs : permis') : tr('Ailleurs : refusé'), [[-1, tr('Refuser')], [0, tr('Comme ailleurs')], [1, tr('Permettre')]], state, (v) => {
          const old = rule(), next = { role: d.role, allow: (old.allow & ~bit) | (v === 1 ? bit : 0), deny: (old.deny & ~bit) | (v === -1 ? bit : 0) };
          now.access.rules = now.access.rules.filter((x) => x.role !== d.role).concat(next.allow | next.deny ? [next] : []).sort((a, b) => a.role - b.role);
        });
      }
    }
  },
  bosses(box, now) {
    deskNote(box, tr("Un administrateur de canal change son nom, choisit qui entre, exclut des personnes, épingle et supprime les messages. Il n'a pas besoin d'un rôle sur le serveur, et n'a aucun droit ailleurs."));
    deskPersons(box, now.access.admins, tr("Nommer quelqu'un"), tr('Seuls les rôles qui gèrent les canaux le règlent'));
  },
};

// --- Mes réglages : tout s'applique aussitôt -----------------------------------------
const PREF_SECTIONS = () => [
  [tr('Compte'), [['profile', 'person', tr('Mon profil'), tr("Ta flamme et ton texte, vus d'un clic sur ton nom")]]],
  [tr('Voix et écran'), [
    ['voice', 'mic', tr('Voix et micro'), tr("Comment on t'entend et comment tu entends")],
    ...(canShare() ? [['share', 'screen', tr("Partage d'écran"), tr('La qualité de ce que tu partages')]] : []),
  ]],
  [tr('Application'), [
    ['look', 'palette', tr('Apparence'), tr('Les couleurs et la langue')],
    ['sounds', 'volume', tr('Sons et alertes'), tr("Ce qui s'entend et ce qui s'affiche")],
    ['pokes', 'poke', tr('Pokes'), tr('Qui peut te déranger, et comment')],
    ...(phone() ? [] : [['keys', 'key', tr('Raccourcis'), tr('Quand cette page est au premier plan')]]),
    ['report', 'info', tr('Signaler un problème'), tr('Un rapport à relire, puis à transmettre toi-même')],
  ]],
];
// D'autres mots qui trouvent un réglage, en plus de son nom.
const PREF_WORDS = Object.fromEntries([
  [tr('Pseudo'), 'nom changer name nickname'],
  [tr('Couleur de ta flamme'), 'avatar apparence tenue chapeau lunettes barbe yeux tatouage maquillage outfit hat glasses beard tattoo makeup'],
  [tr('À propos de moi'), 'texte présentation bio description'],
  [tr('Ma chaîne Twitch'), 'stream direct live'],
  [tr("Mon micro s'ouvre"), 'activation vocale touche appuyer pour parler ptt push to talk voice'],
  [tr('Activation vocale'), 'sensibilité sensitivity gate'],
  [tr('Seuil de déclenchement'), 'sensibilité threshold sensitivity'],
  [tr('Touche pour parler'), 'ptt push to talk raccourci shortcut'],
  [tr('Micro utilisé'), 'entrée périphérique casque input device headset microphone'],
  [tr('Volume de mon micro'), 'gain amplifier fort boost loud'],
  [tr('Test et réglage du micro'), 'tester calibrer calibrate'],
  [tr('Éliminer le bruit de fond'), 'suppression réduction denoise noise suppression'],
  [tr("Annuler l'écho"), 'retour cancellation'],
  [tr('Graves'), 'égaliseur basses equalizer'],
  [tr('Aigus'), 'égaliseur equalizer'],
  [tr('Baisser les autres quand je parle'), 'atténuation ducking'],
  [tr('Vérifier le son'), 'tester test sortie haut-parleurs speakers'],
  [tr('Même volume pour tout le monde'), 'égaliser normaliser normalize level'],
  [tr('Résolution'), 'qualité 720p 1080p 1440p quality'],
  [tr('Images par seconde'), 'fps fluide qualité ips smooth quality'],
  [tr("Étirer l'image"), '4/3 bandes noires stretched black bars'],
  [tr('Accepter les chuchotements'), 'stream chuchoter whisper partage'],
  [tr('Thème'), 'sombre clair couleurs mode nuit dark light colors'],
  [tr('Masquer la scène du lobby'), 'cacher hide'],
  [tr('Lieu, seulement chez toi'), 'lobby décor scène fond background scenery'],
  [tr('Jour et nuit'), 'lumière heure light'],
  [tr('Réduire les animations'), 'calme mouvements performances motion'],
  [tr('Flammes en 3D dans le lobby'), 'carte graphique performances gpu graphics'],
  [tr("Langue de l'interface"), 'français anglais english french'],
  [tr('Style des sons'), 'sonnerie choisir changer ringtone tone pack'],
  [tr('Activer les sons'), 'jeux bruitages games couper notifications muet mute'],
  [tr("Alertes à l'écran"), 'notifications bulles popup bubbles'],
  [tr('Accepter les pokes'), 'désactiver refuser disable'],
  [tr('Pokes par minute, au plus'), 'limite flood spam limit'],
  [tr("Lire à voix haute le message d'un poke"), 'synthèse vocale tts speech'],
  [tr('Répondre à qui vient de me chuchoter'), 'touche raccourci whisper key'],
]);
function openSettings(tab) {
  const known = typeof tab === 'string' ? tab : '';
  const mine = () => ({ about: S.profile.about, twitch: store.get('twitch', null) || '' });
  const d = {
    kind: 'prefs', title: tr('Réglages'), tab: known || 'profile', direct: !!known, sections: PREF_SECTIONS, words: PREF_WORDS, found: [], was: mine(), now: mine(),
    opened() {},
    dirty: () => !same(d.now, d.was), ready: () => true, cancel() { d.now = { ...d.was }; },
    save() {
      const { twitch, ...profile } = d.now, channel = twitchChannel(twitch);
      if (twitch.trim() && !channel) { toast(tr("Ce n'est pas le nom d'une chaîne Twitch."), { error: true }); return; }
      if (twitch !== d.was.twitch) { store.set('twitch', channel); sendTwitch(); }
      S.profile = { ...S.profile, set: true, ...profile, about: profile.about.trim() }; store.set('profile', S.profile); sendProfile(); d.was = mine(); d.now = mine(); toast(tr('Profil enregistré.'), toSettings('profile'));
    },
    page: (box, t) => PREF_PAGES[t](box, d),
  };
  openDesk(d);
}
const setPref = (key, value) => { S.settings[key] = value; store.set('settings', S.settings); if (key === 'calm') tellCalm(); };
// Toutes les notifications, rangées comme on les cherche (`notices` dans l'application).
const NOTICES = [
  [tr('Dans mon canal'), [['join', tr("Quelqu'un arrive")], ['leave', tr("Quelqu'un s'en va")], ['share', tr("Partage d'écran")], ['shareend', tr("Fin d'un partage d'écran")], ['live', tr('Direct sur Twitch')]]],
  [tr('Amis'), [['request', tr("Demande d'ami")], ['accepted', tr("Demande d'ami acceptée")]]],
  [tr('Messages et pokes'), [['message', tr('Nouveau message')], ['private', tr('Message privé')], ['mention', tr('On me mentionne')], ['whisper', tr('On me chuchote')], ['whisperfailed', tr('Chuchotement impossible')], ['poke', 'Poke']]],
  [tr('Jeux'), [['gamenew', tr('On propose une partie')], ['gameturn', tr('À moi de jouer')], ['gamedraw', tr('À moi de dessiner')], ['gamefound', tr('Mot trouvé')], ['gameover', tr('Fin de la partie')]]],
  [tr('Mon micro et mon son'), [['mute', tr('Micro coupé')], ['unmute', tr('Micro ouvert')], ['deafen', tr('Son coupé')], ['undeafen', tr('Son remis')], ['micblocked', tr('Un modérateur bloque mon micro')], ['micfreed', tr('Un modérateur débloque mon micro')]]],
  [tr('Ma connexion'), [['connect', tr('Connexion')], ['disconnect', tr('Déconnexion')], ['moved', tr('Changement de canal')], ['lost', tr('Connexion perdue')], ['back', tr('Connexion rétablie')], ['kicked', tr('Expulsion')], ['error', tr('Erreur')]]],
];
let voicesOpen = false, alertsOpen = false; // les listes dépliées, d'un affichage à l'autre
const setNotices = (ways) => setPref('notices', { ...S.settings.notices, ...ways });
async function hearNotice(kind) { await startAudio(); await (noticeWay(kind) === 'voice' ? loadVoice() : loadSounds(soundSet(kind))); beep(kind, true); }
// La liste des ensembles de sons. `now` : vide quand il y en a plusieurs.
function soundPick(label, now, fn) {
  const pick = el('select'); pick.setAttribute('aria-label', label);
  for (const [id, name] of now ? SOUND_SETS : [['', tr('Mélangé')], ...SOUND_SETS]) { const o = el('option', '', name); o.value = id; pick.append(o); }
  pick.value = now;
  pick.onchange = () => { if (pick.value) fn(pick.value); };
  return pick;
}
// Mon apparence : s'applique aussitôt, et part une fois le choix posé.
let lookTimer = 0;
function lookPage(box, nick) {
  const g = deskGroup(box, tr('Mon apparence')), look = S.look;
  const changed = () => {
    look.set = true;
    store.set('look', look);
    clearTimeout(lookTimer);
    lookTimer = setTimeout(sendLook, 500);
  };
  // Une des cinq couleurs de flamme, ou une autre.
  const me = S.clients.get(S.me) || {}, mine = badgeColor(nick, look), chips = el('div', 'flames');
  for (const color of FLAMES) {
    const b = el('button', mine === color ? 'on' : ''); b.type = 'button'; b.style.background = color; b.setAttribute('aria-label', color); b.setAttribute('aria-pressed', mine === color);
    b.onclick = () => { look.badge = look.name = parseInt(color.slice(1), 16); changed(); drawDesk(true); };
    chips.append(b);
  }
  // La sienne, au bout des cinq autres, puis de quoi la choisir.
  const own = el('label', 'own'), more = el('label', 'more', tr('Couleur personnalisée')), input = el('input');
  own.hidden = FLAMES.includes(mine); own.style.background = mine; own.title = tr('Couleur personnalisée');
  input.type = 'color'; input.id = own.htmlFor = 'flame-color'; input.value = flameColor(look) != null ? hex(flameColor(look)) : mine; input.setAttribute('aria-label', tr('Couleur personnalisée'));
  input.oninput = () => { look.badge = look.name = parseInt(input.value.slice(1), 16); own.style.background = badgeColor(nick, look); own.hidden = false; for (const b of chips.querySelectorAll('.on')) b.classList.remove('on'); changed(); };
  input.onchange = () => drawDesk(true);
  more.append(input); chips.append(own, more);
  deskRow(g, tr('Couleur de ta flamme'), tr('Celle de ton pseudo aussi'), chips, { wide: true });
  if (S.shapes) wardrobePage(g, me, nick, mine);
  if (!S.looks) deskNote(box, tr("Ce serveur ne montre pas encore les apparences : il faut qu'il passe à la 0.19."));
}
// L'atelier : ma flamme en grand, puis une page par partie, comme dans `look.rs`.
const WARDROBE_PAGES = [['tout', 'Tout'], ['packs', 'Packs'], ['meches', 'Mèches'], ['matiere', 'Matière'], ['yeux', 'Yeux'], ['bouche', 'Bouche'], ['lunettes', 'Lunettes'], ['tete', 'Chapeau'], ['maquillage', 'Maquillage'], ['tatouage', 'Tatouage'], ['barbe', 'Barbe'], ['parure', 'Parure'], ['outil', 'Outil']];
const NOTHING = { meches: 'Naturel', matiere: 'Unie' };
// Une fois les Sparks allumés, seulement ce que j'ai le droit de porter.
const offered = (slot, item) => !WARDROBE.retires[slot]?.includes(item) && WARDROBE.niveaux[slot][item - 1] <= WARDROBE.niveau_max && mayWear(S.clients.get(S.me)?.identity, slot, item);
function placed(skin, at, item) {
  const next = Array.from({ length: Math.max(skin.length, SLOTS.length, at + 1) }, (_, i) => skin[i] || 0);
  next[at] = item;
  return trimmed(next);
}
const wearing = (skin, slot, item) => placed(skin, SLOTS.indexOf(slot), item);
// Les parures et les outils se portent à deux : ce que `skin` en porte, dans l'ordre.
const DOUBLE = ['parure', 'outil'];
const wornOf = (skin, slot) => [skin[SLOTS.indexOf(slot)], skin[SECOND[slot]]].filter(Boolean);
const wearingAll = (skin, slot, items) => placed(wearing(skin, slot, items[0] || 0), SECOND[slot], items[1] || 0);
const takingOff = (skin, slot, item) => wearingAll(skin, slot, wornOf(skin, slot).filter((n) => n !== item));
// Met cet objet avec ce qui va avec lui. Un troisième prend la place du dernier.
function puttingOn(skin, slot, item) {
  if (!DOUBLE.includes(slot)) return wearing(skin, slot, item);
  const worn = wornOf(skin, slot);
  return worn.includes(item) ? skin : wearingAll(skin, slot, [...worn.filter((n) => pairs(slot, n, item)).slice(0, 1), item]);
}
// Ce que l'atelier dit de ces deux familles.
const DOUBLES = {
  parure: { note: "Tu peux porter deux parures si elles vont à des endroits différents : des ailes et un collier, par exemple. Celles rangées sous « À porter seules », tout en bas, n'en acceptent pas d'autre.", alone: 'À porter seules', only: 'Se porte seule', free: 'Une parure de plus' },
  outil: { note: "Tu peux tenir deux outils, un dans chaque main. Ceux rangés sous « À porter seuls », tout en bas, prennent les deux mains.", alone: 'À porter seuls', only: 'Se porte seul', free: 'Un outil de plus' },
};
// `skin` habillée par un pack : il laisse mes mèches, la couleur de ma barbe, et mes
// yeux et ma bouche s'il n'en a pas.
const wearingPack = (skin, pack) => withBeardColor(['yeux', 'bouche', 'meches', 'coupe'].reduce((worn, slot) => {
  const at = SLOTS.indexOf(slot);
  return wearing(worn, slot, worn[at] || skin[at] || 0);
}, pack.skin), beardColor(skin));
// Un visage d'avant se compose d'yeux, d'une bouche et parfois de joues roses :
// `form`, la même, avec ses éléments séparés. Rend la silhouette et la tenue.
function separated(form, choice, skin) {
  const [eyes, mouth, cheeks] = WARDROBE.visages[form.face - 1], at = (slot) => skin[SLOTS.indexOf(slot)] || 0;
  let next = wearing(wearing(skin, 'yeux', at('yeux') || eyes), 'bouche', at('bouche') || mouth);
  if (cheeks && !at('parure')) next = wearing(next, 'parure', cheeks);
  return [joinShape(splitShape(choice)[0], 1), next];
}
// La page ouverte, ce qu'on y cherche, et la rareté à montrer (`null` : toutes).
let wardrobeAt = 'packs', wardrobeQuery = '', wardrobeRarity = null, chosenAt = -9;
// Le tatouage se choisit pour le visage ou pour le dos ; ma flamme se retourne alors, de
// `myTurn` ; on peut aussi la tourner à la main.
let tattooBack = false;
const myTurn = { at: 0, goal: 0, back: false, seen: 0 };
// Une flamme vivante, tant que son dessin est à l'écran. `talks` dit si elle parle.
// `turn` dit de combien elle est tournée ; `lone` la montre en volume ; `fit` la rapetisse, sans bouger le haut de son cadre.
function livingFlame(key, look, color, skin, talks, { fit = 1, turn = () => 0, lone = false } = {}) {
  const canvas = el('canvas'), form = flameForm(key, look, skin), g = canvas.getContext('2d'), gum = newGum();
  let seen = 0;
  canvas.setAttribute('aria-hidden', 'true');
  const draw = () => {
    if (!canvas.isConnected) return;
    // Réglages fermés : elle attend.
    if (!canvas.clientWidth) { requestAnimationFrame(draw); return; }
    const wide = canvas.clientWidth, dots = Math.min(2, devicePixelRatio || 1), calm = still(), t = calm ? 0 : performance.now() / 1000, mood = !calm && talks(t) ? 'talking' : 'calm';
    if (canvas.width !== Math.round(wide * dots)) canvas.width = canvas.height = Math.round(wide * dots);
    g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, canvas.width, canvas.height); g.scale(dots, dots);
    chewGum(gum, mood === 'talking', clamp(t - seen, 0, 0.1)); seen = t;
    // Le même cadre que `flameSvg`, avec de la place autour pour ce qui dépasse.
    const x = wide / 2, y = wide * (0.192 + 0.648 * fit), size = wide * 0.72 * fit, f = { form, now: { t, life: 1, level: mood === 'talking' ? 0.6 : 0, pose: POSES[mood], gum: calm ? undefined : gum }, mood, color, gaze: {}, ...startleTurn({ spin: turn() }) };
    if (lone) paintLone(g, x, y, size, f, dots); else paintFlame(g, x, y, size, f);
    if (!calm || lone) requestAnimationFrame(draw);
  };
  requestAnimationFrame(draw);
  return canvas;
}
// Les couleurs d'une barbe : la sienne, celles proposées, puis n'importe laquelle.
function beardColors(g, skin, choose) {
  const now = beardColor(skin), known = WARDROBE.poils.some(([, color]) => color === now), chips = el('div', 'flames');
  const natural = deskButton(tr("D'origine"), '', () => choose(withBeardColor(skin, ''))); natural.className = 'natural' + (now ? '' : ' on'); natural.setAttribute('aria-pressed', !now);
  chips.append(natural);
  for (const [name, color] of WARDROBE.poils) {
    const b = el('button', now === color ? 'on' : ''); b.type = 'button'; b.style.background = color; b.title = tr(name); b.setAttribute('aria-label', tr(name)); b.setAttribute('aria-pressed', now === color);
    b.onclick = () => choose(withBeardColor(skin, color));
    chips.append(b);
  }
  const own = el('label', 'own'), more = el('label', 'more', tr('Couleur personnalisée')), input = el('input');
  own.hidden = !now || known; own.style.background = now; own.title = tr('Couleur personnalisée');
  input.type = 'color'; input.id = own.htmlFor = 'beard-color'; input.value = now || WARDROBE.poils[1][1]; input.setAttribute('aria-label', tr('Couleur personnalisée'));
  input.onchange = () => choose(withBeardColor(skin, input.value));
  more.append(input); chips.append(own, more);
  deskRow(g, tr('Couleur de la barbe'), tr('Toutes les couleurs sont gratuites'), chips, { wide: true }).classList.add('beard');
}
function wardrobePage(g, me, nick, color) {
  const key = me.identity || nick, choice = store.get('shape', null) ?? shapeOf(me.identity), [shape, face] = splitShape(choice), form = flameForm(me.identity || '', choice);
  const known = skinFor(me.identity), skin = S.wardrobe ? store.get('skin', null) ?? (known ? known.split(',').map(Number) : []) : [];
  const choose = (next, dress = skin) => {
    chosenAt = performance.now() / 1000;
    if (next !== choice) { store.set('shape', next); sendShape(); }
    if (S.wardrobe && String(dress) !== String(skin)) { store.set('skin', dress); sendSkin(); }
    drawDesk(true);
  };
  const top = el('div', 'atelier'), big = el('div', 'big'), side = el('div', 'side');
  // Elle vit toujours ; elle parle un moment après un choix, ou survolée.
  const mine = livingFlame(key, choice, color, skin, (t) => t - chosenAt < 3 || big.matches(':hover'), { lone: true, turn: () => {
    const now = performance.now(), back = tattooBack && wardrobeAt === 'tatouage' && !wardrobeQuery;
    // Elle revient de face quand on rouvre la page.
    if (now - myTurn.seen > 1000) Object.assign(myTurn, { at: 0, goal: 0, back: false });
    if (back !== myTurn.back) { myTurn.back = back; turnTo(myTurn, back); }
    turnStep(myTurn, (now - myTurn.seen) / 1000); myTurn.seen = now;
    return myTurn.at;
  } });
  turnByHand(mine, myTurn, () => mine.clientWidth * 0.72 * 180 / 400);
  big.tabIndex = 0; big.title = tr('Clique ou glisse pour la faire tourner'); big.setAttribute('role', 'button'); big.setAttribute('aria-label', big.title);
  big.onkeydown = (e) => { const way = { ArrowLeft: -1, ArrowRight: 1, Enter: 1, ' ': 1 }[e.key]; if (way) { e.preventDefault(); e.stopPropagation(); turnHalf(myTurn, way); } };
  big.append(mine);
  if (S.wardrobe) {
    side.append(deskButton(tr('Au hasard'), '', () => {
      const one = (n) => 1 + Math.floor(Math.random() * n);
      let dress = [];
      // Trois objets portés en moyenne : au-delà, la flamme disparaît dessous.
      for (const slot of SLOTS.filter(Boolean)) { const item = one(WARDROBE.niveaux[slot].length); if (offered(slot, item) && Math.random() < 0.375) dress = wearing(dress, slot, item); }
      // De temps en temps, un second objet.
      for (const slot of Object.keys(SECOND)) { const item = one(WARDROBE.niveaux[slot].length), first = dress[SLOTS.indexOf(slot)]; if (first && offered(slot, item) && pairs(slot, first, item) && Math.random() < 0.3) dress = placed(dress, SECOND[slot], item); }
      if (dress[SLOTS.indexOf('barbe')] && Math.random() < 0.5) dress = withBeardColor(dress, WARDROBE.poils[one(WARDROBE.poils.length) - 1][1]);
      choose(joinShape(one(HAIRS.length - 1), one(FACES.length)), dress);
    }));
    const cut = wearing([], 'coupe', skin[SLOTS.indexOf('coupe')] || 0);
    if (String(skin) !== String(cut)) side.append(deskButton(tr('Tout enlever'), '', () => choose(choice, cut)));
  }
  top.append(big, side); g.append(top);
  const pages = WARDROBE_PAGES.filter(([id]) => id === 'meches' || S.wardrobe), tabs = el('div', 'atelier-tabs'), finds = el('div', 'atelier-finds'), ranks = el('select'), stock = el('div');
  if (!pages.some(([id]) => id === wardrobeAt)) wardrobeAt = pages[0][0];
  // Chercher ne redessine que les objets : le champ garde le curseur.
  const search = searchBox(finds, tr('Chercher un objet'), () => { wardrobeQuery = search.value; fill(); });
  search.value = wardrobeQuery;
  // Échap vide d'abord la recherche ; la fenêtre se ferme au suivant.
  search.onkeydown = (e) => { if (e.key === 'Escape' && search.value) { e.preventDefault(); e.stopPropagation(); search.value = wardrobeQuery = ''; fill(); } };
  for (const [id, name] of pages) {
    const b = el('button', '', tr(name)); b.type = 'button'; b.dataset.page = id;
    // Ouvrir une famille quitte la recherche.
    b.onclick = () => { wardrobeAt = id; search.value = wardrobeQuery = ''; fill(); };
    tabs.append(b);
  }
  // Un menu, pour ne pas confondre les raretés avec les familles.
  ranks.setAttribute('aria-label', tr('Rareté'));
  // Ici, on ne voit que ce qu'on peut porter : pas de rareté sans objet à montrer.
  const levels = new Set(SLOTS.filter((slot) => slot && slot !== 'meches' && slot !== 'coupe').flatMap((slot) => WARDROBE.niveaux[slot].filter((_, i) => offered(slot, i + 1))));
  if (!levels.has(wardrobeRarity)) wardrobeRarity = null;
  ranks.append(new Option(tr('Toutes les raretés'), ''));
  ranks.options[0].style.setProperty('--rare', 'var(--strong)');
  WARDROBE.raretes.forEach(([name, ink], level) => {
    if (!levels.has(level)) return;
    const option = new Option(tr(name), level); option.style.setProperty('--rare', ink); ranks.append(option);
  });
  ranks.onchange = () => { wardrobeRarity = ranks.value === '' ? null : +ranks.value; fill(); };
  if (levels.size > 1) finds.append(ranks);
  g.append(finds, tabs, stock);
  let list, wanted = [], everywhere = false, rarity = null, family = '', titled = false;
  // Un objet se trouve par son nom, sa famille ou sa rareté.
  const kept = (name, level) => (rarity === null || rarity === level) && allWithin(wanted, searchWords([name, family, WARDROBE.raretes[level]?.[0] || ''].map((text) => text && tr(text)).join(' ')));
  const shelf = (title) => { if (title) stock.append(el('h4', 'shelf', tr(title))); stock.append(list = el('div', 'shapes')); };
  const tile = (name, on, look, dress, pick, level, back = false) => {
    if (!kept(name, level)) return;
    // Quand on montre toutes les familles, chacune a son titre.
    if (everywhere && !titled) { titled = true; shelf(family); }
    const b = el('button', on ? 'on' : ''), label = el('span', '', tr(name)); b.type = 'button'; b.title = tr(name); b.setAttribute('aria-pressed', on);
    // Une cravate ou un costume dépasse du pied : plus petite, elle laisse voir l'objet au-dessus de son nom.
    const low = 400 * hangOf(skinOf(dress));
    if (on || back) b.append(livingFlame(key, look, color, dress, () => b.matches(':hover'), { fit: 1 / (1 + low / 360), turn: () => +back * Math.PI }));
    else { b.innerHTML = flameSvg(key, look, color, 'calm', dress); b.firstChild.setAttribute('viewBox', `${20 - low / 2} 4 ${360 + low} ${360 + low}`); }
    b.append(label); b.onclick = pick; list.append(b);
    if (level === undefined) return;
    list.classList.add('ranked');
    const [rare, ink] = WARDROBE.raretes[level], small = el('small', '', tr(rare)); small.style.setProperty('--rare', ink); b.append(small); b.title += ', ' + tr(rare);
  };
  const slotPage = (slot) => {
    // Un visage d'avant se défait en éléments séparés dès qu'on en touche un.
    const part = ['yeux', 'bouche', 'parure'].includes(slot), [base, own] = part ? separated(form, choice, skin) : [choice, skin], open = !everywhere;
    // Du plus commun au plus rare. Le nombre de mèches n'a pas de rareté.
    const levels = WARDROBE.niveaux[slot], plain = slot === 'meches', items = slotNames(slot).map((name, i) => [name, i + 1, levels[i]]).filter(([, n]) => offered(slot, n)).sort((a, b) => a[2] - b[2]);
    if (DOUBLE.includes(slot)) {
      // Un clic met l'objet, un autre l'enlève.
      const worn = wornOf(own, slot), put = ([name, n, level]) => { const on = worn.includes(n), dress = puttingOn(own, slot, n); tile(name, on, base, dress, () => choose(base, on ? takingOff(own, slot, n) : dress), level); };
      if (!open) { items.forEach(put); return; }
      wornRow(slot, worn, (n) => choose(base, takingOff(own, slot, n)));
      [...WARDROBE.endroits[slot], DOUBLES[slot].alone].forEach((where, i, all) => {
        const here = items.filter(([name, n, level]) => spotOf(slot, n) === (i + 1) % all.length && kept(name, level));
        if (here.length) { shelf(where); here.forEach(put); }
      });
      return;
    }
    // Des ailes et des outils cacheraient les tatouages du dos.
    const bare = (dress) => DOUBLE.reduce((d, s) => wearingAll(d, s, []), dress);
    const at = slot === 'tatouage' && tattooBack && open ? SECOND.tatouage : SLOTS.indexOf(slot), back = at === SECOND.tatouage;
    const put = (name, item, level) => { const dress = placed(own, at, item), shown = back ? bare(dress) : dress; tile(name, (own[at] || 0) === item, base, shown, () => choose(base, dress), level, back); };
    if (slot !== 'yeux' && slot !== 'bouche' && open && rarity === null) put(NOTHING[slot] || 'Rien', 0);
    items.forEach(([name, n, level]) => put(name, n, plain ? undefined : level));
  };
  // Les deux places d'une famille qui se porte à deux : ce qui y est, et ce qui reste libre.
  const wornRow = (slot, worn, remove) => {
    const said = DOUBLES[slot], row = el('div', 'atelier-worn');
    deskNote(stock, tr(said.note));
    for (const n of worn) {
      const name = tr(slotNames(slot)[n - 1]), b = el('button', '', name); b.type = 'button'; b.title = tr('Enlever') + ' ' + name; b.setAttribute('aria-label', b.title);
      b.append(icon('close', 16)); b.onclick = () => remove(n); row.append(b);
    }
    const alone = worn.length === 1 && !spotOf(slot, worn[0]);
    if (worn.length < 2) row.append(el('span', '', tr(alone ? said.only : said.free)));
    stock.append(row);
  };
  const page = (id) => {
    const open = !everywhere;
    if (id === 'packs') {
      const mine = PACKS.filter((p) => p.skin.every((n, i) => !n || offered(SLOTS[i], n)));
      if (open) { deskNote(stock, tr("Une tenue entière d'un coup. Ta silhouette ne change pas.") + (mine.length < PACKS.length ? ' ' + tr("Les autres packs se débloquent dans l'application.") : '')); shelf(); }
      for (const p of mine) { const dress = wearingPack(skin, p); tile(p.name, String(dress) === String(skin), choice, dress, () => choose(choice, dress)); }
    } else if (id === 'meches') {
      if (open) shelf('Forme');
      const cut = skin[SLOTS.indexOf('coupe')] || 0, bare = wearing(skin, 'coupe', 0);
      HAIRS.slice(1).forEach((h, i) => tile(h.name, !cut && form.shape === i + 1, joinShape(i + 1, form.face), bare, () => choose(joinShape(i + 1, face), bare)));
      if (S.wardrobe) {
        WARDROBE.coupe.forEach(([name], i) => { const dress = wearing(skin, 'coupe', i + 1); tile(name, cut === i + 1, choice, dress, () => choose(choice, dress)); });
        if (open) shelf('Nombre');
        slotPage('meches');
      }
    } else {
      if (open && id === 'barbe') beardColors(stock, skin, (dress) => choose(choice, dress));
      if (open && id === 'matiere') deskNote(stock, tr("Une matière remplace la couleur de ta flamme : la changer n'a plus d'effet sur elle. Cette couleur reste celle de ton pseudo et de la bannière de ton profil."));
      if (open && id === 'tatouage') {
        deskNote(stock, tr("Tu peux porter deux tatouages, un sur le visage et un dans le dos. Choisis d'abord l'endroit."));
        const sides = el('div', 'segments'); sides.setAttribute('role', 'radiogroup'); sides.setAttribute('aria-label', tr('Endroit du tatouage'));
        for (const [back, name] of [[false, 'Visage'], [true, 'Dos']]) {
          const b = el('button', tattooBack === back ? 'on' : '', tr(name)); b.type = 'button'; b.setAttribute('role', 'radio'); b.setAttribute('aria-checked', tattooBack === back);
          b.onclick = () => { tattooBack = back; fill(); }; sides.append(b);
        }
        stock.append(sides);
      }
      if (open && !DOUBLE.includes(id)) shelf();
      slotPage(id);
    }
  };
  function fill() {
    wanted = wantedWords(wardrobeQuery);
    everywhere = wanted.length > 0 || wardrobeAt === 'tout';
    // Les packs et les mèches n'ont pas de rareté.
    ranks.disabled = !wanted.length && ['packs', 'meches'].includes(wardrobeAt);
    rarity = ranks.disabled ? null : wardrobeRarity;
    ranks.value = rarity ?? ''; ranks.style.setProperty('--rare', WARDROBE.raretes[rarity]?.[1] || 'var(--strong)');
    for (const b of tabs.children) { const on = !wanted.length && b.dataset.page === wardrobeAt; b.classList.toggle('on', on); b.setAttribute('aria-pressed', on); }
    stock.replaceChildren();
    for (const [id, name] of pages) if (id !== 'tout' && (everywhere || id === wardrobeAt)) { family = name; titled = false; page(id); }
    if (S.protocol < 48 && skin.length > OLD_PLACES) deskNote(stock, tr("Ce serveur est trop ancien : les autres n'y voient pas tes seconds objets."));
    if (!stock.querySelector('.shapes > button')) deskNote(stock, tr('Aucun objet trouvé. Essaie un autre mot ou une autre rareté.'));
  }
  fill();
}
// Icônes possibles d'un rôle, puis tous les émojis.
function rolePicker(menu, key, staff, color, chosen) {
  const page = el('div', 'role-icons'), row = el('div', 'row'), grid = el('div', 'grid');
  row.append(deskButton(tr('Sans icône'), '', () => chosen('none')));
  if (staff) row.append(deskButton(tr("Celle d'origine"), '', () => chosen('')));
  for (const name of ROLE_ICONS) {
    const b = el('button'), i = icon(name, 20); b.type = 'button'; b.setAttribute('aria-label', name); i.style.color = color;
    b.append(i); b.onclick = () => chosen(name); grid.append(b);
  }
  page.append(row, grid);
  menu.append(page);
  const more = el('div', 'pk-page');
  menu.append(more);
  buildEmojiPicker(more, chosen);
}
// Ce que le rapport ne doit pas dire : qui je suis, avec qui, et où.
function hideNames(text) {
  const names = [[S.serverName, '[serveur]'], [TARGET, '[serveur]'], [location.host, '[serveur]'], [location.hostname, '[serveur]'], [S.login && S.login.nickname, '[pseudo]'],
    ...Object.values(S.friends || {}).map((f) => [f.name, '[ami]']), ...[...S.clients.values()].map((u) => [u.nickname, u.id === S.me ? '[pseudo]' : '[personne]'])];
  for (const [name, mask] of names.filter(([n]) => n).sort((a, b) => b[0].length - a[0].length)) {
    text = text.replace(new RegExp(`(?<![\\p{L}\\p{N}])${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?![\\p{L}\\p{N}])`, 'giu'), mask);
  }
  return text.replace(/\b\d{1,3}(\.\d{1,3}){3}(:\d+)?\b/g, '[adresse]').replace(/\[?\b[0-9a-f]{1,4}:[0-9a-f:]*:[0-9a-f:]*\]?(:\d+)?/gi, (m) => (/^\d\d:\d\d:\d\d$/.test(m) ? m : '[adresse]'));
}
// En français : c'est la langue de la personne qui le lira.
function writeReport() {
  const s = S.settings, yes = (on) => (on ? 'oui' : 'non'), meta = document.querySelector('meta[name="zogmate-version"]');
  const facts = [
    ['Version', `${meta ? meta.content : '?'}, ${GATEWAY ? 'par la passerelle' : 'page du serveur'}`],
    ['Navigateur', navigator.userAgent],
    ['Écran', `${innerWidth} × ${innerHeight}, ${phone() ? 'téléphone' : 'ordinateur'}`],
    ['Langue', `${LANG} (${navigator.language})`],
    ['Son', audio ? `${audio.state}, ${audio.sampleRate} Hz` : 'pas démarré'],
    ['Micro', `${mic ? 'ouvert' : 'fermé'}, ${s.mode}, seuil ${s.threshold} dB, bruit ${yes(s.denoise !== false)}, écho ${yes(s.echo !== false)}`],
    ['État du vocal', checkReport()],
    ['Serveur', S.ws ? `connecté, ${S.clients.size} personnes, ${S.channels.size} canaux` : 'non connecté'],
    ['Paquets de voix', `${LOG.sent} envoyés, ${LOG.heard} reçus, ${LOG.lost} perdus`],
    ['Partage', `${share ? (share.alone ? 'caméra' : 'écran') : 'aucun'}, ${s.shareHeight} lignes, ${s.shareFps} images/s`],
    ['Je regarde', S.wall.length ? `${S.wall.length} partage(s), ${chosenTile().video.codec || 'JPEG'}` : 'rien'],
    ['Vidéo', `lecture H.264 ${'VideoDecoder' in window ? (video.broken ? 'en panne' : 'possible') : 'absente'}, envoi ${'VideoEncoder' in window ? 'possible' : 'absent'}`],
  ];
  return `${tr("Ce qui s'est passé")}${LANG === 'fr' ? ' :' : ':'}\n\n\n${facts.map(([k, v]) => `${k} : ${v}`).join('\n')}\n\nJournal :\n${hideNames(LOG.lines.join('\n'))}\n`;
}
const PREF_PAGES = {
  profile(box, d) {
    const me = S.clients.get(S.me) || { nickname: '?' }, next = d.now, g = deskGroup(box), line = el('div', 'desk-media');
    const face = el('span', 'avatar'); face.style.setProperty('--size', '88px');
    face.innerHTML = flameSvg(me.identity || me.nickname, store.get('shape', null) ?? shapeOf(me.identity), badgeColor(me.nickname, S.look), 'calm', store.get('skin', null) ?? skinFor(me.identity));
    line.append(face, el('div', 'strong clip', me.nickname)); g.append(line);
    deskRow(g, tr('Pseudo'), `#${tagOf(me.identity || '')}`, deskButton(tr('Changer…'), 'edit', () => { d.close(); renameDialog(); }));
    const since = sinceOf(me.identity);
    if (since != null) box.append(el('h3', '', tr('Badges')), badgesBox(me.identity, since));
    lookPage(box, me.nickname);
    deskText(box, tr('À propos de moi'), '', next.about, 190, 3, '', (v) => { next.about = v; });
    if (S.twitch) {
      box.append(el('h3', '', tr('Ma chaîne Twitch')), el('div', 'muted small', tr('Quand tu es en direct, les autres le voient et ouvrent ton stream dans leur navigateur.')));
      const input = el('input'); input.maxLength = 80; input.value = next.twitch; input.placeholder = tr('Nom ou adresse de la chaîne'); input.setAttribute('aria-label', tr('Ma chaîne Twitch')); input.spellcheck = false;
      input.oninput = () => { next.twitch = input.value; deskFoot(); };
      box.append(input);
    }
    if (!S.social) deskNote(box, tr("Ce serveur utilise une version de Zogmate sans profils : il faut qu'il passe à la 0.13."));
  },
  voice(box) {
    const s = S.settings, g = deskGroup(box, tr('Me faire entendre'));
    const redraw = (key) => (v) => { setPref(key, v); renderButtons(); setTimeout(() => drawDesk(true), 0); };
    deskPick(g, tr("Mon micro s'ouvre"), '', [['vad', tr('Quand je parle')], ['ptt', tr('Avec une touche')], ['always', tr('Toujours')]], s.mode, redraw('mode'));
    if (s.mode === 'vad') deskPick(g, tr('Activation vocale'), GATES.find(([v]) => v === (s.gate || 'hybrid'))[2], GATES, s.gate || 'hybrid', redraw('gate'));
    if (s.mode === 'vad' && s.gate !== 'voice') deskSlide(g, tr('Seuil de déclenchement'), tr('Plus bas : une voix douce suffit. Plus haut : les bruits ne passent pas'), s.threshold, [-70, -10], tr(' dB'), (v) => { setPref('threshold', v); renderButtons(); });
    if (s.mode === 'ptt' && !phone()) {
      const ptt = el('input'); ptt.picksKey = true; ptt.readOnly = true; ptt.value = showCombo(s.pttKey); ptt.setAttribute('aria-label', tr('Touche pour parler'));
      ptt.onkeydown = (e) => { if (e.key === 'Tab' || e.key === 'Escape') return; e.preventDefault(); e.stopPropagation(); setPref('pttKey', keyName(e)); ptt.value = showCombo(s.pttKey); renderButtons(); };
      deskRow(g, tr('Touche pour parler'), tr('Clique, puis appuie sur la touche ou le bouton de souris. La page doit être au premier plan'), ptt);
    }
    if (!ANDROID) micPick(g);
    deskSlide(g, tr('Volume de mon micro'), tr('0 : tel que ton appareil le donne'), s.micGain || 0, [-15, 30], tr(' dB'), (v) => { setPref('micGain', v); applyMicGain(); }, 0.5);
    deskRow(g, tr('Test et réglage du micro'), tr("Écoute-toi en direct et ajuste l'activation de ta voix"), deskButton(tr('Régler mon micro'), 'mic', () => { desk.close(); openCalibration(); }));
    const t = deskGroup(box, tr('Traitement de ma voix'));
    const remake = (key) => async (v) => { setPref(key, v); if (mic) { stopMic(); if (!(await startMic())) { S.muted = true; pushState(); } renderButtons(); } };
    deskToggle(t, tr('Éliminer le bruit de fond'), tr('Clavier, ventilateur, souffle. Fait par ton navigateur'), s.denoise !== false, remake('denoise'));
    deskToggle(t, tr("Annuler l'écho"), tr('Retire de ton micro les voix que jouent tes haut-parleurs'), s.echo !== false, remake('echo'));
    const tone = (key) => (v) => { setPref(key, v); if (mic) setTone(mic.tone); };
    deskToggle(t, tr('Couper les chocs et le ronflement'), tr('Tout ce qui est plus grave que la voix'), s.lowCut !== false, tone('lowCut'));
    deskSlide(t, tr('Graves'), '', s.bass || 0, [-8, 8], tr(' dB'), tone('bass'));
    deskSlide(t, tr('Aigus'), tr('À monter si ta voix paraît sourde'), s.treble || 0, [-8, 8], tr(' dB'), tone('treble'));
    deskToggle(t, tr('Baisser les autres quand je parle'), tr("Utile sur haut-parleurs, si on s'entend encore chez toi"), !!s.duck, (v) => { setPref('duck', v); duck(); }, { redraw: true });
    if (s.duck) deskSlide(t, tr('De combien'), '', s.duckDb || 10, [3, 30], tr(' dB'), (v) => { setPref('duckDb', v); duck(); });
    const o = deskGroup(box, tr('Entendre les autres'));
    deskRow(o, tr('Vérifier le son'), tr("Joue un petit son : si tu ne l'entends pas, regarde le volume et la sortie de ton appareil"), deskButton(tr('Jouer un son'), 'volume', testSound));
    const vol = (key) => (v) => { setPref(key, v); applyVolumes(); };
    deskSlide(o, tr('Volume général'), '', s.volume, [0, 200], ' %', vol('volume'));
    deskSlide(o, tr('Volume des voix'), tr("Toutes les personnes d'un coup, sans toucher au son des partages d'écran"), s.voices, [0, 200], ' %', vol('voices'));
    deskToggle(o, tr('Même volume pour tout le monde'), tr("Baisse ceux qui sont trop forts et remonte ceux qu'on entend mal"), s.evenVoices !== false, vol('evenVoices'));
  },
  share(box) {
    const g = deskGroup(box), set = (key) => (v) => { setPref(key, v); if (share) share.worker.postMessage({ opts: shareOpts() }); };
    deskPick(g, tr('Résolution'), tr('Écran : sa taille réelle, plus nette mais plus lourde'), [[720, '720p'], [1080, '1080p'], [1440, '1440p'], [0, tr('Écran')]], S.settings.shareHeight, set('shareHeight'));
    deskPick(g, tr('Images par seconde'), tr("Plus il y en a, plus c'est fluide et plus il faut de débit"), [[10, '10'], [15, '15'], [30, '30']], S.settings.shareFps, set('shareFps'));
    deskToggle(g, tr("Étirer l'image"), tr("Un jeu en 4/3 remplit l'image, sans bandes noires"), !!S.settings.shareStretched, set('shareStretched'));
    deskToggle(g, tr('Accepter les chuchotements'), tr('On peut te chuchoter pendant que tu partages ton écran'), takesWhispers(), setShareWhispers);
  },
  look(box) {
    box.append(el('h3', '', tr('Thème')));
    const grid = el('div', 'swatches');
    for (const [id, name] of THEMES) {
      const b = el('button', 'swatch' + (S.settings.theme === id ? ' on' : ''));
      b.type = 'button'; b.dataset.theme = id; b.append(el('i'), name);
      b.onclick = () => { setPref('theme', id); applyTheme(); for (const x of grid.children) x.classList.toggle('on', x === b); renderChat(); };
      grid.append(b);
    }
    box.append(grid);
    const l = deskGroup(box, tr('Le lobby')), place = el('select'), calm = (key) => (v) => { setPref(key, v); placeLabel.shown = ''; };
    deskToggle(l, tr('Masquer la scène du lobby'), tr('Seulement chez toi : le tchat prend toute la place, les membres à sa droite'), !!S.settings.sceneHidden, setSceneHidden);
    deskPick(l, tr('Jour et nuit'), tr('La lumière du lobby'), [[0, tr('Ton heure')], [1, tr('Jour')], [2, tr('Nuit')]], S.settings.lobbyLight || 0, calm('lobbyLight'));
    place.setAttribute('aria-label', tr('Lieu, seulement chez toi'));
    for (const [n, label] of [[0, tr('Celui du serveur')], ...PLACES.map(([, name], i) => [i + 1, name])]) { const o = el('option', '', label); o.value = n; place.append(o); }
    place.value = S.settings.lobbyPlace || 0;
    place.onchange = () => calm('lobbyPlace')(+place.value);
    deskRow(l, tr('Lieu, seulement chez toi'), placeLocked(myChannel()) ? tr('Un admin a verrouillé le lieu de ce canal') : '', place);
    deskToggle(l, tr('Réduire les animations'), '', !!S.settings.calm, calm('calm'));
    deskToggle(l, tr('Flammes en 3D dans le lobby'), tr('Demande un peu plus à la carte graphique'), S.settings.solid !== false, calm('solid'));
    deskPick(deskGroup(box, tr('Langue')), tr("Langue de l'interface"), tr('La page se recharge pour changer de langue'), [['', tr('Celle du navigateur')], ['fr', 'Français'], ['en', 'English']], store.get('lang', ''), (v) => { store.set('lang', v); location.reload(); });
  },
  report(box) {
    deskNote(box, tr("Voici un rapport préparé dans ce navigateur. Rien n'est envoyé : relis-le, retire ce que tu veux, puis transmets-le toi-même à la personne qui t'aide."));
    deskNote(box, tr("Il ne contient ni message, ni adresse IP, ni mot de passe. Ton pseudo et les noms de tes amis et du serveur y sont masqués."));
    const row = el('div', 'row wrap'), text = el('textarea', 'report');
    text.value = writeReport(); text.spellcheck = false; text.setAttribute('aria-label', tr('Signaler un problème'));
    const keep = () => {
      const a = el('a'); a.href = URL.createObjectURL(new Blob([text.value], { type: 'text/plain' })); a.download = 'rapport-zogmate.txt';
      a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    };
    row.append(deskButton(tr('Copier le rapport'), 'copy', (e) => copy(text.value, tr('Rapport copié : colle-le dans un message.'), e.currentTarget)),
      deskButton(tr('Enregistrer dans un fichier…'), 'download', keep), deskButton(tr('Refaire'), '', () => { text.value = writeReport(); }));
    box.append(row, text);
  },
  sounds(box) {
    const s = S.settings, g = deskGroup(box);
    deskToggle(g, tr('Activer les sons'), tr("Le son d'un jeu se règle dans sa fenêtre"), s.sounds, (on) => setPref('sounds', on), { redraw: true });
    const kinds = NOTICES.flatMap(([, list]) => list.map(([kind]) => kind)).filter((kind) => !SOUND_ONLY.includes(kind)), on = kinds.filter((kind) => noticeWay(kind) !== 'off');
    const common = on.length && on.every((kind) => noticeWay(kind) === noticeWay(on[0])) ? noticeWay(on[0]) : '';
    if (s.sounds) deskPick(g, tr('Tout annoncer par'), tr('Celles que tu as coupées le restent'), [['voice', tr('Voix')], ['sound', tr('Son')]], common, (way) => { setNotices(Object.fromEntries(kinds.map((kind) => [kind, on.includes(kind) ? way : 'off']))); drawDesk(true); });
    if (s.sounds) {
      const sets = new Set(NOTICES.flatMap(([, list]) => list.map(([kind]) => soundSet(kind))));
      deskRow(g, tr('Style des sons'), tr('Puis change ceux que tu veux, un par un, dans les listes plus bas'), soundPick(tr('Style des sons'), sets.size === 1 ? [...sets][0] : '', async (id) => {
        setPref('soundSet', id); setPref('soundChoices', {}); drawDesk(true);
        // Un son entendu souvent, pour se faire une idée.
        await startAudio(); await loadSounds(id); playSound('join');
      }));
    }
    deskToggle(deskGroup(box), tr("Alertes à l'écran"), tr("Une bulle dans un coin de la page, ou au-dessus de la flamme dans le lobby. Un clic mène à ce qu'elle annonce"), s.alerts !== false, (on) => setPref('alerts', on), { redraw: true });
    deskRow(deskGroup(box), tr("Ne garder que l'important"), tr('Remet les sons et les alertes conseillés'), deskButton(tr('Remettre'), '', () => {
      setPref('notices', {}); setPref('soundSet', ''); setPref('soundChoices', {}); setPref('alertChoices', {}); setPref('soundPresence', true);
      if (common === 'voice') setNotices(Object.fromEntries(kinds.filter((kind) => noticeWay(kind) !== 'off').map((kind) => [kind, 'voice'])));
      drawDesk(true);
    }));
    if (s.alerts !== false) {
      const fold = el('details', 'voices');
      fold.append(el('summary', '', tr('Choisir les alertes')));
      fold.open = alertsOpen; fold.ontoggle = () => { alertsOpen = fold.open; };
      box.append(fold);
      for (const [title, all] of NOTICES) {
        const list = all.filter(([kind]) => ALERTS[kind]);
        if (!list.length) continue;
        const w = deskGroup(fold, title);
        for (const [kind, name] of list) deskToggle(w, name, '', alertChoice(kind), (on) => setPref('alertChoices', { ...s.alertChoices, [kind]: on }));
      }
    }
    if (s.sounds) {
      // On les écoute toutes, on choisit parmi les siennes. Toujours là, repliée : les
      // réglages dessous ne bougent pas quand on choisit « Voix ».
      const now = announcer(), fold = el('details', 'voices'), list = deskGroup(fold);
      fold.prepend(el('summary', '', tr`Quelle voix : ${VOICES.find(([id]) => id === now)[1]}`));
      fold.open = voicesOpen; fold.ontoggle = () => { voicesOpen = fold.open; };
      box.append(fold);
      const hear = async (id) => { await startAudio(); await loadVoice(id); announce('join', id, true); };
      for (const [id, name] of VOICES) {
        const mine = mayVoice(id), set = el('div', 'row');
        const pick = deskButton(id === now ? tr('Choisie') : tr('Choisir'), '', () => { setPref('soundSpeaker', id); hear(id); drawDesk(true); });
        pick.disabled = !mine || id === now;
        set.append(deskButton(tr('Écouter'), '', () => hear(id)), pick);
        deskRow(list, name, mine ? '' : tr("À débloquer dans l'application"), set, { off: !mine });
      }
    }
    for (const [title, list] of s.sounds ? NOTICES : []) {
      const w = deskGroup(box, title);
      for (const [kind, name] of list) {
        const row = deskPick(w, name, '', [['voice', tr('Voix')], ['sound', tr('Son')], ['off', tr('Rien')]].slice(SOUND_ONLY.includes(kind) ? 1 : 0), noticeWay(kind), (way) => {
          setNotices({ [kind]: way });
          if (way !== 'off') hearNotice(kind);
          drawDesk(true);
        });
        const play = el('button', 'ghost sq'); play.type = 'button'; play.title = tr('Écouter'); play.setAttribute('aria-label', `${tr('Écouter')} : ${name}`);
        setIcon(play, 'play', 18); play.onclick = () => hearNotice(kind);
        row.classList.add('notice'); row.prepend(play);
        // Lequel, quand c'est un son.
        if (noticeWay(kind) === 'sound') row.lastChild.before(soundPick(`${tr('Style des sons')} : ${name}`, soundSet(kind), (id) => { setPref('soundChoices', { ...S.settings.soundChoices, [kind]: id }); hearNotice(kind); drawDesk(true); }));
      }
    }
    const q = deskGroup(box, tr('Rester silencieux'));
    deskToggle(q, tr("Quand j'ai coupé le son"), '', s.quietDeaf !== false, (on) => setPref('quietDeaf', on), { off: !s.sounds });
    if (canShare()) deskToggle(q, tr('Quand je partage mon écran'), tr('Tes spectateurs ne les entendent pas non plus'), s.quietLive !== false, (on) => setPref('quietLive', on), { off: !s.sounds });
    if (canShare()) deskToggle(q, tr('Garder les arrivées et les départs'), tr('On les entend quand même pendant ton partage'), s.presenceKept !== false, (on) => setPref('presenceKept', on), { off: !s.sounds });
    deskNote(box, tr("Même là, tu entends ce qui t'arrive à toi : micro, son, canal et connexion."));
  },
  pokes(box) {
    const s = S.settings, g = deskGroup(box);
    deskToggle(g, tr('Accepter les pokes'), tr('Sinon, personne ne peut te poker'), s.pokes, (on) => { setPref('pokes', on); send({ SetPrefs: { accept_pokes: on } }); }, { redraw: true });
    const own = s.pokeLimit ?? null, server = S.pokeLimit;
    const hint = server == null ? tr('De la même personne') : server ? tr`De la même personne. Limite de ce serveur : ${server}.` : tr("De la même personne. Ce serveur n'a pas de limite.");
    if (s.pokes) deskPick(g, tr('Pokes par minute, au plus'), hint, [[null, tr('Celle du serveur')], ...pokeLimits(own)], own, (n) => { setPref('pokeLimit', n); sendPokeLimit(); });
    deskToggle(g, tr("Lire à voix haute le message d'un poke"), tr("Quand celui qui te poke l'a demandé"), s.pokeSpeech !== false, (on) => setPref('pokeSpeech', on), { off: !s.pokes });
    const b = deskGroup(box, tr('Personnes bloquées')), all = Object.entries(S.blocked);
    for (const [identity, x] of all) {
      const what = [x.pokes && tr('Pokes'), x.whispers && tr('Chuchotements'), x.tosses && tr('Objets lancés')].filter(Boolean).join(', ');
      deskRow(b, x.name, `#${tagOf(identity)} · ${what}`, deskButton(tr('Débloquer'), '', () => { setBlock(identity, x.name, { pokes: false, whispers: false, tosses: false }); drawDesk(true); }));
    }
    if (!all.length) deskNote(b, tr("Personne. Un clic droit sur quelqu'un permet de bloquer ses pokes, ses chuchotements ou les objets qu'il lance."));
  },
  keys(box) {
    const taken = () => { toast(tr('Cette touche sert déjà à parler : choisis-en une autre.'), { error: true }); drawDesk(true); };
    deskNote(box, tr('Une à trois touches ensemble. Clique dans la case, puis appuie. Retour arrière pour aucune.'));
    const g = deskGroup(box);
    for (const [name, label] of SHORTCUTS) {
      const input = comboInput(S.shortcuts[name], () => { if (usesTalkKey(input.combo)) return taken(); if (heldByOther(input.combo)) return drawDesk(true); saveShortcut(name, input.combo); drawDesk(true); });
      input.placeholder = tr('aucune'); input.setAttribute('aria-label', label);
      deskRow(g, label, '', input);
    }
    const w = deskGroup(box, tr('Chuchoter'));
    const reply = comboInput(S.settings.replyKey, () => {
      if (usesTalkKey(reply.combo)) return taken();
      if (heldByOther(reply.combo)) return drawDesk(true);
      if (reply.combo) saveWhisperKey('', reply.combo);
      setPref('replyKey', reply.combo); drawDesk(true);
    });
    reply.placeholder = tr('aucune'); reply.setAttribute('aria-label', tr('Répondre à qui vient de me chuchoter'));
    deskRow(w, tr('Répondre à qui vient de me chuchoter'), '', reply);
    for (const [identity, k] of Object.entries(S.whisperKeys)) {
      const side = el('div', 'slide'), x = el('button', 'ghost sq'); x.type = 'button'; x.title = tr('Retirer cette touche'); x.setAttribute('aria-label', x.title); setIcon(x, 'close', 15);
      x.onclick = () => { saveWhisperKey(identity, '', ''); drawDesk(true); };
      side.append(el('span', 'strong', showCombo(k.key)), x);
      deskRow(w, k.name, '', side, { icon: 'whisper' });
    }
    deskNote(box, tr("Pour chuchoter à quelqu'un d'autre : clic droit sur cette personne, « Touche pour chuchoter… »."));
  },
};
$('btn-settings').onclick = () => openSettings();

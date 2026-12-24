// Fenêtres de réglages : les miens, ceux du serveur et ceux d'un canal. Une
// colonne de rubriques, une page, et une barre pour enregistrer d'un coup.
// Partage les variables de `app.js`, chargé avant.

// --- Droits, dans l'ordre où ils se règlent (comme `rules.rs`) ----------------
const RIGHTS = [
  ['Voix et écran', [
    [R.ENTER, 'Entrer dans les canaux', 'Sans ce droit, seulement là où on est invité'],
    [R.SPEAK, 'Parler', 'Être entendu dans son canal'],
    [R.SHARE, 'Partager son écran', ''],
    [R.WATCH, "Regarder les partages d'écran", ''],
    [R.WHISPER, 'Chuchoter', "Parler à une seule personne, où qu'elle soit"],
    [R.LISTEN, 'Écouter un canal ouvert', 'Entendre un canal en écoute ouverte sans y entrer'],
  ]],
  ['Tchat', [
    [R.WRITE, 'Écrire dans les canaux', ''],
    [R.GLOBAL, 'Écrire dans Global', "L'onglet lu par tout le serveur"],
    [R.PRIVATE, 'Envoyer des messages privés', ''],
    [R.UPLOAD, 'Envoyer des fichiers', 'Images, GIF, vidéos, sons, documents'],
    [R.LINKS, 'Envoyer des liens', 'Pratique à retirer contre la publicité'],
    [R.REACT, 'Réagir aux messages', ''],
    [R.CARDS, 'Créer des sondages et des évènements', ''],
    [R.POKE, 'Poker', "Attirer l'attention de quelqu'un"],
    [R.NICKNAME, 'Changer de pseudo', 'Sans se reconnecter'],
  ]],
  ['Canaux', [
    [R.CREATE, 'Créer un canal temporaire', "Il disparaît quand il est vide. Qui le crée en est l'administrateur"],
    [R.TEMPORARY, 'Régler les canaux temporaires des autres', 'Les modifier et les supprimer'],
    [R.CHANNELS, 'Gérer tous les canaux', 'Créer, régler, déplacer et supprimer les canaux permanents où son rôle peut entrer'],
    [R.NO_PASSWORD, 'Entrer sans mot de passe', 'Dans les canaux protégés. Un canal privé reste fermé'],
    [R.NO_LIMIT, 'Entrer dans un canal plein', ''],
    [R.NO_SILENCE, 'Écrire là où les messages sont interdits', ''],
  ]],
  ['Modération', [
    [R.DELETE, 'Supprimer les messages des autres', 'Chacun peut toujours supprimer les siens'],
    [R.PIN, 'Épingler des messages', ''],
    [R.MUZZLE, 'Rendre muet', "Plus personne n'entend la personne, sur tout le serveur. Demande la force d'expulsion"],
    [R.MOVE, 'Déplacer des personnes', 'Vers un canal où son rôle peut entrer'],
    [R.KICK, 'Expulser', 'La personne peut revenir'],
    [R.BAN, 'Bannir', 'Et lever les bannissements'],
  ]],
  ['Administration', [
    [R.SERVER, 'Régler le serveur', 'Nom, image, accueil, mot de passe et limites, mais pas les rôles'],
    [R.ROLES, 'Donner des rôles', "Seulement des rôles qui n'ont pas plus de droits que le sien"],
  ]],
];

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
  const shut = () => { const x = el('button', 'ghost sq desk-close'); x.type = 'button'; x.title = 'Fermer (Échap)'; x.setAttribute('aria-label', x.title); setIcon(x, 'close', 20); x.onclick = d.close; return x; };
  const top = el('div', 'desk-title'); top.append(el('div', 'strong clip grow', d.title), shut());
  d.nav.replaceChildren(top);
  for (const [name, list] of sections) {
    d.nav.append(el('div', 'desk-group', name));
    for (const [id, glyph, label] of list) {
      const b = el('button', id === d.tab ? 'on' : ''); b.type = 'button';
      b.append(icon(glyph, 18), el('span', 'grow clip', label), icon('next', 18, 'desk-next'));
      b.onclick = () => { d.tab = id; d.opened(); card.classList.remove('at-nav'); drawDesk(); };
      d.nav.append(b);
    }
  }
  const back = el('button', 'ghost sq desk-back'), text = el('div', 'grow clip');
  back.type = 'button'; back.title = 'Toutes les rubriques'; back.setAttribute('aria-label', back.title); setIcon(back, 'back', 22);
  back.onclick = () => card.classList.add('at-nav');
  text.append(el('h2', '', page[2]), el('div', 'muted small', page[3]));
  d.head.replaceChildren(back, text, shut());
  d.body.replaceChildren();
  d.page(d.body, d.tab);
  d.body.scrollTop = keepScroll ? at : 0;
  deskFoot();
}
// La barre du bas n'apparaît que s'il y a quelque chose à enregistrer.
function deskFoot() {
  const d = desk;
  if (!d) return;
  const dirty = d.dirty();
  $('modal').dataset.locked = dirty ? '1' : '0';
  d.foot.hidden = !dirty;
  if (!dirty) return;
  const no = el('button', 'ghost', 'Annuler'), yes = el('button', 'primary', 'Enregistrer');
  no.type = yes.type = 'button';
  no.onclick = () => { d.cancel(); drawDesk(true); };
  yes.disabled = !d.ready();
  yes.onclick = () => { d.save(); drawDesk(true); };
  d.foot.replaceChildren(el('span', 'muted grow', 'Modifications non enregistrées'), no, yes);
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
    search.placeholder = "Chercher quelqu'un"; search.setAttribute('aria-label', search.placeholder); search.style.width = '100%';
    const show = () => {
      const wanted = search.value.trim().toLowerCase();
      list.replaceChildren();
      for (const p of from.filter((x) => x.name.toLowerCase().includes(wanted))) {
        const b = el('button'); b.type = 'button';
        b.append(avatar(p.name, 22, p.identity), el('span', 'grow clip', p.name), el('span', 'muted small', '#' + tagOf(p.identity)));
        b.onclick = () => { closeMenu(); chosen(p); };
        list.append(b);
      }
      if (!list.childElementCount) list.append(el('div', 'muted small desk-note', 'Personne à ajouter parmi les connectés et vos amis.'));
    };
    search.oninput = show;
    show();
    m.node(search); m.node(list);
    if (!touchInput) setTimeout(() => search.focus(), 0);
  });
}
const whereIs = (identity) => `#${tagOf(identity)} · ${personHere(identity) ? 'Connecté' : 'Absent'}`;
function deskPersons(box, list, add, empty) {
  const g = deskGroup(box);
  list.forEach((p, i) => {
    const x = el('button', 'ghost sq'); x.type = 'button'; x.title = 'Retirer'; x.setAttribute('aria-label', `Retirer ${p.name}`); setIcon(x, 'close', 17);
    x.onclick = () => { list.splice(i, 1); drawDesk(true); };
    deskRow(g, (personHere(p.identity) || {}).nickname || p.name, whereIs(p.identity), x, { icon: 'person' });
  });
  const free = deskPeople().filter((p) => !list.some((q) => q.identity === p.identity));
  deskRow(g, list.length ? "Ajouter quelqu'un" : "Personne pour l'instant", list.length ? '' : empty,
    deskButton(add, 'personAdd', (ev) => personMenu(ev, free, (p) => { list.push(p); drawDesk(true); })));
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
    rights: Object.fromEntries(fine() ? roleOrder().map((k) => [k, rightsOf(k)]) : []),
  });
  const d = {
    kind: 'server', title: S.serverName, tab: deskTab, direct: deskTab !== 'identity', role: 0, was: copyOf(lists()), now: copyOf(lists()),
    sections: () => [
      ['Serveur', settings ? [
        ['identity', 'server', 'Identité', 'Le nom et les images du serveur'],
        ['welcome', 'mood', 'Accueil', 'Ce que voit une personne qui arrive'],
        ['limits', 'lock', 'Accès et limites', 'Mot de passe, places et taille des fichiers'],
        ...(S.social ? [['idle', 'recent', 'Inactivité', 'Où vont les personnes qui ne sont plus là']] : []),
      ] : []],
      ['Personnes', [
        ...(myRank() === 2 && settings ? [['roles', 'shield', 'Rôles et droits', 'Ce que chaque rôle peut faire']] : []),
        ...(fine() && may(R.ROLES) ? [['staff', 'people', 'Qui a quel rôle', "Toute l'équipe, même absente"]] : []),
        ...(may(R.BAN) ? [['bans', 'block', 'Bannissements', 'Les personnes qui ne peuvent plus revenir']] : []),
      ]],
      ['Canaux', fine() && may(R.CHANNELS) ? [['channels', 'volume', 'Accès aux canaux', "Qui entre où, en un coup d'œil"]] : []],
    ],
    opened() { if (d.tab === 'staff') send('GetStaff'); if (d.tab === 'bans') send('ListBans'); },
    dirty: () => !same(d.now, d.was),
    ready: () => (!d.now.settings || !!d.now.settings.name.trim()) && linkOk(d.now.banner),
    cancel() { d.now = copyOf(d.was); if (!SERVER_ROLES(d).some((r) => r[0] === d.role)) d.role = 0; },
    save() { saveServer(d); d.was = copyOf(d.now); d.title = d.now.settings.name; toast('Réglages du serveur enregistrés.'); },
    page: (box, tab) => SERVER_PAGES[tab](box, d.now, d),
  };
  openDesk(d);
  d.opened();
}
const linkOk = (b) => !b || !b.link.trim() || /^https?:\/\/[^\s]+$/.test(b.link.trim());
const sentBanner = (b) => (b ? { file: b.image.id, link: b.link.trim() } : null);
function saveServer(d) {
  const { now, was } = d;
  if (!same(now.settings, was.settings)) send({ UpdateSettings: now.settings });
  if (!same(now.banner, was.banner)) send({ SetServerBanner: { banner: sentBanner(now.banner) } });
  if (!same(now.roles, was.roles)) send({ SetCustomRoles: { roles: now.roles } });
  if (!same(now.icons, was.icons)) send({ SetRoleIcons: Object.entries(now.icons).map(([k, i]) => [+k, i]) });
  if (!same(now.afk, was.afk)) send({ SetAfk: { minutes: now.afk.on ? now.afk.minutes : 0, channel: now.afk.channel } });
  if (!same(now.rights, was.rights)) send({ SetRoleRights: Object.entries(now.rights).map(([k, r]) => [+k, r]) });
}
// Les rôles du brouillon, du plus au moins important : [numéro, nom, couleur].
function SERVER_ROLES(d) {
  const { settings, roles } = d.now, all = [];
  for (const [key, base] of [[2, ''], [1, 'Moderator'], [0, 'Member']]) {
    for (const r of roles.filter((x) => x.base === base)) all.push([r.id, r.style.name, hex(r.style.color)]);
    const style = settings && settings.roles[key];
    if (style) all.push([key, style.name, hex(style.color)]);
  }
  return all;
}
const SERVER_PAGES = {
  identity(box, now) {
    const s = now.settings, g = deskGroup(box), name = el('input');
    name.maxLength = 48; name.value = s.name; name.setAttribute('aria-label', 'Nom du serveur');
    name.oninput = () => { s.name = name.value; deskFoot(); };
    deskRow(g, 'Nom du serveur', '', name, { wide: true });
    const face = deskGroup(box, 'Image du serveur'), line = el('div', 'desk-media'), view = el('span', 'desk-icon'), side = el('div');
    if (s.icon) { const img = el('img'); img.alt = ''; img.src = `${api(`file/${s.icon}`)}?t=${S.token}`; view.append(img); } else view.textContent = initials(s.name);
    const file = el('input'), row = el('div', 'row'); file.type = 'file'; file.accept = 'image/*'; file.hidden = true;
    const pick = deskButton(s.icon ? "Changer l'image" : 'Choisir une image', 'imageAdd', () => file.click());
    file.onchange = async () => {
      const f = file.files[0]; file.value = '';
      if (!f) return;
      pick.disabled = true;
      try { s.icon = (await postFile(await squareIcon(f))).id; } catch (e) { toast(`Image refusée : ${e.message || e}`, { error: true }); }
      drawDesk(true);
    };
    row.append(pick, file);
    if (s.icon) row.append(deskButton('Retirer', 'delete', () => { s.icon = null; drawDesk(true); }, 'danger'));
    side.append(el('div', 'muted small', 'Affichée dans la barre des serveurs, à la place des initiales.'), row);
    line.append(view, side); face.append(line);
    const b = deskGroup(box, 'Bannière du serveur'), inside = el('div', 'desk-media column');
    inside.append(el('div', 'muted small', 'Affichée au-dessus de la liste des canaux et dans la discussion Global.'));
    bannerEditor(inside, now.banner, (v) => { now.banner = v; deskFoot(); });
    b.append(inside);
  },
  welcome(box, { settings: s }) {
    deskText(box, "Message d'accueil", '', s.motd, 500, 3, 'Affiché à chaque personne qui arrive', (v) => { s.motd = v; });
    deskText(box, 'Règlement', "À accepter avant d'entrer. Laissez vide pour ne rien demander.", s.rules, 4000, 11, '', (v) => { s.rules = v; });
  },
  limits(box, { settings: s }) {
    const g = deskGroup(box), pw = el('input');
    pw.maxLength = 128; pw.placeholder = 'aucun'; pw.value = s.password || ''; pw.autocomplete = 'off'; pw.setAttribute('aria-label', 'Mot de passe du serveur');
    pw.oninput = () => { s.password = pw.value || null; deskFoot(); };
    deskRow(g, 'Mot de passe du serveur', 'Demandé à chaque nouvelle personne. Vide : le serveur est ouvert à tous.', pw, { wide: true });
    deskNumber(g, 'Nombre de places', '', s.max_clients, [0, 10000], '', 'illimité', (v) => { s.max_clients = v; });
    deskNumber(g, "Taille maximale d'un fichier", '', s.max_file_mb, [0, 100000], 'Mo', 'illimitée', (v) => { s.max_file_mb = v; });
  },
  idle(box, { afk }) {
    const g = deskGroup(box), to = el('select');
    deskToggle(g, 'Déplacer les personnes inactives', 'Vers le canal de votre choix', afk.on, (on) => { afk.on = on; }, { redraw: true });
    deskNumber(g, 'Après', '', afk.minutes, [1, 1440], "min d'inactivité", '', (v) => { afk.minutes = v; }).disabled = !afk.on;
    const add = (value, label) => { const o = el('option', '', label); o.value = value; to.append(o); };
    const list = [...S.channels.values()].filter((c) => c.permanent && !textOnly(c.id)).sort(byPosition);
    if (!list.some((c) => c.name === 'AFK')) add('', 'Nouveau canal « AFK »');
    for (const c of list) add(c.id, c.name);
    if (afk.on && !afk.channel) afk.channel = (list.find((c) => c.name === 'AFK') || {}).id || null;
    to.value = afk.channel || ''; to.disabled = !afk.on; to.setAttribute('aria-label', 'Vers le canal');
    to.onchange = () => { afk.channel = +to.value || null; deskFoot(); };
    deskRow(g, 'Vers le canal', '', to);
    deskNote(box, "Est inactif qui ne parle pas, n'écrit pas et ne touche ni à son clavier ni à sa souris. Une personne qui partage son écran ou regarde un partage n'est jamais déplacée.");
  },
  roles(box, now, d) {
    const s = now.settings, custom = now.roles.find((r) => r.id === d.role), key = d.role;
    const chips = roleChips(box, SERVER_ROLES(d), key, (k) => { d.role = k; });
    const base = custom ? custom.base : ['Member', 'Moderator', 'Admin'][key], rank = ROLE_RANK[base];
    const style = custom ? custom.style : s.roles[key], perms = custom ? custom.perms : key === 1 ? s.moderator : s.member;
    if (S.social) {
      const more = deskButton('Nouveau rôle', 'add', () => {
        let id = 10; while (now.roles.some((r) => r.id === id)) id++;
        const from = key === 2 ? { style: s.roles[1], perms: s.moderator } : { style, perms };
        now.roles.push(copyOf({ id, base: rank ? 'Moderator' : 'Member', style: { ...from.style, name: [...`${from.style.name} (copie)`].slice(0, 24).join('') }, perms: from.perms }));
        if (fine()) now.rights[id] = now.rights[key === 2 ? 1 : key];
        const from2 = now.icons[key === 2 ? 1 : key]; if (from2) now.icons[id] = from2;
        d.role = id; drawDesk();
      });
      more.title = 'Copie du rôle affiché, à renommer et à régler';
      more.disabled = now.roles.length >= 20;
      chips.append(more);
    }
    const about = custom ? (rank ? 'Rôle ajouté, rangé avec les modérateurs' : 'Rôle ajouté, rangé avec les membres') : ['Rôle de base, donné à tout le monde', 'Aide à la modération', 'Tous les droits'][key];
    const head = deskGroup(box), name = el('input'), color = el('input'), side = el('div', 'role-head');
    name.maxLength = 24; name.value = style.name; name.setAttribute('aria-label', 'Nom du rôle');
    const label = chips.children[SERVER_ROLES(d).findIndex((r) => r[0] === key)];
    name.oninput = () => { style.name = name.value; label.lastChild.textContent = name.value; deskFoot(); };
    color.type = 'color'; color.value = hex(style.color); color.title = 'Couleur du rôle'; color.setAttribute('aria-label', color.title);
    color.oninput = () => { style.color = parseInt(color.value.slice(1), 16); label.style.setProperty('--role', color.value); deskFoot(); };
    side.append(name, color);
    if (S.looks) {
      const b = el('button', 'role-pick'), staff = custom ? rank > 0 : key > 0;
      b.type = 'button'; b.title = "Choisir l'icône du rôle"; b.setAttribute('aria-label', b.title);
      b.append(roleBadge(now.icons[key], key, staff, 19, readable(style.color), '') || icon('add', 17, 'dim'));
      b.onclick = (ev) => openPicker(ev, (menu) => rolePicker(menu, key, staff, readable(style.color), (chosen) => {
        if (chosen) now.icons[key] = chosen; else delete now.icons[key];
        closeMenu(); drawDesk(true);
      }));
      side.append(b);
    }
    if (custom) {
      const x = el('button', 'ghost sq danger'); x.type = 'button'; x.title = 'Supprimer ce rôle'; x.setAttribute('aria-label', x.title); setIcon(x, 'delete', 18);
      x.onclick = () => { now.roles = now.roles.filter((r) => r !== custom); delete now.rights[key]; delete now.icons[key]; d.role = rank; drawDesk(); };
      side.append(x);
    }
    deskRow(head, 'Nom et couleur', about, side, { wide: true });
    if (key === 2) return deskNote(box, 'Un administrateur a tous les droits, entre dans tous les canaux et reste intouchable.');
    const mine = () => (key in now.rights ? now.rights[key] : baseRights(rank, perms));
    for (const [title, list] of RIGHTS) {
      const shown = list.filter(([bit]) => fine() || bit & LEGACY);
      if (!shown.length) continue;
      const g = deskGroup(box, title);
      for (const [bit, name2, hint] of shown) {
        deskToggle(g, name2, hint, !!(mine() & bit), (on) => {
          const next = on ? mine() | bit : mine() & ~bit;
          if (fine()) now.rights[key] = next;
          for (const [f, b] of Object.entries(PERM_BITS)) perms[f] = !!(next & b);
        }, { redraw: !!(bit & (R.KICK | R.BAN | R.MOVE | R.MUZZLE)) });
      }
    }
    const p = deskGroup(box, 'Force et protection');
    for (const [need, name2, hint, f] of [[0, 'Protection', "Force qu'il faut dépasser pour agir sur ce rôle", 'protection'], [R.KICK | R.MUZZLE, "Force d'expulsion", '', 'kick_power'], [R.BAN, 'Force de bannissement', '', 'ban_power'], [R.MOVE, 'Force de déplacement', '', 'move_power']]) {
      if (!need || mine() & need) deskSlide(p, name2, hint, perms[f], [0, 100], '', (v) => { perms[f] = v; if (f === 'protection') style.protection = v; });
    }
    if (mine() & R.BAN) deskNumber(p, "Durée maximale d'un bannissement", '0 : sans limite, bannissement définitif compris', perms.max_ban_hours, [0, 87600], 'h', 'sans limite', (v) => { perms.max_ban_hours = v; });
    deskNote(box, 'Un rôle agit sur ceux dont la protection est plus basse que sa force. Avec une force de 50, un modérateur agit sur les membres (0) mais pas sur un autre modérateur (50).');
    if (fine()) deskNote(box, 'Un canal peut changer ces droits chez lui : clic droit sur le canal, « Régler le canal ».');
  },
  staff(box) {
    if (!S.staff) return deskNote(box, 'Chargement…');
    const g = deskGroup(box), set = (identity, role) => send({ AssignIdentity: { identity, role } });
    for (const s of S.staff) {
      const pick = el('select'); pick.setAttribute('aria-label', `Rôle de ${s.person.name}`);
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
    const b = deskButton('Choisir…', 'personAdd', (ev) => personMenu(ev, others, (p) => set(p.identity, first)));
    b.disabled = !first;
    deskRow(g, "Donner un rôle à quelqu'un", 'Il commence par le rôle juste au-dessus de membre, à changer ensuite ici', b);
    deskNote(box, 'Tous les autres ont le rôle de base. Le changement est immédiat.');
  },
  bans(box) {
    if (!S.bans) return deskNote(box, 'Chargement…');
    if (!S.bans.length) return deskNote(box, "Personne n'est banni.");
    const g = deskGroup(box);
    S.bans.forEach((b, index) => {
      const until = b.until ? `jusqu'au ${new Date(b.until * 1000).toLocaleString([], { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' })}` : 'définitif';
      deskRow(g, b.nickname || b.ip || '?', `${b.reason || 'sans motif'}, par ${b.by} (${until})`, deskButton('Lever', '', () => { send({ Unban: { index } }); send('ListBans'); }), { icon: 'block', tint: 'var(--red)' });
    });
  },
  channels(box) {
    const g = deskGroup(box);
    for (const c of [...S.channels.values()].sort((a, b) => (a.parent || 0) - (b.parent || 0) || byPosition(a, b))) {
      const b = deskButton('Régler…', '', () => openChannelDesk(c, 'access'));
      b.disabled = !managesChannel(c.id);
      deskRow(g, c.name, accessSummary(c), b, { icon: textOnly(c.id) ? 'tag' : 'volume', tint: lockOf(c.id) ? 'var(--gold)' : '' });
    }
  },
};
// Image carrée, assez petite pour une barre de serveurs.
async function squareIcon(f) {
  let bmp;
  try { bmp = await createImageBitmap(f); } catch { throw new Error("ce fichier n'est pas une image lisible"); }
  const side = Math.min(bmp.width, bmp.height), canvas = el('canvas');
  canvas.width = canvas.height = Math.min(256, side);
  canvas.getContext('2d').drawImage(bmp, (bmp.width - side) / 2, (bmp.height - side) / 2, side, side, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise((done) => canvas.toBlob(done, 'image/png'));
  return new File([blob], 'icone.png', { type: 'image/png' });
}
// Qui entre dans un canal, en une ligne.
function accessSummary(c) {
  const lock = lockOf(c.id), a = S.access.get(c.id), facts = [];
  facts.push(!lock ? 'Ouvert à tous' : lock.length ? `Privé : ${lock.map(roleName).join(', ')}` : 'Privé, sur invitation');
  if (c.has_password) facts.push('mot de passe');
  if (a && a.admins.length) facts.push(`administré par ${a.admins.map((p) => p.name).join(', ')}`);
  if (a && a.guests.length) facts.push(`${a.guests.length} invité${a.guests.length > 1 ? 's' : ''}`);
  if (a && a.banned.length) facts.push(`${a.banned.length} exclu${a.banned.length > 1 ? 's' : ''}`);
  if (a && a.rules.length) facts.push('droits modifiés');
  return facts.join(' · ');
}

// --- Réglages d'un canal -----------------------------------------------------------
function openChannelDesk(c, tab) {
  const extra = S.extras.get(c.id) || {};
  const room = {
    name: c.name, topic: c.topic || '', about: S.abouts.get(c.id) || '', password: null, limit: c.max_clients || 0,
    text_only: !!extra.text_only, banner: extra.banner ? { image: extra.banner.image, link: extra.banner.link } : null,
    rule: S.channelRules.get(c.id) || { channel: c.id, quiet: false, lock: null },
    silence: { channel: c.id, text: silenceOf(c.id).text, voice: silenceOf(c.id).voice },
    open: S.openChannels.has(c.id), access: S.access.get(c.id) || NO_ACCESS,
  };
  const d = {
    kind: 'channel', channel: c.id, title: c.name, tab: tab || 'general', direct: !!tab, role: 0, was: copyOf(room), now: copyOf(room), deleting: false,
    sections: () => [
      ['Canal', [
        ['general', textOnly(c.id) ? 'tag' : 'volume', 'Général', 'Nom, sujet et description'],
        ...(fine() || manages() ? [['look', 'banner', 'Bannière', 'Une image en haut de la discussion']] : []),
        ...(S.social ? [['habits', 'tune', 'Ambiance', 'Ce qui est permis à tous ici']] : []),
      ]],
      ['Accès', [
        ['access', 'lock', 'Qui peut entrer', 'Ouvert à tous, ou réservé à certains'],
        ...(fine() ? [['rights', 'shield', 'Droits des rôles', 'Ce que chaque rôle peut faire dans ce canal'], ['bosses', 'crown', 'Administrateurs', 'Ils règlent ce canal, et seulement lui']] : []),
      ]],
    ],
    opened() {},
    dirty: () => !same(d.now, d.was),
    ready: () => !!d.now.name.trim() && linkOk(d.now.banner),
    cancel() { d.now = copyOf(d.was); },
    save() { saveChannel(d); d.now.password = null; d.was = copyOf(d.now); d.title = d.now.name; toast('Réglages du canal enregistrés.'); },
    page: (box, t) => CHANNEL_PAGES[t](box, d.now, d),
  };
  openDesk(d);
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
  if (!same(now.silence, was.silence)) send({ SetChannelSilence: now.silence });
  if (now.open !== was.open) send({ SetOpenListen: { channel, open: now.open } });
  if (now.text_only !== was.text_only || !same(now.banner, was.banner)) send({ SetChannelExtra: { channel, text_only: now.text_only, banner: sentBanner(now.banner) } });
}
const CHANNEL_PAGES = {
  general(box, now, d) {
    deskText(box, 'Nom', '', now.name, 40, 1, '', (v) => { now.name = v; });
    deskText(box, 'Sujet', '', now.topic, 200, 1, 'Une phrase, affichée au survol du canal', (v) => { now.topic = v; });
    if (S.social) deskText(box, 'Description', 'Affichée dans le panneau « i », à droite de la discussion.', now.about, 2000, 5, '', (v) => { now.about = v; });
    const c = S.channels.get(d.channel) || {}, g = deskGroup(box);
    if (!now.text_only) deskNumber(g, 'Nombre de places', '', now.limit, [0, 9999], '', 'illimité', (v) => { now.limit = v; });
    if (c.permanent && manages()) deskToggle(g, 'Canal textuel', "On y écrit sans y entrer. Les personnes présentes sont ramenées dans le canal d'accueil.", now.text_only, (on) => { now.text_only = on; }, { redraw: true });
    if (manages() || !c.permanent) {
      deskRow(g, 'Supprimer ce canal', "Avec sa discussion. C'est définitif.", deskButton(d.deleting ? 'Confirmer la suppression' : 'Supprimer…', 'delete', () => {
        if (d.deleting) { send({ DeleteChannel: { channel: d.channel } }); d.close(); } else { d.deleting = true; drawDesk(true); }
      }, 'danger'));
    }
    if (!g.childElementCount) g.remove();
  },
  look(box, now) {
    const g = deskGroup(box), inside = el('div', 'desk-media column');
    bannerEditor(inside, now.banner, (v) => { now.banner = v; deskFoot(); });
    g.append(inside);
    deskNote(box, 'Une image de présentation, affichée en haut de la discussion et dans le panneau « i ».');
  },
  habits(box, now) {
    const g = deskGroup(box);
    deskToggle(g, 'Ne pas déranger', 'Impossible de poker les personnes de ce canal, sauf entre elles', now.rule.quiet, (on) => { now.rule.quiet = on; });
    if (S.silences) deskToggle(g, 'Messages interdits', TEXT_OFF_TIP, now.silence.text, (on) => { now.silence.text = on; });
    if (now.text_only) return;
    if (S.silences) deskToggle(g, 'Voix interdite', "Personne n'est entendu dans ce canal. Le son des partages d'écran et les chuchotements passent.", now.silence.voice, (on) => { now.silence.voice = on; });
    deskToggle(g, 'Écoute ouverte', 'Tout le monde peut écouter ce canal depuis un autre canal, sans le rejoindre (pratique pendant un stream).', now.open, (on) => { now.open = on; });
  },
  access(box, now, d) {
    const home = isHome(d.channel), lock = now.rule.lock;
    if (home) deskNote(box, "C'est le canal d'accueil : tout le monde y arrive en se connectant, il reste donc ouvert.");
    else if (S.social) {
      const kinds = el('div', 'choices');
      for (const [closed, glyph, title, sub] of [[false, 'global', 'Ouvert', 'Tout le monde peut entrer'], [true, 'locked', 'Privé', 'Seulement qui vous choisissez']]) {
        const b = el('button', 'choice' + (closed === !!lock ? ' on' : '')), t = el('span', 'clip'); b.type = 'button';
        t.append(el('div', 'strong', title), el('div', 'muted small', sub));
        b.append(icon(glyph, 24), t);
        b.onclick = () => { if (closed !== !!lock) { now.rule.lock = closed ? [] : null; drawDesk(true); } };
        kinds.append(b);
      }
      box.append(kinds);
    }
    if (lock) {
      const g = deskGroup(box, 'Rôles qui entrent');
      for (const key of roleOrder()) {
        const admin = key === 2;
        deskToggle(g, roleName(key), admin ? 'Entre toujours' : '', admin || lock.includes(key), (on) => {
          now.rule.lock = now.rule.lock.filter((k) => k !== key).concat(on ? [key] : []).sort((a, b) => a - b);
        }, { off: admin, icon: 'shield', tint: roleColor(key) });
      }
      deskNote(box, 'Les personnes déjà dans le canal y restent.');
    }
    if (fine() && !home) {
      box.append(el('h3', '', 'Personnes invitées'));
      deskPersons(box, now.access.guests, 'Inviter', 'Une personne invitée entre toujours, quel que soit son rôle, sans mot de passe');
    }
    const c = S.channels.get(d.channel) || {}, g = deskGroup(box, 'Mot de passe');
    if (now.password !== null) {
      const input = el('input'); input.type = 'password'; input.autocomplete = 'new-password'; input.value = now.password; input.setAttribute('aria-label', 'Nouveau mot de passe');
      input.oninput = () => { now.password = input.value; deskFoot(); };
      deskRow(g, 'Nouveau mot de passe', 'Laissez vide pour ne plus en demander', input, { wide: true });
    } else {
      deskRow(g, c.has_password ? 'Ce canal est protégé' : 'Aucun mot de passe', 'Demandé une fois à chaque personne qui entre',
        deskButton(c.has_password ? 'Changer ou retirer' : 'En mettre un', '', () => { now.password = ''; drawDesk(true); }));
    }
    if (fine() && !home) {
      box.append(el('h3', '', 'Personnes exclues'));
      deskPersons(box, now.access.banned, 'Exclure', "Une personne exclue n'entre jamais, même avec le mot de passe");
    }
  },
  rights(box, now, d) {
    const order = roleOrder().filter((k) => k !== 2);
    if (!order.includes(d.role)) d.role = 0;
    roleChips(box, order.map((k) => [k, roleName(k), roleColor(k)]), d.role, (k) => { d.role = k; });
    deskNote(box, '« Comme ailleurs » suit les droits du rôle sur le serveur.');
    const usual = rightsOf(d.role), rule = () => now.access.rules.find((r) => r.role === d.role) || { role: d.role, allow: 0, deny: 0 };
    for (const [title, list] of RIGHTS) {
      const shown = list.filter(([bit]) => bit & IN_CHANNEL);
      if (!shown.length) continue;
      const g = deskGroup(box, title);
      for (const [bit, label] of shown) {
        const r = rule(), state = r.allow & bit ? 1 : r.deny & bit ? -1 : 0;
        deskPick(g, label, usual & bit ? 'Ailleurs : permis' : 'Ailleurs : refusé', [[-1, 'Refuser'], [0, 'Comme ailleurs'], [1, 'Permettre']], state, (v) => {
          const old = rule(), next = { role: d.role, allow: (old.allow & ~bit) | (v === 1 ? bit : 0), deny: (old.deny & ~bit) | (v === -1 ? bit : 0) };
          now.access.rules = now.access.rules.filter((x) => x.role !== d.role).concat(next.allow | next.deny ? [next] : []).sort((a, b) => a.role - b.role);
        });
      }
    }
  },
  bosses(box, now) {
    deskNote(box, "Un administrateur de canal change son nom, choisit qui entre, exclut des personnes, épingle et supprime les messages. Il n'a pas besoin d'un rôle sur le serveur, et n'a aucun droit ailleurs.");
    deskPersons(box, now.access.admins, "Nommer quelqu'un", 'Seuls les rôles qui gèrent les canaux le règlent');
  },
};

// --- Mes réglages : tout s'applique aussitôt -----------------------------------------
const PREF_SECTIONS = () => [
  ['Compte', [['profile', 'person', 'Mon profil', "Votre image et votre texte, vus d'un clic sur votre nom"]]],
  ['Voix et écran', [
    ['voice', 'mic', 'Voix et micro', 'Comment on vous entend, et comment vous entendez'],
    ...(canShare() ? [['share', 'screen', "Partage d'écran", 'La qualité de ce que vous partagez']] : []),
  ]],
  ['Application', [
    ['look', 'palette', 'Apparence', 'Les couleurs'],
    ['sounds', 'volume', 'Sons', 'Ce qui se signale par un son'],
    ['pokes', 'poke', 'Pokes', 'Qui peut vous déranger, et comment'],
    ...(phone() ? [] : [['keys', 'key', 'Raccourcis', 'Quand cette page est au premier plan']]),
  ]],
];
function openSettings(tab) {
  const known = typeof tab === 'string' ? tab : '';
  const mine = () => ({ avatar: S.profile.avatar, data: S.profile.data, about: S.profile.about, twitch: store.get('twitch', null) || '' });
  const d = {
    kind: 'prefs', title: 'Réglages', tab: known || 'profile', direct: !!known, sections: PREF_SECTIONS, was: mine(), now: mine(),
    opened() {},
    dirty: () => !same(d.now, d.was), ready: () => true, cancel() { d.now = { ...d.was }; },
    save() {
      const { twitch, ...profile } = d.now, channel = twitchChannel(twitch);
      if (twitch.trim() && !channel) { toast("Ce n'est pas le nom d'une chaîne Twitch.", { error: true }); return; }
      if (twitch !== d.was.twitch) { store.set('twitch', channel); sendTwitch(); }
      S.profile = { set: true, ...profile, about: profile.about.trim() }; store.set('profile', S.profile); sendProfile(); d.was = mine(); d.now = mine(); toast('Profil enregistré.');
    },
    page: (box, t) => PREF_PAGES[t](box, d),
  };
  openDesk(d);
}
const setPref = (key, value) => { S.settings[key] = value; store.set('settings', S.settings); };
const SOUND_TESTS = [['join', 'arrivée'], ['leave', 'départ'], ['moved', 'changement de canal'], ['message', 'message'], ['mention', 'tag'], ['mute', 'micro coupé'], ['unmute', 'micro activé'], ['deafen', 'son coupé'], ['undeafen', 'son activé'], ['share', "partage d'écran"], ['friend', 'ami'], ['poke', 'poke'], ['connect', 'connexion'], ['disconnect', 'déconnexion']];
// Mon apparence : s'applique aussitôt, et part une fois le choix posé.
let lookTimer = 0;
function lookPage(box, nick) {
  const g = deskGroup(box, 'Mon apparence'), look = S.look;
  const changed = () => {
    look.set = true;
    store.set('look', look);
    clearTimeout(lookTimer);
    lookTimer = setTimeout(sendLook, 500);
  };
  const pick = (key, auto, label, hint, more) => {
    const side = el('div', 'look-color'), input = el('input');
    input.type = 'color'; input.value = look[key] != null ? hex(look[key]) : auto; input.setAttribute('aria-label', label);
    input.oninput = () => { look[key] = parseInt(input.value.slice(1), 16); changed(); if (more) more.update(); };
    input.onchange = () => drawDesk(true);
    if (more) side.append(more.node);
    if (look[key] != null) side.append(deskButton('Automatique', '', () => { look[key] = null; changed(); drawDesk(true); }));
    side.append(input);
    deskRow(g, label, hint, side, { wide: true });
  };
  const shown = el('span', 'strong clip', nick), paint = () => { shown.style.color = nameColor(nick, look); };
  paint();
  pick('name', NAME_COLORS[hashName(nick) % 8], 'Couleur de mon pseudo', 'Dans le tchat et sur votre profil, pour tout le monde', { node: shown, update: paint });
  pick('badge', avatarColor(nick), 'Couleur de ma pastille', "Ce qu'on voit tant que vous n'avez pas d'image");
  const mark = el('input'), side = el('div', 'look-color'), smile = el('button', 'ghost sq');
  mark.value = look.mark; mark.maxLength = 16; mark.placeholder = [...initials(nick)][0]; mark.setAttribute('aria-label', 'Texte de ma pastille');
  mark.onchange = () => { look.mark = cleanMark(mark.value); changed(); drawDesk(true); };
  smile.type = 'button'; smile.title = 'Choisir un émoji'; smile.setAttribute('aria-label', smile.title); setIcon(smile, 'mood', 20);
  smile.onclick = (ev) => openPicker(ev, (menu) => buildEmojiPicker(menu, (e) => { look.mark = cleanMark(e); changed(); closeMenu(); drawDesk(true); }));
  side.append(mark, smile);
  deskRow(g, 'Texte de ma pastille', 'Une ou deux lettres, ou un émoji. Vide : la première lettre du pseudo', side, { wide: true });
  if (!S.looks) deskNote(box, "Ce serveur ne montre pas encore les apparences : il faut qu'il passe à la 0.19.");
}
// Icônes possibles d'un rôle, puis tous les émojis.
function rolePicker(menu, key, staff, color, chosen) {
  const page = el('div', 'role-icons'), row = el('div', 'row'), grid = el('div', 'grid');
  row.append(deskButton('Sans icône', '', () => chosen('none')));
  if (staff) row.append(deskButton("Celle d'origine", '', () => chosen('')));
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
const PREF_PAGES = {
  profile(box, d) {
    const me = S.clients.get(S.me) || { nickname: '?' }, next = d.now, g = deskGroup(box), line = el('div', 'desk-media'), side = el('div'), row = el('div', 'row'), file = el('input');
    const face = initialsBadge(me.nickname, 88, false, S.look);
    if (next.data) { const img = el('img'); img.alt = ''; img.src = next.data; face.append(img); }
    file.type = 'file'; file.accept = 'image/*'; file.hidden = true;
    const pick = deskButton(next.data ? "Changer l'image" : 'Choisir une image', 'imageAdd', () => file.click());
    pick.title = 'Elle est recadrée au centre, en carré.';
    file.onchange = async () => {
      const f = file.files[0]; file.value = '';
      if (!f) return;
      try { Object.assign(next, await prepareAvatar(f)); drawDesk(true); } catch (e) { toast(`Image refusée : ${e.message || e}`, { error: true }); }
    };
    row.append(pick, file);
    if (next.data) row.append(deskButton('Retirer', 'delete', () => { next.avatar = next.data = ''; drawDesk(true); }, 'danger'));
    side.append(el('div', 'strong clip', me.nickname), row);
    line.append(face, side); g.append(line);
    deskRow(g, 'Pseudo', `#${tagOf(me.identity || '')}`, deskButton('Changer…', 'edit', () => { d.close(); renameDialog(); }));
    lookPage(box, me.nickname);
    deskText(box, 'À propos de moi', '', next.about, 190, 3, '', (v) => { next.about = v; });
    if (S.twitch) {
      box.append(el('h3', '', 'Ma chaîne Twitch'), el('div', 'muted small', 'Quand vous êtes en direct, les autres peuvent regarder votre stream dans Zogmate.'));
      const input = el('input'); input.maxLength = 80; input.value = next.twitch; input.placeholder = 'Nom ou adresse de la chaîne'; input.setAttribute('aria-label', 'Ma chaîne Twitch'); input.spellcheck = false;
      input.oninput = () => { next.twitch = input.value; deskFoot(); };
      box.append(input);
    }
    if (!S.social) deskNote(box, "Ce serveur utilise une version de Zogmate sans profils : il faut qu'il passe à la 0.13.");
  },
  voice(box) {
    const s = S.settings, g = deskGroup(box, 'Me faire entendre');
    const redraw = (key) => (v) => { setPref(key, v); renderButtons(); setTimeout(() => drawDesk(true), 0); };
    deskPick(g, "Mon micro s'ouvre", '', [['vad', 'Quand je parle'], ['ptt', 'Avec une touche'], ['always', 'Toujours']], s.mode, redraw('mode'));
    if (s.mode === 'vad') deskPick(g, 'Activation vocale', GATES.find(([v]) => v === (s.gate || 'hybrid'))[2], GATES, s.gate || 'hybrid', redraw('gate'));
    if (s.mode === 'vad' && s.gate !== 'voice') deskSlide(g, 'Seuil de déclenchement', 'Plus bas : une voix douce suffit. Plus haut : les bruits ne passent pas', s.threshold, [-70, -10], ' dB', (v) => { setPref('threshold', v); renderButtons(); });
    if (s.mode === 'ptt' && !phone()) {
      const ptt = el('input'); ptt.readOnly = true; ptt.value = s.pttKey; ptt.setAttribute('aria-label', 'Touche pour parler');
      ptt.onkeydown = (e) => { if (e.key === 'Tab' || e.key === 'Escape') return; e.preventDefault(); e.stopPropagation(); ptt.value = keyName(e); setPref('pttKey', ptt.value); renderButtons(); };
      deskRow(g, 'Touche pour parler', 'Cliquez, puis appuyez sur la touche. La page doit être au premier plan', ptt);
    }
    deskSlide(g, 'Volume de mon micro', '0 : tel que votre appareil le donne', s.micGain || 0, [-15, 30], ' dB', (v) => { setPref('micGain', v); applyMicGain(); }, 0.5);
    deskRow(g, 'Test et réglage du micro', "Entendez-vous en direct et ajustez l'activation de votre voix", deskButton('Régler mon micro', 'mic', () => { desk.close(); openCalibration(); }));
    const t = deskGroup(box, 'Traitement de ma voix');
    const remake = (key) => async (v) => { setPref(key, v); if (mic) { stopMic(); await startMic(); renderButtons(); } };
    deskToggle(t, 'Éliminer le bruit de fond', 'Clavier, ventilateur, souffle. Fait par votre navigateur', s.denoise !== false, remake('denoise'));
    deskToggle(t, "Annuler l'écho", 'Retire de votre micro les voix que jouent vos haut-parleurs', s.echo !== false, remake('echo'));
    deskToggle(t, 'Baisser les autres quand je parle', "Utile sur haut-parleurs, si on s'entend encore chez vous", !!s.duck, (v) => { setPref('duck', v); duck(); }, { redraw: true });
    if (s.duck) deskSlide(t, 'De combien', '', s.duckDb || 10, [3, 30], ' dB', (v) => { setPref('duckDb', v); duck(); });
    const o = deskGroup(box, 'Entendre les autres');
    const vol = (key) => (v) => { setPref(key, v); applyVolumes(); };
    deskSlide(o, 'Volume général', '', s.volume, [0, 200], ' %', vol('volume'));
    deskSlide(o, 'Volume des voix', "Toutes les personnes d'un coup, sans toucher au son des partages d'écran", s.voices, [0, 200], ' %', vol('voices'));
    deskToggle(o, 'Même volume pour tout le monde', "Baisse ceux qui sont trop forts et remonte ceux qu'on entend mal", s.evenVoices !== false, vol('evenVoices'));
  },
  share(box) {
    const g = deskGroup(box), set = (key) => (v) => { setPref(key, v); if (share) share.worker.postMessage({ opts: shareOpts() }); };
    deskPick(g, 'Résolution', 'Écran : sa taille réelle, plus nette mais plus lourde', [[720, '720p'], [1080, '1080p'], [1440, '1440p'], [0, 'Écran']], S.settings.shareHeight, set('shareHeight'));
    deskPick(g, 'Images par seconde', "Plus il y en a, plus c'est fluide et plus il faut de débit", [[10, '10'], [15, '15'], [30, '30']], S.settings.shareFps, set('shareFps'));
  },
  look(box) {
    box.append(el('h3', '', 'Thème'));
    const grid = el('div', 'swatches');
    for (const [id, name] of THEMES) {
      const b = el('button', 'swatch' + (S.settings.theme === id ? ' on' : ''));
      b.type = 'button'; b.dataset.theme = id; b.append(el('i'), name);
      b.onclick = () => { setPref('theme', id); applyTheme(); for (const x of grid.children) x.classList.toggle('on', x === b); renderChat(); };
      grid.append(b);
    }
    box.append(grid);
  },
  sounds(box) {
    const s = S.settings, g = deskGroup(box);
    deskToggle(g, 'Activer les sons', '', s.sounds, (on) => setPref('sounds', on), { redraw: true });
    deskToggle(g, 'Une voix annonce les évènements', 'Comme sur TeamSpeak. Les messages et les pokes gardent leur son.', !!s.soundVoice, (on) => setPref('soundVoice', on), { off: !s.sounds });
    const q = deskGroup(box, 'Aucun son de notification');
    deskToggle(q, "Quand j'ai coupé le son", '', s.quietDeaf !== false, (on) => setPref('quietDeaf', on), { off: !s.sounds });
    if (canShare()) deskToggle(q, 'Quand je partage mon écran', 'Vos spectateurs ne les entendent pas non plus', s.quietLive !== false, (on) => setPref('quietLive', on), { off: !s.sounds });
    deskNote(box, 'Couper ou rouvrir votre micro et votre son garde sa confirmation sonore.');
    box.append(el('h3', '', 'Écouter chaque son'));
    const listen = el('div', 'sound-tests');
    for (const [kind, name] of SOUND_TESTS) { const b = el('button', 'small', name); b.type = 'button'; b.onclick = () => beep(kind, true); listen.append(b); }
    box.append(listen);
  },
  pokes(box) {
    const s = S.settings, g = deskGroup(box);
    deskToggle(g, 'Accepter les pokes', 'Sinon, personne ne peut vous poker', s.pokes, (on) => { setPref('pokes', on); send({ SetPrefs: { accept_pokes: on } }); }, { redraw: true });
    deskToggle(g, "Lire à voix haute le message d'un poke", "Quand celui qui vous poke l'a demandé", s.pokeSpeech !== false, (on) => setPref('pokeSpeech', on), { off: !s.pokes });
    const b = deskGroup(box, 'Personnes bloquées'), all = Object.entries(S.blocked);
    for (const [identity, x] of all) {
      const what = x.pokes && x.whispers ? 'Pokes et chuchotements' : x.pokes ? 'Pokes' : 'Chuchotements';
      deskRow(b, x.name, `#${tagOf(identity)} · ${what}`, deskButton('Débloquer', '', () => { setBlock(identity, x.name, { pokes: false, whispers: false }); drawDesk(true); }));
    }
    if (!all.length) deskNote(b, "Personne. Un clic droit sur quelqu'un permet de bloquer ses pokes ou ses chuchotements.");
  },
  keys(box) {
    const taken = () => { toast('Cette touche sert déjà à parler : choisissez-en une autre.', { error: true }); drawDesk(true); };
    deskNote(box, 'Une touche, ou deux ensemble. Cliquez dans la case, puis appuyez. Retour arrière pour aucune.');
    const g = deskGroup(box);
    for (const [name, label] of SHORTCUTS) {
      const input = comboInput(S.shortcuts[name], () => { if (usesTalkKey(input.combo)) return taken(); saveShortcut(name, input.combo); drawDesk(true); });
      input.placeholder = 'aucune'; input.setAttribute('aria-label', label);
      deskRow(g, label, '', input);
    }
    const w = deskGroup(box, 'Chuchoter');
    const reply = comboInput(S.settings.replyKey, () => {
      if (usesTalkKey(reply.combo)) return taken();
      if (reply.combo) saveWhisperKey('', reply.combo);
      setPref('replyKey', reply.combo); drawDesk(true);
    });
    reply.placeholder = 'aucune'; reply.setAttribute('aria-label', 'Répondre à qui vient de me chuchoter');
    deskRow(w, 'Répondre à qui vient de me chuchoter', '', reply);
    for (const [identity, k] of Object.entries(S.whisperKeys)) {
      const side = el('div', 'slide'), x = el('button', 'ghost sq'); x.type = 'button'; x.title = 'Retirer cette touche'; x.setAttribute('aria-label', x.title); setIcon(x, 'close', 15);
      x.onclick = () => { saveWhisperKey(identity, '', ''); drawDesk(true); };
      side.append(el('span', 'strong', showCombo(k.key)), x);
      deskRow(w, k.name, '', side, { icon: 'whisper' });
    }
    deskNote(box, "Pour chuchoter à quelqu'un d'autre : clic droit sur cette personne, « Touche pour chuchoter… ».");
  },
};
$('btn-settings').onclick = () => openSettings();

// Messages privés gardés dans ce navigateur, le temps convenu à deux : même
// règle que `keep.rs`. Rien n'est gardé sans l'accord des deux personnes, et la
// durée la plus courte l'emporte. Le serveur ne fait que transmettre.
'use strict';

const KEEP = 'zog.prives.', KEEP_DAYS = [0, 1, 7, 30, 365], MAX_KEPT = 1000, MAX_FORGET = 200;
const agreedDays = (mine, theirs) => Math.min(mine, theirs, 365);
const unixNow = () => Math.floor(Date.now() / 1000);
const daySpan = (n) => (n === 1 ? tr('1 jour') : n === 365 ? tr('1 an') : tr`${n} jours`);
const lateFor = (days, now) => (l) => l.time + days * 86400 <= now;

const keep = {
  on: false,
  // Durée annoncée par chaque personne présente, depuis cette connexion.
  live: new Map(),
  // Toujours relue : la page peut être ouverte dans deux onglets.
  key: (identity) => `${KEEP}${S.tag}.${identity}`,
  read(identity) { try { return JSON.parse(localStorage.getItem(keep.key(identity))); } catch { return null; } },
  blank: (identity, name) => ({ tag: S.tag, identity, name, mine: 0, theirs: 0, closed: false, forget: [], lines: [] }),
  write(r, key = keep.key(r.identity)) {
    if (r.lines.length > MAX_KEPT) r.lines.splice(0, r.lines.length - MAX_KEPT);
    for (;;) {
      try { localStorage.setItem(key, JSON.stringify(r)); return; } catch (e) {
        // Plus de place : les plus anciens partent, jamais le choix lui-même.
        if (!r.lines.length) { log('messages privés non enregistrés :', e); try { localStorage.removeItem(key); } catch { /* stockage indisponible */ } return; }
        r.lines.splice(0, Math.ceil(r.lines.length / 2));
      }
    }
  },
  all() {
    const out = [];
    try {
      for (let i = 0; i < localStorage.length; i++) {
        const key = localStorage.key(i);
        if (!key.startsWith(KEEP)) continue;
        try { out.push([key, JSON.parse(localStorage.getItem(key))]); } catch { /* illisible */ }
      }
    } catch { /* stockage indisponible */ }
    return out;
  },
  here: () => keep.all().map(([, r]) => r).filter((r) => r.tag === S.tag),
  // Retire ce qui a fait son temps ; rend les messages retirés.
  expire(r, now = unixNow()) {
    const late = lateFor(agreedDays(r.mine, r.theirs), now), gone = r.lines.filter(late).map((l) => l.id);
    r.lines = r.lines.filter((l) => !late(l));
    r.forget = r.forget.filter(([, time]) => time + 365 * 86400 > now);
    return gone;
  },
  purge() {
    const gone = [];
    for (const [key, r] of keep.all()) { const ids = keep.expire(r); if (ids.length) { keep.write(r, key); if (r.tag === S.tag) gone.push(...ids); } }
    return gone;
  },
  // Garde un message qui vient d'arriver, si on en est convenus.
  save(key, m) {
    const other = +key.slice(1), c = S.clients.get(other), k = S.marks.get(m.id);
    if (!keep.on || !c || other === S.me || c.identity === S.identity || (k && k.until)) return;
    const r = keep.read(c.identity);
    if (!r || !agreedDays(r.mine, keep.live.get(other) || 0) || r.lines.some((l) => l.id === m.id)) return;
    r.lines.push({ id: m.id, time: m.time, mine: m.from === S.me, name: m.from_name, text: m.text, file: m.file || null, sensitive: !!(k && k.sensitive), edited: false });
    keep.write(r);
  },
  change(id, fn) { if (keep.on) for (const r of keep.here()) if (r.lines.some((l) => l.id === id)) { fn(r); keep.write(r); } },
  remove(id) { keep.change(id, (r) => { r.lines = r.lines.filter((l) => l.id !== id); }); },
  edit(id, text) { keep.change(id, (r) => { for (const l of r.lines) if (l.id === id) { l.text = text; l.edited = true; } }); },
  setClosed(identity, closed) {
    const r = keep.on && identity ? keep.read(identity) : null;
    if (r && r.closed !== closed) { r.closed = closed; keep.write(r); }
  },
  announce(c) {
    const r = keep.on && c && c.id !== S.me ? keep.read(c.identity) : null;
    if (r) send({ KeepPrivate: { client: c.id, days: r.mine, forget: r.forget.slice(-MAX_FORGET).map(([id]) => id) } });
  },
  // Le serveur a fini de se décrire.
  open() {
    keep.live.clear();
    keep.on = S.protocol >= 24 && !!S.tag;
    if (!keep.on) return;
    keep.purge();
    let absent = 0xE0000000;
    const list = keep.here().filter((r) => !r.closed && r.lines.length).sort((a, b) => a.name.localeCompare(b.name));
    for (const r of list) {
      const there = S.dms.find((k) => (S.dmMeta.get(k) || {}).identity === r.identity);
      const c = [...S.clients.values()].find((x) => x.identity === r.identity && x.id !== S.me);
      keep.restore(there || 'd' + (c ? c.id : absent++), r.identity);
    }
    for (const c of S.clients.values()) keep.announce(c);
    renderTabs(); renderChat();
  },
  // Remet dans une conversation ce qui en est gardé, sans doubler ce qui y est.
  restore(key, identity) {
    const r = keep.on && identity ? keep.read(identity) : null;
    if (!r || !r.lines.length) return;
    if (!S.dms.includes(key)) S.dms.push(key);
    if (!S.dmMeta.has(key)) S.dmMeta.set(key, { name: r.name, identity });
    const lines = S.chats.get(key) || [], shown = new Set(lines.map((m) => m.id)), other = +key.slice(1);
    const missing = r.lines.filter((l) => !shown.has(l.id)).map((l) => {
      if (l.sensitive && !S.marks.has(l.id)) S.marks.set(l.id, { until: 0, sensitive: true, shown: false });
      if (l.edited) S.edited.add(l.id);
      return { id: l.id, time: l.time, from: l.mine ? S.me : other, from_name: l.name, from_identity: l.mine ? S.identity : identity, target: { Client: l.mine ? other : S.me }, text: l.text, file: l.file };
    });
    S.chats.set(key, [...missing, ...lines]);
  },
  heard({ from, days, forget }) {
    const c = S.clients.get(from);
    if (!keep.on || !c || !c.identity || c.identity === S.identity) return;
    keep.live.set(from, days);
    const r = keep.read(c.identity) || keep.blank(c.identity, c.nickname), before = r.theirs;
    r.name = c.nickname; r.theirs = days;
    // On ne retire que les siens : personne n'efface mes messages.
    const theirs = (l) => !l.mine && forget.includes(l.id), gone = r.lines.filter(theirs).map((l) => l.id);
    r.lines = r.lines.filter((l) => !theirs(l));
    gone.push(...keep.expire(r));
    keep.write(r);
    if (before !== days) {
      const text = days && r.mine ? tr`Vos messages privés avec ${c.nickname} sont sauvegardés ${daySpan(agreedDays(r.mine, days))}`
        : days ? tr`${c.nickname} propose de sauvegarder vos messages privés ${daySpan(days)}. Rien n'est gardé sans ton accord.`
          : r.mine ? tr`${c.nickname} ne veut plus garder vos messages : ils sont effacés des deux côtés` : '';
      const key = 'd' + from;
      if (text && S.dms.includes(key)) sys(key, text); else if (text) toast(text, { long: true });
    }
    for (const id of gone) dropMessage(id);
    renderKeep();
  },
  choose(key, days) {
    const who = keep.person(key);
    if (!who) return;
    const r = keep.read(who.identity) || keep.blank(who.identity, who.name);
    r.mine = days;
    const gone = keep.expire(r);
    keep.write(r);
    for (const id of gone) dropMessage(id);
    keep.announce(S.clients.get(+key.slice(1)));
    renderKeep();
  },
  // Supprime un de mes messages, chez moi et chez l'autre.
  drop(id) {
    const r = keep.on && keep.here().find((x) => x.lines.some((l) => l.id === id && l.mine));
    if (!r) { send({ DeleteMessage: { id } }); return; }
    r.forget.push([id, r.lines.find((l) => l.id === id).time]);
    r.lines = r.lines.filter((l) => l.id !== id);
    keep.write(r);
    dropMessage(id);
    const there = [...S.clients.values()].filter((c) => c.identity === r.identity);
    for (const c of there) keep.announce(c);
    // Absente, elle l'apprendra en revenant ; le serveur efface tout de suite
    // ce qu'il en a encore.
    if (!there.length) send({ KeepPrivate: { client: 0, days: 0, forget: [id] } });
  },
  person(key) {
    if (!keep.on || key[0] !== 'd' || +key.slice(1) === S.me) return null;
    const c = S.clients.get(+key.slice(1)), meta = S.dmMeta.get(key) || {};
    const identity = (c || meta).identity;
    return identity && identity !== S.identity ? { identity, name: c ? c.nickname : meta.name, here: !!c } : null;
  },
};

// Bandeau d'une conversation privée : gardée ou non, combien de temps.
function renderKeep() {
  const box = $('keep'), who = keep.person(S.tab);
  box.hidden = !who;
  if (!who) return;
  const r = keep.read(who.identity) || keep.blank(who.identity, who.name);
  const theirs = who.here ? keep.live.get(+S.tab.slice(1)) || 0 : r.theirs, days = agreedDays(r.mine, theirs);
  const text = days ? tr`Sauvegardés ${daySpan(days)}`
    : r.mine ? tr`En attente de l'accord de ${who.name}`
      : theirs ? tr`${who.name} propose ${daySpan(theirs)}` : tr('Messages non sauvegardés');
  box.classList.toggle('on', !!(days || theirs));
  box.title = text;
  box.textContent = '';
  box.append(icon('recent', 16, days ? 'accent' : ''), el('span', 'grow clip', text), el('span', 'accent', !r.mine && theirs ? tr('Répondre') : tr('Modifier')));
}
function buildKeepMenu(menu, asked) {
  const key = S.tab, who = keep.person(key);
  if (!who) return;
  const r = keep.read(who.identity) || keep.blank(who.identity, who.name);
  menu.className = 'menu keep-menu';
  menu.textContent = '';
  const add = (glyph, label, fn, cls = '') => {
    const b = el('button', cls); b.type = 'button';
    b.append(icon(glyph, 17), el('span', '', label)); b.onclick = (e) => { e.stopPropagation(); fn(); };
    menu.append(b);
  };
  const erased = (days) => r.lines.filter(lateFor(agreedDays(days, r.theirs), unixNow())).length;
  if (asked !== undefined) {
    menu.append(el('div', 'sub', tr`Messages effacés tout de suite, chez toi et chez ${who.name} : ${erased(asked)}`));
    add('delete', tr('Effacer ces messages'), () => { closeMenu(); keep.choose(key, asked); }, 'danger');
    add('close', tr('Annuler'), () => buildKeepMenu(menu));
    return;
  }
  menu.append(el('div', 'sub muted small', tr('Sauvegarder nos messages')));
  for (const days of KEEP_DAYS) add(days ? 'recent' : 'close', days ? daySpan(days) : tr('Non'), () => {
    if (days !== r.mine && erased(days)) buildKeepMenu(menu, days); else { closeMenu(); if (days !== r.mine) keep.choose(key, days); }
  }, days === r.mine ? 'checked' : '');
  menu.append(el('hr'), el('div', 'sub muted small', tr("Il faut votre accord à tous les deux, et la durée la plus courte s'applique. Les messages restent sur vos appareils, jamais sur le serveur.")));
}
$('keep').onclick = (ev) => openPicker(ev, (menu) => buildKeepMenu(menu));
setInterval(() => { for (const id of keep.purge()) dropMessage(id); }, 60000);

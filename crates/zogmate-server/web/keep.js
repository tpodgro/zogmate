// Messages privés gardés dans ce navigateur, le temps convenu à deux : même
// règle que `keep.rs`. Rien n'est gardé sans l'accord des deux personnes, et la
// durée la plus courte l'emporte. Le serveur ne fait que transmettre.
//
// Tout est chiffré, images comprises. La clé, elle, ne peut pas être lue, même
// par cette page : le navigateur s'en sert sans jamais la montrer.
'use strict';

const KEEP = 'zog.prives.', KEEP_DAYS = [0, 1, 7, 30, 365], MAX_KEPT = 1000, MAX_FORGET = 200;
// Passé ce temps, une image est réduite. Le serveur n'a d'ordinaire plus l'originale.
const WHOLE_DAYS = 30, SMALL_SIDE = 480, LIGHT_BYTES = 65536;
const agreedDays = (mine, theirs) => Math.min(mine, theirs, 365);
const unixNow = () => Math.floor(Date.now() / 1000);
const daySpan = (n) => (n === 1 ? tr('1 jour') : n === 365 ? tr('1 an') : tr`${n} jours`);
const lateFor = (days, now) => (l) => l.time + days * 86400 <= now;
const isPicture = (file) => !!file && IMAGE_TYPES.includes(file.mime);

// Le coffre : une base du navigateur où n'entrent que des données chiffrées.
const vault = {
  db: null, key: null,
  async open() {
    const ask = indexedDB.open('zogmate-prives', 1);
    ask.onupgradeneeded = () => { for (const name of ['cles', 'fiches', 'images']) ask.result.createObjectStore(name); };
    vault.db = await new Promise((ok, no) => { ask.onsuccess = () => ok(ask.result); ask.onerror = ask.onblocked = () => no(ask.error || new Error('base occupée')); });
    vault.key = await vault.alone(async () => {
      const kept = await vault.run('cles', 'readonly', (s) => s.get('prives'));
      if (kept) return kept;
      const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
      await vault.run('cles', 'readwrite', (s) => s.put(key, 'prives'));
      return key;
    });
  },
  // Une opération sur la base ; réussie seulement une fois écrite pour de bon.
  run: (name, mode, fn) => new Promise((ok, no) => {
    const tx = vault.db.transaction(name, mode), r = fn(tx.objectStore(name));
    tx.oncomplete = () => ok(r && r.result);
    tx.onerror = tx.onabort = () => no(tx.error || (r && r.error) || new Error('écriture refusée'));
  }),
  // Un seul onglet à la fois : la page peut être ouverte dans deux onglets.
  tail: Promise.resolve(),
  alone(fn) {
    if (navigator.locks) return navigator.locks.request('zogmate-prives', fn);
    const turn = vault.tail.then(fn);
    vault.tail = turn.catch(() => {});
    return turn;
  },
  async seal(bytes) {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    return { iv, data: await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, vault.key, bytes) };
  },
  unseal: ({ iv, data }) => crypto.subtle.decrypt({ name: 'AES-GCM', iv }, vault.key, data),
  // Le nom d'une fiche ne dit pas non plus de qui elle parle.
  async name(key) {
    const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key)));
    return [...hash].map((b) => b.toString(16).padStart(2, '0')).join('');
  },
  async read(key) {
    const name = await vault.name(key), kept = await vault.run('fiches', 'readonly', (s) => s.get(name));
    return kept ? vault.parse(kept) : null;
  },
  parse: async (kept) => JSON.parse(new TextDecoder().decode(await vault.unseal(kept))),
  async write(key, r) {
    const name = await vault.name(key);
    if (r.lines.length > MAX_KEPT) keep.cut(r, (l, i) => i < r.lines.length - MAX_KEPT);
    for (;;) {
      const sealed = await vault.seal(new TextEncoder().encode(JSON.stringify(r)));
      try { await vault.run('fiches', 'readwrite', (s) => s.put(sealed, name)); return; } catch (e) {
        // Plus de place : les plus anciens partent, jamais le choix lui-même.
        if (!r.lines.length) throw e;
        const half = Math.ceil(r.lines.length / 2);
        keep.cut(r, (l, i) => i < half);
      }
    }
  },
};

// Les images des messages gardés.
const shelf = {
  // Celles du coffre : leur identifiant, et si leur vieillesse est déjà traitée.
  known: new Map(),
  // Celles qui sont déchiffrées en ce moment, les dernières vues en dernier.
  shown: new Map(),
  tried: new Set(),
  has: (id) => shelf.known.has(id),
  slot: (id, old) => (old ? 'ancienne:' : '') + id,
  async refresh() {
    const keys = await vault.run('images', 'readonly', (s) => s.getAllKeys());
    shelf.known = new Map(keys.map((k) => (k.startsWith('ancienne:') ? [k.slice(9), true] : [k, false])));
  },
  async load(id) {
    const kept = await vault.run('images', 'readonly', (s) => s.get(shelf.slot(id, shelf.known.get(id))));
    if (!kept) throw new Error('image absente du coffre');
    // Jamais un autre type : cette adresse s'ouvre avec les droits de la page.
    const type = IMAGE_TYPES.includes(kept.type) ? kept.type : 'image/png';
    return { blob: new Blob([await vault.unseal(kept)], { type }), reduced: kept.reduced };
  },
  async get(id) {
    let kept = shelf.shown.get(id);
    if (!kept) {
      const { blob, reduced } = await shelf.load(id);
      kept = shelf.shown.get(id) || { url: URL.createObjectURL(blob), type: blob.type, reduced };
    }
    shelf.shown.delete(id); shelf.shown.set(id, kept);
    if (shelf.shown.size > 60) shelf.forget(shelf.shown.keys().next().value);
    return kept;
  },
  forget(id) { const kept = shelf.shown.get(id); if (kept) { URL.revokeObjectURL(kept.url); shelf.shown.delete(id); } },
  // Montre une image : celle du coffre si elle y est, sinon celle du serveur.
  show(img, file, then) {
    if (!shelf.has(file.id)) { img.src = fileUrl(file); return; }
    const set = (kept) => { img.style.minHeight = ''; img.src = kept.url; if (then) then(kept); };
    const ready = shelf.shown.get(file.id);
    if (ready) { set(ready); return; }
    img.style.minHeight = '120px';
    shelf.waiting.set(img, () => shelf.get(file.id).then(set, () => { img.style.minHeight = ''; img.src = fileUrl(file); }));
    shelf.near.observe(img);
  },
  // On ne déchiffre que ce qu'on va voir.
  waiting: new WeakMap(),
  near: new IntersectionObserver((seen) => {
    for (const e of seen) if (e.isIntersecting) { shelf.near.unobserve(e.target); const go = shelf.waiting.get(e.target); shelf.waiting.delete(e.target); if (go) go(); }
  }, { rootMargin: '600px' }),
  async download(file) {
    try {
      const kept = await shelf.get(file.id), a = el('a');
      a.href = kept.url;
      a.download = kept.reduced ? `${file.name.replace(/\.[^.]*$/, '')}.${kept.type.slice(6).replace('jpeg', 'jpg')}` : file.name;
      a.click();
    } catch (e) { log('image gardée illisible :', e); toast(tr("Impossible d'afficher cette image."), { error: true }); }
  },
  async put(id, blob, old, reduced = false) {
    const sealed = await vault.seal(await blob.arrayBuffer());
    await vault.alone(async () => {
      // Effacée pendant ce temps, elle ne revient pas.
      if (!keep.holds(id)) return;
      await vault.run('images', 'readwrite', (s) => { s.put({ ...sealed, type: blob.type, reduced }, shelf.slot(id, old)); if (old) s.delete(id); });
      shelf.known.set(id, old);
    });
    if (old) shelf.forget(id);
    keep.tell({ images: true });
  },
  // Va chercher sur le serveur l'image d'un message gardé, tant qu'il l'a.
  async take(file) {
    if (!isPicture(file) || shelf.has(file.id) || shelf.tried.has(file.id)) return;
    shelf.tried.add(file.id);
    try {
      const r = await fetch(fileUrl(file));
      if (!r.ok) return;
      const blob = new Blob([await r.arrayBuffer()], { type: file.mime });
      await keep.settled();
      try { await shelf.put(file.id, blob, false); } catch {
        // Plus de place pour l'originale : au moins de quoi la reconnaître.
        await shelf.put(file.id, await shelf.shrink(blob), true, true);
      }
    } catch (e) { log('image privée non gardée :', e); }
  },
  async shrink(blob) {
    const bitmap = await createImageBitmap(blob), k = Math.min(1, SMALL_SIDE / Math.max(bitmap.width, bitmap.height));
    const canvas = el('canvas');
    canvas.width = Math.max(1, Math.round(bitmap.width * k)); canvas.height = Math.max(1, Math.round(bitmap.height * k));
    const g = canvas.getContext('2d');
    g.imageSmoothingQuality = 'high'; g.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    bitmap.close();
    const small = await new Promise((ok) => canvas.toBlob(ok, blob.type === 'image/jpeg' ? 'image/jpeg' : 'image/webp', 0.78));
    if (!small) throw new Error('image non réduite');
    return small;
  },
  // Les images de plus d'un mois ne gardent que de quoi les reconnaître. Un GIF
  // n'est plus qu'une image fixe.
  async tend() {
    const old = lateFor(WHOLE_DAYS, unixNow());
    for (const r of [...keep.records.values()]) for (const l of [...r.lines]) {
      if (!isPicture(l.file) || !old(l) || shelf.known.get(l.file.id) !== false) continue;
      try {
        const { blob } = await shelf.load(l.file.id);
        const small = blob.size > LIGHT_BYTES ? await shelf.shrink(blob) : blob, better = small.size < blob.size;
        await shelf.put(l.file.id, better ? small : blob, true, better);
      } catch (e) { log('image privée non réduite :', e); }
    }
  },
  drop(ids) {
    const mine = ids.filter(shelf.has);
    for (const id of mine) { shelf.known.delete(id); shelf.forget(id); }
    if (mine.length) vault.run('images', 'readwrite', (s) => { for (const id of mine) { s.delete(id); s.delete(shelf.slot(id, true)); } }).then(() => keep.tell({ images: true }), (e) => log('image privée non effacée :', e));
  },
};

const keep = {
  on: false,
  // Toutes les conversations gardées, déchiffrées : serveur et identité → fiche.
  records: new Map(),
  // Durée annoncée par chaque personne présente, depuis cette connexion.
  live: new Map(),
  // Ce qui arrive avant que le coffre soit ouvert.
  early: null, turn: 0,
  key: (r) => `${r.tag}.${r.identity}`,
  read: (identity) => keep.records.get(`${S.tag}.${identity}`) || null,
  blank: (identity, name) => ({ tag: S.tag, identity, name, mine: 0, theirs: 0, closed: false, forget: [], lines: [] }),
  here: () => [...keep.records.values()].filter((r) => r.tag === S.tag),
  holds: (id) => [...keep.records.values()].some((r) => r.lines.some((l) => l.file && l.file.id === id)),
  // Change une fiche : ici tout de suite, puis dans le coffre, sur ce qu'il
  // contient à ce moment-là. `fn` passe donc deux fois.
  saving: new Map(), last: Promise.resolve(),
  change(r, fn) {
    const key = keep.key(r), first = keep.records.has(key) ? '' : JSON.stringify(r);
    keep.records.set(key, r);
    const out = fn(r);
    keep.saving.set(key, (keep.saving.get(key) || 0) + 1);
    keep.last = keep.last.then(() => vault.alone(async () => {
      const kept = (await vault.read(key)) || JSON.parse(first || JSON.stringify(keep.records.get(key)));
      fn(kept);
      await vault.write(key, kept);
      return kept;
    })).then((kept) => { if (keep.saving.get(key) === 1) keep.records.set(key, kept); }, (e) => log('messages privés non enregistrés :', e))
      .then(() => { keep.saving.set(key, keep.saving.get(key) - 1); keep.tell({ key }); });
    return out;
  },
  settled: () => keep.last,
  // Prévient les autres onglets, qui relisent.
  others: window.BroadcastChannel ? new BroadcastChannel('zogmate-prives') : null,
  tell(what) { if (keep.others) keep.others.postMessage(what); },
  async told({ key, images }) {
    if (!vault.key) return;
    if (images) await shelf.refresh();
    if (key && !keep.saving.get(key)) { const r = await vault.read(key); if (r && !keep.saving.get(key)) { keep.records.set(key, r); renderKeep(); } }
  },
  // Retire des messages, avec leurs images ; rend ceux qui sont partis.
  cut(r, leaves) {
    const gone = r.lines.filter(leaves);
    if (gone.length) { r.lines = r.lines.filter((l) => !gone.includes(l)); shelf.drop(gone.filter((l) => l.file).map((l) => l.file.id)); }
    return gone.map((l) => l.id);
  },
  // Retire ce qui a fait son temps ; rend les messages retirés.
  expire(r, now = unixNow()) {
    r.forget = r.forget.filter(([, time]) => time + 365 * 86400 > now);
    return keep.cut(r, lateFor(agreedDays(r.mine, r.theirs), now));
  },
  purge() {
    const gone = [];
    for (const r of [...keep.records.values()]) {
      if (!r.lines.some(lateFor(agreedDays(r.mine, r.theirs), unixNow()))) continue;
      const ids = keep.change(r, (x) => keep.expire(x));
      if (r.tag === S.tag) gone.push(...ids);
    }
    return gone;
  },
  // Au chargement de la page.
  async load() {
    await vault.open();
    await vault.alone(keep.takeIn);
    let whole = true;
    for (const kept of await vault.run('fiches', 'readonly', (s) => s.getAll())) {
      try { const r = await vault.parse(kept); keep.records.set(keep.key(r), r); } catch (e) { whole = false; log('fiche privée illisible :', e); }
    }
    await shelf.refresh();
    keep.purge();
    // Une fiche illisible parle peut-être de ces images : on n'y touche pas.
    if (whole) shelf.drop([...shelf.known.keys()].filter((id) => !keep.holds(id)));
    if (keep.others) keep.others.onmessage = (e) => keep.told(e.data).catch((x) => log('coffre :', x));
    shelf.tend();
  },
  // Jusqu'à la 0.28, les conversations étaient écrites en clair dans le stockage
  // local, et le passage d'une adresse à l'autre peut encore en amener.
  async takeIn() {
    const keys = Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i)).filter((k) => k.startsWith(KEEP));
    for (const at of keys) {
      let r;
      try { r = JSON.parse(localStorage.getItem(at)); } catch { continue; }
      if (!r || !r.identity || !Array.isArray(r.lines)) continue;
      const kept = await vault.read(keep.key(r));
      if (kept) { kept.lines = [...r.lines.filter((l) => !kept.lines.some((x) => x.id === l.id)), ...kept.lines].sort((a, b) => a.time - b.time); r = kept; }
      await vault.write(keep.key(r), r);
      localStorage.removeItem(at);
    }
  },
  // Garde un message qui vient d'arriver, si on en est convenus.
  save(key, m) {
    if (keep.early) { keep.early.push(() => keep.save(key, m)); return; }
    const other = +key.slice(1), c = S.clients.get(other) || S.dmMeta.get(key), k = S.marks.get(m.id);
    if (!keep.on || !c || other === S.me || c.identity === S.identity || (k && k.until)) return;
    const r = keep.read(c.identity);
    if (!r || !agreedDays(r.mine, S.clients.has(other) ? keep.live.get(other) || 0 : r.theirs) || r.lines.some((l) => l.id === m.id)) return;
    const line = { id: m.id, time: m.time, mine: m.from === S.me, name: m.from_name, text: m.text, file: m.file || null, sensitive: !!(k && k.sensitive), edited: false };
    keep.change(r, (x) => { if (!x.lines.some((l) => l.id === line.id)) x.lines.push({ ...line }); });
    // Gardée aussi longtemps que son message : le serveur, lui, l'effacera.
    shelf.take(m.file);
  },
  each(id, fn) { if (keep.on) for (const r of keep.here()) if (r.lines.some((l) => l.id === id)) keep.change(r, fn); },
  remove(id) { keep.each(id, (r) => { keep.cut(r, (l) => l.id === id); }); },
  edit(id, text) { keep.each(id, (r) => { for (const l of r.lines) if (l.id === id) { l.text = text; l.edited = true; } }); },
  setClosed(identity, closed) {
    const r = keep.on && identity ? keep.read(identity) : null;
    if (r && r.closed !== closed) keep.change(r, (x) => { x.closed = closed; });
  },
  announce(c) {
    const r = keep.on && c && c.id !== S.me ? keep.read(c.identity) : null;
    // Sans choix de ma part, je me tais : « 0 jour » effacerait chez l'autre ce
    // qu'il garde d'accord avec un autre de mes appareils.
    if (r && (r.mine || r.chosen)) send({ KeepPrivate: { client: c.id, days: r.mine, forget: r.forget.slice(-MAX_FORGET).map(([id]) => id) } });
  },
  close() { keep.on = false; keep.early = null; keep.turn++; },
  // Le serveur a fini de se décrire.
  async open() {
    keep.close();
    keep.live.clear();
    if (S.protocol < 24 || !S.tag) return;
    const turn = keep.turn;
    keep.early = [];
    await keep.ready;
    if (turn !== keep.turn) return;
    const early = keep.early;
    keep.early = null;
    // Sans coffre, rien n'est gardé : jamais en clair.
    if (!vault.key) return;
    keep.on = true;
    keep.purge();
    let absent = 0xE0000000;
    const list = keep.here().filter((r) => !r.closed && r.lines.length).sort((a, b) => a.name.localeCompare(b.name));
    for (const r of list) {
      const there = S.dms.find((k) => (S.dmMeta.get(k) || {}).identity === r.identity);
      const c = [...S.clients.values()].find((x) => x.identity === r.identity && x.id !== S.me);
      keep.restore(there || 'd' + (c ? c.id : absent++), r.identity);
    }
    for (const c of S.clients.values()) keep.announce(c);
    renderTabs(); renderChat(); renderKeep();
    for (const fn of early) fn();
    // Images de messages gardés qui ne sont pas encore ici.
    const old = lateFor(WHOLE_DAYS, unixNow());
    for (const r of keep.here()) for (const l of [...r.lines]) if (l.file && !old(l) && turn === keep.turn) await shelf.take(l.file);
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
  heard(v) {
    if (keep.early) { keep.early.push(() => keep.heard(v)); return; }
    const { from, days, forget } = v;
    const c = S.clients.get(from);
    if (!keep.on || !c || !c.identity || c.identity === S.identity) return;
    keep.live.set(from, days);
    const r = keep.read(c.identity) || keep.blank(c.identity, c.nickname), before = r.theirs;
    const name = c.nickname;
    const gone = keep.change(r, (x) => {
      x.name = name; x.theirs = days;
      // On ne retire que les siens : personne n'efface mes messages.
      return [...keep.cut(x, (l) => !l.mine && forget.includes(l.id)), ...keep.expire(x)];
    });
    if (before !== days) {
      const text = !days ? (r.mine ? tr`${name} ne veut plus garder vos messages : ils sont effacés des deux côtés` : '')
        : !r.mine ? tr`${name} propose de sauvegarder vos messages privés ${daySpan(days)}. Rien n'est gardé sans ton accord.`
          : days > r.mine ? tr`${name} propose de sauvegarder vos messages privés ${daySpan(days)}. Sans ton accord, ça reste ${daySpan(r.mine)}.`
            : tr`Vos messages privés avec ${name} sont sauvegardés ${daySpan(days)}`;
      if (text) keep.notice('d' + from, text);
    }
    for (const id of gone) dropMessage(id);
    renderKeep();
  },
  // Annoncé comme un message privé : dans la conversation si elle est ouverte,
  // et par une alerte si on ne l'a pas sous les yeux.
  notice(key, text) {
    const open = S.dms.includes(key), away = key !== S.tab || chatHidden();
    const unseen = away || !lookingAtEnd();
    if (open) sys(key, text);
    if (unseen) {
      if (open) S.unread.set(key, (S.unread.get(key) || 0) + 1);
      beep('private');
    }
    if (away) {
      const to = { long: true, tab: key, go: () => openDm(+key.slice(1)) };
      // Sans alerte ni conversation ouverte, rien d'autre ne le dirait.
      if (open || alerting('private')) alertOf('private', key, text, to); else toast(text, to);
    }
    renderTabs();
  },
  choose(key, days) {
    const who = keep.person(key);
    if (!who) return;
    const r = keep.read(who.identity) || keep.blank(who.identity, who.name);
    const gone = keep.change(r, (x) => { x.mine = days; x.chosen = unixNow(); return keep.expire(x); });
    // Que le navigateur n'efface pas ces copies de lui-même quand il manque de place.
    if (days && navigator.storage && navigator.storage.persist) navigator.storage.persist().catch(() => {});
    for (const id of gone) dropMessage(id);
    keep.announce(S.clients.get(+key.slice(1)));
    renderKeep();
  },
  // Supprime un de mes messages, chez moi et chez l'autre.
  drop(id) {
    const r = keep.on && keep.here().find((x) => x.lines.some((l) => l.id === id && l.mine));
    if (!r) { send({ DeleteMessage: { id } }); return; }
    const { time } = r.lines.find((l) => l.id === id);
    keep.change(r, (x) => { x.forget.push([id, time]); keep.cut(x, (l) => l.id === id); });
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
  const text = days && theirs > r.mine ? tr`Sauvegardés ${daySpan(days)}. ${who.name} propose ${daySpan(theirs)}`
    : days ? tr`Sauvegardés ${daySpan(days)}`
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
  menu.append(el('hr'), el('div', 'sub muted small', tr("Il faut votre accord à tous les deux, et la durée la plus courte s'applique. Les messages restent sur vos appareils, jamais sur le serveur. Ils y sont chiffrés, images comprises ; après 30 jours, les images sont réduites.")));
}
$('keep').onclick = (ev) => openPicker(ev, (menu) => buildKeepMenu(menu));
setInterval(() => { for (const id of keep.purge()) dropMessage(id); }, 60000);
setInterval(() => shelf.tend(), 6 * 3600000);
// Sans coffre (navigation privée de certains navigateurs), rien n'est gardé.
keep.ready = keep.load().catch((e) => { vault.key = null; log('messages privés : coffre indisponible :', e); });

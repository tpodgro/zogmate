// Le centre de notifications : la cloche garde ce que les bulles ont annoncé, pour
// retrouver ce à côté de quoi on est passé. Ce qu'on enlève de sa liste reste dans
// l'historique, une page à part. `bell.rs` fait la même chose dans l'application. Rien
// n'est gardé une fois la page fermée.
'use strict';

const bell = {
  notes: [], // la plus récente d'abord
  MOST: 100,
  rung: 0, // pour combien de nouveautés elle a sonné
  box: null, // la liste, tant qu'elle est ouverte
  page: null, // l'historique, de même

  // L'historique se ferme de bien des façons : on regarde s'il est encore là.
  paged: () => !!bell.page && bell.page.isConnected && !$('modal').hidden,

  away: () => document.hidden || !document.hasFocus(),
  unseen: () => bell.notes.filter((n) => !n.seen),
  // La même chose s'est-elle déjà produite ? Une seule ligne suffit alors.
  repeats: (n, old) => n.alert === old.alert && n.who === old.who && (n.text === old.text || !!n.who || n.alert.startsWith('game')),
  add(n) {
    n = { alert: '', who: '', tab: '', message: '', go: null, at: Date.now() / 1000, times: 1, seen: false, fresh: false, away: false, ...n };
    const at = bell.notes.findIndex((old) => !old.seen && bell.repeats(n, old));
    if (at >= 0) { n.times = bell.notes.splice(at, 1)[0].times + 1; n.seen = false; }
    // Déjà vue, elle laisse sa place dans la cloche et reste dans l'historique, sauf si
    // elle disait la même chose.
    bell.notes = bell.notes.filter((old) => !(bell.repeats(n, old) && old.text === n.text));
    for (const old of bell.notes) if (bell.repeats(n, old)) old.away = true;
    bell.notes.unshift(n);
    // Les plus anciennes déjà vues s'en vont d'abord.
    while (bell.notes.length > bell.MOST) {
      const old = bell.notes.findLastIndex((x) => x.seen && !x.fresh);
      bell.notes.splice(old, 1);
    }
    bell.render();
  },
  // Une alerte, même si sa bulle est coupée quand elle s'adresse à moi. Ce qui est
  // fréquent n'allume la cloche que si je n'étais pas là.
  alert(kind, who, text, opts) {
    const toMe = ALERTS[kind][1];
    if (!toMe && !alerting(kind)) return;
    bell.add({ alert: kind, who: String(who), text, icon: ALERTS[kind][0], go: opts.go, tab: opts.tab || '', message: String(opts.message || ''), seen: !toMe && !bell.away() });
  },
  // Un simple message : une erreur, ou ce qui s'est dit en mon absence.
  toast(text, opts) {
    if ($('app').hidden || !opts.error && (!bell.away() || !opts.go)) return;
    bell.add({ text, icon: 'info', error: !!opts.error, go: opts.go, tab: opts.tab || '', seen: !bell.away() });
  },
  // Ce que montre la liste ou l'historique est vu si je suis là pour le voir, et y
  // reste marqué jusqu'à ce qu'il se ferme.
  look() {
    const open = bell.box || bell.paged();
    for (const n of bell.notes) {
      if (!open) n.fresh = false;
      else if (!n.seen && !bell.away()) n.seen = n.fresh = true;
    }
  },
  see(which) {
    let news = false;
    for (const n of bell.notes) if (!n.seen && which(n)) n.seen = news = true;
    if (news) bell.render();
  },
  // Ce qu'elles annonçaient n'est plus vrai.
  drop(stale) {
    const kept = bell.notes.filter((n) => !stale(n));
    if (kept.length !== bell.notes.length) { bell.notes = kept; bell.render(); }
  },
  // Les numéros des gens et des parties changent à chaque connexion. Un message
  // dans un canal garde le sien ; un message éphémère, dont on ne saura plus la
  // fin, s'en va tout de suite.
  leave() {
    const passing = (id) => { const k = S.marks.get(+id); return !!k && !!k.until; };
    bell.notes = bell.notes.filter((n) => !n.alert.startsWith('game') && !(n.message && passing(n.message)));
    for (const n of bell.notes) {
      if (!(n.message && n.tab[0] !== 'd') && (n.tab || n.go !== toFriends.go)) n.go = null;
      n.alert = n.who = '';
    }
    bell.render();
  },

  open(ev) {
    bell.look(); // un historique refermé ne marque plus rien
    const phoned = phone(), r = $('btn-bell').getBoundingClientRect();
    bell.box = el('div', 'bell-list');
    openMenu(phoned ? { clientX: 0, clientY: innerHeight } : { clientX: r.right + 10, clientY: r.bottom }, (m) => m.node(bell.box));
    $('menu').classList.add('bell-menu');
    bell.render();
    if (!phoned) {
      // Posée sur le bas de la cloche, elle grandit vers le haut.
      $('menu').style.top = 'auto'; $('menu').style.bottom = Math.max(8, innerHeight - r.bottom) + 'px';
      $('btn-bell').setAttribute('aria-expanded', 'true');
    }
    // Ouverte au clavier : on y entre, et on en revient.
    if (ev && !ev.detail) { menuFrom = $('btn-bell'); const b = $('menu').querySelector('button'); if (b) b.focus(); }
  },
  // Le menu se ferme (`closeMenu`).
  closed() {
    if (!bell.box) return;
    bell.box = null;
    $('menu').style.bottom = '';
    $('btn-bell').setAttribute('aria-expanded', 'false');
    bell.render();
  },
  // L'historique, sur toute la page.
  openPage() {
    bell.look();
    modal((card, close) => {
      card.classList.add('bell-page');
      const head = el('header'), text = el('div', 'grow'), x = el('button', 'ghost sq');
      x.type = 'button'; x.title = tr('Fermer (Échap)'); x.setAttribute('aria-label', x.title); setIcon(x, 'close', 20);
      x.onclick = () => { close(); bell.render(); };
      text.append(el('h2', '', tr('Historique des notifications')), el('p', 'muted', tr("Les 100 dernières, tant que cette page est ouverte. Les plus anciennes déjà vues s'effacent d'abord.")));
      head.append(text, x);
      bell.page = el('div', 'bell-all');
      card.append(head, bell.page);
    });
    closeMenu(); // après : les nouveautés de la liste y restent marquées
    bell.render();
  },
  render() {
    bell.look();
    const b = $('btn-bell'), n = bell.unseen().length, mark = n ? el('b', 'badge', String(Math.min(n, 99))) : null;
    setIcon(b, 'bell', 23);
    if (mark) b.append(mark);
    b.classList.toggle('news', n > 0); // orange, avec ses mèches, et elle se balance
    // Une nouveauté de plus : elle se balance de nouveau.
    if (n > bell.rung) for (const a of b.getAnimations({ subtree: true })) if (a.animationName && a.animationName !== 'bell-dance') a.currentTime = 0;
    bell.rung = n;
    b.setAttribute('aria-label', n ? tr`Notifications (${n})` : tr('Notifications'));
    counted('bell', mark, n);
    renderDock();
    if (bell.box) bell.fill(bell.box);
    if (bell.paged()) bell.fillPage(bell.page);
  },
  none() {
    const none = el('div', 'bell-none');
    none.append(icon('bell', 34), el('b', '', tr('Rien de neuf')), el('span', 'muted small', tr("Ce que tu manques t'attend ici.")));
    return none;
  },
  // Une ligne mène à ce qu'elle annonce ; sa croix l'enlève, et rien d'autre.
  row(n, remove) {
    const line = el('div', 'bell-line'), x = el('button', 'sq bell-x');
    const row = el(n.go ? 'button' : 'div', 'bell-row' + (n.fresh ? ' fresh' : '') + (n.error ? ' error' : '')), text = el('span', 'grow');
    text.append(el('span', '', n.text), el('span', 'muted small', fmtTime(n.at) + (n.times > 1 ? ` · ×${n.times}` : '')));
    row.append(icon(n.icon, 18), text);
    if (n.go) {
      row.type = 'button';
      row.onclick = (e) => { e.stopPropagation(); closeMenu(); if (bell.paged()) $('modal').hidden = true; bell.render(); n.go($('btn-bell')); };
    }
    x.type = 'button'; x.title = tr('Enlever la notification'); x.setAttribute('aria-label', x.title); setIcon(x, 'close', 16);
    x.onclick = (e) => {
      e.stopPropagation();
      // Au clavier, on reste sur la croix suivante.
      const box = line.closest('.bell-list, .bell-all'), at = [...box.querySelectorAll('.bell-x')].indexOf(x);
      remove(); bell.render();
      if (!e.detail) { const all = box.querySelectorAll('.bell-x'), next = all[Math.min(at, all.length - 1)] || box.querySelector('button'); if (next) next.focus(); }
    };
    line.append(row, x);
    return line;
  },
  fill(box) {
    const head = el('div', 'bell-head'), scroll = box.parentElement.scrollTop, notes = bell.notes.filter((n) => !n.away);
    head.append(el('b', 'grow', tr('Notifications')));
    if (notes.length) {
      const clear = el('button', 'small', tr('Vider la liste')); clear.type = 'button';
      clear.onclick = (e) => { e.stopPropagation(); for (const n of bell.notes) n.seen = n.away = true; bell.render(); };
      head.append(clear);
    }
    box.replaceChildren(head, ...notes.map((n) => bell.row(n, () => { n.seen = n.away = true; })));
    if (!notes.length) box.append(bell.none());
    if (bell.notes.length) {
      const more = el('button', 'small bell-more', tr("Voir l'historique")); more.type = 'button';
      more.onclick = (e) => { e.stopPropagation(); bell.openPage(); };
      box.append(more);
    }
    box.parentElement.scrollTop = scroll;
  },
  fillPage(box) {
    const scroll = box.scrollTop;
    box.replaceChildren();
    if (!bell.notes.length) return box.append(bell.none());
    for (const [title, fresh] of [[tr('Nouvelles'), true], [tr('Déjà vues'), false]]) {
      const notes = bell.notes.filter((n) => (n.fresh || !n.seen) === fresh);
      if (!notes.length) continue;
      const group = el('div', 'bell-group');
      group.append(...notes.map((n) => bell.row(n, () => { bell.notes = bell.notes.filter((o) => o !== n); })));
      box.append(el('h3', '', `${title} (${notes.length})`), group);
    }
    const clear = el('button', 'small bell-wipe', tr("Vider l'historique")); clear.type = 'button';
    clear.onclick = () => { bell.notes = []; bell.render(); };
    box.append(clear);
    box.scrollTop = scroll;
  },
};
{
  // Le clic qui la rouvrirait vient de la fermer.
  let was = false;
  $('btn-bell').addEventListener('pointerdown', () => { was = !!bell.box; }, true);
  document.addEventListener('pointerdown', () => { was = !!bell.box; }, true);
  $('btn-bell').onclick = (e) => { e.stopPropagation(); if (was) was = false; else bell.open(e); };
  addEventListener('focus', () => { seeFriends(); if (bell.box || bell.paged()) bell.render(); });
  setIcon($('btn-bell'), 'bell', 23);
}

// La danse des mèches, comme `licks` dans `blaze.rs` : chacune pousse sa pointe à son
// rythme, et le tour se referme sans à-coup.
{
  const LICKS = [[.55, 1, 1, .55, 1, 0], [1, -.42, .84, -.8, .56, -1.12], [.54, -1, .5, -.88, .38, -.88], [.32, -1.1, .1, -1.32, -.2, -1.44], [-.18, -1.2, -.3, -.92, -.48, -.86], [-.6, -.84, -.74, -.86, -.86, -.96], [-.84, -.72, -1, -.42, -1, 0], [-1, .55, -.55, 1, 0, 1]];
  const DANCE = [[.2, 3, 0], [.3, 2, .35], [.2, 3, .6]], WARM = .65, FRAMES = 24;
  const wave = (turn) => Math.sin(2 * Math.PI * turn);
  const outline = (turn) => {
    let from = [0, 1], path = 'M22 56';
    LICKS.forEach((c, n) => {
      const end = [c[4], c[5]], size = Math.hypot(...end), to = end.map((v) => v / size);
      const angle = Math.acos(Math.min(1, from[0] * to[0] + from[1] * to[1])), arm = 4 / 3 * Math.tan(angle / 4);
      // Le même bout de contour, sur le cercle.
      const round = [from[0] + from[1] * arm, from[1] - from[0] * arm, to[0] - to[1] * arm, to[1] + to[0] * arm, ...to];
      const [far, times, late] = DANCE[(n - 1) >> 1] || [0, 0, 0];
      const push = [.6 * wave(turn * times + late - .2) * far, -(.7 * wave(turn * times + late) + .3 * wave(turn * (times + 1) + late * 2)) * far];
      const follows = n % 2 ? [0, .6, 1] : [.6, 0, 0];
      const at = round.map((v, i) => v + (c[i] - v + (n && n < 7 ? push[i % 2] * follows[i >> 1] : 0)) * WARM);
      path += 'C' + at.map((v, i) => (v * 22 + (i % 2 ? 34 : 22)).toFixed(1)).join(' ');
      from = to;
    });
    return path + 'Z';
  };
  const frames = Array.from({ length: FRAMES + 1 }, (_, i) => `${(100 * i / FRAMES).toFixed(2)}% { clip-path: path("${outline(i / FRAMES)}"); }`);
  document.styleSheets[0].insertRule(`@keyframes bell-dance { ${frames.join(' ')} }`);
}

// Le centre de notifications : la cloche garde ce que les bulles ont annoncé, pour
// retrouver ce à côté de quoi on est passé. `bell.rs` fait la même chose dans
// l'application. Rien n'est gardé une fois la page fermée.
'use strict';

const bell = {
  notes: [], // la plus récente d'abord
  MOST: 100,
  rung: 0, // pour combien de nouveautés elle a sonné
  box: null, // la liste, tant qu'elle est ouverte

  away: () => document.hidden || !document.hasFocus(),
  unseen: () => bell.notes.filter((n) => !n.seen),
  // La même chose s'est-elle déjà produite ? Une seule ligne suffit alors.
  repeats: (n, old) => n.alert === old.alert && n.who === old.who && (n.text === old.text || !!n.who || n.alert.startsWith('game')),
  add(n) {
    n = { alert: '', who: '', tab: '', message: '', go: null, at: Date.now() / 1000, times: 1, seen: false, fresh: false, ...n };
    const at = bell.notes.findIndex((old) => bell.repeats(n, old));
    if (at >= 0) {
      const [old] = bell.notes.splice(at, 1);
      if (!old.seen) { n.times = old.times + 1; n.seen = false; }
    }
    if (bell.box) { n.fresh = !n.seen; n.seen = true; }
    bell.notes.unshift(n);
    bell.notes.length = Math.min(bell.notes.length, bell.MOST);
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
    const phoned = phone(), r = $('btn-bell').getBoundingClientRect();
    bell.box = el('div', 'bell-list');
    openMenu(phoned ? { clientX: 0, clientY: innerHeight } : { clientX: r.right + 10, clientY: r.bottom }, (m) => m.node(bell.box));
    $('menu').classList.add('bell-menu');
    for (const n of bell.notes) { n.fresh = !n.seen; n.seen = true; }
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
    for (const n of bell.notes) n.fresh = false;
    bell.render();
  },
  render() {
    const b = $('btn-bell'), n = bell.unseen().length, mark = n ? el('b', n > 9 ? 'badge wide' : 'badge') : null;
    setIcon(b, 'bell', 23);
    if (mark) { mark.append(el('i', '', String(Math.min(n, 99)))); b.append(mark); }
    b.classList.toggle('news', n > 0); // orange, avec ses mèches, et elle se balance
    // Une nouveauté de plus : elle se balance de nouveau.
    if (n > bell.rung) for (const a of b.getAnimations({ subtree: true })) if (a.animationName && a.animationName !== 'bell-dance') a.currentTime = 0;
    bell.rung = n;
    b.setAttribute('aria-label', n ? tr`Notifications (${n})` : tr('Notifications'));
    counted('bell', mark, n);
    renderDock();
    if (bell.box) bell.fill(bell.box);
  },
  fill(box) {
    const head = el('div', 'bell-head'), scroll = box.scrollTop;
    head.append(el('b', 'grow', tr('Notifications')));
    if (bell.notes.length) {
      const clear = el('button', 'small', tr('Vider la liste')); clear.type = 'button';
      clear.onclick = (e) => { e.stopPropagation(); bell.notes = []; bell.render(); };
      head.append(clear);
    }
    box.replaceChildren(head);
    if (!bell.notes.length) {
      const none = el('div', 'bell-none');
      none.append(icon('bell', 34), el('b', '', tr('Rien de neuf')), el('span', 'muted small', tr("Ce que tu manques t'attend ici.")));
      box.append(none);
    }
    for (const n of bell.notes) {
      const row = el(n.go ? 'button' : 'div', 'bell-row' + (n.fresh ? ' fresh' : '') + (n.error ? ' error' : '')), text = el('span', 'grow');
      text.append(el('span', '', n.text), el('span', 'muted small', fmtTime(n.at) + (n.times > 1 ? ` · ×${n.times}` : '')));
      row.append(icon(n.icon, 18), text);
      if (n.go) { row.type = 'button'; row.onclick = (e) => { e.stopPropagation(); closeMenu(); n.go($('btn-bell')); }; }
      box.append(row);
    }
    box.scrollTop = scroll;
  },
};
{
  // Le clic qui la rouvrirait vient de la fermer.
  let was = false;
  $('btn-bell').addEventListener('pointerdown', () => { was = !!bell.box; }, true);
  document.addEventListener('pointerdown', () => { was = !!bell.box; }, true);
  $('btn-bell').onclick = (e) => { e.stopPropagation(); if (was) was = false; else bell.open(e); };
  addEventListener('focus', () => seeFriends());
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

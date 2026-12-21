// Client web ZOGSPEAK : contrôle en JSON sur WebSocket, voix Opus (WebCodecs)
// et partage d'écran en messages binaires. Aucune dépendance externe.
'use strict';

const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};
const store = {
  get(k, d) { try { const v = localStorage.getItem('zog.' + k); return v === null ? d : JSON.parse(v); } catch { return d; } },
  set(k, v) { try { localStorage.setItem('zog.' + k, JSON.stringify(v)); } catch { /* stockage indisponible */ } },
};

const VOICE = 1, SCREEN = 2, FLAG_END = 1;
const ROLE_LABEL = { Member: '', Moderator: 'modo', Admin: 'admin' };
const ROLE_RANK = { Member: 0, Moderator: 1, Admin: 2 };

const S = {
  ws: null, token: '', me: 0, identity: '', closing: false,
  channels: new Map(), clients: new Map(), perms: {},
  chats: new Map(), unread: new Map(), tab: 'c', dms: [],
  muted: false, deafened: false, micOk: false,
  settings: Object.assign({ mode: 'vad', threshold: -45, pttKey: 'F9', volume: 100, sounds: true }, store.get('settings', {})),
  friends: store.get('friends', {}), userVolume: store.get('userVolume', {}),
  watching: 0, pingAt: 0,
};

// --- Tag (identique au client Windows) --------------------------------------
function tagOf(identity) {
  const A = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
  let bits = 0n;
  for (const c of identity.slice(0, 8)) bits = (bits << 4n) | BigInt(parseInt(c, 16) || 0);
  let out = '';
  for (let i = 0; i < 5; i++) out += A[Number((bits >> BigInt(27 - i * 5)) & 31n)];
  return out;
}

// --- Notifications ----------------------------------------------------------
function toast(text, opts = {}) {
  const t = el('div', 'toast' + (opts.error ? ' error' : ''), text);
  if (opts.actions) {
    const row = el('div', 'row');
    for (const [label, fn] of opts.actions) {
      const b = el('button', '', label);
      b.onclick = () => { t.remove(); fn(); };
      row.append(b);
    }
    t.append(row);
  }
  $('toasts').append(t);
  if (!opts.sticky) setTimeout(() => t.remove(), opts.error ? 8000 : 5000);
}

let audio = null; // AudioContext, créé au premier clic (exigence des navigateurs)
function beep(kind) {
  if (!audio || !S.settings.sounds || S.deafened) return;
  const notes = { join: [523, 784], leave: [784, 523], message: [880, 1175], connect: [523, 659, 784], friend: [659, 880, 1047], mute: [392], unmute: [587] }[kind];
  if (!notes) return;
  let t = audio.currentTime + 0.01;
  for (const f of notes) {
    const o = audio.createOscillator(), g = audio.createGain();
    o.type = 'sine'; o.frequency.value = f;
    g.gain.setValueAtTime(0, t);
    g.gain.linearRampToValueAtTime(0.12, t + 0.015);
    g.gain.exponentialRampToValueAtTime(0.001, t + 0.16);
    o.connect(g).connect(audio.destination);
    o.start(t); o.stop(t + 0.18);
    t += 0.09;
  }
}

// --- Connexion ---------------------------------------------------------------
function secret() {
  let s = store.get('secret', '');
  if (!/^[0-9a-f]{64}$/.test(s)) {
    s = Array.from(crypto.getRandomValues(new Uint8Array(32)), (b) => b.toString(16).padStart(2, '0')).join('');
    store.set('secret', s);
  }
  return s;
}

function send(msg) {
  if (S.ws && S.ws.readyState === 1) S.ws.send(JSON.stringify(msg));
}

function connect(nickname, password) {
  S.closing = false;
  const ws = new WebSocket(`wss://${location.host}/ws`);
  ws.binaryType = 'arraybuffer';
  S.ws = ws;
  ws.onopen = () => ws.send(JSON.stringify({ nickname, password: password || null, secret: secret() }));
  ws.onmessage = (ev) => {
    if (typeof ev.data === 'string') onControl(JSON.parse(ev.data));
    else onBinary(new Uint8Array(ev.data));
  };
  ws.onclose = () => { if (!S.closing) leave('Connexion au serveur perdue.'); };
}

function leave(reason) {
  S.closing = true;
  if (S.ws) { try { S.ws.close(); } catch { /* déjà fermé */ } }
  S.ws = null;
  stopMic();
  for (const p of peers.values()) { try { p.dec.close(); } catch { /* déjà fermé */ } }
  peers.clear();
  closeViewer();
  $('app').hidden = true;
  $('login').hidden = false;
  $('modal').hidden = true;
  const err = $('login-error');
  err.hidden = !reason;
  err.textContent = reason || '';
}

setInterval(() => { if (S.ws) { S.pingAt = performance.now(); send({ Ping: { nonce: Date.now() } }); } }, 15000);

// --- Messages de contrôle -----------------------------------------------------
function onControl(m) {
  const [kind, v] = typeof m === 'string' ? [m, null] : Object.entries(m)[0];
  switch (kind) {
    case 'Session': S.token = v.token; S.identity = v.identity; break;
    case 'Welcome': onWelcome(v); break;
    case 'Rejected': leave(v.reason ? `Déconnecté : ${v.reason}` : 'Déconnecté.'); break;
    case 'ChannelCreated': S.channels.set(v.id, v); renderTree(); break;
    case 'ChannelDeleted': S.channels.delete(v.id); renderTree(); break;
    case 'ClientJoined':
      S.clients.set(v.id, v);
      if (S.friends[v.identity]) { beep('friend'); toast(`${v.nickname} vient de se connecter.`); }
      else if (v.channel === myChannel()) beep('join');
      renderTree(); break;
    case 'ClientLeft': {
      const c = S.clients.get(v.id);
      if (c && c.channel === myChannel() && v.id !== S.me) beep('leave');
      S.clients.delete(v.id);
      if (S.watching === v.id) closeViewer();
      renderTree(); break;
    }
    case 'ClientMoved': {
      const c = S.clients.get(v.id);
      if (!c) break;
      const mine = myChannel();
      if (v.id === S.me) {
        closeViewer();
        S.chats.delete('c');
        beep('join');
      } else if (v.channel === mine) beep('join');
      else if (c.channel === mine) beep('leave');
      c.channel = v.channel;
      if (S.watching === v.id && v.channel !== myChannel()) closeViewer();
      renderTree(); renderTabs(); renderChat(); break;
    }
    case 'ClientState': {
      const c = S.clients.get(v.id);
      if (c) { c.muted = v.muted; c.deafened = v.deafened; renderTree(); }
      break;
    }
    case 'ClientUpdated': {
      const old = S.clients.get(v.id);
      S.clients.set(v.id, v);
      if (old && old.sharing && !v.sharing && S.watching === v.id) closeViewer();
      if (old && !old.sharing && v.sharing && v.channel === myChannel() && v.id !== S.me) {
        toast(`${v.nickname} partage son écran.`, { actions: [['Regarder', () => watch(v.id)]] });
      }
      renderTree(); break;
    }
    case 'Permissions': S.perms = v; break;
    case 'Chat': onChat(v, true); break;
    case 'History': S.chats.set('c', []); for (const msg of v.messages) onChat(msg, false); renderChat(); break;
    case 'Notice': toast(v.message); break;
    case 'Error': toast(v.message, { error: true }); break;
    case 'Pong': break;
    case 'FriendRequest': {
      const c = S.clients.get(v.from);
      if (!c) break;
      if (S.friends[c.identity]) { send({ FriendAnswer: { client: c.id, accept: true } }); break; }
      beep('friend');
      toast(`${c.nickname}#${tagOf(c.identity)} souhaite vous ajouter en ami.`, {
        sticky: true,
        actions: [
          ['Accepter', () => { addFriend(c); send({ FriendAnswer: { client: c.id, accept: true } }); }],
          ['Refuser', () => send({ FriendAnswer: { client: c.id, accept: false } })],
        ],
      });
      break;
    }
    case 'FriendAnswer': {
      const c = S.clients.get(v.from);
      if (!c) break;
      if (v.accept) { addFriend(c); toast(`${c.nickname} a accepté votre demande d'ami.`); }
      else toast(`${c.nickname} a refusé votre demande d'ami.`);
      break;
    }
  }
}

function addFriend(c) {
  S.friends[c.identity] = { name: c.nickname };
  store.set('friends', S.friends);
  renderTree();
}

const myChannel = () => (S.clients.get(S.me) || {}).channel;

function onWelcome(v) {
  S.me = v.your_id;
  S.channels = new Map(v.channels.map((c) => [c.id, c]));
  S.clients = new Map(v.clients.map((c) => [c.id, c]));
  S.perms = v.permissions;
  S.chats = new Map(); S.unread = new Map(); S.dms = []; S.tab = 'c';
  $('login').hidden = true;
  $('app').hidden = false;
  $('server-name').textContent = v.server_name;
  document.title = `${v.server_name} · ZOGSPEAK`;
  $('motd').textContent = v.motd;
  $('motd').hidden = !v.motd;
  const me = S.clients.get(S.me);
  $('me-name').textContent = me.nickname;
  $('me-tag').textContent = '#' + tagOf(me.identity);
  renderTree(); renderTabs(); renderChat();
  pushState();
  beep('connect');
  if (v.rules && store.get('rules', '') !== v.rules) {
    modal((card, close) => {
      card.append(el('h2', '', 'Règlement du serveur'), el('pre', '', v.rules));
      const row = el('div', 'row');
      const no = el('button', '', 'Refuser et quitter');
      const yes = el('button', 'primary', "J'accepte");
      no.onclick = () => { close(); leave('Vous avez refusé le règlement.'); };
      yes.onclick = () => { store.set('rules', v.rules); close(); };
      row.append(no, yes);
      card.append(row);
    });
  }
}

// --- Arbre des canaux -----------------------------------------------------------
function renderTree() {
  const tree = $('tree');
  tree.textContent = '';
  const mine = myChannel();
  const byParent = new Map();
  for (const c of S.channels.values()) {
    const k = c.parent || 0;
    if (!byParent.has(k)) byParent.set(k, []);
    byParent.get(k).push(c);
  }
  const users = [...S.clients.values()].sort((a, b) => a.nickname.localeCompare(b.nickname));
  const add = (parent, depth) => {
    for (const c of byParent.get(parent) || []) {
      const members = users.filter((u) => u.channel === c.id);
      const row = el('div', 'chan' + (c.id === mine ? ' current' : ''));
      row.style.marginLeft = depth * 14 + 'px';
      row.append(el('span', '', (c.has_password ? '🔒 ' : '# ') + c.name));
      if (c.max_clients) row.append(el('span', 'small', `${members.length}/${c.max_clients}`));
      row.title = c.topic || 'Cliquer pour rejoindre';
      row.onclick = () => joinChannel(c);
      tree.append(row);
      for (const u of members) {
        const line = el('div', 'user');
        line.style.marginLeft = depth * 14 + 'px';
        const dot = el('span', 'dot' + (u.muted || u.deafened ? ' muted' : ''));
        dot.id = 'dot-' + u.id;
        line.append(dot, el('span', '', (S.friends[u.identity] ? '★ ' : '') + u.nickname));
        if (ROLE_LABEL[u.role]) line.append(el('span', 'badge', ROLE_LABEL[u.role]));
        if (u.sharing) line.append(el('span', 'badge live', 'écran'));
        line.title = `${u.nickname}#${tagOf(u.identity)}`;
        line.onclick = (ev) => { ev.stopPropagation(); userMenu(u, ev); };
        line.oncontextmenu = (ev) => { ev.preventDefault(); userMenu(u, ev); };
        tree.append(line);
      }
      add(c.id, depth + 1);
    }
  };
  add(0, 0);
  $('server-count').textContent = `${S.clients.size} connecté${S.clients.size > 1 ? 's' : ''}`;
}

function joinChannel(c) {
  if (c.id === myChannel()) return;
  if (!c.has_password) return send({ JoinChannel: { channel: c.id, password: null } });
  modal((card, close) => {
    card.append(el('h2', '', `Canal « ${c.name} »`));
    const input = el('input');
    input.type = 'password'; input.placeholder = 'Mot de passe du canal';
    const ok = el('button', 'primary', 'Rejoindre');
    const cancel = el('button', '', 'Annuler');
    ok.onclick = () => { send({ JoinChannel: { channel: c.id, password: input.value } }); close(); };
    cancel.onclick = close;
    input.onkeydown = (e) => { if (e.key === 'Enter') ok.onclick(); };
    const row = el('div', 'row'); row.append(cancel, ok);
    card.append(input, row);
    input.focus();
  });
}

function userMenu(u, ev) {
  const menu = $('menu');
  menu.textContent = '';
  menu.append(el('div', 'title', u.nickname), el('div', 'sub muted small', '#' + tagOf(u.identity)));
  const item = (label, fn) => { const b = el('button', '', label); b.onclick = () => { menu.hidden = true; fn(); }; menu.append(b); };
  const meRole = ROLE_RANK[(S.clients.get(S.me) || {}).role] || 0;
  if (u.id !== S.me) {
    item('Message privé', () => openDm(u.id));
    if (u.sharing && u.channel === myChannel()) item(S.watching === u.id ? "Arrêter de regarder l'écran" : "Regarder l'écran", () => (S.watching === u.id ? closeViewer() : watch(u.id)));
    if (!S.friends[u.identity]) item('Ajouter en ami', () => { send({ FriendRequest: { client: u.id } }); toast(`Demande d'ami envoyée à ${u.nickname}.`); });
    else item('Retirer des amis', () => { delete S.friends[u.identity]; store.set('friends', S.friends); renderTree(); });
    menu.append(el('div', 'sub muted small', 'Volume'));
    const vol = el('input');
    vol.type = 'range'; vol.min = 0; vol.max = 200; vol.value = S.userVolume[u.identity] ?? 100;
    vol.oninput = () => {
      S.userVolume[u.identity] = +vol.value;
      store.set('userVolume', S.userVolume);
      const p = peers.get(u.id);
      if (p) p.gain.gain.value = vol.value / 100;
    };
    menu.append(vol);
    if (meRole >= 1 && meRole > (ROLE_RANK[u.role] || 0)) {
      item('Expulser', () => askReason(`Expulser ${u.nickname}`, (reason) => send({ Kick: { client: u.id, reason } })));
      item('Bannir', () => askReason(`Bannir ${u.nickname}`, (reason) => send({ Ban: { client: u.id, reason, minutes: null } })));
    }
  } else {
    item('Utiliser une clé de privilège', () => askReason('Clé de privilège', (key) => send({ UsePrivilegeKey: { key: key.trim() } }), 'Clé affichée par le serveur'));
  }
  menu.hidden = false;
  const r = menu.getBoundingClientRect();
  menu.style.left = Math.min(ev.clientX, innerWidth - r.width - 8) + 'px';
  menu.style.top = Math.min(ev.clientY, innerHeight - r.height - 8) + 'px';
}
document.addEventListener('click', (e) => { if (!$('menu').contains(e.target)) $('menu').hidden = true; }, true);

function askReason(title, fn, placeholder = 'Motif (facultatif)') {
  modal((card, close) => {
    card.append(el('h2', '', title));
    const input = el('input'); input.placeholder = placeholder; input.maxLength = 200;
    const ok = el('button', 'primary', 'Valider'), cancel = el('button', '', 'Annuler');
    ok.onclick = () => { fn(input.value); close(); };
    cancel.onclick = close;
    input.onkeydown = (e) => { if (e.key === 'Enter') ok.onclick(); };
    const row = el('div', 'row'); row.append(cancel, ok);
    card.append(input, row);
    input.focus();
  });
}

function modal(build) {
  const card = $('modal-card');
  card.textContent = '';
  build(card, () => { $('modal').hidden = true; });
  $('modal').hidden = false;
}

// --- Chat ------------------------------------------------------------------------
function chatKey(msg) {
  if (msg.target === 'Server') return 's';
  if (msg.target.Channel !== undefined) return 'c';
  return 'd' + (msg.from === S.me ? msg.target.Client : msg.from);
}

function onChat(msg, live) {
  const key = chatKey(msg);
  if (!S.chats.has(key)) S.chats.set(key, []);
  S.chats.get(key).push(msg);
  if (key[0] === 'd' && !S.dms.includes(key)) S.dms.push(key);
  if (!live) return;
  if (key === S.tab && !document.hidden) appendMessage(msg, true);
  else {
    if (key === S.tab) appendMessage(msg, true);
    else S.unread.set(key, (S.unread.get(key) || 0) + 1);
  }
  if (msg.from !== S.me && (key !== S.tab || document.hidden || key[0] === 'd')) beep('message');
  renderTabs();
}

function openDm(id) {
  const key = 'd' + id;
  if (!S.dms.includes(key)) S.dms.push(key);
  selectTab(key);
}

function selectTab(key) {
  S.tab = key;
  S.unread.delete(key);
  renderTabs(); renderChat();
  $('chat-input').focus();
}

function tabLabel(key) {
  if (key === 'c') return '# ' + ((S.channels.get(myChannel()) || {}).name || 'Canal');
  if (key === 's') return 'Tout le serveur';
  const c = S.clients.get(+key.slice(1));
  return '@ ' + (c ? c.nickname : 'déconnecté');
}

function renderTabs() {
  const tabs = $('tabs');
  tabs.textContent = '';
  for (const key of ['c', 's', ...S.dms]) {
    const b = el('button', 'tab' + (key === S.tab ? ' active' : ''), tabLabel(key));
    const n = S.unread.get(key);
    if (n) b.append(el('span', 'n', String(n)));
    b.onclick = () => selectTab(key);
    tabs.append(b);
  }
  $('chat-input').placeholder = `Écrire dans ${tabLabel(S.tab)}…`;
}

function renderChat() {
  const box = $('messages');
  box.textContent = '';
  for (const m of S.chats.get(S.tab) || []) appendMessage(m, false);
  box.scrollTop = box.scrollHeight;
}

function linkify(parent, text) {
  const re = /https?:\/\/[^\s<>"']+/g;
  let last = 0, m;
  while ((m = re.exec(text))) {
    parent.append(text.slice(last, m.index));
    const a = el('a', '', m[0]);
    a.href = m[0]; a.target = '_blank'; a.rel = 'noopener noreferrer';
    parent.append(a);
    last = m.index + m[0].length;
  }
  parent.append(text.slice(last));
}

const fmtSize = (n) => (n < 1024 ? `${n} o` : n < 1048576 ? `${(n / 1024).toFixed(0)} Ko` : n < 1073741824 ? `${(n / 1048576).toFixed(1)} Mo` : `${(n / 1073741824).toFixed(2)} Go`);

function appendMessage(m, scroll) {
  const box = $('messages');
  const stick = box.scrollHeight - box.scrollTop - box.clientHeight < 80;
  const row = el('div', 'msg');
  const d = new Date(m.time * 1000);
  const sameDay = d.toDateString() === new Date().toDateString();
  const when = sameDay ? d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : d.toLocaleString([], { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
  row.append(el('span', 'who', m.from_name), el('span', 'when', when));
  if (m.text) { const body = el('div', 'body'); linkify(body, m.text); row.append(body); }
  if (m.file) {
    const url = `/file/${m.file.id}?t=${S.token}`;
    const kind = m.file.mime.split('/')[0];
    const playable = ['video/mp4', 'video/webm', 'audio/mpeg', 'audio/ogg', 'audio/wav', 'audio/flac', 'audio/aac'].includes(m.file.mime);
    if (['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'image/bmp'].includes(m.file.mime)) {
      const img = el('img'); img.src = url; img.alt = m.file.name; img.loading = 'lazy';
      img.onclick = () => window.open(url, '_blank', 'noopener');
      img.onload = () => { if (stick) box.scrollTop = box.scrollHeight; };
      row.append(img);
    } else if (playable && kind === 'video') {
      const v = el('video'); v.src = url; v.controls = true; v.preload = 'metadata'; row.append(v);
    } else if (playable && kind === 'audio') {
      const a = el('audio'); a.src = url; a.controls = true; a.preload = 'none'; row.append(a);
    }
    const link = el('a', 'file', `⬇ ${m.file.name} · ${fmtSize(m.file.size)}`);
    link.href = url + '&dl=1'; link.download = m.file.name;
    row.append(link);
  }
  box.append(row);
  if (scroll && (stick || m.from === S.me)) box.scrollTop = box.scrollHeight;
}

function currentTarget() {
  if (S.tab === 'c') return { Channel: myChannel() };
  if (S.tab === 's') return 'Server';
  return { Client: +S.tab.slice(1) };
}

$('composer').onsubmit = (e) => {
  e.preventDefault();
  const input = $('chat-input');
  const text = input.value.trim();
  if (!text) return;
  send({ Chat: { target: currentTarget(), text, file: null } });
  input.value = '';
};

// --- Fichiers ----------------------------------------------------------------------
function uploadFile(file) {
  if (!S.perms.upload) return toast("L'envoi de fichiers est désactivé sur ce serveur.", { error: true });
  if (S.perms.max_file_bytes && file.size > S.perms.max_file_bytes) return toast(`Fichier trop volumineux (maximum ${fmtSize(S.perms.max_file_bytes)}).`, { error: true });
  const target = currentTarget();
  const line = el('div', '', `Envoi de ${file.name}… 0 %`);
  $('uploads').append(line);
  const xhr = new XMLHttpRequest();
  xhr.open('POST', `/upload?t=${S.token}&name=${encodeURIComponent(file.name)}`);
  xhr.setRequestHeader('Content-Type', file.type || 'application/octet-stream');
  xhr.upload.onprogress = (e) => { if (e.lengthComputable) line.textContent = `Envoi de ${file.name}… ${Math.round((e.loaded / e.total) * 100)} %`; };
  xhr.onload = () => {
    line.remove();
    if (xhr.status === 200) send({ Chat: { target, text: '', file: JSON.parse(xhr.responseText).id } });
    else toast(`Envoi refusé : ${xhr.responseText || xhr.status}`, { error: true });
  };
  xhr.onerror = () => { line.remove(); toast(`Envoi de ${file.name} interrompu.`, { error: true }); };
  xhr.send(file);
}
$('btn-file').onclick = () => $('file-input').click();
$('file-input').onchange = (e) => { for (const f of e.target.files) uploadFile(f); e.target.value = ''; };
const main = document.querySelector('main');
main.addEventListener('dragover', (e) => { e.preventDefault(); main.classList.add('drop'); });
main.addEventListener('dragleave', () => main.classList.remove('drop'));
main.addEventListener('drop', (e) => { e.preventDefault(); main.classList.remove('drop'); for (const f of e.dataTransfer.files) uploadFile(f); });
$('chat-input').addEventListener('paste', (e) => { for (const f of e.clipboardData.files) uploadFile(f); });

// --- Voix : réception -----------------------------------------------------------------
const peers = new Map();
let master = null;

function pcmOf(ad) {
  const n = ad.numberOfFrames;
  const out = new Float32Array(n);
  const fmt = ad.format || 'f32';
  if (fmt.startsWith('f32')) {
    if (fmt.endsWith('planar') || ad.numberOfChannels === 1) ad.copyTo(out, { planeIndex: 0 });
    else {
      const all = new Float32Array(n * ad.numberOfChannels);
      ad.copyTo(all, { planeIndex: 0 });
      for (let i = 0; i < n; i++) out[i] = all[i * ad.numberOfChannels];
    }
  } else {
    const ch = fmt.endsWith('planar') ? 1 : ad.numberOfChannels;
    const all = new Int16Array(n * ch);
    ad.copyTo(all, { planeIndex: 0 });
    for (let i = 0; i < n; i++) out[i] = all[i * ch] / 32768;
  }
  return out;
}

function peer(id) {
  let p = peers.get(id);
  if (p) return p;
  const gain = audio.createGain();
  const c = S.clients.get(id);
  gain.gain.value = ((c && S.userVolume[c.identity]) ?? 100) / 100;
  gain.connect(master);
  p = { gain, next: 0, ts: 0, timer: 0, dec: null };
  p.dec = new AudioDecoder({
    output: (ad) => {
      const pcm = pcmOf(ad);
      const rate = ad.sampleRate;
      ad.close();
      const buf = audio.createBuffer(1, pcm.length, rate);
      buf.getChannelData(0).set(pcm);
      const src = audio.createBufferSource();
      src.buffer = buf;
      src.connect(p.gain);
      const now = audio.currentTime;
      // Petit tampon anti-gigue : 60 ms d'avance, recalé si on a pris du retard ou trop d'avance.
      if (p.next < now + 0.005 || p.next > now + 0.6) p.next = now + 0.06;
      src.start(p.next);
      p.next += buf.duration;
    },
    error: () => { peers.delete(id); },
  });
  p.dec.configure({ codec: 'opus', sampleRate: 48000, numberOfChannels: 1 });
  peers.set(id, p);
  return p;
}

function setTalking(id, on) {
  const dot = $(id === S.me ? 'me-dot' : 'dot-' + id);
  if (dot) dot.classList.toggle('talk', on);
  if (id === S.me) { const d2 = $('dot-' + id); if (d2) d2.classList.toggle('talk', on); }
}

function onVoice(data) {
  if (S.deafened || !audio || data.length < 8) return;
  const dv = new DataView(data.buffer, data.byteOffset);
  const sender = dv.getUint32(1, true);
  const flags = data[7];
  const opus = data.subarray(8);
  const p = peer(sender);
  if (opus.length) {
    try {
      p.dec.decode(new EncodedAudioChunk({ type: 'key', timestamp: p.ts, duration: 20000, data: opus }));
      p.ts += 20000;
    } catch { peers.delete(sender); }
  }
  setTalking(sender, !(flags & FLAG_END));
  clearTimeout(p.timer);
  p.timer = setTimeout(() => setTalking(sender, false), 400);
}

// --- Voix : émission --------------------------------------------------------------------
let mic = null; // { stream, node, enc }
let seq = 0, encTs = 0, hang = 0, talking = false, pttDown = false;
const flagQueue = [];

async function startAudio() {
  if (!audio) {
    audio = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' });
    master = audio.createGain();
    master.connect(audio.destination);
  }
  master.gain.value = S.settings.volume / 100;
  if (audio.state !== 'running') await audio.resume();
}

async function startMic() {
  if (mic) return true;
  if (!('AudioEncoder' in window) || !navigator.mediaDevices) {
    toast("Ce navigateur ne permet pas d'envoyer la voix (WebCodecs absent). Vous pouvez écouter et écrire. Essayez Chrome, Edge ou Firefox récents.", { error: true });
    return false;
  }
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 } });
    await audio.audioWorklet.addModule('/worklet.js');
    const src = audio.createMediaStreamSource(stream);
    const node = new AudioWorkletNode(audio, 'zog-capture', { numberOfInputs: 1, numberOfOutputs: 1 });
    const sink = audio.createGain();
    sink.gain.value = 0;
    src.connect(node).connect(sink).connect(audio.destination);
    const enc = new AudioEncoder({
      output: (chunk) => {
        const flags = flagQueue.shift() || 0;
        const pkt = new Uint8Array(4 + chunk.byteLength);
        pkt[0] = VOICE; pkt[1] = seq & 255; pkt[2] = (seq >> 8) & 255; pkt[3] = flags;
        chunk.copyTo(pkt.subarray(4));
        seq = (seq + 1) & 0xffff;
        if (S.ws && S.ws.readyState === 1 && S.ws.bufferedAmount < 64000) S.ws.send(pkt);
      },
      error: (e) => toast(`Erreur d'encodage audio : ${e.message}`, { error: true }),
    });
    const base = { codec: 'opus', sampleRate: 48000, numberOfChannels: 1, bitrate: 40000 };
    try {
      enc.configure({ ...base, opus: { frameDuration: 20000, format: 'opus', application: 'voip', useinbandfec: true, packetlossperc: 5 } });
    } catch {
      enc.configure(base);
    }
    node.port.onmessage = (e) => onMicFrame(e.data.frame, e.data.rms);
    mic = { stream, node, enc, src, sink };
    S.micOk = true;
    return true;
  } catch (e) {
    toast(`Micro indisponible (${e.name === 'NotAllowedError' ? 'autorisation refusée' : e.message}). Vous pouvez écouter et écrire.`, { error: true });
    return false;
  }
}

function stopMic() {
  if (!mic) return;
  mic.stream.getTracks().forEach((t) => t.stop());
  try { mic.src.disconnect(); mic.node.disconnect(); mic.enc.close(); } catch { /* déjà fermé */ }
  mic = null;
  flagQueue.length = 0;
  talking = false;
}

function onMicFrame(frame, rms) {
  const db = 20 * Math.log10(Math.max(rms, 1e-6));
  $('meter-fill').style.width = Math.max(0, Math.min(100, ((db + 70) / 70) * 100)) + '%';
  let want;
  if (S.muted || !S.ws) want = false;
  else if (S.settings.mode === 'ptt') want = pttDown;
  else if (S.settings.mode === 'always') want = true;
  else {
    if (db > S.settings.threshold) hang = 20; // 400 ms de maintien
    else if (hang > 0) hang--;
    want = hang > 0;
  }
  if (!want && !talking) return;
  // La dernière trame d'une prise de parole porte le drapeau de fin.
  flagQueue.push(want ? 0 : FLAG_END);
  if (want !== talking) { talking = want; setTalking(S.me, want); }
  try {
    mic.enc.encode(new AudioData({ format: 'f32-planar', sampleRate: 48000, numberOfFrames: frame.length, numberOfChannels: 1, timestamp: encTs, data: frame }));
    encTs += 20000;
  } catch { flagQueue.pop(); }
}

function renderButtons() {
  const micBtn = $('btn-mic'), deaf = $('btn-deaf');
  micBtn.textContent = S.muted ? 'Micro coupé' : 'Micro';
  micBtn.classList.toggle('off', S.muted);
  deaf.textContent = S.deafened ? 'Son coupé' : 'Son';
  deaf.classList.toggle('off', S.deafened);
  $('meter-mark').style.left = Math.max(0, Math.min(100, ((S.settings.threshold + 70) / 70) * 100)) + '%';
  $('meter-mark').hidden = S.settings.mode !== 'vad';
}

function pushState() {
  send({ SetState: { muted: S.muted, deafened: S.deafened } });
  renderButtons();
}

$('btn-mic').onclick = async () => {
  if (!mic) {
    if (!(await startMic())) return;
    S.muted = false;
  } else S.muted = !S.muted;
  if (!S.muted && S.deafened) S.deafened = false;
  beep(S.muted ? 'mute' : 'unmute');
  pushState();
};
$('btn-deaf').onclick = () => {
  S.deafened = !S.deafened;
  if (S.deafened) S.muted = true;
  else if (mic) S.muted = false;
  pushState();
  beep(S.deafened ? 'mute' : 'unmute');
};
$('btn-quit').onclick = () => leave('');

const keyName = (e) => (e.code === 'Space' ? 'Espace' : e.key.length === 1 ? e.key.toUpperCase() : e.key);
addEventListener('keydown', (e) => {
  if (S.settings.mode === 'ptt' && keyName(e) === S.settings.pttKey && !e.repeat) {
    if (document.activeElement.tagName !== 'INPUT' || e.key.length > 1) { pttDown = true; e.preventDefault(); }
  }
});
addEventListener('keyup', (e) => { if (keyName(e) === S.settings.pttKey) pttDown = false; });
addEventListener('blur', () => { pttDown = false; });

$('btn-settings').onclick = () => modal((card, close) => {
  card.append(el('h2', '', 'Réglages'));
  const field = (label, input) => { const l = el('label', '', label); l.append(input); card.append(l); return input; };
  const mode = field('Activation du micro', el('select'));
  for (const [v, t] of [['vad', 'Détection de la voix'], ['ptt', 'Appuyer pour parler'], ['always', 'Toujours actif']]) {
    const o = el('option', '', t); o.value = v; mode.append(o);
  }
  mode.value = S.settings.mode;
  const thr = field(`Sensibilité de la détection (${S.settings.threshold} dB)`, el('input'));
  thr.type = 'range'; thr.min = -70; thr.max = -10; thr.value = S.settings.threshold;
  const ptt = field('Touche pour parler (cliquer puis appuyer sur une touche ; la page doit être au premier plan)', el('input'));
  ptt.readOnly = true; ptt.value = S.settings.pttKey;
  ptt.onkeydown = (e) => { e.preventDefault(); ptt.value = keyName(e); };
  const vol = field('Volume général', el('input'));
  vol.type = 'range'; vol.min = 0; vol.max = 200; vol.value = S.settings.volume;
  const snd = el('input'); snd.type = 'checkbox'; snd.checked = S.settings.sounds;
  const sl = el('label', '', 'Sons de notification '); sl.style.flexDirection = 'row'; sl.append(snd); card.append(sl);
  const apply = () => {
    Object.assign(S.settings, { mode: mode.value, threshold: +thr.value, pttKey: ptt.value, volume: +vol.value, sounds: snd.checked });
    store.set('settings', S.settings);
    if (master) master.gain.value = S.settings.volume / 100;
    thr.parentElement.firstChild.textContent = `Sensibilité de la détection (${S.settings.threshold} dB)`;
    renderButtons();
  };
  for (const i of [mode, thr, vol, snd]) i.oninput = apply;
  ptt.onkeyup = apply;
  const ok = el('button', 'primary', 'Fermer');
  ok.onclick = () => { apply(); close(); };
  card.append(ok);
});

// --- Partage d'écran (visionnage) ----------------------------------------------------------
let frameChain = Promise.resolve();

function watch(id) {
  if (S.watching) send({ ScreenWatch: { client: S.watching, watch: false } });
  S.watching = id;
  const c = S.clients.get(id);
  $('viewer-title').textContent = `Écran de ${c ? c.nickname : ''}`;
  $('viewer').hidden = false;
  send({ ScreenWatch: { client: id, watch: true } });
}

function closeViewer() {
  if (S.watching) send({ ScreenWatch: { client: S.watching, watch: false } });
  S.watching = 0;
  $('viewer').hidden = true;
  if (document.fullscreenElement) document.exitFullscreen();
}
$('viewer-close').onclick = closeViewer;
$('viewer-full').onclick = () => (document.fullscreenElement ? document.exitFullscreen() : $('viewer').requestFullscreen());

function onScreen(data) {
  const dv = new DataView(data.buffer, data.byteOffset, data.byteLength);
  if (dv.getUint32(1, true) !== S.watching) return;
  // [type u8][partageur u32][longueur u32][drapeaux u8][postcard ScreenFrame]
  let i = 10;
  const varint = () => { let v = 0, s = 0, b; do { b = data[i++]; v |= (b & 127) << s; s += 7; } while (b & 128); return v >>> 0; };
  const width = varint(), height = varint(), count = varint();
  const rects = [];
  for (let k = 0; k < count; k++) {
    const x = varint(), y = varint(), w = varint(), h = varint(), len = varint();
    rects.push({ x, y, w, h, blob: new Blob([data.subarray(i, i + len)], { type: 'image/jpeg' }) });
    i += len;
  }
  // Les images sont dessinées dans l'ordre d'arrivée.
  frameChain = frameChain.then(async () => {
    const bitmaps = await Promise.all(rects.map((r) => createImageBitmap(r.blob)));
    const canvas = $('screen');
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    const ctx = canvas.getContext('2d');
    rects.forEach((r, k) => { ctx.drawImage(bitmaps[k], r.x, r.y); bitmaps[k].close(); });
  }).catch(() => {});
}

function onBinary(data) {
  if (data[0] === VOICE) onVoice(data);
  else if (data[0] === SCREEN) onScreen(data);
}

// --- Démarrage -------------------------------------------------------------------------------
$('nick').value = store.get('nick', '');
$('login-form').onsubmit = async (e) => {
  e.preventDefault();
  const nick = $('nick').value.trim();
  if (!nick) return;
  store.set('nick', nick);
  $('login-error').hidden = true;
  try { await startAudio(); } catch { /* le son démarrera au prochain clic */ }
  S.muted = true; S.deafened = false; S.micOk = false;
  connect(nick, $('password').value);
  // Demande le micro tout de suite : c'est un salon vocal.
  if (await startMic()) { S.muted = false; pushState(); }
  else renderButtons();
};
addEventListener('beforeunload', () => { S.closing = true; });

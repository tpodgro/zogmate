// Client web Zogmate : contrôle en JSON sur WebSocket, voix Opus (WebCodecs)
// et partage d'écran en messages binaires. Aucune dépendance externe.
// L'interface reprend celle de l'application : mêmes panneaux, mêmes libellés,
// mêmes gestes (double-clic, clic droit, glisser-déposer).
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

// Passerelle : la page est servie par un site public qui relaie vers le
// serveur choisi (son nom ou son adresse est dans l'adresse de la page).
const GATEWAY = !!document.querySelector('meta[name="zogmate-gateway"]');
let TARGET = GATEWAY ? (new URLSearchParams(location.search).get('s') || '').trim() : '';
const api = (path) => (GATEWAY ? `gw/${encodeURIComponent(TARGET)}/${path}` : path);

const VOICE = 1, SCREEN = 2, FLAG_END = 1, FLAG_WHISPER = 4;
const ROLE_RANK = { Member: 0, Moderator: 1, Admin: 2 };
const ROLE_DEFAULT = { Member: 'Membre', Moderator: 'Modérateur', Admin: 'Administrateur' };
const ROLE_INDEX = { Member: 0, Moderator: 1, Admin: 2 };
// Nom et couleur donnés aux rôles par l'administrateur du serveur.
const roleName = (role) => ((S.roles || [])[ROLE_INDEX[role]] || {}).name || ROLE_DEFAULT[role];
const roleColor = (role) => { const r = (S.roles || [])[ROLE_INDEX[role]]; return r ? '#' + r.color.toString(16).padStart(6, '0') : ''; };
const THEMES = [['zogmate', 'Zogmate'], ['zog', 'Nuit bleue'], ['ardoise', 'Ardoise'], ['marine', 'Marine'], ['carbone', 'Carbone'], ['aurore', 'Aurore'], ['clair', 'Clair']];

const S = {
  ws: null, token: '', me: 0, identity: '', closing: false, serverName: '',
  channels: new Map(), clients: new Map(), perms: {},
  chats: new Map(), unread: new Map(), tab: 'c', dms: [], dmMeta: new Map(),
  muted: false, deafened: false, micOk: false,
  settings: Object.assign({ mode: 'vad', threshold: -45, pttKey: 'F9', volume: 100, sounds: true, pokes: true, theme: 'zogmate' }, store.get('settings', {})),
  friends: store.get('friends', {}), userVolume: store.get('userVolume', {}),
  showPeople: store.get('showPeople', innerWidth > 1000), peopleTab: 'members',
  friendRequests: [], sentRequests: new Set(), talking: new Set(),
  watching: 0, pingAt: 0, dragUser: 0, dragChannel: 0, bans: null,
  reactions: new Map(),
  // Écoute ouverte : canaux ouverts, et qui écoute quoi. Chuchotement : à qui.
  openChannels: new Set(), listening: new Map(), whisperTo: 0, whispersIn: new Map(),
};

// --- Icônes (tracés vectoriels : même rendu sur tous les systèmes) -----------
const ICONS = {
  mic: 'M12 14c1.66 0 3-1.34 3-3V5c0-1.66-1.34-3-3-3S9 3.34 9 5v6c0 1.66 1.34 3 3 3zm5.3-3c0 3-2.54 5.1-5.3 5.1S6.7 14 6.7 11H5c0 3.41 2.72 6.23 6 6.72V21h2v-3.28c3.28-.48 6-3.3 6-6.72h-1.7z',
  micOff: 'M19 11h-1.7c0 .74-.16 1.43-.43 2.05l1.23 1.23c.56-.98.9-2.09.9-3.28zm-4.02.17c0-.06.02-.11.02-.17V5c0-1.66-1.34-3-3-3S9 3.34 9 5v.18l5.98 5.99zM4.27 3L3 4.27l6.01 6.01V11c0 1.66 1.33 3 2.99 3 .22 0 .44-.03.65-.08l1.66 1.66c-.71.33-1.5.52-2.31.52-2.76 0-5.3-2.1-5.3-5.1H5c0 3.41 2.72 6.23 6 6.72V21h2v-3.28c.91-.13 1.77-.45 2.54-.9L19.73 21 21 19.73 4.27 3z',
  sound: 'M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02zM14 3.23v2.06c2.89.86 5 3.54 5 6.71s-2.11 5.85-5 6.71v2.06c4.01-.91 7-4.49 7-8.77s-2.99-7.86-7-8.77z',
  soundOff: 'M16.5 12c0-1.77-1.02-3.29-2.5-4.03v2.21l2.45 2.45c.03-.2.05-.41.05-.63zm2.5 0c0 .94-.2 1.82-.54 2.64l1.51 1.51C20.63 14.91 21 13.5 21 12c0-4.28-2.99-7.86-7-8.77v2.06c2.89.86 5 3.54 5 6.71zM4.27 3L3 4.27 7.73 9H3v6h4l5 5v-6.73l4.25 4.25c-.67.52-1.42.93-2.25 1.18v2.06c1.38-.31 2.63-.95 3.69-1.81L19.73 21 21 19.73l-9-9L4.27 3zM12 4L9.91 6.09 12 8.18V4z',
  gear: 'M19.14 12.94c.04-.3.06-.61.06-.94 0-.32-.02-.64-.07-.94l2.03-1.58c.18-.14.23-.41.12-.61l-1.92-3.32c-.12-.22-.37-.29-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54c-.04-.24-.24-.41-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.57-1.62.94l-2.39-.96c-.22-.08-.47 0-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.05.3-.09.63-.09.94s.02.64.07.94l-2.03 1.58c-.18.14-.23.41-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32c.12-.22.07-.47-.12-.61l-2.01-1.58zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6 3.6 1.62 3.6 3.6-1.62 3.6-3.6 3.6z',
  close: 'M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z',
  clip: 'M16.5 6v11.5c0 2.21-1.79 4-4 4s-4-1.79-4-4V5c0-1.38 1.12-2.5 2.5-2.5s2.5 1.12 2.5 2.5v10.5c0 .55-.45 1-1 1s-1-.45-1-1V6H10v9.5c0 1.38 1.12 2.5 2.5 2.5s2.5-1.12 2.5-2.5V5c0-2.21-1.79-4-4-4S7 2.79 7 5v12.5c0 3.04 2.46 5.5 5.5 5.5s5.5-2.46 5.5-5.5V6h-1.5z',
  people: 'M16 11c1.66 0 2.99-1.34 2.99-3S17.66 5 16 5c-1.66 0-3 1.34-3 3s1.34 3 3 3zm-8 0c1.66 0 2.99-1.34 2.99-3S9.66 5 8 5C6.34 5 5 6.34 5 8s1.34 3 3 3zm0 2c-2.33 0-7 1.17-7 3.5V19h14v-2.5c0-2.33-4.67-3.5-7-3.5zm8 0c-.29 0-.62.02-.97.05 1.16.84 1.97 1.97 1.97 3.45V19h6v-2.5c0-2.33-4.67-3.5-7-3.5z',
  menu: 'M3 18h18v-2H3v2zm0-5h18v-2H3v2zm0-7v2h18V6H3z',
  lock: 'M18 8h-1V6c0-2.76-2.24-5-5-5S7 3.24 7 6v2H6c-1.1 0-2 .9-2 2v10c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V10c0-1.1-.9-2-2-2zm-6 9c-1.1 0-2-.9-2-2s.9-2 2-2 2 .9 2 2-.9 2-2 2zm3.1-9H8.9V6c0-1.71 1.39-3.1 3.1-3.1 1.71 0 3.1 1.39 3.1 3.1v2z',
  download: 'M19 9h-4V3H9v6H5l7 7 7-7zM5 18v2h14v-2H5z',
  star: 'M12 17.27L18.18 21l-1.64-7.03L22 9.24l-7.19-.61L12 2 9.19 8.63 2 9.24l5.46 4.73L5.82 21z',
  heart: 'M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z',
  diamond: 'M12 2l10 10-10 10L2 12z',
  file: 'M14 2H6c-1.1 0-2 .9-2 2v16c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V8l-6-6zm4 18H6V4h7v5h5v11z',
  music: 'M12 3v10.55c-.59-.34-1.27-.55-2-.55-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4V7h4V3h-6z',
};
function icon(name, size = 16, cls = '') {
  const s = el('span', 'ic ' + cls);
  s.innerHTML = `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="currentColor" aria-hidden="true"><path d="${ICONS[name]}"/></svg>`;
  return s;
}
function setIcon(button, name, size = 18) { button.textContent = ''; button.append(icon(name, size)); }

// --- Tag, couleurs et initiales (identiques à l'application) ------------------
function tagOf(identity) {
  const A = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
  let bits = 0n;
  for (const c of identity.slice(0, 8)) bits = (bits << 4n) | BigInt(parseInt(c, 16) || 0);
  let out = '';
  for (let i = 0; i < 5; i++) out += A[Number((bits >> BigInt(27 - i * 5)) & 31n)];
  return out;
}
const utf8 = new TextEncoder();
function hashName(name) { let h = 0; for (const b of utf8.encode(name)) h = (Math.imul(h, 31) + b) >>> 0; return h; }
const AVATAR_COLORS = ['#407cdc', '#2ea064', '#d68a28', '#d05674', '#8664d6', '#229ea8', '#b29628', '#d86a42'];
const NAME_COLORS = ['#6eaaff', '#78d296', '#f0b45a', '#e68296', '#b496f0', '#64d2d2', '#dcc86e', '#f0966e'];
const avatarColor = (name) => AVATAR_COLORS[hashName(name) % 8];
function nameColor(name) {
  const c = NAME_COLORS[hashName(name) % 8];
  return S.settings.theme === 'clair' ? `color-mix(in srgb, ${c}, #000 45%)` : c;
}
// Image du serveur dans la barre de gauche (ou ses initiales).
function renderServerIcon() {
  const rail = $('rail-server');
  rail.replaceChildren();
  if (S.icon && S.token) {
    const img = el('img', 'rail-icon');
    img.alt = '';
    img.src = `${api(`file/${S.icon.id}`)}?t=${S.token}`;
    img.onerror = () => { rail.textContent = initials(S.serverName || ''); };
    rail.append(img);
  } else {
    rail.textContent = initials(S.serverName || '');
  }
}

function initials(name) {
  const w = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (!w.length) return '?';
  return ([...w[0]][0] + (w[1] ? [...w[1]][0] : '')).toUpperCase();
}
function avatar(name, size, square = false) {
  const a = el('span', 'avatar' + (square ? ' square' : ''), square ? initials(name) : [...initials(name)][0]);
  a.style.cssText = `width:${size}px;height:${size}px;font-size:${Math.round(size * 0.42)}px;background:${avatarColor(name)}`;
  return a;
}

// --- Notifications ------------------------------------------------------------
function toast(text, opts = {}) {
  const t = el('div', 'toast' + (opts.error ? ' error' : ''), text);
  $('toasts').append(t);
  setTimeout(() => t.remove(), opts.long ? 12000 : opts.error ? 8000 : 5000);
}

let audio = null; // AudioContext, créé au premier clic (exigence des navigateurs)
function beep(kind) {
  if (!audio || !S.settings.sounds || S.deafened) return;
  const notes = { join: [523, 784], leave: [784, 523], message: [880, 1175], connect: [523, 659, 784], friend: [659, 880, 1047], mute: [392], unmute: [587], share: [587, 880], poke: [988, 740, 988, 740, 1319] }[kind];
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

function applyTheme() {
  if (!THEMES.some(([id]) => id === S.settings.theme)) S.settings.theme = 'zogmate';
  document.body.dataset.theme = S.settings.theme;
}

// --- Connexion ----------------------------------------------------------------
function secret() {
  // Un secret par serveur derrière une passerelle : un serveur ne doit pas
  // pouvoir se faire passer pour vous sur un autre.
  const key = GATEWAY ? `secret:${TARGET.toLowerCase()}` : 'secret';
  let s = store.get(key, '');
  if (!/^[0-9a-f]{64}$/.test(s)) {
    s = Array.from(crypto.getRandomValues(new Uint8Array(32)), (b) => b.toString(16).padStart(2, '0')).join('');
    store.set(key, s);
  }
  return s;
}

function send(msg) {
  if (S.ws && S.ws.readyState === 1) S.ws.send(JSON.stringify(msg));
}

function connect(nickname, password) {
  S.closing = false;
  S.login = { nickname, password };
  const url = new URL(api('ws'), document.baseURI);
  url.protocol = url.protocol === 'http:' ? 'ws:' : 'wss:';
  url.search = '';
  const ws = new WebSocket(url);
  ws.binaryType = 'arraybuffer';
  S.ws = ws;
  ws.onopen = () => ws.send(JSON.stringify({ nickname, password: password || null, secret: secret() }));
  ws.onmessage = (ev) => {
    if (typeof ev.data === 'string') onControl(JSON.parse(ev.data));
    else onBinary(new Uint8Array(ev.data));
  };
  ws.onclose = () => { if (S.ws === ws && !S.closing) lost(); };
}

// Connexion coupée sans l'avoir demandé (réseau, veille, onglet endormi) : on
// revient tout seul, dans le même canal, sans perdre le fil des discussions.
const RETRY_DELAYS = [1000, 2000, 4000, 8000, 15000, 30000];
function lost() {
  S.ws = null;
  if ($('app').hidden || !S.login) return leave('Connexion au serveur perdue.');
  const me = S.clients.get(S.me);
  const channel = me && S.channels.get(me.channel);
  if (!S.resume) {
    S.resume = { attempt: 0, channel: channel ? channel.name : null };
    toast('Connexion perdue, reconnexion en cours…', { error: true });
  }
  const r = S.resume;
  if (r.attempt >= RETRY_DELAYS.length) {
    S.resume = null;
    return leave('Connexion au serveur perdue.');
  }
  clearTimeout(r.timer);
  r.timer = setTimeout(() => {
    if (S.resume !== r || S.closing) return;
    connect(S.login.nickname, S.login.password);
  }, RETRY_DELAYS[r.attempt++]);
}

function leave(reason) {
  S.closing = true;
  if (S.resume) { clearTimeout(S.resume.timer); S.resume = null; }
  if (S.ws) { try { S.ws.close(); } catch { /* déjà fermé */ } }
  S.ws = null;
  stopMic();
  for (const id of [...peers.keys()]) dropPeer(id);
  closeViewer();
  closeMenu();
  $('app').hidden = true;
  $('login').hidden = false;
  setNav(false); letSleep();
  $('modal').hidden = true;
  const err = $('login-error');
  err.hidden = !reason;
  err.textContent = reason || '';
}

setInterval(() => { if (S.ws) { S.pingAt = performance.now(); send({ Ping: { nonce: Date.now() } }); } }, 15000);

// --- Messages de contrôle -------------------------------------------------------
const myChannel = () => (S.clients.get(S.me) || {}).channel;
const myRank = () => ROLE_RANK[(S.clients.get(S.me) || {}).role] || 0;
// Agir sur quelqu'un demande une force supérieure à la protection de son rôle
// (un administrateur a 255 : il agit sur tous et reste intouchable).
const protectionOf = (u) => (u.role === 'Admin' ? 255 : ((S.roles || [])[ROLE_INDEX[u.role]] || {}).protection || 0);
const overcomes = (power, u) => (power || 0) > protectionOf(u);
const canMove = (u) => !!S.perms.move_users && overcomes(S.perms.move_power, u);
const canKick = (u) => !!S.perms.kick && overcomes(S.perms.kick_power, u);
const canBan = (u) => !!S.perms.ban && overcomes(S.perms.ban_power, u);
const manages = () => !!S.perms.manage_channels;
const nick = (id) => (S.clients.get(id) || {}).nickname || '?';
const channelName = (id) => (S.channels.get(id) || {}).name || '';
const capitalize = (s) => s.charAt(0).toUpperCase() + s.slice(1);

function sys(key, text) {
  if (!S.chats.has(key)) S.chats.set(key, []);
  const line = { sys: text };
  S.chats.get(key).push(line);
  if (key === S.tab) appendLine(line, true);
}

function onControl(m) {
  const [kind, v] = typeof m === 'string' ? [m, null] : Object.entries(m)[0];
  switch (kind) {
    case 'Session': S.token = v.token; S.identity = v.identity; renderServerIcon(); break;
    case 'Welcome':
      S.reactions.clear(); S.openChannels.clear(); S.listening.clear(); S.whisperTo = 0;
      onWelcome(v); renderVoiceStatus(); break;
    case 'OpenChannels': S.openChannels = new Set(v.ids); renderTree(); break;
    case 'Listening':
      if (v.channel) S.listening.set(v.client, v.channel); else S.listening.delete(v.client);
      renderTree(); renderVoiceStatus(); break;
    case 'Rejected': leave(v.reason ? `Déconnecté : ${v.reason}` : 'Déconnecté.'); break;
    case 'ChannelCreated': case 'ChannelUpdated': S.channels.set(v.id, v); renderTree(); renderTabs(); break;
    case 'ChannelDeleted': S.channels.delete(v.id); renderTree(); break;
    case 'ClientJoined': {
      if (S.friends[v.identity]) {
        beep('friend'); toast(`${v.nickname} vient de se connecter.`);
        noteFriend(v);
      } else if (v.channel === myChannel()) beep('join');
      // Il revient : sa conversation privée reprend sous son nouvel identifiant.
      const old = S.dms.find((k) => S.dmMeta.get(k)?.identity === v.identity && k !== 'd' + v.id && !S.clients.has(+k.slice(1)));
      const key = 'd' + v.id;
      if (old && !S.dms.includes(key)) {
        S.dms[S.dms.indexOf(old)] = key;
        for (const map of [S.chats, S.unread, S.dmMeta]) { if (map.has(old)) { map.set(key, map.get(old)); map.delete(old); } }
        if (S.tab === old) S.tab = key;
      }
      S.clients.set(v.id, v);
      renderAll(); break;
    }
    case 'ClientLeft': {
      const c = S.clients.get(v.id);
      S.clients.delete(v.id);
      if (c) {
        if (c.channel === myChannel() && v.id !== S.me) { beep('leave'); sys('c', `${c.nickname} est parti (${v.reason})`); }
        if (S.dms.includes('d' + v.id)) sys('d' + v.id, `${c.nickname} s'est déconnecté`);
      }
      S.friendRequests = S.friendRequests.filter((id) => id !== v.id);
      S.sentRequests.delete(v.id);
      S.talking.delete(v.id);
      dropPeer(v.id);
      if (S.watching === v.id) closeViewer();
      renderAll(); break;
    }
    case 'ClientMoved': {
      const c = S.clients.get(v.id);
      if (!c) break;
      const mine = myChannel(), old = c.channel;
      c.channel = v.channel;
      if (v.id === S.me) {
        // Nouveau canal : l'historique arrive juste après.
        closeViewer();
        S.chats.delete('c'); S.unread.delete('c');
        beep('join');
      } else if (v.channel === mine) { beep('join'); sys('c', `${c.nickname} a rejoint le canal`); }
      else if (old === mine) { beep('leave'); sys('c', `${c.nickname} a quitté le canal`); }
      if (S.watching === v.id && v.channel !== myChannel()) closeViewer();
      renderAll(); if (v.id === S.me) renderChat(); break;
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
        beep('share');
        sys('c', `${v.nickname} partage son écran : cliquez sur « ÉCRAN » à côté de son nom pour regarder`);
      }
      renderAll(); break;
    }
    case 'Permissions': S.perms = v; break;
    case 'Chat': onChat(v, true); break;
    case 'History': {
      // On garde le message d'accueil s'il est seul dans le fil.
      const cur = S.chats.get('c') || [];
      const keep = cur.length === 1 && cur[0].sys ? cur : [];
      S.chats.set('c', keep);
      for (const msg of v.messages) onChat(msg, false);
      if (S.tab === 'c') renderChat();
      break;
    }
    case 'Bans': S.bans = v; if (bansOpen) showBans(); break;
    case 'Notice': toast(v.message); break;
    case 'Error': toast(capitalize(v.message), { error: true }); break;
    case 'Pong': break;
    case 'ServerInfo': {
      S.serverName = v.name; S.roles = v.roles; S.icon = v.icon || null;
      renderServerIcon();
      $('server-name').textContent = v.name; $('server-name').title = v.name;
      document.title = `${v.name} · Zogmate`;
      renderAll();
      break;
    }
    case 'Reactions': {
      if (v.reactions.length) S.reactions.set(v.id, v.reactions); else S.reactions.delete(v.id);
      const row = document.querySelector(`#messages .msg[data-id="${v.id}"]`);
      if (row) {
        row.querySelector('.content').append(reactionsEl(v.id));
        followChat();
      }
      break;
    }
    case 'MessageDeleted': {
      S.reactions.delete(v.id);
      for (const [key, lines] of S.chats) S.chats.set(key, lines.filter((m) => m.id !== v.id));
      renderChat();
      break;
    }
    case 'Poke': {
      const c = S.clients.get(v.from);
      if (!c || !S.settings.pokes) break;
      beep('poke');
      if (v.voice && v.message && S.settings.pokeSpeech !== false && S.settings.sounds && !S.deafened) setTimeout(() => speakPoke(v.message, v.voice), 900);
      const text = `${c.nickname} vous a poké` + (v.message ? ` : ${v.message}` : ' !');
      toast('👉 ' + text, { long: true });
      if (!S.chats.has('c')) S.chats.set('c', []);
      S.chats.get('c').push({ sys: '👉 ' + text });
      if (S.tab === 'c') appendLine({ sys: '👉 ' + text }, true);
      document.body.classList.remove('wizz'); void document.body.offsetWidth; document.body.classList.add('wizz');
      if (document.hidden) document.title = `👉 ${c.nickname} vous a poké`;
      break;
    }
    case 'Settings': break;
    case 'FriendRequest': {
      const c = S.clients.get(v.from);
      if (!c) break;
      // Déjà ami de notre côté : on confirme sans redemander.
      if (S.friends[c.identity]) { send({ FriendAnswer: { client: c.id, accept: true } }); break; }
      if (S.friendRequests.includes(c.id)) break;
      S.friendRequests.push(c.id);
      beep('friend');
      toast(`${c.nickname}#${tagOf(c.identity)} veut vous ajouter en ami : répondez dans l'onglet « Amis ».`);
      renderPeople();
      break;
    }
    case 'FriendAnswer': {
      const c = S.clients.get(v.from);
      // On ignore les réponses à des demandes qu'on n'a pas envoyées.
      if (!c || !S.sentRequests.delete(v.from)) break;
      if (v.accept) { beep('friend'); noteFriend(c, true); toast(`${c.nickname} a accepté votre demande d'ami.`); }
      else toast(`${c.nickname} a refusé votre demande d'ami.`);
      renderAll();
      break;
    }
  }
}

function noteFriend(c, add = false) {
  if (!add && !S.friends[c.identity]) return;
  S.friends[c.identity] = { name: c.nickname, seen: Math.floor(Date.now() / 1000) };
  store.set('friends', S.friends);
}
function removeFriend(identity) {
  delete S.friends[identity];
  store.set('friends', S.friends);
  renderAll();
}
function askFriend(u) {
  if (S.sentRequests.has(u.id)) return;
  S.sentRequests.add(u.id);
  send({ FriendRequest: { client: u.id } });
  toast(`Demande d'ami envoyée à ${u.nickname}.`);
}
function answerFriend(id, accept) {
  const c = S.clients.get(id);
  S.friendRequests = S.friendRequests.filter((r) => r !== id);
  send({ FriendAnswer: { client: id, accept } });
  if (accept && c) { noteFriend(c, true); toast(`${c.nickname} fait maintenant partie de vos amis.`); }
  renderAll();
}

function onWelcome(v) {
  S.me = v.your_id;
  S.serverName = v.server_name;
  S.channels = new Map(v.channels.map((c) => [c.id, c]));
  S.clients = new Map(v.clients.map((c) => [c.id, c]));
  S.perms = v.permissions;
  S.roles = v.roles || [];
  S.icon = v.icon || null;
  const resumed = S.resume;
  S.resume = null;
  if (resumed) {
    // Retour après une coupure : les discussions restent affichées.
    clearTimeout(resumed.timer);
  } else {
    S.chats = new Map(); S.unread = new Map(); S.dms = []; S.dmMeta = new Map(); S.tab = 'c';
  }
  S.friendRequests = []; S.sentRequests = new Set(); S.talking = new Set(); S.bans = null;
  if (resumed) { if (!S.chats.has('c')) S.chats.set('c', []); S.chats.get('c').push({ sys: 'Connexion rétablie.' }); }
  else if (v.motd) S.chats.set('c', [{ sys: v.motd }]);
  $('login').hidden = true;
  $('app').hidden = false;
  keepAwake();
  $('server-name').textContent = v.server_name;
  $('server-name').title = v.server_name;
  document.title = `${v.server_name} · Zogmate`;
  const rail = $('rail-server');
  renderServerIcon();
  rail.style.background = avatarColor(v.server_name);
  rail.title = v.server_name;
  const me = S.clients.get(S.me);
  $('me-name').textContent = me.nickname;
  $('me-tag').textContent = '#' + tagOf(me.identity);
  $('me-avatar').textContent = '';
  $('me-avatar').append(avatar(me.nickname, 34));
  for (const c of S.clients.values()) noteFriend(c);
  renderAll(); renderChat();
  pushState();
  if (!S.settings.pokes) send({ SetPrefs: { accept_pokes: false } });
  if (resumed) {
    const back = resumed.channel && [...S.channels.values()].find((c) => c.name === resumed.channel);
    if (back && back.id !== me.channel && (!back.has_password || myRank() >= 1)) {
      send({ JoinChannel: { channel: back.id, password: null } });
    }
    toast('Connexion rétablie.');
    return;
  }
  beep('connect');
  if (v.rules && store.get('rules', '') !== v.rules) {
    modal((card, close) => {
      card.append(el('h2', '', 'Règlement du serveur'), el('pre', '', v.rules));
      const row = el('div', 'row end');
      const no = el('button', '', 'Refuser et quitter');
      const yes = el('button', 'primary', "J'accepte");
      no.onclick = () => { close(); leave('Vous avez refusé le règlement.'); };
      yes.onclick = () => { store.set('rules', v.rules); close(); };
      row.append(yes, no);
      card.append(row);
    }, false);
  }
}

function renderAll() { renderTree(); renderTabs(); renderPeople(); }

// --- Arbre des canaux -------------------------------------------------------------
const byPosition = (a, b) => (a.position || 0) - (b.position || 0) || a.id - b.id;

function renderTree() {
  const tree = $('tree');
  const scroll = tree.scrollTop;
  tree.textContent = '';
  const mine = myChannel();
  const byParent = new Map();
  for (const c of [...S.channels.values()].sort(byPosition)) {
    const k = c.parent || 0;
    if (!byParent.has(k)) byParent.set(k, []);
    byParent.get(k).push(c);
  }
  const users = [...S.clients.values()].sort((a, b) => a.nickname.toLowerCase().localeCompare(b.nickname.toLowerCase()));
  const add = (parent, depth) => {
    if (depth > 12) return;
    for (const c of byParent.get(parent) || []) {
      const members = users.filter((u) => u.channel === c.id);
      const current = c.id === mine;
      const row = el('div', 'chan' + (current ? ' current' : ''));
      row.dataset.ch = c.id;
      row.style.marginLeft = depth * 14 + 'px';
      const open = S.openChannels.has(c.id);
      const listened = S.listening.get(S.me) === c.id;
      row.append(icon(c.has_password ? 'lock' : 'sound', 14), el('span', 'grow clip', c.name));
      if (open) row.append(el('span', 'ear' + (listened ? ' on' : ''), '👂'));
      if (c.max_clients) row.append(el('span', 'count', `${members.length}/${c.max_clients}`));
      row.title = current ? 'Vous êtes ici' : (c.topic ? c.topic + '\n' : '')
        + (listened ? 'Vous écoutez ce canal sans y être (clic droit pour arrêter)'
          : open ? 'Écoute ouverte : clic droit, « Écouter ce canal », pour l\'entendre sans le rejoindre. Double-cliquez pour rejoindre.'
            : 'Double-cliquez pour rejoindre');
      row.ondblclick = () => joinChannel(c);
      row.oncontextmenu = (ev) => { ev.preventDefault(); ev.stopPropagation(); channelMenu(c, ev); };
      if (manages()) dragChannel(row, c);
      tree.append(row);
      for (const u of members) tree.append(userRow(u, c, depth, current || listened));
      // Ceux qui écoutent ce canal depuis le leur.
      for (const u of users.filter((x) => S.listening.get(x.id) === c.id)) {
        const l = el('div', 'user listener');
        l.style.marginLeft = depth * 14 + 18 + 'px';
        l.append(el('span', 'ear', '👂'), el('span', 'name grow clip', u.nickname));
        const from = S.channels.get(u.channel);
        l.title = `${u.nickname} écoute ce canal depuis « ${from ? from.name : ''} »`;
        if (u.id !== S.me) l.oncontextmenu = (ev) => { ev.preventDefault(); userMenu(u, ev); };
        tree.append(l);
      }
      add(c.id, depth + 1);
    }
  };
  add(0, 0);
  tree.scrollTop = scroll;
  const n = S.clients.size;
  const role = (S.clients.get(S.me) || {}).role;
  $('server-count').textContent = `${n} connecté${n > 1 ? 's' : ''}` + (myRank() > 0 ? ` · ${roleName(role).toLowerCase()}` : '');
}

function userRow(u, c, depth, current) {
  const isMe = u.id === S.me;
  const movable = isMe || canMove(u);
  const line = el('div', 'user' + (isMe ? ' me' : ''));
  line.dataset.ch = c.id;
  line.style.marginLeft = depth * 14 + 18 + 'px';
  const av = avatar(u.nickname, 22);
  av.id = 'av-' + u.id;
  if (S.talking.has(u.id)) av.classList.add('talk');
  line.append(av, el('span', 'name grow clip', u.nickname));
  const state = el('span', 'state');
  if (u.sharing) {
    const live = el('button', 'badge-live' + (S.watching === u.id ? ' watching' : ''), 'ÉCRAN');
    if (!isMe && current) live.onclick = (ev) => { ev.stopPropagation(); watch(u.id); };
    state.append(live);
  }
  if (isWhispering(u.id)) state.append(el('span', 'whisper-in', '🤫'));
  if (S.friends[u.identity]) state.append(icon('heart', 12, 'red'));
  if (u.role === 'Admin') state.append(icon('star', 13, 'gold'));
  else if (u.role === 'Moderator') state.append(icon('diamond', 11, 'accent'));
  if (u.deafened) state.append(icon('soundOff', 13, 'red'));
  else if (u.muted) state.append(icon('micOff', 13, 'red'));
  line.append(state);
  line.title = `${u.nickname}#${tagOf(u.identity)}` + (u.sharing && !isMe
    ? (current ? '\nCliquez sur ÉCRAN pour regarder son partage' : '\nRejoignez son canal pour regarder son écran')
    : isMe ? '\nGlissez-vous sur un canal pour le rejoindre'
      : movable ? '\nDouble-clic : message privé · glissez-le sur un canal pour le déplacer' : '\nDouble-clic : message privé');
  if (!isMe) {
    line.ondblclick = () => openDm(u.id);
    line.oncontextmenu = (ev) => { ev.preventDefault(); userMenu(u, ev); };
  } else line.oncontextmenu = (ev) => ev.preventDefault();
  if (movable) makeDraggable(line, u);
  return line;
}

// --- Glisser-déposer d'un utilisateur vers un canal ----------------------------------
function makeDraggable(node, u) {
  node.draggable = true;
  node.addEventListener('dragstart', (ev) => {
    S.dragUser = u.id;
    ev.dataTransfer.effectAllowed = 'move';
    ev.dataTransfer.setData('text/plain', u.nickname);
    const ghost = $('drag-ghost');
    ghost.textContent = '';
    ghost.append(avatar(u.nickname, 20), el('span', '', u.nickname));
    ghost.hidden = false;
    ev.dataTransfer.setDragImage(ghost, -14, -10);
    node.classList.add('dragging');
  });
  node.addEventListener('dragend', () => { S.dragUser = 0; node.classList.remove('dragging'); $('drag-ghost').hidden = true; clearDropTarget(); });
}
function clearDropTarget() { for (const n of document.querySelectorAll('.chan.drop')) n.classList.remove('drop'); }
function dropChannel(ev) {
  const u = S.clients.get(S.dragUser);
  const node = ev.target.closest && ev.target.closest('[data-ch]');
  if (!u || !node) return null;
  const c = S.channels.get(+node.dataset.ch);
  return c && c.id !== u.channel ? c : null;
}
$('tree').addEventListener('dragover', (ev) => {
  if (!S.dragUser) return;
  const c = dropChannel(ev);
  clearDropTarget();
  if (!c) return;
  ev.preventDefault();
  ev.dataTransfer.dropEffect = 'move';
  const row = document.querySelector(`.chan[data-ch="${c.id}"]`);
  if (row) row.classList.add('drop');
});
$('tree').addEventListener('dragleave', (ev) => { if (!$('tree').contains(ev.relatedTarget)) clearDropTarget(); });
$('tree').addEventListener('drop', (ev) => {
  if (!S.dragUser) return;
  ev.preventDefault();
  const c = dropChannel(ev), id = S.dragUser;
  clearDropTarget();
  if (!c) return;
  if (id === S.me) joinChannel(c);
  else send({ Move: { client: id, channel: c.id } });
});

// --- Glisser-déposer d'un canal pour le changer de place (administrateur) -------------
function dragChannel(row, c) {
  row.draggable = true;
  row.addEventListener('dragstart', (ev) => {
    S.dragChannel = c.id;
    ev.dataTransfer.effectAllowed = 'move';
    ev.dataTransfer.setData('text/plain', c.name);
  });
  row.addEventListener('dragend', () => { S.dragChannel = 0; clearChannelDrop(); });
}
function clearChannelDrop() {
  for (const n of document.querySelectorAll('.drop-before, .drop-after, .drop-into, .drop-end')) n.classList.remove('drop-before', 'drop-after', 'drop-into', 'drop-end');
}
// Où tomberait le canal : tiers haut = avant, tiers bas = après, milieu = sous-canal.
function channelDropTarget(ev) {
  const row = ev.target.closest && ev.target.closest('.chan');
  if (!row) return { end: true };
  const c = S.channels.get(+row.dataset.ch);
  if (!c || c.id === S.dragChannel) return null;
  const r = row.getBoundingClientRect(), t = (ev.clientY - r.top) / r.height;
  return { row, c, zone: t < 0.3 ? 'before' : t > 0.7 ? 'after' : 'into' };
}
$('tree').addEventListener('dragover', (ev) => {
  if (!S.dragChannel) return;
  clearChannelDrop();
  const t = channelDropTarget(ev);
  if (!t) return;
  ev.preventDefault();
  ev.dataTransfer.dropEffect = 'move';
  if (t.end) $('tree').classList.add('drop-end');
  else t.row.classList.add('drop-' + t.zone);
});
$('tree').addEventListener('drop', (ev) => {
  if (!S.dragChannel) return;
  ev.preventDefault();
  const t = channelDropTarget(ev), channel = S.dragChannel;
  clearChannelDrop();
  if (!t) return;
  if (t.end) return send({ MoveChannel: { channel, parent: null, before: null } });
  const parent = t.c.parent || null;
  if (t.zone === 'into') return send({ MoveChannel: { channel, parent: t.c.id, before: null } });
  if (t.zone === 'before') return send({ MoveChannel: { channel, parent, before: t.c.id } });
  const siblings = [...S.channels.values()].filter((x) => (x.parent || null) === parent).sort(byPosition);
  const next = siblings.slice(siblings.indexOf(t.c) + 1).find((x) => x.id !== channel);
  send({ MoveChannel: { channel, parent, before: next ? next.id : null } });
});
// Clic droit dans le vide sous les canaux : créer un canal.
$('tree').addEventListener('contextmenu', (ev) => {
  if (ev.target.closest('.chan, .user')) return;
  ev.preventDefault();
  if (S.perms.create_channels) openMenu(ev, (m) => m.item('Créer un canal…', () => createChannel(null)));
});

function joinChannel(c) {
  if (c.id === myChannel()) return;
  if (!c.has_password || myRank() >= 1) return send({ JoinChannel: { channel: c.id, password: null } });
  dialog('Canal protégé', (card, ok) => {
    card.append(el('div', 'muted', `« ${c.name} » demande un mot de passe.`));
    const input = el('input');
    input.type = 'password'; input.placeholder = 'Mot de passe du canal';
    card.append(input);
    ok('Rejoindre', () => send({ JoinChannel: { channel: c.id, password: input.value } }));
    return input;
  });
}

// --- Menus contextuels ---------------------------------------------------------------
function closeMenu() { $('menu').hidden = true; $('menu').className = 'menu'; }
function openMenu(ev, build) {
  const menu = $('menu');
  const fill = (builder) => {
    menu.textContent = '';
    builder({
      title: (text, sub) => { menu.append(el('div', 'title strong clip', text)); if (sub) menu.append(el('div', 'sub muted small', sub)); },
      sep: () => menu.append(el('hr')),
      item: (label, fn, opts = {}) => {
        const b = el('button', (opts.cls || '') + (opts.checked ? ' checked' : ''), label);
        b.disabled = !!opts.disabled;
        b.onclick = (e) => { e.stopPropagation(); if (opts.keep) fn(); else { closeMenu(); fn(); } };
        menu.append(b);
        return b;
      },
      sub: (label, builder2) => {
        const b = el('button', '', label + '  ›');
        b.onclick = (e) => { e.stopPropagation(); fill((m) => { m.item('‹  Retour', () => fill(builder), { keep: true }); m.sep(); builder2(m); }); place(); };
        menu.append(b);
      },
      node: (n) => menu.append(n),
    });
  };
  const x = ev.clientX, y = ev.clientY;
  const place = () => {
    const r = menu.getBoundingClientRect();
    menu.style.left = Math.max(4, Math.min(x, innerWidth - r.width - 8)) + 'px';
    menu.style.top = Math.max(4, Math.min(y, innerHeight - r.height - 8)) + 'px';
  };
  fill(build);
  menu.hidden = false;
  place();
}
document.addEventListener('pointerdown', (e) => { if (!$('menu').contains(e.target)) closeMenu(); }, true);
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  closeMenu();
  if (!$('modal').hidden && $('modal').dataset.locked !== '1') $('modal').hidden = true;
});

function channelMenu(c, ev) {
  const current = c.id === myChannel();
  if (current && !S.perms.create_channels && myRank() < 1 && !manages() && !S.openChannels.has(c.id)) return;
  openMenu(ev, (m) => {
    if (!current) m.item('Rejoindre', () => joinChannel(c));
    const editable = manages() || (myRank() >= 1 && !c.permanent);
    if (editable) m.item('Modifier le canal…', () => editChannel(c));
    if (S.perms.create_channels) m.item('Créer un sous-canal…', () => createChannel(c.id));
    const open = S.openChannels.has(c.id);
    if (open && !current) {
      if (S.listening.get(S.me) === c.id) m.item("Arrêter d'écouter", () => send({ Listen: { channel: null } }));
      else m.item('Écouter ce canal', () => send({ Listen: { channel: c.id } }));
    }
    if (editable) {
      m.item(open ? "Fermer l'écoute ouverte" : 'Ouvrir en écoute ouverte',
        () => send({ SetOpenListen: { channel: c.id, open: !open } }));
    }
    if (editable) m.item('Supprimer le canal', () => send({ DeleteChannel: { channel: c.id } }));
  });
}

function userMenu(u, ev) {
  openMenu(ev, (m) => {
    m.title(u.nickname, '#' + tagOf(u.identity));
    m.sep();
    m.item('Message privé', () => openDm(u.id));
    if (u.sharing && (u.channel === myChannel() || S.listening.get(S.me) === u.channel)) m.item('Regarder son écran', () => watch(u.id));
    if (S.whisperTo === u.id) m.item('Ne plus chuchoter', () => setWhisper(0));
    else m.item('Chuchoter', () => setWhisper(u.id));
    if (S.friends[u.identity]) m.item('Retirer des amis', () => removeFriend(u.identity));
    else if (S.sentRequests.has(u.id)) m.item("Demande d'ami envoyée", () => {}, { disabled: true });
    else m.item('Ajouter en ami', () => askFriend(u));
    const row = el('div', 'slider');
    const vol = el('input');
    vol.type = 'range'; vol.min = 0; vol.max = 200; vol.value = S.userVolume[u.identity] ?? 100;
    vol.oninput = () => {
      S.userVolume[u.identity] = +vol.value;
      store.set('userVolume', S.userVolume);
      const p = peers.get(u.id);
      if (p) p.gain.gain.value = vol.value / 100;
    };
    row.append(vol, el('span', 'muted', 'Volume'));
    m.node(row);
    if (S.perms.poke) m.item('👉  Poke', () => pokeDialog(u));
    if (canMove(u) || canKick(u) || canBan(u)) m.sep();
    if (canMove(u)) {
      m.sub('Déplacer vers', (s) => {
        for (const c of [...S.channels.values()].sort(byPosition)) {
          if (c.id !== u.channel) s.item(c.name, () => send({ Move: { client: u.id, channel: c.id } }));
        }
      });
    }
    if (canKick(u)) m.item('Expulser…', () => kickDialog(u));
    if (canBan(u)) m.item('Bannir…', () => banDialog(u));
    if (myRank() === 2) {
      m.sub('Rôle', (s) => {
        for (const role of ['Member', 'Moderator', 'Admin']) s.item(roleName(role), () => send({ SetRole: { client: u.id, role } }), { checked: u.role === role });
      });
    }
  });
}

// Voix proposées pour lire le petit mot d'un poke (mêmes numéros que l'application).
const POKE_VOICES = [['Non, sans voix', 0], ['Voix féminine', 1], ['Voix masculine', 2], ['Voix grave', 3], ['Voix aiguë', 4]];
function speakPoke(text, voice) {
  if (!voice || !text || !('speechSynthesis' in window)) return;
  const u = new SpeechSynthesisUtterance(String(text).slice(0, 200));
  const lang = (navigator.language || 'fr-FR');
  u.lang = lang;
  u.volume = Math.min(1, S.settings.volume / 100);
  // Les voix dépendent du navigateur et du système : chaque réglage prend une voix
  // différente quand il y en a assez, et force nettement la hauteur et le débit sinon.
  const all = speechSynthesis.getVoices().filter((v) => v.lang && v.lang.slice(0, 2) === lang.slice(0, 2));
  const isFemale = (v) => /female|femme|hortense|julie|am[ée]lie|marie|denise|elsa|audrey|aur[ée]lie|virginie|c[ée]line|l[ée]a|zira|susan|samantha|jenny|aria|eloise|vivienne|brigitte|coralie|jacqueline|yvette/i.test(v.name);
  const isMale = (v) => !isFemale(v) && /male|homme|paul|thomas|henri|nicolas|claude|daniel|david|george|guy|alain|jerome|j[ée]r[ôo]me|maurice|yves|antoine|guillaume|remy|r[ée]my|fabrice|mark|ryan/i.test(v.name);
  const f = all.filter(isFemale), m = all.filter(isMale), any = all[0];
  const plans = {
    1: f[0] ? [f[0], 1.1, 1] : m[0] ? [m[0], 1.6, 1.05] : [any, 1.2, 1],
    2: m[0] ? [m[0], 0.95, 1] : f[0] ? [f[0], 0.6, 0.95] : [any, 0.7, 0.95],
    3: m[1] ? [m[1], 0.55, 0.85] : m[0] ? [m[0], 0.3, 0.8] : [f[0] || any, 0.1, 0.75],
    4: f[1] ? [f[1], 1.6, 1.15] : f[0] ? [f[0], 2, 1.25] : [any, 2, 1.25],
  };
  const [chosen, pitch, rate] = plans[voice] || [any, 1, 1];
  if (chosen) u.voice = chosen;
  u.pitch = pitch; u.rate = rate;
  speechSynthesis.cancel();
  speechSynthesis.speak(u);
}
function pokeDialog(u) {
  dialog(`Poker ${u.nickname}`, (card, ok) => {
    card.append(el('p', 'muted small', 'Un son retentit chez lui et sa fenêtre tremble, sauf s\'il a désactivé les pokes.'));
    const field = (label, input) => { const l = el('label', '', label); l.append(input); card.append(l); return input; };
    const text = field('Petit mot (facultatif)', el('input'));
    text.maxLength = 100; text.placeholder = '« Tu viens ? »';
    const voice = field('Lu à voix haute chez lui', el('select'));
    for (const [label, n] of POKE_VOICES) { const o = el('option', '', label); o.value = n; voice.append(o); }
    voice.value = String(store.get('pokeVoice', 1));
    const listen = el('button', '', '▶  Écouter'); listen.type = 'button';
    listen.onclick = () => speakPoke(text.value.trim(), +voice.value);
    card.append(listen);
    card.append(el('p', 'muted small', 'La voix est celle de son appareil : elle peut différer de l\'écoute ici.'));
    setTimeout(() => text.focus(), 0);
    ok('👉  Poker', () => {
      const message = text.value.trim().slice(0, 100);
      store.set('pokeVoice', +voice.value);
      send({ Poke: { client: u.id, message, voice: message ? +voice.value : 0 } });
    });
  });
}

function serverMenu(ev) {
  openMenu(ev, (m) => {
    m.item('Copier le lien navigateur', () => copy(GATEWAY ? location.href : location.origin, 'Lien navigateur copié.'));
    m.sep();
    m.item('Utiliser une clé de privilège…', () => dialog('Clé de privilège', (card, ok) => {
      card.append(el('div', 'muted', 'Clé affichée par le serveur à son premier lancement : elle donne le rôle administrateur.'));
      const input = el('input'); input.placeholder = 'Clé'; input.maxLength = 200;
      card.append(input);
      ok('Valider', () => send({ UsePrivilegeKey: { key: input.value.trim() } }));
      return input;
    }));
    if (S.perms.create_channels) m.item('Créer un canal…', () => createChannel(null));
    if (S.perms.ban) m.item('Bannissements…', () => { S.bans = null; send('ListBans'); showBans(); });
    m.sep();
    m.item('Se déconnecter', confirmLeave, { cls: 'danger' });
  });
}
$('btn-menu').onclick = (ev) => { const r = ev.currentTarget.getBoundingClientRect(); serverMenu({ clientX: r.left, clientY: r.bottom + 4 }); };

function copy(text, done) {
  (navigator.clipboard ? navigator.clipboard.writeText(text) : Promise.reject()).then(() => toast(done), () => toast(text));
}

// --- Boîtes de dialogue ----------------------------------------------------------------
function modal(build, closable = true) {
  const card = $('modal-card');
  card.textContent = '';
  $('modal').dataset.locked = closable ? '0' : '1';
  bansOpen = false;
  build(card, () => { $('modal').hidden = true; bansOpen = false; });
  $('modal').hidden = false;
}
$('modal').addEventListener('pointerdown', (e) => { if (e.target === $('modal') && $('modal').dataset.locked !== '1') { $('modal').hidden = true; bansOpen = false; } });

// Boîte « titre, champs, Valider / Annuler » : mêmes boutons que l'application.
function dialog(title, build) {
  modal((card, close) => {
    card.append(el('h2', '', title));
    const row = el('div', 'row');
    let submit = () => {};
    const focus = build(card, (label, fn) => {
      const ok = el('button', 'primary', label);
      submit = () => { if (fn() !== false) close(); };
      ok.onclick = submit;
      row.append(ok);
    });
    const cancel = el('button', '', 'Annuler');
    cancel.onclick = close;
    row.append(cancel);
    card.append(row);
    card.onkeydown = (e) => { if (e.key === 'Enter' && e.target.tagName === 'INPUT') { e.preventDefault(); submit(); } };
    if (focus) setTimeout(() => focus.focus(), 0);
  });
}

function createChannel(parent) {
  dialog(parent ? 'Créer un sous-canal' : 'Créer un canal', (card, ok) => {
    const name = el('input'); name.maxLength = 40;
    const pw = el('input'); pw.type = 'password';
    const l1 = el('label', '', 'Nom'); l1.append(name);
    const l2 = el('label', '', 'Mot de passe (facultatif)'); l2.append(pw);
    card.append(l1, l2);
    const perm = el('input'); perm.type = 'checkbox';
    const note = el('div', 'muted small', 'Un canal temporaire disparaît quand il est vide.');
    if (manages()) {
      const l3 = el('label', 'check'); l3.append(perm, 'Canal permanent');
      card.append(l3);
      perm.onchange = () => { note.hidden = perm.checked; };
    }
    card.append(note);
    ok('Créer', () => {
      if (!name.value.trim()) return false;
      send({ CreateChannel: { name: name.value.trim(), parent, password: pw.value || null, permanent: perm.checked } });
    });
    return name;
  });
}

function editChannel(c) {
  dialog('Modifier le canal', (card, ok) => {
    const name = el('input'); name.maxLength = 40; name.value = c.name;
    const topic = el('input'); topic.maxLength = 200; topic.value = c.topic || '';
    const pw = el('input'); pw.type = 'password';
    pw.placeholder = c.has_password ? 'Inchangé' : 'Aucun';
    const limit = el('input'); limit.type = 'number'; limit.min = 0; limit.max = 9999; limit.placeholder = 'Illimité';
    limit.value = c.max_clients || '';
    const l1 = el('label', '', 'Nom'); l1.append(name);
    const l2 = el('label', '', 'Sujet (affiché au survol)'); l2.append(topic);
    const l3 = el('label', '', 'Mot de passe'); l3.append(pw);
    const l4 = el('label', '', 'Nombre de places (vide : illimité)'); l4.append(limit);
    card.append(l1, l2, l3);
    const remove = el('input'); remove.type = 'checkbox';
    if (c.has_password) {
      const l5 = el('label', 'check'); l5.append(remove, 'Retirer le mot de passe');
      card.append(l5);
    }
    card.append(l4);
    ok('Enregistrer', () => {
      if (!name.value.trim()) return false;
      send({ EditChannel: {
        channel: c.id, name: name.value.trim(), topic: topic.value.trim(),
        password: remove.checked ? null : (pw.value || null),
        keep_password: !remove.checked && !pw.value,
        max_clients: +limit.value > 0 ? Math.min(+limit.value, 9999) : null,
      } });
    });
    return name;
  });
}

function kickDialog(u) {
  dialog(`Expulser ${u.nickname}`, (card, ok) => {
    const reason = el('input'); reason.maxLength = 200;
    const l = el('label', '', 'Motif'); l.append(reason);
    card.append(l);
    ok('Expulser', () => send({ Kick: { client: u.id, reason: reason.value } }));
    return reason;
  });
}

function banDialog(u) {
  dialog(`Bannir ${u.nickname}`, (card, ok) => {
    const reason = el('input'); reason.maxLength = 200;
    const l = el('label', '', 'Motif'); l.append(reason);
    let minutes = 60;
    const row = el('div', 'row');
    row.append(el('span', 'muted', 'Durée'));
    for (const [m, label] of [[60, '1 heure'], [1440, '1 jour'], [10080, '1 semaine'], [null, 'Définitif']]) {
      const b = el('button', 'ghost' + (m === minutes ? ' on' : ''), label);
      b.type = 'button';
      b.onclick = () => { minutes = m; for (const x of row.querySelectorAll('button')) x.classList.toggle('on', x === b); };
      row.append(b);
    }
    card.append(l, row);
    ok('Bannir', () => send({ Ban: { client: u.id, reason: reason.value, minutes } }));
    return reason;
  });
}

let bansOpen = false;
function showBans() {
  modal((card, close) => {
    card.append(el('h2', '', 'Bannissements'));
    if (!S.bans) card.append(el('div', 'muted', 'Chargement…'));
    else if (!S.bans.length) card.append(el('div', 'muted', 'Aucun bannissement.'));
    else S.bans.forEach((b, index) => {
      const line = el('div', 'ban');
      const info = el('div', 'grow');
      info.append(el('div', 'strong clip', b.nickname || b.ip || '?'));
      const until = b.until ? `jusqu'au ${new Date(b.until * 1000).toLocaleString([], { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' })}` : 'définitif';
      info.append(el('div', 'muted small', `${b.reason || 'sans motif'} · par ${b.by} · ${until}`));
      const lift = el('button', '', 'Lever');
      lift.onclick = () => { send({ Unban: { index } }); send('ListBans'); };
      line.append(info, lift);
      card.append(line);
    });
    const row = el('div', 'row end');
    const done = el('button', '', 'Fermer');
    done.onclick = close;
    row.append(done);
    card.append(row);
  });
  bansOpen = true;
}

function confirmLeave() {
  dialog('Quitter le serveur ?', (card, ok) => {
    card.append(el('div', 'muted', `Vous allez vous déconnecter de « ${S.serverName} ».`));
    ok('Se déconnecter', () => leave(''));
  });
}

function addFriendDialog() {
  dialog('Ajouter un ami', (card, ok) => {
    card.append(el('div', 'muted', 'Saisissez son tag (par exemple Pseudo#AB12C). Votre ami doit être connecté à ce serveur : la demande passe par lui.'));
    const input = el('input'); input.placeholder = 'Pseudo#TAG'; input.maxLength = 48;
    card.append(input);
    ok('Envoyer la demande', () => {
      const tag = input.value.split('#').pop().trim().toUpperCase().replace(/O/g, '0').replace(/[IL]/g, '1').replace(/U/g, 'V');
      const u = [...S.clients.values()].find((c) => c.id !== S.me && tagOf(c.identity) === tag);
      if (!u) { toast("Personne avec ce tag n'est connecté à ce serveur.", { error: true }); return false; }
      if (S.friends[u.identity]) { toast(`${u.nickname} est déjà dans vos amis.`); return; }
      askFriend(u);
    });
    return input;
  });
}

// --- Panneau de droite : membres et amis -----------------------------------------------
function personRow(name, sub, friend, online) {
  const row = el('div', 'person' + (online ? '' : ' away'));
  const av = avatar(name, 30);
  if (!online) av.classList.add('away');
  av.append(el('span', 'presence' + (online ? ' on' : '')));
  const text = el('div', 'grow clip');
  text.append(el('div', 'name clip', friend ? `${name} ★` : name), el('div', 'sub clip', sub));
  row.append(av, text);
  return row;
}

function renderPeople() {
  // Fenêtre étroite : le panneau passe par-dessus le tchat, il ne s'ouvre
  // donc que sur demande et se referme dès qu'on clique ailleurs.
  const shown = narrow() ? S.peopleOver : S.showPeople;
  $('app').classList.toggle('no-people', !shown);
  $('btn-people').classList.toggle('on', shown);
  syncScrim();
  const tabs = $('people-tabs');
  tabs.textContent = '';
  const pending = S.friendRequests.length;
  for (const [key, label] of [['members', 'Membres'], ['friends', pending ? `Amis (${pending})` : 'Amis']]) {
    const b = el('button', 'ghost' + (S.peopleTab === key ? ' on' : ''), label);
    b.onclick = () => { S.peopleTab = key; renderPeople(); };
    tabs.append(b);
  }
  const list = $('people-list');
  const scroll = list.scrollTop;
  list.textContent = '';
  const sorted = (arr) => arr.sort((a, b) => a.nickname.toLowerCase().localeCompare(b.nickname.toLowerCase()));
  if (S.peopleTab === 'members') {
    for (const role of ['Admin', 'Moderator', 'Member']) {
      const title = roleName(role).toUpperCase();
      const group = sorted([...S.clients.values()].filter((c) => c.role === role));
      if (!group.length) continue;
      list.append(el('div', 'section', `${title} · ${group.length}`));
      for (const c of group) {
        const row = personRow(c.nickname, channelName(c.channel), !!S.friends[c.identity], true);
        row.title = `${c.nickname}#${tagOf(c.identity)}`;
        if (c.id !== S.me) {
          row.ondblclick = () => openDm(c.id);
          row.oncontextmenu = (ev) => { ev.preventDefault(); userMenu(c, ev); };
        } else row.oncontextmenu = (ev) => ev.preventDefault();
        if (c.id === S.me || canMove(c)) makeDraggable(row, c);
        list.append(row);
      }
    }
  } else {
    const me = S.clients.get(S.me);
    const mine = me ? `${me.nickname}#${tagOf(me.identity)}` : '';
    const box = el('div', 'box');
    box.append(el('div', 'muted small', 'VOTRE TAG'), el('div', 'strong clip', mine));
    const row = el('div', 'row');
    const cp = el('button', '', 'Copier'); cp.onclick = () => copy(mine, 'Tag copié.');
    const addb = el('button', '', 'Ajouter un ami'); addb.onclick = addFriendDialog;
    row.append(cp, addb);
    box.append(row);
    list.append(box);
    for (const id of S.friendRequests) {
      const c = S.clients.get(id);
      if (!c) continue;
      const req = el('div', 'box request');
      req.append(el('div', '', `${c.nickname}#${tagOf(c.identity)} veut vous ajouter en ami.`));
      const r2 = el('div', 'row');
      const yes = el('button', 'primary', 'Accepter'); yes.onclick = () => answerFriend(id, true);
      const no = el('button', '', 'Refuser'); no.onclick = () => answerFriend(id, false);
      r2.append(yes, no);
      req.append(r2);
      list.append(req);
    }
    const all = Object.entries(S.friends).map(([identity, f]) => ({ identity, f, c: [...S.clients.values()].find((c) => c.identity === identity) }));
    if (!all.length) list.append(el('div', 'section', "Pas encore d'amis. Faites un clic droit sur quelqu'un puis « Ajouter en ami », ou saisissez son tag."));
    const here = all.filter((x) => x.c);
    if (here.length) list.append(el('div', 'section', `EN LIGNE ICI · ${here.length}`));
    for (const { identity, c } of here) {
      const r3 = personRow(c.nickname, channelName(c.channel), true, true);
      r3.ondblclick = () => openDm(c.id);
      r3.oncontextmenu = (ev) => {
        ev.preventDefault();
        openMenu(ev, (m) => {
          m.title(c.nickname, '#' + tagOf(identity));
          m.item('Message privé', () => openDm(c.id));
          if (c.channel !== myChannel()) m.item('Rejoindre son canal', () => { const ch = S.channels.get(c.channel); if (ch) joinChannel(ch); });
          m.item('Retirer des amis', () => removeFriend(identity));
        });
      };
      list.append(r3);
    }
    const away = all.filter((x) => !x.c);
    if (away.length) list.append(el('div', 'section', `AILLEURS OU HORS LIGNE · ${away.length}`));
    for (const { identity, f } of away) {
      const r4 = personRow(f.name, f.seen ? `vu ici · ${fmtTime(f.seen)}` : '#' + tagOf(identity), true, false);
      r4.title = `${f.name}#${tagOf(identity)}`;
      r4.oncontextmenu = (ev) => {
        ev.preventDefault();
        openMenu(ev, (m) => { m.title(f.name, '#' + tagOf(identity)); m.item('Retirer des amis', () => removeFriend(identity)); });
      };
      list.append(r4);
    }
  }
  list.scrollTop = scroll;
}
const narrow = () => innerWidth <= 1000;
$('btn-people').onclick = (e) => {
  e.stopPropagation();
  if (narrow()) { S.peopleOver = !S.peopleOver; setNav(false); }
  else { S.showPeople = !S.showPeople; store.set('showPeople', S.showPeople); }
  renderPeople();
};
document.addEventListener('click', (e) => {
  if (narrow() && S.peopleOver && !e.target.closest('#people, .menu, .modal')) { S.peopleOver = false; renderPeople(); }
});
let wasNarrow = narrow();
addEventListener('resize', () => {
  if (!phone()) setNav(false);
  if (narrow() === wasNarrow) return;
  wasNarrow = narrow();
  S.peopleOver = false;
  if (!$('app').hidden) renderPeople();
});

// --- Téléphone : tiroir des canaux, gestes tactiles, clavier virtuel --------------------------
// Sous 640 px la discussion occupe tout l'écran ; les canaux s'ouvrent dans un
// tiroir à gauche et les membres dans un tiroir à droite.
const phone = () => innerWidth <= 640;
function setNav(open) {
  $('app').classList.toggle('nav-open', open);
  syncScrim();
}
function syncScrim() {
  $('scrim').hidden = !(phone() && ($('app').classList.contains('nav-open') || S.peopleOver));
}
$('btn-nav').onclick = (e) => {
  e.stopPropagation();
  S.peopleOver = false; renderPeople();
  setNav(!$('app').classList.contains('nav-open'));
};
$('scrim').onclick = () => { setNav(false); if (S.peopleOver) { S.peopleOver = false; renderPeople(); } };
$('btn-mic2').onclick = () => $('btn-mic').click();
// Au doigt il n'y a ni double-clic ni clic droit : un appui sur un canal le
// rejoint, un appui sur une personne ouvre son menu, un appui sur un message
// montre ses outils. L'appui long ouvre le menu d'un canal.
let touchInput = false;
addEventListener('pointerdown', (e) => { touchInput = e.pointerType === 'touch'; }, true);
const fakeMouse = (type, node, x, y) => node.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y }));
let longPressed = 0;
document.addEventListener('click', (e) => {
  if (!touchInput || !(e.target instanceof Element)) return;
  if (Date.now() - longPressed < 700) return;
  if (e.target.closest('button, a, input, select, video, audio, img')) return;
  const chan = e.target.closest('.chan');
  if (chan) {
    if (!chan.classList.contains('current')) fakeMouse('dblclick', chan, e.clientX, e.clientY);
    setNav(false);
    return;
  }
  const who = e.target.closest('.user, .person');
  if (who) { fakeMouse('contextmenu', who, e.clientX, e.clientY); return; }
  const msg = e.target.closest('.msg');
  for (const m of document.querySelectorAll('.msg.sel')) if (m !== msg) m.classList.remove('sel');
  if (msg && !String(getSelection())) msg.classList.toggle('sel');
});
// iOS n'émet pas « contextmenu » sur un appui long : on le fabrique.
const IOS = /iP(hone|ad|od)/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
if (IOS) {
  let timer = 0, at = null;
  addEventListener('touchstart', (e) => {
    clearTimeout(timer);
    if (e.touches.length !== 1) return;
    const t = e.touches[0], node = e.target instanceof Element && e.target.closest('.chan, .user, .person, .tab, #tree');
    if (!node) return;
    at = { x: t.clientX, y: t.clientY };
    timer = setTimeout(() => { longPressed = Date.now(); fakeMouse('contextmenu', e.target, at.x, at.y); }, 550);
  }, { passive: true });
  addEventListener('touchmove', (e) => {
    const t = e.touches[0];
    if (at && t && Math.hypot(t.clientX - at.x, t.clientY - at.y) > 10) clearTimeout(timer);
  }, { passive: true });
  for (const ev of ['touchend', 'touchcancel']) addEventListener(ev, () => clearTimeout(timer), { passive: true });
}
// Hauteur réellement visible : le clavier virtuel ne doit pas recouvrir la zone
// de saisie ni les menus ouverts en bas d'écran.
const vv = window.visualViewport;
function fitViewport() {
  if (!vv) return;
  const root = document.documentElement.style;
  root.setProperty('--app-h', Math.round(vv.height) + 'px');
  root.setProperty('--kb', Math.max(0, Math.round(innerHeight - vv.height - vv.offsetTop)) + 'px');
  if (vv.offsetTop) scrollTo(0, 0);
  if (phone() && document.activeElement === $('chat-input')) { const box = $('messages'); box.scrollTop = box.scrollHeight; }
}
if (vv) { vv.addEventListener('resize', fitViewport); vv.addEventListener('scroll', fitViewport); fitViewport(); }
// L'écran reste allumé pendant qu'on est connecté en vocal (téléphone posé sur la table).
let wakeLock = null;
async function keepAwake() {
  if (!('wakeLock' in navigator) || wakeLock || $('app').hidden || document.visibilityState !== 'visible') return;
  try {
    wakeLock = await navigator.wakeLock.request('screen');
    wakeLock.addEventListener('release', () => { wakeLock = null; });
  } catch { wakeLock = null; }
}
document.addEventListener('visibilitychange', keepAwake);
function letSleep() { if (wakeLock) wakeLock.release().catch(() => {}); }

// --- Discussion ----------------------------------------------------------------------------
function chatKey(msg) {
  if (msg.target === 'Server') return 's';
  if (msg.target.Channel !== undefined) return 'c';
  return 'd' + (msg.from === S.me ? msg.target.Client : msg.from);
}

function ensureDm(key) {
  if (!S.dms.includes(key)) S.dms.push(key);
  const c = S.clients.get(+key.slice(1));
  if (c) S.dmMeta.set(key, { name: c.nickname, identity: c.identity });
}

function onChat(msg, live) {
  const key = chatKey(msg);
  if (!S.chats.has(key)) S.chats.set(key, []);
  S.chats.get(key).push(msg);
  if (key[0] === 'd') ensureDm(key);
  if (!live) return;
  const mine = msg.from === S.me;
  if (key === S.tab) appendLine(msg, true);
  else if (!mine) S.unread.set(key, (S.unread.get(key) || 0) + 1);
  // Un son seulement si on regarde ailleurs (ou pour un message privé).
  if (!mine && (key !== S.tab || document.hidden || key[0] === 'd')) beep('message');
  renderTabs();
}

function openDm(id) {
  ensureDm('d' + id);
  selectTab('d' + id);
}

function closeDm(key) {
  S.dms = S.dms.filter((k) => k !== key);
  S.chats.delete(key); S.unread.delete(key); S.dmMeta.delete(key);
  if (S.tab === key) { S.tab = 'c'; renderChat(); }
  renderTabs();
}

function selectTab(key) {
  S.tab = key;
  S.unread.delete(key);
  renderTabs(); renderChat();
  if (!touchInput) $('chat-input').focus();
}

function tabLabel(key) {
  if (key === 'c') return '# ' + (channelName(myChannel()) || 'Canal');
  if (key === 's') return 'Global';
  const c = S.clients.get(+key.slice(1));
  return '@ ' + (c ? c.nickname : (S.dmMeta.get(key) || {}).name || 'déconnecté');
}

function renderTabs() {
  const tabs = $('tabs');
  tabs.textContent = '';
  for (const key of ['c', 's', ...S.dms]) {
    const n = key === S.tab ? 0 : S.unread.get(key) || 0;
    const b = el('button', 'tab' + (key === S.tab ? ' active' : '') + (n ? ' unread' : ''), tabLabel(key) + (n ? `  ${n}` : ''));
    b.type = 'button';
    b.title = key === 'c' ? 'Discussion du canal où vous êtes' : key === 's' ? 'Message visible par toutes les personnes connectées' : 'Message privé (clic du milieu ou clic droit pour fermer)';
    b.onclick = () => selectTab(key);
    if (key[0] === 'd') {
      b.onauxclick = (e) => { if (e.button === 1) { e.preventDefault(); closeDm(key); } };
      b.oncontextmenu = (e) => { e.preventDefault(); openMenu(e, (m) => m.item('Fermer la conversation', () => closeDm(key))); };
    }
    tabs.append(b);
  }
  const topic = S.tab === 'c' ? (S.channels.get(myChannel()) || {}).topic || '' : '';
  $('topic').textContent = topic;
  $('topic').title = topic;
  $('chat-input').placeholder = S.tab === 'c' ? `Écrire dans ${tabLabel('c')}…` : S.tab === 's' ? 'Écrire dans Global…' : `Écrire à ${tabLabel(S.tab)}…`;
}

// Le tchat suit le dernier message tant qu'on ne remonte pas la conversation :
// message reçu, image qui finit de se charger, partage d'écran qui prend la place.
let following = true, lastTop = 0;
function followChat() {
  const box = $('messages');
  if (following) box.scrollTop = box.scrollHeight;
}
$('messages').addEventListener('scroll', () => {
  const box = $('messages');
  if (box.scrollHeight - box.scrollTop - box.clientHeight < 80) following = true;
  else if (box.scrollTop < lastTop) following = false;
  lastTop = box.scrollTop;
});
new ResizeObserver(followChat).observe($('messages'));

let lastAuthor = null; // regroupe les messages successifs d'un même auteur
function renderChat() {
  const box = $('messages');
  box.textContent = '';
  lastAuthor = null;
  const lines = S.chats.get(S.tab) || [];
  if (!lines.length) {
    box.append(el('div', 'empty', S.tab === 's'
      ? 'Aucun message dans Global. Ce que vous écrivez ici est vu par tous les connectés au serveur.'
      : S.tab === 'c' ? "Aucun message pour l'instant. Dites bonjour !" : "Aucun message privé pour l'instant."));
  }
  for (const m of lines) appendLine(m, false);
  following = true;
  followChat();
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

const fmtSize = (n) => (n < 1024 ? `${n} o` : n < 1048576 ? `${(n / 1024).toFixed(1)} Ko` : n < 1073741824 ? `${(n / 1048576).toFixed(1)} Mo` : `${(n / 1073741824).toFixed(2)} Go`);
function fmtTime(secs) {
  const d = new Date(secs * 1000);
  const hm = d.toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' });
  if (d.toDateString() === new Date().toDateString()) return hm;
  return `${d.toLocaleDateString('fr-FR', { day: '2-digit', month: '2-digit' })} ${hm}`;
}

function attachment(file) {
  const url = `${api(`file/${file.id}`)}?t=${S.token}`;
  if (['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'image/bmp'].includes(file.mime)) {
    const img = el('img'); img.src = url; img.alt = file.name; img.loading = 'lazy';
    img.title = `${file.name} (cliquer pour ouvrir)`;
    img.onclick = () => window.open(url, '_blank', 'noopener');
    img.onload = followChat;
    return img;
  }
  if (['video/mp4', 'video/webm'].includes(file.mime)) {
    const v = el('video'); v.src = url; v.controls = true; v.preload = 'metadata'; v.title = file.name;
    v.onloadedmetadata = followChat;
    return v;
  }
  const audioOk = ['audio/mpeg', 'audio/ogg', 'audio/wav', 'audio/flac', 'audio/aac'].includes(file.mime);
  const card = el('div', 'file');
  const meta = el('div', 'meta');
  meta.append(el('div', 'strong clip', file.name), el('div', 'muted small', fmtSize(file.size)));
  card.append(icon(audioOk ? 'music' : 'file', 24), meta);
  const save = el('a', 'btn');
  save.append(icon('download', 14), ' Enregistrer');
  save.href = url + '&dl=1'; save.download = file.name;
  card.append(save);
  if (audioOk) {
    const a = el('audio'); a.src = url; a.controls = true; a.preload = 'none';
    const wrap = el('div');
    wrap.append(card, a);
    return wrap;
  }
  return card;
}

function appendLine(m, scroll) {
  const box = $('messages');
  if (scroll && m.from === S.me) following = true;
  const hint = box.querySelector('.empty');
  if (hint) hint.remove();
  if (m.sys !== undefined) {
    box.append(el('div', 'sys', m.sys));
    lastAuthor = null;
  } else {
    const grouped = lastAuthor && lastAuthor.name === m.from_name && m.time - lastAuthor.time < 300;
    lastAuthor = { name: m.from_name, time: m.time };
    const row = el('div', 'msg' + (grouped ? '' : ' first'));
    const gutter = el('div', 'gutter');
    if (!grouped) gutter.append(avatar(m.from_name, 38));
    const content = el('div', 'content');
    if (!grouped) {
      const head = el('div');
      const who = el('span', 'who', m.from_name);
      who.style.color = nameColor(m.from_name);
      head.append(who, el('span', 'when', fmtTime(m.time)));
      content.append(head);
    }
    if (m.text) { const body = el('div', 'body'); linkify(body, m.text); content.append(body); }
    if (m.file) content.append(attachment(m.file));
    if (m.id) { row.dataset.id = m.id; content.append(reactionsEl(m.id)); }
    row.append(gutter, content);
    // Outils au survol : réagir, copier, supprimer (ses messages, ou tous avec le droit de modération).
    const mine = m.from_identity && m.from_identity === S.identity;
    if (m.id || m.text || mine || S.perms.delete_messages) {
      const tools = el('div', 'tools');
      if (m.id) {
        for (const q of QUICK_REACTIONS) {
          const b = el('button', 'react', q); b.type = 'button'; b.title = 'Réagir';
          b.onclick = () => react(m.id, q);
          tools.append(b);
        }
        const more = el('button', 'react more', '+'); more.type = 'button'; more.title = 'Ajouter une réaction';
        more.onclick = (ev) => openPicker(ev, (menu) => buildEmojiPicker(menu, (e) => { closeMenu(); react(m.id, e); }));
        tools.append(more);
      }
      if (m.text) {
        const c = el('button', '', 'Copier'); c.type = 'button';
        c.onclick = () => { navigator.clipboard && navigator.clipboard.writeText(m.text); toast('Message copié.'); };
        tools.append(c);
      }
      if (mine || S.perms.delete_messages) {
        const d = el('button', 'danger', 'Supprimer'); d.type = 'button';
        d.title = mine ? 'Supprimer mon message' : 'Supprimer ce message (modération)';
        d.onclick = () => send({ DeleteMessage: { id: m.id } });
        tools.append(d);
      }
      row.append(tools);
    }
    box.append(row);
  }
  if (scroll) followChat();
}

// --- Réactions : un émoji posé sur un message, retiré d'un second clic ------------------------
const QUICK_REACTIONS = ['👍', '❤️', '😂', '😮', '😢'];
function react(id, emoji) {
  send({ React: { id, emoji } });
  rememberEmoji(emoji);
}
function reactionsEl(id) {
  const old = document.querySelector(`#messages .msg[data-id="${id}"] .reactions`);
  if (old) old.remove();
  const box = el('div', 'reactions');
  for (const r of S.reactions.get(id) || []) {
    const mine = r.by.includes(S.identity);
    const b = el('button', 'reaction' + (mine ? ' mine' : ''));
    b.type = 'button';
    b.append(el('span', 'e', r.emoji), el('span', 'n', String(r.by.length)));
    b.title = r.names.join(', ') + (mine ? ' · cliquez pour retirer votre réaction' : ' · cliquez pour réagir aussi');
    b.onclick = (ev) => { ev.stopPropagation(); react(id, r.emoji); };
    box.append(b);
  }
  return box;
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
  $('btn-send').classList.remove('ready');
};
// --- Émojis : toute la table, par catégorie, avec recherche ----------------------------------
// window.EMOJI : [catégorie, caractères, nom français, nom anglais, mots-clés].
const EMOJI_TABLE = window.EMOJI || [];
const EMOJI_TABS = ['🕘', '😀', '👋', '🐶', '🍔', '🚗', '⚽', '💡', '❤️', '🏁'];
const EMOJI_TAB_NAMES = ['Récents', 'Visages et émotions', 'Personnes et gestes', 'Animaux et nature', 'Nourriture et boissons', 'Voyages et lieux', 'Activités', 'Objets', 'Symboles', 'Drapeaux'];
function rememberEmoji(e) {
  const recent = store.get('emojis', []).filter((x) => x !== e);
  recent.unshift(e);
  store.set('emojis', recent.slice(0, 27));
}
function insertEmoji(e) {
  const input = $('chat-input');
  input.value += e; input.oninput(); if (!touchInput) input.focus();
  rememberEmoji(e);
}
// Menu ancré au-dessus de la zone de saisie, qui reste ouvert pendant qu'on choisit.
function openPicker(ev, build) {
  ev.stopPropagation();
  const menu = $('menu');
  menu.textContent = '';
  menu.className = 'menu picker';
  build(menu);
  menu.hidden = false;
  const r = ev.currentTarget.getBoundingClientRect();
  const w = menu.offsetWidth, h = menu.offsetHeight;
  menu.style.left = Math.max(8, Math.min(r.right - w, innerWidth - w - 8)) + 'px';
  menu.style.top = Math.max(8, r.top - h - 8) + 'px';
}
$('btn-emoji').onclick = (ev) => openPicker(ev, (menu) => buildEmojiPicker(menu, insertEmoji));
// Sélecteur d'émojis (récents, catégories, recherche) ; `pick` reçoit l'émoji choisi.
function buildEmojiPicker(menu, pick) {
  const search = el('input'); search.type = 'search'; search.placeholder = 'Rechercher un émoji';
  const tabs = el('div', 'emoji-tabs');
  const grid = el('div', 'emoji-grid');
  let tab = store.get('emojis', []).length ? 0 : 1;
  const fill = () => {
    const q = search.value.trim().toLowerCase();
    const words = q.split(/\s+/).filter(Boolean);
    let list;
    if (words.length) list = EMOJI_TABLE.filter((e) => words.every((w) => e[4].includes(w)));
    else if (tab === 0) {
      const known = new Map(EMOJI_TABLE.map((e) => [e[1], e]));
      list = store.get('emojis', []).map((c) => known.get(c)).filter(Boolean);
    } else list = EMOJI_TABLE.filter((e) => e[0] === tab - 1);
    tabs.hidden = words.length > 0;
    [...tabs.children].forEach((b, i) => b.classList.toggle('on', i === tab));
    grid.textContent = '';
    grid.scrollTop = 0;
    if (!list.length) grid.append(el('div', 'empty', words.length ? 'Aucun émoji ne correspond.' : 'Vos émojis récents apparaîtront ici.'));
    const frag = document.createDocumentFragment();
    for (const e of list.slice(0, 500)) {
      const b = el('button', '', e[1]); b.type = 'button'; b.title = e[2];
      b.onclick = (ev2) => { ev2.stopPropagation(); pick(e[1]); };
      frag.append(b);
    }
    grid.append(frag);
  };
  EMOJI_TABS.forEach((icon, i) => {
    const b = el('button', '', icon); b.type = 'button'; b.title = EMOJI_TAB_NAMES[i];
    b.onclick = (e) => { e.stopPropagation(); tab = i; fill(); };
    tabs.append(b);
  });
  search.oninput = fill;
  search.onclick = (e) => e.stopPropagation();
  menu.append(search, tabs, grid);
  fill();
  if (!touchInput) search.focus();
}

// --- GIF : recherche sur GIPHY. Rien n'est demandé à GIPHY avant l'ouverture de ce panneau,
// et le GIF choisi est envoyé comme un fichier : ceux qui le reçoivent ne contactent pas GIPHY.
const GIPHY_KEY = (document.querySelector('meta[name="zogmate-giphy"]') || {}).content || '';
const giphyUrl = (u) => { try { const x = new URL(u); return x.protocol === 'https:' && (x.hostname === 'giphy.com' || x.hostname.endsWith('.giphy.com')) ? x.href : null; } catch { return null; } };
$('btn-gif').hidden = !GIPHY_KEY;
$('btn-gif').onclick = (ev) => openPicker(ev, (menu) => {
  const search = el('input'); search.type = 'search'; search.placeholder = 'Rechercher sur GIPHY';
  const grid = el('div', 'gif-grid');
  const credit = el('div', 'gif-credit', 'Powered by GIPHY');
  let timer = 0, run = 0, sending = false;
  const load = async () => {
    const mine = ++run;
    const q = search.value.trim().slice(0, 50);
    const common = `api_key=${encodeURIComponent(GIPHY_KEY)}&limit=24&rating=pg-13&bundle=messaging_non_clips`;
    const lang = (navigator.language || 'fr').slice(0, 2);
    const url = q ? `https://api.giphy.com/v1/gifs/search?${common}&q=${encodeURIComponent(q)}&lang=${lang}` : `https://api.giphy.com/v1/gifs/trending?${common}`;
    grid.textContent = '';
    grid.append(el('div', 'empty', 'Recherche…'));
    let data;
    try {
      const res = await fetch(url);
      if (res.status === 429) throw new Error('trop de recherches pour l\'instant, réessayez dans quelques minutes');
      if (!res.ok) throw new Error('GIPHY a refusé la recherche');
      data = (await res.json()).data || [];
    } catch (e) {
      if (mine !== run) return;
      grid.textContent = '';
      grid.append(el('div', 'empty', `Recherche impossible : ${e.message}.`));
      return;
    }
    if (mine !== run) return;
    grid.textContent = '';
    if (!data.length) grid.append(el('div', 'empty', 'Aucun GIF trouvé.'));
    for (const g of data) {
      const im = g.images || {};
      const pick = (...names) => { for (const n of names) { const u = im[n] && giphyUrl(im[n].url); if (u) return u; } return null; };
      const full = pick('downsized', 'fixed_height', 'fixed_width');
      const preview = pick('fixed_width_small', 'fixed_width_downsampled', 'fixed_width');
      const still = pick('fixed_width_small_still', 'fixed_width_still') || preview;
      if (!full || !preview) continue;
      const b = el('button'); b.type = 'button'; b.title = String(g.title || 'Envoyer ce GIF').slice(0, 80);
      const img = el('img'); img.loading = 'lazy'; img.alt = ''; img.src = still; img.referrerPolicy = 'no-referrer';
      b.onmouseenter = () => { img.src = preview; };
      b.onmouseleave = () => { img.src = still; };
      b.onclick = async (e) => {
        e.stopPropagation();
        if (sending) return;
        sending = true; b.classList.add('busy');
        try {
          const blob = await (await fetch(full, { referrerPolicy: 'no-referrer' })).blob();
          if (blob.size > 12 * 1024 * 1024) throw new Error('GIF trop volumineux');
          const id = String(g.id || 'gif').replace(/[^a-z0-9]/gi, '').slice(0, 40);
          uploadFile(new File([blob], `giphy-${id}.gif`, { type: 'image/gif' }));
          closeMenu();
        } catch (err) {
          toast(`GIF non envoyé : ${err.message}.`, { error: true });
        }
        sending = false; b.classList.remove('busy');
      };
      b.append(img);
      grid.append(b);
    }
  };
  search.oninput = () => { clearTimeout(timer); timer = setTimeout(load, 450); };
  search.onclick = (e) => e.stopPropagation();
  menu.append(search, grid, credit);
  load();
  if (!touchInput) search.focus();
});
$('chat-input').oninput = () => $('btn-send').classList.toggle('ready', !!$('chat-input').value.trim());

// --- Fichiers : bouton, collage, ou glisser-déposer n'importe où dans la fenêtre ------------
function uploadFile(file) {
  if (!S.perms.upload) return toast("L'envoi de fichiers est désactivé sur ce serveur.", { error: true });
  if (S.perms.max_file_bytes && file.size > S.perms.max_file_bytes) return toast(`« ${file.name} » dépasse la limite du serveur (${fmtSize(S.perms.max_file_bytes)}).`, { error: true });
  const target = currentTarget();
  const line = el('div', 'upload');
  const bar = el('i'), label = el('span', '', `Envoi de ${file.name} : 0 %`);
  bar.style.width = '0';
  line.append(bar, label);
  $('uploads').append(line);
  const xhr = new XMLHttpRequest();
  xhr.open('POST', `${api('upload')}?t=${S.token}&name=${encodeURIComponent(file.name)}`);
  xhr.setRequestHeader('Content-Type', file.type || 'application/octet-stream');
  xhr.upload.onprogress = (e) => {
    if (!e.lengthComputable) return;
    bar.style.width = (e.loaded / e.total) * 100 + '%';
    label.textContent = `Envoi de ${file.name} : ${fmtSize(e.loaded)} / ${fmtSize(e.total)}`;
  };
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
addEventListener('paste', (e) => {
  if ($('app').hidden || !e.clipboardData) return;
  if (e.clipboardData.files.length) { e.preventDefault(); for (const f of e.clipboardData.files) uploadFile(f); return; }
  // Un texte très long part comme fichier « message.txt ».
  const text = e.clipboardData.getData('text/plain');
  if (text.length > 1800 && e.target === $('chat-input')) {
    e.preventDefault();
    uploadFile(new File([text], 'message.txt', { type: 'text/plain' }));
    toast('Texte long : envoyé comme fichier « message.txt ».');
  }
});

const hasFiles = (e) => !!e.dataTransfer && [...e.dataTransfer.types].includes('Files');
let dropDepth = 0;
function showDrop(on) {
  if (on) {
    const ok = !!S.perms.upload;
    $('drop-title').textContent = ok ? `Déposez pour envoyer dans ${tabLabel(S.tab)}` : 'Envoi de fichiers désactivé';
    $('drop-sub').textContent = ok ? 'Images, vidéos, sons ou tout autre fichier' : "Ce serveur n'accepte pas les fichiers.";
  }
  $('drop').hidden = !on;
}
addEventListener('dragenter', (e) => { if (hasFiles(e) && !$('app').hidden) { dropDepth++; showDrop(true); } });
addEventListener('dragleave', (e) => { if (hasFiles(e)) { dropDepth = Math.max(0, dropDepth - 1); if (!dropDepth) showDrop(false); } });
addEventListener('dragover', (e) => { if (hasFiles(e)) { e.preventDefault(); e.dataTransfer.dropEffect = S.perms.upload ? 'copy' : 'none'; } });
addEventListener('drop', (e) => {
  if (!hasFiles(e)) return;
  e.preventDefault();
  dropDepth = 0; showDrop(false);
  if ($('app').hidden) return;
  for (const f of e.dataTransfer.files) uploadFile(f);
});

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
  const play = new AudioWorkletNode(audio, 'zog-play', { numberOfInputs: 0, numberOfOutputs: 1, outputChannelCount: [1] });
  play.connect(gain);
  p = { gain, play, ts: 0, timer: 0, dec: null };
  p.dec = new AudioDecoder({
    output: (ad) => {
      const pcm = pcmOf(ad);
      ad.close();
      play.port.postMessage(pcm, [pcm.buffer]);
    },
    error: () => dropPeer(id),
  });
  p.dec.configure({ codec: 'opus', sampleRate: 48000, numberOfChannels: 1 });
  peers.set(id, p);
  return p;
}

function dropPeer(id) {
  const p = peers.get(id);
  if (!p) return;
  peers.delete(id);
  try { p.dec.close(); } catch { /* déjà fermé */ }
  p.play.port.postMessage('close');
  p.play.disconnect();
  p.gain.disconnect();
}

// --- Chuchotement : la voix ne va qu'à une personne, tant que la touche est tenue ---------
let whisperDown = false;
function setWhisper(id) {
  S.whisperTo = id;
  send({ SetWhisper: { target: id || null } });
  renderVoiceStatus();
  if (id && !S.settings.whisperKey) toast('Choisissez une touche pour chuchoter dans les réglages.');
}
const isWhispering = (id) => (S.whispersIn.get(id) || 0) > Date.now() - 600;
function renderVoiceStatus() {
  const box = $('voice-status');
  if (!box) return;
  box.textContent = '';
  const to = S.whisperTo && S.clients.get(S.whisperTo);
  if (S.whisperTo && !to) S.whisperTo = 0;
  if (to) {
    const line = el('div', 'vs-line' + (whisperDown ? ' on' : ''));
    const text = whisperDown ? `Vous chuchotez à ${to.nickname}` : `Chuchoter à ${to.nickname} : ${S.settings.whisperKey || 'aucune touche'}`;
    const x = el('button', '', '✕'); x.type = 'button'; x.title = 'Ne plus chuchoter';
    x.onclick = () => setWhisper(0);
    line.append(el('span', 'e', '🤫'), el('span', 'grow clip', text), x);
    box.append(line);
  }
  const ch = S.listening.get(S.me);
  if (ch) {
    const c = S.channels.get(ch);
    const line = el('div', 'vs-line');
    const x = el('button', '', '✕'); x.type = 'button'; x.title = "Arrêter d'écouter";
    x.onclick = () => send({ Listen: { channel: null } });
    line.append(el('span', 'e', '👂'), el('span', 'grow clip', `Vous écoutez « ${c ? c.name : ''} »`), x);
    box.append(line);
  }
  box.hidden = !box.childElementCount;
}

function setTalking(id, on) {
  if (on) S.talking.add(id); else S.talking.delete(id);
  const av = $('av-' + id);
  if (av) av.classList.toggle('talk', on);
  if (id === S.me) { const mine = $('me-avatar').firstChild; if (mine) mine.classList.toggle('talk', on); }
}

function onVoice(data) {
  if (S.deafened || !audioReady || data.length < 8) return;
  const dv = new DataView(data.buffer, data.byteOffset);
  const sender = dv.getUint32(1, true);
  const flags = data[7];
  const opus = data.subarray(8);
  const p = peer(sender);
  if (opus.length) {
    try {
      p.dec.decode(new EncodedAudioChunk({ type: 'key', timestamp: p.ts, duration: 20000, data: opus }));
      p.ts += 20000;
    } catch { dropPeer(sender); }
  }
  // Fin de la prise de parole : ce qui reste est joué jusqu'au bout, puis en fondu.
  if ((flags & FLAG_END) && p.dec.state === 'configured') p.dec.flush().then(() => p.play.port.postMessage('end'), () => {});
  setTalking(sender, !(flags & FLAG_END));
  if (flags & FLAG_WHISPER) {
    const was = isWhispering(sender);
    if (flags & FLAG_END) S.whispersIn.delete(sender); else S.whispersIn.set(sender, Date.now());
    if (was !== isWhispering(sender)) renderTree();
    clearTimeout(p.wtimer);
    p.wtimer = setTimeout(() => { S.whispersIn.delete(sender); renderTree(); }, 700);
  }
  clearTimeout(p.timer);
  p.timer = setTimeout(() => setTalking(sender, false), 400);
}

// --- Voix : émission --------------------------------------------------------------------
let mic = null; // { stream, node, enc }
let seq = 0, encTs = 0, hang = 0, talking = false, pttDown = false, whispering = false;
const flagQueue = [];

let worklets = null, audioReady = false; // modules de worklet.js chargés

async function startAudio() {
  if (!audio) {
    audio = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' });
    master = audio.createGain();
    master.connect(audio.destination);
    worklets = audio.audioWorklet.addModule('worklet.js').then(() => { audioReady = true; });
    worklets.catch(() => {});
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
    await worklets;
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
    // Micro débranché ou repris par le système : on en reprend un autre,
    // sans quitter le serveur.
    stream.getAudioTracks().forEach((t) => {
      t.onended = () => {
        if (!mic || mic.stream !== stream) return;
        stopMic();
        toast('Le micro a été débranché. Recherche d\'un autre micro…', { error: true });
        setTimeout(async () => {
          if (!S.ws || mic) return;
          if (!(await startMic())) { S.muted = true; pushState(); renderButtons(); }
        }, 800);
      };
    });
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
  // Chuchoter passe avant le reste : la voix ne va qu'à la personne choisie.
  let whisper = whisperDown && !!S.whisperTo;
  if (S.muted || !S.ws) want = false;
  else if (whisper) want = true;
  else if (S.settings.mode === 'ptt') want = pttDown;
  else if (S.settings.mode === 'always') want = true;
  else {
    if (db > S.settings.threshold) hang = 20; // 400 ms de maintien
    else if (hang > 0) hang--;
    want = hang > 0;
  }
  if (!want && !talking) return;
  // Changement de destinataire : cette trame termine d'abord la prise de parole en cours.
  if (talking && want && whisper !== whispering) { want = false; whisper = whispering; }
  whispering = whisper;
  // La dernière trame d'une prise de parole porte le drapeau de fin.
  flagQueue.push((want ? 0 : FLAG_END) | (whisper ? FLAG_WHISPER : 0));
  // Première et dernière trames en fondu : une coupure nette s'entend comme un clic.
  // Opus rend le son avec 6,5 ms de retard : la fin doit être muette avant le
  // bout de la trame, sinon le fondu n'arrive jamais chez les autres.
  const fade = 240;
  if (!talking) for (let i = 0; i < fade; i++) frame[i] *= i / fade;
  if (!want) {
    const end = frame.length - 360;
    for (let i = 0; i < frame.length - end + fade; i++) frame[end - fade + i] *= Math.max(0, 1 - i / fade);
  }
  if (want !== talking) { talking = want; setTalking(S.me, want); }
  try {
    mic.enc.encode(new AudioData({ format: 'f32-planar', sampleRate: 48000, numberOfFrames: frame.length, numberOfChannels: 1, timestamp: encTs, data: frame }));
    encTs += 20000;
  } catch { flagQueue.pop(); }
}

function renderButtons() {
  const micBtn = $('btn-mic'), deaf = $('btn-deaf');
  setIcon(micBtn, S.muted ? 'micOff' : 'mic');
  micBtn.title = S.muted ? 'Activer le micro' : 'Couper le micro';
  micBtn.classList.toggle('off', S.muted);
  setIcon(deaf, S.deafened ? 'soundOff' : 'sound');
  deaf.title = S.deafened ? 'Réactiver le son' : 'Couper le son';
  deaf.classList.toggle('off', S.deafened);
  $('meter-mark').style.left = Math.max(0, Math.min(100, ((S.settings.threshold + 70) / 70) * 100)) + '%';
  $('meter-mark').hidden = S.settings.mode !== 'vad';
  const mic2 = $('btn-mic2');
  setIcon(mic2, S.muted ? 'micOff' : 'mic');
  mic2.title = micBtn.title;
  mic2.classList.toggle('off', S.muted);
  $('ptt-touch').hidden = S.settings.mode !== 'ptt';
  const hint = $('ptt-hint');
  hint.hidden = S.settings.mode !== 'ptt';
  hint.textContent = `Maintenir « ${S.settings.pttKey} » ou ce bouton pour parler`;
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
$('btn-quit').onclick = confirmLeave;
$('me-tag').onclick = () => { const me = S.clients.get(S.me); if (me) copy(`${me.nickname}#${tagOf(me.identity)}`, 'Tag copié.'); };

const keyName = (e) => (e.code === 'Space' ? 'Espace' : e.key.length === 1 ? e.key.toUpperCase() : e.key);
const setPtt = (on) => { pttDown = on; $('ptt-hint').classList.toggle('down', on); $('ptt-touch').classList.toggle('down', on); };
addEventListener('keydown', (e) => {
  if (S.settings.mode === 'ptt' && keyName(e) === S.settings.pttKey && !e.repeat) {
    if (document.activeElement.tagName !== 'INPUT' || e.key.length > 1) { setPtt(true); e.preventDefault(); }
  }
});
addEventListener('keyup', (e) => { if (keyName(e) === S.settings.pttKey) setPtt(false); });
addEventListener('blur', () => setPtt(false));
const setWhisperDown = (on) => { if (whisperDown !== on) { whisperDown = on; renderVoiceStatus(); } };
addEventListener('keydown', (e) => {
  if (S.settings.whisperKey && keyName(e) === S.settings.whisperKey && !e.repeat) {
    if (document.activeElement.tagName !== 'INPUT' || e.key.length > 1) { setWhisperDown(true); e.preventDefault(); }
  }
});
addEventListener('keyup', (e) => { if (S.settings.whisperKey && keyName(e) === S.settings.whisperKey) setWhisperDown(false); });
addEventListener('blur', () => setWhisperDown(false));
for (const id of ['ptt-hint', 'ptt-touch']) {
  $(id).onpointerdown = () => setPtt(true);
  $(id).oncontextmenu = (e) => e.preventDefault();
  for (const ev of ['pointerup', 'pointerleave', 'pointercancel']) $(id).addEventListener(ev, () => setPtt(false));
}

function openSettings() {
  modal((card, close) => {
    card.append(el('h2', '', 'Réglages'));
    card.append(el('div', 'muted small', 'THÈME'));
    const grid = el('div', 'swatches');
    for (const [id, name] of THEMES) {
      const b = el('button', 'swatch' + (S.settings.theme === id ? ' on' : ''));
      b.type = 'button';
      b.dataset.theme = id;
      b.append(el('i'), name);
      b.onclick = () => {
        S.settings.theme = id;
        store.set('settings', S.settings);
        applyTheme();
        for (const x of grid.children) x.classList.toggle('on', x === b);
        renderChat();
      };
      grid.append(b);
    }
    card.append(grid);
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
    ptt.onkeydown = (e) => { e.preventDefault(); e.stopPropagation(); ptt.value = keyName(e); };
    const wsp = field('Touche pour chuchoter (clic droit sur quelqu\'un, « Chuchoter », puis maintenir la touche ; Retour arrière pour aucune)', el('input'));
    wsp.readOnly = true; wsp.value = S.settings.whisperKey || '';
    wsp.placeholder = 'aucune';
    wsp.onkeydown = (e) => { e.preventDefault(); e.stopPropagation(); wsp.value = e.key === 'Backspace' ? '' : keyName(e); };
    const vol = field(`Volume général (${S.settings.volume} %)`, el('input'));
    vol.type = 'range'; vol.min = 0; vol.max = 200; vol.value = S.settings.volume;
    const snd = el('input'); snd.type = 'checkbox'; snd.checked = S.settings.sounds;
    const sl = el('label', 'check'); sl.append(snd, 'Sons de notification'); card.append(sl);
    const pk = el('input'); pk.type = 'checkbox'; pk.checked = S.settings.pokes;
    const pl = el('label', 'check'); pl.append(pk, 'Accepter les pokes'); card.append(pl);
    const ps = el('input'); ps.type = 'checkbox'; ps.checked = S.settings.pokeSpeech !== false;
    const psl = el('label', 'check'); psl.append(ps, 'Lire à voix haute le message d\'un poke'); card.append(psl);
    const apply = () => {
      Object.assign(S.settings, { mode: mode.value, threshold: +thr.value, pttKey: ptt.value, whisperKey: wsp.value, volume: +vol.value, sounds: snd.checked, pokes: pk.checked, pokeSpeech: ps.checked });
      send({ SetPrefs: { accept_pokes: pk.checked } });
      store.set('settings', S.settings);
      if (master) master.gain.value = S.settings.volume / 100;
      thr.parentElement.firstChild.textContent = `Sensibilité de la détection (${S.settings.threshold} dB)`;
      vol.parentElement.firstChild.textContent = `Volume général (${S.settings.volume} %)`;
      renderButtons();
    };
    for (const i of [mode, thr, vol, snd, pk, ps]) i.oninput = apply;
    ptt.onkeyup = apply;
    wsp.onkeyup = apply;
    const row = el('div', 'row end');
    const ok = el('button', 'primary', 'Fermer');
    ok.onclick = () => { apply(); close(); };
    row.append(ok);
    card.append(row);
  });
}
$('btn-settings').onclick = openSettings;
$('rail-settings').onclick = openSettings;

// --- Partage d'écran (visionnage) ----------------------------------------------------------
let frameChain = Promise.resolve();

function watch(id) {
  if (S.watching) send({ ScreenWatch: { client: S.watching, watch: false } });
  S.watching = id;
  const c = S.clients.get(id);
  $('viewer-title').textContent = `Écran de ${c ? c.nickname : ''}`;
  $('viewer').hidden = false;
  send({ ScreenWatch: { client: id, watch: true } });
  renderTree();
}

function closeViewer() {
  if (S.watching) send({ ScreenWatch: { client: S.watching, watch: false } });
  S.watching = 0;
  $('viewer').hidden = true;
  if (document.fullscreenElement) document.exitFullscreen();
  if (!$('app').hidden) renderTree();
}
$('viewer-close').onclick = closeViewer;
$('viewer-full').onclick = () => (document.fullscreenElement ? document.exitFullscreen() : $('viewer').requestFullscreen());
$('screen').ondblclick = $('viewer-full').onclick;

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
  // Décodées dès leur arrivée, plusieurs à la fois, mais dessinées dans l'ordre.
  const decoded = Promise.all(rects.map((r) => createImageBitmap(r.blob)));
  decoded.catch(() => {});
  frameChain = frameChain.then(async () => {
    const bitmaps = await decoded;
    const canvas = $('screen');
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; $('viewer-quality').textContent = `${width} × ${height}`; $('viewer-quality').title = 'Image reçue. La qualité est choisie par la personne qui partage.'; }
    const ctx = canvas.getContext('2d');
    rects.forEach((r, k) => { ctx.drawImage(bitmaps[k], r.x, r.y); bitmaps[k].close(); });
  }).catch(() => {});
}

function onBinary(data) {
  if (data[0] === VOICE) onVoice(data);
  else if (data[0] === SCREEN) onScreen(data);
}


// --- Démarrage ---------------------------------------------------------------------------------
applyTheme();
setIcon($('btn-menu'), 'menu');
setIcon($('btn-settings'), 'gear');
setIcon($('rail-settings'), 'gear');
setIcon($('btn-quit'), 'close');
setIcon($('btn-people'), 'people');
setIcon($('btn-nav'), 'menu');
setIcon($('btn-file'), 'clip');
document.querySelector('.drop-icon').append(icon('download', 48));
$('nick').value = store.get('nick', '');
if (GATEWAY) {
  $('server-row').hidden = false;
  $('server').required = true;
  $('server').value = TARGET || store.get('server', '');
  $('login-server').textContent = 'Rejoindre un serveur depuis votre navigateur';
}

// Passerelle : vérifie que le serveur demandé existe et répond, et garde son
// nom dans l'adresse de la page pour qu'elle puisse être partagée.
async function chooseServer() {
  TARGET = $('server').value.trim();
  if (!TARGET) return false;
  const fail = (text) => {
    const err = $('login-error');
    err.textContent = text;
    err.hidden = false;
    return false;
  };
  let answer;
  try {
    answer = await (await fetch(api('check'), { cache: 'no-store' })).json();
  } catch {
    return fail('La passerelle ne répond pas. Réessayez dans un instant.');
  }
  if (!answer.ok) {
    const why = answer.error || 'serveur injoignable';
    return fail(why[0].toUpperCase() + why.slice(1) + '.');
  }
  store.set('server', TARGET);
  history.replaceState(null, '', `?s=${encodeURIComponent(TARGET)}`);
  return true;
}

$('login-form').onsubmit = async (e) => {
  e.preventDefault();
  const nickname = $('nick').value.trim();
  if (!nickname) return;
  store.set('nick', nickname);
  $('login-error').hidden = true;
  if (GATEWAY) {
    const button = $('login-form').querySelector('button[type="submit"]');
    button.disabled = true;
    const found = await chooseServer();
    button.disabled = false;
    if (!found) return;
  }
  try { await startAudio(); } catch { /* le son démarrera au prochain clic */ }
  S.muted = true; S.deafened = false; S.micOk = false;
  connect(nickname, $('password').value);
  // Demande le micro tout de suite : c'est un salon vocal.
  if (await startMic()) { S.muted = false; pushState(); }
  else renderButtons();
};
addEventListener('beforeunload', () => { S.closing = true; });
// De retour sur l'onglet : le son reprend s'il avait été mis en pause, et la
// reconnexion n'attend pas la fin de son délai.
document.addEventListener('visibilitychange', () => {
  if (document.hidden) return;
  if (audio && audio.state !== 'running') audio.resume().catch(() => {});
  if (S.resume && !S.ws) {
    clearTimeout(S.resume.timer);
    connect(S.login.nickname, S.login.password);
  }
});
addEventListener('online', () => {
  if (S.resume && !S.ws) {
    clearTimeout(S.resume.timer);
    connect(S.login.nickname, S.login.password);
  }
});

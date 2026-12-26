// Changement d'adresse du client web. Un navigateur range l'identité, les amis et
// les réglages par adresse : sans ce passage, tout le monde repartirait de zéro.
//
//   ancienne/app/?s=X          a de quoi emporter : va à nouvelle/passage?s=X
//   nouvelle/passage?s=X       crée une clé et la donne : ancienne/app/?s=X#cle=…
//   ancienne/app/?s=X#cle=…    chiffre ses données : nouvelle/passage?s=X#paquet=…
//   nouvelle/passage?s=X#…     les range, puis ouvre nouvelle/?s=X
//
// Les données voyagent derrière le « # », que le navigateur n'envoie à aucun
// serveur, et chiffrées : l'historique n'en garde rien d'utilisable. Un paquet
// fait pour une autre clé que celle de cet onglet est refusé, donc un lien piégé
// ne peut pas imposer une identité.
'use strict';

(() => {
  const meta = (name) => (document.querySelector(`meta[name="${name}"]`) || {}).content || '';
  const NEW = meta('zogmate-nouvelle'), OLD = meta('zogmate-ancienne');
  const PREFIX = 'zog.', SECRET = 'zog.secret:', KEY = 'zog.passage', DONE = 'zog.repris';
  // Bien en dessous de ce qu'une adresse peut contenir (1 Mo pour Firefox).
  const MAX = 500000;
  const EC = { name: 'ECDH', namedCurve: 'P-256' };

  let lang = '';
  try { lang = JSON.parse(localStorage.getItem('zog.lang')) || ''; } catch { /* stockage indisponible */ }
  const fr = lang ? lang === 'fr' : (navigator.language || 'fr').toLowerCase().startsWith('fr');
  const say = (french, english) => (fr ? french : english);

  const pack = (bytes) => {
    let text = '';
    for (let i = 0; i < bytes.length; i += 32768) text += String.fromCharCode(...bytes.subarray(i, i + 32768));
    return btoa(text).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
  };
  const unpack = (text) => Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0));
  const shared = (mine, theirs, use) => crypto.subtle.deriveKey({ name: 'ECDH', public: theirs }, mine, { name: 'AES-GCM', length: 256 }, false, [use]);

  const saved = () => {
    const all = {};
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k.startsWith(PREFIX) && k !== DONE) all[k] = localStorage.getItem(k);
    }
    return all;
  };
  const hasIdentity = (all) => Object.keys(all).some((k) => k.startsWith(SECRET));

  // À l'ancienne adresse, avec la clé de la nouvelle : tout ce qui est rangé ici.
  // Trop gros, on laisse le plus lourd, jamais les identités.
  async function seal(key) {
    const all = saved();
    const weight = () => Object.entries(all).reduce((n, [k, v]) => n + k.length + v.length, 0);
    const heavy = Object.keys(all).filter((k) => !k.startsWith(SECRET)).sort((a, b) => all[b].length - all[a].length);
    while (weight() > MAX && heavy.length) delete all[heavy.shift()];
    const theirs = await crypto.subtle.importKey('raw', unpack(key), EC, false, []);
    const mine = await crypto.subtle.generateKey(EC, false, ['deriveKey']);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const body = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, await shared(mine.privateKey, theirs, 'encrypt'), new TextEncoder().encode(JSON.stringify(all)));
    const pub = await crypto.subtle.exportKey('raw', mine.publicKey);
    return [new Uint8Array(pub), iv, new Uint8Array(body)].map(pack).join('.');
  }

  async function open(packet) {
    const jwk = JSON.parse(sessionStorage.getItem(KEY));
    if (!jwk) throw new Error('paquet sans demande');
    const [pub, iv, body] = packet.split('.').map(unpack);
    const mine = await crypto.subtle.importKey('jwk', jwk, EC, false, ['deriveKey']);
    const theirs = await crypto.subtle.importKey('raw', pub, EC, false, []);
    const all = JSON.parse(new TextDecoder().decode(await crypto.subtle.decrypt({ name: 'AES-GCM', iv }, await shared(mine, theirs, 'decrypt'), body)));
    // Déjà une identité ici : on complète sans rien remplacer.
    const keep = hasIdentity(saved());
    for (const [k, v] of Object.entries(all)) {
      if (k.startsWith(PREFIX) && typeof v === 'string' && !(keep && localStorage.getItem(k) !== null)) localStorage.setItem(k, v);
    }
    localStorage.setItem(DONE, 'true');
    sessionStorage.removeItem(KEY);
  }

  async function ask() {
    const pair = await crypto.subtle.generateKey(EC, true, ['deriveKey']);
    sessionStorage.setItem(KEY, JSON.stringify(await crypto.subtle.exportKey('jwk', pair.privateKey)));
    return pack(new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey)));
  }

  function failed(retry, onward) {
    document.getElementById('texte').textContent = say(
      "Ton identité et tes réglages n'ont pas pu suivre. Ils sont toujours rangés à l'ancienne adresse.",
      'Your identity and settings could not follow. They are still stored at the old address.');
    for (const [id, text, url] of [['encore', say('Réessayer', 'Try again'), retry], ['suite', say('Continuer sans', 'Continue without them'), onward]]) {
      const a = document.getElementById(id);
      a.textContent = text; a.href = url; a.hidden = false;
    }
  }

  const query = location.search, hash = location.hash;
  if (NEW) {
    // Ancienne adresse.
    const onward = `${NEW}/${query}`;
    document.getElementById('texte').textContent = say('Zogmate a changé d\'adresse…', 'Zogmate has moved…');
    (async () => {
      if (hash.startsWith('#cle=')) location.replace(`${NEW}/passage${query}#paquet=${await seal(hash.slice(5))}`);
      else location.replace(hasIdentity(saved()) ? `${NEW}/passage${query}` : onward);
    })().catch(() => location.replace(onward));
  } else if (OLD && document.getElementById('texte')) {
    // Nouvelle adresse, page du passage.
    const onward = `/${query}`;
    document.getElementById('texte').textContent = say('On récupère ton identité et tes réglages…', 'Bringing your identity and settings over…');
    (async () => {
      if (hash.startsWith('#paquet=')) {
        history.replaceState(null, '', location.pathname + query);
        await open(hash.slice(8));
        location.replace(onward);
      } else if (localStorage.getItem(DONE)) location.replace(onward);
      else location.replace(`${OLD}/app/${query}#cle=${await ask()}`);
    })().catch(() => failed(`/passage${query}`, onward));
  } else if (OLD) {
    // Nouvelle adresse, page de connexion : pour qui y arrive sans passer par
    // l'ancienne et n'a encore rien ici.
    let fresh = false;
    try { fresh = !localStorage.getItem(DONE) && !hasIdentity(saved()); } catch { /* stockage indisponible */ }
    const form = document.getElementById('login-form');
    if (!fresh || !form) return;
    const line = document.createElement('p'), a = document.createElement('a');
    line.className = 'muted small';
    line.style.display = 'block'; // visible aussi au premier écran, qui cache le reste du formulaire
    a.href = `/passage${query}`;
    a.style.color = 'var(--accent-text)';
    a.textContent = say('Reprends ton identité', 'Bring your identity back');
    line.append(say('Tu venais déjà sur ', 'Already used '), new URL(OLD).host, say(' ? ', '? '), a);
    form.append(line);
  }
})();

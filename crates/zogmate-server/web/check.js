'use strict';
// Vérifie que le vocal marche vraiment : le navigateur joue-t-il le son, et
// donne-t-il le micro ? Sinon, dit pourquoi, redemande, et repart tout seul dès
// que c'est réglé. Beaucoup de gens refusent la demande de Chrome par réflexe :
// un refus ne doit jamais les laisser muets sans qu'ils le sachent.

// `kind` : blocked (refusé), closed (demande fermée sans réponse), system (refusé
// par l'ordinateur ou le téléphone), missing, busy, browser, other.
const check = { trouble: null, asking: false, seen: true, hush: false, quiet: false, stuck: 0, at: 0 };

// --- Pourquoi le micro ne s'ouvre pas --------------------------------------------------------
async function micPermission() {
  try { return (await navigator.permissions.query({ name: 'microphone' })).state; } catch { return ''; /* certains navigateurs ne le disent pas */ }
}
async function micRefusal(e, took) {
  const detail = `${e.name} ${e.message}`;
  if (e.name === 'NotFoundError') return { kind: 'missing', detail };
  if (e.name === 'NotReadableError' || e.name === 'AbortError') return { kind: 'busy', detail };
  if (e.name !== 'NotAllowedError' && e.name !== 'SecurityError') return { kind: 'other', detail };
  if (/system/i.test(e.message)) return { kind: 'system', detail };
  // Refusé sans que personne ait eu le temps de répondre : le navigateur ne
  // repose plus la question.
  return { kind: (await micPermission()) === 'denied' || took < 300 ? 'blocked' : 'closed', detail };
}
function micFailed(why) {
  Object.assign(check, { trouble: why, seen: false, hush: false });
  micCard();
  renderCheck();
}
function micAsking(on) {
  check.asking = on;
  if (on) micCard(); else if (!check.trouble) closeMicCard();
  renderCheck();
}
function micWorks() {
  const back = check.trouble;
  Object.assign(check, { trouble: null, seen: true, quiet: false });
  closeMicCard();
  if (back) toast(tr("Ton micro marche : on t'entend."), toSettings('voice'));
  renderCheck();
}
// Ouvre le micro et rend la parole : à l'entrée, et dès que le micro revient.
async function openMic() {
  if (!(await startMic())) return false;
  // Son coupé : le micro attend qu'il revienne.
  if (S.deafened) S.mutedBefore = false; else S.muted = false;
  pushState(); offerCalibration();
  return true;
}
// Micro perdu en route : débranché, ou droit retiré (« Autoriser cette fois » expire).
async function micLost() {
  stopMic();
  const state = await micPermission();
  log('micro perdu, autorisation :', state || 'inconnue');
  if (state !== 'denied' && state !== 'prompt') toast(tr('Le micro a été débranché. Recherche d\'un autre micro…'), { error: true, ...toSettings('voice') });
  setTimeout(async () => {
    if (S.closing || mic) return;
    if (!(await startMic())) { S.muted = true; pushState(); }
  }, 800);
}
// L'encodeur s'est arrêté : plus rien ne partirait. On rouvre le micro, une fois.
let brokeAt = -1e9;
function micBroke(e) {
  stopMic();
  const again = performance.now() - brokeAt > 10000;
  brokeAt = performance.now();
  if (again) startMic().then((ok) => { if (!ok) { S.muted = true; pushState(); } });
  else { S.muted = true; pushState(); micFailed({ kind: 'other', detail: `${e.name} ${e.message}` }); }
}
// Un micro ouvert qui n'a jamais rien donné, pas même un souffle, est coupé ou mal
// choisi. Après un premier son, le silence est normal.
function micSound(rms) {
  if (mic.heard) return;
  if (rms > 1e-6) { mic.heard = true; if (check.quiet) { check.quiet = false; renderCheck(); } return; }
  if (!check.quiet && ++mic.quiet > 500) { check.quiet = true; log('micro muet depuis 10 s'); renderCheck(); }
}
// Parler sans micro : on rappelle pourquoi personne n'entend.
function needMic() { if (!mic && check.trouble) { check.hush = false; renderCheck(); } }

// --- Le son -----------------------------------------------------------------------------------
const CAN_HEAR = 'AudioDecoder' in window;
const soundBlocked = () => !!audio && audio.state !== 'running';
function wakeSound() {
  if (soundBlocked()) audio.resume().catch((e) => log('son :', e));
}
// Tout geste sur la page suffit pour que le navigateur accepte de jouer le son.
for (const kind of ['pointerdown', 'pointerup', 'keydown']) addEventListener(kind, wakeSound, true);
async function testSound() {
  try { await startAudio(); } catch (e) { log('son :', e); }
  renderCheck();
  if (soundBlocked()) return toast(tr('Le navigateur bloque encore le son. Vérifie que cet onglet n\'est pas en sourdine, puis recharge la page.'), { error: true, ...toSettings('voice') });
  const now = audio.currentTime;
  for (const [i, hz] of [523.25, 783.99].entries()) {
    const tone = new OscillatorNode(audio, { frequency: hz }), vol = new GainNode(audio, { gain: 0 });
    vol.gain.setTargetAtTime(0.25, now + i * 0.25, 0.01); vol.gain.setTargetAtTime(0, now + i * 0.25 + 0.18, 0.06);
    tone.connect(vol).connect(master); tone.start(now + i * 0.25); tone.stop(now + i * 0.25 + 0.7);
  }
}
setInterval(() => {
  if (!audio || $('app').hidden) return;
  if (!worklets) loadWorklets().catch(() => {});
  if (!document.hidden) {
    // Une carte son retirée peut figer le son sans que le navigateur le dise.
    check.stuck = audio.state === 'running' && audio.currentTime === check.at ? check.stuck + 1 : 0;
    check.at = audio.currentTime;
    if (check.stuck === 3) { log('son figé, relance'); audio.suspend().then(() => audio.resume()).catch((e) => log('son :', e)); }
  }
  if (!check.seen || check.asking) micCard();
}, 1500);

// --- Repartir tout seul -----------------------------------------------------------------------
// Le micro vient d'être autorisé, branché ou libéré : personne n'a à recliquer.
async function retryMic() {
  if (mic || opening || $('app').hidden || !S.ws || !check.trouble || check.trouble.kind === 'browser') return;
  await openMic();
}
(async () => {
  let status = null;
  try { status = await navigator.permissions.query({ name: 'microphone' }); } catch { /* certains navigateurs ne le disent pas */ }
  const note = () => {
    const state = status ? status.state : 'prompt';
    $('mic-note').textContent = state === 'denied' ? tr("Le micro est bloqué pour ce site. Entre quand même : on t'aidera à le réactiver.") : tr("Ton navigateur va te demander le micro : choisis « Autoriser » pour qu'on t'entende.");
    $('mic-note').hidden = state === 'granted' || !navigator.mediaDevices || !('AudioEncoder' in window);
  };
  note();
  if (status) status.onchange = () => { log('autorisation du micro :', status.state); note(); if (status.state === 'granted') retryMic(); };
})();
if (navigator.mediaDevices && navigator.mediaDevices.addEventListener) navigator.mediaDevices.addEventListener('devicechange', () => {
  if (check.trouble && check.trouble.kind === 'missing') retryMic();
});
// De retour sur la page, après un tour dans les réglages.
document.addEventListener('visibilitychange', backToPage);
addEventListener('focus', backToPage);
async function backToPage() {
  if (document.hidden) return;
  wakeSound();
  if (mic && mic.stream.getAudioTracks().every((t) => t.readyState === 'ended')) return micLost();
  const t = check.trouble;
  if (t && (t.kind === 'system' || (await micPermission()) === 'granted') && performance.now() - (t.tried || 0) > 3000) { t.tried = performance.now(); quietRetry(); }
}
// Un nouvel échec au même endroit ne rouvre pas la fenêtre.
async function quietRetry() {
  const { hush, seen } = check, before = check.trouble;
  await retryMic();
  if (check.trouble && before && check.trouble.kind === before.kind) { Object.assign(check, { hush, seen }); check.trouble.tried = performance.now(); renderCheck(); }
}

// --- Ce qu'on affiche ---------------------------------------------------------------------------
const BROWSER = /Firefox|FxiOS/.test(navigator.userAgent) ? 'firefox' : /Chrom(e|ium)|CriOS/.test(navigator.userAgent) ? 'chrome' : 'safari';
// Où redonner le droit, quand le navigateur ne repose plus la question.
function unblockSteps() {
  if (IOS) return [tr("Touche le bouton à gauche de l'adresse, ou « ••• », puis « Réglages du site web »."), tr('À « Micro », choisis « Autoriser ».'), tr('Recharge la page.')];
  if (BROWSER === 'firefox') return [tr("Clique sur le micro barré, à gauche de l'adresse de la page."), tr('Retire le blocage avec la croix à côté de « Bloqué ».'), tr('Clique sur « Réessayer » et choisis « Autoriser ».')];
  if (BROWSER === 'safari') return [tr('Dans le menu Safari, ouvre « Réglages pour ce site web ».'), tr('À « Micro », choisis « Autoriser ».'), tr('Clique sur « Réessayer ».')];
  if (ANDROID) return [tr("Touche l'icône à gauche de l'adresse, puis « Autorisations »."), tr('Touche « Micro » et active-le.'), tr('Reviens ici : le micro repart tout seul.')];
  return [tr("Clique sur l'icône juste à gauche de l'adresse de la page."), tr('Active « Micro ».'), tr('Reviens ici : le micro repart tout seul.')];
}
function systemSteps() {
  if (IOS) return [tr('Ouvre Réglages sur ton appareil, puis Apps, puis ton navigateur.'), tr('Active « Micro ».')];
  if (ANDROID) return [tr('Ouvre Paramètres, puis Applications, puis ton navigateur.'), tr('Dans « Autorisations », autorise le micro.')];
  if (/Mac/.test(navigator.platform)) return [tr('Ouvre Réglages Système, puis « Confidentialité et sécurité », puis « Micro ».'), tr('Active ton navigateur dans la liste, puis relance-le.')];
  return [tr('Ouvre les Paramètres de Windows, puis « Confidentialité et sécurité », puis « Microphone ».'), tr("Active « Accès au microphone » et « Autoriser les applications de bureau à accéder à votre microphone »."), tr('Reviens ici : le micro repart tout seul.')];
}
const browserAdvice = () => (IOS ? tr('Mets ton appareil à jour (iOS 26 ou plus récent), ou viens depuis un ordinateur.') : tr("Ouvre l'invitation dans une version récente de Chrome ou Edge, ou installe l'application Zogmate."));
function micWords(t) {
  switch (t.kind) {
    case 'blocked': return [tr('Ton micro est bloqué'), tr("Tu peux écouter et écrire, mais personne ne t'entend.")];
    case 'closed': return [tr("Ton micro n'est pas encore autorisé"), tr("La demande du navigateur s'est fermée sans réponse : personne ne t'entend.")];
    case 'system': return [tr("Ton appareil refuse le micro au navigateur"), tr("L'autorisation manque dans les réglages de l'appareil, pas dans cette page.")];
    case 'missing': return [tr('Aucun micro trouvé'), tr('Branche un micro ou un casque : il sera pris tout seul.')];
    case 'busy': return [tr('Ton micro ne répond pas'), tr("Une autre application s'en sert peut-être. Ferme-la, ou débranche et rebranche le micro, puis réessaie.")];
    case 'browser': return [tr("Ce navigateur ne peut pas envoyer ta voix"), browserAdvice()];
    default: return [tr("Le micro ne s'ouvre pas"), tr("Recharge la page. Si cela continue, mets ton navigateur à jour.")];
  }
}
// Le bouton micro que Chrome dessine lui-même (version 152 et suivantes) : le seul
// qui repose la question après un refus, sans passer par les réglages.
function micElement() {
  if (!('HTMLMicrophoneElement' in window)) return null;
  const b = document.createElement('microphone');
  b.lang = LANG;
  b.className = 'mic-element';
  try { b.setConstraints({ audio: true }); } catch { /* les réglages d'origine suffisent */ }
  // Ce micro-là ne sert qu'à donner le droit : on ouvre ensuite le nôtre.
  b.addEventListener('track', () => { if (b.track) b.track.stop(); retryMic(); });
  b.addEventListener('error', () => { log('bouton micro :', b.error || '?'); retryMic(); });
  return b;
}
function closeMicCard() { if ($('mic-card')) $('modal').hidden = true; }
// Attend que la place soit libre : le règlement du serveur passe avant.
function micCard() {
  const now = check.asking ? 'asking' : check.trouble && check.trouble.kind, open = !$('modal').hidden && $('mic-card');
  if (!now || $('app').hidden || !S.clients.has(S.me)) return;
  if (open ? open.dataset.kind === now : !$('modal').hidden) return;
  if (check.asking && check.hush) return;
  check.seen = true;
  modal((card, close) => {
    const body = el('div', 'mic-card'), foot = el('div', 'row ending wrap');
    body.id = 'mic-card'; body.dataset.kind = now;
    const button = (label, cls, fn) => { const b = el('button', cls, label); b.type = 'button'; b.onclick = fn; foot.append(b); return b; };
    const later = () => { check.hush = check.asking; close(); renderCheck(); };
    const list = (steps) => { const ol = el('ol'); for (const s of steps) ol.append(el('li', '', s)); return ol; };
    const round = el('div', 'mic-round'); round.append(icon(now === 'asking' ? 'mic' : 'micOff', 26));
    if (now === 'asking') {
      body.append(round, el('h2', '', tr('Autorise ton micro')), el('p', '', tr("Ton navigateur te pose la question, en général en haut de la page, près de l'adresse. Choisis « Autoriser » : sans cela, personne ne t'entendra.")), el('p', 'muted small', tr("Rien n'est enregistré, et tu coupes ton micro quand tu veux.")));
      button(tr('Écouter seulement'), 'ghost', later);
    } else {
      const [title, text] = micWords(check.trouble), native = ['blocked', 'closed'].includes(now) && micElement();
      body.append(round, el('h2', '', title), el('p', '', text));
      if (native) {
        body.append(el('p', '', tr('Clique sur ce bouton, puis choisis « Autoriser » :')), native);
        if (now === 'blocked') { const more = el('details'); more.append(el('summary', 'muted small', tr('Le bouton ne fait rien ?')), list(unblockSteps())); body.append(more); }
      } else if (now === 'blocked') body.append(list(unblockSteps()));
      else if (now === 'system') body.append(list(systemSteps()));
      button(tr('Écouter seulement'), 'ghost', later);
      if (now === 'closed' && !native) button(tr('Redemander'), 'primary', openMic);
      else if (now !== 'browser') button(tr('Réessayer'), native ? '' : 'primary', openMic);
    }
    card.append(body, foot);
  });
}
// Une ligne en haut de la page tant que quelque chose empêche d'entendre ou de parler.
function renderCheck() {
  const box = $('voice-check');
  let what = null;
  const t = check.trouble, track = mic && mic.stream.getAudioTracks()[0];
  if ($('app').hidden) what = null;
  else if (!CAN_HEAR) what = ['deaf', tr("Ce navigateur ne peut pas jouer les voix."), tr('Que faire ?'), () => toast(browserAdvice(), { long: true })];
  else if (soundBlocked()) what = ['sound', tr("Le navigateur bloque le son : tu n'entends personne."), tr('Activer le son'), testSound];
  else if (check.hush) what = null;
  else if (check.asking) what = ['asking', tr('Ton navigateur attend ta réponse pour le micro.'), '', null];
  else if (t && !mic) what = ['mic', tr`${micWords(t)[0]} : personne ne t'entend.`, tr('Réactiver'), () => { check.seen = false; micCard(); }];
  else if (track && track.muted && !S.muted) what = ['held', tr("Ton appareil a suspendu le micro : personne ne t'entend."), '', null];
  else if (mic && check.quiet && !S.muted) what = ['quiet', tr("Ton micro n'envoie aucun son. Est-il coupé sur le casque, ou est-ce le bon ?"), ANDROID ? '' : tr('Choisir le micro'), chooseMic];
  const key = what ? what.slice(0, 3).join('|') : '';
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  box.hidden = !what;
  box.textContent = '';
  if (!what) return;
  const [kind, text, label, go] = what;
  box.append(icon(kind === 'deaf' || kind === 'sound' ? 'headsetOff' : 'micOff', 18), el('span', 'grow', text));
  if (label) { const b = el('button', 'primary', label); b.type = 'button'; b.onclick = go; box.append(b); }
  // Le son bloqué se règle d'un geste ; le reste peut être un choix.
  if (kind !== 'sound') { const x = el('button', 'ghost sq'); x.type = 'button'; x.title = tr('Fermer'); setIcon(x, 'close', 16); x.onclick = () => { check.hush = true; renderCheck(); }; box.append(x); }
}
const checkReport = () => `son ${audio ? audio.state : 'pas démarré'}, modules ${audioReady ? 'chargés' : 'absents'}, décodeur ${CAN_HEAR ? 'présent' : 'absent'}, micro ${check.trouble ? `${check.trouble.kind} (${check.trouble.detail || ''})` : check.asking ? 'demandé' : mic ? (check.quiet ? 'muet' : 'ouvert') : 'fermé'}`;

// --- Choix du micro -------------------------------------------------------------------------------
async function listMics() {
  if (!navigator.mediaDevices || !navigator.mediaDevices.enumerateDevices) return [];
  return (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'audioinput' && d.label && d.deviceId !== 'default' && d.deviceId !== 'communications');
}
async function useMic(id) {
  setPref('micId', id);
  check.quiet = false;
  if (!mic) return;
  stopMic();
  if (!(await startMic())) { S.muted = true; pushState(); }
  renderButtons();
}
const micSelect = (list) => {
  const pick = el('select'), add = (id, name) => { const o = el('option', '', name); o.value = id; pick.append(o); };
  pick.setAttribute('aria-label', tr('Micro utilisé'));
  add('', tr('Celui de ton appareil'));
  for (const d of list) add(d.deviceId, d.label);
  pick.value = list.some((d) => d.deviceId === S.settings.micId) ? S.settings.micId : '';
  return pick;
};
// Dans les réglages : la liste n'a de noms qu'une fois le micro autorisé.
function micPick(box) {
  const row = deskRow(box, tr('Micro utilisé'), '', null);
  row.hidden = true;
  listMics().then((list) => {
    if (!list.length) return;
    const pick = micSelect(list);
    pick.onchange = () => useMic(pick.value);
    row.append(pick); row.hidden = false;
  }, () => {});
}
async function chooseMic() {
  const list = await listMics().catch(() => []);
  dialog(tr('Choisir le micro'), (card, ok) => {
    const pick = micSelect(list);
    card.append(pick);
    ok(tr('Utiliser ce micro'), () => { useMic(pick.value); });
    return pick;
  });
}

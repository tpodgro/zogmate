// Les Sparks : ne montrer que les objets vraiment débloqués. Mêmes règles que
// `sparks.rs` de l'application. On n'en gagne pas encore depuis le navigateur.
// La clé du registre (SPARKS_KEY) vient du serveur, avec le catalogue.
'use strict';

const sparksLive = () => SPARKS_KEY.length === 64 && S.protocol >= 27 && !S.unproven;
const unhex = (text) => Uint8Array.from(text.match(/../g) || [], (h) => parseInt(h, 16));
// Rien si ce navigateur ne sait pas vérifier : on montre alors tout.
const sparksKey = SPARKS_KEY && globalThis.crypto?.subtle
  ? crypto.subtle.importKey('raw', unhex(SPARKS_KEY), 'Ed25519', false, ['verify']).catch(() => null) : Promise.resolve(null);

const priceLevel = (slot, item) => WARDROBE.niveaux[slot]?.[item - 1] || 0;
// Un objet commun, prouvé, ou inconnu ici : ce que l'atelier laisse choisir, même
// quand les Sparks sont éteints.
function mayWear(identity, slot, item) {
  if (!item || !priceLevel(slot, item)) return true;
  const has = S.proofs.get(identity), at = SLOTS.indexOf(slot);
  return !!has && (has.all || has.items.some(([s, i]) => s === at && i === item));
}
// Les voix d'annonce qui se débloquent, dans l'application seulement : même liste
// que `voices.rs`.
const SOLD_VOICES = ['estelle', 'camille', 'louise', 'manon', 'juliette', 'charlie', 'vera', 'stuart_bell', 'peter_yearsley', 'alex', 'alba', 'eponine', 'fantine', 'jane', 'george', 'michael', 'yass', 'bruno', 'momo', 'toma', 'lucas', 'karim', 'ludo'], VOICE_FAMILY = 32;
function mayVoice(id) {
  const n = SOLD_VOICES.indexOf(id) + 1, has = S.proofs.get(S.clients.get(S.me)?.identity);
  return !n || (!!has && (has.all || has.items.some(([s, i]) => s === VOICE_FAMILY && i === n)));
}
// L'animation d'un poke de cette personne : celle qu'elle a choisie, si elle l'a débloquée.
const ownsPoke = (identity, style) => { const has = S.proofs.get(identity); return !POKES[style]?.[1] || (!!has && (has.all || has.items.some(([s, i]) => s === POKE_FAMILY && i === style))); };
const pokeStyle = (from, style) => (!sparksLive() || ownsPoke(S.clients.get(from)?.identity, style) ? style : 0);
// La tenue telle qu'on la montre, en texte comme dans `S.skins`.
function earnedSkin(identity) {
  const sent = S.skins.get(identity) || '';
  if (!sent || !sparksLive()) return sent;
  const kept = sent.split(',').map((n, i) => (mayWear(identity, familyAt(i), +n) ? +n : 0));
  while (kept.length && !kept[kept.length - 1]) kept.pop();
  return String(kept);
}

async function readReceipts(list) {
  const { proofs } = S, key = await sparksKey;
  if (!key) S.unproven = true;
  else for (const { identity, body, signature } of list) {
    try {
      const text = new TextEncoder().encode('zogmate-recu-1\n' + body);
      const good = body && await crypto.subtle.verify('Ed25519', key, unhex(signature), text), said = good && JSON.parse(body);
      if (said && said.identity === identity) proofs.set(identity, said); else proofs.delete(identity);
    } catch { proofs.delete(identity); }
  }
  facesChanged();
}

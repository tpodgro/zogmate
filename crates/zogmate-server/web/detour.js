// Ce serveur n'a pas de certificat reconnu : la passerelle le sert sans
// avertissement, et c'est elle qu'on ouvre. Chargé avant tout le reste, et
// seulement si elle est sur la même machine que ce serveur (voir `detour.rs`).
//
// Un navigateur déjà venu ici y garde son identité, donc son rôle et ses réglages :
// il reste. `?direct` permet aussi de rester, si la passerelle est en panne.
'use strict';

(() => {
  const way = document.querySelector('meta[name="zogmate-detour"]');
  let known = false;
  try { known = localStorage.getItem('zog.secret') !== null; } catch { /* stockage indisponible */ }
  if (way && !known && !new URLSearchParams(location.search).has('direct')) location.replace(way.content);
})();

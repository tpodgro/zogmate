// Le site a déménagé : l'ancienne adresse GitHub Pages renvoie vers zogmate.com.
if (/\.github\.io$/.test(location.hostname))
  location.replace('https://zogmate.com/' + location.search + location.hash);

// Langue : une adresse par langue, faites par tools/site-pages.py. On suit un
// choix déjà fait ; à un navigateur dans une autre langue, on propose seulement.
(function () {
  var root = document.documentElement, ici = root.lang, lien = document.getElementById('lang'), autre = lien.hreflang;
  function garder(langue) { try { localStorage.setItem('lang', langue); } catch (e) {} }
  var saved = null;
  try { saved = localStorage.getItem('lang'); } catch (e) {}
  var demande = new URLSearchParams(location.search).get('lang');
  // Un lien direct vers la version anglaise reste en anglais.
  // Le code d'un créateur suit d'une langue à l'autre.
  var createur = (new URLSearchParams(location.search).get('code') || '').toUpperCase();
  if (/^[A-Z0-9]{3,16}$/.test(createur)) lien.href += '?code=' + createur;
  if ((demande || (ici === 'fr' && saved)) === autre) { garder(autre); location.replace(lien.href + location.hash); return; }
  lien.addEventListener('click', function () { garder(autre); });
  if (!saved && ici === 'fr' && (navigator.language || 'fr').toLowerCase().indexOf('fr') !== 0) {
    var offre = document.createElement('p'), oui = document.createElement('a'), non = document.createElement('button');
    offre.className = 'offre'; offre.lang = 'en';
    oui.className = 'btn small'; oui.href = lien.href; oui.textContent = 'Read this page in English';
    non.type = 'button'; non.textContent = 'Close';
    oui.addEventListener('click', function () { garder('en'); });
    non.addEventListener('click', function () { garder('fr'); offre.remove(); });
    offre.append(oui, non);
    document.body.append(offre);
  }

  function caption() {
    var tab = document.querySelector('.tabs .on');
    var text = ici === 'en' ? tab.dataset.capEn : tab.dataset.capFr;
    document.getElementById('cap').textContent = text;
    var vue = document.getElementById('shot');
    vue.alt = text;
    vue.src = ici === 'en' ? tab.dataset.enSrc : tab.dataset.frSrc;
  }

  // Captures : un onglet par écran.
  document.querySelectorAll('.tabs button').forEach(function (b) {
    b.addEventListener('click', function () {
      document.querySelectorAll('.tabs button').forEach(function (o) { o.classList.remove('on'); });
      b.classList.add('on');
      caption();
    });
  });
})();

// Le client web est servi à côté du site par la passerelle zogmate-web. Sur
// GitHub Pages ou depuis le disque, il n'y est pas : les liens gardent alors
// l'adresse publique de la passerelle.
(function () {
  var served = location.protocol.indexOf('http') === 0 && !/\.github\.io$/.test(location.hostname);
  if (!served) return;
  document.querySelectorAll('a.webapp').forEach(function (a) { a.href = '/app/'; });
})();

// Le lien d'un créateur (`?code=NOM`) : on montre son code, à taper dans
// l'application, et on compte la visite et les clics. Sans cookie ni identifiant.
(function () {
  var code = (new URLSearchParams(location.search).get('code') || '').toUpperCase();
  if (!/^[A-Z0-9]{3,16}$/.test(code) || !window.fetch) return;
  var en = document.documentElement.lang === 'en';
  // `keepalive` : le compte part même quand le clic quitte la page.
  function compter(geste) {
    return fetch('https://api.zogmate.com/sparks/clic', { method: 'POST', body: JSON.stringify({ code: code, to: geste }), keepalive: true, credentials: 'omit' });
  }
  document.querySelectorAll('a[href]').forEach(function (a) {
    var geste = a.href.indexOf('https://apps.microsoft.com/') === 0 ? 'store' : /Zogmate-Setup\.exe$/.test(a.href) ? 'direct' : a.classList.contains('webapp') ? 'browser' : null;
    if (!geste) return;
    // Le Partner Center de Microsoft compte alors les installations de ce lien.
    if (geste === 'store') a.href += '?cid=' + code;
    a.addEventListener('click', function () { compter(geste).catch(function () {}); });
  });
  function montrer() {
    var mot = document.createElement('p'), nom = document.createElement('b'), copier = document.createElement('button');
    mot.className = 'offre createur';
    nom.textContent = code;
    copier.type = 'button'; copier.textContent = en ? 'Copy' : 'Copier';
    copier.addEventListener('click', function () {
      navigator.clipboard.writeText(code).then(function () { copier.textContent = en ? 'Copied' : 'Copié'; }).catch(function () { getSelection().selectAllChildren(nom); });
    });
    mot.append(en ? 'Your gift: type ' : 'Ton cadeau : tape ', nom, en ? ' when Zogmate first opens' : ' au premier lancement de Zogmate', copier);
    var offre = document.querySelector('.offre');
    if (offre) offre.remove();
    document.body.append(mot);
  }
  // Un code fermé ou inventé ne promet rien.
  compter('visit').then(function (r) { if (r.ok || r.status === 429) montrer(); }).catch(function () {});
})();

// Le partage du système s'il existe, sinon le presse-papiers. Rend « copie » ou « partage ».
function envoyer(texte, url) {
  if (navigator.share && document.documentElement.classList.contains('ailleurs'))
    return navigator.share(url ? { title: 'Zogmate', url: url } : { text: texte }).then(function () { return 'partage'; });
  return navigator.clipboard.writeText(url || texte).then(function () { return 'copie'; });
}
function dire(fr, en) { return document.documentElement.lang === 'en' ? en : fr; }

// Zogmate s'installe sur Windows. Ailleurs, on entre par le navigateur, ou on
// envoie la page à son PC.
(function () {
  var agent = navigator.userAgent, racine = document.documentElement;
  var tactile = /Android|iPhone|iPad|iPod/i.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1);
  if (tactile) racine.classList.add('phone');
  if (tactile || !/Windows/.test(agent)) racine.classList.add('ailleurs');
  var send = document.getElementById('send');
  if (!send) return;
  send.addEventListener('click', function () {
    envoyer('', location.origin + location.pathname).then(function (r) {
      if (r === 'copie') send.textContent = dire('Lien copié', 'Link copied');
    }).catch(function () {});
  });
})();

// Les boutons « Copier » : le message pour sa bande, les commandes du serveur.
document.querySelectorAll('[data-copie]').forEach(function (bouton) {
  var source = document.getElementById(bouton.dataset.copie), fait = bouton.parentNode.querySelector('.fait');
  bouton.addEventListener('click', function () {
    var envoi = bouton.dataset.copie === 'mot' ? envoyer(source.textContent)
      : navigator.clipboard.writeText(source.textContent).then(function () { return 'copie'; });
    envoi.then(function (r) {
      fait.textContent = r === 'copie' ? dire('Copié. Il n\'y a plus qu\'à coller.', 'Copied. Now paste it.') : '';
    }).catch(function (e) {
      if (e && e.name === 'AbortError') return;
      // Presse-papiers refusé : on sélectionne le texte, prêt pour Ctrl+C.
      getSelection().selectAllChildren(source);
      fait.textContent = dire('Texte sélectionné : Ctrl+C pour le copier.', 'Text selected: press Ctrl+C to copy.');
    });
  });
});

// Le menu : des volets au survol ou au clic, une feuille entière sur petit écran.
(function () {
  var racine = document.documentElement, burger = document.getElementById('burger'), menus = [].slice.call(document.querySelectorAll('.menu'));
  var souris = matchMedia('(hover: hover) and (min-width: 1081px)'), attente;
  function ouvrir(m) {
    clearTimeout(attente);
    menus.forEach(function (o) {
      o.classList.toggle('ouvert', o === m);
      o.firstElementChild.setAttribute('aria-expanded', o === m);
    });
    racine.classList.toggle('volet-ouvert', !!m);
  }
  function feuille(oui) {
    if (!oui) ouvrir();
    racine.classList.toggle('feuille', oui);
    burger.setAttribute('aria-expanded', oui);
  }
  menus.forEach(function (m) {
    m.firstElementChild.addEventListener('click', function (e) {
      // Le survol l'a déjà ouvert : un clic de souris ne le referme pas.
      ouvrir(m.classList.contains('ouvert') && !(souris.matches && e.detail) ? null : m);
    });
    m.addEventListener('pointerenter', function (e) { if (souris.matches && e.pointerType === 'mouse') ouvrir(m); });
    m.addEventListener('pointerleave', function (e) { if (souris.matches && e.pointerType === 'mouse') attente = setTimeout(ouvrir, 180); });
    m.addEventListener('focusout', function (e) { if (souris.matches && e.relatedTarget && !m.contains(e.relatedTarget)) ouvrir(); });
  });
  burger.addEventListener('click', function () { feuille(!racine.classList.contains('feuille')); });
  document.getElementById('liens').addEventListener('click', function (e) { if (e.target.closest('a')) { ouvrir(); feuille(false); } });
  document.getElementById('voile').addEventListener('click', function () { ouvrir(); });
  document.addEventListener('keydown', function (e) {
    if (e.key !== 'Escape') return;
    var m = document.querySelector('.menu.ouvert');
    if (m && m.contains(document.activeElement)) m.firstElementChild.focus();
    ouvrir(); feuille(false);
  });
  // « Tout le reste » est replié : le lien l'ouvre.
  function deplier() { var reste = document.getElementById('reste'); if (reste && location.hash === '#reste') document.getElementById('reste').open = true; }
  addEventListener('hashchange', deplier); deplier();
  // Le menu flotte sur la nuit, puis prend un fond dès qu'on descend.
  function fond() { racine.classList.toggle('descendu', scrollY > 24); }
  addEventListener('scroll', fond, { passive: true }); fond();
})();

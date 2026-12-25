// Langue : français par défaut, anglais selon le navigateur ou le choix mémorisé.
(function () {
  var root = document.documentElement;
  var nodes = document.querySelectorAll('[data-en]');
  nodes.forEach(function (n) { n.dataset.fr = n.innerHTML; });
  var alts = document.querySelectorAll('[data-en-alt]');
  alts.forEach(function (n) { n.dataset.frAlt = n.alt; });
  var titles = {
    fr: document.title,
    en: 'Zogmate: lightweight, open-source voice chat with no account'
  };
  var current = 'fr';

  function caption() {
    var tab = document.querySelector('.tabs .on');
    if (!tab) return;
    var text = current === 'en' ? tab.dataset.capEn : tab.dataset.capFr;
    document.getElementById('cap').textContent = text;
    document.getElementById('shot').alt = text;
  }

  function apply(lang) {
    current = lang;
    root.lang = lang;
    nodes.forEach(function (n) { n.innerHTML = lang === 'en' ? n.dataset.en : n.dataset.fr; });
    alts.forEach(function (n) { n.alt = lang === 'en' ? n.dataset.enAlt : n.dataset.frAlt; });
    document.title = titles[lang];
    document.getElementById('lang').textContent = lang === 'en' ? 'FR' : 'EN';
    caption();
  }

  var saved = null;
  try { saved = localStorage.getItem('lang'); } catch (e) {}
  var wanted = new URLSearchParams(location.search).get('lang') || saved ||
    ((navigator.language || 'fr').toLowerCase().indexOf('fr') === 0 ? 'fr' : 'en');
  if (wanted === 'en') apply('en');

  document.getElementById('lang').addEventListener('click', function () {
    var next = current === 'en' ? 'fr' : 'en';
    apply(next);
    try { localStorage.setItem('lang', next); } catch (e) {}
  });

  // Captures : un onglet par écran.
  document.querySelectorAll('.tabs button').forEach(function (b) {
    b.addEventListener('click', function () {
      document.querySelectorAll('.tabs button').forEach(function (o) { o.classList.remove('on'); });
      b.classList.add('on');
      document.getElementById('shot').src = 'img/' + b.dataset.shot + '.png';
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
  document.querySelectorAll('a.webapp').forEach(function (a) { a.href = 'app/'; });
})();

// Au téléphone, rien n'est à installer : on propose d'entrer par le navigateur,
// ou d'envoyer la page à son ordinateur.
(function () {
  if (!/Android|iPhone|iPad|iPod/i.test(navigator.userAgent)) return;
  document.documentElement.classList.add('phone');
  var send = document.getElementById('send');
  if (!navigator.share) return;
  send.hidden = false;
  send.addEventListener('click', function () {
    navigator.share({ title: 'Zogmate', url: location.origin + location.pathname }).catch(function () {});
  });
})();

// Les dix lieux, éclairés selon l'heure du visiteur, ou celle qu'il choisit.
(function () {
  var boutons = document.querySelectorAll('#heures button');
  function eclairer(moment) {
    boutons.forEach(function (b) { b.setAttribute('aria-pressed', b.dataset.h === moment); });
    document.querySelectorAll('#lieux img').forEach(function (i) {
      i.src = 'img/lieux/' + i.dataset.lieu + '-' + moment + '.webp';
    });
  }
  boutons.forEach(function (b) {
    b.addEventListener('click', function () { eclairer(b.dataset.h); });
  });
  var h = new Date().getHours();
  eclairer(h >= 6 && h < 10 ? 'matin' : h >= 10 && h < 18 ? 'journee' : h >= 18 && h < 22 ? 'soir' : 'nuit');
})();

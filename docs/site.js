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

// Le client web (« Utiliser dans le navigateur ») n'existe que là où la
// passerelle zogmate-web sert ce site : ailleurs (GitHub Pages, fichier
// ouvert depuis le disque), ses liens restent cachés.
(function () {
  var served = location.protocol.indexOf('http') === 0 && !/\.github\.io$/.test(location.hostname);
  if (!served) return;
  var links = document.querySelectorAll('.webapp');
  for (var i = 0; i < links.length; i++) links[i].hidden = false;
})();

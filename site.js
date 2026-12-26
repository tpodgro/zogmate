// Langue : français par défaut, anglais selon le navigateur ou le choix mémorisé.
(function () {
  var root = document.documentElement;
  var nodes = document.querySelectorAll('[data-en]');
  nodes.forEach(function (n) { n.dataset.fr = n.innerHTML; });
  var alts = document.querySelectorAll('[data-en-alt]');
  alts.forEach(function (n) { n.dataset.frAlt = n.alt; });
  var titles = {
    fr: document.title,
    en: 'Zogmate: free voice chat for friends, no account, no limits'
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
      document.getElementById('shot').src = 'img/' + b.dataset.shot + '.webp';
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
  // Le message pour la bande donne l'adresse où l'on est.
  if (/(^|\.)zogmate\.com$/.test(location.hostname)) {
    var mot = document.getElementById('mot'), ici = function (x) { return x.replace(/https:\/\/tpodgro\.github\.io\/zogmate\//, 'https://zogmate.com'); };
    ['fr', 'en'].forEach(function (l) { mot.dataset[l] = ici(mot.dataset[l]); });
    mot.innerHTML = ici(mot.innerHTML);
  }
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

// Le bouton du haut prend la couleur d'action dès que celui de l'accueil n'est plus visible.
(function () {
  var haut = document.querySelector('.nav .btn');
  new IntersectionObserver(function (l) {
    haut.classList.toggle('neutre', l[0].isIntersecting);
  }).observe(document.querySelector('.hero-agir'));
})();

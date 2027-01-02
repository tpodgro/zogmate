// Met en page la fiche du Play Store : icône, bannière et captures, en français et en anglais.
//
//   cd android && ZOGMATE_FICHE=fr ./gradlew :app:testDebugUnitTest --rerun --tests '*ListingTest*'
//   (puis pareil avec `en`), et enfin : node tools/play-fiche.js <dossier de sortie>
const { chromium } = require('playwright');
const fs = require('fs'), path = require('path');
const root = path.join(__dirname, '..'), out = path.resolve(process.argv[2] || 'fiche');
const shots = path.join(root, 'android/app/build/fiche');
const data = (file, mime) => `data:${mime};base64,${fs.readFileSync(path.join(root, file)).toString('base64')}`;
const page = fs.readFileSync(path.join(root, 'docs/index.html'), 'utf8');

/** Le logo de l'en-tête du site, avec le petit dessin qu'il contient. */
function logo() {
  const from = page.indexOf('<svg class="logo"'), tag = /<svg|<\/svg>/g;
  let depth = 0, m;
  tag.lastIndex = from;
  while ((m = tag.exec(page))) { depth += m[0] === '<svg' ? 1 : -1; if (!depth) return page.slice(from, tag.lastIndex); }
}

const TITLES = {
  fr: {
    bande: ['Le vocal de ta bande', 'Salons vocaux, messages et jeux entre amis'],
    appel: 'Parle avec ta bande', serveur: 'Vois qui est là, et où', tchat: 'Écris, vote, réagis',
    'garde-robe': 'Habille ta flamme', jeu: 'Joue en parlant', loup: 'Démasque les loups',
    lobby: 'Retrouvez-vous autour du feu',
  },
  en: {
    bande: ["Your crew's voice chat", 'Voice channels, messages and games with friends'],
    appel: 'Talk with your crew', serveur: 'See who is around', tchat: 'Chat, vote, react',
    'garde-robe': 'Dress up your flame', jeu: 'Play while you talk', loup: 'Unmask the wolves',
    lobby: 'Gather around the fire',
  },
};
const PHONE = ['appel', 'serveur', 'tchat', 'garde-robe', 'jeu', 'loup'], TABLET = ['lobby', 'appel', 'tchat', 'jeu'];

const css = `@font-face{font-family:Rubik;src:url(${data('docs/fonts/Rubik-Variable.woff2', 'font/woff2')});font-weight:300 900}
*{box-sizing:border-box;margin:0}body{width:100vw;height:100vh;overflow:hidden;background:#FF502B;color:#141518;font-family:Rubik;text-align:center;position:relative}
h1{font-weight:900;letter-spacing:-.035em;line-height:1}.logo{fill:#141518}.logo-flamme{fill:#141518}`;

async function main() {
  const browser = await chromium.launch(), tab = await browser.newPage();
  async function draw(name, width, height, body, more = '') {
    await tab.setViewportSize({ width, height });
    await tab.setContent(`<style>${css}${more}</style>${body}`);
    await tab.evaluate(() => Promise.all([document.fonts.ready, ...[...document.images].map((i) => i.decode())]));
    fs.mkdirSync(path.dirname(path.join(out, name)), { recursive: true });
    await tab.screenshot({ path: path.join(out, name) });
  }
  // Google arrondit les coins lui-même : le carré est plein.
  const icon = fs.readFileSync(path.join(root, 'docs/img/icone.svg'), 'utf8').replace('rx="80"', '').replace(/<metadata>[\s\S]*?<\/metadata>/, '');
  await draw('icone-512.png', 512, 512, icon, 'svg{display:block}body>svg{width:512px;height:512px}');
  const crew = data('docs/img/bande.webp', 'image/webp');
  for (const lang of ['fr', 'en']) {
    const t = TITLES[lang];
    await draw(`${lang}/banniere-1024x500.png`, 1024, 500,
      `<div class="l">${logo()}</div><h1>${t.bande[0]}</h1><p>${t.bande[1]}</p><i class="a"></i><i class="b"></i>`,
      `.l{padding-top:52px}.l svg.logo{height:46px}h1{font-size:82px;margin-top:34px}p{font-size:27px;font-weight:500;margin-top:20px}
      i{position:absolute;bottom:14px;width:386px;height:160px;background:url(${crew});background-size:1700px auto}.a{left:60px;background-position:-120px -262px}.b{right:60px;background-position:-1208px -262px}`);
    for (const [kind, list, w, h, size, inner] of [['telephone', PHONE, 1080, 1920, 96, 740], ['tablette', TABLET, 1600, 2560, 128, 1290]]) {
      for (const [i, name] of list.entries()) {
        const shot = path.join(shots, `${lang}-${kind === 'tablette' ? 'tablette-' : ''}${name}.png`);
        await draw(`${lang}/${kind}-${i + 1}-${name}.png`, w, h,
          `<h1>${t[name]}</h1><img src="data:image/png;base64,${fs.readFileSync(shot).toString('base64')}">`,
          `h1{font-size:${size}px;height:${h * 0.145}px;display:flex;align-items:center;justify-content:center;padding:0 60px;text-wrap:balance}
          img{width:${inner}px;border-radius:${w * 0.052}px;border:${w * 0.011}px solid #141518;box-shadow:0 ${w * 0.02}px ${w * 0.06}px #14151855}`);
      }
    }
  }
  await browser.close();
}
main();

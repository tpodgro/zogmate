import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Faceit, FaceitError } from './api.mjs';
import { ago, commands, readClub } from './commandes.mjs';

const NOW = 1_798_000_000_000;
const game = (hours, result, score, kills, deaths) => ({ stats: {
  'Match Id': `1-${hours}`, Map: 'de_mirage', Score: score, Result: result, 'Match Finished At': NOW - hours * 3_600_000,
  Kills: `${kills}`, Deaths: `${deaths}`, Assists: '4', 'K/D Ratio': `${(kills / deaths).toFixed(2)}`, ADR: '80.4', 'Headshots %': '50', MVPs: '3',
} });
const zoe = { player_id: 'z', nickname: 'Zoe', games: { cs2: { faceit_elo: 2100, skill_level: 10 } } };
const max = { player_id: 'm', nickname: 'Max', games: { cs2: { faceit_elo: 1500, skill_level: 7 } } };

const pages = {
  '/players?nickname=Zoe': zoe, '/players?nickname=Max': max, '/players/z': zoe,
  '/players?nickname=Vieux': { player_id: 'v', nickname: 'Vieux', games: {} },
  '/search/players?nickname=zoe&limit=20': { items: [{ player_id: 'x', nickname: 'zoe2' }, { player_id: 'z', nickname: 'Zoe' }] },
  // Dans le désordre, et avec les manches de l'équipe adverse d'abord.
  '/players/z/games/cs2/stats?limit=20': { items: [game(30, '0', '13 / 8', 10, 20), game(3, '1', '7 / 13', 30, 10)] },
  '/players/m/games/cs2/stats?limit=20': { items: [] },
  '/players/z/stats/cs2': { lifetime: { Matches: '900', 'Average K/D Ratio': '1.2', 'Average Headshots %': '48', 'Win Rate %': '53' } },
};

function setup(names = [], answer = {}) {
  const asked = [];
  const fetch = async (url) => {
    const path = url.replace('https://open.faceit.com/data/v4', '');
    asked.push(path);
    const status = answer.statuses?.shift() ?? (pages[path] ? 200 : 404);
    const body = status === 200 ? pages[path] : status === 400 ? { error: 'invalid_token' } : {};
    return new Response(JSON.stringify(body), { status });
  };
  const faceit = new Faceit('clé', { fetch, now: () => NOW, wait: async () => {} });
  return { asked, run: commands(faceit, async () => names, () => NOW) };
}
const from = (name) => ({ author: { name } });

test('élo : majuscules, forme et statistiques', async () => {
  const text = await setup().run.elo(from('Bob'), ['zoe']);
  assert.match(text, /\*\*Zoe\*\* : \*\*2100 élo\*\*, niveau 10/);
  assert.match(text, /2 derniers matchs\*\* : K\/D 1\.33 .* 50 % de victoires · ADR 80/);
  assert.match(text, /🟢🔴/);
  assert.match(text, /900 matchs · K\/D 1\.20/);
});

test('dernier match : le plus récent, score dans le bon sens, lien', async () => {
  const text = await setup().run.match(from('Zoe'), []);
  assert.match(text, /Victoire 13-7 · mirage · il y a 3 h/);
  assert.match(text, /\*\*30\*\* kills, \*\*10\*\* morts/);
  assert.match(text, /https:\/\/www\.faceit\.com\/fr\/cs2\/room\/1-3$/);
});

test('club : trié par élo, un pseudo introuvable ne bloque pas les autres', async () => {
  const { run, asked } = setup(['Max', 'Zoe', 'Inconnu']);
  const text = await run.club();
  assert.match(text, /1800 élo de moyenne/);
  assert.ok(text.indexOf('Zoe') < text.indexOf('Max'));
  assert.match(text, / 2 Max {10}1500 {3}7 {4}– {3}– {4}–/);
  assert.match(text, /Inconnu : Aucun joueur/);
  const before = asked.length;
  await run.club();
  // Seules les réponses gardées servent la deuxième fois.
  assert.equal(asked.length, before);
});

test('erreurs lisibles', async () => {
  await assert.rejects(setup().run.elo(from('Bob'), ['a/b']), /Donne un pseudo/);
  await assert.rejects(setup().run.elo(from('Bob'), ['Vieux']), /n'a pas CS2/);
  await assert.rejects(setup(['Zoe'], { statuses: [401] }).run.club(), (e) => e instanceof FaceitError && /clé/.test(e.message));
  await assert.rejects(setup([], { statuses: [400] }).run.elo(from('Zoe'), []), /refuse la clé/);
  assert.match(await setup([], { statuses: [429] }).run.match(from('Bob'), ['Zoe']), /Victoire/);
  assert.match(await setup().run.match(from('Bob'), ['Max']), /pas de match/);
});

test('liste du club et durées', () => {
  assert.deepEqual(readClub('# club\r\nZoe\n\n Max # ami\nZoe\n'), ['Zoe', 'Max']);
  assert.equal(ago(NOW - 5 * 60_000, NOW), 'il y a 5 min');
  assert.equal(ago(NOW - 72 * 3_600_000, NOW), 'il y a 3 jours');
});

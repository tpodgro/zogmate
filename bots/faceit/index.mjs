// Le bot FACEIT : élo, dernier match et classement du club. Voir README.md.
import { readFile } from 'node:fs/promises';
import { Bot } from '../zogmate.mjs';
import { Faceit, FaceitError } from './api.mjs';
import { commands, readClub } from './commandes.mjs';

const CLUB = new URL('club.txt', import.meta.url);

// Relu à chaque fois : la liste change sans relancer le bot.
async function club() {
  try {
    return readClub(await readFile(CLUB, 'utf8'));
  } catch (e) {
    if (e.code === 'ENOENT') return [];
    throw e;
  }
}

const bot = new Bot();
const known = commands(new Faceit(process.env.FACEIT_API_KEY), club);

bot.on('ready', () => console.log(`${bot.me.name} est connecté à ${bot.server.name}`));

bot.on('message', async (m) => {
  if (m.author.bot || !m.text.startsWith('!')) return;
  const [word, ...args] = m.text.slice(1).trim().split(/\s+/);
  const name = word.toLowerCase();
  if (!Object.hasOwn(known, name)) return;
  let text;
  try {
    text = await known[name](m, args);
  } catch (e) {
    if (!(e instanceof FaceitError)) console.error(`!${name} :`, e);
    text = e instanceof FaceitError ? e.message : 'Le bot a eu un souci, regarde sa console.';
  }
  bot.reply(m, text).catch((e) => console.error(`!${name} :`, e.message));
});

bot.start();

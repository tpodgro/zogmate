// Un premier bot : il répond à quelques commandes et salue ceux qui arrivent.
import { Bot } from './zogmate.mjs';

const bot = new Bot();

const commands = {
  aide: () => `Commandes : ${Object.keys(commands).map((c) => `!${c}`).join(', ')}`,
  ping: () => 'pong',
  // « !de 20 » lance un dé à 20 faces.
  de: (m, [faces]) => {
    const n = Math.min(Math.max(parseInt(faces, 10) || 6, 2), 1000);
    return `🎲 ${m.author.name} lance un dé à ${n} faces : ${1 + Math.floor(Math.random() * n)}`;
  },
  qui: () => {
    const people = [...bot.members.values()].filter((m) => !m.bot).map((m) => m.name);
    return people.length ? `Connectés : ${people.join(', ')}` : 'Personne pour le moment.';
  },
};

bot.on('ready', () => console.log(`${bot.me.name} est connecté à ${bot.server.name}`));

bot.on('message', async (m) => {
  // Deux bots qui se répondent ne s'arrêteraient jamais.
  if (m.author.bot || !m.text.startsWith('!')) return;
  const [name, ...args] = m.text.slice(1).trim().split(/\s+/);
  if (!Object.hasOwn(commands, name)) return;
  try {
    await bot.reply(m, commands[name](m, args));
  } catch (e) {
    console.error(`!${name} :`, e.message);
  }
});

bot.on('member_joined', ({ member }) => {
  if (member.bot) return;
  bot.send({ channel: member.channel }, `Bienvenue ${member.name} ! Écris !aide pour voir ce que je sais faire.`)
    .catch((e) => console.error('Bienvenue :', e.message));
});

bot.start();

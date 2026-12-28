// Les commandes du bot : chacune rend le texte à écrire dans le tchat.
import { FaceitError, RECENT, matchUrl } from './api.mjs';

const NICKNAME = /^[\w-]{2,30}$/;

const show = (n, digits = 0) => (n === null || n === undefined ? '–' : n.toFixed(digits));
const percent = (n) => (n === null || n === undefined ? '–' : `${Math.round(n)} %`);

const line = (s) => `K/D ${show(s.kd, 2)} · ${percent(s.hs)} de headshots · ${percent(s.wins)} de victoires`;

export function ago(ms, now) {
  const minutes = Math.max(0, Math.round((now - ms) / 60_000));
  if (minutes < 60) return `il y a ${minutes} min`;
  const hours = Math.round(minutes / 60);
  if (hours < 48) return `il y a ${hours} h`;
  return `il y a ${Math.round(hours / 24)} jours`;
}

/** Le pseudo demandé, ou celui de l'auteur s'il n'en donne pas. */
function wanted(message, args) {
  const name = args[0] ?? message.author.name;
  if (NICKNAME.test(name)) return name;
  throw new FaceitError('Donne un pseudo FACEIT, par exemple `!elo Pseudo`.');
}

/** `club` rend la liste des pseudos du club. */
export function commands(faceit, club, now = Date.now) {
  return {
    async elo(message, args) {
      const p = await faceit.player(wanted(message, args));
      const [life, form] = await Promise.all([faceit.lifetime(p.id), faceit.form(p.id)]);
      const lines = [`**${p.name}** : **${show(p.elo)} élo**, niveau ${show(p.level)}`];
      if (form) {
        lines.push(`**${form.matches > 1 ? `${form.matches} derniers matchs` : 'Dernier match'}** : ${line(form)} · ADR ${show(form.adr)}`);
        if (form.last.length) lines.push(`**Forme** : ${form.last.map((w) => (w ? '🟢' : '🔴')).join('')} (le plus récent à gauche)`);
      }
      if (life) lines.push(`**Depuis toujours** : ${show(life.matches)} matchs · ${line(life)}`);
      lines.push(p.url);
      return lines.join('\n');
    },

    async match(message, args) {
      const p = await faceit.player(wanted(message, args));
      const [m] = await faceit.matches(p.id);
      if (!m) return `${p.name} n'a pas de match CS2 récent sur FACEIT.`;
      const result = m.won === null ? 'Dernier match' : m.won ? '🟢 Victoire' : '🔴 Défaite';
      const lines = [
        `**${p.name}** : ${[`${result}${m.score ? ` ${m.score}` : ''}`, m.map?.replace(/^de_/, ''),
          m.finished && ago(m.finished, now())].filter(Boolean).join(' · ')}`,
        `**${show(m.kills)}** kills, **${show(m.deaths)}** morts, **${show(m.assists)}** assists · K/D ${show(m.kd, 2)}`,
        `ADR ${show(m.adr)} · ${percent(m.hs)} de headshots · MVP ${show(m.mvps)}`,
      ];
      if (m.id) lines.push(matchUrl(m.id));
      return lines.join('\n');
    },

    async club() {
      const names = await club();
      if (!names.length) return 'La liste du club est vide : ajoute des pseudos dans `faceit/club.txt`.';
      const asked = await Promise.allSettled(names.map(async (name) => {
        const p = await faceit.player(name);
        return { ...p, form: await faceit.form(p.id) };
      }));
      const players = asked.filter((r) => r.status === 'fulfilled').map((r) => r.value)
        .sort((a, b) => (b.elo ?? 0) - (a.elo ?? 0));
      const failed = asked.flatMap((r, i) => (r.status === 'rejected' ? [{ name: names[i], error: r.reason }] : []));
      for (const { error } of failed) if (!(error instanceof FaceitError)) throw error;
      // Rien du tout : la cause est commune, une clé refusée par exemple.
      if (!players.length) throw failed[0].error;

      const row = (rank, name, elo, level, kd, adr, wins) => [
        rank.padStart(2), name.slice(0, 12).padEnd(12), elo.padStart(4), level.padStart(3),
        kd.padStart(4), adr.padStart(3), wins.padStart(4),
      ].join(' ');
      const table = [row('#', 'Joueur', 'Élo', 'Niv', 'K/D', 'ADR', 'Vict')];
      players.forEach((p, i) => table.push(row(String(i + 1), p.name, show(p.elo), show(p.level),
        show(p.form?.kd, 2), show(p.form?.adr), p.form?.wins == null ? '–' : `${Math.round(p.form.wins)}%`)));
      const elos = players.map((p) => p.elo).filter((e) => e !== null);
      const lines = [`**Le club sur FACEIT** : ${show(elos.length ? elos.reduce((a, b) => a + b, 0) / elos.length : null)} élo de moyenne`,
        '```text', ...table, '```', `K/D, ADR et victoires sur les ${RECENT} derniers matchs.`];
      for (const { name, error } of failed) lines.push(`${name} : ${error.message}`);
      return lines.join('\n');
    },

    faceit: () => [
      '`!elo Pseudo` : élo et statistiques d\'un joueur',
      '`!match Pseudo` : son dernier match, avec le lien',
      '`!club` : le classement du club',
      'Sans pseudo, `!elo` et `!match` prennent ton nom sur ce serveur.',
    ].join('\n'),
  };
}

/** Les pseudos d'un fichier : un par ligne, « # » pour un commentaire. */
export function readClub(text) {
  const names = text.split(/\r?\n/).map((l) => l.replace(/#.*/, '').trim()).filter(Boolean);
  return [...new Set(names)];
}

// Lit l'API de données de FACEIT : https://docs.faceit.com/docs/data-api/data/
const BASE = 'https://open.faceit.com/data/v4';
const GAME = 'cs2';
/** Nombre de matchs pris en compte pour la forme du moment. */
export const RECENT = 20;
// Une réponse resservie pendant ce temps ménage le quota de la clé.
const KEEP = 120_000;
const TIMEOUT = 10_000;
const PARALLEL = 4;

/** Une erreur dont le texte peut être montré dans le tchat. */
export class FaceitError extends Error {}

/** Un nombre, ou `null` : l'API donne les statistiques en texte, parfois vides. */
const num = (v) => {
  if (v === undefined || v === null || v === '') return null;
  const n = Number(String(v).replace(',', '.'));
  return Number.isFinite(n) ? n : null;
};

const mean = (list) => {
  const known = list.filter((n) => n !== null);
  return known.length ? known.reduce((a, b) => a + b, 0) / known.length : null;
};

/** Une partie, du point de vue du joueur. */
function readMatch({ stats: s }) {
  const won = num(s.Result) === null ? null : num(s.Result) === 1;
  // Le score ne dit pas quelle équipe est la sienne ; le résultat, si.
  const rounds = String(s.Score ?? '').match(/\d+/g)?.map(Number);
  let score = null;
  if (rounds?.length === 2 && won !== null) {
    const [low, high] = rounds.sort((a, b) => a - b);
    score = won ? `${high}-${low}` : `${low}-${high}`;
  }
  return {
    id: s['Match Id'] ?? null,
    map: s.Map ?? null,
    finished: num(s['Match Finished At']),
    won, score,
    kills: num(s.Kills), deaths: num(s.Deaths), assists: num(s.Assists),
    kd: num(s['K/D Ratio']), adr: num(s.ADR), hs: num(s['Headshots %']), mvps: num(s.MVPs),
  };
}

function readForm(matches) {
  if (!matches.length) return null;
  const sum = (key) => matches.reduce((total, m) => total + (m[key] ?? 0), 0);
  const known = matches.filter((m) => m.won !== null);
  const deaths = sum('deaths');
  return {
    matches: matches.length,
    // Le rapport des totaux : la moyenne des K/D gonflerait les bonnes parties.
    kd: deaths ? sum('kills') / deaths : null,
    adr: mean(matches.map((m) => m.adr)),
    hs: mean(matches.map((m) => m.hs)),
    wins: known.length ? (100 * known.filter((m) => m.won).length) / known.length : null,
    last: known.slice(0, 5).map((m) => m.won),
  };
}

export class Faceit {
  constructor(key, { fetch = globalThis.fetch, now = Date.now, wait = (ms) => new Promise((r) => setTimeout(r, ms)) } = {}) {
    if (!key) throw new Error('FACEIT_API_KEY manque : voir faceit/README.md');
    Object.assign(this, { key, fetch, now, wait });
    this.kept = new Map();
    this.busy = 0;
    this.queue = [];
  }

  /** Le contenu d'une adresse, ou `null` si FACEIT ne connaît pas. */
  #get(path) {
    const now = this.now();
    for (const [k, v] of this.kept) if (v.until <= now) this.kept.delete(k);
    const kept = this.kept.get(path);
    if (kept) return kept.answer;
    const answer = this.#slot(() => this.#ask(path));
    this.kept.set(path, { answer, until: now + KEEP });
    // Un échec ne se garde pas : la commande suivante réessaie.
    answer.catch(() => this.kept.delete(path));
    return answer;
  }

  async #slot(work) {
    if (this.busy >= PARALLEL) await new Promise((r) => this.queue.push(r));
    else this.busy++;
    try {
      return await work();
    } finally {
      const next = this.queue.shift();
      if (next) next(); else this.busy--;
    }
  }

  async #ask(path, retries = 2) {
    let res;
    try {
      res = await this.fetch(BASE + path, {
        headers: { Authorization: `Bearer ${this.key}`, Accept: 'application/json' },
        signal: AbortSignal.timeout(TIMEOUT),
      });
      if (res.ok) return await res.json();
    } catch (e) {
      console.error('FACEIT :', path, e.message);
      throw new FaceitError('FACEIT ne répond pas, réessaie dans un moment.');
    }
    if (res.status === 404) return null;
    if ((res.status === 429 || res.status >= 500) && retries > 0) {
      const seconds = num(res.headers.get('retry-after')) ?? 1;
      await this.wait(Math.min(Math.max(seconds, 1), 5) * 1000);
      return this.#ask(path, retries - 1);
    }
    console.error('FACEIT :', path, 'code', res.status);
    // Une clé inconnue donne un code 400 et « invalid_token », pas un 401.
    const { error } = await res.json().catch(() => ({}));
    if (res.status === 401 || res.status === 403 || error === 'invalid_token') {
      throw new FaceitError('FACEIT refuse la clé du bot : il faut vérifier FACEIT_API_KEY.');
    }
    if (res.status === 429) throw new FaceitError('Trop de demandes à FACEIT, réessaie dans une minute.');
    throw new FaceitError('FACEIT a un souci en ce moment, réessaie plus tard.');
  }

  /** Le profil d'un joueur, même si les majuscules de son pseudo sont fausses. */
  async player(nickname) {
    const name = encodeURIComponent(nickname);
    let found = await this.#get(`/players?nickname=${name}`);
    if (!found) {
      const search = await this.#get(`/search/players?nickname=${name}&limit=20`);
      const same = search?.items?.find((p) => p.nickname.toLowerCase() === nickname.toLowerCase());
      if (same) found = await this.#get(`/players/${same.player_id}`);
    }
    if (!found) throw new FaceitError(`Aucun joueur FACEIT ne s'appelle « ${nickname} ».`);
    const game = found.games?.[GAME];
    if (!game) throw new FaceitError(`${found.nickname} n'a pas CS2 sur FACEIT.`);
    return {
      id: found.player_id, name: found.nickname,
      elo: num(game.faceit_elo), level: num(game.skill_level),
      url: `https://www.faceit.com/fr/players/${encodeURIComponent(found.nickname)}`,
    };
  }

  /** Ses dernières parties, la plus récente d'abord. */
  async matches(id) {
    const page = await this.#get(`/players/${id}/games/${GAME}/stats?limit=${RECENT}`);
    return (page?.items ?? []).map(readMatch).sort((a, b) => (b.finished ?? 0) - (a.finished ?? 0));
  }

  async form(id) { return readForm(await this.matches(id)); }

  /** Ses statistiques depuis toujours. */
  async lifetime(id) {
    const s = (await this.#get(`/players/${id}/stats/${GAME}`))?.lifetime;
    return s ? {
      matches: num(s.Matches), kd: num(s['Average K/D Ratio']),
      hs: num(s['Average Headshots %']), wins: num(s['Win Rate %']),
    } : null;
  }
}

export const matchUrl = (id) => `https://www.faceit.com/fr/${GAME}/room/${id}`;

// Petite bibliothèque pour écrire un bot Zogmate en JavaScript (Node 20.6 ou plus).
// Le format des messages est décrit dans README.md : n'importe quel langage
// qui sait ouvrir un WebSocket convient aussi.
import { EventEmitter } from 'node:events';
import WebSocket from 'ws';

const RETRY_MIN = 2_000, RETRY_MAX = 60_000;
// Le serveur donne signe de vie toutes les 20 secondes.
const SILENCE = 60_000;

export class Bot extends EventEmitter {
  /** `url`, `token` et `fingerprint` viennent du fichier bot.env. */
  constructor({
    url = process.env.ZOGMATE_URL,
    token = process.env.ZOGMATE_TOKEN,
    fingerprint = process.env.ZOGMATE_FINGERPRINT,
  } = {}) {
    super();
    if (!url || !token) throw new Error('ZOGMATE_URL et ZOGMATE_TOKEN manquent : voir bot.env');
    if (!url.startsWith('wss://')) throw new Error('ZOGMATE_URL doit commencer par wss://');
    Object.assign(this, { url, token, fingerprint });
    this.me = null;
    this.channels = new Map();
    this.members = new Map();
    this.waiting = new Map();
    this.nextRef = 1;
    this.delay = RETRY_MIN;
  }

  start() {
    this.stopped = false;
    // Le certificat d'un serveur est souvent fait par lui-même : on le
    // reconnaît alors à son empreinte, avant d'envoyer le jeton.
    const ws = this.ws = new WebSocket(this.url, { rejectUnauthorized: false });
    let trusted = false, alive;
    const beat = () => { clearTimeout(alive); alive = setTimeout(() => ws.terminate(), SILENCE); };
    ws.on('upgrade', (res) => {
      const { socket } = res;
      trusted = socket.authorized
        || (!!this.fingerprint && socket.getPeerCertificate().fingerprint256 === this.fingerprint);
    });
    ws.on('open', () => {
      if (!trusted) {
        this.stopped = true;
        console.error("Ce serveur n'a pas l'empreinte attendue : jeton non envoyé. Vérifie ZOGMATE_FINGERPRINT.");
        ws.close();
        return;
      }
      beat();
      ws.send(JSON.stringify({ token: this.token }));
    });
    ws.on('ping', beat);
    ws.on('message', (data) => {
      let event;
      try { event = JSON.parse(data); } catch { console.error('Message illisible du serveur, ignoré.'); return; }
      this.#receive(event);
    });
    ws.on('error', (e) => console.error('Connexion :', e.message));
    ws.on('close', () => {
      clearTimeout(alive);
      for (const { reject } of this.waiting.values()) reject(new Error('connexion perdue'));
      this.waiting.clear();
      if (this.stopped) return;
      setTimeout(() => { if (!this.stopped) this.start(); }, this.delay);
      this.delay = Math.min(this.delay * 2, RETRY_MAX);
    });
    return this;
  }

  stop() {
    this.stopped = true;
    this.ws?.close();
  }

  #receive(event) {
    const answer = event.ref !== undefined && this.waiting.get(event.ref);
    if (answer) {
      this.waiting.delete(event.ref);
      if (event.type === 'ok') answer.resolve();
      else answer.reject(new Error(event.message));
      return;
    }
    switch (event.type) {
      case 'ready':
        this.delay = RETRY_MIN;
        this.me = event.bot;
        this.server = event.server;
        this.channels = new Map(event.channels.map((c) => [c.id, c]));
        this.members = new Map(event.members.map((m) => [m.id, m]));
        break;
      case 'member_joined': case 'member_moved': case 'member_updated':
        this.members.set(event.member.id, event.member);
        break;
      case 'member_left': this.members.delete(event.id); break;
      case 'channel_created': case 'channel_updated':
        this.channels.set(event.channel.id, event.channel);
        break;
      case 'channel_deleted': this.channels.delete(event.id); break;
      case 'closed':
        console.error('Fermé par le serveur :', event.reason);
        if (!event.retry) this.stopped = true;
        break;
      // Un évènement nommé « error » sans auditeur arrêterait le programme.
      case 'error': console.error('Refusé :', event.message); return;
    }
    this.emit(event.type, event);
  }

  /** Envoie une demande. La promesse échoue avec le motif du serveur. */
  ask(type, fields = {}) {
    return new Promise((resolve, reject) => {
      if (this.ws?.readyState !== WebSocket.OPEN) return reject(new Error('pas connecté'));
      const ref = this.nextRef++;
      this.waiting.set(ref, { resolve, reject });
      this.ws.send(JSON.stringify({ type, ref, ...fields }));
    });
  }

  /** `place` : celle d'un message, 'global', { channel: 3 } ou { member: 7 }. */
  send(place, text) { return this.ask('send', { place, text }); }
  reply(message, text) { return this.send(message.place, text); }
  /** Répond à la seule personne qui a écrit `message`, là où elle l'a écrit. */
  answer(message, text) { return this.ask('answer', { message: message.id, text }); }
  /** Déclare ses commandes, sans « ! » : le serveur ne les montre plus qu'à la
   *  personne qui les écrit. À refaire à chaque `ready`. */
  commands(names) { return this.ask('commands', { names }); }
  react(message, emoji) { return this.ask('react', { message: message.id, emoji }); }
  delete(message) { return this.ask('delete', { message: message.id }); }
  /** Le texte de sa fiche, qui s'ouvre d'un clic sur lui. */
  profile(about) { return this.ask('profile', { about }); }
}

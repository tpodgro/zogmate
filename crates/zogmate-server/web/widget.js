// Affiche l'activité d'un serveur Zogmate sur n'importe quel site : canaux,
// sous-canaux et personnes connectées. À poser là où il doit apparaître :
//
//   <script async src="https://app.zogmate.com/widget.js"
//           data-server="TonServeur#K7QF2M9XTB"></script>
//
// Chargé depuis le serveur lui-même, `data-server` ne sert pas.
//   data-target="#zone"   où l'afficher (sinon : à la place du script)
//   data-lang="en"        langue (sinon : celle de la page)
//   data-closed           canaux repliés au départ, sauf là où il y a du monde
//   data-refresh="30"     secondes entre deux mises à jour (15 par défaut, 5 au moins)
//
// Le style suit la page (police, couleur du texte) et se règle en CSS :
//   zogmate-server { --zogmate-accent: #ff502b; --zogmate-line: #8884; }
//
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 TOMAZKI (tpodgro) et les contributeurs de Zogmate
// Contrairement au reste de Zogmate (PolyForm Strict), ce fichier est sous licence MIT :
// https://github.com/tpodgro/zogmate/blob/main/bots/LICENSE
(() => {
  "use strict";
  const script = document.currentScript;
  if (!script) return;
  const opt = script.dataset;
  const server = (opt.server || "").trim();
  const base = new URL(".", script.src);
  const api = new URL(server ? `gw/${encodeURIComponent(server)}/api/v1/server` : "api/v1/server", base);
  const every = Math.max(5, Number(opt.refresh) || 15) * 1000;
  const lang = (opt.lang || document.documentElement.lang || navigator.language || "fr").toLowerCase();
  const T = lang.startsWith("fr") ? {
    online: (n) => `${n} ${n > 1 ? "personnes connectées" : "personne connectée"}`,
    join: "Rejoindre", loading: "Chargement…", offline: "Serveur hors ligne",
    disabled: "Ce serveur ne montre pas son activité.",
    muted: "micro coupé", deafened: "son coupé", sharing: "partage son écran", away: "inactif",
    password: "mot de passe", locked: "accès réservé", text: "canal textuel", voice: "canal vocal",
  } : {
    online: (n) => `${n} ${n === 1 ? "person" : "people"} online`,
    join: "Join", loading: "Loading…", offline: "Server offline",
    disabled: "This server does not show its activity.",
    muted: "microphone muted", deafened: "sound off", sharing: "sharing their screen", away: "away",
    password: "password", locked: "restricted", text: "text channel", voice: "voice channel",
  };

  const CSS = `
:host { display: block; font-size: 15px; line-height: 1.4; --a: var(--zogmate-accent, #ff502b); --l: var(--zogmate-line, #8884); }
* { box-sizing: border-box; }
header { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; margin-bottom: 12px; }
h3 { flex: 1 1 auto; margin: 0; font-size: 1.2em; line-height: 1.25; overflow-wrap: anywhere; }
.count { flex-basis: 100%; order: 3; display: flex; align-items: center; gap: 8px; font-weight: 600; }
.count::before { content: ""; width: 9px; height: 9px; border-radius: 50%; background: #8d8f99; }
.count.on::before { background: #3ecf7a; }
a { padding: 5px 14px; border-radius: 99px; background: var(--a); color: #141518; font-weight: 700; text-decoration: none; }
a:hover { filter: brightness(1.1); }
.tree { padding: 6px; border: 1px solid var(--l); border-radius: 10px; }
.tree:empty { display: none; }
ul { margin: 0; padding: 0; list-style: none; }
ul ul { padding-left: 20px; }
.row { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 28px; padding: 3px 6px; border: 0; border-radius: 6px; background: none; color: inherit; font: inherit; text-align: left; }
button.row { cursor: pointer; }
button.row:hover { background: var(--l); }
:focus-visible { outline: 2px solid var(--a); outline-offset: 1px; }
.name { min-width: 0; overflow-wrap: anywhere; }
.channel > .row > .name { font-weight: 600; }
.member { padding-left: 20px; }
.away { opacity: .6; }
.tag { padding: 0 5px; border: 1px solid var(--l); border-radius: 5px; font-size: .7em; font-weight: 700; }
.n { margin-left: auto; padding-left: 8px; font-size: .85em; opacity: .75; font-variant-numeric: tabular-nums; }
svg { flex: none; width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
.turn { width: 12px; height: 12px; opacity: .7; }
[aria-expanded="true"] > .turn { transform: rotate(90deg); }
.dim { opacity: .7; }
.flame { fill: currentColor; stroke: none; }
@media (prefers-reduced-motion: no-preference) { .turn { transition: transform .15s; } }`;

  const ICONS = {
    turn: "M9 5l7 7-7 7",
    voice: "M4 9v6h4l5 4V5L8 9zM17 9a4 4 0 010 6M19.5 6.5a8 8 0 010 11",
    text: "M9 4L7 20M17 4l-2 16M4 9h16M3 15h16",
    lock: "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 017 0v3",
    muted: "M9 6a3 3 0 016 0v5M9 9v2a3 3 0 004.5 2.6M6 11a6 6 0 009 5.2M18 11v1M12 17v4M4 3l16 18",
    deafened: "M4 14v-2a8 8 0 0113-6M20 11v6M4 14h3v6H4zM4 3l16 18",
    sharing: "M3 5h18v12H3zM8 21h8",
    flame: "M12 2c1 4 6 6 6 12a6 6 0 01-12 0c0-3 1.5-4.5 2.5-6 .5 1.5 1 2 2 2.5C10 7 10.5 4.5 12 2z",
  };

  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    // Toujours du texte : pseudos et noms de canaux viennent d'inconnus.
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const icon = (name, cls, label) => {
    const NS = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(NS, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    if (cls) svg.setAttribute("class", cls);
    if (label) {
      svg.setAttribute("role", "img");
      svg.setAttribute("aria-label", label);
      const title = document.createElementNS(NS, "title");
      title.textContent = label;
      svg.append(title);
    } else svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(NS, "path");
    path.setAttribute("d", ICONS[name]);
    svg.append(path);
    return svg;
  };

  const host = document.createElement("zogmate-server");
  const root = host.attachShadow({ mode: "open" });
  const title = el("h3");
  const count = el("div", "count", T.loading);
  count.setAttribute("role", "status");
  const tree = el("div", "tree");
  const top = el("header");
  top.append(title, count);
  if (server) {
    const join = el("a", "", T.join);
    join.href = new URL(`?s=${encodeURIComponent(server)}`, base);
    join.target = "_blank";
    join.rel = "noopener";
    title.after(join);
  }
  root.append(el("style", "", CSS), top, tree);

  /** Canaux ouverts ou repliés à la main. */
  const chosen = new Map();
  /** Les bots ne sont pas des personnes. */
  const here = (c) => c.members.filter((m) => !m.bot).length;
  const people = (c) => here(c) + c.channels.reduce((n, s) => n + people(s), 0);

  const memberRow = (m) => {
    const li = el("li", "member");
    const row = el("div", m.away ? "row away" : "row");
    const flame = icon("flame", "flame");
    flame.style.color = m.color || m.role.color;
    row.append(flame, el("span", "name", m.name));
    row.title = m.away ? `${m.role.name} · ${T.away}` : m.role.name;
    if (m.bot) row.append(el("span", "tag", "BOT"));
    if (m.sharing) row.append(icon("sharing", "", T.sharing));
    if (m.deafened) row.append(icon("deafened", "dim", T.deafened));
    else if (m.muted) row.append(icon("muted", "dim", T.muted));
    li.append(row);
    return li;
  };
  const channelRow = (c) => {
    const li = el("li", "channel");
    const full = c.members.length + c.channels.length > 0;
    const row = el(full ? "button" : "div", "row");
    const turn = icon("turn", "turn");
    if (!full) turn.style.visibility = "hidden";
    row.append(turn, icon(c.text_only ? "text" : "voice", "dim", c.text_only ? T.text : T.voice), el("span", "name", c.name));
    if (c.topic) row.title = c.topic;
    if (c.password || c.locked) row.append(icon("lock", "dim", c.password ? T.password : T.locked));
    const n = people(c);
    if (n || c.max_members) row.append(el("span", "n", c.max_members ? `${here(c)}/${c.max_members}` : n));
    li.append(row);
    if (full) {
      const inside = el("ul");
      inside.append(...c.members.map(memberRow), ...c.channels.map(channelRow));
      const show = (open) => { inside.hidden = !open; row.setAttribute("aria-expanded", open); };
      show(chosen.get(c.id) ?? (!("closed" in opt) || n > 0));
      row.type = "button";
      row.dataset.id = c.id;
      row.addEventListener("click", () => { chosen.set(c.id, inside.hidden); show(inside.hidden); });
      li.append(inside);
    }
    return li;
  };

  let shown = "";
  const draw = (info) => {
    // Le temps de connexion bouge sans cesse et ne s'affiche pas.
    const now = JSON.stringify(info, (k, v) => (k === "connected_seconds" ? undefined : v));
    if (now === shown) return;
    shown = now;
    const focused = root.activeElement?.dataset.id;
    title.textContent = info.name;
    count.textContent = T.online(info.online);
    count.classList.toggle("on", info.online > 0);
    const list = el("ul");
    list.append(...info.channels.map(channelRow));
    tree.replaceChildren(list);
    if (focused) tree.querySelector(`[data-id="${focused}"]`)?.focus();
  };
  const fail = (message) => {
    shown = "";
    title.textContent ||= server.split("#")[0] || "Zogmate";
    count.textContent = message;
    count.classList.remove("on");
    tree.replaceChildren();
  };

  let timer = 0;
  let asking = false;
  const refresh = async () => {
    clearTimeout(timer);
    if (asking) return;
    asking = true;
    try {
      const r = await fetch(api, { credentials: "omit", signal: AbortSignal.timeout(20000) });
      const info = await r.json();
      if (r.ok) draw(info);
      else fail(info.error === "api_disabled" ? T.disabled : T.offline);
    } catch {
      fail(T.offline);
    }
    asking = false;
    // Un onglet caché ne demande rien ; il se remet à jour quand on y revient.
    if (!document.hidden) timer = setTimeout(refresh, every);
  };
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) clearTimeout(timer);
    else refresh();
  });

  const place = () => {
    const target = opt.target && document.querySelector(opt.target);
    if (target) target.append(host);
    else script.after(host);
    refresh();
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", place);
  else place();
})();

// Clips : les derniers instants du partage regardé, gardés dans une vidéo, comme
// `clip.rs` dans l'application. Les images restent en mémoire telles qu'elles sont
// arrivées et sont recopiées dans un fichier MP4 ; elles ne sont encodées à nouveau
// que si le clip commence entre deux images complètes, ou si le partage est en JPEG,
// change de taille ou envoie sa webcam à part.
// Partage les variables de `app.js`, chargé avant.

const CLIP_WHOLE = 90000; // ce qu'on peut reprendre d'un partage : le clip se choisit là-dedans
const CLIP_EDGE = 20000; // un peu plus, pour partir d'une image complète
const CLIP_SNAP = 150; // un clip part d'une image complète si elle est à moins de cela
const CLIP_MAX = 200 << 20, CLIP_RUN = 96 << 20; // mémoire, en tout et sans image complète
const CLIP_RATE = 48000, CLIP_CLOCK = 90000;
const canClip = 'VideoEncoder' in window && 'AudioEncoder' in window;

// Chaque partage à l'écran a sa bande, vidée avec lui.
const newTape = () => ({ shots: [], bytes: 0, sound: [], lost: false, whispered: -1e9 });
let clipBusy = false;

// Une image reçue : { data } en H.264, sinon { rects } en JPEG.
function clipSee(tape, shot) {
  if (!canClip) return;
  if (shot.key) tape.lost = false; else if (!tape.shots.length) return;
  shot.at = performance.now();
  shot.size = shot.data ? shot.data.length : shot.rects.reduce((n, r) => n + r.blob.size, 0);
  tape.shots.push(shot);
  tape.bytes += shot.size;
  // Avant la dernière image complète qui précède le début, rien ne sert.
  const start = shot.at - CLIP_WHOLE;
  for (;;) {
    const next = tape.shots.findIndex((s, i) => i && s.key);
    if (next < 0) {
      // Un serveur trop ancien ne demande pas d'autre image complète.
      if (tape.bytes > CLIP_RUN) { tape.shots = []; tape.bytes = 0; tape.lost = true; }
      return;
    }
    if (tape.bytes <= CLIP_MAX / Math.max(1, S.wall.length) && tape.shots[next].at > start) return;
    for (const old of tape.shots.splice(0, next)) tape.bytes -= old.size;
  }
}
// Une trame de son : celui du partage, ou la voix de la personne qui partage, sauf
// ce qu'elle me chuchote.
function clipHear(id, pcm, shared) {
  const tape = canClip && tiles.get(shared ? +id.slice(1) : id)?.tape;
  if (!tape || !tape.shots.length) return;
  const at = performance.now();
  if (!shared && at - tape.whispered < 500) return;
  tape.sound.push({ at, shared, pcm: Int16Array.from(pcm, (v) => Math.max(-1, Math.min(1, v)) * 32767) });
  const start = at - CLIP_WHOLE - CLIP_EDGE;
  while (tape.sound.length && tape.sound[0].at < start) tape.sound.shift();
}
function clipWhisper(sender) { const tile = tiles.get(sender); if (tile) tile.tape.whispered = performance.now(); }

// Tout ce qui est gardé, depuis une image complète si elle n'est pas trop loin.
function clipCut(tape) {
  if (tape.lost) throw new Error(tr('ce serveur est trop ancien pour faire des clips'));
  const { shots } = tape, end = performance.now();
  if (!shots.length) throw new Error(tr('ce partage vient de commencer, réessaie dans un instant'));
  const start = end - shots[0].at <= CLIP_WHOLE + CLIP_EDGE ? shots[0].at : end - CLIP_WHOLE;
  return clipTrim({ start, end, shots, sound: tape.sound.slice() }, 0, Infinity);
}
// Une partie de l'extrait, entre deux moments en millisecondes.
function clipTrim(cut, from, to) {
  const end = Math.min(cut.end, cut.start + to);
  let start = cut.start + from;
  const near = cut.shots.find((s) => s.key && s.at >= cut.start && s.at < end && Math.abs(s.at - start) <= CLIP_SNAP);
  if (near) start = near.at;
  const first = cut.shots.findLastIndex((s) => s.key && s.at <= start);
  return { start, end, shots: cut.shots.slice(Math.max(0, first)).filter((s) => s.at < end), sound: cut.sound };
}

// --- Fichier MP4 ----------------------------------------------------------------
const MP4 = (() => {
  const u16 = (v) => new Uint8Array([v >> 8, v]);
  const u32 = (v) => new Uint8Array([v >>> 24, v >>> 16, v >>> 8, v]);
  const bytes = (...v) => new Uint8Array(v);
  const ascii = (s) => Uint8Array.from(s, (c) => c.charCodeAt(0));
  function join(parts) {
    const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) { out.set(p, at); at += p.length; }
    return out;
  }
  const box = (name, ...parts) => { const body = join(parts); return join([u32(body.length + 8), ascii(name), body]); };
  const list = (values, head = []) => join([...head, u32(values.length), ...values.map(u32)]);
  const FLAT = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000].map(u32);

  function videoEntry(film) {
    const { sps, pps } = film;
    // Le profil « High » dit aussi ses couleurs : une pour quatre pixels, sur 8 bits.
    const more = sps[1] === 100 ? bytes(0xfd, 0xf8, 0xf8, 0) : bytes();
    const setup = box('avcC', bytes(1, sps[1], sps[2], sps[3], 0xff, 0xe1), u16(sps.length), sps, bytes(1), u16(pps.length), pps, more);
    return box('avc1', new Uint8Array(6), u16(1), new Uint8Array(16), u16(film.width), u16(film.height), u32(0x480000), u32(0x480000), u32(0), u16(1), new Uint8Array(32), u16(24), u16(0xffff), setup);
  }
  function soundEntry(track) {
    const head = [new Uint8Array(6), u16(1), new Uint8Array(8), u16(2), u16(16), u32(0), u32(CLIP_RATE * 65536)];
    if (!track.aac) return box('Opus', ...head, box('dOps', bytes(0, 2), u16(312), u32(CLIP_RATE), u16(0), bytes(0)));
    const setup = track.setup || bytes(0x11, 0x90), tag = (id, ...p) => { const b = join(p); return join([bytes(id, b.length), b]); };
    const decoder = tag(4, bytes(0x40, 0x15, 0, 0, 0), u32(128000), u32(128000), tag(5, setup));
    return box('mp4a', ...head, box('esds', u32(0), tag(3, u16(2), bytes(0), decoder, tag(6, bytes(2)))));
  }
  function trackBox(id, t) {
    const total = t.times.reduce((a, b) => a + b, 0), long = Math.round(total * CLIP_CLOCK / t.clock);
    const runs = [];
    for (const d of t.times) { const last = runs[runs.length - 1]; if (last && last[1] === d) last[0]++; else runs.push([1, d]); }
    const zero = u32(0), video = t.kind === 'vide';
    const table = [
      box('stsd', zero, u32(1), t.entry),
      box('stts', zero, u32(runs.length), ...runs.map(([n, d]) => join([u32(n), u32(d)]))),
      ...(video ? [box('stss', list(t.samples.flatMap((s, i) => (s.key ? [i + 1] : [])), [zero]))] : []),
      box('stsc', zero, u32(1), u32(1), u32(1), u32(1)),
      box('stsz', zero, list(t.samples.map((s) => s.data.length), [zero])),
      box('stco', list(t.samples.map((s) => s.offset), [zero])),
    ];
    const tkhd = box('tkhd', u32(3), zero, zero, u32(id), zero, u32(long), zero, zero, zero, u16(video ? 0 : 0x100), u16(0), ...FLAT, u32((t.width || 0) * 65536), u32((t.height || 0) * 65536));
    const minf = box('minf', video ? box('vmhd', u32(1), new Uint8Array(8)) : box('smhd', zero, zero), box('dinf', box('dref', zero, u32(1), box('url ', u32(1)))), box('stbl', ...table));
    return { long, box: box('trak', tkhd, box('mdia', box('mdhd', zero, zero, zero, u32(t.clock), u32(total), u16(0x55c4), u16(0)), box('hdlr', zero, zero, ascii(t.kind), new Uint8Array(12), bytes(0)), minf)) };
  }
  // `end` : durée, en millisecondes.
  function file(film, sound, end) {
    const at = film.samples.map((s) => Math.round(s.at * CLIP_CLOCK / 1000)), close = Math.round(end * CLIP_CLOCK / 1000);
    // Le fichier commence à zéro, et deux images n'ont jamais la même heure.
    let now = 0;
    const times = at.map((_, i) => { const next = Math.max(now + 1, i + 1 < at.length ? at[i + 1] : close), d = next - now; now = next; return d; });
    const tracks = [{ kind: 'vide', clock: CLIP_CLOCK, times, samples: film.samples, entry: videoEntry(film), width: film.width, height: film.height }];
    if (sound) tracks.push({ kind: 'soun', clock: CLIP_RATE, times: sound.samples.map(() => sound.long), samples: sound.samples, entry: soundEntry(sound) });
    // Images et sons se suivent dans le fichier comme à l'écran.
    const all = tracks.flatMap((t) => { let when = 0; return t.samples.map((s, i) => { const one = { s, when: when / t.clock }; when += t.times[i]; return one; }); }).sort((a, b) => a.when - b.when);
    const ftyp = box('ftyp', ascii('isom'), u32(512), ascii('isomiso2avc1mp41'));
    const moov = () => {
      const made = tracks.map((t, i) => trackBox(i + 1, t)), zero = u32(0);
      const mvhd = box('mvhd', zero, zero, zero, u32(CLIP_CLOCK), u32(Math.max(...made.map((m) => m.long))), u32(0x10000), u16(0x100), new Uint8Array(10), ...FLAT, new Uint8Array(24), u32(tracks.length + 1));
      return box('moov', mvhd, ...made.map((m) => m.box));
    };
    // Le sommaire d'abord : la vidéo se lit pendant qu'elle se télécharge.
    for (const { s } of all) s.offset = 0;
    let place = ftyp.length + moov().length + 8;
    for (const { s } of all) { s.offset = place; place += s.data.length; }
    const head = moov(), size = all.reduce((n, { s }) => n + s.data.length, 8);
    return new Blob([ftyp, head, u32(size), ascii('mdat'), ...all.map(({ s }) => s.data)], { type: 'video/mp4' });
  }
  return { u32, join, file };
})();

// Les morceaux d'une image H.264, séparés par 0 0 1.
function clipUnits(data) {
  const out = [];
  let from = -1;
  const close = (to) => { if (from < 0) return; while (to > from && !data[to - 1]) to--; if (to > from) out.push(data.subarray(from, to)); };
  for (let i = 0; i + 3 <= data.length; i++) if (!data[i] && !data[i + 1] && data[i + 2] === 1) { close(i); from = i + 3; i += 2; }
  close(data.length);
  return out;
}
// Réglages du flux, s'ils sont là, et l'image comme la veut un fichier MP4.
function clipPack(data) {
  const parts = [];
  let sps = null, pps = null;
  for (const unit of clipUnits(data)) {
    const kind = unit[0] & 31;
    if (kind === 7) sps = unit; else if (kind === 8) pps = unit; else if (kind !== 9) parts.push(MP4.u32(unit.length), unit);
  }
  return { sps, pps, data: MP4.join(parts) };
}
const sameBytes = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);

// Les images telles quelles, ou `null` si elles ne tiennent pas ensemble.
function clipCopy(cut) {
  let film = null;
  for (const s of cut.shots) {
    if (!s.data || s.pane || s.at < cut.start) return null;
    const { sps, pps, data } = clipPack(s.data);
    if (!film) { if (!sps || !pps) return null; film = { width: s.width, height: s.height, sps, pps, samples: [] }; }
    if (s.width !== film.width || s.height !== film.height || (sps && !sameBytes(sps, film.sps)) || (pps && !sameBytes(pps, film.pps))) return null;
    film.samples.push({ at: s.at - cut.start, key: s.key, data });
  }
  return film;
}

// Pose l'écran partagé sur un canevas, et la webcam envoyée à part dans un coin.
function clipPaint(ctx, W, H, image, pane, w, h) {
  if (pane) [w, h] = pane;
  const fit = Math.min(W / w, H / h), dw = w * fit, dh = h * fit;
  ctx.fillStyle = '#000'; ctx.fillRect(0, 0, W, H);
  ctx.drawImage(image, 0, 0, w, h, (W - dw) / 2, (H - dh) / 2, dw, dh);
  if (pane) { const cw = W * 0.22, ch = cw * pane[5] / pane[4], gap = W / 60; ctx.drawImage(image, pane[2], pane[3], pane[4], pane[5], W - cw - gap, H - ch - gap, cw, ch); }
}

// Décode un extrait image par image sur un canevas.
function clipEye() {
  const sheet = new OffscreenCanvas(1, 1), paint = sheet.getContext('2d', { alpha: false });
  let decoder = null, codec = '', asked = 0, done = 0, wake = () => {};
  const close = () => { if (decoder && decoder.state !== 'closed') decoder.close(); decoder = null; codec = ''; asked = done = 0; wake(); };
  // Attend que toutes les images demandées soient là. Une image perdue ne bloque pas.
  const ready = async () => {
    while (decoder && done < asked) {
      const before = done;
      await new Promise((r) => { wake = r; setTimeout(r, 1500); });
      if (done === before) { close(); return; }
    }
  };
  const see = async (s) => {
    if (sheet.width !== s.width || sheet.height !== s.height) { await ready(); sheet.width = s.width; sheet.height = s.height; }
    if (!s.data) {
      close();
      const maps = await Promise.all(s.rects.map((r) => createImageBitmap(r.blob)));
      s.rects.forEach((r, k) => { paint.drawImage(maps[k], r.x, r.y); maps[k].close(); });
      return;
    }
    const wanted = s.key ? codecOf(s.data) : codec;
    if (s.key && (!decoder || decoder.state === 'closed' || wanted !== codec)) {
      await ready(); close();
      const one = new VideoDecoder({ output: (f) => { if (one === decoder) { paint.drawImage(f, 0, 0); done++; wake(); } f.close(); }, error: (e) => { log('image de clip :', e.message); if (one === decoder) close(); } });
      one.configure({ codec: wanted, optimizeForLatency: true });
      decoder = one; codec = wanted;
    }
    if (!decoder) return;
    decoder.decode(new EncodedVideoChunk({ type: s.key ? 'key' : 'delta', timestamp: ++asked, data: s.data }));
  };
  return { sheet, see, ready, close };
}

// Taille d'un clip encodé à nouveau : le 1080p au plus.
function clipRoom([w, h]) {
  const scale = Math.min(1, 1920 / w, 1920 / h);
  return [Math.max(16, (w * scale) & ~1), Math.max(16, (h * scale) & ~1)];
}
// Images par seconde, en moyenne.
const clipFps = (cut) => Math.max(1, Math.round(cut.shots.filter((s) => s.at >= cut.start).length * 1000 / Math.max(100, cut.end - cut.start)));
// Même débit que l'application (`h264.rs`) : 3 Mbit/s au plus en 1080p à 30 images.
const clipBitrate = (w, h, fps) => Math.round(Math.max(8e5, w * h * 30 * (fps / 30) ** 0.4 * 0.048));
// Vrai si ces images, telles quelles, ne pèsent pas plus qu'encodées à nouveau. Un
// direct est encodé vite, donc lourd : 30 secondes de jeu font 30 Mo.
function clipLight(cut, film) {
  const bits = film.samples.reduce((n, s) => n + s.data.length * 8, 0);
  return bits <= clipBitrate(...clipRoom([film.width, film.height]), clipFps(cut)) * (cut.end - cut.start) / 1000;
}

// Redessine l'extrait, webcam dans le coin, et l'encode à nouveau.
async function clipRedraw(cut) {
  const [W, H] = clipRoom(cut.shots[0].pane || [cut.shots[0].width, cut.shots[0].height]), fps = clipFps(cut);
  const canvas = new OffscreenCanvas(W, H), ctx = canvas.getContext('2d', { alpha: false });
  const eye = clipEye();
  const film = { width: W, height: H, sps: null, pps: null, samples: [] };
  let failed = null;
  const encoder = new VideoEncoder({
    output: (chunk) => {
      const raw = new Uint8Array(chunk.byteLength);
      chunk.copyTo(raw);
      const { sps, pps, data } = clipPack(raw);
      film.sps ||= sps; film.pps ||= pps;
      film.samples.push({ at: chunk.timestamp / 1000, key: chunk.type === 'key', data });
    },
    error: (e) => { failed = e; },
  });
  const config = { width: W, height: H, bitrate: clipBitrate(W, H, fps), framerate: fps, latencyMode: 'realtime', avc: { format: 'annexb' } };
  let codec = null;
  // Le profil « High » d'abord : la même image pèse un sixième de moins.
  for (const c of ['avc1.64002a', 'avc1.42e02a', 'avc1.42e033', 'avc1.42e01f']) {
    const able = await VideoEncoder.isConfigSupported({ ...config, codec: c }).catch(() => ({}));
    if (able.supported) { codec = c; break; }
  }
  if (!codec) throw new Error(tr('ce navigateur ne sait pas encoder la vidéo'));
  encoder.configure({ ...config, codec });
  try {
    for (const [i, s] of cut.shots.entries()) {
      await eye.see(s);
      // Avant le début, seule la dernière image compte.
      const next = cut.shots[i + 1];
      if (s.at < cut.start && next && next.at <= cut.start) continue;
      await eye.ready();
      clipPaint(ctx, W, H, eye.sheet, s.pane, s.width, s.height);
      const frame = new VideoFrame(canvas, { timestamp: Math.max(0, Math.round((s.at - cut.start) * 1000)) });
      encoder.encode(frame, { keyFrame: !i });
      frame.close();
      while (encoder.encodeQueueSize > 4 && !failed) await new Promise((r) => setTimeout(r, 2));
      if (failed) throw failed;
    }
    await encoder.flush();
    if (failed) throw failed;
  } finally {
    eye.close();
    if (encoder.state !== 'closed') encoder.close();
  }
  if (!film.samples.length || !film.sps || !film.pps) throw new Error(tr('aucune image à enregistrer'));
  return film;
}

// Le son mélangé, calé sur les images : [gauche, droite], ou `null` s'il n'y en a pas eu.
function clipMix(cut) {
  const frames = Math.floor((cut.end - cut.start) * CLIP_RATE / 1000);
  const sides = [new Float32Array(frames), new Float32Array(frames)];
  // Les trames se suivent : leur heure d'arrivée ne sert qu'à les placer.
  const next = { true: null, false: null };
  let peak = 0;
  for (const { at, shared, pcm } of cut.sound) {
    const long = shared ? pcm.length / 2 : pcm.length, due = Math.round((at - cut.start) * CLIP_RATE / 1000), after = next[shared];
    const pos = after !== null && Math.abs(after - due) < CLIP_RATE / 5 ? after : due;
    next[shared] = pos + long;
    for (let side = 0; side < 2; side++) {
      for (let i = Math.max(0, -pos); i < long && pos + i < frames; i++) {
        const v = sides[side][pos + i] += (shared ? pcm[side * long + i] * 0.5 : pcm[i]) / 32768;
        if (v > peak) peak = v; else if (-v > peak) peak = -v;
      }
    }
  }
  if (peak < 1e-3) return null;
  const gain = Math.min(2, 0.85 / peak);
  for (const side of sides) for (let i = 0; i < frames; i++) side[i] *= gain;
  return sides;
}
// Le même, encodé.
async function clipSound(cut) {
  const sides = clipMix(cut);
  if (!sides) return null;
  const frames = sides[0].length;
  const config = { sampleRate: CLIP_RATE, numberOfChannels: 2, bitrate: 128000 };
  // L'AAC se lit partout ; Firefox et Chrome sous Linux n'écrivent que de l'Opus.
  const aac = (await AudioEncoder.isConfigSupported({ ...config, codec: 'mp4a.40.2' }).catch(() => ({}))).supported === true;
  const track = { aac, setup: null, samples: [], long: aac ? 1024 : 960 };
  let failed = null;
  const encoder = new AudioEncoder({
    output: (chunk, meta) => {
      const d = meta && meta.decoderConfig && meta.decoderConfig.description;
      if (d && !track.setup) track.setup = ArrayBuffer.isView(d) ? new Uint8Array(d.buffer, d.byteOffset, d.byteLength).slice() : new Uint8Array(d).slice();
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      track.samples.push({ data });
    },
    error: (e) => { failed = e; },
  });
  encoder.configure({ ...config, codec: aac ? 'mp4a.40.2' : 'opus' });
  // L'encodeur retarde le son de quelques millisecondes : on les saute.
  for (let at = aac ? 1024 : 312; at < frames; at += 4800) {
    const n = Math.min(4800, frames - at), data = new Float32Array(n * 2);
    data.set(sides[0].subarray(at, at + n)); data.set(sides[1].subarray(at, at + n), n);
    const piece = new AudioData({ format: 'f32-planar', sampleRate: CLIP_RATE, numberOfFrames: n, numberOfChannels: 2, timestamp: Math.round(at * 1e6 / CLIP_RATE), data });
    encoder.encode(piece);
    piece.close();
  }
  await encoder.flush();
  encoder.close();
  if (failed) throw failed;
  track.samples.length = Math.min(track.samples.length, Math.ceil(frames / track.long));
  return track;
}

// --- Choix du moment ---------------------------------------------------------------
let clipHushed = 0; // partage dont on choisit un clip : son direct se tait
const clipTime = (ms) => { const t = Math.round(Math.max(0, ms) / 100); return `${Math.floor(t / 600)}:${String(Math.floor(t / 10) % 60).padStart(2, '0')},${t % 10}`; };

// Relit un extrait encore en mémoire, son compris, entre deux moments en boucle.
function clipPlayer(cut, screen, range) {
  const eye = clipEye(), paint = screen.getContext('2d', { alpha: false }), { shots } = cut, long = cut.end - cut.start;
  const gain = audio.createGain(), sides = clipMix(cut);
  let sound = null, source = null, playing = false, over = false, base = 0, since = null, next = 0, behind = true, fed = 0;
  gain.connect(exit);
  if (sides) { sound = audio.createBuffer(2, sides[0].length, CLIP_RATE); sides.forEach((s, i) => sound.copyToChannel(s, i)); }
  // Le son donne l'heure, s'il joue.
  const tick = () => (audio.state === 'running' ? audio.currentTime * 1000 : performance.now());
  const now = () => Math.min(long, base + (since === null ? 0 : tick() - since));
  const hold = () => { base = now(); since = null; if (source) { source.onended = null; source.stop(); source = null; } };
  const go = () => {
    since = tick();
    if (!sound || base / 1000 >= sound.duration) return;
    source = audio.createBufferSource(); source.buffer = sound; source.connect(gain);
    source.start(0, base / 1000, Math.max(0, range.to - base) / 1000);
  };
  const seek = (ms) => { hold(); base = Math.max(0, Math.min(ms, long)); behind = true; };
  (async () => {
    while (!over) {
      if (since !== null && now() >= range.to) seek(range.from);
      if (!playing && since !== null) hold();
      if (playing && !behind && since === null) go();
      const goal = cut.start + now(), past = Math.max(0, shots.findLastIndex((s) => s.at <= goal));
      const key = Math.max(0, shots.findLastIndex((s, i) => i <= past && s.key));
      // Trop loin : on repart de l'image complète d'avant.
      if (next > past + 1 || next < key) next = key;
      if (next > past) { behind = false; await new Promise((r) => { requestAnimationFrame(r); setTimeout(r, 200); }); continue; }
      // Quelques images à la fois : la recherche se voit, et un nouveau saut répond vite.
      let s;
      for (fed = 0; next <= past && fed < 12; fed++) await eye.see(s = shots[next++]);
      await eye.ready();
      if (over) break;
      const [w, h] = s.pane || [s.width, s.height];
      if (screen.width !== w || screen.height !== h) { screen.width = w; screen.height = h; }
      clipPaint(paint, w, h, eye.sheet, s.pane, s.width, s.height);
    }
    eye.close();
  })().catch((e) => log('aperçu du clip :', e.message || e));
  return {
    now, seek,
    get paused() { return !playing; },
    play: () => { playing = true; },
    pause: () => { playing = false; },
    volume: (v) => { gain.gain.value = v * v; },
    close: () => { over = true; hold(); gain.disconnect(); },
  };
}

async function makeClip() {
  if (clipBusy || !S.watching) return;
  const sharer = S.watching, who = S.clients.get(sharer), name = who ? who.nickname : '', button = $('viewer-clip');
  clipBusy = true;
  button.classList.add('on');
  try {
    const cut = clipCut(tiles.get(sharer).tape);
    // La fenêtre ne se verrait pas par-dessus une image en plein écran.
    if (document.fullscreenElement) await document.exitFullscreen().catch(() => {});
    clipHushed = sharer;
    applyVolumes();
    const pick = await chooseClip(name, cut);
    clipHushed = 0;
    applyVolumes();
    if (!pick) return;
    S.settings.clipSeconds = Math.round((pick.to - pick.from) / 1000);
    store.set('settings', S.settings);
    const part = clipTrim(cut, pick.from, pick.to);
    let film = clipCopy(part);
    if (!film || !clipLight(part, film)) { toast(tr('Clip en préparation…')); film = await clipRedraw(part); }
    const blob = MP4.file(film, await clipSound(part), part.end - part.start);
    const d = new Date(), two = (n) => String(n).padStart(2, '0');
    const when = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}h${two(d.getMinutes())}m${two(d.getSeconds())}`;
    const file = `${(pick.title || name).replace(/[<>:"|?*\\/]/g, '')} ${when}.mp4`;
    showClip(pick.title || tr`Clip de ${name}`, new File([blob], file, { type: 'video/mp4' }));
  } catch (e) {
    log('clip :', e.message || e);
    toast(tr`Pas de clip : ${e.message || e}`, { error: true });
  } finally {
    clipHushed = 0;
    applyVolumes();
    clipBusy = false;
    button.classList.remove('on');
  }
}

// La fenêtre « Créer un clip » : l'aperçu, la frise et ses deux poignées, le titre.
// Répond { from, to, title } en millisecondes, ou rien si on renonce.
function chooseClip(name, cut) {
  return new Promise((answer) => {
    const long = cut.end - cut.start, least = Math.min(1000, long);
    const pick = { from: Math.max(0, long - Math.max(1, S.settings.clipSeconds || 30) * 1000), to: long };
    const screen = el('canvas'), stage = el('div', 'clip-stage'), film = clipPlayer(cut, screen, pick);
    const strip = el('div', 'clip-strip'), chosen = el('div', 'clip-chosen'), head = el('div', 'clip-head');
    const grips = [el('div', 'clip-grip left'), el('div', 'clip-grip right')];
    const play = el('button', 'ghost'), length = el('strong'), title = el('input'), volume = el('input');
    let over = false, held = null, resume = true;
    const toggle = () => { if (film.paused) film.play(); else film.pause(); };
    const finish = (value) => {
      if (over) return;
      over = true;
      film.close();
      answer(value);
    };
    const place = () => {
      const x = (ms) => `${ms / long * 100}%`;
      chosen.style.left = x(pick.from); chosen.style.right = x(long - pick.to);
      length.textContent = tr`Durée : ${clipTime(pick.to - pick.from)}`;
      [pick.from, pick.to].forEach((ms, i) => { grips[i].setAttribute('aria-valuenow', Math.round(ms / 100) / 10); grips[i].setAttribute('aria-valuetext', clipTime(ms)); });
    };
    const move = (grip, ms) => {
      if (grip === 'from') pick.from = Math.max(0, Math.min(ms, pick.to - least));
      else if (grip === 'to') pick.to = Math.min(long, Math.max(ms, pick.from + least));
      else { const size = pick.to - pick.from; pick.from = Math.max(0, Math.min(ms - grip, long - size)); pick.to = pick.from + size; }
      // Juste avant la fin : l'image d'après n'est plus dans le clip.
      film.seek(grip === 'to' ? pick.to - 20 : pick.from);
      place();
    };
    const release = (grip) => { if (!resume) return; film.seek(grip === 'to' ? Math.max(pick.from, pick.to - 2000) : pick.from); film.play(); };

    // La frise se prend à la souris comme au doigt.
    const at = (ev) => { const r = strip.getBoundingClientRect(); return (ev.clientX - r.left) / r.width * long; };
    strip.onpointerdown = (ev) => {
      if (ev.button) return;
      ev.preventDefault();
      const ms = at(ev), slack = 16 / strip.clientWidth * long, a = Math.abs(ms - pick.from), b = Math.abs(ms - pick.to);
      const edge = Math.min(a, b) <= slack || ms < pick.from || ms > pick.to;
      held = { grip: edge ? (a < b ? 'from' : 'to') : ms - pick.from, x: ev.clientX, moved: false };
      resume = !film.paused;
      strip.setPointerCapture(ev.pointerId);
      if (edge) grips[a < b ? 0 : 1].focus({ preventScroll: true });
    };
    strip.onpointermove = (ev) => {
      if (!held || (!held.moved && Math.abs(ev.clientX - held.x) < 3)) return;
      held.moved = true;
      film.pause();
      move(held.grip, at(ev));
    };
    strip.onpointerup = strip.onpointercancel = (ev) => {
      if (!held) return;
      // Un simple clic déplace la lecture.
      if (held.moved) release(held.grip); else film.seek(Math.max(pick.from, Math.min(at(ev), pick.to - 50)));
      held = null;
    };
    grips.forEach((g, i) => {
      g.tabIndex = 0;
      g.setAttribute('role', 'slider');
      g.setAttribute('aria-label', i ? tr('Fin du clip') : tr('Début du clip'));
      g.setAttribute('aria-valuemin', 0); g.setAttribute('aria-valuemax', Math.round(long / 100) / 10);
      g.onkeydown = (ev) => {
        const way = { ArrowLeft: -1, ArrowRight: 1 }[ev.key];
        if (!way) return;
        ev.preventDefault();
        film.pause();
        move(i ? 'to' : 'from', (i ? pick.to : pick.from) + way * (ev.shiftKey ? 1000 : 100));
      };
    });
    for (let s = 1; s < long / 1000; s++) { const t = el('i', s % 10 ? '' : 'tall'); t.style.left = `${s * 1e5 / long}%`; strip.append(t); }
    chosen.append(...grips);
    strip.append(chosen, head);

    play.type = 'button'; play.onclick = toggle;
    const jump = (label, tip, to) => { const b = el('button', 'small', label); b.type = 'button'; b.title = tip; b.onclick = () => film.seek(to()); return b; };
    Object.assign(volume, { type: 'range', min: 0, max: 100, title: tr('Volume') });
    volume.value = S.settings.clipVolume ?? 100;
    volume.oninput = () => { film.volume(volume.value / 100); };
    volume.onchange = () => setPref('clipVolume', +volume.value);
    volume.oninput();
    Object.assign(title, { maxLength: 80, placeholder: tr('Facultatif') });
    screen.onclick = toggle;

    modal((card, close) => {
      card.classList.add('clip-maker');
      const row = el('div', 'clip-row'), label = el('label', '', tr('Titre du clip')), ending = el('div', 'row ending');
      const cancel = el('button', '', tr('Annuler')), save = el('button', 'primary', tr('Enregistrer le clip'));
      row.append(play, jump(tr('Au début'), tr('Aller au début du clip'), () => pick.from), jump(tr('À la fin'), tr('Écouter la fin du clip'), () => Math.max(pick.from, pick.to - 2000)), length, el('span', 'grow'), icon('volume', 17), volume);
      label.append(title);
      cancel.onclick = () => { close(); finish(null); };
      save.onclick = () => { close(); finish({ ...pick, title: title.value.trim() }); };
      stage.append(screen);
      ending.append(cancel, save);
      card.append(el('h2', '', tr('Créer un clip')), el('div', 'muted', tr`Stream de ${name}`), stage, row, strip, el('div', 'muted small', tr('Tire les poignées pour choisir le début et la fin, ou glisse tout le choix.')), label, ending);
      card.onkeydown = (ev) => {
        if (ev.key === 'Enter' && ev.target === title) { ev.preventDefault(); save.click(); }
        if (ev.key === ' ' && ev.target.tagName !== 'INPUT' && ev.target.tagName !== 'BUTTON') { ev.preventDefault(); toggle(); }
      };
      place();
      film.seek(pick.from);
      film.play();
      let shown = '';
      // La fenêtre n'est visible qu'une fois remplie.
      requestAnimationFrame(function step() {
        if ($('modal').hidden || !strip.isConnected) finish(null);
        if (over) return;
        head.style.left = `${Math.max(pick.from, Math.min(film.now(), pick.to)) / long * 100}%`;
        const state = film.paused && !held ? 'play' : 'pause';
        if (state !== shown) { shown = state; setIcon(play, state, 18); play.title = film.paused ? tr('Lire') : tr('Mettre en pause'); }
        requestAnimationFrame(step);
      });
    });
  });
}

// --- Bouton ------------------------------------------------------------------------
// Un clip prêt, dans un coin : rien ne s'ouvre par-dessus ce qu'on regarde.
function showClip(title, file) {
  document.querySelector('.clip-card')?.remove();
  const url = URL.createObjectURL(file), card = el('div', 'clip-card'), film = el('video'), row = el('div', 'row'), head = el('div', 'row'), x = el('button', 'ghost');
  const close = () => { film.pause(); card.remove(); URL.revokeObjectURL(url); };
  Object.assign(film, { src: url, controls: true, playsInline: true, preload: 'auto' });
  setIcon(x, 'close', 16); x.title = tr('Fermer'); x.onclick = close;
  head.append(icon('movie', 18, 'accent'), el('strong', 'grow clip', title), x);
  const share = el('button', 'primary', tr('Envoyer dans le tchat')), keep = el('a', 'button', tr('Télécharger'));
  share.onclick = () => { uploadFile(file); close(); };
  keep.href = url; keep.download = file.name;
  row.append(share, keep);
  card.append(head, film, el('div', 'muted small', tr`${fmtSize(file.size)}. Il disparaît si tu ne le gardes pas.`), row);
  // En plein écran, seul ce qui est dans l'image se voit.
  (document.fullscreenElement || document.body).append(card);
}
document.addEventListener('fullscreenchange', () => { const card = document.querySelector('.clip-card'); if (card) (document.fullscreenElement || document.body).append(card); });

setIcon($('viewer-clip'), 'movie', 20);
$('viewer-clip').title = tr('Créer un clip des 90 dernières secondes');
$('viewer-clip').hidden = !canClip;
$('viewer-clip').onclick = makeClip;

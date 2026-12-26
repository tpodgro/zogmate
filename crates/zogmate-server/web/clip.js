// Clips : les derniers instants du partage regardé, gardés dans une vidéo, comme
// `clip.rs` dans l'application. Les images restent en mémoire telles qu'elles sont
// arrivées et sont recopiées dans un fichier MP4 ; elles ne sont encodées à nouveau
// que si le partage est en JPEG, change de taille ou envoie sa webcam à part.
// Partage les variables de `app.js`, chargé avant.

const CLIP_LENGTHS = [15, 30, 60];
const CLIP_NEAR = 6000; // un clip commence sur une image complète si elle est à moins de cela
const CLIP_MAX = 200 << 20, CLIP_RUN = 96 << 20; // mémoire, en tout et sans image complète
const CLIP_RATE = 48000, CLIP_CLOCK = 90000;
const canClip = 'VideoEncoder' in window && 'AudioEncoder' in window;
const clipLength = () => (CLIP_LENGTHS.includes(S.settings.clipSeconds) ? S.settings.clipSeconds : 30) * 1000;

const tape = { shots: [], bytes: 0, sound: [], lost: false, whispered: -1e9, busy: false };
function clipReset() { Object.assign(tape, { shots: [], bytes: 0, sound: [], lost: false, whispered: -1e9 }); }

// Une image reçue : { data } en H.264, sinon { rects } en JPEG.
function clipSee(shot) {
  if (!canClip) return;
  if (shot.key) tape.lost = false; else if (!tape.shots.length) return;
  shot.at = performance.now();
  shot.size = shot.data ? shot.data.length : shot.rects.reduce((n, r) => n + r.blob.size, 0);
  tape.shots.push(shot);
  tape.bytes += shot.size;
  // Avant la dernière image complète qui précède le début, rien ne sert.
  const start = shot.at - clipLength() - CLIP_NEAR;
  for (;;) {
    const next = tape.shots.findIndex((s, i) => i && s.key);
    if (next < 0) {
      // Un serveur trop ancien ne demande pas d'autre image complète.
      if (tape.bytes > CLIP_RUN) { tape.shots = []; tape.bytes = 0; tape.lost = true; }
      return;
    }
    if (tape.bytes <= CLIP_MAX && tape.shots[next].at > start) return;
    for (const old of tape.shots.splice(0, next)) tape.bytes -= old.size;
  }
}
// Une trame de son : celui du partage, ou la voix de la personne qui partage, sauf
// ce qu'elle me chuchote.
function clipHear(id, pcm, shared) {
  if (!canClip || !tape.shots.length || id !== (shared ? 's' + S.watching : S.watching)) return;
  const at = performance.now();
  if (!shared && at - tape.whispered < 500) return;
  tape.sound.push({ at, shared, pcm: pcm.slice() });
  const start = at - clipLength() - CLIP_NEAR;
  while (tape.sound.length && tape.sound[0].at < start) tape.sound.shift();
}
function clipWhisper(sender) { if (sender === S.watching) tape.whispered = performance.now(); }

function clipCut() {
  if (tape.lost) throw new Error(tr('ce serveur est trop ancien pour faire des clips'));
  const { shots } = tape, end = performance.now(), wanted = end - clipLength();
  if (!shots.length) throw new Error(tr('ce partage vient de commencer, réessaie dans un instant'));
  const off = (s) => Math.abs(s.at - wanted);
  const near = shots.reduce((best, s, i) => (s.key && (best < 0 || off(s) < off(shots[best])) ? i : best), -1);
  let first = 0, start = shots[0].at;
  if (near >= 0 && off(shots[near]) <= CLIP_NEAR) { first = near; start = shots[near].at; }
  // Rien n'a bougé pendant longtemps : on relit depuis l'image complète d'avant.
  else if (start <= wanted) { start = wanted; shots.forEach((s, i) => { if (s.key && s.at <= wanted) first = i; }); }
  return { start, end, shots: shots.slice(first), sound: tape.sound.slice() };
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
    const setup = box('avcC', bytes(1, sps[1], sps[2], sps[3], 0xff, 0xe1), u16(sps.length), sps, bytes(1), u16(pps.length), pps);
    return box('avc1', new Uint8Array(6), u16(1), new Uint8Array(16), u16(film.width), u16(film.height), u32(0x480000), u32(0x480000), u32(0), u16(1), new Uint8Array(32), u16(24), u16(0xffff), setup);
  }
  function soundEntry(track) {
    const head = [new Uint8Array(6), u16(1), new Uint8Array(8), u16(2), u16(16), u32(0), u32(CLIP_RATE * 65536)];
    if (!track.aac) return box('Opus', ...head, box('dOps', bytes(0, 2), u16(312), u32(CLIP_RATE), u16(0), bytes(0)));
    const setup = track.setup || bytes(0x11, 0x90), tag = (id, ...p) => { const b = join(p); return join([bytes(id, b.length), b]); };
    const decoder = tag(4, bytes(0x40, 0x15, 0, 0, 0), u32(160000), u32(160000), tag(5, setup));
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

// Redessine l'extrait, webcam dans le coin, et l'encode à nouveau.
async function clipRedraw(cut) {
  const [sw, sh] = cut.shots[0].pane || [cut.shots[0].width, cut.shots[0].height];
  const scale = Math.min(1, 1920 / sw, 1920 / sh), W = Math.max(16, (sw * scale) & ~1), H = Math.max(16, (sh * scale) & ~1);
  const canvas = new OffscreenCanvas(W, H), ctx = canvas.getContext('2d', { alpha: false });
  const sheet = new OffscreenCanvas(1, 1), paint = sheet.getContext('2d', { alpha: false });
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
  const config = { width: W, height: H, bitrate: Math.max(1.5e6, Math.min(8e6, W * H * 3)), framerate: 30, latencyMode: 'realtime', avc: { format: 'annexb' } };
  let codec = null;
  for (const c of ['avc1.42e028', 'avc1.42e033', 'avc1.42e01f']) {
    const able = await VideoEncoder.isConfigSupported({ ...config, codec: c }).catch(() => ({}));
    if (able.supported) { codec = c; break; }
  }
  if (!codec) throw new Error(tr('ce navigateur ne sait pas encoder la vidéo'));
  encoder.configure({ ...config, codec });
  const frames = []; // images décodées, dans l'ordre
  let decoder = null;
  const stop = () => { if (decoder && decoder.state !== 'closed') decoder.close(); decoder = null; frames.splice(0).forEach((f) => f.close()); };
  const show = (s) => {
    const pane = s.pane, [w, h] = pane || [s.width, s.height];
    const fit = Math.min(W / w, H / h), dw = w * fit, dh = h * fit;
    ctx.fillStyle = '#000'; ctx.fillRect(0, 0, W, H);
    ctx.drawImage(sheet, 0, 0, w, h, (W - dw) / 2, (H - dh) / 2, dw, dh);
    if (pane) { const cw = W * 0.22, ch = cw * pane[5] / pane[4], gap = W / 60; ctx.drawImage(sheet, pane[2], pane[3], pane[4], pane[5], W - cw - gap, H - ch - gap, cw, ch); }
  };
  try {
    for (const [i, s] of cut.shots.entries()) {
      if (sheet.width !== s.width || sheet.height !== s.height) { sheet.width = s.width; sheet.height = s.height; }
      if (s.data) {
        const codec = s.key ? codecOf(s.data) : '';
        if (codec && (!decoder || decoder.codec !== codec)) {
          stop();
          decoder = new VideoDecoder({ output: (f) => frames.push(f), error: (e) => { failed = e; } });
          decoder.codec = codec;
          decoder.configure({ codec, optimizeForLatency: true });
        }
        if (!decoder) continue;
        decoder.decode(new EncodedVideoChunk({ type: s.key ? 'key' : 'delta', timestamp: i, data: s.data }));
        // Une image à la fois : la mémoire de la carte graphique est comptée.
        for (let n = 0; !frames.length && !failed && n < 400; n++) await new Promise((r) => setTimeout(r, n < 20 ? 0 : 5));
        if (failed) throw failed;
        const frame = frames.shift();
        if (!frame) continue;
        paint.drawImage(frame, 0, 0);
        frame.close();
      } else {
        stop();
        const bitmaps = await Promise.all(s.rects.map((r) => createImageBitmap(r.blob)));
        s.rects.forEach((r, k) => { paint.drawImage(bitmaps[k], r.x, r.y); bitmaps[k].close(); });
      }
      // Avant le début, seule la dernière image compte.
      const next = cut.shots[i + 1];
      if (s.at < cut.start && next && next.at <= cut.start) continue;
      show(s);
      const frame = new VideoFrame(canvas, { timestamp: Math.max(0, Math.round((s.at - cut.start) * 1000)) });
      encoder.encode(frame, { keyFrame: !i });
      frame.close();
      while (encoder.encodeQueueSize > 4 && !failed) await new Promise((r) => setTimeout(r, 2));
      if (failed) throw failed;
    }
    await encoder.flush();
    if (failed) throw failed;
  } finally {
    stop();
    if (encoder.state !== 'closed') encoder.close();
  }
  if (!film.samples.length || !film.sps || !film.pps) throw new Error(tr('aucune image à enregistrer'));
  return film;
}

// Le son mélangé et encodé, calé sur les images. `null` s'il n'y en a pas eu.
async function clipSound(cut) {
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
        const v = sides[side][pos + i] += shared ? pcm[side * long + i] * 0.5 : pcm[i];
        if (v > peak) peak = v; else if (-v > peak) peak = -v;
      }
    }
  }
  if (peak < 1e-3) return null;
  const gain = Math.min(2, 0.85 / peak);
  for (const side of sides) for (let i = 0; i < frames; i++) side[i] *= gain;
  const config = { sampleRate: CLIP_RATE, numberOfChannels: 2, bitrate: 160000 };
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

// --- Bouton ------------------------------------------------------------------------
async function makeClip() {
  if (tape.busy || !S.watching) return;
  const who = S.clients.get(S.watching), name = who ? who.nickname : '', button = $('viewer-clip');
  tape.busy = true;
  button.classList.add('on');
  try {
    const cut = clipCut();
    const film = clipCopy(cut) || await clipRedraw(cut);
    const blob = MP4.file(film, await clipSound(cut), cut.end - cut.start);
    const d = new Date(), two = (n) => String(n).padStart(2, '0');
    const when = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}h${two(d.getMinutes())}m${two(d.getSeconds())}`;
    showClip(name, new File([blob], `${name.replace(/[<>:"|?*\\/]/g, '')} ${when}.mp4`, { type: 'video/mp4' }));
  } catch (e) {
    log('clip :', e.message || e);
    toast(tr`Pas de clip : ${e.message || e}`, { error: true });
  } finally {
    tape.busy = false;
    button.classList.remove('on');
  }
}
// Un clip prêt, dans un coin : rien ne s'ouvre par-dessus ce qu'on regarde.
function showClip(name, file) {
  document.querySelector('.clip-card')?.remove();
  const url = URL.createObjectURL(file), card = el('div', 'clip-card'), film = el('video'), row = el('div', 'row'), head = el('div', 'row'), x = el('button', 'ghost');
  const close = () => { film.pause(); card.remove(); URL.revokeObjectURL(url); };
  Object.assign(film, { src: url, controls: true, playsInline: true, preload: 'auto' });
  setIcon(x, 'close', 16); x.title = tr('Fermer'); x.onclick = close;
  head.append(icon('movie', 18, 'accent'), el('strong', 'grow clip', tr`Clip de ${name}`), x);
  const share = el('button', 'primary', tr('Envoyer dans le tchat')), keep = el('a', 'button', tr('Télécharger'));
  share.onclick = () => { uploadFile(file); close(); };
  keep.href = url; keep.download = file.name;
  row.append(share, keep);
  card.append(head, film, el('div', 'muted small', tr`${fmtSize(file.size)}. Il disparaît si tu ne le gardes pas.`), row);
  // En plein écran, seul ce qui est dans l'image se voit.
  (document.fullscreenElement || document.body).append(card);
}
document.addEventListener('fullscreenchange', () => { const card = document.querySelector('.clip-card'); if (card) (document.fullscreenElement || document.body).append(card); });

function clipTitle() { $('viewer-clip').title = tr`Clip : garder les ${clipLength() / 1000} dernières secondes (clic droit : durée)`; }
setIcon($('viewer-clip'), 'movie', 20);
$('viewer-clip').hidden = !canClip;
$('viewer-clip').onclick = makeClip;
$('viewer-clip').oncontextmenu = (ev) => {
  ev.preventDefault();
  openMenu(ev, (m) => { for (const n of CLIP_LENGTHS) m.item(tr`Les ${n} dernières secondes`, () => { setPref('clipSeconds', n); clipTitle(); }, { checked: clipLength() === n * 1000, icon: 'recent' }); });
};
clipTitle();

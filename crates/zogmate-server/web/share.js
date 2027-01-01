// Partage d'écran depuis le navigateur, dans un fil à part : l'onglet de
// Zogmate est souvent caché pendant qu'on partage autre chose, et le
// navigateur y ralentit alors tout le reste. Même principe que `screen.rs` de
// l'application : en H.264 si tous ceux qui regardent savent le lire, sinon
// seules les zones qui ont changé partent, en JPEG.
'use strict';
const TILE = 64;
const CHUNK = 32 * 1024;      // la voix passe entre deux morceaux d'image
const WAITING = 96 * 1024;    // octets en attente au plus dans la connexion
const MIN_QUALITY = 35;

let opts = { height: 1080, fps: 15 }, max = 72, quality = 72;
let reader = null, latest = null; // la dernière image capturée, pas encore envoyée
let watched = false, key = false, rough = 0, running = false, generation = 0;
let prev = null, width = 0, height = 0, canvas = null, ctx = null;
let onRoom = null, onFrame = null;
// H.264 : permis par le serveur, l'encodeur, ce qu'il a sorti et pas encore envoyé.
let video = false, noVideo = false, coder = null, coderFor = '', ready = [], posting = false, stamp = 0, share = 1, lightAt = 0;
let settle = 0; // images encore à envoyer après le dernier mouvement : elles s'affinent
// L'écran seul, puis la feuille envoyée quand une webcam l'accompagne.
let base = null, bctx = null, screenW = 0, screenH = 0;
let cam = { place: 'off', size: 'medium' }, camLatest = null, camGen = 0, camReading = false;
let camCanvas = null, camAt = 0, pane = null, posed = false;
const CAM_PART = { small: 0.15, medium: 0.22, large: 0.32 }, CAM_HEIGHT = { small: 240, medium: 360, large: 540 };

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const keep = (frame) => { if (latest) latest.close(); latest = frame; };
const keepCam = (frame) => { if (camLatest) camLatest.close(); camLatest = frame; };

onmessage = ({ data }) => {
  if (data.opts) { opts = data.opts; max = quality = opts.quality || 72; key = true; }
  if (data.readable) read(data.readable);
  // Glissée, elle bouge à chaque instant : une image complète à chaque fois pèserait trop.
  if (data.cam) { if (cam.place === 'free' && data.cam.place === 'free') posed = true; else key = true; cam = data.cam; if (cam.place === 'off') { camGen++; camReading = false; keepCam(null); camCanvas = null; } }
  if (data.camReadable) readCam(data.camReadable);
  if ('direct' in data) { generation++; reader = null; }
  if ('watched' in data) watched = data.watched;
  if (data.key) key = true;
  if ('video' in data && data.video !== video) { video = data.video; prev = null; key = true; stopCoder(); }
  if ('frame' in data && onFrame) onFrame(data);
  if ('room' in data && onRoom) onRoom(data.room);
  if (!running) { running = true; loop(); }
};

// Chrome et Edge donnent les images directement, même onglet caché.
async function read(readable) {
  const mine = ++generation;
  const from = reader = readable.getReader();
  for (;;) {
    const { value, done } = await from.read().catch(() => ({ done: true }));
    if (done) return;
    if (mine !== generation) { value.close(); from.cancel().catch(() => {}); return; }
    keep(value);
  }
}
async function readCam(readable) {
  const mine = ++camGen, from = readable.getReader();
  camReading = true;
  for (;;) {
    const { value, done } = await from.read().catch(() => ({ done: true }));
    if (done) return;
    if (mine !== camGen) { value.close(); from.cancel().catch(() => {}); return; }
    keepCam(value);
  }
}
// Ailleurs, la page les prend dans une vidéo quand on les lui demande.
async function ask() {
  const got = await new Promise((done) => {
    onFrame = done;
    postMessage({ want: 1 });
    setTimeout(done, 1500, {});
  });
  onFrame = null;
  if (got.frame && !reader) keep(got.frame); else if (got.frame) got.frame.close();
  if (got.camFrame && cam.place !== 'off' && !camReading) keepCam(got.camFrame); else if (got.camFrame) got.camFrame.close();
}

async function loop() {
  for (;;) {
    const began = performance.now();
    if (watched) {
      try {
        if (!reader || (cam.place !== 'off' && !camReading)) await ask();
        await step();
      } catch (e) { postMessage({ error: String(e && e.message || e) }); await sleep(500); }
    }
    await sleep(Math.max(4, (watched ? 1000 / opts.fps : 200) - (performance.now() - began)));
  }
}

async function step() {
  const now = performance.now();
  // Image envoyée à qualité réduite, puis plus rien ne bouge : on la refait nette.
  if (!latest && rough && now - rough > 1200) { quality = max; key = true; rough = 0; }
  // La webcam bouge tout le temps : 25 images par seconde au plus.
  const moved = !!camLatest && now - camAt > 40;
  const refine = coder && settle > 0 && base;
  if (!latest && !((key || posed) && base) && !(moved && base) && !refine) return;
  settle = latest || moved || posed ? 12 : settle - 1;
  posed = false;
  if (latest) {
    const w0 = latest.displayWidth || latest.width, h0 = latest.displayHeight || latest.height;
    const scale = opts.height ? Math.min(1, opts.height / h0) : 1;
    // Toujours pair : la vidéo ne connaît que ça.
    // Mode étiré : un jeu en 4/3 remplit le 16/9, comme dans `screen.rs`.
    const wide = opts.stretch && w0 > h0 && w0 * 9 < h0 * 16 ? h0 * 16 / 9 : w0;
    const w = Math.max(2, Math.round(wide * scale / 2) * 2), h = Math.max(2, Math.round(h0 * scale / 2) * 2);
    if (!base || w !== screenW || h !== screenH) {
      screenW = w; screenH = h;
      base = new OffscreenCanvas(w, h);
      bctx = base.getContext('2d', { willReadFrequently: true, alpha: false });
      bctx.imageSmoothingQuality = 'medium';
    }
    bctx.drawImage(latest, 0, 0, w, h);
    keep(null);
  }
  if (moved) { drawCam(); camAt = now; }
  compose();
  if (video && !noVideo && width >= 16 && height >= 16 && await encodeVideo()) { prev = null; return; }
  const image = ctx.getImageData(0, 0, width, height);
  const cur = new Uint32Array(image.data.buffer);
  const full = key || !prev;
  const rects = full ? strips() : changed(prev, cur);
  key = false;
  if (!rects.length) return;
  const q = quality / 100;
  const parts = await Promise.all(rects.map(async ([x, y, w, h]) => {
    const c = new OffscreenCanvas(w, h);
    c.getContext('2d', { alpha: false }).putImageData(image, -x, -y, x, y, w, h);
    const blob = await c.convertToBlob({ type: 'image/jpeg', quality: q });
    return new Uint8Array(await blob.arrayBuffer());
  }));
  const sent = performance.now();
  await post(pack(rects, parts, full));
  prev = cur;
  rough = quality < max ? performance.now() : 0;
  // La qualité suit la connexion.
  const took = performance.now() - sent;
  if (took > 300) quality = Math.max(MIN_QUALITY, quality - 10);
  else if (took < 100) quality = Math.min(max, quality + 5);
}

// La webcam, à la taille où elle sera montrée.
function drawCam() {
  const w0 = camLatest.displayWidth || camLatest.width, h0 = camLatest.displayHeight || camLatest.height;
  let h = Math.min(h0, CAM_HEIGHT[cam.size]), w = h * w0 / h0;
  if (cam.place !== 'apart') { w = screenW * CAM_PART[cam.size]; h = Math.min(w * h0 / w0, screenH * 0.6); w = h * w0 / h0; }
  w = Math.max(2, Math.round(w / 2) * 2); h = Math.max(2, Math.round(h / 2) * 2);
  if (!camCanvas || camCanvas.width !== w || camCanvas.height !== h) camCanvas = new OffscreenCanvas(w, h);
  camCanvas.getContext('2d', { alpha: false }).drawImage(camLatest, 0, 0, w, h);
  keepCam(null);
}
// Réunit l'écran et la webcam : posée dessus, ou dessous sur ses propres
// tuiles, pour que l'écran ne reparte pas chaque fois qu'elle bouge.
function compose() {
  const with_ = cam.place !== 'off' && camCanvas, apart = with_ && cam.place === 'apart';
  const top = Math.ceil(screenH / TILE) * TILE;
  const w = apart ? Math.max(screenW, camCanvas.width) : screenW, h = apart ? top + camCanvas.height : screenH;
  pane = apart ? [screenW, screenH, 0, top, camCanvas.width, camCanvas.height] : null;
  if (w !== width || h !== height) { width = w; height = h; prev = null; canvas = null; }
  if (!with_) { ctx = bctx; canvas = base; return; }
  if (!canvas || canvas === base) {
    canvas = new OffscreenCanvas(w, h);
    ctx = canvas.getContext('2d', { willReadFrequently: true, alpha: false });
  }
  ctx.drawImage(base, 0, 0);
  if (apart) { ctx.drawImage(camCanvas, 0, top); return; }
  const cw = camCanvas.width, ch = camCanvas.height, gap = Math.round(w / 60);
  // Glissée : sa part, de 0 à 1, de la place qui reste. Sinon, dans un coin.
  const free = cam.place === 'free';
  const x = free ? Math.round((w - cw) * cam.x) : cam.place.endsWith('left') ? gap : w - gap - cw;
  const y = free ? Math.round((h - ch) * cam.y) : cam.place.startsWith('top') ? gap : h - gap - ch;
  ctx.save();
  ctx.beginPath();
  if (ctx.roundRect) ctx.roundRect(x, y, cw, ch, cw / 18); else ctx.rect(x, y, cw, ch);
  ctx.clip();
  ctx.drawImage(camCanvas, x, y);
  ctx.restore();
}

// Même débit que l'application (`h264.rs`) : environ 6 Mbit/s en 1080p à 30 images.
function bitrate() {
  const full = width * height * 30 * (opts.fps / 30) ** 0.6 * 0.1;
  return Math.round(Math.min(2e7, Math.max(8e5, full)) * share);
}
function stopCoder() {
  if (coder && coder.state !== 'closed') coder.close();
  coder = null; coderFor = ''; ready = [];
}
// Vrai si l'image est partie, ou passée exprès, en H.264.
async function encodeVideo() {
  const wanted = `${width}x${height}x${opts.fps}x${share}`;
  if (wanted !== coderFor) {
    const blocks = Math.ceil(width / 16) * Math.ceil(height / 16);
    const level = blocks <= 3600 ? '1f' : blocks <= 8192 ? '2a' : '33'; // 720p, 1080p, 4K
    const config = { codec: `avc1.42e0${level}`, width, height, bitrate: bitrate(), framerate: opts.fps, latencyMode: 'realtime', avc: { format: 'annexb' } };
    const able = 'VideoEncoder' in self && (await VideoEncoder.isConfigSupported(config).catch(() => ({}))).supported;
    if (!able) { noVideo = true; key = true; stopCoder(); return false; }
    if (!coder) {
      const mine = coder = new VideoEncoder({
        output: (chunk) => {
          if (coder !== mine) return;
          const data = new Uint8Array(chunk.byteLength);
          chunk.copyTo(data);
          ready.push(pack([[0, 0, width, height]], [data], chunk.type === 'key', 4));
          postAll();
        },
        error: (e) => { postMessage({ error: String(e && e.message || e) }); if (coder === mine) { noVideo = true; key = true; stopCoder(); } },
      });
    }
    coder.configure(config);
    coderFor = wanted; key = true;
  }
  // L'envoi ou l'encodeur ne suit pas : cette image est sautée.
  if (coder.encodeQueueSize > 1 || ready.length > 1) { settle = 12; lighten(); return true; }
  const frame = new VideoFrame(canvas, { timestamp: stamp += Math.round(1e6 / opts.fps) });
  coder.encode(frame, { keyFrame: key });
  frame.close();
  key = false;
  if (share < 1 && performance.now() - lightAt > 15000) { share = Math.min(1, share * 1.6); lightAt = performance.now(); }
  return true;
}
// La connexion ne suit pas : des images plus légères, au plus une fois par seconde.
function lighten() {
  if (performance.now() - lightAt < 1000 || share <= 0.15) return;
  share = Math.max(0.15, share * 0.6); lightAt = performance.now();
}
async function postAll() {
  if (posting) return;
  posting = true;
  while (ready.length) await post(ready.shift());
  posting = false;
}

function strips() {
  const out = [];
  for (let y = 0; y < height; y += 256) out.push([0, y, width, Math.min(256, height - y)]);
  return out;
}

// Rectangles qui couvrent les tuiles modifiées.
function changed(a, b) {
  const out = [];
  let above = [];
  for (let y = 0; y < height; y += TILE) {
    const h = Math.min(TILE, height - y), row = [];
    for (let x = 0; x < width; x += TILE) {
      const w = Math.min(TILE, width - x);
      if (!differs(a, b, x, y, w, h)) continue;
      const last = row[row.length - 1];
      if (last && last[0] + last[2] === x) last[2] += w; else row.push([x, y, w, h]);
    }
    // La même largeur que juste au-dessus : un seul rectangle, plus haut.
    above = row.map((r) => {
      const up = above.find((u) => u[0] === r[0] && u[2] === r[2] && u[3] < 256);
      if (up) { up[3] += r[3]; return up; }
      out.push(r);
      return r;
    });
  }
  return out;
}
function differs(a, b, x, y, w, h) {
  for (let j = y; j < y + h; j++) {
    for (let i = j * width + x, end = i + w; i < end; i++) if (a[i] !== b[i]) return true;
  }
  return false;
}

// La trame du protocole : [longueur u32][drapeaux][ScreenFrame en postcard], puis
// la place de la webcam si elle est à part.
function pack(rects, parts, full, flags = 0) {
  const size = parts.reduce((n, p) => n + p.length + 24, 64);
  const out = new Uint8Array(size);
  let at = 5;
  const put = (v) => { while (v > 127) { out[at++] = (v & 127) | 128; v >>>= 7; } out[at++] = v; };
  put(width); put(height); put(rects.length);
  rects.forEach((r, i) => { r.forEach(put); put(parts[i].length); out.set(parts[i], at); at += parts[i].length; });
  if (pane) pane.forEach(put);
  new DataView(out.buffer).setUint32(0, at - 5, true);
  out[4] = (full ? 1 : 0) | (pane ? 2 : 0) | flags;
  return out.subarray(0, at);
}

// Une image à la fois, quel que soit son format.
let posted = Promise.resolve();
const post = (frame) => (posted = posted.then(() => postNow(frame)));
async function postNow(frame) {
  for (let at = 0; at < frame.length; at += CHUNK) {
    while ((await room()) > WAITING) await sleep(6);
    const part = frame.subarray(at, at + CHUNK), msg = new Uint8Array(2 + part.length);
    msg[0] = 2; msg[1] = at + CHUNK >= frame.length ? 1 : 0;
    msg.set(part, 2);
    postMessage({ chunk: msg, first: at === 0 }, [msg.buffer]);
  }
  // Le temps pris par l'envoi compte jusqu'au départ des derniers octets.
  while ((await room()) > WAITING / 2) await sleep(6);
}
const room = () => new Promise((done) => { onRoom = done; postMessage({ room: 1 }); });

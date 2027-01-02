// Ce que la carte graphique dessine du lobby : le décor en relief, qui glisse
// quand la vue tourne, et les flammes en volume. Sans WebGL, `lobby.js` affiche
// la même image à plat et les flammes en deux dimensions.
'use strict';

const MESH = [36, 24];
// Part du déplacement que suivent le lointain, le fond de la pièce et ce qui est
// tout près.
const PAN_FAR = 0.35, PAN_BACK = 0.72, PAN_FRONT = 1.3;
const GROUND_VERTEX = 'attribute vec4 a_at;uniform vec4 u_size;varying vec2 v_uv;void main(){v_uv=a_at.zw;gl_Position=vec4(a_at.x*u_size.x-1.,1.-a_at.y*u_size.y,0.,1.);}';
const GROUND_FRAGMENT = 'precision mediump float;varying vec2 v_uv;uniform sampler2D u_image;uniform vec2 u_tint;void main(){vec4 c=texture2D(u_image,v_uv);gl_FragColor=vec4(c.rgb,c.a*u_tint.y)*u_tint.x;}';
const FLAME_VERTEX = 'attribute vec2 a_at;uniform vec4 u_place,u_box;varying vec2 v_at;void main(){v_at=mix(u_box.xy,u_box.zw,a_at);gl_Position=vec4(u_place.xy+v_at*u_place.zw,0.,1.);}';

const stage3d = {
  gl: null, canvas: null, broken: false, textures: new Map(), flames: null, camp: null,
  // Prépare la carte à la première image. Faux : on se passe d'elle.
  ready() {
    if (this.gl && !this.gl.isContextLost()) return true;
    if (this.broken) return false;
    const canvas = document.createElement('canvas'), gl = canvas.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false });
    if (!gl) { this.broken = true; return false; }
    Object.assign(this, { gl, canvas, flames: null, camp: null, textures: new Map() });
    this.ground = this.program(GROUND_VERTEX, GROUND_FRAGMENT, ['u_size', 'u_image', 'u_tint']);
    if (!this.ground) { this.broken = true; this.gl = null; return false; }
    this.mesh = gl.createBuffer(); this.index = gl.createBuffer(); this.corners = gl.createBuffer();
    const [n, m] = MESH, index = [];
    for (let j = 0; j < m; j++) for (let i = 0; i < n; i++) { const a = j * (n + 1) + i, b = a + n + 1; index.push(a, a + 1, b, b, a + 1, b + 1); }
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.index); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(index), gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.corners); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.enableVertexAttribArray(0);
    // Les programmes des flammes et du feu arrivent à part : en attendant, tout est à plat.
    const later = (file, main, names) => fetch(file).then((r) => (r.ok ? r.text() : Promise.reject(r.status))).then((source) => (this.gl === gl ? this.program(FLAME_VERTEX, `precision highp float;\n${source}\nvoid main(){gl_FragColor=${main}();}`, names) : null)).catch((e) => log(file, e));
    later('feu.glsl', 'fire', ['u_place', 'u_box', 'u_time', 'u_force', 'u_bed']).then((p) => { this.camp = p; });
    later('flamme.glsl', 'flame', ['u_place', 'u_box', 'u_tip', 'u_bend', 'u_root', 'u_count', 'u_body', 'u_color', 'u_sky', 'u_fire', 'u_power', 'u_pixel', 'u_floor', 'u_ends', 'u_foot', 'u_cut']).then((p) => { this.flames = p; });
    return true;
  },
  program(vertex, fragment, names) {
    const gl = this.gl, p = gl.createProgram();
    for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
      const s = gl.createShader(kind);
      gl.shaderSource(s, source); gl.compileShader(s); gl.attachShader(p, s);
    }
    gl.bindAttribLocation(p, 0, 'a_at'); gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) return null;
    return { p, ...Object.fromEntries(names.map((n) => [n, gl.getUniformLocation(p, n)])) };
  },
  // `name` désigne l'image d'un usage : une nouvelle prend la place de l'ancienne.
  texture(name, image) {
    const gl = this.gl;
    let t = this.textures.get(name);
    if (!t) { t = { id: gl.createTexture(), image: null }; this.textures.set(name, t); }
    gl.bindTexture(gl.TEXTURE_2D, t.id);
    if (t.image !== image) {
      t.image = image;
      gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
      for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    }
    return t.id;
  },
  size(w, h) {
    const c = this.canvas;
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
    this.gl.viewport(0, 0, w, h);
    this.gl.clearColor(0, 0, 0, 0); this.gl.clear(this.gl.COLOR_BUFFER_BIT);
  },
  // Le décor : des images superposées, chacune avec sa force ; `light` s'ajoute.
  paint(w, h, ratio, view, layers) {
    const gl = this.gl, [n, m] = MESH, at = new Float32Array((n + 1) * (m + 1) * 4), g = view.plan.marge || 1;
    let k = 0;
    for (let j = 0; j <= m; j++) for (let i = 0; i <= n; i++) {
      const [x, y] = view.at((i / n - 0.5) * g + 0.5, (j / m - 0.5) * g + 0.5);
      at[k++] = x; at[k++] = y; at[k++] = i / n; at[k++] = j / m;
    }
    this.size(Math.round(w * ratio), Math.round(h * ratio));
    gl.useProgram(this.ground.p);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.mesh); gl.bufferData(gl.ARRAY_BUFFER, at, gl.DYNAMIC_DRAW); gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.index);
    gl.uniform4f(this.ground.u_size, 2 / w, 2 / h, 0, 0); gl.uniform1i(this.ground.u_image, 0);
    for (const { name, image, force, light } of layers) {
      this.texture(name, image);
      gl.uniform2f(this.ground.u_tint, force, light ? 0 : 1);
      gl.drawElements(gl.TRIANGLES, n * m * 6, gl.UNSIGNED_SHORT, 0);
    }
  },
  // Le feu de camp, dans le coin de l'image : `w` et `h` en pixels, le reste en unités de la scène.
  campfire(w, h, t, force, bed, high, [side, top, low]) {
    const gl = this.gl, f = this.camp;
    this.size(Math.max(this.canvas.width, w), Math.max(this.canvas.height, h));
    gl.viewport(0, this.canvas.height - h, w, h);
    gl.useProgram(f.p);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.corners); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    const up = 2 / (top + low);
    gl.uniform4f(f.u_place, 0, low * up - 1, 1 / side, up); gl.uniform4f(f.u_box, -side, -low, side, top); gl.uniform4f(f.u_bed, ...bed, high);
    gl.uniform1f(f.u_time, t); gl.uniform1f(f.u_force, force);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  },
  // Les flammes, chacune dans sa case ; rend où retrouver chaque case.
  volumes(list, ratio) {
    const gl = this.gl, f = this.flames, cells = [];
    let x = 0, y = 0, row = 0, wide = 0;
    for (const { volume: v } of list) {
      const [l, b, r, t] = v.around, u = v.unit * ratio, w = Math.ceil((r - l) * u) + 2, h = Math.ceil((t - b) * u) + 2;
      if (x && x + w > 2048) { x = 0; y += row; row = 0; }
      cells.push({ x, y, w, h }); x += w; row = Math.max(row, h); wide = Math.max(wide, x);
    }
    const W = Math.max(this.canvas.width, wide), H = Math.max(this.canvas.height, y + row);
    this.size(W, H);
    gl.useProgram(f.p);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.corners); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    list.forEach(({ volume: v, form, color, light, shown }, i) => {
      const c = cells[i], [l, b, r, t] = v.around, sx = 2 / (r - l), sy = 2 / (t - b);
      gl.viewport(c.x, H - c.y - c.h, c.w, c.h);
      gl.uniform4f(f.u_place, -1 - l * sx, -1 - b * sy, sx, sy); gl.uniform4f(f.u_box, l, b, r, t);
      gl.uniform4fv(f.u_tip, v.tips); gl.uniform4fv(f.u_bend, v.bends); gl.uniform4fv(f.u_root, v.roots); gl.uniform1i(f.u_count, v.count);
      gl.uniform4f(f.u_body, v.body[0], v.body[1], v.body[2], 0); gl.uniform3fv(f.u_color, channels(matterBase(color, form.skin.matiere)).map((n) => n / 255)); gl.uniform3fv(f.u_sky, light.sky);
      gl.uniform3f(f.u_fire, light.fx, -light.fy * 0.6, light.behind ? -0.9 : 0.55); gl.uniform4f(f.u_power, light.day, light.warm, light.own, shown);
      const [, , tip, strong, foot, deep] = WARDROBE.teintes[form.skin.matiere - 1] || [], shade = (c, k) => [...channels(c || color).map((n) => n / 255), k || 0];
      gl.uniform4fv(f.u_ends, shade(tip, strong)); gl.uniform4fv(f.u_foot, shade(foot, deep));
      gl.uniform3f(f.u_cut, Math.sin(v.yaw), Math.cos(v.yaw), gemCut(form.skin.matiere));
      gl.uniform1f(f.u_floor, v.floor); gl.uniform1f(f.u_pixel, 1 / (v.unit * ratio));
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    });
    return cells;
  },
};

// Le corps et les mèches d'une flamme en volume, comme `Flame::volume` dans
// `flame.rs`. Le rayon du corps vaut 1, y monte et z vient vers nous.
const FLAME_BODY = 143;
const turned = (gaze) => [(gaze.x || 0) * 0.24, (gaze.y || 0) * 0.16];
function shaken(x, size, { t = 0, shout = 0 }) {
  const u = size / 400 * (1 + 0.38 * shout);
  return [x + (Math.sin(t * 53) + Math.sin(t * 31) * 0.6) * shout * 7 * u, u];
}
function flameVolume(x, y, size, { form, now, gaze, back, spin = 0 }) {
  const [px, u] = shaken(x, size, now), { tips, roof, wide } = flameCurves(form, now).bones, tall = FLAME_BASE - roof, middle = roof + tall * 0.4917, side = form.mirror ? -1 : 1;
  const facing = spin + (back ? Math.PI : 0), yaw = facing + turned(gaze)[0] * Math.max(0, Math.cos(facing)), sin = Math.sin(yaw), cos = Math.cos(yaw), put = (list, i, [a, b, c], w) => list.set([a * cos + c * sin, b, c * cos - a * sin, w], i * 4);
  const count = Math.min(5, tips.length), thick = [0.84, 0.84, 0.6, 0.45, 0.39, 0.35][count], floor = (middle - FLAME_BASE) / FLAME_BODY;
  const v = { tips: new Float32Array(20), bends: new Float32Array(20), roots: new Float32Array(20), count, body: [wide, tall * (count > 1 ? 0.44 : 0.5) / FLAME_BODY, 0.94 * wide], floor: floor + 0.02, yaw, x: px + (FLAME_X - 200) * u, y: y + (middle - FLAME_BASE) * u, unit: FLAME_BODY * u, around: [-1.2, floor - 0.05, 1.2, 1] };
  tips.slice(0, 5).forEach((m, i) => {
    // Une mèche sur deux part un peu en arrière.
    const z = count === 1 ? 0 : i % 2 ? -0.22 : 0.2, a = (m.x - FLAME_X) / FLAME_BODY * side, b = (middle - m.y) / FLAME_BODY, s = Math.sin(m.a * RAD * side), c = Math.cos(m.a * RAD * side);
    const root = [a * 0.66, Math.min(0.3, b * 0.3), z * 0.7], long = Math.hypot(a - root[0], b - root[1]), tip = [a - s * 0.07, b - c * 0.085, z * 1.3], bend = [tip[0] - s * long * 0.42, tip[1] - c * long * 0.42, z];
    put(v.tips, i, tip, 0.085 * m.s); put(v.bends, i, bend, thick * wide * (0.35 + 0.65 * m.s)); put(v.roots, i, root, m.s);
    const far = Math.abs(v.tips[i * 4]) + 0.3;
    v.around = [Math.min(v.around[0], -far), v.around[1], Math.max(v.around[2], far), Math.max(v.around[3], b + 0.2)];
  });
  return v;
}
// La peau d'une flamme au repos, mesurée une fois pour toutes : à chaque hauteur, où elle
// commence et finit, et sa profondeur, devant et derrière. Même surface que `flamme.glsl`.
const HULL = [40, 16];
function hullOf(form) {
  if (form.hull) return form.hull;
  const v = flameVolume(0, 0, 400, { form, now: { pose: POSES.calm }, gaze: {} }), [bx, by, bz] = v.body, [n, m] = HULL;
  const smin = (a, b, k) => { const h = Math.max(k - Math.abs(a - b), 0) / k; return Math.min(a, b) - h * h * k * 0.25; };
  const locks = Array.from({ length: v.count }, (_, i) => {
    const a = v.roots.slice(i * 4, i * 4 + 3), b = v.bends.slice(i * 4, i * 4 + 3), c = v.tips.slice(i * 4, i * 4 + 3), M = b.map((q, j) => q - a[j]), N = c.map((q, j) => q - b[j] - M[j]), l = c.map((q, j) => q - a[j]);
    return { a, M, N, l, ll: l[0] ** 2 + l[1] ** 2 + l[2] ** 2, r0: v.bends[i * 4 + 3], r1: v.tips[i * 4 + 3], s: v.roots[i * 4 + 3] };
  }).filter((l) => l.s >= 0.02);
  const lock = ({ a, M, N, l, ll, r0, r1 }, x, y, z) => {
    const qx = x - a[0], qy = y - a[1], qz = z - a[2];
    let t = clamp((qx * l[0] + qy * l[1] + qz * l[2]) / ll), ex, ey, ez;
    for (let i = 0; i < 4; i++) {
      ex = 2 * M[0] * t + N[0] * t * t - qx; ey = 2 * M[1] * t + N[1] * t * t - qy; ez = 2 * M[2] * t + N[2] * t * t - qz;
      if (i === 3) break;
      const dx = 2 * (M[0] + N[0] * t), dy = 2 * (M[1] + N[1] * t), dz = 2 * (M[2] + N[2] * t);
      t = clamp(t - (ex * dx + ey * dy + ez * dz) / (dx * dx + dy * dy + dz * dz + Math.abs(2 * (ex * N[0] + ey * N[1] + ez * N[2])) + 1e-4));
    }
    const s = 1 - t * t;
    return (Math.hypot(ex, ey, ez) - r1 - (r0 - r1) * s * mixed(s, 1, 0.35)) * 0.8;
  };
  const map = (x, y, z) => {
    const k0 = Math.hypot(x / bx, y / by, z / bz), k1 = Math.hypot(x / bx ** 2, y / by ** 2, z / bz ** 2);
    let d = k0 * (k0 - 1) / Math.max(k1, 1e-3);
    for (const l of locks) d = smin(d, lock(l, x, y, z), 0.24);
    const f = v.floor - y, h = Math.max(0.22 - Math.abs(d - f), 0) / 0.22;
    return Math.max(d, f) + h * h * 0.055;
  };
  // Un rayon, de face ou de dos : la profondeur de la peau, ou rien s'il passe à côté.
  const ray = (x, y, way) => { let z = 1.4; for (let i = 0; i < 28 && z > -1.2; i++) { const d = map(x, y, z * way); if (d < 0.008) return z * way; z -= d; } return null; };
  const low = v.floor + 0.012, high = v.around[3] - 0.16, rows = [];
  for (let j = 0; j <= n; j++) {
    const y = mixed(low, high, j / n), ends = [v.around[0], v.around[2]].map((from) => {
      const step = -Math.sign(from) * 0.08;
      let x = from;
      while (Math.abs(x) <= Math.abs(from) + 0.01 && ray(x, y, 1) === null) x += step;
      if (Math.abs(x) > Math.abs(from) + 0.01) return null;
      let out = x - step;
      for (let i = 0; i < 5; i++) { const half = (x + out) / 2; if (ray(half, y, 1) === null) out = half; else x = half; }
      return x;
    });
    if (ends.includes(null)) { rows.push(rows[j - 1] || { mid: 0, half: 0.01, front: Array(m + 1).fill(0), rear: Array(m + 1).fill(0) }); continue; }
    const mid = (ends[0] + ends[1]) / 2, half = Math.max(0.01, (ends[1] - ends[0]) / 2), at = (way) => Array.from({ length: m + 1 }, (_, i) => ray(mid + half * 0.998 * Math.sin((i / m - 0.5) * Math.PI), y, way) ?? 0), front = at(1), rear = at(-1);
    // Sur les côtés, le devant rejoint le dos : aucun joint ne s'ouvre entre un motif et sa suite.
    for (const i of [0, m]) front[i] = rear[i] = (front[i] + rear[i]) / 2;
    rows.push({ mid, half, front, rear });
  }
  // Son bord du bas, de la hauteur la plus large au pied. Tout en bas, le pied s'arrondit et un
  // rayon passe à côté : il n'y a plus de peau.
  let bare = 0, widest;
  while (bare <= n && rows[bare].half <= 0.01) bare++;
  widest = bare;
  for (let j = bare; j < (n + 1) / 2 - 0.5; j++) if (rows[j].half >= rows[widest].half) widest = j;
  const foot = [];
  for (let j = widest; j >= bare && j <= n; j--) foot.push([rows[j].mid, rows[j].half, mixed(low, high, j / n)]);
  // Un dessin du visage garde sa forme sur les côtés et sous la bouche : la même peau, aux pentes
  // adoucies. Seuls ses bords s'en écartent, et la vue les arrête à ceux de la flamme.
  const { roof } = flameCurves(form, { pose: POSES.calm }).bones, level = clamp(((roof + (FLAME_BASE - roof) * 0.4917 - 292) / FLAME_BODY - low) / (high - low)) * n;
  const soft = rows.map(({ mid, half, front, rear }, j) => {
    const eased = (z, way) => {
      const out = z.map((v) => v * way);
      if (j < level) { const j0 = Math.floor(level), k = level - j0, a = rows[j0][way > 0 ? 'front' : 'rear'], b = rows[Math.min(n, j0 + 1)][way > 0 ? 'front' : 'rear']; out.forEach((v, i) => { out[i] = mixed(mixed(a[i], b[i], k) * way, v, 0.15); }); }
      for (const side of [1, -1]) for (let i = m / 2 + side; i >= 0 && i <= m; i += side) out[i] = Math.max(out[i], out[i - side] - 1.15 * half * Math.abs(Math.sin((i / m - 0.5) * Math.PI) - Math.sin(((i - side) / m - 0.5) * Math.PI)));
      return out.map((v) => v * way);
    };
    return { mid, half, front: eased(front, 1), rear: eased(rear, -1) };
  });
  return (form.hull = { rows, soft, low, high, foot, wide: bx, tall: by });
}
// Des points serrés : une longue ligne droite doit pouvoir suivre une surface ronde.
function dense(points, closed, step = 13) {
  const out = [], n = points.length;
  for (let i = 0; i < n; i++) {
    const a = points[i], b = points[(i + 1) % n];
    out.push(a);
    if (i === n - 1 && !closed) break;
    const cuts = Math.min(30, Math.floor(Math.hypot(b[0] - a[0], b[1] - a[1]) / step));
    for (let k = 1; k <= cuts; k++) { const q = k / (cuts + 1); out.push([mixed(a[0], b[0], q), mixed(a[1], b[1], q)]); }
  }
  return out;
}
// Garde d'une forme ce qui est devant (`rear` : derrière) le milieu de la flamme. Ses points
// ont une profondeur. Un trait coupé peut donner plusieurs morceaux.
function halves(points, stroke, rear) {
  const deep = rear ? (p) => 0.02 - p[2] : (p) => p[2] + 0.02, cut = (a, b) => { const k = deep(a) / (deep(a) - deep(b)); return [mixed(a[0], b[0], k), mixed(a[1], b[1], k), 0]; };
  if (points.every((p) => deep(p) < 0.045)) return [];
  if (points.every((p) => deep(p) >= 0)) return [points];
  const out = [];
  if (stroke) {
    let run = null;
    points.forEach((p, i) => {
      const before = points[i - 1], on = deep(p) >= 0;
      if (before && on !== deep(before) >= 0) { const x = cut(before, p); if (on) run = [x]; else { run.push(x); out.push(run); run = null; } }
      if (on) (run ||= []).push(p);
    });
    if (run) out.push(run);
    return out;
  }
  points.forEach((p, i) => {
    const before = points[(i || points.length) - 1];
    if (deep(p) >= 0 !== deep(before) >= 0) out.push(cut(before, p));
    if (deep(p) >= 0) out.push(p);
  });
  return [out];
}
// Ce que s'efface une forme vue par la tranche, au bord de la flamme : il n'en resterait qu'un filet.
const fading = (shown) => 1 - clamp((shown - 0.012) / 0.05);
// `from`, ses points avant de tourner. Large à l'origine, et vue par la tranche : elle s'efface.
function thinned(shape, from) {
  const across = (all) => { const xs = all.map((p) => p[0]); return Math.max(...xs) - Math.min(...xs); }, own = across(from);
  return own > 14 ? Object.assign(shape, { faded: 1 - clamp((across(shape) / own - 0.05) / 0.11) }) : shape;
}
// La peau, vue d'un angle : pose dessus une forme du dessin, qui en suit tous les creux et
// s'arrête à son bord. `middle`, `wide`, `tall` : le corps à cet instant.
function skinOn(form, middle, wide, tall) {
  const hull = hullOf(form), { rows, soft, low, high, foot } = hull, [n, m] = HULL, kx = wide / hull.wide, ky = tall / hull.tall, seen = new Map();
  const edges = (c, s) => {
    const id = c + ',' + s;
    if (!seen.has(id)) seen.set(id, rows.map(({ mid, half, front, rear }) => {
      let a = 9, b = -9;
      for (let i = 0; i <= m; i++) { const x = (mid + half * Math.sin((i / m - 0.5) * Math.PI)) * c; for (const z of [front[i], rear[i]]) { a = Math.min(a, x + z * s); b = Math.max(b, x + z * s); } }
      return [a, b];
    }));
    return seen.get(id);
  };
  // Profondeur en un point, et sa pente ; `from` : 1 devant, -1 derrière, vu de dos. `rows` : la vraie
  // peau, ou l'adoucie.
  const probe = (a, b, from, rows = soft) => {
    const Y = (middle - b) / FLAME_BODY / ky, r = clamp((Y - low) / (high - low), 0, 0.99999) * n, j = Math.floor(r), k = r - j, A = rows[j], B = rows[j + 1];
    const mid = mixed(A.mid, B.mid, k) * from, half = mixed(A.half, B.half, k), e = clamp(((a - FLAME_X) / FLAME_BODY / kx - mid) / half, -1, 1), g = (Math.asin(e) / Math.PI + 0.5) * m, i = Math.min(m - 1, Math.floor(g)), q = g - i;
    const z = (row, col) => (from > 0 ? row.front[col] : -row.rear[m - col]), at = (col) => mixed(z(A, col), z(B, col), k), z0 = at(i), z1 = at(i + 1);
    return { e, x: mid + half * e, z: mixed(z0, z1, q), slide: Math.max(0, 1 - e * e) ** 0.5 * half * Math.PI / m, sink: z1 - z0, j, k };
  };
  const depth = (a, b, real = rows) => probe(a, b, 1, real).z * kx, face = (a, b) => depth(a, b, soft);
  // Le pied est plus rond que le dessin : ce qui en dépasse vers le bas va au plus près sur son
  // bord, au lieu de se pincer vers le milieu.
  const footed = ([a, b], from) => {
    const X = (a - FLAME_X) / FLAME_BODY / kx, Y = (middle - b) / FLAME_BODY / ky;
    if (!foot.length || Y >= foot[0][2]) return [a, b];
    const last = foot[foot.length - 1], side = X < foot[0][0] * from ? -1 : 1, edge = (f) => [f[0] * from + side * f[1], f[2]];
    for (let i = 1; i < foot.length; i++) { const [ax, ay] = edge(foot[i - 1]), [bx, by] = edge(foot[i]); if (Y >= by && Y <= ay && (mixed(bx, ax, (Y - by) / (ay - by)) - X) * side >= 0) return [a, b]; }
    // Le dessous est plat, puis le bord remonte.
    let best = [last[0] * from, last[2]], far = Infinity;
    const near = (p, q) => { const dx = q[0] - p[0], dy = q[1] - p[1], k = clamp(((X - p[0]) * dx + (Y - p[1]) * dy) / Math.max(1e-9, dx * dx + dy * dy)), on = [p[0] + dx * k, p[1] + dy * k], d = (on[0] - X) ** 2 + (on[1] - Y) ** 2; if (d < far) { best = on; far = d; } };
    near(best, edge(last));
    for (let i = 1; i < foot.length; i++) near(edge(foot[i - 1]), edge(foot[i]));
    return [FLAME_X + best[0] * kx * FLAME_BODY, middle - best[1] * ky * FLAME_BODY];
  };
  // La hauteur du dessin où la flamme touche le sol.
  const ground = foot.length ? middle - foot[foot.length - 1][2] * ky * FLAME_BODY : Infinity;
  // Un trait s'arrête au bord ; un aplat le longe.
  const lay = (points, turn, from, width, closed, real = soft) => {
    const c = Math.cos(turn), s = Math.sin(turn), sides = edges(c * from, s * from), thin = width / 2 / FLAME_BODY / kx, put = [];
    let shown = 0;
    for (const at of dense(width && closed ? [...points, points[0]] : points, !width)) {
      const [a, b] = footed(at, from);
      const p = probe(a, b, from, real), on = p.slide * c + p.sink * s > 1e-3, west = mixed(sides[p.j][0], sides[p.j + 1][0], p.k), east = mixed(sides[p.j][1], sides[p.j + 1][1], p.k), slim = Math.min(thin, Math.max(0, east - west) / 2), left = west + slim, right = east - slim;
      const x = on ? clamp(p.x * c + p.z * s, left, right) : (Math.abs(s) < 0.06 && c > 0 ? p.e >= 0 : s >= 0) ? right : left;
      const inner = on ? Math.min(x - left, right - x) : 0;
      shown = Math.max(shown, inner);
      put.push([FLAME_X + x * kx * FLAME_BODY, b, on, inner]);
    }
    if (!width) return shown > 0.012 ? [Object.assign(put, { faded: fading(shown) })] : []; // Pas de filet au bord.
    const runs = [];
    put.forEach((p, i) => { if (!p[2]) return; if (!i || !put[i - 1][2]) runs.push([]); runs[runs.length - 1].push(p); });
    return runs.filter((r) => r.length > 1 && r.some((p) => p[3] > 0.02)).map((r) => Object.assign(r, { open: true, faded: fading(Math.max(...r.map((p) => p[3]))) }));
  };
  // Un petit motif garde sa forme : il suit la peau par `heart`, à peine tassé sur les côtés.
  const pin = (points, heart, turn, from) => {
    const c = Math.cos(turn), s = Math.sin(turn), own = footed(heart, from), p = probe(own[0], own[1], from, rows), sides = edges(c * from, s * from), face = (p.slide * c + p.sink * s) / Math.max(1e-6, Math.hypot(p.slide, p.sink));
    if (face <= 0.12) return [];
    const held = ([a, b]) => { const { j, k } = probe(FLAME_X, b, from, rows), at = (i) => FLAME_X + mixed(sides[j][i], sides[j + 1][i], k) * kx * FLAME_BODY; return [clamp(a, at(0), at(1)), b]; };
    const X = FLAME_X + (p.x * c + p.z * s) * kx * FLAME_BODY, core = held([X, Math.min(ground, own[1])]);
    return [points.map(([a, b]) => {
      const q = [X + (a - heart[0]) * Math.min(1, face * 1.25), Math.min(ground, b + own[1] - heart[1])], part = (k) => [mixed(core[0], q[0], k), mixed(core[1], q[1], k)], inside = (r) => held(r)[0] === r[0];
      if (inside(q)) return q;
      // Passé le bord, il se resserre vers son milieu au lieu de s'étaler le long.
      let on = 0, off = 1;
      for (let i = 0; i < 7; i++) { const k = (on + off) / 2; if (inside(part(k))) on = k; else off = k; }
      return held(part(on));
    })];
  };
  return { lay, pin, ground, depth, face, rows, kx };
}
// La profondeur d'une barbe : elle suit la joue, puis pend devant. `x` : `a`, en rayons de flamme.
const beardDepth = (skin, middle, wide) => (x, b, a) => {
  const down = clamp((b - middle - 20) / 60), hang = clamp((b - 345) / 50), round = 0.95 * wide * Math.sqrt(Math.max(0, 1 - (x / wide / 1.02) ** 2));
  return mixed(skin.depth(a, b) + 0.015, mixed(round, 0.55 * wide + round * 0.42, hang), down * down * (3 - 2 * down));
};
// Où va une forme quand la tête tourne : rien si elle est passée de l'autre côté, deux
// fois si un motif est peint devant et derrière. `how` : 'peau', une matière ; 'ball', posé
// sur le visage ; 'verre', des lunettes, un peu devant lui ; 'beard', une barbe : elle suit la
// joue, puis pend devant ; 'lips', une bouche au milieu de cette barbe ;
// 'rigid', un chapeau ; 'neck', au cou ; 'suit', un costume, sous la tête ; 'back', dans le dos ; 'tool', dans sa main ; 'other', dans l'autre ;
// rien, au sol. `side` : 1, devant seulement ; -1, dans le dos seulement ; 2, devant,
// mais dessiné vu de dos ; 3, sous le menton : la flamme le cache, pas le tour.
// `rear` : on peint ce qui passe derrière la flamme.
function turnHead(gaze, form, now, back, spin = 0, rear = false) {
  const { roof, wide } = flameCurves(form, now).bones, tall = FLAME_BASE - roof, middle = roof + tall * 0.4917, count = form.locks.length;
  const facing = spin + (back ? Math.PI : 0), cos = Math.cos(facing), sin = Math.sin(facing), [look, pitch] = turned(gaze).map((v) => v * Math.max(0, cos)), R = 150;
  const skin = skinOn(form, middle, wide, tall * (count > 1 ? 0.44 : 0.5) / FLAME_BODY), yaw = facing + look, C = Math.cos(yaw), S = Math.sin(yaw);
  // Un point du dessin, à la profondeur `deep`, tourné de `q`. Passé de l'autre côté, il
  // s'arrête au bord par où il est sorti, et un trait se coupe. Il faut en voir au moins `least`.
  const around = (points, turn, deep, { width, closed }, least = 0) => {
    let seen = false;
    const q = turn - TAU * Math.round(turn / TAU), c = Math.cos(q), s = Math.sin(q), out = dense(width && closed ? [...points, points[0]] : points, !width).map(([a, b]) => {
      const X = (a - 200) / R, Z = Math.sqrt(Math.max(0, deep(X)));
      let x = X * c + Z * s; const z = Z * c - X * s;
      if (z > least) seen = true;
      if (z < 0 && !width) x = Math.hypot(X, Z) * Math.sign(q + Math.atan2(X, Z));
      return [200 + x * R, b, z];
    });
    if (!seen) return [];
    return width ? halves(out, true, false).map((p) => Object.assign(p, { open: true })) : [thinned(out, points)];
  };
  const hat = (X) => 0.42 - X * X, neck = (X) => 0.74 - X * X, chest = (X) => 0.5 - X * X;
  const nod = ([a, b]) => { const X = (a - 200) / R, Y = (b - middle) / R; return [200 + (X * Math.cos(look) + 0.35 * Math.sin(look)) * R, middle + (Y * Math.cos(pitch) + (0.35 * Math.cos(look) - X * Math.sin(look)) * Math.sin(pitch)) * R]; };
  // Le visage se penche un peu, sans quitter la peau.
  const leans = (points) => (pitch ? points.map(([a, b]) => { const X = (a - 200) / R, Y = (b - middle) / R; return [a, middle + (Y * Math.cos(pitch) + Math.sqrt(Math.max(0.05, 1 - X * X - Y * Y)) * Math.sin(pitch)) * R]; }) : points);
  // Des points qui ont leur propre profondeur, en rayons de flamme, puis ce qu'on en voit.
  const spun = (points, deep, part, c, s, more = () => 0) => halves(dense(part.width && part.closed ? [...points, points[0]] : points, !part.width).map(([a, b]) => { const x = (a - FLAME_X) / FLAME_BODY, z = deep(x, b, a); return [FLAME_X + (x * c + z * s) * FLAME_BODY + more(a, b), b, z * c - x * s]; }), part.width > 0, rear).map((p) => (part.width ? Object.assign(p, { open: true }) : p));
  // Une monture : presque plate devant, puis ses branches filent le long de la tête. Un
  // verre (`flat`) reste plat, même large.
  const glass = (x, flat) => { const far = Math.abs(x); return far < 0.84 || flat ? 0.05 + 0.93 * wide * Math.sqrt(Math.max(0, 1 - (0.78 * x) ** 2)) : mixed(0.05 + 0.93 * wide * 0.755, 0, clamp((far - 0.84) / 0.13)); };
  const beard = beardDepth(skin, middle, wide);
  // Le pied de la flamme est plus haut en volume qu'à plat : une barbe remonte avec lui.
  const rise = Math.max(0, FLAME_BASE - skin.ground), raised = ([a, b, ...more]) => [a, b - rise * clamp((b - 300) / 40), ...more];
  return (points, how = 'ball', side = 1, part = {}) => {
    const { axe, motif } = part, kind = axe ? axe[0] : -1;
    if (how === 'beard') points = points.map(raised);
    if (!how) return [points];
    if (how === 'tool') return [handTurn(points, cos, sin)];
    if (how === 'other') return [otherTurn(points, cos, sin)];
    if (how === 'peau' && motif) return [...skin.pin(points, motif, yaw, 1), ...skin.pin(points, motif, yaw + Math.PI, -1)];
    if (how === 'peau') return [...skin.lay(points, yaw, 1, part.width, part.closed, skin.rows), ...skin.lay(points, yaw + Math.PI, -1, part.width, part.closed, skin.rows)];
    if (kind === 0) {
      // Un objet à part entière, tenu par un point : il tourne autour de la flamme sans s'aplatir.
      const at = (part.twin ? -1 : 1) * axe[1], [c, s] = how === 'rigid' ? [cos, sin] : [C, S], z = axe[2] * c - at * s;
      if (!axe[4] && rear !== z < 0) return [];
      const x = at * c + axe[2] * s, thin = flip(c, axe[3]), shape = points.map(([a, b]) => [200 + (x * R) + (a - 200 - at * R) * thin, b + (z - axe[2]) * (axe[5] || 0)]);
      return [how === 'rigid' ? shape.map(nod) : shape];
    }
    if ((kind === 5 || how === 'ball') && motif) {
      // Un petit motif du visage se penche avec lui, sans se déformer.
      const [heart] = leans([motif]), down = heart[1] - motif[1];
      return skin.pin(points.map(([a, b]) => [a, b + down]), heart, side < 0 ? yaw + Math.PI : yaw, side < 0 ? -1 : 1);
    }
    if (kind === 5 || how === 'ball') return skin.lay(kind === 5 ? points : leans(points), side < 0 ? yaw + Math.PI : yaw, side < 0 ? -1 : 1, part.width, part.closed);
    if (how === 'verre' && motif) {
      // Un éclat ou une aile, à côté de la monture : d'un bloc.
      const [[a0]] = leans([motif]), x = (a0 - FLAME_X) / FLAME_BODY, z = glass(x, part.lens);
      if (rear !== z * C < x * S) return [];
      const thin = Math.hypot(C, 0.8 * S * clamp((Math.abs(x) - 0.7) / 0.27));
      return [leans(points).map(([a, b]) => [FLAME_X + (x * C + z * S) * FLAME_BODY + (a - a0) * thin, b])];
    }
    if (how === 'verre') return spun(leans(points), (x) => glass(x, part.lens), part, C, S);
    if (how === 'lips') return spun(leans(points), beard, part, C, S);
    if (how === 'beard') {
      // Une mèche étroite est ronde : de profil, elle garde de l'épaisseur.
      const { span: [from, to] } = part, own = (from + to) / 2, round = 0.7 * (1 - clamp((to - from - 60) / 90)), thick = Math.sqrt(C * C + (round * S) ** 2) * (C < 0 ? -1 : 1) - C;
      return spun(points, beard, part, C, S, (a, b) => (a - own) * thick * clamp((b - 330) / 20));
    }
    // Une aile part en arrière, une cape tombe autour du corps : de profil, on les voit encore.
    if (kind === 1) return [thinned(points.map(([a, b]) => {
      const X = (a - 200) / R, way = Math.sign(X), far = axe[3] === 1 ? 0.45 + Math.abs(X) * 0.91 : Math.abs(X), own = X - (axe[3] === 2 ? 0.42 * way * Math.min(1, 1.2 * Math.abs(sin)) : 0);
      // Une queue est ronde : elle garde de l'épaisseur.
      if (!axe[3] && X) { const thin = cos - axe[2] * way * sin; return [200 + (X * Math.max(0.24, Math.abs(thin)) * (thin < 0 ? -1 : 1) - axe[1] * sin) * R, b]; }
      return [200 + (own * cos - (axe[1] + axe[2] * far) * sin) * R, b];
    }), points)];
    if (kind === 2) return [points.map(([a, b]) => { const X = (a - 200) / R; return [200 + (X * cos - (0.3 + Math.sqrt(Math.max(0.02, 1.05 - X * X * 0.55))) * sin * 0.8) * R, b]; })];
    if (how === 'back') return [points.map(([a, b]) => [200 + (a - 200) * Math.max(0.34, Math.abs(cos)) - 93 * sin, b])];
    if (side === 3) return [points.map(([a, b]) => [200 + (a - 200) * cos + 38 * sin, b])];
    const from = side < 0 ? facing + Math.PI : facing;
    if (how === 'suit') return !side || !spin ? [points] : around(points, from, chest, part);
    if (how === 'neck') return !side || !spin ? [points] : around(points, from, neck, part);
    // Un chapeau est rond : de profil, il est à peine plus étroit. Ce qui penche d'un côté
    // passe de l'autre, sans se retourner d'un coup : `axe` dit où est son milieu, à chaque hauteur.
    if (side) return (spin ? around(points, from, hat, part, 0.12) : [points]).map((shape) => Object.assign(shape.map(nod), { open: shape.open, faded: shape.faded }));
    const slim = 0.95 + 0.05 * Math.abs(cos), centre = part.centre;
    return [points.map(([a, b]) => { const m = centre ? centre(b) : 0; return nod([200 + (a - 200 - m) * slim + m * cos, b]); })];
  };
}
// Ce qui passe derrière une flamme en volume : cornes, oreilles, dos d'une couronne.
function paintBehind(g, x, y, size, { form, now, mood, color, gaze = {}, back, spin, light }) {
  const parts = skinParts(form, 'behind', mood, gaze, now, back, spin, true), open = clamp((now.life - 0.5) * 2.6);
  if (!parts.length || open <= 0.02) return;
  const [px, u] = shaken(x, size, now);
  g.save();
  g.translate(px, y); g.scale(u, u); g.translate(0, 270 - FLAME_BASE); g.scale(open, open); g.translate(-200, -270);
  paintParts(g, parts, { color, light, now, form, mood }, open, turnHead(gaze, form, now, back, spin, true));
  g.restore();
}
// Ce qui va par-dessus : les flammèches, et le visage tourné avec la tête.
function paintOver(g, x, y, size, { form, now, mood, color, gaze = {}, back, spin, light }) {
  const [px, u] = shaken(x, size, now), curves = flameCurves(form, now), open = clamp((now.life - 0.5) * 2.6);
  g.save();
  g.translate(px, y); g.scale(u, u); g.translate(-200, -FLAME_BASE);
  if (curves.length > 1) { g.globalAlpha = clamp(now.life * 9); g.fillStyle = blend(color, '#ffe0a0', 0.35); g.fill(new Path2D(curvesPath(curves.slice(1)))); }
  if (open > 0.02) {
    const on = turnHead(gaze, form, now, back, spin), parts = (when) => paintParts(g, skinParts(form, when, mood, gaze, now, back, spin, true), { color, light, now, form, mood }, open, on);
    g.translate(200, 270); g.scale(open, open); g.translate(-200, -270);
    parts('under');
    g.lineCap = g.lineJoin = 'round';
    for (const { tint, width, points, hold } of back && !spin ? [] : flameFace(form, mood, gaze, now, true)) for (const at of on(points, hold || 'ball', 1, { width })) {
      const [ink, alpha] = tint === 'skin' ? [skinInk(points, color, form, light, now), 1] : tintOf(tint);
      g.globalAlpha = open * alpha * (1 - (at.faded || 0)); g.beginPath(); at.forEach(([a, b], i) => (i ? g.lineTo(a, b) : g.moveTo(a, b)));
      if (width) { g.strokeStyle = ink; g.lineWidth = width; g.stroke(); continue; }
      g.closePath(); g.fillStyle = ink; g.fill();
      if (tint !== 'ink' || points.length !== 28) continue;
      // Un œil est une bille : la lumière s'y reflète.
      const xs = at.map((p) => p[0]), ys = at.map((p) => p[1]), top = Math.min(...ys), h = Math.max(...ys) - top;
      if (h < 14 || Math.max(...xs) - Math.min(...xs) < h * 0.5) continue;
      g.fillStyle = '#8c93a6'; g.beginPath(); g.ellipse((Math.min(...xs) + Math.max(...xs)) / 2 - h * 0.2, top + h * 0.17, h * 0.14, h * 0.075, -0.4, 0, TAU); g.fill();
    }
    parts('over');
    paintSnores(g, now, open);
  }
  g.restore();
}

// Une flamme seule, tournée de `f.back` et `f.spin` : en volume si la carte graphique le
// veut, sinon à plat. Une lumière blanche, de face : sa couleur reste celle qu'on lui
// connaît. Très grande, la carte la calcule un peu moins fin.
const LONE_LIGHT = { sky: [1, 1, 1], day: 1, fx: 0, fy: 0, behind: false, warm: 0, own: 0.35 };
const solidReady = () => S.settings.solid !== false && stage3d.ready() && !!stage3d.flames;
function paintLone(g, x, y, size, f, dots) {
  if (!solidReady()) { paintFlame(g, x, y, size, f); return; }
  const sharp = Math.min(dots, 606 / size), v = flameVolume(x, y, size, f), [c] = stage3d.volumes([{ ...f, volume: v, light: LONE_LIGHT, shown: 1 }], sharp);
  paintBehind(g, x, y, size, f);
  g.drawImage(stage3d.canvas, c.x, c.y, c.w, c.h, v.x + v.around[0] * v.unit, v.y - v.around[3] * v.unit, c.w / sharp, c.h / sharp);
  paintOver(g, x, y, size, f);
}
// Le tour d'une flamme, en radians : où elle en est (`at`), et où elle va (`goal`). Zéro : de face.
const turnHalf = (turn, way = 1) => { turn.goal = (Math.round(turn.goal / Math.PI) + way) * Math.PI; };
// De face ou de dos, par le plus court chemin.
const turnTo = (turn, back) => { turn.goal = (Math.round((turn.goal / Math.PI - back) / 2) * 2 + +back) * Math.PI; };
function turnStep(turn, secs) {
  turn.at += (turn.goal - turn.at) * (1 - Math.exp(-7 * Math.min(0.05, secs)));
  if (still() || Math.abs(turn.goal - turn.at) < 0.004) turn.at = turn.goal;
}
// Glisser `canvas` fait tourner sa flamme, et elle reste où on la lâche. Quelques pixels
// de travers restent un clic, qui la retourne. `radius()` : son rayon à l'écran.
function turnByHand(canvas, turn, radius) {
  let held = null, dragged = false;
  canvas.classList.add('turns');
  canvas.onpointerdown = (e) => { if (e.button || held) return; held = { id: e.pointerId, from: e.clientX, x: e.clientX }; dragged = false; canvas.setPointerCapture(e.pointerId); };
  canvas.onpointermove = (e) => {
    if (!held || e.pointerId !== held.id) return;
    if (!dragged && Math.abs(e.clientX - held.from) < 5) return;
    dragged = true; canvas.classList.add('held');
    turn.goal = turn.at += (e.clientX - held.x) / radius(); held.x = e.clientX;
  };
  canvas.onpointerup = canvas.onpointercancel = (e) => { if (held && e.pointerId === held.id) { held = null; canvas.classList.remove('held'); } };
  canvas.onclick = () => { if (!dragged) turnHalf(turn); };
}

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
    later('feu.glsl', 'fire', ['u_place', 'u_box', 'u_time', 'u_force']).then((p) => { this.camp = p; });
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
  // Le feu de camp, dans le coin de l'image : `w` et `h` en pixels.
  campfire(w, h, t, force) {
    const gl = this.gl, f = this.camp;
    this.size(Math.max(this.canvas.width, w), Math.max(this.canvas.height, h));
    gl.viewport(0, this.canvas.height - h, w, h);
    gl.useProgram(f.p);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.corners); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.uniform4f(f.u_place, 0, -1, 1, 2); gl.uniform4f(f.u_box, -1, 0, 1, 1);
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
      gl.uniform3f(f.u_cut, Math.sin(v.yaw), Math.cos(v.yaw), gemCut(form.skin.matiere) ? 1 : 0);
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
// Où va une forme quand la tête tourne : rien si elle est passée de l'autre côté, deux
// fois si un motif est peint devant et derrière. `how` : 'ball', posé sur le visage ;
// 'beard', une barbe : son milieu suit le regard, ses bords restent sur ceux du corps ;
// 'rigid', un chapeau ; 'neck', au cou ; 'suit', un costume, sous la tête ; 'back', dans le dos ; 'tool', dans sa main ; 'other', dans l'autre ;
// rien, au sol. `side` : 1, devant seulement ; -1, dans le dos seulement ; 2, devant,
// mais dessiné vu de dos ; 3, sous le menton : la flamme le cache, pas le tour.
function turnHead(gaze, middle, back, spin = 0) {
  const facing = spin + (back ? Math.PI : 0), cos = Math.cos(facing), sin = Math.sin(facing), [yaw, pitch] = turned(gaze).map((v) => v * Math.max(0, cos)), R = 150;
  // Un point du dessin, à la profondeur `deep`, tourné de `q`. Passé de l'autre côté, il
  // s'arrête au bord par où il est sorti. Il faut en voir au moins `least`.
  const around = (points, turn, deep, tilt = 0, least = 0, look = 0) => {
    let seen = false;
    const out = points.map(([a, b, near = 1]) => {
      const X = (a - 200) / R, Y = (b - middle) / R, Z = Math.sqrt(Math.max(0.05, deep(X, Y)));
      const own = turn + look * near, q = own - TAU * Math.round(own / TAU), c = Math.cos(q), s = Math.sin(q);
      let x = X * c + Z * s, z = Z * c - X * s;
      if (z > least) seen = true;
      if (z < 0) { x = Math.hypot(X, Z) * Math.sign(q + Math.atan2(X, Z)); z = 0; }
      return [200 + x * R, middle + (Y * Math.cos(tilt) + z * Math.sin(tilt)) * R];
    });
    return seen ? [out] : [];
  };
  const ball = (X, Y) => 1 - X * X - Y * Y, hat = (X) => 0.3 - X * X, neck = (X) => 0.8 - X * X, chest = (X) => 0.5 - X * X;
  const nod = ([a, b]) => { const X = (a - 200) / R, Y = (b - middle) / R; return [200 + (X * Math.cos(yaw) + 0.35 * Math.sin(yaw)) * R, middle + (Y * Math.cos(pitch) + (0.35 * Math.cos(yaw) - X * Math.sin(yaw)) * Math.sin(pitch)) * R]; };
  const flat = (points, wide, by = 0) => points.map(([a, b]) => [200 + (a - 200) * wide + by, b]);
  return (points, how = 'ball', side = 1) => {
    if (!how) return [points];
    if (how === 'tool') return [handTurn(points, cos, sin)];
    if (how === 'other') return [otherTurn(points, cos, sin)];
    // Une cravate reste droite, sous l'avant du menton.
    if (side === 3 && how === 'neck') return [flat(points, Math.max(0.2, Math.abs(cos)) * (cos < 0 ? -1 : 1), 38 * sin)];
    if (side === 3) return [points.map(([a, b]) => [200 + (a - 200) * cos + Math.sqrt(Math.max(0.05, ball((a - 200) / R, (b - middle) / R))) * R * sin, b])];
    // Une cape ou des ailes gardent leur épaisseur de profil, du côté du dos.
    if (how === 'back') return [flat(points, Math.max(0.34, Math.abs(cos)), -93 * sin)];
    const from = side < 0 ? facing + Math.PI : facing;
    if (how === 'suit') return !side || !spin ? [points] : around(points, from, chest);
    if (how === 'neck') return !side || !spin ? [points] : around(points, from, neck);
    // Un chapeau est rond : de profil, il est à peine plus étroit. De dos, c'est son reflet.
    if (how === 'rigid') return (side === 2 ? [points.map(([a, b]) => [200 - (a - 200) * cos + 82 * sin, b])] : side ? (spin ? around(points, from, hat, 0, 0.15) : [points]) : [flat(points, (0.75 + 0.25 * Math.abs(cos)) * (cos < 0 ? -1 : 1))]).map((shape) => shape.map(nod));
    if (how === 'beard') return around(points, from, ball, pitch, 0, yaw);
    if (side) return around(points, from + yaw, ball, pitch);
    if (!spin) return back ? [points] : around(points, yaw, ball, pitch);
    return [...around(points, facing + yaw, ball, pitch), ...around(points, facing + Math.PI, ball)];
  };
}
// Ce qui passe derrière une flamme en volume : cornes, oreilles, dos d'une couronne.
function paintBehind(g, x, y, size, { form, now, mood, color, gaze = {}, back, spin, light }) {
  const parts = skinParts(form, 'behind', mood, gaze, now, back, spin, true), open = clamp((now.life - 0.5) * 2.6);
  if (!parts.length || open <= 0.02) return;
  const [px, u] = shaken(x, size, now), { roof } = flameCurves(form, now).bones;
  g.save();
  g.translate(px, y); g.scale(u, u); g.translate(0, 270 - FLAME_BASE); g.scale(open, open); g.translate(-200, -270);
  paintParts(g, parts, { color, light, now, form, mood }, open, turnHead(gaze, roof + (FLAME_BASE - roof) * 0.4917, back, spin));
  g.restore();
}
// Ce qui va par-dessus : les flammèches, et le visage tourné avec la tête.
function paintOver(g, x, y, size, { form, now, mood, color, gaze = {}, back, spin, light }) {
  const [px, u] = shaken(x, size, now), curves = flameCurves(form, now), { roof } = curves.bones, middle = roof + (FLAME_BASE - roof) * 0.4917, open = clamp((now.life - 0.5) * 2.6);
  g.save();
  g.translate(px, y); g.scale(u, u); g.translate(-200, -FLAME_BASE);
  if (curves.length > 1) { g.globalAlpha = clamp(now.life * 9); g.fillStyle = blend(color, '#ffe0a0', 0.35); g.fill(new Path2D(curvesPath(curves.slice(1)))); }
  if (open > 0.02) {
    const on = turnHead(gaze, middle, back, spin), parts = (when) => paintParts(g, skinParts(form, when, mood, gaze, now, back, spin, true), { color, light, now, form, mood }, open, on);
    g.translate(200, 270); g.scale(open, open); g.translate(-200, -270);
    parts('under');
    g.lineCap = g.lineJoin = 'round';
    for (const { tint, width, points } of back && !spin ? [] : flameFace(form, mood, gaze, now)) {
      const [ink, alpha] = tintOf(tint), [at] = on(points);
      if (!at) continue;
      g.globalAlpha = open * alpha; g.beginPath(); at.forEach(([a, b], i) => (i ? g.lineTo(a, b) : g.moveTo(a, b)));
      if (width) { g.strokeStyle = ink; g.lineWidth = width; g.stroke(); continue; }
      g.closePath(); g.fillStyle = ink; g.fill();
      if (tint !== 'ink' || at.length !== 28) continue;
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

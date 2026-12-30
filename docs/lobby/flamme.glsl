// Une flamme en volume : un corps rond et des mèches courbes, fondus ensemble.
// Repère : le rayon du corps vaut 1, y monte, z vient vers nous.
uniform vec4 u_tip[5];    // bout de la mèche, et son rayon
uniform vec4 u_bend[5];   // point qui la courbe, et son rayon au pied
uniform vec4 u_root[5];   // pied de la mèche
uniform int u_count;
uniform vec4 u_body;      // demi-axes x, y, z, et hauteur du centre
uniform vec3 u_color, u_sky, u_fire; // u_fire : vers le feu
uniform vec4 u_power;     // jour, chaleur du feu, lumière propre, opacité
uniform vec4 u_ends, u_foot; // matière : couleur des pointes, puis du pied, et leur force
uniform vec3 u_cut;       // pierre taillée : sinus et cosinus de son tour, et 1 si elle l'est
uniform float u_pixel, u_floor;
varying vec2 v_at;

float smin(float a, float b, float k) { float h = max(k - abs(a - b), 0.0) / k; return min(a, b) - h * h * k * 0.25; }
// Distance à une mèche : une courbe du second degré qui s'affine.
float lock(vec3 p, vec3 a, vec3 b, vec3 c, float r0, float r1) {
  vec3 m = b - a, n = c - b - m, q = p - a, l = c - a;
  float t = clamp(dot(q, l) / dot(l, l), 0.0, 1.0);
  // Le point le plus proche de la courbe, en trois corrections.
  for (int i = 0; i < 3; i++) {
    vec3 e = m * (2.0 * t) + n * (t * t) - q, d = 2.0 * (m + n * t);
    t = clamp(t - dot(e, d) / (dot(d, d) + abs(dot(e, 2.0 * n)) + 1e-4), 0.0, 1.0);
  }
  // Charnue au pied, sans rupture avec le corps, effilée au bout.
  float s = 1.0 - t * t;
  return (length(m * (2.0 * t) + n * (t * t) - q) - r1 - (r0 - r1) * s * mix(s, 1.0, 0.35)) * 0.80;
}
float map(vec3 p) {
  vec3 q = p - vec3(0.0, u_body.w, 0.0), r = u_body.xyz;
  float k0 = length(q / r), k1 = length(q / (r * r)), d = k0 * (k0 - 1.0) / max(k1, 1e-3);
  for (int i = 0; i < 5; i++) {
    if (i >= u_count) break;
    if (u_root[i].w < 0.02) continue;
    d = smin(d, lock(p, u_root[i].xyz, u_bend[i].xyz, u_tip[i].xyz, u_bend[i].w, u_tip[i].w), 0.24);
  }
  // Le dessous s'aplatit sur le coussin.
  float f = u_floor - p.y, h = max(0.22 - abs(d - f), 0.0) / 0.22;
  return max(d, f) + h * h * 0.055;
}
float grain(vec2 c) { return fract(sin(dot(c, vec2(127.1, 311.7))) * 43758.5453); }
const float AROUND = 11.0, ROWS = 2.1;
// Un sommet des facettes : une trame de triangles autour de la flamme, dérangée pour
// qu'aucune facette ne ressemble à une autre. Il fait le tour sans couture.
vec2 corner(vec2 c) {
  vec2 id = vec2(mod(c.x, AROUND), c.y);
  return vec2(c.x + c.y * 0.5, c.y) + (vec2(grain(id), grain(id + 5.3)) - 0.5) * vec2(0.62, 0.66);
}
float across(vec2 a, vec2 b) { return a.x * b.y - a.y * b.x; }
// À quelle distance ce point est-il du bord de ce triangle ? Négative : dehors.
float within(vec2 p, vec2 a, vec2 b, vec2 c) {
  return min(across(b - a, p - a) / length(b - a), min(across(c - b, p - b) / length(c - b), across(a - c, p - c) / length(a - c)));
}
// Une pierre taillée : des facettes tout autour du corps et des mèches. Rend la normale de
// celle-ci et son éclat ; `edge` : la distance à son arête.
vec4 facet(vec3 p, vec3 n, out float edge) {
  // Les facettes tournent avec la flamme.
  vec2 q = vec2(p.x * u_cut.y - p.z * u_cut.x, p.x * u_cut.x + p.z * u_cut.y);
  vec2 m = vec2(n.x * u_cut.y - n.z * u_cut.x, n.x * u_cut.x + n.z * u_cut.y) * 0.6 + q;
  vec2 at = vec2(atan(m.x, m.y) / 6.2831853 * AROUND, p.y * ROWS + 20.15), mid = at, id = vec2(0.0);
  vec2 cell = floor(vec2(at.x - at.y * 0.5, at.y));
  edge = -9.0;
  for (int j = -1; j <= 1; j++) for (int i = -1; i <= 1; i++) {
    vec2 c = cell + vec2(float(i), float(j)), A = corner(c), B = corner(c + vec2(1.0, 0.0)), C = corner(c + vec2(0.0, 1.0)), D = corner(c + 1.0);
    float low = within(at, A, B, C), high = within(at, B, D, C);
    if (low > edge) { edge = low; mid = (A + B + C) / 3.0; id = vec2(mod(c.x, AROUND), c.y); }
    if (high > edge) { edge = high; mid = (B + D + C) / 3.0; id = vec2(mod(c.x, AROUND) + 0.5, c.y); }
  }
  edge = max(edge, 0.0) / ROWS;
  float y = (mid.y - 20.15) / ROWS, turn = mid.x / AROUND * 6.2831853 + (grain(id + 7.7) - 0.5) * 0.6;
  // Chacune penche un peu à sa façon : deux voisines ne brillent pas ensemble.
  float up = clamp(y < 0.6 ? y * 1.05 : 0.95 - y * 0.55, -0.9, 0.7) + (grain(id + 3.1) - 0.5) * 0.5;
  float a = sin(turn), k = cos(turn);
  return vec4(normalize(vec3(a * u_cut.y + k * u_cut.x, up, k * u_cut.y - a * u_cut.x)), grain(id + 4.6));
}
vec4 flame() {
  vec2 at = v_at;
  float z = 1.5, d = 1.0, near = 9.0;
  vec3 p = vec3(at, z);
  for (int i = 0; i < 32; i++) {
    p.z = z; d = map(p); near = min(near, d);
    if (d < 0.006 || z < -1.2) break;
    z -= d;
  }
  // Le bord se fond sur un peu plus d'un pixel, quelle que soit sa taille à l'écran.
  float edge = clamp(u_pixel * 0.6, 0.006, 0.02), cover = clamp(1.0 - (near - edge) / (u_pixel * 1.4), 0.0, 1.0);
  if (cover <= 0.0) return vec4(0.0);
  vec2 e = vec2(0.012, 0.0);
  vec3 n = normalize(vec3(map(p + e.xyy) - map(p - e.xyy), map(p + e.yxy) - map(p - e.yxy), max(0.02, map(p + e.yyx) - map(p - e.yyx))));
  float day = u_power.x, warm = u_power.y, own = u_power.z;
  float tip = smoothstep(-0.15, 1.32, p.y), sole = 1.0 - smoothstep(-0.85, -0.02, p.y);
  vec3 paint = mix(mix(u_color, u_ends.rgb, u_ends.a * tip), u_foot.rgb, u_foot.a * sole);
  float spark = 0.0, seam = 0.0;
  if (u_cut.z > 0.5) {
    float edge;
    vec4 cut = facet(p, n, edge);
    // L'arête se fond sur un point d'écran : pas d'escalier.
    float inside = smoothstep(0.0, 1.0, edge * max(n.z, 0.25) / (u_pixel * 1.5));
    n = normalize(mix(n, cut.xyz, 0.94 * inside));
    // Le fond de la pierre renvoie une lumière différente à chaque facette ; plus calme
    // derrière le visage.
    float ahead = p.x * u_cut.x + p.z * u_cut.y, calm = smoothstep(0.45, 0.85, ahead) * (1.0 - smoothstep(0.25, 0.55, p.y));
    float tone = mix(cut.w, 0.35 + 0.3 * cut.w, 0.75 * calm), glare = max(dot(cut.xyz, normalize(vec3(-0.42, 0.62, 0.66))), 0.0);
    vec3 cutted = paint * mix(vec3(0.46, 0.04, 0.16), vec3(1.12), smoothstep(0.0, 0.7, tone));
    cutted = mix(cutted, vec3(1.0, 0.36, 0.49), 0.8 * smoothstep(0.72, 0.86, tone));
    cutted = mix(cutted, vec3(1.0, 0.76, 0.81), 0.7 * smoothstep(0.92, 0.97, tone) + 0.4 * pow(glare, 14.0) * (1.0 - calm));
    paint = mix(paint, cutted, inside);
    seam = (1.0 - smoothstep(0.0, 0.004 + u_pixel, edge)) * min(1.0, 0.006 / u_pixel);
    spark = pow(glare, 40.0) * inside;
  }
  vec3 base = pow(paint, vec3(2.2)), deep = base * base * 0.55 + base * 0.25, tint = mix(vec3(1.0), pow(u_sky, vec3(2.2)), 0.35);
  // Matière : un volume translucide, plus clair là où il est mince.
  float thin = clamp(map(p - n * 0.42) * 2.0 + 0.80, 0.0, 1.0), high = clamp((p.y - 0.2) / 1.5, 0.0, 1.0);
  vec3 key = normalize(vec3(-0.45, 0.75, 0.55));
  float wrap = clamp((dot(n, key) + 0.45) / 1.45, 0.0, 1.0), up = 0.5 + 0.5 * n.y;
  float shade = clamp(0.35 + map(p + key * 0.28) * 2.6, 0.35, 1.0), low = clamp(0.45 + map(p + n * 0.16 ) * 4.0, 0.4, 1.0);
  float ground = smoothstep(-0.05, 0.55, p.y - u_floor);
  vec3 light = tint * ((0.62 + 0.45 * day) * wrap * wrap * shade * 1.25 + (0.26 + 0.20 * day) * up * low + 0.10) * mix(0.62, 1.0, ground);
  vec3 col = mix(deep, base, 0.35 + 0.65 * wrap) * light;
  vec3 lit = base * 1.15 + vec3(0.10, 0.045, 0.01);
  // Vers les pointes, la couleur tire sur la flamme : plus claire, plus chaude.
  vec3 hot = mix(lit, vec3(1.0, 0.80, 0.42), 0.30);
  col += mix(lit, hot, high) * (0.12 + 0.62 * high * high) * thin * (0.62 + 0.38 * day + own);
  // Le feu, de face ou en liseré derrière.
  float side = clamp((dot(n, normalize(u_fire)) + 0.35) / 1.35, 0.0, 1.0);
  col += (base * 0.8 + 0.07) * vec3(1.0, 0.46, 0.16) * side * side * warm * 1.9;
  // Le lieu ne garde qu'un tiers de sa teinte : à même clarté, le reste revient à la
  // couleur choisie. Un blanc reste blanc, même au coin du feu.
  const vec3 eye = vec3(0.2126, 0.7152, 0.0722);
  col = mix(base * dot(col, eye) / max(dot(base, eye), 1e-3), col, 0.33);
  // Un vernis : reflet net de la fenêtre, et bord qui accroche la lumière.
  vec3 view = vec3(0.0, 0.0, 1.0), half_ = normalize(key + view);
  float fres = pow(1.0 - clamp(n.z, 0.0, 1.0), 3.0);
  col += vec3(0.95, 0.97, 1.0) * (pow(max(dot(n, half_), 0.0), 70.0) * 0.34 * shade + fres * 0.13 * up) * (0.45 + 0.75 * day);
  col += mix(base, hot, 0.5 * high) * own * (0.22 + 0.34 * high);
  col += vec3(1.0, 0.72, 0.78) * (spark * 0.5 + seam * 0.14 * up) * (0.5 + 0.6 * day);
  // Les fortes lumières se tassent sans blanchir : la couleur reste la sienne.
  float most = max(col.r, max(col.g, col.b)), soft = most < 0.7 ? most : 0.7 + 0.3 * (1.0 - exp(-(most - 0.7) / 0.3));
  col *= soft / max(most, 1e-3);
  col = pow(clamp(col, 0.0, 1.0), vec3(1.0 / 2.2));
  // L'ombre non plus ne l'éloigne pas trop de cette couleur.
  col = mix(col, paint, 0.25);
  return vec4(col, 1.0) * cover * u_power.w;
}

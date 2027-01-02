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
uniform vec3 u_cut;       // sinus et cosinus de son tour, puis sa matière : 1 pierre taillée, 2 glace, 3 nacre, 4 or
uniform float u_pixel, u_floor;
varying vec2 v_at;

float smin(float a, float b, float k) { float h = max(k - abs(a - b), 0.0) / k; return min(a, b) - h * h * k * 0.25; }
// Distance à une mèche : une courbe du second degré qui s'affine. `far` : au-delà, elle ne
// change plus rien au point, et n'importe quelle distance plus grande convient.
float lock(vec3 p, vec3 a, vec3 b, vec3 c, float r0, float r1, float far) {
  vec3 m = b - a, n = c - b - m, q = p - a, l = c - a;
  float t = clamp(dot(q, l) / dot(l, l), 0.0, 1.0);
  // La courbe ne s'écarte jamais de sa corde de plus du quart de `n`.
  float least = (length(q - l * t) - length(n) * 0.25 - max(r0, r1)) * 0.80;
  if (least > far) return least;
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
    d = smin(d, lock(p, u_root[i].xyz, u_bend[i].xyz, u_tip[i].xyz, u_bend[i].w, u_tip[i].w, d + 0.24), 0.24);
  }
  // Le dessous s'aplatit sur le coussin.
  float f = u_floor - p.y, h = max(0.22 - abs(d - f), 0.0) / 0.22;
  return max(d, f) + h * h * 0.055;
}
// Distance d'un point de l'écran à un segment.
float line(vec2 p, vec2 a, vec2 b) {
  vec2 l = b - a, q = p - a;
  return length(q - l * clamp(dot(q, l) / max(dot(l, l), 1e-6), 0.0, 1.0));
}
// Le moins que `map` puisse rendre sur toute la profondeur, vu de face : `smin` grandit avec
// ce qu'on lui donne, donc le moins de chaque pièce donne le moins du tout. Ce qui dépasse
// le bord de la flamme reste vide sans qu'on y cherche la surface.
float least(vec2 p) {
  vec3 r = u_body.xyz;
  float d = max(length((p - vec2(0.0, u_body.w)) / r.xy) - 1.0, -1.0) * min(r.x, min(r.y, r.z));
  if (d < 0.0) return d;
  for (int i = 0; i < 5; i++) {
    if (i >= u_count) break;
    if (u_root[i].w < 0.02) continue;
    // Deux moitiés de courbe, chacune dans un trait assez épais pour la contenir. La seconde
    // est plus fine : son rayon ne fait que baisser.
    vec2 a = u_root[i].xy, b = u_bend[i].xy, c = u_tip[i].xy, half_ = b + (a - 2.0 * b + c) * 0.25;
    float r0 = u_bend[i].w, r1 = u_tip[i].w, bow = length(a - 2.0 * b + c) * 0.0625;
    float one = line(p, a, half_) - max(r0, r1), two = line(p, half_, c) - max(r1 + (r0 - r1) * 0.63, r1);
    d = smin(d, (min(one, two) - bow) * 0.80, 0.24);
  }
  return max(d, u_floor - p.y);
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
// Un bruit doux, dans tout le volume : ce qu'il dessine tourne avec la flamme.
float cloud(vec3 p) {
  vec3 c = floor(p), f = fract(p), s = f * f * (3.0 - 2.0 * f);
  vec2 a = c.xy + c.z * vec2(37.0, 17.0), b = a + vec2(37.0, 17.0);
  vec4 low = vec4(grain(a), grain(a + vec2(1.0, 0.0)), grain(a + vec2(0.0, 1.0)), grain(a + 1.0)), up = vec4(grain(b), grain(b + vec2(1.0, 0.0)), grain(b + vec2(0.0, 1.0)), grain(b + 1.0));
  vec4 m = mix(low, up, s.z);
  return mix(mix(m.x, m.y, s.x), mix(m.z, m.w, s.x), s.y);
}
vec4 flame() {
  vec2 at = v_at;
  // Le bord se fond sur un peu plus d'un pixel, quelle que soit sa taille à l'écran.
  float edge = clamp(u_pixel * 0.6, 0.006, 0.02);
  if (least(at) > edge + u_pixel * 1.4 + 0.001) return vec4(0.0);
  float z = 1.5, d = 1.0, near = 9.0;
  vec3 p = vec3(at, z);
  for (int i = 0; i < 32; i++) {
    p.z = z; d = map(p); near = min(near, d);
    if (d < 0.006 || z < -1.2) break;
    z -= d;
  }
  float cover = clamp(1.0 - (near - edge) / (u_pixel * 1.4), 0.0, 1.0);
  if (cover <= 0.0) return vec4(0.0);
  vec2 e = vec2(0.012, 0.0);
  vec3 n = normalize(vec3(map(p + e.xyy) - map(p - e.xyy), map(p + e.yxy) - map(p - e.yxy), max(0.02, map(p + e.yyx) - map(p - e.yyx))));
  float day = u_power.x, warm = u_power.y, own = u_power.z;
  float tip = smoothstep(-0.15, 1.32, p.y), sole = 1.0 - smoothstep(-0.85, -0.02, p.y);
  vec3 paint = mix(mix(u_color, u_ends.rgb, u_ends.a * tip), u_foot.rgb, u_foot.a * sole);
  float spark = 0.0, seam = 0.0;
  // Le même point, sur la flamme vue de face.
  vec3 own_at = vec3(p.x * u_cut.y - p.z * u_cut.x, p.y, p.x * u_cut.x + p.z * u_cut.y);
  if (u_cut.z > 3.5) {
    // De l'or poli : l'horizon et le ciel s'y reflètent en bandes, à peine martelées.
    vec3 m = normalize(n + 0.10 * (vec3(cloud(own_at * 5.0), cloud(own_at * 5.0 + 9.0), cloud(own_at * 5.0 + 21.0)) - 0.5));
    float band = m.y * 0.85 + m.x * -0.25 + 0.1, sky = smoothstep(0.0, 0.30, band) * (1.0 - smoothstep(0.30, 0.75, band)), under = smoothstep(-0.75, -0.45, band) * (1.0 - smoothstep(-0.30, -0.02, band));
    paint = mix(paint, vec3(1.0, 0.96, 0.74), 0.62 * sky);
    paint = mix(paint, vec3(0.50, 0.25, 0.03), 0.30 * (1.0 - smoothstep(-0.14, 0.12, band)) * smoothstep(-0.50, -0.14, band));
    paint = mix(paint, vec3(1.0, 0.80, 0.36), 0.40 * under);
  } else if (u_cut.z > 2.5) {
    // De la nacre : des reflets roses, verts et bleus qui glissent avec l'angle, en couches fines.
    float flow = cloud(own_at * 1.3 + 4.0) + 0.25 * cloud(own_at * 3.1 + 11.0), turn = 0.85 * flow + 0.75 * (1.0 - n.z) + 0.30 * n.y + 0.22 * own_at.y;
    vec3 rainbow = 0.5 + 0.5 * cos(6.2831853 * (turn + vec3(0.0, 0.36, 0.68)));
    float layer = 0.5 + 0.5 * sin(26.0 * (flow + 0.35 * own_at.y));
    float veil = 0.14 + 0.36 * pow(1.0 - clamp(n.z, 0.0, 1.0), 1.3);
    paint = mix(paint, mix(vec3(0.80, 0.80, 0.86), vec3(1.0, 0.98, 1.0), rainbow), veil * 1.5) * (1.0 - 0.035 * layer);
    paint = mix(paint, paint * mix(vec3(0.88, 0.92, 0.98), vec3(1.05, 0.97, 1.02), rainbow), 0.7);
    spark = 0.5 * pow(max(dot(n, normalize(vec3(-0.42, 0.62, 0.66))), 0.0), 24.0);
  } else if (u_cut.z > 0.5) {
    bool ice = u_cut.z > 1.5;
    float edge;
    vec4 cut = facet(p, n, edge);
    // L'arête se fond sur un point d'écran : pas d'escalier.
    float inside = smoothstep(0.0, 1.0, edge * max(n.z, 0.25) / (u_pixel * 1.5));
    n = normalize(mix(n, cut.xyz, 0.94 * inside));
    // Le fond de la pierre renvoie une lumière différente à chaque facette ; plus calme
    // derrière le visage.
    float ahead = p.x * u_cut.x + p.z * u_cut.y, calm = smoothstep(0.45, 0.85, ahead) * (1.0 - smoothstep(0.25, 0.55, p.y));
    float tone = mix(cut.w, 0.35 + 0.3 * cut.w, 0.75 * calm), glare = max(dot(cut.xyz, normalize(vec3(-0.42, 0.62, 0.66))), 0.0);
    // Une pierre a l'ombre de son pied et l'éclat de ses pointes : rubis, saphir, émeraude...
    vec3 pure = u_ends.rgb / max(max(u_ends.r, max(u_ends.g, u_ends.b)), 1e-3), dark = min(u_foot.rgb * 1.07, 1.0);
    vec3 cutted = paint * mix(ice ? vec3(0.50, 0.74, 0.92) : dark, vec3(1.12), smoothstep(0.0, 0.7, tone));
    cutted = mix(cutted, ice ? vec3(0.80, 0.93, 1.0) : mix(pure, vec3(1.0), 0.2), 0.8 * smoothstep(0.72, 0.86, tone));
    cutted = mix(cutted, ice ? vec3(0.97, 0.99, 1.0) : mix(pure, vec3(1.0), 0.7), 0.7 * smoothstep(0.92, 0.97, tone) + 0.4 * pow(glare, 14.0) * (1.0 - calm));
    // Incolore, comme un diamant : elle décompose la lumière, et ses feux changent quand elle tourne.
    float clear = ice ? 0.0 : 1.0 - smoothstep(0.12, 0.35, 1.0 - min(pure.r, min(pure.g, pure.b)));
    vec3 fire = 0.5 + 0.5 * cos(6.2831853 * (cut.w * 3.0 + dot(cut.xyz, vec3(1.3, 0.9, 0.5)) + vec3(0.0, 0.33, 0.67)));
    cutted = mix(cutted, cutted * (0.80 + 0.34 * fire), clear * (1.0 - 0.85 * calm) * smoothstep(0.40, 0.80, fract(cut.w * 7.3)));
    paint = mix(paint, cutted, inside);
    seam = (1.0 - smoothstep(0.0, 0.004 + u_pixel, edge)) * min(1.0, 0.006 / u_pixel);
    spark = pow(glare, 40.0) * inside;
    if (ice) {
      // Le givre : une poudre blanche qui gagne les arêtes, les pointes et le pied.
      float dust = cloud(own_at * 7.0) * 0.6 + cloud(own_at * 17.0) * 0.4, rim = 1.0 - smoothstep(0.0, 0.07, edge);
      float frost = smoothstep(0.50, 0.85, dust + 0.30 * rim + 0.28 * smoothstep(0.45, 1.2, p.y) + 0.14 * sole) * (1.0 - 0.7 * calm);
      paint = mix(paint, vec3(0.95, 0.985, 1.0), 0.75 * frost);
      spark += 0.7 * smoothstep(0.985, 1.0, grain(floor(vec2(atan(own_at.x, own_at.z) * 26.0, own_at.y * 26.0)))) * frost;
    }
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
  col += (u_cut.z > 1.5 ? vec3(0.92, 0.97, 1.0) : mix(u_ends.rgb / max(max(u_ends.r, max(u_ends.g, u_ends.b)), 1e-3), vec3(1.0), 0.65)) * (spark * 0.5 + seam * 0.14 * up) * (0.5 + 0.6 * day);
  // Les fortes lumières se tassent sans blanchir : la couleur reste la sienne.
  float most = max(col.r, max(col.g, col.b)), soft = most < 0.7 ? most : 0.7 + 0.3 * (1.0 - exp(-(most - 0.7) / 0.3));
  col *= soft / max(most, 1e-3);
  col = pow(clamp(col, 0.0, 1.0), vec3(1.0 / 2.2));
  // L'ombre non plus ne l'éloigne pas trop de cette couleur.
  col = mix(col, paint, 0.25);
  return vec4(col, 1.0) * cover * u_power.w;
}

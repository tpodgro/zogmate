// Le feu de camp : un lit de braises qui couvre tout le foyer, et sept langues
// plantées dedans, du fond vers l'avant, taillées dans un bruit qui monte.
// `v_at` : où l'on est par rapport au pied du feu, en unités de la scène.
varying vec2 v_at;
uniform float u_time;
uniform float u_force;
// Le rond du foyer (demi-largeur, vers le fond, vers l'avant) et la hauteur du feu.
uniform vec4 u_bed;

float grain(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(grain(i), grain(i + vec2(1.0, 0.0)), f.x), mix(grain(i + vec2(0.0, 1.0)), grain(i + vec2(1.0, 1.0)), f.x), f.y);
}
float smoke(vec2 p) { return 0.6 * noise(p) + 0.28 * noise(p * 2.1 + 3.7) + 0.12 * noise(p * 4.3 + 9.1); }

// Une langue posée devant `sum`. `foot` : son pied dans le rond, de -1 à 1.
vec4 lick(vec4 sum, vec2 foot, vec2 size, float seed, float t) {
  vec2 mid = vec2(0.0, 0.5 * (u_bed.y - u_bed.z)), bed = vec2(u_bed.x, 0.5 * (u_bed.y + u_bed.z));
  // Une langue haute s'élargit, et porte plus de vagues : elle ne s'étire pas en pique.
  float tall = size.y * u_bed.w, across = size.x * u_bed.x * (1.0 + 0.14 * min(u_bed.w - 0.9, 2.0)), waves = clamp(0.55 * tall / across, 0.9, 1.7);
  vec2 p = (v_at - mid - foot * bed) / vec2(across, tall);
  // Le pied est un peu devant, et se perd dans les braises sur la même épaisseur à toute hauteur.
  float ash = 0.62 * bed.y / tall;
  p.y += 0.35 * ash;
  if (p.y <= 0.0 || p.y >= 1.0) return sum;
  // Large au pied, ronde au quart, puis effilée.
  float wide = 0.80 * smoothstep(-0.22, 0.24, p.y) * pow(1.0 - p.y, 0.95);
  // `smoke` va de 0 à 1 : plus loin que cela du milieu, la langue ne peut pas être là, et
  // le bruit, qui coûte presque tout, n'est pas calculé.
  float reach = wide + 0.2 * (0.22 + 0.75 * p.y) + 0.001;
  // Le feu se resserre en montant.
  p.x += foot.x * 0.55 * p.y * p.y;
  if (abs(p.x) > reach + 0.5 * p.y) return sum;
  // La langue ondule de plus en plus vers sa pointe.
  p.x += (smoke(vec2(p.x * 0.9 + seed, p.y * 1.7 * waves - t * 1.25)) - 0.5) * p.y;
  if (abs(p.x) > reach) return sum;
  float bite = smoke(vec2(p.x * 2.6 + seed, p.y * 2.4 * waves - t * 2.1));
  float heat = (wide - abs(p.x)) / 0.62 - (bite - 0.32) * (0.22 + 0.75 * p.y);
  float shape = smoothstep(0.0, 0.055, heat), core = clamp(heat * 1.25 - 0.62 * p.y + 0.10, 0.0, 1.0);
  vec3 c = mix(vec3(0.96, 0.23, 0.07), vec3(1.0, 0.46, 0.10), smoothstep(0.0, 0.42, core));
  c = mix(c, vec3(1.0, 0.76, 0.28), smoothstep(0.36, 0.72, core));
  c = mix(c, vec3(1.0, 0.95, 0.74), smoothstep(0.74, 1.15, core));
  float a = shape * mix(0.78, 0.96, core) * (1.0 - smoothstep(0.80, 1.0, p.y)) * smoothstep(0.0, min(ash, 0.35), p.y);
  return vec4(c * a, a) + sum * (1.0 - a);
}

vec4 fire() {
  // Le bruit est répété tous les 64 : le temps ne grandit pas sans fin.
  float t = mod(u_time, 256.0);
  vec2 bed = vec2(u_bed.x, 0.5 * (u_bed.y + u_bed.z)), q = (v_at - vec2(0.0, 0.5 * (u_bed.y - u_bed.z))) / bed;
  vec4 sum = vec4(0.0);
  float far = dot(q, q);
  if (far < 1.0) {
    // Des braises, plus chaudes au milieu, qui respirent chacune à leur rythme.
    float coal = noise(q * vec2(9.0, 7.0)), beat = noise(q * 3.0 + vec2(t * 0.35, -t * 0.25)), crack = noise(q * vec2(21.0, 17.0) + 5.0);
    float hot = clamp((1.15 - far) * (0.35 + 0.9 * beat) * (0.35 + 0.65 * coal + 0.35 * crack), 0.0, 1.0), edge = smoothstep(1.0, 0.80, far);
    vec3 c = mix(vec3(0.42, 0.05, 0.02), vec3(1.0, 0.33, 0.07), smoothstep(0.10, 0.55, hot));
    c = mix(c, vec3(1.0, 0.78, 0.34), smoothstep(0.50, 0.95, hot));
    sum = vec4(c, 0.75) * edge * (0.45 + 0.55 * hot);
  }
  sum = lick(sum, vec2(-0.46, 0.52), vec2(0.46, 0.62), 3.0, t);
  sum = lick(sum, vec2(0.48, 0.50), vec2(0.46, 0.66), 21.0, t);
  sum = lick(sum, vec2(0.0, 0.22), vec2(0.62, 1.0), 40.0, t);
  sum = lick(sum, vec2(-0.72, -0.02), vec2(0.36, 0.46), 58.0, t);
  sum = lick(sum, vec2(0.73, -0.04), vec2(0.36, 0.42), 77.0, t);
  sum = lick(sum, vec2(-0.34, -0.40), vec2(0.46, 0.56), 95.0, t);
  sum = lick(sum, vec2(0.36, -0.44), vec2(0.44, 0.50), 113.0, t);
  return sum * u_force;
}

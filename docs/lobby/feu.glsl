// Le feu de camp : trois langues l'une devant l'autre, taillées dans un bruit
// qui monte. `v_at` va de -1 à 1 en largeur et de 0 à 1 en hauteur.
varying vec2 v_at;
uniform float u_time;
uniform float u_force;

float grain(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(grain(i), grain(i + vec2(1.0, 0.0)), f.x), mix(grain(i + vec2(0.0, 1.0)), grain(i + vec2(1.0, 1.0)), f.x), f.y);
}
float smoke(vec2 p) { return 0.6 * noise(p) + 0.28 * noise(p * 2.1 + 3.7) + 0.12 * noise(p * 4.3 + 9.1); }

vec4 fire() {
  // Le bruit est répété tous les 64 : le temps ne grandit pas sans fin.
  float t = mod(u_time, 256.0);
  vec4 sum = vec4(0.0);
  for (int i = 0; i < 3; i++) {
    float k = float(i), high = 1.0 - 0.21 * k, seed = 17.0 * k;
    vec2 p = vec2(v_at.x, v_at.y / high);
    if (p.y >= 1.0) continue;
    // Étroite au pied, ronde au tiers, puis effilée.
    float wide = 0.60 * smoothstep(-0.16, 0.30, p.y) * pow(clamp(1.0 - p.y, 0.0, 1.0), 0.95) * 1.32;
    // `smoke` va de 0 à 1 : plus loin que cela du milieu, la langue ne peut pas être là, et
    // le bruit, qui coûte presque tout, n'est pas calculé.
    float reach = wide + 0.62 * 0.32 * (0.22 + 0.75 * p.y) + 0.001, lean = (k - 1.0) * 0.16 * (1.0 - p.y);
    if (abs(p.x + lean) > reach + 0.5 * p.y) continue;
    // La langue ondule de plus en plus vers sa pointe.
    p.x += (smoke(vec2(p.x * 0.9 + seed, p.y * 1.7 - t * (1.15 + 0.2 * k))) - 0.5) * 1.0 * p.y + lean;
    if (abs(p.x) > reach) continue;
    float bite = smoke(vec2(p.x * 2.6 + seed, p.y * 2.4 - t * (1.9 + 0.3 * k)));
    float heat = (wide - abs(p.x)) / 0.62 - (bite - 0.32) * (0.22 + 0.75 * p.y);
    float shape = smoothstep(0.0, 0.055, heat), core = clamp(heat * 1.35 + 0.20 * k - 0.60 * p.y + 0.10, 0.0, 1.0);
    vec3 c = mix(vec3(0.96, 0.23, 0.07), vec3(1.0, 0.46, 0.10), smoothstep(0.0, 0.42, core));
    c = mix(c, vec3(1.0, 0.76, 0.28), smoothstep(0.36, 0.72, core));
    c = mix(c, vec3(1.0, 0.95, 0.74), smoothstep(0.74, 1.15, core));
    float a = shape * mix(0.80, 0.97, core) * (1.0 - smoothstep(0.80, 1.0, p.y));
    sum = vec4(c * a, a) + sum * (1.0 - a);
  }
  // Le pied se perd dans les braises, et un halo l'entoure.
  float foot = smoothstep(0.0, 0.16, v_at.y + 0.05 * (smoke(vec2(v_at.x * 5.0, -t)) - 0.5) - 0.10 * v_at.x * v_at.x), halo = exp(-dot(v_at * vec2(1.7, 1.5) - vec2(0.0, 0.45), v_at * vec2(1.7, 1.5) - vec2(0.0, 0.45)) * 3.2) * 0.22;
  halo *= smoothstep(1.0, 0.6, abs(v_at.x)) * smoothstep(1.0, 0.7, v_at.y) * foot;
  sum *= foot;
  return vec4(sum.rgb + vec3(1.0, 0.42, 0.12) * halo * (1.0 - sum.a), sum.a) * u_force;
}

//! GLSL snippet helpers for FNF-style cylindrical refractive rain (with `uMask`)
//! and realistic wet camera/glass droplets with condensation trails & light response.

pub(crate) const RAIN_WET_GLSL_140: &str = r#"
float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

vec2 hash22(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

// Single parallax layer of thin cylindrical rain streaks returning (normal_x, alpha, glint).
vec3 rain_layer(vec2 uv, float t, float cols, float rows, float slant, float density, float seed, float aspect) {
    vec2 p = vec2(uv.x * aspect, uv.y);
    p.x += p.y * slant;
    vec2 grid = vec2(cols, rows);
    vec2 q = p * grid;
    float col_id = floor(q.x + seed * 17.3);
    float col_rnd = hash21(vec2(col_id, seed * 3.1));
    float speed = 0.8 + col_rnd * 0.65;
    q.y += t * speed * rows * 0.55 + col_rnd * 31.0;
    vec2 cell = floor(q);
    vec2 f = fract(q);
    vec2 rnd = hash22(cell + vec2(seed * 11.7, col_id * 0.37));
    if (rnd.x > density) return vec3(0.0);

    // Thin cylindrical streak centered near cell x with slight random jitter.
    float cx = 0.25 + rnd.y * 0.5;
    float half_w = mix(0.032, 0.068, rnd.x / max(density, 0.001));
    float dx = (f.x - cx) / half_w;
    if (abs(dx) >= 1.0) return vec3(0.0);

    // Vertical taper: thicker rounded head at bottom (f.y near 0.18), thin tail upward.
    float start_y = 0.12 + rnd.y * 0.18;
    float len = 0.42 + fract(rnd.x * 9.3 + rnd.y * 5.7) * 0.38;
    float v = (f.y - start_y) / len;
    if (v <= 0.0 || v >= 1.0) return vec3(0.0);

    float profile_x = sqrt(max(0.0, 1.0 - dx * dx));
    float head_cap = smoothstep(0.0, 0.10, v);
    float tail_fade = pow(1.0 - v, 1.35);
    float env = head_cap * tail_fade;
    float alpha = profile_x * env;
    // Cylinder edge normal (-1..1 across drop) for optical refraction & Fresnel rim.
    float nx = dx * env;
    float fresnel = pow(abs(dx), 2.2) * env;
    return vec3(nx, alpha, fresnel);
}

// Evaluates 3 FNF-style parallax cylindrical rain layers -> (refract_dx, refract_dy, alpha, sheen).
vec4 eval_fnf_rain(vec2 uv, float t, float intensity, float scale, float speed, float slant, float aspect) {
    float sc = max(scale, 0.2);
    float sp = max(speed, 0.1);
    float dens = clamp(intensity * 0.72, 0.0, 0.85);
    vec3 l0 = rain_layer(uv, t * sp * 1.15, 28.0 / sc, 2.3 / sc, slant, dens, 1.0, aspect);
    vec3 l1 = rain_layer(uv, t * sp * 0.82, 46.0 / sc, 3.6 / sc, slant * 0.92, dens * 0.95, 2.0, aspect);
    vec3 l2 = rain_layer(uv, t * sp * 0.56, 72.0 / sc, 5.2 / sc, slant * 0.85, dens * 0.85, 3.0, aspect);
    float alpha = clamp(l0.y * 0.95 + l1.y * 0.65 + l2.y * 0.38, 0.0, 1.0);
    float nx = l0.x * 1.0 + l1.x * 0.62 + l2.x * 0.32;
    float ny = (l0.y * 0.35 + l1.y * 0.20 + l2.y * 0.10);
    float sheen = clamp(l0.z * 0.9 + l1.z * 0.55 + l2.z * 0.3, 0.0, 1.5);
    return vec4(nx, ny, alpha, sheen);
}

// Sliding droplets + clear condensation trails -> (normal_x, normal_y, drop_mask, trail_clear).
vec4 wet_drop_layer(vec2 uv, float t, float scale, float aspect) {
    vec2 g = vec2(9.0 * scale * aspect, 4.5 * scale);
    vec2 st = uv * g;
    vec2 id = floor(st);
    float col_shift = hash21(vec2(id.x, 19.3)) * 11.0;
    st.y += t * 0.42 + col_shift;
    id = floor(st);
    vec2 f = fract(st) - 0.5;
    float rnd = hash21(id + vec2(3.7, 7.1));
    float y_cycle = fract(t * (0.28 + rnd * 0.22) + rnd * 6.2831);
    float drop_y = (y_cycle - 0.5) * -0.92;
    float wobble = sin(y_cycle * 14.0 + rnd * 20.0 + f.y * 6.0) * 0.16;
    float drop_x = (rnd - 0.5) * 0.55 + wobble * (0.4 + 0.6 * smoothstep(0.0, 1.0, 0.5 - f.y));
    vec2 dvec = vec2((f.x - drop_x), (f.y - drop_y) * 1.45);
    float rad = 0.085 + fract(rnd * 17.7) * 0.055;
    float dist = length(dvec);
    float drop_m = smoothstep(rad, rad * 0.32, dist);
    vec2 nrm = drop_m * (-dvec / max(rad, 0.001));

    // Thin clearing trail left behind above the sliding droplet.
    float above = smoothstep(drop_y - 0.02, drop_y + 0.06, f.y) * smoothstep(0.50, drop_y + 0.05, f.y);
    float trail_w = rad * (0.38 + 0.25 * (1.0 - clamp(f.y - drop_y, 0.0, 0.5)));
    float trail_m = smoothstep(trail_w, trail_w * 0.15, abs(f.x - drop_x)) * above;
    // Tiny residual micro-beads sitting inside the trail.
    float bead = smoothstep(0.32, 0.10, length(vec2((f.x - drop_x) * 3.2, (fract(f.y * 7.0) - 0.5) * 0.9))) * trail_m;
    nrm += vec2((f.x - drop_x) * -2.2, 0.25) * bead * 0.35;
    return vec4(nrm, max(drop_m, bead * 0.55), clamp(drop_m + trail_m * 0.9, 0.0, 1.0));
}

// Static micro-beads clinging across the wet glass -> (normal_x, normal_y, mask).
vec3 wet_static_layer(vec2 uv, float scale, float aspect) {
    vec2 g = vec2(26.0 * scale * aspect, 26.0 * scale);
    vec2 st = uv * g;
    vec2 id = floor(st);
    vec2 f = fract(st) - 0.5;
    vec2 rnd = hash22(id + vec2(41.2, 13.9));
    if (rnd.x > 0.62) return vec3(0.0);
    vec2 ofs = (rnd - 0.5) * 0.45;
    vec2 dv = f - ofs;
    float r = 0.09 + rnd.y * 0.12;
    float m = smoothstep(r, r * 0.28, length(dv));
    return vec3(-dv / max(r, 0.001) * m, m);
}

// Combines sliding + static droplets -> (normal_x, normal_y, drop_mask, clear_mask).
vec4 eval_wet_lens(vec2 uv, float t, float amount, float scale, float speed, float aspect) {
    float sc = max(scale, 0.25);
    float sp = max(speed, 0.0);
    vec4 d1 = wet_drop_layer(uv, t * sp, sc, aspect);
    vec4 d2 = wet_drop_layer(uv + vec2(0.37, 0.19), t * sp * 0.72 + 4.2, sc * 1.45, aspect);
    vec3 st = wet_static_layer(uv, sc, aspect);
    float drop_m = clamp(max(d1.z, d2.z * 0.85) + st.z * 0.65, 0.0, 1.0) * amount;
    vec2 nrm = (d1.xy + d2.xy * 0.75 + st.xy * 0.52) * amount;
    float clear_m = clamp(max(d1.w, d2.w) * amount, 0.0, 1.0);
    return vec4(nrm, drop_m, clear_m);
}

// Accumulates aspect-corrected environment light color + specular highlight on water normals.
vec3 eval_water_lights(vec2 uv, vec2 nrm, float aspect, int num_lights, vec4 lpos[8], vec3 lcol[8], float react) {
    vec3 glow = vec3(0.0);
    vec3 N = normalize(vec3(nrm, 0.75));
    for (int i = 0; i < 8; i++) {
        if (i >= num_lights) break;
        vec2 dv = (lpos[i].xy - uv) * vec2(aspect, 1.0);
        float d = length(dv);
        float rad = max(lpos[i].z, 0.001);
        float att = clamp(1.0 - d / rad, 0.0, 1.0);
        att = att * att * lpos[i].w;
        vec3 L = normalize(vec3(dv, 0.35));
        float spec = pow(max(dot(N, L), 0.0), 8.0);
        float diff = max(dot(N, L), 0.0);
        glow += lcol[i] * att * (0.28 + diff * 0.45 + spec * 1.35) * react;
    }
    return glow;
}
"#;

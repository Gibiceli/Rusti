//! GLSL sources for `screen_fx` (Post-FX + FNF refractive rain + `uMask` + wet lens + AA) and `lighting_2d`.

use crate::renderer_rain_wet_glsl::RAIN_WET_GLSL_140;

pub(crate) const FS_VERT_140: &str = r#"#version 140
in vec2 a_pos;
in vec2 a_uv;
out vec2 v_uv;
void main() { v_uv = a_uv; gl_Position = vec4(a_pos, 0.0, 1.0); }
"#;

pub(crate) const FS_VERT_120: &str = r#"#version 120
attribute vec2 a_pos;
attribute vec2 a_uv;
varying vec2 v_uv;
void main() { v_uv = a_uv; gl_Position = vec4(a_pos, 0.0, 1.0); }
"#;

const SCREEN_FRAG_140_HEAD: &str = r#"#version 140
in vec2 v_uv;
uniform sampler2D u_tex;
uniform sampler2D u_mask;
uniform int u_has_mask;
uniform vec2 u_tex_size;
uniform float u_aspect;
uniform float u_aa;
uniform float u_time;
uniform vec4 u_hsbc;      // brightness, hue, contrast, saturation
uniform vec4 u_misc;      // grayscale, blur_px, chromatic_px, mosaic_px
uniform vec4 u_vignette;  // strength, radius, tint_amount, rain_intensity
uniform vec4 u_rain_cfg;  // scale, speed, slant, refract
uniform vec4 u_wet_cfg;   // amount, scale, speed, distort
uniform vec2 u_wet_extra; // fog, light_react
uniform vec3 u_tint;
uniform vec3 u_rain_col;
uniform vec4 u_wipe;      // mode, progress, 0, 0
uniform vec3 u_wipe_col;
uniform int u_num_lights;
uniform vec4 u_light_pos[8]; // u, v, radius_h_norm, intensity
uniform vec3 u_light_col[8];
out vec4 frag_color;

const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);

vec3 apply_hsbc(vec3 col, vec4 hsbc) {
    float br = hsbc.x / 255.0;
    float h = radians(hsbc.y);
    float c_val = 1.0 + (hsbc.z / 100.0);
    if (c_val > 1.0) { c_val = (((0.00852259 * exp(4.76454 * (c_val - 1.0))) * 1.01) - 0.0086078159) * 10.0 + 1.0; }
    float s_raw = hsbc.w; if (s_raw > 0.0) s_raw *= 3.0;
    float sat = 1.0 + (s_raw / 100.0);
    float cs = cos(h); float sn = sin(h);
    vec3 bh = vec3(
        dot(col + br, vec3(0.299 + 0.701 * cs - 0.299 * sn, 0.587 - 0.587 * cs - 0.587 * sn, 0.114 - 0.114 * cs + 0.886 * sn)),
        dot(col + br, vec3(0.299 - 0.299 * cs + 0.143 * sn, 0.587 + 0.413 * cs + 0.140 * sn, 0.114 - 0.114 * cs - 0.283 * sn)),
        dot(col + br, vec3(0.299 - 0.299 * cs - 0.701 * sn, 0.587 - 0.587 * cs + 0.587 * sn, 0.114 + 0.886 * cs + 0.114 * sn))
    );
    vec3 cc = (bh - 0.25) * c_val + 0.25;
    return mix(vec3(dot(cc, LUMA)), cc, sat);
}

vec4 sample_aa(vec2 uv) {
    vec2 near_uv = (floor(uv * u_tex_size) + 0.5) / u_tex_size;
    return mix(texture(u_tex, near_uv), texture(u_tex, uv), u_aa);
}
"#;

const SCREEN_FRAG_140_MAIN: &str = r#"
void main() {
    vec2 px = 1.0 / max(u_tex_size, vec2(1.0));
    float asp = max(u_aspect, 0.1);
    vec2 uv = v_uv;
    if (u_misc.w > 1.01) {
        vec2 bs = u_misc.w * px;
        uv = clamp((floor(uv / bs) + 0.5) * bs, vec2(0.0), vec2(1.0));
    }

    // Evaluate FNF-style cylindrical rain + optional uMask (`white = rain`, `black/transparent = sheltered`).
    float rain_mask = 1.0;
    if (u_has_mask == 1) {
        vec4 mtex = texture(u_mask, v_uv);
        rain_mask = dot(mtex.rgb, LUMA) * mtex.a;
    }
    vec4 rain_res = vec4(0.0);
    if (u_vignette.w > 0.001 && rain_mask > 0.002) {
        rain_res = eval_fnf_rain(uv, u_time, u_vignette.w, u_rain_cfg.x, u_rain_cfg.y, u_rain_cfg.z, asp);
        rain_res.z *= rain_mask;
        rain_res.w *= rain_mask;
        vec2 r_off = vec2(rain_res.x * 0.0075, -rain_res.y * 0.004) * u_rain_cfg.w * rain_mask;
        uv = clamp(uv + r_off, vec2(0.0), vec2(1.0));
    }

    // Evaluate wet lens droplets + clearing condensation trails.
    vec4 wet_res = vec4(0.0);
    if (u_wet_cfg.x > 0.001) {
        wet_res = eval_wet_lens(v_uv, u_time, u_wet_cfg.x, u_wet_cfg.y, u_wet_cfg.z, asp);
        vec2 w_off = wet_res.xy * 0.022 * u_wet_cfg.w;
        uv = clamp(uv + w_off, vec2(0.0), vec2(1.0));
    }

    vec4 base = sample_aa(uv);
    float out_a = base.a;
    // Un-premultiply FBO color so HSBC/tint/vignette never skew semi-transparent edges.
    vec3 rgb = out_a > 0.001 ? base.rgb / out_a : vec3(0.0);

    // Optional screen blur + condensation fog blur (cleared inside wet droplet trails).
    float fog_amt = (u_wet_cfg.x > 0.001 && u_wet_extra.x > 0.001)
        ? clamp(u_wet_extra.x * u_wet_cfg.x * (1.0 - wet_res.w * 0.92) * (1.0 - wet_res.z * 0.6), 0.0, 1.0)
        : 0.0;
    float eff_blur = max(u_misc.y, fog_amt * 5.0);
    if (eff_blur > 0.05) {
        vec2 r = eff_blur * px;
        vec4 s1 = sample_aa(clamp(uv + vec2(r.x, 0.0), 0.0, 1.0));
        vec4 s2 = sample_aa(clamp(uv - vec2(r.x, 0.0), 0.0, 1.0));
        vec4 s3 = sample_aa(clamp(uv + vec2(0.0, r.y), 0.0, 1.0));
        vec4 s4 = sample_aa(clamp(uv - vec2(0.0, r.y), 0.0, 1.0));
        vec4 bacc = base * 0.227 + (s1 + s2 + s3 + s4) * 0.19325;
        vec3 blur_rgb = bacc.a > 0.001 ? bacc.rgb / bacc.a : vec3(0.0);
        if (u_misc.y > 0.05) { rgb = blur_rgb; out_a = bacc.a; }
        else { rgb = mix(rgb, blur_rgb, fog_amt); }
    }
    if (u_misc.z > 0.01) {
        vec2 off = vec2(u_misc.z * px.x, 0.0);
        vec4 sr = sample_aa(clamp(uv + off, 0.0, 1.0));
        vec4 sb = sample_aa(clamp(uv - off, 0.0, 1.0));
        rgb.r = sr.a > 0.001 ? sr.r / sr.a : rgb.r;
        rgb.b = sb.a > 0.001 ? sb.b / sb.a : rgb.b;
    }
    rgb = apply_hsbc(rgb, u_hsbc);
    if (u_misc.x > 0.001) { rgb = mix(rgb, vec3(dot(rgb, LUMA)), clamp(u_misc.x, 0.0, 1.0)); }

    // Light-reactive rain refraction sheen & Fresnel cylinder glint.
    if (rain_res.z > 0.002) {
        vec3 l_glow = eval_water_lights(v_uv, vec2(rain_res.x, 0.25), asp, u_num_lights, u_light_pos, u_light_col, 1.0);
        vec3 r_tint = u_rain_col * (0.28 + rain_res.w * 0.35) + l_glow * 0.65;
        rgb += r_tint * rain_res.z * 0.42;
        out_a = max(out_a, rain_res.z * 0.18);
    }
    // Condensation haze + light-reactive wet droplet specular highlights.
    if (u_wet_cfg.x > 0.001) {
        if (fog_amt > 0.005) {
            rgb = mix(rgb, rgb * 0.92 + u_rain_col * 0.10, fog_amt * 0.38);
        }
        if (wet_res.z > 0.01) {
            vec3 wl = eval_water_lights(v_uv, wet_res.xy, asp, u_num_lights, u_light_pos, u_light_col, u_wet_extra.y);
            float rim = clamp(length(wet_res.xy) * 0.55, 0.0, 1.0);
            rgb += (u_rain_col * 0.12 * rim + wl * 0.85) * wet_res.z;
            out_a = max(out_a, wet_res.z * 0.25);
        }
    }
    if (u_vignette.x > 0.001) {
        float d = length(v_uv - 0.5) * 1.4142135;
        float v = smoothstep(u_vignette.y, u_vignette.y + 0.55, d);
        rgb *= 1.0 - v * u_vignette.x;
    }
    if (u_vignette.z > 0.001) { rgb = mix(rgb, u_tint, u_vignette.z); }
    vec3 out_rgb = clamp(rgb, 0.0, 1.0) * out_a;
    if (u_wipe.y > 0.001) {
        int wm = int(u_wipe.x + 0.5); float p = clamp(u_wipe.y, 0.0, 1.0);
        bool cov = (wm == 0 && v_uv.x < p) || (wm == 1 && v_uv.x > 1.0 - p)
                || (wm == 2 && v_uv.y > 1.0 - p) || (wm == 3 && v_uv.y < p)
                || (wm == 4 && length(v_uv - 0.5) * 1.4142135 > 1.0 - p);
        if (cov) { out_rgb = u_wipe_col; out_a = 1.0; }
    }
    frag_color = vec4(out_rgb, out_a);
}
"#;

pub(crate) fn screen_frag_140() -> String {
    format!("{}{}{}", SCREEN_FRAG_140_HEAD, RAIN_WET_GLSL_140, SCREEN_FRAG_140_MAIN)
}

pub(crate) const SCREEN_FRAG_120: &str = r#"#version 120
varying vec2 v_uv;
uniform sampler2D u_tex;
uniform sampler2D u_mask;
uniform int u_has_mask;
uniform vec2 u_tex_size;
uniform float u_aa;
uniform float u_time;
uniform vec4 u_misc;
uniform vec4 u_vignette;
uniform vec4 u_rain_cfg;
uniform vec4 u_wet_cfg;
uniform vec3 u_tint;
uniform vec3 u_rain_col;
uniform vec4 u_wipe;
uniform vec3 u_wipe_col;

void main() {
    vec2 px = 1.0 / max(u_tex_size, vec2(1.0));
    vec2 uv = v_uv;
    if (u_misc.w > 1.01) {
        vec2 bs = u_misc.w * px;
        uv = clamp((floor(uv / bs) + 0.5) * bs, vec2(0.0), vec2(1.0));
    }
    float mask_v = 1.0;
    if (u_has_mask == 1) { vec4 m = texture2D(u_mask, v_uv); mask_v = dot(m.rgb, vec3(0.2126, 0.7152, 0.0722)) * m.a; }
    if (u_vignette.w > 0.001 && mask_v > 0.002) {
        vec2 q = uv * vec2(32.0 / max(u_rain_cfg.x, 0.2), 3.0 / max(u_rain_cfg.x, 0.2));
        q.x += q.y * u_rain_cfg.z; q.y += u_time * 5.0 * max(u_rain_cfg.y, 0.1);
        float dx = (fract(q.x) - 0.5) * 16.0;
        if (abs(dx) < 1.0) uv.x = clamp(uv.x + dx * 0.004 * u_rain_cfg.w * mask_v, 0.0, 1.0);
    }
    vec2 near_uv = (floor(uv * u_tex_size) + 0.5) / u_tex_size;
    vec4 base = mix(texture2D(u_tex, near_uv), texture2D(u_tex, uv), u_aa);
    float out_a = base.a;
    vec3 rgb = out_a > 0.001 ? base.rgb / out_a : vec3(0.0);
    if (u_misc.y > 0.05) {
        vec2 r = u_misc.y * px;
        vec3 b = (base.rgb + texture2D(u_tex, clamp(uv + vec2(r.x, 0.0), 0.0, 1.0)).rgb + texture2D(u_tex, clamp(uv - vec2(r.x, 0.0), 0.0, 1.0)).rgb) / 3.0;
        rgb = out_a > 0.001 ? b / out_a : vec3(0.0);
    }
    if (u_misc.x > 0.001) { float l = dot(rgb, vec3(0.2126, 0.7152, 0.0722)); rgb = mix(rgb, vec3(l), u_misc.x); }
    if (u_vignette.x > 0.001) { float v = smoothstep(u_vignette.y, u_vignette.y + 0.55, length(v_uv - 0.5) * 1.4142135); rgb *= 1.0 - v * u_vignette.x; }
    if (u_vignette.z > 0.001) { rgb = mix(rgb, u_tint, u_vignette.z); }
    vec3 out_rgb = clamp(rgb, 0.0, 1.0) * out_a;
    if (u_wipe.y > 0.001) {
        int wm = int(u_wipe.x + 0.5); float p = clamp(u_wipe.y, 0.0, 1.0);
        bool cov = (wm == 0 && v_uv.x < p) || (wm == 1 && v_uv.x > 1.0 - p)
                || (wm == 2 && v_uv.y > 1.0 - p) || (wm == 3 && v_uv.y < p)
                || (wm == 4 && length(v_uv - 0.5) * 1.4142135 > 1.0 - p);
        if (cov) { out_rgb = u_wipe_col; out_a = 1.0; }
    }
    gl_FragColor = vec4(out_rgb, out_a);
}
"#;

pub(crate) const LIGHT_FRAG_140: &str = r#"#version 140
in vec2 v_uv;
uniform vec2 u_vp_size;
uniform vec3 u_ambient;
uniform int u_num_lights;
uniform vec4 u_l_pos[16];  // px_x, px_y, radius_px, intensity
uniform vec2 u_l_cone[16]; // angle_rad, cos_half_spread (-2.0 => point)
uniform vec3 u_l_col[16];
out vec4 frag_color;
void main() {
    vec2 px = v_uv * u_vp_size;
    vec3 acc = u_ambient;
    for (int i = 0; i < 16; i++) {
        if (i >= u_num_lights) break;
        vec2 dv = px - u_l_pos[i].xy;
        float dist = length(dv);
        float rad = max(u_l_pos[i].z, 1.0);
        if (dist >= rad) continue;
        float att = pow(clamp(1.0 - dist / rad, 0.0, 1.0), 1.6) * u_l_pos[i].w;
        if (u_l_cone[i].y > -1.5 && dist > 0.001) {
            vec2 ld = vec2(cos(u_l_cone[i].x), sin(u_l_cone[i].x));
            float c = dot(dv / dist, ld);
            att *= smoothstep(u_l_cone[i].y, min(1.0, u_l_cone[i].y + 0.14), c);
        }
        acc += u_l_col[i] * att;
    }
    frag_color = vec4(clamp(acc, 0.0, 1.25), 1.0);
}
"#;

pub(crate) const LIGHT_FRAG_120: &str = r#"#version 120
varying vec2 v_uv;
uniform vec2 u_vp_size;
uniform vec3 u_ambient;
uniform int u_num_lights;
uniform vec4 u_l_pos[8];
uniform vec2 u_l_cone[8];
uniform vec3 u_l_col[8];
void main() {
    vec2 px = v_uv * u_vp_size;
    vec3 acc = u_ambient;
    for (int i = 0; i < 8; i++) {
        if (i >= u_num_lights) break;
        vec2 dv = px - u_l_pos[i].xy;
        float dist = length(dv);
        float rad = max(u_l_pos[i].z, 1.0);
        float att = pow(clamp(1.0 - dist / rad, 0.0, 1.0), 1.6) * u_l_pos[i].w;
        if (u_l_cone[i].y > -1.5 && dist > 0.001) {
            vec2 ld = vec2(cos(u_l_cone[i].x), sin(u_l_cone[i].x));
            att *= smoothstep(u_l_cone[i].y, min(1.0, u_l_cone[i].y + 0.14), dot(dv / dist, ld));
        }
        acc += u_l_col[i] * att;
    }
    gl_FragColor = vec4(clamp(acc, 0.0, 1.25), 1.0);
}
"#;

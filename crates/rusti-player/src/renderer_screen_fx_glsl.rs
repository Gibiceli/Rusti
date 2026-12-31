//! GLSL sources for `screen_fx` (Post-FX + `renderScale` AA) and `lighting_2d` (`Multiply` lightmap).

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

pub(crate) const SCREEN_FRAG_140: &str = r#"#version 140
in vec2 v_uv;
uniform sampler2D u_tex;
uniform vec2 u_tex_size;
uniform float u_aa;
uniform float u_time;
uniform vec4 u_hsbc;      // brightness, hue, contrast, saturation
uniform vec4 u_misc;      // grayscale, blur_px, chromatic_px, mosaic_px
uniform vec4 u_vignette;  // strength, radius, tint_amount, rain_intensity
uniform vec3 u_tint;
uniform vec3 u_rain_col;
uniform float u_rain_scale;
uniform vec4 u_wipe;      // mode, progress, 0, 0
uniform vec3 u_wipe_col;
uniform int u_num_lights;
uniform vec4 u_light_pos[8]; // u, v, radius_uv, intensity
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

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

void main() {
    vec2 px = 1.0 / max(u_tex_size, vec2(1.0));
    vec2 uv = v_uv;
    if (u_misc.w > 1.01) {
        vec2 bs = u_misc.w * px;
        uv = clamp((floor(uv / bs) + 0.5) * bs, vec2(0.0), vec2(1.0));
    }
    vec4 base = sample_aa(uv);
    vec3 rgb = base.rgb;
    if (u_misc.y > 0.05) {
        vec2 r = u_misc.y * px;
        vec3 acc = rgb * 0.227;
        acc += (sample_aa(clamp(uv + vec2(r.x, 0.0), 0.0, 1.0)).rgb + sample_aa(clamp(uv - vec2(r.x, 0.0), 0.0, 1.0)).rgb) * 0.194;
        acc += (sample_aa(clamp(uv + vec2(0.0, r.y), 0.0, 1.0)).rgb + sample_aa(clamp(uv - vec2(0.0, r.y), 0.0, 1.0)).rgb) * 0.194;
        rgb = acc;
    }
    if (u_misc.z > 0.01) {
        vec2 off = vec2(u_misc.z * px.x, 0.0);
        rgb.r = sample_aa(clamp(uv + off, 0.0, 1.0)).r;
        rgb.b = sample_aa(clamp(uv - off, 0.0, 1.0)).b;
    }
    rgb = apply_hsbc(rgb, u_hsbc);
    if (u_misc.x > 0.001) { rgb = mix(rgb, vec3(dot(rgb, LUMA)), clamp(u_misc.x, 0.0, 1.0)); }
    if (u_vignette.w > 0.001) {
        float sc = max(u_rain_scale, 0.2);
        vec2 gv = uv * vec2(32.0 * sc, 6.0 * sc);
        gv.x += gv.y * 0.35;
        gv.y += u_time * 7.5;
        float col_id = floor(gv.x);
        vec2 fv = fract(gv);
        float rnd = hash21(vec2(col_id, floor(gv.y)));
        float drop = smoothstep(0.18, 0.0, abs(fv.x - 0.5)) * smoothstep(0.0, 0.85, fv.y) * step(0.58, rnd);
        vec3 rcol = u_rain_col;
        for (int i = 0; i < 8; i++) {
            if (i >= u_num_lights) break;
            float d = length(uv - u_light_pos[i].xy);
            float att = clamp(1.0 - d / max(u_light_pos[i].z, 0.001), 0.0, 1.0);
            rcol += u_light_col[i] * att * att * u_light_pos[i].w * 0.7;
        }
        rgb += rcol * drop * u_vignette.w * 0.55;
    }
    if (u_vignette.x > 0.001) {
        float d = length(v_uv - 0.5) * 1.4142135;
        float v = smoothstep(u_vignette.y, u_vignette.y + 0.55, d);
        rgb *= 1.0 - v * u_vignette.x;
    }
    if (u_vignette.z > 0.001) { rgb = mix(rgb, u_tint, u_vignette.z); }
    if (u_wipe.y > 0.001) {
        int wm = int(u_wipe.x + 0.5); float p = clamp(u_wipe.y, 0.0, 1.0);
        bool cov = (wm == 0 && v_uv.x < p) || (wm == 1 && v_uv.x > 1.0 - p)
                || (wm == 2 && v_uv.y > 1.0 - p) || (wm == 3 && v_uv.y < p)
                || (wm == 4 && length(v_uv - 0.5) * 1.4142135 > 1.0 - p);
        if (cov) { rgb = u_wipe_col; }
    }
    frag_color = vec4(clamp(rgb, 0.0, 1.0), base.a);
}
"#;

pub(crate) const SCREEN_FRAG_120: &str = r#"#version 120
varying vec2 v_uv;
uniform sampler2D u_tex;
uniform vec2 u_tex_size;
uniform float u_aa;
uniform vec4 u_misc;
uniform vec4 u_vignette;
uniform vec3 u_tint;
void main() {
    vec2 near_uv = (floor(v_uv * u_tex_size) + 0.5) / u_tex_size;
    vec4 base = mix(texture2D(u_tex, near_uv), texture2D(u_tex, v_uv), u_aa);
    vec3 rgb = base.rgb;
    if (u_misc.x > 0.001) { float l = dot(rgb, vec3(0.2126, 0.7152, 0.0722)); rgb = mix(rgb, vec3(l), u_misc.x); }
    if (u_vignette.x > 0.001) { float v = smoothstep(u_vignette.y, u_vignette.y + 0.55, length(v_uv - 0.5) * 1.4142135); rgb *= 1.0 - v * u_vignette.x; }
    if (u_vignette.z > 0.001) { rgb = mix(rgb, u_tint, u_vignette.z); }
    gl_FragColor = vec4(clamp(rgb, 0.0, 1.0), base.a);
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
uniform vec3 u_l_col[8];
void main() {
    vec2 px = v_uv * u_vp_size;
    vec3 acc = u_ambient;
    for (int i = 0; i < 8; i++) {
        if (i >= u_num_lights) break;
        float dist = length(px - u_l_pos[i].xy);
        float att = pow(clamp(1.0 - dist / max(u_l_pos[i].z, 1.0), 0.0, 1.0), 1.6) * u_l_pos[i].w;
        acc += u_l_col[i] * att;
    }
    gl_FragColor = vec4(clamp(acc, 0.0, 1.25), 1.0);
}
"#;

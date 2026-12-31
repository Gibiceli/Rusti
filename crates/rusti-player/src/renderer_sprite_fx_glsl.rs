//! GLSL uber shader sources for `sprite_fx` (`#version 140` + complete `#version 120` fallback).
//! Modes: 1=AdjustColor, 2=RimLight/DropShadow, 3=Outline, 4=HSV, 5=Grayscale, 6=Mosaic, 7=Wiggle, 8=Mask.

pub(crate) const FX_VERT_140: &str = r#"#version 140
in vec2 a_pos; in vec2 a_uv; in vec4 a_tint_alpha; in vec4 a_flash;
uniform vec4 u_cb_rect;
out vec2 v_uv; out vec4 v_tint_alpha; out vec4 v_flash;
void main() {
    vec2 ndc = vec2(((a_pos.x - u_cb_rect.x) / u_cb_rect.z) * 2.0 - 1.0, 1.0 - ((a_pos.y - u_cb_rect.y) / u_cb_rect.w) * 2.0);
    gl_Position = vec4(ndc, 0.0, 1.0);
    v_uv = a_uv; v_tint_alpha = a_tint_alpha; v_flash = a_flash;
}
"#;

pub(crate) const FX_FRAG_140: &str = r#"#version 140
in vec2 v_uv; in vec4 v_tint_alpha; in vec4 v_flash;
uniform sampler2D u_tex;
uniform int u_mode; uniform int u_blend_kind; uniform int u_rotated;
uniform vec2 u_tex_size; uniform vec4 u_frame_bounds;
uniform vec4 u_p0; uniform vec4 u_p1; uniform vec3 u_color; uniform float u_time;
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

vec3 rgb2hsv(vec3 c) {
    vec4 K = vec4(0.0, -1.0/3.0, 2.0/3.0, -1.0);
    vec4 p = mix(vec4(c.bg, K.wz), vec4(c.gb, K.xy), step(c.b, c.g));
    vec4 q = mix(vec4(p.xyw, c.r), vec4(c.r, p.yzx), step(p.x, c.r));
    float d = q.x - min(q.w, q.y);
    return vec3(abs(q.z + (q.w - q.y) / (6.0 * d + 1e-10)), d / (q.x + 1e-10), q.x);
}

vec3 hsv2rgb(vec3 c) {
    vec4 K = vec4(1.0, 2.0/3.0, 1.0/3.0, 3.0);
    vec3 p = abs(fract(c.xxx + K.xyz) * 6.0 - K.www);
    return c.z * mix(K.xxx, clamp(p - K.xxx, 0.0, 1.0), c.y);
}

float sample_a(vec2 uv) {
    if (uv.x < u_frame_bounds.x || uv.y < u_frame_bounds.y || uv.x > u_frame_bounds.z || uv.y > u_frame_bounds.w) return 0.0;
    return texture(u_tex, uv).a;
}
vec2 frame_offset(vec2 o_px, vec2 px) { return u_rotated != 0 ? vec2(-o_px.y * px.x, o_px.x * px.y) : o_px * px; }
vec2 to_local(vec2 n) { return u_rotated != 0 ? vec2(n.y, 1.0 - n.x) : n; }
vec2 from_local(vec2 l) { return u_rotated != 0 ? vec2(1.0 - l.y, l.x) : l; }

void main() {
    vec2 px = 1.0 / max(u_tex_size, vec2(1.0));
    vec2 uv = v_uv;
    if (u_mode == 6) {
        vec2 bs = max(u_p0.x, 1.0) * px;
        uv = clamp(u_frame_bounds.xy + (floor((uv - u_frame_bounds.xy) / bs) + 0.5) * bs, u_frame_bounds.xy, u_frame_bounds.zw);
    } else if (u_mode == 7) {
        int wm = int(u_p0.x + 0.5); float sp = u_p0.y; float fr = u_p0.z; float am = u_p0.w;
        vec2 fsz = max(u_frame_bounds.zw - u_frame_bounds.xy, vec2(1e-4));
        vec2 luv = to_local((uv - u_frame_bounds.xy) / fsz); float t = u_time * sp;
        if (wm == 0) { luv.x += sin(luv.y * fr + t) * am; luv.y += cos(luv.x * fr + t) * am; }
        else if (wm == 1) { luv.x += sin(luv.y * fr + t) * am; }
        else if (wm == 2) { luv.x += sin(luv.y * fr + t) * am * 0.6; }
        else if (wm == 3) { luv.y += sin(luv.x * fr + t) * am * 0.6; }
        else { luv.y += sin(luv.x * fr + t) * am * luv.x; }
        uv = clamp(u_frame_bounds.xy + from_local(luv) * fsz, u_frame_bounds.xy, u_frame_bounds.zw);
    }
    vec4 tex = texture(u_tex, uv); vec3 rgb = tex.rgb; float alpha = tex.a;
    if (u_mode == 1) { rgb = apply_hsbc(rgb, u_p0); }
    else if (u_mode == 2) {
        rgb = apply_hsbc(rgb, u_p1);
        float ang = radians(u_p0.x); float dist = u_p0.y; float str = u_p0.z; float thr = u_p0.w;
        float luma = dot(tex.rgb, LUMA);
        float dl = abs(dot(texture(u_tex, clamp(uv + frame_offset(vec2(1.0, 0.0), px), u_frame_bounds.xy, u_frame_bounds.zw)).rgb, LUMA) - luma)
                 + abs(dot(texture(u_tex, clamp(uv + frame_offset(vec2(0.0, 1.0), px), u_frame_bounds.xy, u_frame_bounds.zw)).rgb, LUMA) - luma);
        float inten = smoothstep(thr - dl, thr + dl + 0.001, luma);
        float sh_a = sample_a(uv + frame_offset(vec2(dist * cos(ang), -dist * sin(ang)), px));
        rgb += u_color * ((1.0 - (sh_a * str)) * inten);
    } else if (u_mode == 3 && alpha <= 0.05) {
        vec2 ox = frame_offset(vec2(u_p0.x, 0.0), px); vec2 oy = frame_offset(vec2(0.0, u_p0.x), px);
        float hit = max(max(sample_a(uv + ox), sample_a(uv - ox)), max(sample_a(uv + oy), sample_a(uv - oy)));
        if (hit > 0.05) { rgb = u_color; alpha = hit; }
    } else if (u_mode == 4) {
        vec3 h = rgb2hsv(rgb); h.x = fract(h.x + u_p0.x); h.y = clamp(h.y * u_p0.y, 0.0, 1.0); h.z = max(h.z * u_p0.z, 0.0);
        rgb = hsv2rgb(h);
    } else if (u_mode == 5) { rgb = mix(rgb, vec3(dot(rgb, LUMA)), clamp(u_p0.x, 0.0, 1.0)); }
    else if (u_mode == 8) {
        int mm = int(u_p0.x + 0.5); float cut = clamp(u_p0.y, 0.0, 1.0);
        vec2 fsz = max(u_frame_bounds.zw - u_frame_bounds.xy, vec2(1e-4));
        vec2 luv = to_local((uv - u_frame_bounds.xy) / fsz);
        bool drop_px = (mm == 0 && luv.x < cut) || (mm == 1 && luv.x > 1.0 - cut)
                    || (mm == 2 && luv.y < cut) || (mm == 3 && luv.y > 1.0 - cut)
                    || (mm == 4 && atan(luv.y, max(luv.x, 1e-4)) > cut * 1.5707963);
        if (drop_px) alpha = 0.0;
    }
    vec3 final_rgb = mix(clamp(rgb, 0.0, 1.0) * v_tint_alpha.rgb, v_flash.rgb, v_flash.a);
    float final_a = alpha * v_tint_alpha.a;
    if (u_blend_kind == 1) frag_color = vec4(mix(vec3(1.0), final_rgb, final_a), final_a);
    else if (u_blend_kind == 2) frag_color = vec4(final_rgb * final_a, final_a);
    else frag_color = vec4(final_rgb, final_a);
}
"#;

pub(crate) const FX_VERT_120: &str = r#"#version 120
attribute vec2 a_pos; attribute vec2 a_uv; attribute vec4 a_tint_alpha; attribute vec4 a_flash;
uniform vec4 u_cb_rect;
varying vec2 v_uv; varying vec4 v_tint_alpha; varying vec4 v_flash;
void main() {
    vec2 ndc = vec2(((a_pos.x - u_cb_rect.x) / u_cb_rect.z) * 2.0 - 1.0, 1.0 - ((a_pos.y - u_cb_rect.y) / u_cb_rect.w) * 2.0);
    gl_Position = vec4(ndc, 0.0, 1.0);
    v_uv = a_uv; v_tint_alpha = a_tint_alpha; v_flash = a_flash;
}
"#;

pub(crate) const FX_FRAG_120: &str = r#"#version 120
varying vec2 v_uv; varying vec4 v_tint_alpha; varying vec4 v_flash;
uniform sampler2D u_tex;
uniform int u_mode; uniform int u_blend_kind; uniform int u_rotated;
uniform vec2 u_tex_size; uniform vec4 u_frame_bounds;
uniform vec4 u_p0; uniform vec4 u_p1; uniform vec3 u_color; uniform float u_time;

vec3 apply_hsbc(vec3 col, vec4 hsbc) {
    float br = hsbc.x / 255.0; float h = radians(hsbc.y);
    float c_val = 1.0 + (hsbc.z / 100.0);
    float sat = 1.0 + ((hsbc.w > 0.0 ? hsbc.w * 3.0 : hsbc.w) / 100.0);
    float cs = cos(h); float sn = sin(h);
    vec3 bh = vec3(
        dot(col + br, vec3(0.299 + 0.701 * cs - 0.299 * sn, 0.587 - 0.587 * cs - 0.587 * sn, 0.114 - 0.114 * cs + 0.886 * sn)),
        dot(col + br, vec3(0.299 - 0.299 * cs + 0.143 * sn, 0.587 + 0.413 * cs + 0.140 * sn, 0.114 - 0.114 * cs - 0.283 * sn)),
        dot(col + br, vec3(0.299 - 0.299 * cs - 0.701 * sn, 0.587 - 0.587 * cs + 0.587 * sn, 0.114 + 0.886 * cs + 0.114 * sn))
    );
    vec3 cc = (bh - 0.25) * c_val + 0.25;
    return mix(vec3(dot(cc, vec3(0.2126, 0.7152, 0.0722))), cc, sat);
}
vec3 rgb2hsv(vec3 c) {
    vec4 K = vec4(0.0, -1.0/3.0, 2.0/3.0, -1.0);
    vec4 p = mix(vec4(c.bg, K.wz), vec4(c.gb, K.xy), step(c.b, c.g));
    vec4 q = mix(vec4(p.xyw, c.r), vec4(c.r, p.yzx), step(p.x, c.r));
    float d = q.x - min(q.w, q.y);
    return vec3(abs(q.z + (q.w - q.y) / (6.0 * d + 1e-10)), d / (q.x + 1e-10), q.x);
}
vec3 hsv2rgb(vec3 c) {
    vec4 K = vec4(1.0, 2.0/3.0, 1.0/3.0, 3.0);
    vec3 p = abs(fract(c.xxx + K.xyz) * 6.0 - K.www);
    return c.z * mix(K.xxx, clamp(p - K.xxx, 0.0, 1.0), c.y);
}
float sample_a(vec2 uv) {
    if (uv.x < u_frame_bounds.x || uv.y < u_frame_bounds.y || uv.x > u_frame_bounds.z || uv.y > u_frame_bounds.w) return 0.0;
    return texture2D(u_tex, uv).a;
}
vec2 frame_offset(vec2 o_px, vec2 px) { return u_rotated != 0 ? vec2(-o_px.y * px.x, o_px.x * px.y) : o_px * px; }
vec2 to_local(vec2 n) { return u_rotated != 0 ? vec2(n.y, 1.0 - n.x) : n; }
vec2 from_local(vec2 l) { return u_rotated != 0 ? vec2(1.0 - l.y, l.x) : l; }

void main() {
    vec2 px = 1.0 / max(u_tex_size, vec2(1.0)); vec2 uv = v_uv;
    if (u_mode == 6) {
        vec2 bs = max(u_p0.x, 1.0) * px;
        uv = clamp(u_frame_bounds.xy + (floor((uv - u_frame_bounds.xy) / bs) + 0.5) * bs, u_frame_bounds.xy, u_frame_bounds.zw);
    } else if (u_mode == 7) {
        int wm = int(u_p0.x + 0.5); float sp = u_p0.y; float fr = u_p0.z; float am = u_p0.w;
        vec2 fsz = max(u_frame_bounds.zw - u_frame_bounds.xy, vec2(1e-4));
        vec2 luv = to_local((uv - u_frame_bounds.xy) / fsz); float t = u_time * sp;
        if (wm == 0) { luv.x += sin(luv.y * fr + t) * am; luv.y += cos(luv.x * fr + t) * am; }
        else if (wm == 1) { luv.x += sin(luv.y * fr + t) * am; }
        else if (wm == 2) { luv.x += sin(luv.y * fr + t) * am * 0.6; }
        else if (wm == 3) { luv.y += sin(luv.x * fr + t) * am * 0.6; }
        else { luv.y += sin(luv.x * fr + t) * am * luv.x; }
        uv = clamp(u_frame_bounds.xy + from_local(luv) * fsz, u_frame_bounds.xy, u_frame_bounds.zw);
    }
    vec4 tex = texture2D(u_tex, uv); vec3 rgb = tex.rgb; float alpha = tex.a;
    if (u_mode == 1) { rgb = apply_hsbc(rgb, u_p0); }
    else if (u_mode == 2) {
        rgb = apply_hsbc(rgb, u_p1); float ang = radians(u_p0.x);
        vec2 chk = uv + frame_offset(vec2(u_p0.y * cos(ang), -u_p0.y * sin(ang)), px);
        float luma = dot(tex.rgb, vec3(0.2126, 0.7152, 0.0722));
        rgb += u_color * ((1.0 - sample_a(chk) * u_p0.z) * smoothstep(u_p0.w - 0.05, u_p0.w + 0.05, luma));
    } else if (u_mode == 3 && alpha <= 0.05) {
        vec2 ox = frame_offset(vec2(u_p0.x, 0.0), px); vec2 oy = frame_offset(vec2(0.0, u_p0.x), px);
        float hit = max(max(sample_a(uv + ox), sample_a(uv - ox)), max(sample_a(uv + oy), sample_a(uv - oy)));
        if (hit > 0.05) { rgb = u_color; alpha = hit; }
    } else if (u_mode == 4) {
        vec3 h = rgb2hsv(rgb); h.x = fract(h.x + u_p0.x); h.y = clamp(h.y * u_p0.y, 0.0, 1.0); h.z = max(h.z * u_p0.z, 0.0);
        rgb = hsv2rgb(h);
    } else if (u_mode == 5) { rgb = mix(rgb, vec3(dot(rgb, vec3(0.2126, 0.7152, 0.0722))), clamp(u_p0.x, 0.0, 1.0)); }
    else if (u_mode == 8) {
        int mm = int(u_p0.x + 0.5); float cut = clamp(u_p0.y, 0.0, 1.0);
        vec2 fsz = max(u_frame_bounds.zw - u_frame_bounds.xy, vec2(1e-4));
        vec2 luv = to_local((uv - u_frame_bounds.xy) / fsz);
        bool drop_px = (mm == 0 && luv.x < cut) || (mm == 1 && luv.x > 1.0 - cut)
                    || (mm == 2 && luv.y < cut) || (mm == 3 && luv.y > 1.0 - cut)
                    || (mm == 4 && atan(luv.y, max(luv.x, 1e-4)) > cut * 1.5707963);
        if (drop_px) alpha = 0.0;
    }
    vec3 final_rgb = mix(clamp(rgb, 0.0, 1.0) * v_tint_alpha.rgb, v_flash.rgb, v_flash.a);
    float final_a = alpha * v_tint_alpha.a;
    if (u_blend_kind == 1) gl_FragColor = vec4(mix(vec3(1.0), final_rgb, final_a), final_a);
    else if (u_blend_kind == 2) gl_FragColor = vec4(final_rgb * final_a, final_a);
    else gl_FragColor = vec4(final_rgb, final_a);
}
"#;

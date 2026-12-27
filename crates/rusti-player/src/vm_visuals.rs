use crate::vm::RustiEngine;
use crate::vm_math::parse_rgb_hex;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Parses `looks_set_antialiasing` mode (`on`/`activado`/`true`/`1` vs `off`/`desactivado`/`false`/`0`).
pub fn parse_antialiasing_flag(raw: &Value, fallback: bool) -> bool {
    match raw {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "on" | "activado" | "activar" | "true" | "1" | "si" | "sí" | "yes"
            | "smooth" | "suave" | "suavizado" | "linear" => true,
            "off" | "desactivado" | "desactivar" | "false" | "0" | "no"
            | "pixel" | "pixel_perfect" | "pixel perfect" | "nearest" | "nitido" | "nítido" => false,
            _ => fallback,
        },
        _ => fallback,
    }
}

/// Effective texture filter for object `tpl_idx`, respecting explicit `.rml` `settings.smooth`.
#[inline]
pub fn effective_sprite_smooth(project: &crate::project::RustiProject, tpl_idx: usize, runtime_smooth: bool) -> bool {
    match project.objects.get(tpl_idx).and_then(|o| o.rml_sprite.as_ref()).map(|r| r.settings.smooth) {
        Some(crate::rml::RmlSmooth::True) => true,
        Some(crate::rml::RmlSmooth::False) => false,
        _ => runtime_smooth,
    }
}

/// Convierte un color `#RRGGBB`, `#RGB`, `RRGGBB`, `0xRRGGBB` o entero `0xRRGGBB` a RGB `[0.0..=1.0; 3]`.
pub fn parse_color_rgb_unit(raw: &Value) -> [f32; 3] {
    let rgb = match raw {
        Value::Number(n) => {
            let v = n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0).round() as u64)).unwrap_or(0xFFFFFF);
            (((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
        }
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                (255, 255, 255)
            } else if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                if let Ok(v) = u32::from_str_radix(hex.trim(), 16) {
                    (((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
                } else {
                    parse_rgb_hex(hex)
                }
            } else if t.starts_with('#') || t.chars().all(|c| c.is_ascii_hexdigit()) {
                parse_rgb_hex(t)
            } else if let Ok(v) = t.parse::<u32>() {
                (((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
            } else {
                (255, 255, 255)
            }
        }
        _ => (255, 255, 255),
    };
    [rgb.0 as f32 / 255.0, rgb.1 as f32 / 255.0, rgb.2 as f32 / 255.0]
}

/// Calcula los 4 vértices `(screen_x, screen_y, u, v)` de un sprite aplicando `size_pct`,
/// `scale_x`/`scale_y` (incluyendo flip con valores negativos), pivote y cámara.
#[allow(clippy::too_many_arguments)]
pub fn compute_sprite_quad(
    world_w: f32,
    world_h: f32,
    pivot_x: f32,
    pivot_y: f32,
    size_pct: f32,
    scale_x: f32,
    scale_y: f32,
    flip_x_lr: bool,
    screen_x: f32,
    screen_y: f32,
    angle_rad: f32,
    cam_scale: f32,
    base_scale: f32,
) -> [(f32, f32, f32, f32); 4] {
    let base = (size_pct / 100.0) * cam_scale * base_scale;
    let sx = base * scale_x * if flip_x_lr { -1.0 } else { 1.0 };
    let sy = base * scale_y;
    let (sin, cos) = angle_rad.sin_cos();
    let map = |lx: f32, ly: f32, u: f32, v: f32| {
        let rx = lx * sx;
        let ry = ly * sy;
        (screen_x + rx * cos - ry * sin, screen_y + rx * sin + ry * cos, u, v)
    };
    [
        map(-pivot_x, -pivot_y, 0.0, 0.0),
        map(world_w - pivot_x, -pivot_y, 1.0, 0.0),
        map(world_w - pivot_x, world_h - pivot_y, 1.0, 1.0),
        map(-pivot_x, world_h - pivot_y, 0.0, 1.0),
    ]
}

/// Fast-path axis-aligned que evita `sin_cos()` cuando la rotación efectiva es exactamente `0.0`.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn compute_sprite_quad_fast(
    world_w: f32, world_h: f32, pivot_x: f32, pivot_y: f32,
    size_pct: f32, scale_x: f32, scale_y: f32, flip_x_lr: bool,
    screen_x: f32, screen_y: f32, angle_rad: f32,
    cam_scale: f32, base_scale: f32,
) -> [(f32, f32, f32, f32); 4] {
    if angle_rad == 0.0 {
        let base = (size_pct / 100.0) * cam_scale * base_scale;
        let sx = base * scale_x * if flip_x_lr { -1.0 } else { 1.0 };
        let sy = base * scale_y;
        let x0 = screen_x + (-pivot_x) * sx;
        let x1 = screen_x + (world_w - pivot_x) * sx;
        let y0 = screen_y + (-pivot_y) * sy;
        let y1 = screen_y + (world_h - pivot_y) * sy;
        return [(x0, y0, 0.0, 0.0), (x1, y0, 1.0, 0.0), (x1, y1, 1.0, 1.0), (x0, y1, 0.0, 1.0)];
    }
    compute_sprite_quad(
        world_w, world_h, pivot_x, pivot_y, size_pct, scale_x, scale_y, flip_x_lr,
        screen_x, screen_y, angle_rad, cam_scale, base_scale,
    )
}

/// Computes a sprite quad for an atlas/strip frame with arbitrary 4-corner UVs, active frame pivot,
/// and `+Y up` trim offset. Scales and rotates offsets alongside the sprite to prevent flip/rotation jitter.
#[allow(clippy::too_many_arguments)]
pub fn compute_sprite_quad_with_uv(
    draw_size: (f32, f32),
    logical_size: (f32, f32),
    trim_offset_local: (f32, f32),
    uv_corners: [[f32; 2]; 4],
    pivot_x: f32,
    pivot_y: f32,
    size_pct: f32,
    scale_x: f32,
    scale_y: f32,
    flip_x_lr: bool,
    screen_x: f32,
    screen_y: f32,
    angle_rad: f32,
    cam_scale: f32,
    base_scale: f32,
) -> [(f32, f32, f32, f32); 4] {
    let base = (size_pct / 100.0) * cam_scale * base_scale;
    let sx = base * scale_x * if flip_x_lr { -1.0 } else { 1.0 };
    let sy = base * scale_y;
    let ox = (logical_size.0 * 0.5 - pivot_x) + trim_offset_local.0;
    let oy = (logical_size.1 * 0.5 - pivot_y) - trim_offset_local.1;
    let (hw, hh) = (draw_size.0 * 0.5, draw_size.1 * 0.5);
    let [uv0, uv1, uv2, uv3] = uv_corners;
    if angle_rad == 0.0 {
        let x0 = screen_x + (ox - hw) * sx;
        let x1 = screen_x + (ox + hw) * sx;
        let y0 = screen_y + (oy - hh) * sy;
        let y1 = screen_y + (oy + hh) * sy;
        return [
            (x0, y0, uv0[0], uv0[1]),
            (x1, y0, uv1[0], uv1[1]),
            (x1, y1, uv2[0], uv2[1]),
            (x0, y1, uv3[0], uv3[1]),
        ];
    }
    let (sin, cos) = angle_rad.sin_cos();
    let map = |lx: f32, ly: f32, uv: [f32; 2]| {
        let rx = lx * sx;
        let ry = ly * sy;
        (screen_x + rx * cos - ry * sin, screen_y + rx * sin + ry * cos, uv[0], uv[1])
    };
    [
        map(ox - hw, oy - hh, uv0),
        map(ox + hw, oy - hh, uv1),
        map(ox + hw, oy + hh, uv2),
        map(ox - hw, oy + hh, uv3),
    ]
}

impl RustiEngine {
    pub(crate) fn step_visual_timers(&mut self, dt: f32) {
        for inst in self.pool.items.values_mut() {
            if inst.flash_timer <= 0.0 { continue; }
            inst.flash_timer = (inst.flash_timer - dt).max(0.0);
            inst.flash_amount = if inst.flash_timer > 0.0 && inst.flash_duration > 1e-5 {
                (inst.flash_timer / inst.flash_duration).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }

    pub(crate) fn try_exec_visual_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "looks_set_alpha" => {
                let pct = self.eval_num_input(inst_id, inputs, "ALPHA", 100.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.alpha = (pct / 100.0).clamp(0.0, 1.0);
                }
            }
            "looks_set_scale_xy" => {
                let sx = self.eval_num_input(inst_id, inputs, "SCALE_X", 1.0);
                let sy = self.eval_num_input(inst_id, inputs, "SCALE_Y", 1.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.scale_x = if sx.is_finite() { sx } else { 1.0 };
                    sp.scale_y = if sy.is_finite() { sy } else { 1.0 };
                }
            }
            "looks_set_tint" => {
                let raw = self.eval_value_input(inst_id, inputs, "COLOR");
                let rgb = parse_color_rgb_unit(&raw);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.tint = rgb;
                }
            }
            "looks_clear_tint" => {
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.tint = [1.0, 1.0, 1.0];
                }
            }
            "looks_set_flash" => {
                let pct = self.eval_num_input(inst_id, inputs, "AMOUNT", 100.0);
                let raw = self.eval_value_input(inst_id, inputs, "COLOR");
                let rgb = parse_color_rgb_unit(&raw);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.flash_color = rgb;
                    sp.flash_amount = (pct / 100.0).clamp(0.0, 1.0);
                    sp.flash_timer = 0.0;
                    sp.flash_duration = 0.0;
                }
            }
            "looks_trigger_flash" => {
                let dur = self.eval_num_input(inst_id, inputs, "DURATION", 0.15);
                let raw = self.eval_value_input(inst_id, inputs, "COLOR");
                let rgb = parse_color_rgb_unit(&raw);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.flash_color = rgb;
                    if dur.is_finite() && dur > 0.0 {
                        sp.flash_duration = dur;
                        sp.flash_timer = dur;
                        sp.flash_amount = 1.0;
                    } else {
                        sp.flash_duration = 0.0;
                        sp.flash_timer = 0.0;
                        sp.flash_amount = 0.0;
                    }
                }
            }
            "looks_set_blend_mode" => {
                let mode = self.eval_str_input(inst_id, inputs, "MODE");
                let parsed = crate::draw_2d::BlendMode::from_str_lossy(&mode);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.blend_mode = parsed;
                }
            }
            "looks_set_smooth_textures" => {
                let raw = self.eval_value_input(inst_id, inputs, "SMOOTH");
                self.set_smooth_textures(crate::draw_2d::parse_bool_flag(&raw, true));
            }
            "looks_set_antialiasing" => {
                let raw = self.eval_value_input(inst_id, inputs, "MODE");
                let smooth = parse_antialiasing_flag(&raw, self.smooth_textures_runtime);
                self.set_smooth_textures(smooth);
            }
            "looks_set_nineslice" => {
                let l = self.eval_num_input(inst_id, inputs, "L", 8.0);
                let r = self.eval_num_input(inst_id, inputs, "R", 8.0);
                let t = self.eval_num_input(inst_id, inputs, "T", 8.0);
                let b = self.eval_num_input(inst_id, inputs, "B", 8.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.nine_slice = Some(crate::nineslice::NineSlice::new(l, r, t, b));
                }
            }
            "looks_clear_nineslice" => {
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.nine_slice = None;
                }
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn try_eval_visual_reporter(&self, inst_id: u64, opcode: &str) -> Option<Value> {
        let sp = self.pool.items.get(&inst_id)?;
        match opcode {
            "looks_alpha" => Some(json!(sp.alpha * 100.0)),
            "looks_scale_x" => Some(json!(sp.scale_x)),
            "looks_scale_y" => Some(json!(sp.scale_y)),
            "looks_blend_mode" => Some(json!(sp.blend_mode.as_str())),
            "looks_get_antialiasing" => Some(json!(self.smooth_textures_runtime)),
            _ => None,
        }
    }
}


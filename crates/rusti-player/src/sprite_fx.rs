//! Per-sprite GPU shader state (`sprite_fx` extension), modeled after FNF's shader suite:
//! `AdjustColor`, `RimLight`/`DropShadow` (with `u_frame_bounds` atlas support), `Outline`/`Stroke`,
//! `HSV`, `Grayscale`, `Mosaic`, `Wiggle`, `Mask` (`left`/`right`/`top`/`bottom`/`angle`), and `Custom` GLSL.

use crate::vm::RustiEngine;
use crate::vm_visuals::parse_color_rgb_unit;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum SpriteFxMode {
    None,
    AdjustColor { brightness: f32, hue: f32, contrast: f32, saturation: f32 },
    RimLight {
        color: [f32; 3], angle_deg: f32, distance: f32, strength: f32, threshold: f32,
        brightness: f32, hue: f32, contrast: f32, saturation: f32,
    },
    Outline { color: [f32; 3], size_px: f32 },
    Hsv { hue: f32, saturation: f32, value: f32 },
    Grayscale { amount: f32 },
    Mosaic { block_size: f32 },
    Wiggle { mode: i32, speed: f32, freq: f32, amplitude: f32 },
    Mask { mode: i32, amount: f32 },
    Custom { key: String, frag_src: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpriteFxState {
    pub mode: SpriteFxMode,
    pub params: [f32; 4],
    pub color: [f32; 3],
}

impl Default for SpriteFxState {
    fn default() -> Self {
        Self { mode: SpriteFxMode::None, params: [0.0; 4], color: [1.0; 3] }
    }
}

/// GPU-ready packed uniform snapshot pushed into `BatchList::fx_items`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpriteFxDraw {
    pub mode_id: i32,
    pub frame_bounds: [f32; 4],
    pub rotated: bool,
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub color: [f32; 3],
    pub custom_key: Option<String>,
    pub custom_frag: Option<String>,
}

#[inline]
fn fin(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

pub fn parse_wiggle_mode(raw: &str) -> i32 {
    match raw.trim().to_ascii_lowercase().as_str() {
        "wavy" | "onda" | "1" => 1,
        "heat_h" | "heat_wave_horizontal" | "calor_h" | "2" => 2,
        "heat_v" | "heat_wave_vertical" | "calor_v" | "3" => 3,
        "flag" | "bandera" | "4" => 4,
        _ => 0, // dreamy
    }
}

pub fn parse_mask_mode(raw: &str) -> i32 {
    match raw.trim().to_ascii_lowercase().as_str() {
        "right" | "derecha" | "1" => 1,
        "top" | "arriba" | "2" => 2,
        "bottom" | "abajo" | "3" => 3,
        "angle" | "angulo" | "ángulo" | "4" => 4,
        _ => 0, // left
    }
}

pub fn pack_sprite_fx_draw(fx: &SpriteFxState, frame_bounds: [f32; 4]) -> SpriteFxDraw {
    pack_sprite_fx_draw_ex(fx, frame_bounds, false)
}

pub fn pack_sprite_fx_draw_ex(fx: &SpriteFxState, frame_bounds: [f32; 4], rotated: bool) -> SpriteFxDraw {
    let fb = [
        fin(frame_bounds[0], 0.0).clamp(0.0, 1.0),
        fin(frame_bounds[1], 0.0).clamp(0.0, 1.0),
        fin(frame_bounds[2], 1.0).clamp(0.0, 1.0),
        fin(frame_bounds[3], 1.0).clamp(0.0, 1.0),
    ];
    match &fx.mode {
        SpriteFxMode::None => SpriteFxDraw { mode_id: 0, frame_bounds: fb, rotated, p0: [0.0; 4], p1: [0.0; 4], color: [1.0; 3], custom_key: None, custom_frag: None },
        SpriteFxMode::AdjustColor { brightness, hue, contrast, saturation } => SpriteFxDraw {
            mode_id: 1, frame_bounds: fb, rotated,
            p0: [*brightness, *hue, *contrast, *saturation], p1: [0.0; 4], color: [1.0; 3],
            custom_key: None, custom_frag: None,
        },
        SpriteFxMode::RimLight { color, angle_deg, distance, strength, threshold, brightness, hue, contrast, saturation } => SpriteFxDraw {
            mode_id: 2, frame_bounds: fb, rotated,
            p0: [*angle_deg, *distance, *strength, *threshold],
            p1: [*brightness, *hue, *contrast, *saturation],
            color: *color, custom_key: None, custom_frag: None,
        },
        SpriteFxMode::Outline { color, size_px } => SpriteFxDraw {
            mode_id: 3, frame_bounds: fb, rotated,
            p0: [*size_px, 0.0, 0.0, 0.0], p1: [0.0; 4], color: *color,
            custom_key: None, custom_frag: None,
        },
        SpriteFxMode::Hsv { hue, saturation, value } => SpriteFxDraw {
            mode_id: 4, frame_bounds: fb, rotated,
            p0: [*hue, *saturation, *value, 0.0], p1: [0.0; 4], color: [1.0; 3],
            custom_key: None, custom_frag: None,
        },
        SpriteFxMode::Grayscale { amount } => SpriteFxDraw {
            mode_id: 5, frame_bounds: fb, rotated,
            p0: [*amount, 0.0, 0.0, 0.0], p1: [0.0; 4], color: [1.0; 3],
            custom_key: None, custom_frag: None,
        },
        SpriteFxMode::Mosaic { block_size } => SpriteFxDraw {
            mode_id: 6, frame_bounds: fb, rotated,
            p0: [*block_size, 0.0, 0.0, 0.0], p1: [0.0; 4], color: [1.0; 3],
            custom_key: None, custom_frag: None,
        },
        SpriteFxMode::Wiggle { mode, speed, freq, amplitude } => SpriteFxDraw {
            mode_id: 7, frame_bounds: fb, rotated,
            p0: [*mode as f32, *speed, *freq, *amplitude], p1: [0.0; 4], color: [1.0; 3],
            custom_key: None, custom_frag: None,
        },
        SpriteFxMode::Mask { mode, amount } => SpriteFxDraw {
            mode_id: 8, frame_bounds: fb, rotated,
            p0: [*mode as f32, *amount, 0.0, 0.0], p1: [0.0; 4], color: [1.0; 3],
            custom_key: None, custom_frag: None,
        },
        SpriteFxMode::Custom { key, frag_src } => SpriteFxDraw {
            mode_id: 9, frame_bounds: fb, rotated,
            p0: fx.params, p1: [0.0; 4], color: fx.color,
            custom_key: Some(key.clone()), custom_frag: Some(frag_src.clone()),
        },
    }
}

/// Computes axis-aligned UV bounds `[u0, v0, u1, v1]` from a sprite quad.
pub fn quad_uv_bounds(quad: &[(f32, f32, f32, f32); 4]) -> [f32; 4] {
    let mut u0 = f32::INFINITY;
    let mut v0 = f32::INFINITY;
    let mut u1 = f32::NEG_INFINITY;
    let mut v1 = f32::NEG_INFINITY;
    for &(_, _, u, v) in quad {
        if u < u0 { u0 = u; }
        if u > u1 { u1 = u; }
        if v < v0 { v0 = v; }
        if v > v1 { v1 = v; }
    }
    if u0.is_finite() && v0.is_finite() && u1 > u0 && v1 > v0 {
        [u0.clamp(0.0, 1.0), v0.clamp(0.0, 1.0), u1.clamp(0.0, 1.0), v1.clamp(0.0, 1.0)]
    } else {
        [0.0, 0.0, 1.0, 1.0]
    }
}

fn ensure_fx(inst: &mut crate::instances::Instance) -> &mut SpriteFxState {
    inst.fx.get_or_insert_with(|| Box::new(SpriteFxState::default()))
}

impl RustiEngine {
    pub(crate) fn try_exec_sprite_fx_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "fx_set_adjust_color" => {
                let brightness = fin(self.eval_num_input(inst_id, inputs, "BRIGHTNESS", 0.0), 0.0).clamp(-100.0, 100.0);
                let hue = fin(self.eval_num_input(inst_id, inputs, "HUE", 0.0), 0.0).clamp(-180.0, 180.0);
                let contrast = fin(self.eval_num_input(inst_id, inputs, "CONTRAST", 0.0), 0.0).clamp(-100.0, 100.0);
                let saturation = fin(self.eval_num_input(inst_id, inputs, "SATURATION", 0.0), 0.0).clamp(-100.0, 100.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    let fx = ensure_fx(inst);
                    fx.mode = match fx.mode {
                        SpriteFxMode::RimLight { color, angle_deg, distance, strength, threshold, .. } => {
                            SpriteFxMode::RimLight { color, angle_deg, distance, strength, threshold, brightness, hue, contrast, saturation }
                        }
                        _ => SpriteFxMode::AdjustColor { brightness, hue, contrast, saturation },
                    };
                }
            }
            "fx_set_rim_light" => {
                let color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let angle_deg = fin(self.eval_num_input(inst_id, inputs, "ANGLE", 90.0), 90.0);
                let distance = fin(self.eval_num_input(inst_id, inputs, "DISTANCE", 12.0), 12.0).clamp(0.0, 64.0);
                let strength = fin(self.eval_num_input(inst_id, inputs, "STRENGTH", 1.0), 1.0).clamp(0.0, 1.0);
                let threshold = fin(self.eval_num_input(inst_id, inputs, "THRESHOLD", 0.1), 0.1).clamp(0.0, 1.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    let fx = ensure_fx(inst);
                    let (brightness, hue, contrast, saturation) = match fx.mode {
                        SpriteFxMode::AdjustColor { brightness, hue, contrast, saturation }
                        | SpriteFxMode::RimLight { brightness, hue, contrast, saturation, .. } => (brightness, hue, contrast, saturation),
                        _ => (0.0, 0.0, 0.0, 0.0),
                    };
                    fx.color = color;
                    fx.mode = SpriteFxMode::RimLight { color, angle_deg, distance, strength, threshold, brightness, hue, contrast, saturation };
                }
            }
            "fx_set_outline" => {
                let color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let size_px = fin(self.eval_num_input(inst_id, inputs, "SIZE", 2.0), 2.0).clamp(0.0, 24.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    let fx = ensure_fx(inst);
                    fx.color = color;
                    fx.mode = SpriteFxMode::Outline { color, size_px };
                }
            }
            "fx_set_hsv" => {
                let hue = fin(self.eval_num_input(inst_id, inputs, "HUE", 0.0), 0.0).clamp(-1.0, 1.0);
                let saturation = fin(self.eval_num_input(inst_id, inputs, "SATURATION", 1.0), 1.0).clamp(0.0, 4.0);
                let value = fin(self.eval_num_input(inst_id, inputs, "VALUE", 1.0), 1.0).clamp(0.0, 4.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    ensure_fx(inst).mode = SpriteFxMode::Hsv { hue, saturation, value };
                }
            }
            "fx_set_grayscale" => {
                let amount = fin(self.eval_num_input(inst_id, inputs, "AMOUNT", 1.0), 1.0).clamp(0.0, 1.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    ensure_fx(inst).mode = SpriteFxMode::Grayscale { amount };
                }
            }
            "fx_set_mosaic" => {
                let block_size = fin(self.eval_num_input(inst_id, inputs, "BLOCK_SIZE", 4.0), 4.0).clamp(1.0, 128.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    ensure_fx(inst).mode = SpriteFxMode::Mosaic { block_size };
                }
            }
            "fx_set_wiggle" => {
                let mode = parse_wiggle_mode(&self.eval_str_input(inst_id, inputs, "MODE"));
                let speed = fin(self.eval_num_input(inst_id, inputs, "SPEED", 3.0), 3.0).clamp(0.0, 40.0);
                let freq = fin(self.eval_num_input(inst_id, inputs, "FREQ", 12.0), 12.0).clamp(0.0, 120.0);
                let amplitude = fin(self.eval_num_input(inst_id, inputs, "AMP", 0.02), 0.02).clamp(0.0, 0.5);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    ensure_fx(inst).mode = SpriteFxMode::Wiggle { mode, speed, freq, amplitude };
                }
            }
            "fx_set_mask" => {
                let mode = parse_mask_mode(&self.eval_str_input(inst_id, inputs, "MODE"));
                let amount = fin(self.eval_num_input(inst_id, inputs, "AMOUNT", 0.5), 0.5).clamp(0.0, 1.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    ensure_fx(inst).mode = SpriteFxMode::Mask { mode, amount };
                }
            }
            "fx_set_custom_shader" => {
                let key = self.eval_str_input(inst_id, inputs, "KEY").trim().to_string();
                let frag_src = self.eval_str_input(inst_id, inputs, "FRAG");
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    if key.is_empty() || frag_src.trim().is_empty() {
                        inst.fx = None;
                    } else {
                        ensure_fx(inst).mode = SpriteFxMode::Custom { key, frag_src };
                    }
                }
            }
            "fx_set_shader_param" => {
                let idx = (self.eval_num_input(inst_id, inputs, "INDEX", 0.0).round() as isize).clamp(0, 3) as usize;
                let val = fin(self.eval_num_input(inst_id, inputs, "VALUE", 0.0), 0.0);
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    ensure_fx(inst).params[idx] = val;
                }
            }
            "fx_clear" => {
                if let Some(inst) = self.pool.items.get_mut(&inst_id) {
                    inst.fx = None;
                }
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn try_eval_sprite_fx_reporter(&self, inst_id: u64, opcode: &str) -> Option<Value> {
        let sp = self.pool.items.get(&inst_id)?;
        match opcode {
            "fx_has_effect" => Some(json!(sp.fx.as_ref().is_some_and(|f| !matches!(f.mode, SpriteFxMode::None)))),
            _ => None,
        }
    }
}

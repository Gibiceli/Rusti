//! Camera/screen post-FX state (`screen_fx` extension) — zero cost when all effects are off.

use crate::vm::RustiEngine;
use crate::vm_visuals::parse_color_rgb_unit;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenFxState {
    pub brightness: f32,
    pub hue: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub grayscale: f32,
    pub blur: f32,
    pub vignette_strength: f32,
    pub vignette_radius: f32,
    pub mosaic: f32,
    pub chromatic: f32,
    pub tint_color: [f32; 3],
    pub tint_amount: f32,
    pub rain_intensity: f32,
    pub rain_color: [f32; 3],
    pub rain_scale: f32,
    pub rain_speed: f32,
    pub rain_slant: f32,
    pub rain_refract: f32,
    pub rain_mask_surface: Option<String>,
    pub wet_amount: f32,
    pub wet_scale: f32,
    pub wet_speed: f32,
    pub wet_distort: f32,
    pub wet_fog: f32,
    pub wet_light_react: f32,
    pub wipe_mode: i32,
    pub wipe_progress: f32,
    pub wipe_color: [f32; 3],
}

impl Default for ScreenFxState {
    fn default() -> Self {
        Self {
            brightness: 0.0, hue: 0.0, contrast: 0.0, saturation: 0.0,
            grayscale: 0.0, blur: 0.0,
            vignette_strength: 0.0, vignette_radius: 0.75,
            mosaic: 1.0, chromatic: 0.0,
            tint_color: [1.0, 1.0, 1.0], tint_amount: 0.0,
            rain_intensity: 0.0, rain_color: [0.45, 0.58, 0.88], rain_scale: 1.0,
            rain_speed: 1.0, rain_slant: 0.16, rain_refract: 1.0, rain_mask_surface: None,
            wet_amount: 0.0, wet_scale: 1.0, wet_speed: 1.0,
            wet_distort: 1.0, wet_fog: 0.45, wet_light_react: 1.0,
            wipe_mode: 0, wipe_progress: 0.0, wipe_color: [0.0, 0.0, 0.0],
        }
    }
}

impl ScreenFxState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Returns `false` when all effects are neutral so the renderer can completely bypass FBO post-FX.
    pub fn is_active(&self) -> bool {
        self.brightness.abs() > 0.01
            || self.hue.abs() > 0.01
            || self.contrast.abs() > 0.01
            || self.saturation.abs() > 0.01
            || self.grayscale > 0.001
            || self.blur > 0.01
            || self.vignette_strength > 0.001
            || self.mosaic > 1.01
            || self.chromatic > 0.01
            || self.tint_amount > 0.001
            || self.rain_intensity > 0.001
            || self.wet_amount > 0.001
            || self.wipe_progress > 0.001
    }
}

/// Combined headless snapshot carried from `RustiEngine` to the GL batch renderer each frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PostFxSnapshot {
    pub screen: ScreenFxState,
    pub lighting: crate::lighting_2d::Lighting2DState,
    pub time_secs: f32,
}

#[inline]
fn fin(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

pub fn parse_wipe_mode(raw: &str) -> i32 {
    match raw.trim().to_ascii_lowercase().as_str() {
        "right" | "derecha" | "1" => 1,
        "top" | "arriba" | "2" => 2,
        "bottom" | "abajo" | "3" => 3,
        "circle" | "circulo" | "círculo" | "radial" | "4" => 4,
        _ => 0, // left
    }
}

impl RustiEngine {
    pub fn post_fx_snapshot(&self) -> Option<PostFxSnapshot> {
        if !self.screen_fx.is_active() && !self.lighting.is_active() {
            return None;
        }
        Some(PostFxSnapshot {
            screen: self.screen_fx.clone(),
            lighting: self.lighting.clone(),
            time_secs: self.elapsed,
        })
    }

    pub(crate) fn try_exec_screen_fx_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "screenfx_set_color" => {
                self.screen_fx.brightness = fin(self.eval_num_input(inst_id, inputs, "BRIGHTNESS", 0.0), 0.0).clamp(-100.0, 100.0);
                self.screen_fx.hue = fin(self.eval_num_input(inst_id, inputs, "HUE", 0.0), 0.0).clamp(-180.0, 180.0);
                self.screen_fx.contrast = fin(self.eval_num_input(inst_id, inputs, "CONTRAST", 0.0), 0.0).clamp(-100.0, 100.0);
                self.screen_fx.saturation = fin(self.eval_num_input(inst_id, inputs, "SATURATION", 0.0), 0.0).clamp(-100.0, 100.0);
            }
            "screenfx_set_grayscale" => {
                self.screen_fx.grayscale = fin(self.eval_num_input(inst_id, inputs, "AMOUNT", 1.0), 1.0).clamp(0.0, 1.0);
            }
            "screenfx_set_blur" => {
                self.screen_fx.blur = fin(self.eval_num_input(inst_id, inputs, "AMOUNT", 2.0), 2.0).clamp(0.0, 16.0);
            }
            "screenfx_set_vignette" => {
                self.screen_fx.vignette_strength = fin(self.eval_num_input(inst_id, inputs, "STRENGTH", 0.5), 0.5).clamp(0.0, 1.0);
                self.screen_fx.vignette_radius = fin(self.eval_num_input(inst_id, inputs, "RADIUS", 0.75), 0.75).clamp(0.05, 1.5);
            }
            "screenfx_set_mosaic" => {
                self.screen_fx.mosaic = fin(self.eval_num_input(inst_id, inputs, "BLOCK_SIZE", 1.0), 1.0).clamp(1.0, 128.0);
            }
            "screenfx_set_chromatic" => {
                self.screen_fx.chromatic = fin(self.eval_num_input(inst_id, inputs, "AMOUNT", 0.0), 0.0).clamp(0.0, 20.0);
            }
            "screenfx_set_tint" => {
                self.screen_fx.tint_color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                self.screen_fx.tint_amount = fin(self.eval_num_input(inst_id, inputs, "AMOUNT", 0.0), 0.0).clamp(0.0, 1.0);
            }
            "screenfx_set_rain" => {
                self.screen_fx.rain_intensity = fin(self.eval_num_input(inst_id, inputs, "INTENSITY", 0.0), 0.0).clamp(0.0, 1.0);
                self.screen_fx.rain_color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                self.screen_fx.rain_scale = fin(self.eval_num_input(inst_id, inputs, "SCALE", 1.0), 1.0).clamp(0.2, 8.0);
            }
            "screenfx_set_rain_ex" => {
                self.screen_fx.rain_intensity = fin(self.eval_num_input(inst_id, inputs, "INTENSITY", 0.0), 0.0).clamp(0.0, 1.0);
                self.screen_fx.rain_color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                self.screen_fx.rain_scale = fin(self.eval_num_input(inst_id, inputs, "SCALE", 1.0), 1.0).clamp(0.2, 8.0);
                self.screen_fx.rain_speed = fin(self.eval_num_input(inst_id, inputs, "SPEED", 1.0), 1.0).clamp(0.1, 5.0);
                self.screen_fx.rain_slant = fin(self.eval_num_input(inst_id, inputs, "SLANT", 0.16), 0.16).clamp(-1.0, 1.0);
                self.screen_fx.rain_refract = fin(self.eval_num_input(inst_id, inputs, "REFRACT", 1.0), 1.0).clamp(0.0, 3.0);
            }
            "screenfx_set_rain_mask" => {
                let name = self.eval_str_input(inst_id, inputs, "SURFACE").trim().to_string();
                self.screen_fx.rain_mask_surface = if name.is_empty() { None } else { Some(name) };
            }
            "screenfx_set_wet_lens" => {
                self.screen_fx.wet_amount = fin(self.eval_num_input(inst_id, inputs, "AMOUNT", 0.0), 0.0).clamp(0.0, 1.0);
                self.screen_fx.wet_scale = fin(self.eval_num_input(inst_id, inputs, "SCALE", 1.0), 1.0).clamp(0.25, 4.0);
                self.screen_fx.wet_speed = fin(self.eval_num_input(inst_id, inputs, "SPEED", 1.0), 1.0).clamp(0.0, 3.0);
                self.screen_fx.wet_distort = fin(self.eval_num_input(inst_id, inputs, "DISTORT", 1.0), 1.0).clamp(0.0, 3.0);
                self.screen_fx.wet_fog = fin(self.eval_num_input(inst_id, inputs, "FOG", 0.45), 0.45).clamp(0.0, 1.0);
                self.screen_fx.wet_light_react = fin(self.eval_num_input(inst_id, inputs, "LIGHT_REACT", 1.0), 1.0).clamp(0.0, 2.0);
            }
            "screenfx_set_wipe" => {
                self.screen_fx.wipe_mode = parse_wipe_mode(&self.eval_str_input(inst_id, inputs, "MODE"));
                self.screen_fx.wipe_progress = fin(self.eval_num_input(inst_id, inputs, "PROGRESS", 0.0), 0.0).clamp(0.0, 1.0);
                self.screen_fx.wipe_color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
            }
            "screenfx_clear" => self.screen_fx.reset(),
            _ => return false,
        }
        true
    }

    pub(crate) fn try_eval_screen_fx_reporter(&self, opcode: &str) -> Option<Value> {
        match opcode {
            "screenfx_is_active" => Some(json!(self.screen_fx.is_active())),
            "screenfx_get_blur" => Some(json!(self.screen_fx.blur)),
            _ => None,
        }
    }
}

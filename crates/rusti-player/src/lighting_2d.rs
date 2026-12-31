//! Headless 2D lighting state (`lighting_2d` extension): ambient tint + up to 64 point/cone lights.
//! Rendered in a single `Multiply` fullscreen pass right before `Draw GUI` so HUD stays readable.

use crate::vm::RustiEngine;
use crate::vm_visuals::parse_color_rgb_unit;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const MAX_LIGHTS_STATE: usize = 64;
pub const MAX_LIGHTS_GPU: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub enum LightKind {
    Point { x: f32, y: f32, radius: f32, color: [f32; 3], intensity: f32 },
    Cone { x: f32, y: f32, angle_deg: f32, spread_deg: f32, radius: f32, color: [f32; 3], intensity: f32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lighting2DState {
    pub ambient_color: [f32; 3],
    pub ambient_strength: f32,
    pub lights: Vec<(String, LightKind)>,
}

impl Default for Lighting2DState {
    fn default() -> Self {
        Self { ambient_color: [1.0, 1.0, 1.0], ambient_strength: 0.0, lights: Vec::new() }
    }
}

#[inline]
fn fin(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

impl Lighting2DState {
    pub fn reset(&mut self) {
        self.ambient_color = [1.0, 1.0, 1.0];
        self.ambient_strength = 0.0;
        self.lights.clear();
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.ambient_strength > 0.001
    }

    pub fn upsert(&mut self, id: &str, light: LightKind) {
        let key = id.trim();
        if key.is_empty() { return; }
        if let Some((_, existing)) = self.lights.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            *existing = light;
            return;
        }
        if self.lights.len() >= MAX_LIGHTS_STATE {
            self.lights.remove(0);
        }
        self.lights.push((key.to_string(), light));
    }

    pub fn remove(&mut self, id: &str) {
        let key = id.trim();
        self.lights.retain(|(k, _)| !k.eq_ignore_ascii_case(key));
    }
}

impl RustiEngine {
    pub(crate) fn try_exec_lighting_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "light_set_ambient" => {
                self.lighting.ambient_color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                self.lighting.ambient_strength = fin(self.eval_num_input(inst_id, inputs, "STRENGTH", 0.0), 0.0).clamp(0.0, 1.0);
            }
            "light_set_point" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                let x = fin(self.eval_num_input(inst_id, inputs, "X", 0.0), 0.0);
                let y = fin(self.eval_num_input(inst_id, inputs, "Y", 0.0), 0.0);
                let radius = fin(self.eval_num_input(inst_id, inputs, "RADIUS", 180.0), 180.0).clamp(1.0, 4096.0);
                let color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let intensity = fin(self.eval_num_input(inst_id, inputs, "INTENSITY", 1.0), 1.0).clamp(0.0, 4.0);
                self.lighting.upsert(&id, LightKind::Point { x, y, radius, color, intensity });
            }
            "light_set_cone" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                let x = fin(self.eval_num_input(inst_id, inputs, "X", 0.0), 0.0);
                let y = fin(self.eval_num_input(inst_id, inputs, "Y", 0.0), 0.0);
                let angle_deg = fin(self.eval_num_input(inst_id, inputs, "ANGLE", 0.0), 0.0);
                let spread_deg = fin(self.eval_num_input(inst_id, inputs, "SPREAD", 60.0), 60.0).clamp(1.0, 360.0);
                let radius = fin(self.eval_num_input(inst_id, inputs, "RADIUS", 240.0), 240.0).clamp(1.0, 4096.0);
                let color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let intensity = fin(self.eval_num_input(inst_id, inputs, "INTENSITY", 1.0), 1.0).clamp(0.0, 4.0);
                self.lighting.upsert(&id, LightKind::Cone { x, y, angle_deg, spread_deg, radius, color, intensity });
            }
            "light_remove" => {
                let id = self.eval_str_input(inst_id, inputs, "ID");
                self.lighting.remove(&id);
            }
            "light_clear" => self.lighting.lights.clear(),
            _ => return false,
        }
        true
    }

    pub(crate) fn try_eval_lighting_reporter(&self, opcode: &str) -> Option<Value> {
        match opcode {
            "light_count" => Some(json!(self.lighting.lights.len())),
            "light_is_active" => Some(json!(self.lighting.is_active())),
            _ => None,
        }
    }
}

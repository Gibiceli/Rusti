use crate::draw_2d::{BlendMode, DrawCommand, DrawKind};
use crate::vm::RustiEngine;
use crate::vm_visuals::parse_color_rgb_unit;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const MAX_SURFACE_DIM: u32 = 2048;
pub const MAX_SURFACES: usize = 32;

/// Dimensiones lógicas en píxeles de una surface off-screen (`1..=2048`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceSpec {
    pub width: u32,
    pub height: u32,
}

/// Acota una dimensión arbitraria al rango seguro `1..=MAX_SURFACE_DIM`.
pub fn clamp_surface_dim(raw: f32) -> u32 {
    if !raw.is_finite() {
        return 1;
    }
    raw.round().clamp(1.0, MAX_SURFACE_DIM as f32) as u32
}

/// Operación pendiente sobre los framebuffers off-screen en el siguiente pase de renderizado.
#[derive(Debug, Clone, PartialEq)]
pub enum SurfacePassOp {
    CreateOrResize { name: String, width: u32, height: u32 },
    Clear { name: String, rgba: [f32; 4] },
    Draw { name: String, cmd: DrawCommand },
    Free { name: String },
}

/// Gestor headless de surfaces / framebuffers off-screen (sin dependencias de `glow`).
#[derive(Debug, Clone, Default)]
pub struct SurfaceManager {
    specs: HashMap<String, SurfaceSpec>,
    pub active_target: Option<String>,
    pending_ops: Vec<SurfacePassOp>,
    pending_clear_all: bool,
    next_seq: u64,
}

impl SurfaceManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.specs.clear();
        self.active_target = None;
        self.pending_ops.clear();
        self.pending_clear_all = true;
        self.next_seq = 0;
    }

    pub fn create(&mut self, name: &str, raw_width: f32, raw_height: f32) -> bool {
        let key = name.trim();
        if key.is_empty() {
            return false;
        }
        let spec = SurfaceSpec {
            width: clamp_surface_dim(raw_width),
            height: clamp_surface_dim(raw_height),
        };
        let exists = self.specs.contains_key(key);
        if !exists && self.specs.len() >= MAX_SURFACES {
            return false;
        }
        if self.specs.get(key) != Some(&spec) {
            self.specs.insert(key.to_string(), spec);
            self.pending_ops.push(SurfacePassOp::CreateOrResize {
                name: key.to_string(),
                width: spec.width,
                height: spec.height,
            });
        }
        true
    }

    pub fn set_target(&mut self, name: &str) -> bool {
        let key = name.trim();
        if self.specs.contains_key(key) {
            self.active_target = Some(key.to_string());
            true
        } else {
            false
        }
    }

    pub fn reset_target(&mut self) {
        self.active_target = None;
    }

    pub fn has_active_target(&self) -> bool {
        self.active_target
            .as_deref()
            .is_some_and(|name| self.specs.contains_key(name))
    }

    pub fn clear(&mut self, name: &str, rgba: [f32; 4]) -> bool {
        let key = name.trim();
        if !self.specs.contains_key(key) {
            return false;
        }
        let clean = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        self.pending_ops.push(SurfacePassOp::Clear {
            name: key.to_string(),
            rgba: [clean(rgba[0]), clean(rgba[1]), clean(rgba[2]), clean(rgba[3])],
        });
        true
    }

    pub fn free(&mut self, name: &str) -> bool {
        let key = name.trim();
        if self.specs.remove(key).is_none() {
            return false;
        }
        if self.active_target.as_deref() == Some(key) {
            self.active_target = None;
        }
        self.pending_ops.push(SurfacePassOp::Free { name: key.to_string() });
        true
    }

    pub fn push_draw(
        &mut self,
        depth: i32,
        blend_mode: BlendMode,
        color: [f32; 3],
        alpha: f32,
        kind: DrawKind,
    ) -> bool {
        let Some(name) = self.active_target.as_deref() else {
            return false;
        };
        if !self.specs.contains_key(name) {
            return false;
        }
        let a = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 0.0 };
        if a <= 0.001 {
            return true;
        }
        let col = [
            if color[0].is_finite() { color[0].clamp(0.0, 1.0) } else { 1.0 },
            if color[1].is_finite() { color[1].clamp(0.0, 1.0) } else { 1.0 },
            if color[2].is_finite() { color[2].clamp(0.0, 1.0) } else { 1.0 },
        ];
        let seq = self.next_seq;
        self.next_seq += 1;
        self.pending_ops.push(SurfacePassOp::Draw {
            name: name.to_string(),
            cmd: DrawCommand { seq, depth, blend_mode, color: col, alpha: a, kind },
        });
        true
    }

    pub fn exists(&self, name: &str) -> bool {
        self.specs.contains_key(name.trim())
    }

    pub fn spec(&self, name: &str) -> Option<SurfaceSpec> {
        self.specs.get(name.trim()).copied()
    }

    pub fn size(&self, name: &str) -> Option<(u32, u32)> {
        self.spec(name).map(|s| (s.width, s.height))
    }

    pub fn width(&self, name: &str) -> u32 {
        self.spec(name).map(|s| s.width).unwrap_or(0)
    }

    pub fn height(&self, name: &str) -> u32 {
        self.spec(name).map(|s| s.height).unwrap_or(0)
    }

    pub fn len(&self) -> usize {
        self.specs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }

    pub fn pending_ops(&self) -> &[SurfacePassOp] {
        &self.pending_ops
    }

    pub fn pending_clear_all(&self) -> bool {
        self.pending_clear_all
    }

    pub fn has_pending(&self) -> bool {
        self.pending_clear_all || !self.pending_ops.is_empty()
    }

    pub fn take_pending(&mut self) -> (bool, Vec<SurfacePassOp>) {
        let clear_all = std::mem::take(&mut self.pending_clear_all);
        let ops = std::mem::take(&mut self.pending_ops);
        (clear_all, ops)
    }
}

impl RustiEngine {
    pub(crate) fn try_exec_surface_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "surface_create" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                let w = self.eval_num_input(inst_id, inputs, "WIDTH", 256.0);
                let h = self.eval_num_input(inst_id, inputs, "HEIGHT", 256.0);
                self.surfaces.create(&name, w, h);
                true
            }
            "surface_set_target" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                self.surfaces.set_target(&name);
                true
            }
            "surface_reset_target" => {
                self.surfaces.reset_target();
                true
            }
            "surface_clear" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                let rgb = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let alpha = (self.eval_num_input(inst_id, inputs, "ALPHA", 0.0) / 100.0).clamp(0.0, 1.0);
                self.surfaces.clear(&name, [rgb[0], rgb[1], rgb[2], alpha]);
                true
            }
            "surface_free" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                self.surfaces.free(&name);
                true
            }
            "surface_draw" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                let key = name.trim();
                let Some(spec) = self.surfaces.spec(key) else {
                    return true;
                };
                let Some((depth, blend_mode, alpha, scale_x, scale_y, tint, flash_color, flash_amount)) =
                    self.pool.items.get(&inst_id).map(|sp| {
                        (
                            sp.depth, sp.blend_mode, sp.alpha, sp.scale_x, sp.scale_y,
                            sp.tint, sp.flash_color, sp.flash_amount,
                        )
                    })
                else {
                    return true;
                };
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                let kind = DrawKind::Surface {
                    name: key.to_string(),
                    x,
                    y,
                    width: spec.width as f32,
                    height: spec.height as f32,
                    scale_x,
                    scale_y,
                    tint,
                    flash_color,
                    flash_amount,
                };
                if self.in_draw_gui {
                    self.gui_draw_queue.push(depth, blend_mode, tint, alpha, kind);
                } else {
                    self.draw_queue.push(depth, blend_mode, tint, alpha, kind);
                }
                true
            }
            "draw_surface_part" => self.try_exec_surface_part(inst_id, inputs),
            _ => false,
        }
    }

    pub(crate) fn try_eval_surface_reporter(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        match opcode {
            "surface_exists" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                Some(json!(self.surfaces.exists(&name)))
            }
            "surface_width" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                Some(json!(self.surfaces.width(&name)))
            }
            "surface_height" => {
                let name = self.eval_str_input(inst_id, inputs, "NAME");
                Some(json!(self.surfaces.height(&name)))
            }
            _ => None,
        }
    }
}


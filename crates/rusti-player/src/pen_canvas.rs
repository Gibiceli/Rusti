//! Lápiz persistente estilo PenguinMod sobre la `Surface` lazy `__rusti_pen__` (0 VRAM si no se usa).

use crate::draw_2d::{BlendMode, DrawKind};
use crate::vector_draw::{disc_triangles, line_ex_triangles, parse_opacity_01};
use crate::vm::RustiEngine;
use crate::vm_visuals::parse_color_rgb_unit;
use serde_json::Value;
use std::collections::HashMap;

pub const PEN_SURFACE_NAME: &str = "__rusti_pen__";

/// Estado del lápiz almacenado por instancia.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PenState {
    pub down: bool,
    pub color: [f32; 3],
    pub size: f32,
    pub alpha: f32,
    pub last_x: f32,
    pub last_y: f32,
}

impl Default for PenState {
    fn default() -> Self {
        Self {
            down: false,
            color: [0.059, 0.741, 0.549], // #0FBD8C esmeralda
            size: 4.0,
            alpha: 1.0,
            last_x: 0.0,
            last_y: 0.0,
        }
    }
}

/// Estado global de la capa persistente del lápiz en `RustiEngine`.
#[derive(Debug, Clone, PartialEq)]
pub struct PenCanvasState {
    pub active: bool,
    pub depth: i32,
}

impl Default for PenCanvasState {
    fn default() -> Self {
        Self { active: false, depth: -10 }
    }
}

impl PenCanvasState {
    pub fn reset(&mut self) {
        self.active = false;
        self.depth = -10;
    }
}

impl RustiEngine {
    pub(crate) fn ensure_pen_surface(&mut self) -> bool {
        let (w, h) = (self.stage_w.max(1.0), self.stage_h.max(1.0));
        let existed = self.surfaces.exists(PEN_SURFACE_NAME);
        if !self.surfaces.create(PEN_SURFACE_NAME, w, h) {
            return false;
        }
        if !existed {
            self.surfaces.clear(PEN_SURFACE_NAME, [0.0, 0.0, 0.0, 0.0]);
        }
        self.pen.active = true;
        true
    }

    fn push_pen_draw(&mut self, color: [f32; 3], alpha: f32, kind: DrawKind) {
        if !self.ensure_pen_surface() {
            return;
        }
        let saved = self.surfaces.active_target.clone();
        self.surfaces.set_target(PEN_SURFACE_NAME);
        self.surfaces.push_draw(0, BlendMode::Normal, color, alpha, kind);
        self.surfaces.active_target = saved;
    }

    /// Traza automáticamente segmentos para instancias con `pen.down == true` que se movieron en este tick
    /// y encola la capa `__rusti_pen__` si el lápiz está activo.
    pub(crate) fn step_pen_tracking(&mut self) {
        if !self.pen.active {
            return;
        }
        let mut strokes: Vec<([f32; 3], f32, Vec<[f32; 2]>)> = Vec::new();
        for inst in self.pool.items.values_mut() {
            if !inst.pen.down {
                continue;
            }
            let (dx, dy) = (inst.x - inst.pen.last_x, inst.y - inst.pen.last_y);
            if dx * dx + dy * dy > 1e-4 {
                let mut tris = line_ex_triangles(inst.pen.last_x, inst.pen.last_y, inst.x, inst.y, inst.pen.size);
                let r = inst.pen.size.clamp(1.0, 128.0) * 0.5;
                if r >= 1.0 {
                    tris.extend(disc_triangles(inst.x, inst.y, r, 10));
                }
                strokes.push((inst.pen.color, inst.pen.alpha, tris));
                inst.pen.last_x = inst.x;
                inst.pen.last_y = inst.y;
            }
        }
        for (color, alpha, tris) in strokes {
            if tris.len() >= 3 {
                self.push_pen_draw(color, alpha, DrawKind::Vector(tris));
            }
        }
        if let Some((sw, sh)) = self.surfaces.size(PEN_SURFACE_NAME) {
            let cmd = DrawKind::Surface {
                name: PEN_SURFACE_NAME.to_string(),
                x: 0.0,
                y: 0.0,
                width: sw as f32,
                height: sh as f32,
                scale_x: 1.0,
                scale_y: 1.0,
                tint: [1.0, 1.0, 1.0],
                flash_color: [0.0, 0.0, 0.0],
                flash_amount: 0.0,
            };
            self.draw_queue.push(self.pen.depth, BlendMode::Normal, [1.0, 1.0, 1.0], 1.0, cmd);
        }
    }

    pub(crate) fn try_exec_pen_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "pen_clear" => {
                if self.surfaces.exists(PEN_SURFACE_NAME) {
                    self.surfaces.clear(PEN_SURFACE_NAME, [0.0, 0.0, 0.0, 0.0]);
                }
                true
            }
            "pen_down" => {
                let dot = self.pool.items.get_mut(&inst_id).map(|sp| {
                    sp.pen.down = true;
                    sp.pen.last_x = sp.x;
                    sp.pen.last_y = sp.y;
                    (sp.x, sp.y, sp.pen.size.clamp(1.0, 128.0) * 0.5, sp.pen.color, sp.pen.alpha)
                });
                if let Some((x, y, r, color, alpha)) = dot {
                    let tris = disc_triangles(x, y, r.max(0.5), 12);
                    if tris.len() >= 3 {
                        self.push_pen_draw(color, alpha, DrawKind::Vector(tris));
                    }
                }
                true
            }
            "pen_up" => {
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.pen.down = false;
                }
                true
            }
            "pen_set_color" => {
                let col = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.pen.color = col;
                }
                true
            }
            "pen_set_size" => {
                let sz = self.eval_num_input(inst_id, inputs, "SIZE", 4.0);
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.pen.size = if sz.is_finite() { sz.clamp(1.0, 128.0) } else { 4.0 };
                }
                true
            }
            "pen_set_alpha" => {
                let a = parse_opacity_01(self.eval_num_input(inst_id, inputs, "ALPHA", 100.0));
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.pen.alpha = a;
                }
                true
            }
            "pen_stamp" => {
                let info = self.pool.items.get(&inst_id).map(|sp| {
                    let (lw, lh) = self
                        .costume_metrics
                        .get(sp.template_idx)
                        .and_then(|v| v.get(sp.current_costume))
                        .map(|m| (m.world_w.max(1.0), m.world_h.max(1.0)))
                        .unwrap_or((32.0, 32.0));
                    let sf = (sp.size_pct / 100.0).max(0.01);
                    (
                        sp.x, sp.y, lw * sf * sp.scale_x.abs().max(0.01), lh * sf * sp.scale_y.abs().max(0.01),
                        sp.template_idx, sp.current_costume, sp.tint, sp.alpha, sp.flash_color, sp.flash_amount,
                    )
                });
                if let Some((x, y, w, h, template_idx, costume_idx, tint, alpha, flash_color, flash_amount)) = info {
                    self.push_pen_draw(
                        tint,
                        alpha,
                        DrawKind::SpriteAt { x, y, w, h, template_idx, costume_idx, tint, flash_color, flash_amount },
                    );
                }
                true
            }
            "pen_set_depth" => {
                let d = self.eval_num_input(inst_id, inputs, "DEPTH", -10.0);
                self.pen.depth = if d.is_finite() { d.round() as i32 } else { -10 };
                true
            }
            _ => false,
        }
    }
}

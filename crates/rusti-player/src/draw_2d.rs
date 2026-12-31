use crate::vm::RustiEngine;
use crate::vm_helpers::val_to_bool;
use crate::vm_visuals::parse_color_rgb_unit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::f32::consts::TAU;

pub const CIRCLE_SEGMENTS: usize = 32;
const DEFAULT_OUTLINE_THICKNESS: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlendMode {
    #[default]
    Normal,
    Add,
    Subtract,
    Multiply,
    Screen,
}

impl BlendMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "normal" => Some(Self::Normal),
            "add" | "additive" | "sumar" => Some(Self::Add),
            "subtract" | "sub" | "restar" => Some(Self::Subtract),
            "multiply" | "multiplicar" => Some(Self::Multiply),
            "screen" | "trama" => Some(Self::Screen),
            _ => None,
        }
    }
    pub fn from_str_lossy(raw: &str) -> Self { Self::parse(raw).unwrap_or(Self::Normal) }
    pub fn as_str(self) -> &'static str {
        match self { Self::Normal => "normal", Self::Add => "add", Self::Subtract => "subtract", Self::Multiply => "multiply", Self::Screen => "screen" }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawKind {
    Rect { x: f32, y: f32, w: f32, h: f32, filled: bool },
    Line { x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32 },
    Circle { x: f32, y: f32, radius: f32, filled: bool },
    Triangle { x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32, filled: bool },
    NineSlice {
        x: f32, y: f32, w: f32, h: f32,
        template_idx: usize, costume_idx: usize,
        slice: crate::nineslice::NineSlice,
        tint: [f32; 3], flash_color: [f32; 3], flash_amount: f32,
    },
    SpriteAt {
        x: f32, y: f32, w: f32, h: f32,
        template_idx: usize, costume_idx: usize,
        tint: [f32; 3], flash_color: [f32; 3], flash_amount: f32,
    },
    SpritePart {
        x: f32, y: f32, w: f32, h: f32, sx: f32, sy: f32, sw: f32, sh: f32,
        template_idx: usize, costume_idx: usize,
        tint: [f32; 3], flash_color: [f32; 3], flash_amount: f32,
    },
    Surface {
        name: String, x: f32, y: f32, width: f32, height: f32, scale_x: f32, scale_y: f32,
        tint: [f32; 3], flash_color: [f32; 3], flash_amount: f32,
    },
    SurfacePart {
        name: String, x: f32, y: f32, w: f32, h: f32, sx: f32, sy: f32, sw: f32, sh: f32,
        surf_w: f32, surf_h: f32, tint: [f32; 3], flash_color: [f32; 3], flash_amount: f32,
    },
    ExternalAtlasQuad {
        tex_key: String, quad: [(f32, f32, f32, f32); 4],
        tint: [f32; 3], flash_color: [f32; 3], flash_amount: f32,
        fx: Option<Box<crate::sprite_fx::SpriteFxDraw>>,
    },
    Text(crate::bitmap_text::TextDraw),
    Vector(Vec<[f32; 2]>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct DrawCommand {
    pub seq: u64,
    pub depth: i32,
    pub blend_mode: BlendMode,
    pub color: [f32; 3],
    pub alpha: f32,
    pub kind: DrawKind,
}

#[derive(Debug, Clone, Default)]
pub struct DrawQueue {
    commands: Vec<DrawCommand>,
    next_seq: u64,
}

impl DrawQueue {
    pub fn new() -> Self { Self::default() }
    pub fn clear(&mut self) { self.commands.clear(); self.next_seq = 0; }
    pub fn push(&mut self, depth: i32, blend_mode: BlendMode, color: [f32; 3], alpha: f32, kind: DrawKind) {
        let a = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 0.0 };
        if a <= 0.001 { return; }
        let col = [
            if color[0].is_finite() { color[0].clamp(0.0, 1.0) } else { 1.0 },
            if color[1].is_finite() { color[1].clamp(0.0, 1.0) } else { 1.0 },
            if color[2].is_finite() { color[2].clamp(0.0, 1.0) } else { 1.0 },
        ];
        let seq = self.next_seq; self.next_seq += 1;
        self.commands.push(DrawCommand { seq, depth, blend_mode, color: col, alpha: a, kind });
    }
    pub fn commands(&self) -> &[DrawCommand] { &self.commands }
    pub fn len(&self) -> usize { self.commands.len() }
    pub fn is_empty(&self) -> bool { self.commands.is_empty() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawItem {
    Sprite { index: usize },
    Primitive { index: usize },
}

/// Ordena sprites y primitivas 2D por `depth` ascendente; a igual `depth`, el sprite se dibuja primero.
pub fn build_draw_order(
    sprites: impl Iterator<Item = (usize, i32, u64)>,
    prims: &[DrawCommand],
) -> Vec<DrawItem> {
    let mut keys: Vec<(i32, u8, u64, DrawItem)> = Vec::new();
    for (index, depth, id) in sprites {
        keys.push((depth, 0, id, DrawItem::Sprite { index }));
    }
    for (index, cmd) in prims.iter().enumerate() {
        keys.push((cmd.depth, 1, cmd.seq, DrawItem::Primitive { index }));
    }
    keys.sort_by_key(|k| (k.0, k.1, k.2));
    keys.into_iter().map(|k| k.3).collect()
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

fn push_quad(out: &mut Vec<[f32; 2]>, a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) {
    out.extend_from_slice(&[a, b, c, a, c, d]);
}

fn push_line_quad(out: &mut Vec<[f32; 2]>, x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32) {
    let (x1, y1, x2, y2) = (finite(x1), finite(y1), finite(x2), finite(y2));
    let ht = finite(thickness).abs().max(0.5) * 0.5;
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = (dx * dx + dy * dy).sqrt();
    if !len.is_finite() || len < 1e-4 {
        push_quad(out, [x1 - ht, y1 - ht], [x1 + ht, y1 - ht], [x1 + ht, y1 + ht], [x1 - ht, y1 + ht]);
        return;
    }
    let (nx, ny) = (-dy / len * ht, dx / len * ht);
    push_quad(out, [x1 + nx, y1 + ny], [x2 + nx, y2 + ny], [x2 - nx, y2 - ny], [x1 - nx, y1 - ny]);
}

/// Genera triángulos en coordenadas de mundo (centro `(0, 0)`, `+Y` arriba) para cualquier `DrawKind`.
pub fn build_world_triangles(kind: &DrawKind) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    match *kind {
        DrawKind::Rect { x, y, w, h, filled } => {
            let (cx, cy) = (finite(x), finite(y));
            let (hw, hh) = (finite(w).abs() * 0.5, finite(h).abs() * 0.5);
            if hw < 1e-4 && hh < 1e-4 {
                return out;
            }
            let (x0, x1, y0, y1) = (cx - hw, cx + hw, cy - hh, cy + hh);
            if filled {
                push_quad(&mut out, [x0, y0], [x1, y0], [x1, y1], [x0, y1]);
            } else {
                let ht = DEFAULT_OUTLINE_THICKNESS * 0.5;
                push_line_quad(&mut out, x0 - ht, y0, x1 + ht, y0, DEFAULT_OUTLINE_THICKNESS);
                push_line_quad(&mut out, x0 - ht, y1, x1 + ht, y1, DEFAULT_OUTLINE_THICKNESS);
                push_line_quad(&mut out, x0, y0, x0, y1, DEFAULT_OUTLINE_THICKNESS);
                push_line_quad(&mut out, x1, y0, x1, y1, DEFAULT_OUTLINE_THICKNESS);
            }
        }
        DrawKind::Line { x1, y1, x2, y2, thickness } => {
            push_line_quad(&mut out, x1, y1, x2, y2, thickness);
        }
        DrawKind::Circle { x, y, radius, filled } => {
            let (cx, cy, r) = (finite(x), finite(y), finite(radius).abs());
            if r < 1e-4 {
                return out;
            }
            if filled {
                out.reserve(CIRCLE_SEGMENTS * 3);
                for i in 0..CIRCLE_SEGMENTS {
                    let a0 = (i as f32 / CIRCLE_SEGMENTS as f32) * TAU;
                    let a1 = ((i + 1) as f32 / CIRCLE_SEGMENTS as f32) * TAU;
                    out.push([cx, cy]);
                    out.push([cx + r * a0.cos(), cy + r * a0.sin()]);
                    out.push([cx + r * a1.cos(), cy + r * a1.sin()]);
                }
            } else {
                let ht = DEFAULT_OUTLINE_THICKNESS * 0.5;
                let (r_in, r_out) = ((r - ht).max(0.0), r + ht);
                out.reserve(CIRCLE_SEGMENTS * 6);
                for i in 0..CIRCLE_SEGMENTS {
                    let a0 = (i as f32 / CIRCLE_SEGMENTS as f32) * TAU;
                    let a1 = ((i + 1) as f32 / CIRCLE_SEGMENTS as f32) * TAU;
                    let (c0, s0, c1, s1) = (a0.cos(), a0.sin(), a1.cos(), a1.sin());
                    push_quad(
                        &mut out,
                        [cx + r_in * c0, cy + r_in * s0],
                        [cx + r_out * c0, cy + r_out * s0],
                        [cx + r_out * c1, cy + r_out * s1],
                        [cx + r_in * c1, cy + r_in * s1],
                    );
                }
            }
        }
        DrawKind::Triangle { x1, y1, x2, y2, x3, y3, filled } => {
            let p1 = [finite(x1), finite(y1)];
            let p2 = [finite(x2), finite(y2)];
            let p3 = [finite(x3), finite(y3)];
            if filled {
                out.extend_from_slice(&[p1, p2, p3]);
            } else {
                push_line_quad(&mut out, p1[0], p1[1], p2[0], p2[1], DEFAULT_OUTLINE_THICKNESS);
                push_line_quad(&mut out, p2[0], p2[1], p3[0], p3[1], DEFAULT_OUTLINE_THICKNESS);
                push_line_quad(&mut out, p3[0], p3[1], p1[0], p1[1], DEFAULT_OUTLINE_THICKNESS);
            }
        }
        DrawKind::Vector(ref tris) => {
            out.extend_from_slice(tris);
        }
        DrawKind::NineSlice { .. } | DrawKind::SpriteAt { .. } | DrawKind::SpritePart { .. }
        | DrawKind::Surface { .. } | DrawKind::SurfacePart { .. } | DrawKind::ExternalAtlasQuad { .. } | DrawKind::Text(_) => {}
    }
    out
}

pub fn parse_bool_flag(raw: &Value, default: bool) -> bool {
    match raw {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(if default { 1.0 } else { 0.0 }) != 0.0,
        Value::String(s) => match s.trim().to_lowercase().as_str() {
            "" => default,
            "si" | "sí" | "yes" | "true" | "1" | "verdadero" | "on" => true,
            "no" | "false" | "0" | "falso" | "off" => false,
            _ => val_to_bool(raw),
        },
        Value::Null => default,
        _ => val_to_bool(raw),
    }
}

impl RustiEngine {
    pub(crate) fn try_exec_draw_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        if self.try_exec_vector_command(inst_id, opcode, inputs) {
            return true;
        }
        if self.try_exec_pen_command(inst_id, opcode, inputs) {
            return true;
        }
        let Some((depth, blend_mode, alpha, tpl_idx, costume_idx, tint, flash_color, flash_amount, inst_ns)) =
            self.pool.items.get(&inst_id).map(|sp| {
                (sp.depth, sp.blend_mode, sp.alpha, sp.template_idx, sp.current_costume,
                 sp.tint, sp.flash_color, sp.flash_amount, sp.nine_slice)
            })
        else {
            return false;
        };
        let (color, kind) = match opcode {
            "draw_rect" => {
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                let w = self.eval_num_input(inst_id, inputs, "W", 60.0);
                let h = self.eval_num_input(inst_id, inputs, "H", 40.0);
                let col = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let filled = parse_bool_flag(&self.eval_value_input(inst_id, inputs, "FILLED"), true);
                (col, DrawKind::Rect { x, y, w, h, filled })
            }
            "draw_line" => {
                let x1 = self.eval_num_input(inst_id, inputs, "X1", 0.0);
                let y1 = self.eval_num_input(inst_id, inputs, "Y1", 0.0);
                let x2 = self.eval_num_input(inst_id, inputs, "X2", 80.0);
                let y2 = self.eval_num_input(inst_id, inputs, "Y2", 0.0);
                let thickness = self.eval_num_input(inst_id, inputs, "THICKNESS", 2.0);
                let col = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                (col, DrawKind::Line { x1, y1, x2, y2, thickness })
            }
            "draw_circle" => {
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                let radius = self.eval_num_input(inst_id, inputs, "RADIUS", 24.0);
                let col = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let filled = parse_bool_flag(&self.eval_value_input(inst_id, inputs, "FILLED"), true);
                (col, DrawKind::Circle { x, y, radius, filled })
            }
            "draw_triangle" => {
                let x1 = self.eval_num_input(inst_id, inputs, "X1", 0.0);
                let y1 = self.eval_num_input(inst_id, inputs, "Y1", 30.0);
                let x2 = self.eval_num_input(inst_id, inputs, "X2", -30.0);
                let y2 = self.eval_num_input(inst_id, inputs, "Y2", -20.0);
                let x3 = self.eval_num_input(inst_id, inputs, "X3", 30.0);
                let y3 = self.eval_num_input(inst_id, inputs, "Y3", -20.0);
                let col = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let filled = parse_bool_flag(&self.eval_value_input(inst_id, inputs, "FILLED"), true);
                (col, DrawKind::Triangle { x1, y1, x2, y2, x3, y3, filled })
            }
            "draw_nineslice" => {
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                let w = self.eval_num_input(inst_id, inputs, "W", 200.0);
                let h = self.eval_num_input(inst_id, inputs, "H", 80.0);
                let costume_ns = self.templates.get(tpl_idx)
                    .and_then(|t| t.costumes.get(costume_idx))
                    .and_then(|c| c.nine_slice);
                let slice = inst_ns.or(costume_ns).unwrap_or_default().sanitized();
                (tint, DrawKind::NineSlice {
                    x, y, w, h, template_idx: tpl_idx, costume_idx, slice,
                    tint, flash_color, flash_amount,
                })
            }
            "draw_sprite_at" => {
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                let w = self.eval_num_input(inst_id, inputs, "W", 64.0);
                let h = self.eval_num_input(inst_id, inputs, "H", 64.0);
                (tint, DrawKind::SpriteAt {
                    x, y, w, h, template_idx: tpl_idx, costume_idx,
                    tint, flash_color, flash_amount,
                })
            }
            "draw_sprite_part" => return self.try_exec_sprite_part(
                inst_id, inputs, depth, blend_mode, alpha, tpl_idx, costume_idx, tint, flash_color, flash_amount,
            ),
            _ => return false,
        };
        if self.surfaces.has_active_target() {
            self.surfaces.push_draw(depth, blend_mode, color, alpha, kind);
        } else if self.in_draw_gui {
            self.gui_draw_queue.push(depth, blend_mode, color, alpha, kind);
        } else {
            self.draw_queue.push(depth, blend_mode, color, alpha, kind);
        }
        true
    }
}


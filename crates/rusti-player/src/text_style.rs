//! Alineación vertical (`TextVAlign`), sombra rápida (`TextShadow`) y comandos de texto por instancia.

use crate::bitmap_font_data::{resolve_font, DEFAULT_FONT_NAME};
use crate::bitmap_text::{measure_text_with_font, sanitize_size, TextAlign, TextDraw};
use crate::draw_2d::DrawKind;
use crate::vector_draw::parse_opacity_01;
use crate::vm::RustiEngine;
use crate::vm_visuals::parse_color_rgb_unit;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Alineación vertical para bloques `draw_text` / `draw_text_ext`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextVAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

impl TextVAlign {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "middle" | "center" | "centre" | "centro" | "medio" => Self::Middle,
            "bottom" | "abajo" | "inferior" => Self::Bottom,
            _ => Self::Top,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Middle => "middle",
            Self::Bottom => "bottom",
        }
    }

    /// Desplazamiento vertical (`+Y` arriba) del borde superior respecto al ancla `y`.
    #[inline]
    pub fn top_offset(self, total_height: f32) -> f32 {
        match self {
            Self::Top => 0.0,
            Self::Middle => total_height * 0.5,
            Self::Bottom => total_height,
        }
    }
}

/// Sombra desplazada rápida emitida justo detrás del texto principal en el mismo `depth`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextShadow {
    pub dx: f32,
    pub dy: f32,
    pub color: [f32; 3],
    pub alpha: f32,
}

/// Estado de estilo de texto almacenado en cada `Instance`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextStyle {
    pub valign: TextVAlign,
    pub shadow: Option<TextShadow>,
}

impl RustiEngine {
    pub fn invalidate_font(&mut self, name: &str) {
        self.font_cache.remove(name.trim());
    }

    pub(crate) fn try_exec_text_command(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> bool {
        match opcode {
            "looks_set_font" => {
                let raw = self.eval_str_input(inst_id, inputs, "FONT");
                let resolved = resolve_font(&mut self.font_cache, &self.project.root_path, &raw);
                self.current_font = if resolved.name.is_empty() {
                    DEFAULT_FONT_NAME.to_string()
                } else {
                    resolved.name.clone()
                };
                true
            }
            "looks_set_text_valign" => {
                let raw = self.eval_str_input(inst_id, inputs, "VALIGN");
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.text_style.valign = TextVAlign::parse(&raw);
                }
                true
            }
            "looks_set_text_shadow" => {
                let dx = self.eval_num_input(inst_id, inputs, "DX", 2.0);
                let dy = self.eval_num_input(inst_id, inputs, "DY", -2.0);
                let color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let alpha = parse_opacity_01(self.eval_num_input(inst_id, inputs, "ALPHA", 0.0));
                if let Some(sp) = self.pool.items.get_mut(&inst_id) {
                    sp.text_style.shadow = if alpha <= 0.001 {
                        None
                    } else {
                        Some(TextShadow { dx, dy, color, alpha })
                    };
                }
                true
            }
            "draw_text" | "draw_text_ext" => {
                let Some((depth, blend_mode, alpha, text_style)) = self
                    .pool
                    .items
                    .get(&inst_id)
                    .map(|sp| (sp.depth, sp.blend_mode, sp.alpha, sp.text_style))
                else {
                    return true;
                };
                let text = self.eval_str_input(inst_id, inputs, "TEXT");
                let x = self.eval_num_input(inst_id, inputs, "X", 0.0);
                let y = self.eval_num_input(inst_id, inputs, "Y", 0.0);
                let size_px = sanitize_size(self.eval_num_input(inst_id, inputs, "SIZE", 16.0));
                let color = parse_color_rgb_unit(&self.eval_value_input(inst_id, inputs, "COLOR"));
                let (align, max_width) = if opcode == "draw_text_ext" {
                    let al = TextAlign::parse(&self.eval_str_input(inst_id, inputs, "ALIGN"));
                    let mw = self.eval_num_input(inst_id, inputs, "MAX_WIDTH", 0.0);
                    (al, if mw.is_finite() && mw > 0.0 { mw } else { 0.0 })
                } else {
                    (TextAlign::Left, 0.0)
                };
                if let Some(sh) = text_style.shadow {
                    let sh_kind = DrawKind::Text(TextDraw {
                        text: text.clone(),
                        font: self.current_font.clone(),
                        x: x + sh.dx,
                        y: y + sh.dy,
                        size_px,
                        align,
                        valign: text_style.valign,
                        max_width,
                    });
                    self.push_active_draw(depth, blend_mode, sh.color, alpha * sh.alpha, sh_kind);
                }
                let kind = DrawKind::Text(TextDraw {
                    text,
                    font: self.current_font.clone(),
                    x,
                    y,
                    size_px,
                    align,
                    valign: text_style.valign,
                    max_width,
                });
                self.push_active_draw(depth, blend_mode, color, alpha, kind);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn try_eval_text_reporter(
        &mut self,
        inst_id: u64,
        opcode: &str,
        inputs: &HashMap<String, Value>,
    ) -> Option<Value> {
        match opcode {
            "text_measure_width" | "text_measure_height" => {
                let text = self.eval_str_input(inst_id, inputs, "TEXT");
                let size_px = sanitize_size(self.eval_num_input(inst_id, inputs, "SIZE", 16.0));
                let font = resolve_font(&mut self.font_cache, &self.project.root_path, &self.current_font);
                let (w, h) = measure_text_with_font(&font, &text, size_px, 0.0);
                Some(if opcode == "text_measure_width" { json!(w) } else { json!(h) })
            }
            "text_measure_height_ext" => {
                let text = self.eval_str_input(inst_id, inputs, "TEXT");
                let size_px = sanitize_size(self.eval_num_input(inst_id, inputs, "SIZE", 16.0));
                let max_w = self.eval_num_input(inst_id, inputs, "MAX_WIDTH", 0.0);
                let font = resolve_font(&mut self.font_cache, &self.project.root_path, &self.current_font);
                let (_, h) = measure_text_with_font(&font, &text, size_px, max_w);
                Some(json!(h))
            }
            _ => None,
        }
    }
}

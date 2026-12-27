use crate::bitmap_font_data::{default_font, resolve_font, BitmapFont, ProportionalGlyph, DEFAULT_FONT_NAME};
use crate::draw_2d::DrawKind;
use crate::vm::RustiEngine;
use crate::vm_visuals::parse_color_rgb_unit;
use serde_json::{json, Value};
use std::collections::HashMap;

const LINE_HEIGHT_FACTOR: f32 = 1.25;

/// Alineación horizontal para texto bitmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "center" | "centre" | "centro" => Self::Center,
            "right" | "derecha" => Self::Right,
            _ => Self::Left,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}

/// Datos serializables de un comando de texto bitmap en las colas de dibujo.
#[derive(Debug, Clone, PartialEq)]
pub struct TextDraw {
    pub text: String,
    pub font: String,
    pub x: f32,
    pub y: f32,
    pub size_px: f32,
    pub align: TextAlign,
    pub max_width: f32,
}

/// Quad de glifo listo para dibujar en lote (coordenadas de escenario, centro `(0,0)`, `+Y` arriba).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextQuad {
    pub pos_rect: [f32; 4], // [x0, y0, x1, y1]
    pub uv_rect: [f32; 4],  // [u0, v0, u1, v1]
}

fn sanitize_size(size_px: f32) -> f32 {
    if size_px.is_finite() { size_px.max(1.0) } else { 16.0 }
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

fn wrap_paragraph(paragraph: &str, max_chars: Option<usize>) -> Vec<String> {
    let Some(limit) = max_chars else {
        return vec![paragraph.to_string()];
    };
    let limit = limit.max(1);
    if paragraph.is_empty() {
        return vec![String::new()];
    }
    let words: Vec<&str> = paragraph.split(' ').collect();
    let mut lines: Vec<String> = Vec::new();
    let mut current: Vec<char> = Vec::new();

    for (wi, word) in words.iter().enumerate() {
        if word.is_empty() {
            // Preserva espacios múltiples solo si caben en la línea actual.
            if wi > 0 && current.len() < limit {
                current.push(' ');
            }
            continue;
        }
        let wchars: Vec<char> = word.chars().collect();
        let need = if current.is_empty() { wchars.len() } else { current.len() + 1 + wchars.len() };
        if need <= limit {
            if !current.is_empty() {
                current.push(' ');
            }
            current.extend_from_slice(&wchars);
            continue;
        }
        if !current.is_empty() {
            lines.push(current.iter().collect());
            current.clear();
        }
        let mut idx = 0usize;
        while wchars.len() - idx > limit {
            lines.push(wchars[idx..idx + limit].iter().collect());
            idx += limit;
        }
        current.extend_from_slice(&wchars[idx..]);
    }
    lines.push(current.iter().collect());
    lines
}

fn layout_lines(font: &BitmapFont, text: &str, size_px: f32, max_width: f32) -> (Vec<String>, f32, f32, f32) {
    let glyph_h = sanitize_size(size_px);
    let scale = glyph_h / font.char_h.max(1) as f32;
    let glyph_w = (font.char_w.max(1) as f32) * scale;
    let line_h = glyph_h * LINE_HEIGHT_FACTOR;
    let max_chars = if max_width.is_finite() && max_width > 0.0 {
        Some((max_width / glyph_w.max(1e-4)).floor().max(1.0) as usize)
    } else {
        None
    };

    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        let clean = raw_line.trim_end_matches('\r');
        lines.extend(wrap_paragraph(clean, max_chars));
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    (lines, glyph_w, glyph_h, line_h)
}

fn prop_glyph<'a>(props: &'a HashMap<char, ProportionalGlyph>, ch: char) -> Option<&'a ProportionalGlyph> {
    props.get(&ch).or_else(|| props.get(&'?'))
}

fn prop_str_width(props: &HashMap<char, ProportionalGlyph>, s: &str, scale: f32) -> f32 {
    s.chars().map(|ch| prop_glyph(props, ch).map_or(0.0, |g| g.advance * scale)).sum()
}

fn wrap_paragraph_prop(paragraph: &str, props: &HashMap<char, ProportionalGlyph>, scale: f32, max_w: Option<f32>) -> Vec<String> {
    let Some(limit) = max_w else { return vec![paragraph.to_string()]; };
    if paragraph.is_empty() { return vec![String::new()]; }
    let space_w = prop_glyph(props, ' ').map_or(0.0, |g| g.advance * scale);
    let (mut lines, mut cur, mut cur_w) = (Vec::new(), String::new(), 0.0f32);
    for (wi, word) in paragraph.split(' ').enumerate() {
        if word.is_empty() {
            if wi > 0 && cur_w + space_w <= limit { cur.push(' '); cur_w += space_w; }
            continue;
        }
        let ww = prop_str_width(props, word, scale);
        let need = if cur.is_empty() { ww } else { cur_w + space_w + ww };
        if need <= limit + 1e-4 {
            if !cur.is_empty() { cur.push(' '); cur_w += space_w; }
            cur.push_str(word); cur_w += ww;
            continue;
        }
        if !cur.is_empty() { lines.push(std::mem::take(&mut cur)); cur_w = 0.0; }
        for ch in word.chars() {
            let cw = prop_glyph(props, ch).map_or(0.0, |g| g.advance * scale);
            if !cur.is_empty() && cur_w + cw > limit + 1e-4 {
                lines.push(std::mem::take(&mut cur)); cur_w = 0.0;
            }
            cur.push(ch); cur_w += cw;
        }
    }
    lines.push(cur);
    lines
}

/// Mide `(ancho, alto)` en píxeles de escenario usando la fuente `"default"`.
pub fn measure_text(text: &str, size_px: f32, max_width: f32) -> (f32, f32) {
    measure_text_with_font(&default_font(), text, size_px, max_width)
}

/// Mide `(ancho, alto)` en píxeles de escenario para una fuente bitmap o proporcional.
pub fn measure_text_with_font(font: &BitmapFont, text: &str, size_px: f32, max_width: f32) -> (f32, f32) {
    if text.is_empty() { return (0.0, 0.0); }
    let glyph_h = sanitize_size(size_px);
    if let Some(props) = &font.proportional {
        let scale = glyph_h / font.base_size.max(1.0);
        let line_h = font.line_height.max(1.0) * scale;
        let max_w = (max_width.is_finite() && max_width > 0.0).then_some(max_width);
        let mut lines = Vec::new();
        for raw in text.split('\n') { lines.extend(wrap_paragraph_prop(raw.trim_end_matches('\r'), props, scale, max_w)); }
        if lines.is_empty() { lines.push(String::new()); }
        let width = lines.iter().map(|l| prop_str_width(props, l, scale)).fold(0.0f32, f32::max);
        let height = if lines.len() <= 1 { glyph_h } else { (lines.len() - 1) as f32 * line_h + glyph_h };
        return (width, height);
    }
    let (lines, glyph_w, glyph_h, line_h) = layout_lines(font, text, size_px, max_width);
    let max_len = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let height = if lines.len() <= 1 { glyph_h } else { (lines.len() - 1) as f32 * line_h + glyph_h };
    (max_len as f32 * glyph_w, height)
}

/// Genera los quads de glifos en coordenadas de escenario (centro `(0, 0)`, `+Y` arriba) usando `"default"`.
pub fn build_text_quads(text: &str, x: f32, y: f32, size_px: f32, align: TextAlign, max_width: f32) -> Vec<TextQuad> {
    build_text_quads_with_font(&default_font(), text, x, y, size_px, align, max_width)
}

/// Genera los quads de glifos para una fuente bitmap fija o proporcional.
/// `(x, y)` marca el ancla horizontal (`left`/`center`/`right`) y el borde superior de la primera línea.
pub fn build_text_quads_with_font(
    font: &BitmapFont, text: &str, x: f32, y: f32, size_px: f32, align: TextAlign, max_width: f32,
) -> Vec<TextQuad> {
    if text.is_empty() { return Vec::new(); }
    let (x, y, glyph_h) = (finite(x), finite(y), sanitize_size(size_px));
    let mut quads = Vec::new();
    if let Some(props) = &font.proportional {
        let scale = glyph_h / font.base_size.max(1.0);
        let (line_h, ascent) = (font.line_height.max(1.0) * scale, font.ascent * scale);
        let max_w = (max_width.is_finite() && max_width > 0.0).then_some(max_width);
        let mut lines = Vec::new();
        for raw in text.split('\n') { lines.extend(wrap_paragraph_prop(raw.trim_end_matches('\r'), props, scale, max_w)); }
        for (row, line) in lines.iter().enumerate() {
            let line_w = prop_str_width(props, line, scale);
            let mut pen_x = match align { TextAlign::Left => x, TextAlign::Center => x - line_w * 0.5, TextAlign::Right => x - line_w };
            let baseline_y = y - (row as f32) * line_h - ascent;
            for ch in line.chars() {
                let Some(g) = prop_glyph(props, ch) else { continue };
                if ch != ' ' && g.w > 0.0 && g.h > 0.0 && g.uv[2] > g.uv[0] {
                    let x0 = pen_x + g.x_offset * scale;
                    let top_y = baseline_y - g.y_offset * scale;
                    quads.push(TextQuad { pos_rect: [x0, top_y - g.h * scale, x0 + g.w * scale, top_y], uv_rect: g.uv });
                }
                pen_x += g.advance * scale;
            }
        }
        return quads;
    }
    let (lines, glyph_w, glyph_h, line_h) = layout_lines(font, text, size_px, max_width);
    for (row, line) in lines.iter().enumerate() {
        let char_count = line.chars().count();
        if char_count == 0 { continue; }
        let line_w = char_count as f32 * glyph_w;
        let start_x = match align { TextAlign::Left => x, TextAlign::Center => x - line_w * 0.5, TextAlign::Right => x - line_w };
        let top_y = y - (row as f32) * line_h;
        for (col, ch) in line.chars().enumerate() {
            if ch == ' ' { continue; }
            let x0 = start_x + (col as f32) * glyph_w;
            quads.push(TextQuad { pos_rect: [x0, top_y - glyph_h, x0 + glyph_w, top_y], uv_rect: font.glyph_uv(ch) });
        }
    }
    quads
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
            "draw_text" | "draw_text_ext" => {
                let Some((depth, blend_mode, alpha)) = self
                    .pool
                    .items
                    .get(&inst_id)
                    .map(|sp| (sp.depth, sp.blend_mode, sp.alpha))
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
                let kind = DrawKind::Text(TextDraw {
                    text,
                    font: self.current_font.clone(),
                    x,
                    y,
                    size_px,
                    align,
                    max_width,
                });
                if self.surfaces.has_active_target() {
                    self.surfaces.push_draw(depth, blend_mode, color, alpha, kind);
                } else if self.in_draw_gui {
                    self.gui_draw_queue.push(depth, blend_mode, color, alpha, kind);
                } else {
                    self.draw_queue.push(depth, blend_mode, color, alpha, kind);
                }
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
            _ => None,
        }
    }
}


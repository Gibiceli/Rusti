use crate::catalog::BlockShape;
use crate::custom_blocks::{
    self, CustomBlockDef, ParamKind,
};
use crate::inline_inputs::{self, InlineKind, InputSlotHit};
use crate::join_controls::build_hex_rect;
use crate::reporters::{self, EmbeddedExprHit, ExprRegistry, SlotDropTarget};
use crate::shapes;
use egui::epaint::Shape;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct ParamChipHit {
    pub def_block_id: String,
    pub rect: Rect,
    pub name: String,
    pub kind: ParamKind,
}

pub const MYBLOCKS_FILL: Color32 = Color32::from_rgb(255, 102, 128);
pub const MYBLOCKS_STROKE: Color32 = Color32::from_rgb(204, 76, 99);
pub const MYBLOCKS_PARAM_FILL: Color32 = Color32::from_rgb(255, 77, 106);
pub const MYBLOCKS_PARAM_STROKE: Color32 = Color32::from_rgb(186, 56, 78);
pub const MYBLOCKS_DEFAULT_HEX: &str = "#FF6680";
pub const MYBLOCKS_PRESET_COLORS: &[&str] = &[
    "#FF6680", "#E05252", "#F28B30", "#E0B224", "#4CB963",
    "#00BFA5", "#38BDF8", "#4C97FF", "#8B5CF6", "#A16207",
];

fn darken_rgb(c: Color32, factor: f32) -> Color32 {
    let f = factor.clamp(0.0, 1.0);
    Color32::from_rgb(
        (c.r() as f32 * f).round() as u8,
        (c.g() as f32 * f).round() as u8,
        (c.b() as f32 * f).round() as u8,
    )
}

/// Returns `(fill, stroke, param_fill, param_stroke)` for an optional `#RRGGBB` custom block color.
pub fn colors_for_hex(hex: Option<&str>) -> (Color32, Color32, Color32, Color32) {
    if let Some(fill) = hex.and_then(crate::catalog::parse_hex) {
        return (fill, darken_rgb(fill, 0.78), darken_rgb(fill, 0.86), darken_rgb(fill, 0.66));
    }
    (MYBLOCKS_FILL, MYBLOCKS_STROKE, MYBLOCKS_PARAM_FILL, MYBLOCKS_PARAM_STROKE)
}

/// Returns `(fill, stroke, param_fill, param_stroke)` for a `procedures_definition` or `procedures_call*` block.
pub fn colors_for_block(block: &BlockDef) -> (Color32, Color32, Color32, Color32) {
    let hex = block.fields.get("COLOR").or_else(|| block.fields.get("color"))
        .map(custom_blocks::parse::val_to_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    colors_for_hex(hex.as_deref())
}

pub fn measure_param_chip(name: &str, kind: ParamKind, zoom: f32) -> (f32, f32) {
    let pad = if kind == ParamKind::Boolean { 18.0 * zoom } else { 14.0 * zoom };
    let w = ((name.chars().count().max(1) as f32) * 5.8 * zoom + pad).max(34.0 * zoom);
    (w, 20.0 * zoom)
}

pub fn draw_param_chip(painter: &Painter, rect: Rect, name: &str, kind: ParamKind, zoom: f32, fill: Color32, stroke: Stroke) {
    let shape = match kind {
        ParamKind::Boolean => BlockShape::Boolean,
        ParamKind::StringNumber => BlockShape::Reporter,
    };
    shapes::draw_block_shape(painter, rect, shape, zoom, fill, stroke);
    let font = FontId::proportional((9.8 * zoom).clamp(8.0, 15.0));
    painter.text(rect.center(), Align2::CENTER_CENTER, name, font, Color32::WHITE);
}

pub fn measure_def_header(def: &CustomBlockDef, zoom: f32) -> (f32, f32) {
    let gap = 5.0 * zoom;
    let mut w = 22.0 * zoom + 7.0 * 6.8 * zoom + gap + (def.name.chars().count().max(1) as f32) * 6.8 * zoom + gap;
    for p in &def.params { w += measure_param_chip(&p.name, p.kind, zoom).0 + gap; }
    if def.warp { w += 76.0 * zoom + gap; }
    (w.max(156.0 * zoom), 30.0 * zoom)
}

pub fn paint_def_header(painter: &Painter, def_block_id: &str, hdr: Rect, def: &CustomBlockDef, zoom: f32, chip_hits: &mut Vec<ParamChipHit>) {
    let font = FontId::proportional((11.2 * zoom).clamp(8.0, 17.0));
    let cy = hdr.center().y;
    let mut x = hdr.min.x + 10.0 * zoom;
    let gap = 5.0 * zoom;
    let g_def = painter.layout_no_wrap("definir".into(), font.clone(), Color32::WHITE);
    painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, "definir", font.clone(), Color32::WHITE);
    x += g_def.size().x + gap;
    let g_name = painter.layout_no_wrap(def.name.clone(), font.clone(), Color32::WHITE);
    painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, &def.name, font.clone(), Color32::WHITE);
    x += g_name.size().x + gap;
    let safe_hdr = hdr.shrink2(Vec2::new(2.0 * zoom, 1.5 * zoom));
    let (_, _, pf, ps) = custom_blocks::colors_for_hex(def.color.as_deref());
    for p in &def.params {
        let (cw, ch) = measure_param_chip(&p.name, p.kind, zoom);
        let r = Rect::from_min_size(Pos2::new(x, cy - ch * 0.5), Vec2::new(cw, ch));
        draw_param_chip(painter, r, &p.name, p.kind, zoom, pf, Stroke::new(1.0_f32, ps));
        let hit_r = r.intersect(safe_hdr);
        if hit_r.is_positive() {
            chip_hits.push(ParamChipHit { def_block_id: def_block_id.to_string(), rect: hit_r, name: p.name.clone(), kind: p.kind });
        }
        x += cw + gap;
    }
    if def.warp {
        let bf = FontId::proportional((8.8 * zoom).clamp(7.0, 13.0));
        let g = painter.layout_no_wrap("sin refresco".into(), bf.clone(), Color32::WHITE);
        let br = Rect::from_min_size(Pos2::new(x, cy - 8.5 * zoom), Vec2::new(g.size().x + 10.0 * zoom, 17.0 * zoom));
        painter.rect_filled(br, Rounding::same(8.0 * zoom), Color32::from_rgba_unmultiplied(0, 0, 0, 72));
        painter.text(br.center(), Align2::CENTER_CENTER, "sin refresco", bf, Color32::from_rgb(255, 240, 200));
    }
}

pub fn measure_call_header(block: &BlockDef, catalog: &crate::catalog::BlockCatalog, blocks: &HashMap<String, BlockDef>, zoom: f32, depth: usize) -> (f32, f32) {
    let Some(def) = custom_blocks::parse_proc_call_block(block) else { return (140.0 * zoom, 30.0 * zoom); };
    let gap = 5.0 * zoom;
    let mut w = 20.0 * zoom + (def.name.chars().count().max(1) as f32) * 6.2 * zoom + gap;
    let mut max_h = 30.0 * zoom;
    for p in &def.params {
        if let Some(cid) = reporters::connected_expr_id(block, &p.id, catalog, blocks) {
            let (cw, ch) = reporters::measure_block_header(&cid, catalog, blocks, zoom, depth + 1);
            w += cw + gap;
            max_h = max_h.max(ch + 8.0 * zoom);
        } else {
            let val = block.inputs.get(&p.id).map(|v| inline_inputs::resolve_input_preview(v, blocks)).unwrap_or_default();
            let sw = if p.kind == ParamKind::Boolean { 28.0 * zoom } else { ((val.chars().count().max(1) as f32) * 6.0 * zoom + 14.0 * zoom).max(24.0 * zoom) };
            w += sw + gap;
        }
    }
    (w.max(108.0 * zoom), max_h)
}

#[allow(clippy::too_many_arguments)]
pub fn paint_call_header(
    painter: &Painter, block_id: &str, block: &BlockDef, hdr: Rect,
    catalog: &crate::catalog::BlockCatalog, blocks: &HashMap<String, BlockDef>,
    zoom: f32, hits: &mut Vec<InputSlotHit>, exprs: &mut ExprRegistry, depth: usize,
) {
    let Some(def) = custom_blocks::parse_proc_call_block(block) else { return; };
    let font = FontId::proportional((11.2 * zoom).clamp(8.0, 17.0));
    let pill_font = FontId::proportional((10.2 * zoom).clamp(7.8, 16.0));
    let cy = hdr.center().y + 1.0 * zoom;
    let mut x = hdr.min.x + 10.0 * zoom;
    let gap = 5.0 * zoom;
    let pill_h = (19.0 * zoom).min(hdr.height() - 5.0 * zoom).max(13.0);
    let g_name = painter.layout_no_wrap(def.name.clone(), font.clone(), Color32::WHITE);
    painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, &def.name, font, Color32::WHITE);
    x += g_name.size().x + gap;
    for p in &def.params {
        let is_bool = p.kind == ParamKind::Boolean;
        if let Some(cid) = reporters::connected_expr_id(block, &p.id, catalog, blocks) {
            let Some(child) = blocks.get(&cid) else { continue };
            let c_shape = if custom_blocks::is_callable_expr(&child.opcode) { BlockShape::Reporter } else { catalog.get_block(&child.opcode).map(|s| s.shape).unwrap_or(BlockShape::Reporter) };
            let (cw, ch) = reporters::measure_block_header(&cid, catalog, blocks, zoom, depth + 1);
            let cr = Rect::from_min_size(Pos2::new(x, cy - ch * 0.5), Vec2::new(cw, ch));
            let (cf, cs) = catalog.colors_for_opcode(&child.opcode);
            shapes::draw_block_shape(painter, cr, c_shape, zoom, cf, Stroke::new(1.15_f32, cs));
            exprs.embedded_hits.push(EmbeddedExprHit { block_id: cid.clone(), parent_id: block_id.into(), slot_name: p.id.clone(), rect: cr, shape: c_shape });
            exprs.slot_targets.push(SlotDropTarget { parent_id: block_id.into(), slot_name: p.id.clone(), rect: cr, is_boolean: is_bool, occupied_id: Some(cid.clone()) });
            reporters::paint_block_header(painter, &cid, child, cr, c_shape, catalog, blocks, zoom, hits, exprs, depth + 1);
            x += cw + gap;
            continue;
        }
        let val = block.inputs.get(&p.id).map(|v| inline_inputs::resolve_input_preview(v, blocks)).unwrap_or_default();
        let pr = if is_bool {
            let r = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(28.0 * zoom, pill_h));
            painter.add(Shape::convex_polygon(build_hex_rect(r), Color32::from_rgba_unmultiplied(0, 0, 0, 74), Stroke::NONE));
            r
        } else {
            let text = if val.is_empty() { " " } else { val.as_str() };
            let g = painter.layout_no_wrap(text.into(), pill_font.clone(), Color32::from_rgb(32, 40, 36));
            let pw = (g.size().x + 12.0 * zoom).max(24.0 * zoom);
            let r = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(pw, pill_h));
            painter.rect_filled(r, Rounding::same(pill_h * 0.5), Color32::from_rgb(248, 250, 249));
            painter.rect_stroke(r, Rounding::same(pill_h * 0.5), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)));
            painter.text(r.center(), Align2::CENTER_CENTER, text, pill_font.clone(), Color32::from_rgb(32, 40, 36));
            hits.push(InputSlotHit { rect: r, block_id: block_id.into(), slot_name: p.id.clone(), is_field: false, kind: InlineKind::Text, value: val, opcode: block.opcode.clone() });
            r
        };
        exprs.slot_targets.push(SlotDropTarget { parent_id: block_id.into(), slot_name: p.id.clone(), rect: pr, is_boolean: is_bool, occupied_id: None });
        x += pr.width() + gap;
    }
}


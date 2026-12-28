use crate::catalog::{BlockCatalog, BlockShape, BlockSpec};
use crate::inline_inputs::{self, InlineKind, InputSlotHit, LabelSegment};
use crate::layout::extract_input_block_id;
use crate::shapes;
use egui::epaint::Shape;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::project::BlockDef;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct SlotDropTarget { pub parent_id: String, pub slot_name: String, pub rect: Rect, pub is_boolean: bool, pub occupied_id: Option<String> }
#[derive(Debug, Clone)]
pub struct EmbeddedExprHit { pub block_id: String, pub parent_id: String, pub slot_name: String, pub rect: Rect, pub shape: BlockShape }
#[derive(Debug, Clone, Default)]
pub struct ExprRegistry {
    pub slot_targets: Vec<SlotDropTarget>,
    pub embedded_hits: Vec<EmbeddedExprHit>,
    pub join_hits: Vec<crate::join_controls::JoinControlHit>,
    pub branch_hits: Vec<crate::multi_branch::MultiBranchHit>,
    pub param_chip_hits: Vec<crate::custom_blocks::ParamChipHit>,
}
impl ExprRegistry {
    pub fn clear(&mut self) { self.slot_targets.clear(); self.embedded_hits.clear(); self.join_hits.clear(); self.branch_hits.clear(); self.param_chip_hits.clear(); }
    pub fn hit_test_embedded(&self, pos: Pos2) -> Option<&EmbeddedExprHit> { self.embedded_hits.iter().rev().find(|h| h.rect.contains(pos)) }
}

pub fn is_expr_shape(shape: BlockShape) -> bool { matches!(shape, BlockShape::Reporter | BlockShape::Boolean) }
pub fn slot_kind_for(spec: Option<&BlockSpec>, slot: &str) -> String {
    if let Some(dk) = spec.and_then(|s| crate::join_controls::dynamic_slot_kind(&s.opcode, slot).or_else(|| crate::multi_branch::dynamic_slot_kind(&s.opcode, slot))) { return dk.to_string(); }
    spec.and_then(|s| s.inputs.iter().find(|i| i.name == slot)).map(|i| i.kind.clone()).unwrap_or_else(|| "text".to_string())
}
pub fn slot_accepts_expr(slot_kind: &str, expr_shape: BlockShape) -> bool {
    if matches!(slot_kind, "substack" | "field") { return false; }
    match slot_kind { "boolean" => expr_shape == BlockShape::Boolean, _ => is_expr_shape(expr_shape) }
}

/// Dibuja un triangulito desplegable con `egui::Painter` (sin depender del glifo Unicode `▾`).
pub fn draw_dropdown_arrow(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let (hw, hh) = (size * 0.52, size * 0.32);
    painter.add(Shape::convex_polygon(vec![Pos2::new(center.x - hw, center.y - hh), Pos2::new(center.x + hw, center.y - hh), Pos2::new(center.x, center.y + hh)], color, Stroke::NONE));
}

/// Mide de adentro hacia afuera `(ancho, alto)` de la cabecera de `block_id`,
/// expandiendo recursivamente para envolver cualquier reporter o booleano anidado.
pub fn measure_block_header(block_id: &str, catalog: &BlockCatalog, blocks: &HashMap<String, BlockDef>, zoom: f32, depth: usize) -> (f32, f32) {
    let Some(block) = blocks.get(block_id) else { return (120.0 * zoom, 30.0 * zoom); };
    if block.opcode == "procedures_definition" {
        if let Some(d) = crate::custom_blocks::parse_proc_def_block(block_id, block, blocks) { return crate::custom_blocks::measure_def_header(&d, zoom); }
    } else if block.opcode == "procedures_call" { return crate::custom_blocks::measure_call_header(block, catalog, blocks, zoom, depth); }
    let spec = catalog.get_block(&block.opcode);
    let shape = spec.map(|s| s.shape).unwrap_or(BlockShape::Stack);
    let is_expr = is_expr_shape(shape);
    let min_h = if is_expr { 22.0 * zoom } else { 30.0 * zoom };
    if depth > 10 { return (120.0 * zoom, min_h); }

    let pad_x = if shape == BlockShape::Boolean { 12.0 * zoom } else { 10.0 * zoom };
    let gap = 5.0 * zoom;
    let char_w = if is_expr { 5.9 * zoom } else { 6.2 * zoom };
    let mut w = pad_x * 2.0;
    let mut max_h = min_h;

    for seg in crate::join_controls::effective_label_segments(&block.opcode, block, spec.map(|s| s.label.as_str()).unwrap_or(&block.opcode)) {
        match seg {
            LabelSegment::Text(t) => {
                let text = t.trim();
                if !text.is_empty() {
                    w += (text.chars().count() as f32) * char_w + gap;
                }
            }
            LabelSegment::Slot(name) => {
                if let Some(cid) = connected_expr_id(block, &name, catalog, blocks) {
                    let (cw, ch) = measure_block_header(&cid, catalog, blocks, zoom, depth + 1);
                    w += cw + gap;
                    max_h = max_h.max(ch + 8.0 * zoom);
                } else {
                    let (kind, _, val) = inline_inputs::resolve_slot(block, spec, &name, blocks);
                    let disp = if kind == InlineKind::Dropdown { inline_inputs::dropdown_display_label(&name, &val) } else { val.as_str() };
                    let slot_w = match kind {
                        InlineKind::EmptyBool => 28.0 * zoom,
                        InlineKind::Color => 26.0 * zoom,
                        InlineKind::Dropdown => ((disp.chars().count().max(2) as f32) * 5.9 * zoom + 24.0 * zoom).max(34.0 * zoom),
                        _ => ((val.chars().count().max(1) as f32) * 6.0 * zoom + 14.0 * zoom).max(24.0 * zoom),
                    };
                    w += slot_w + gap;
                }
            }
        }
    }
    if crate::join_controls::is_extensible_join(&block.opcode) { w += crate::join_controls::buttons_total_width(zoom); }
    if crate::multi_branch::is_multi_branch(&block.opcode) { w += crate::multi_branch::buttons_total_width(&block.opcode, zoom); }
    let min_w = if is_expr { 44.0 * zoom } else { 156.0 * zoom };
    ((w - gap * 0.3).max(min_w), max_h)
}

pub fn connected_expr_id(block: &BlockDef, slot: &str, catalog: &BlockCatalog, blocks: &HashMap<String, BlockDef>) -> Option<String> {
    let cid = extract_input_block_id(&block.inputs, slot)?;
    let child = blocks.get(&cid)?;
    let shape = catalog.get_block(&child.opcode).map(|s| s.shape).unwrap_or(BlockShape::Stack);
    (is_expr_shape(shape) || crate::custom_blocks::is_callable_expr(&child.opcode)).then_some(cid)
}

/// Dibuja la cabecera de un bloque y recursivamente todos los reporteros ovalados
/// y booleanos hexagonales anidados dentro de sus slots.
#[allow(clippy::too_many_arguments)]
pub fn paint_block_header(
    painter: &Painter,
    block_id: &str,
    block: &BlockDef,
    hdr: Rect,
    shape: BlockShape,
    catalog: &BlockCatalog,
    blocks: &HashMap<String, BlockDef>,
    zoom: f32,
    hits: &mut Vec<InputSlotHit>,
    exprs: &mut ExprRegistry,
    depth: usize,
) {
    if depth > 10 { return; }
    if block.opcode == "procedures_definition" {
        if let Some(d) = crate::custom_blocks::parse_proc_def_block(block_id, block, blocks) {
            crate::custom_blocks::paint_def_header(painter, block_id, hdr, &d, zoom, &mut exprs.param_chip_hits);
            return;
        }
    } else if block.opcode == "procedures_call" {
        crate::custom_blocks::paint_call_header(painter, block_id, block, hdr, catalog, blocks, zoom, hits, exprs, depth);
        return;
    }
    let spec = catalog.get_block(&block.opcode);
    let is_expr = is_expr_shape(shape);
    let font = FontId::proportional(((if is_expr { 10.4 } else { 11.2 }) * zoom).clamp(8.0, 17.0));
    let pill_font = FontId::proportional((10.4 * zoom).clamp(7.8, 16.0));
    let y_off = if matches!(shape, BlockShape::Hat | BlockShape::Reporter | BlockShape::Boolean) { 0.0 } else { 1.0 * zoom };
    let cy = hdr.center().y + y_off;
    let pad_x = if shape == BlockShape::Boolean { 12.0 * zoom } else { 10.0 * zoom };
    let mut x = hdr.min.x + pad_x;
    let gap = 5.0 * zoom;
    let pill_h = (19.0 * zoom).min(hdr.height() - 5.0 * zoom).max(13.0);

    for seg in crate::join_controls::effective_label_segments(&block.opcode, block, spec.map(|s| s.label.as_str()).unwrap_or(&block.opcode)) {
        match seg {
            LabelSegment::Text(t) => {
                let text = t.trim();
                if text.is_empty() { continue; }
                let g = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
                painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, text, font.clone(), Color32::WHITE);
                x += g.size().x + gap;
            }
            LabelSegment::Slot(name) => {
                let sk = slot_kind_for(spec, &name);
                if let Some(cid) = connected_expr_id(block, &name, catalog, blocks) {
                    let Some(child) = blocks.get(&cid) else { continue };
                    let c_shape = if crate::custom_blocks::is_callable_expr(&child.opcode) { BlockShape::Reporter } else { catalog.get_block(&child.opcode).map(|s| s.shape).unwrap_or(BlockShape::Reporter) };
                    let (cw, ch) = measure_block_header(&cid, catalog, blocks, zoom, depth + 1);
                    let cr = Rect::from_min_size(Pos2::new(x, cy - ch * 0.5), Vec2::new(cw, ch));
                    let (cf, cs) = if crate::custom_blocks::is_callable_expr(&child.opcode) {
                        let (bf, bs, _, _) = crate::custom_blocks::colors_for_block(child);
                        (bf, bs)
                    } else {
                        catalog.colors_for_opcode(&child.opcode)
                    };
                    shapes::draw_block_shape(painter, cr, c_shape, zoom, cf, Stroke::new(1.15_f32, cs));
                    exprs.embedded_hits.push(EmbeddedExprHit {
                        block_id: cid.clone(), parent_id: block_id.to_string(),
                        slot_name: name.clone(), rect: cr, shape: c_shape,
                    });
                    if sk != "field" && sk != "substack" {
                        exprs.slot_targets.push(SlotDropTarget {
                            parent_id: block_id.to_string(), slot_name: name.clone(),
                            rect: cr, is_boolean: sk == "boolean", occupied_id: Some(cid.clone()),
                        });
                    }
                    paint_block_header(painter, &cid, child, cr, c_shape, catalog, blocks, zoom, hits, exprs, depth + 1);
                    x += cw + gap;
                    continue;
                }

                let (kind, is_field, val) = inline_inputs::resolve_slot(block, spec, &name, blocks);
                let pr = match kind {
                    InlineKind::EmptyBool => {
                        let r = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(28.0 * zoom, pill_h));
                        let hex = build_hex_rect(r);
                        painter.add(Shape::convex_polygon(hex, Color32::from_rgba_unmultiplied(0, 0, 0, 74), Stroke::NONE));
                        r
                    }
                    InlineKind::Color => {
                        let r = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(26.0 * zoom, pill_h));
                        crate::color_input::paint_color_swatch(painter, r, &val, zoom);
                        r
                    }
                    InlineKind::Dropdown => {
                        let disp = inline_inputs::dropdown_display_label(&name, &val);
                        let text = if disp.is_empty() { "..." } else { disp };
                        let g = painter.layout_no_wrap(text.to_string(), pill_font.clone(), Color32::WHITE);
                        let pw = (g.size().x + 20.0 * zoom).max(34.0 * zoom);
                        let r = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(pw, pill_h));
                        painter.rect_filled(r, Rounding::same(pill_h * 0.35), Color32::from_rgba_unmultiplied(0, 0, 0, 52));
                        painter.rect_stroke(r, Rounding::same(pill_h * 0.35), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)));
                        painter.text(Pos2::new(r.min.x + 7.0 * zoom, r.center().y), Align2::LEFT_CENTER, text, pill_font.clone(), Color32::WHITE);
                        draw_dropdown_arrow(painter, Pos2::new(r.max.x - 8.5 * zoom, r.center().y), 7.0 * zoom, Color32::WHITE);
                        r
                    }
                    _ => {
                        let text = if val.is_empty() { " " } else { val.as_str() };
                        let g = painter.layout_no_wrap(text.to_string(), pill_font.clone(), Color32::WHITE);
                        let pw = (g.size().x + 12.0 * zoom).max(24.0 * zoom);
                        let r = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(pw, pill_h));
                        let bg = if kind == InlineKind::Connected { Color32::from_rgba_unmultiplied(0, 0, 0, 72) } else { Color32::from_rgb(248, 250, 249) };
                        let fg = if kind == InlineKind::Connected { Color32::from_rgb(235, 245, 240) } else { Color32::from_rgb(32, 40, 36) };
                        painter.rect_filled(r, Rounding::same(pill_h * 0.5), bg);
                        if kind != InlineKind::Connected {
                            painter.rect_stroke(r, Rounding::same(pill_h * 0.5), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)));
                        }
                        painter.text(r.center(), Align2::CENTER_CENTER, text, pill_font.clone(), fg);
                        r
                    }
                };
                if sk != "field" && sk != "substack" {
                    exprs.slot_targets.push(SlotDropTarget {
                        parent_id: block_id.to_string(), slot_name: name.clone(),
                        rect: pr, is_boolean: sk == "boolean", occupied_id: None,
                    });
                }
                if inline_inputs::is_editable(kind) {
                    hits.push(InputSlotHit { rect: pr, block_id: block_id.to_string(), slot_name: name, is_field, kind, value: val, opcode: block.opcode.clone() });
                }
                x += pr.width() + gap;
            }
        }
    }
    if crate::join_controls::is_extensible_join(&block.opcode) {
        let can_rm = crate::join_controls::join_input_count(block) > crate::join_controls::MIN_JOIN_INPUTS;
        crate::join_controls::draw_join_buttons(painter, x, cy, can_rm, zoom, block_id, &mut exprs.join_hits);
    }
    if crate::multi_branch::is_multi_branch(&block.opcode) {
        crate::multi_branch_paint::draw_branch_buttons(painter, x, cy, block, zoom, block_id, &mut exprs.branch_hits);
    }
}

use crate::join_controls::build_hex_rect;

/// Busca el slot compatible más pequeño bajo `pointer_pos` (excluyendo el propio subárbol).
pub fn find_expr_drop_target(
    pointer_pos: Pos2,
    expr_shape: BlockShape,
    subtree_ids: &HashSet<String>,
    exprs: &ExprRegistry,
    blocks: &HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
) -> Option<SlotDropTarget> {
    if !is_expr_shape(expr_shape) {
        return None;
    }
    exprs.slot_targets.iter().filter(|t| {
        if !t.rect.expand(5.0).contains(pointer_pos) || subtree_ids.contains(&t.parent_id) {
            return false;
        }
        let sk = blocks.get(&t.parent_id).map(|b| {
            if b.opcode == "procedures_call" { crate::custom_blocks::call_slot_kind(b, &t.slot_name).to_string() }
            else { slot_kind_for(catalog.get_block(&b.opcode), &t.slot_name) }
        }).unwrap_or_default();
        slot_accepts_expr(&sk, expr_shape)
    }).min_by(|a, b| (a.rect.width() * a.rect.height()).total_cmp(&(b.rect.width() * b.rect.height()))).cloned()
}

pub fn draw_expr_drop_highlight(painter: &Painter, target: &SlotDropTarget, zoom: f32) {
    let glow = Color32::from_rgba_unmultiplied(255, 224, 102, 70);
    let stroke = Stroke::new((2.4 * zoom).max(1.8), Color32::from_rgb(255, 232, 128));
    let r = target.rect.expand(2.5);
    if target.is_boolean {
        let hex = build_hex_rect(r);
        painter.add(Shape::convex_polygon(hex, glow, stroke));
    } else {
        painter.rect(r, Rounding::same(r.height() * 0.5), glow, stroke);
    }
}

/// Restaura el valor literal por defecto de un input al extraer un reporter/booleano.
pub fn restore_default_input(parent: &mut BlockDef, slot_name: &str, catalog: &BlockCatalog) {
    if parent.opcode == "procedures_call" {
        if crate::custom_blocks::call_slot_kind(parent, slot_name) == "boolean" { parent.inputs.remove(slot_name); }
        else { parent.inputs.insert(slot_name.to_string(), json!([1, [10, ""]])); }
        return;
    }
    let spec = catalog.get_block(&parent.opcode);
    let inp = spec.and_then(|s| s.inputs.iter().find(|i| i.name == slot_name));
    match inp.map(|i| i.kind.as_str()) {
        Some("boolean") | Some("substack") => { parent.inputs.remove(slot_name); }
        None if crate::join_controls::dynamic_slot_kind(&parent.opcode, slot_name).is_some() => { parent.inputs.insert(slot_name.to_string(), json!([1, [10, ""]])); }
        None if crate::multi_branch::dynamic_slot_kind(&parent.opcode, slot_name) == Some("string") => { parent.inputs.insert(slot_name.to_string(), json!([1, [10, ""]])); }
        None => { parent.inputs.remove(slot_name); }
        Some("number") | Some("angle") => { parent.inputs.insert(slot_name.to_string(), json!([1, [4, inp.unwrap().default]])); }
        Some("color") => { parent.inputs.insert(slot_name.to_string(), json!([1, [9, inp.unwrap().default]])); }
        Some(_) => { parent.inputs.insert(slot_name.to_string(), json!([1, [10, inp.unwrap().default]])); }
    }
}

/// Desconecta un reporter/booleano anidado de su padre y restaura el literal por defecto.
pub fn detach_expr_from_parent(
    expr_id: &str,
    parent_id: &str,
    slot_name: &str,
    blocks: &mut HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
) {
    if let Some(parent) = blocks.get_mut(parent_id) {
        if extract_input_block_id(&parent.inputs, slot_name).as_deref() == Some(expr_id) {
            restore_default_input(parent, slot_name, catalog);
        }
    }
    if let Some(expr) = blocks.get_mut(expr_id) {
        expr.parent = None;
        expr.top_level = true;
    }
}

/// Encaja `expr_id` en `target`. Si el slot estaba ocupado, expulsa el bloque previo
/// a un lado del lienzo (`dropped_positions`) sin borrarlo.
pub fn apply_expr_drop(
    expr_id: &str,
    target: &SlotDropTarget,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    eject_world_pos: Pos2,
) -> Option<String> {
    let mut ejected = None;
    if let Some(old_id) = blocks.get(&target.parent_id).and_then(|p| extract_input_block_id(&p.inputs, &target.slot_name)) {
        if old_id != expr_id {
            if let Some(old_blk) = blocks.get_mut(&old_id) {
                old_blk.parent = None;
                old_blk.top_level = true;
            }
            dropped_positions.insert(old_id.clone(), Pos2::new(eject_world_pos.x + 28.0, eject_world_pos.y + 18.0));
            crate::drag::bring_to_front(z_order, &old_id);
            ejected = Some(old_id);
        }
    }
    if let Some(parent) = blocks.get_mut(&target.parent_id) {
        parent.inputs.insert(target.slot_name.clone(), Value::from(json!([2, expr_id])));
    }
    if let Some(expr) = blocks.get_mut(expr_id) {
        expr.parent = Some(target.parent_id.clone());
        expr.top_level = false;
    }
    dropped_positions.remove(expr_id);
    z_order.retain(|z| z != expr_id);
    ejected
}

use crate::catalog::{BlockCatalog, BlockShape};
use crate::inline_inputs::{self, InputSlotHit};
use crate::multi_branch::{branch_count, has_else_branch, BranchLayout, MultiBranchAction, MultiBranchHit};
use crate::reporters::{self, EmbeddedExprHit, ExprRegistry, SlotDropTarget};
use crate::shapes::{self, BlockMetrics};
use egui::epaint::{PathShape, Shape};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::project::BlockDef;
use std::collections::HashMap;

pub fn draw_branch_buttons(
    painter: &Painter,
    x: f32,
    cy: f32,
    block: &BlockDef,
    zoom: f32,
    block_id: &str,
    out: &mut Vec<MultiBranchHit>,
) {
    let sz = (15.5 * zoom).clamp(11.0, 22.0);
    let gap = 3.0 * zoom;
    let font = FontId::proportional((11.5 * zoom).clamp(8.5, 16.0));
    let min_b = if block.opcode == "control_switch" { 1 } else { 0 };
    let can_remove = branch_count(block) > min_b;

    let minus_rect = Rect::from_min_size(Pos2::new(x, cy - sz * 0.5), Vec2::splat(sz));
    let alpha = if can_remove { 95 } else { 36 };
    let fg = if can_remove { Color32::WHITE } else { Color32::from_rgba_unmultiplied(255, 255, 255, 110) };
    painter.rect_filled(minus_rect, Rounding::same(sz * 0.35), Color32::from_rgba_unmultiplied(0, 0, 0, alpha));
    painter.text(minus_rect.center(), Align2::CENTER_CENTER, "-", font.clone(), fg);
    if can_remove {
        out.push(MultiBranchHit { block_id: block_id.to_string(), rect: minus_rect, action: MultiBranchAction::Remove });
    }

    let plus_rect = Rect::from_min_size(Pos2::new(minus_rect.max.x + gap, cy - sz * 0.5), Vec2::splat(sz));
    painter.rect_filled(plus_rect, Rounding::same(sz * 0.35), Color32::from_rgba_unmultiplied(0, 0, 0, 95));
    painter.text(plus_rect.center(), Align2::CENTER_CENTER, "+", font, Color32::WHITE);
    out.push(MultiBranchHit { block_id: block_id.to_string(), rect: plus_rect, action: MultiBranchAction::Add });

    if block.opcode == "control_if_else_if" {
        let on = has_else_branch(block);
        let er = Rect::from_min_size(Pos2::new(plus_rect.max.x + gap, cy - sz * 0.5), Vec2::new(32.0 * zoom, sz));
        let bg = Color32::from_rgba_unmultiplied(0, 0, 0, if on { 108 } else { 42 });
        let ef = if on { Color32::WHITE } else { Color32::from_rgba_unmultiplied(255, 255, 255, 130) };
        painter.rect_filled(er, Rounding::same(sz * 0.35), bg);
        painter.text(er.center(), Align2::CENTER_CENTER, "else", FontId::proportional((9.2 * zoom).clamp(7.0, 13.0)), ef);
        out.push(MultiBranchHit { block_id: block_id.to_string(), rect: er, action: MultiBranchAction::ToggleElse });
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_multi_c_block_shape(
    painter: &Painter,
    header_rect: Rect,
    sub1_h: f32,
    branches: &[BranchLayout],
    is_cap_bottom: bool,
    zoom: f32,
    fill: Color32,
    stroke: Stroke,
) {
    let m = BlockMetrics::scaled(zoom);
    let r = m.corner_r.min(header_rect.height() * 0.25).min(header_rect.width() * 0.1);
    let (x0, x1) = (header_rect.min.x, header_rect.max.x);
    let x_in = (x0 + m.c_col_w).min(x1 - r - 8.0 * zoom);
    let (y0, y_h) = (header_rect.min.y, header_rect.max.y);

    let hdr_top = shapes::build_notched_edge(x0, x1, y0, r, &m, true, x0);
    let hdr_bot = shapes::build_inner_bottom_edge(x0, x_in, x1, y_h, r, &m);
    shapes::draw_filled_monotone(painter, &hdr_top, &hdr_bot, fill);

    let mut y = y_h + sub1_h;
    let mut bar_edges = Vec::with_capacity(branches.len());
    for br in branches {
        let mt = shapes::build_inner_top_edge(x0, x1, y, r);
        let mb = shapes::build_inner_bottom_edge(x0, x_in, x1, y + br.bar_h, r, &m);
        shapes::draw_filled_monotone(painter, &mt, &mb, fill);
        bar_edges.push((y, mt, mb));
        y += br.bar_h + br.cavity_h;
    }

    let y_bot = y;
    let y_end = y_bot + m.bottom_arm_h;
    painter.rect_filled(Rect::from_min_max(Pos2::new(x0, y_h - 0.5), Pos2::new(x_in, y_bot + 0.5)), 0.0, fill);
    let bot_top = shapes::build_inner_top_edge(x0, x1, y_bot, r);
    let bot_edge = if is_cap_bottom {
        shapes::build_flat_bottom_edge(x0, x1, y_end, r)
    } else {
        shapes::build_notched_edge(x0, x1, y_end, r, &m, false, x0)
    };
    shapes::draw_filled_monotone(painter, &bot_top, &bot_edge, fill);

    let mut outline = Vec::with_capacity(64 + branches.len() * 16);
    outline.extend(hdr_top);
    shapes::push_reversed_dedup(&mut outline, &hdr_bot[1..]);
    for (by0, mt, mb) in &bar_edges {
        outline.push(Pos2::new(x_in, *by0));
        outline.extend(mt[1..].iter().copied());
        shapes::push_reversed_dedup(&mut outline, &mb[1..]);
    }
    outline.push(Pos2::new(x_in, y_bot));
    outline.extend(bot_top[1..].iter().copied());
    shapes::push_reversed_dedup(&mut outline, &bot_edge);
    painter.add(Shape::Path(PathShape::closed_line(outline, stroke)));
}

#[allow(clippy::too_many_arguments)]
pub fn paint_branch_bar(
    painter: &Painter,
    block_id: &str,
    block: &BlockDef,
    bar_rect: Rect,
    br: &BranchLayout,
    catalog: &BlockCatalog,
    blocks: &HashMap<String, BlockDef>,
    zoom: f32,
    hits: &mut Vec<InputSlotHit>,
    exprs: &mut ExprRegistry,
) {
    let font = FontId::proportional((10.5 * zoom).clamp(8.0, 16.0));
    let pill_font = FontId::proportional((10.0 * zoom).clamp(7.5, 15.0));
    let cy = bar_rect.center().y;
    let mut x = bar_rect.min.x + 10.0 * zoom;
    let g = painter.layout_no_wrap(br.label.clone(), font.clone(), Color32::WHITE);
    painter.text(Pos2::new(x, cy), Align2::LEFT_CENTER, &br.label, font, Color32::WHITE);
    x += g.size().x + 6.0 * zoom;

    let Some(slot) = br.cond_slot.as_deref() else { return };
    if let Some(cid) = reporters::connected_expr_id(block, slot, catalog, blocks) {
        let Some(child) = blocks.get(&cid) else { return };
        let c_shape = catalog.get_block(&child.opcode).map(|s| s.shape).unwrap_or(BlockShape::Reporter);
        let (cw, ch) = reporters::measure_block_header(&cid, catalog, blocks, zoom, 1);
        let cr = Rect::from_min_size(Pos2::new(x, cy - ch * 0.5), Vec2::new(cw, ch));
        let (cf, cs) = catalog.colors_for_opcode(&child.opcode);
        shapes::draw_block_shape(painter, cr, c_shape, zoom, cf, Stroke::new(1.15_f32, cs));
        exprs.embedded_hits.push(EmbeddedExprHit {
            block_id: cid.clone(), parent_id: block_id.to_string(), slot_name: slot.to_string(), rect: cr, shape: c_shape,
        });
        exprs.slot_targets.push(SlotDropTarget {
            parent_id: block_id.to_string(), slot_name: slot.to_string(), rect: cr,
            is_boolean: br.is_boolean_cond, occupied_id: Some(cid.clone()),
        });
        reporters::paint_block_header(painter, &cid, child, cr, c_shape, catalog, blocks, zoom, hits, exprs, 1);
        return;
    }

    let pill_h = (17.5 * zoom).min(bar_rect.height() - 4.0 * zoom).max(12.0);
    if br.is_boolean_cond {
        let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(28.0 * zoom, pill_h));
        let hex = crate::join_controls::build_hex_rect(pr);
        painter.add(Shape::convex_polygon(hex, Color32::from_rgba_unmultiplied(0, 0, 0, 74), Stroke::NONE));
        exprs.slot_targets.push(SlotDropTarget {
            parent_id: block_id.to_string(), slot_name: slot.to_string(), rect: pr, is_boolean: true, occupied_id: None,
        });
    } else {
        let spec = catalog.get_block(&block.opcode);
        let (kind, is_field, val) = inline_inputs::resolve_slot(block, spec, slot, blocks);
        let text = if val.is_empty() { " " } else { val.as_str() };
        let tg = painter.layout_no_wrap(text.to_string(), pill_font.clone(), Color32::WHITE);
        let pw = (tg.size().x + 12.0 * zoom).max(24.0 * zoom);
        let pr = Rect::from_min_size(Pos2::new(x, cy - pill_h * 0.5), Vec2::new(pw, pill_h));
        painter.rect_filled(pr, Rounding::same(pill_h * 0.5), Color32::from_rgb(248, 250, 249));
        painter.rect_stroke(pr, Rounding::same(pill_h * 0.5), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 55)));
        painter.text(pr.center(), Align2::CENTER_CENTER, text, pill_font, Color32::from_rgb(32, 40, 36));
        exprs.slot_targets.push(SlotDropTarget {
            parent_id: block_id.to_string(), slot_name: slot.to_string(), rect: pr, is_boolean: false, occupied_id: None,
        });
        hits.push(InputSlotHit {
            rect: pr, block_id: block_id.to_string(), slot_name: slot.to_string(),
            is_field, kind, value: val, opcode: block.opcode.clone(),
        });
    }
}


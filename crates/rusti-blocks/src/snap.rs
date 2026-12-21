use crate::catalog::{BlockCatalog, BlockShape};
use crate::drag::{
    block_shape, bring_to_front, collect_subtree_ids, detach_block, find_tail_info, is_cap_bottom,
    ActiveStackDrag,
};
use crate::layout::{extract_input_block_id, layout_stack, BlockLayout};
use crate::shapes::BlockMetrics;
use egui::epaint::Shape;
use egui::{Color32, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use rusti_player::project::BlockDef;
use serde_json::json;
use std::collections::{HashMap, HashSet};

/// Radio de encaje magnético en coordenadas del lienzo (sin escalar por zoom).
pub const SNAP_RADIUS: f32 = 28.0;

/// Punto ancla en el borde izquierdo de un reportero/booleano arrastrado (`min.x + 12`, `center.y`).
pub fn expr_left_anchor(block_min: Pos2, block_h: f32, zoom: f32) -> Pos2 {
    Pos2::new(block_min.x + 12.0 * zoom, block_min.y + block_h * 0.5)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapKind {
    /// Debajo de `prev_id` (si `prev_id.next` existe, inserta en medio y reengancha el resto).
    After { prev_id: String },
    /// Dentro de la boca `SUBSTACK` o `SUBSTACK2` de un bloque C.
    InsideSubstack { parent_id: String, input_name: String },
    /// Encima de una cabeza suelta sin padre (`Stack`, `CBlock` o `CElse`).
    Before { next_id: String },
}

#[derive(Debug, Clone)]
pub struct SnapTarget {
    pub kind: SnapKind,
    /// Costura de encaje en coordenadas de pantalla para la vista previa.
    pub preview_pos: Pos2,
    pub preview_w: f32,
}

/// Busca el punto de encaje magnético más cercano dentro de `SNAP_RADIUS` (coords de lienzo).
pub fn find_snap_target(
    drag: &ActiveStackDrag,
    drag_screen_pos: Pos2,
    other_stacks: &[Vec<BlockLayout>],
    blocks: &HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
    zoom: f32,
) -> Option<SnapTarget> {
    let drag_blk = blocks.get(&drag.root_id)?;
    let d_shape = block_shape(drag_blk, catalog);
    let (_, drag_ends_in_cap) = find_tail_info(&drag.root_id, blocks, catalog);
    let drag_total_h =
        layout_stack(&drag.root_id, Pos2::ZERO, catalog, blocks, zoom, &mut HashSet::new()).1;
    find_snap_target_inner(d_shape, drag_ends_in_cap, drag_total_h, &drag.subtree_ids, drag_screen_pos, other_stacks, blocks, zoom)
}

/// Igual que `find_snap_target`, pero para un bloque nuevo arrastrado desde la paleta.
pub fn find_snap_target_for_opcode(
    opcode: &str,
    drag_screen_pos: Pos2,
    other_stacks: &[Vec<BlockLayout>],
    blocks: &HashMap<String, BlockDef>,
    catalog: &BlockCatalog,
    zoom: f32,
) -> Option<SnapTarget> {
    let spec = catalog.get_block(opcode)?;
    let m = BlockMetrics::scaled(zoom);
    let header_h = 30.0 * zoom;
    let drag_ends_in_cap = spec.shape == BlockShape::Cap || opcode == "control_forever";
    let drag_total_h = match spec.shape {
        BlockShape::CBlock => header_h + m.min_cavity_h + m.bottom_arm_h,
        BlockShape::CElse | BlockShape::CMulti => header_h + m.min_cavity_h + m.mid_bar_h + m.min_cavity_h + m.bottom_arm_h,
        _ => header_h,
    };
    let empty = HashSet::new();
    find_snap_target_inner(spec.shape, drag_ends_in_cap, drag_total_h, &empty, drag_screen_pos, other_stacks, blocks, zoom)
}

#[allow(clippy::too_many_arguments)]
fn find_snap_target_inner(
    d_shape: BlockShape,
    drag_ends_in_cap: bool,
    drag_total_h: f32,
    subtree_ids: &HashSet<String>,
    drag_screen_pos: Pos2,
    other_stacks: &[Vec<BlockLayout>],
    blocks: &HashMap<String, BlockDef>,
    zoom: f32,
) -> Option<SnapTarget> {
    if matches!(d_shape, BlockShape::Hat | BlockShape::Reporter | BlockShape::Boolean) {
        return None;
    }
    let m = BlockMetrics::scaled(zoom);
    let max_dist = SNAP_RADIUS * zoom.max(0.25);
    let mut best: Option<(f32, SnapTarget)> = None;

    for layouts in other_stacks {
        scan_candidates(layouts, subtree_ids, drag_screen_pos, drag_total_h, drag_ends_in_cap, blocks, &m, zoom, max_dist, &mut best);
    }
    best.map(|(_, t)| t)
}

fn consider(best: &mut Option<(f32, SnapTarget)>, max_dist: f32, dist: f32, target: SnapTarget) {
    if dist <= max_dist && best.as_ref().is_none_or(|(b, _)| dist < *b) {
        *best = Some((dist, target));
    }
}

#[allow(clippy::too_many_arguments)]
fn scan_candidates(
    layouts: &[BlockLayout], subtree_ids: &HashSet<String>, drag_pos: Pos2, drag_total_h: f32,
    drag_ends_in_cap: bool, blocks: &HashMap<String, BlockDef>, m: &BlockMetrics,
    zoom: f32, max_dist: f32, best: &mut Option<(f32, SnapTarget)>,
) {
    for item in layouts {
        if subtree_ids.contains(&item.id) {
            continue;
        }
        let Some(blk) = blocks.get(&item.id) else { continue };

        // 1. Debajo del bloque (incluye brazo inferior de C/CElse e inserción en medio).
        if !item.is_cap_bottom && !(blk.next.is_some() && drag_ends_in_cap) {
            let seam = Pos2::new(item.pos.x, item.pos.y + item.total_h);
            consider(best, max_dist, drag_pos.distance(seam), SnapTarget { kind: SnapKind::After { prev_id: item.id.clone() }, preview_pos: seam, preview_w: item.width });
        }

        if matches!(item.shape, BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti) {
            let mouth_w = (item.width - m.c_col_w).max(80.0 * zoom);
            if !(item.shape == BlockShape::CMulti && blk.opcode == "control_switch") {
                let sub1_full = extract_input_block_id(&blk.inputs, "SUBSTACK").is_some();
                if !(sub1_full && drag_ends_in_cap) {
                    let seam = Pos2::new(item.pos.x + m.c_col_w, item.pos.y + item.header_h);
                    consider(best, max_dist, drag_pos.distance(seam), SnapTarget { kind: SnapKind::InsideSubstack { parent_id: item.id.clone(), input_name: "SUBSTACK".to_string() }, preview_pos: seam, preview_w: mouth_w });
                }
            }
            if item.shape == BlockShape::CElse {
                let sub2_full = extract_input_block_id(&blk.inputs, "SUBSTACK2").is_some();
                if !(sub2_full && drag_ends_in_cap) {
                    let seam = Pos2::new(item.pos.x + m.c_col_w, item.pos.y + item.header_h + item.sub1_h + m.mid_bar_h);
                    consider(best, max_dist, drag_pos.distance(seam), SnapTarget { kind: SnapKind::InsideSubstack { parent_id: item.id.clone(), input_name: "SUBSTACK2".to_string() }, preview_pos: seam, preview_w: mouth_w });
                }
            }
            if item.shape == BlockShape::CMulti {
                let mut y = item.pos.y + item.header_h + item.sub1_h;
                for br in &item.extra_branches {
                    let full = extract_input_block_id(&blk.inputs, &br.slot).is_some();
                    if !(full && drag_ends_in_cap) {
                        let seam = Pos2::new(item.pos.x + m.c_col_w, y + br.bar_h);
                        consider(best, max_dist, drag_pos.distance(seam), SnapTarget { kind: SnapKind::InsideSubstack { parent_id: item.id.clone(), input_name: br.slot.clone() }, preview_pos: seam, preview_w: mouth_w });
                    }
                    y += br.bar_h + br.cavity_h;
                }
            }
        }
        if blk.parent.is_none() && blk.top_level && matches!(item.shape, BlockShape::Stack | BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti) && !drag_ends_in_cap {
            let origin = Pos2::new(item.pos.x, item.pos.y - drag_total_h);
            consider(best, max_dist, drag_pos.distance(origin), SnapTarget { kind: SnapKind::Before { next_id: item.id.clone() }, preview_pos: item.pos, preview_w: item.width });
        }
        scan_candidates(&item.sub1, subtree_ids, drag_pos, drag_total_h, drag_ends_in_cap, blocks, m, zoom, max_dist, best);
        scan_candidates(&item.sub2, subtree_ids, drag_pos, drag_total_h, drag_ends_in_cap, blocks, m, zoom, max_dist, best);
        for br in &item.extra_branches { scan_candidates(&br.blocks, subtree_ids, drag_pos, drag_total_h, drag_ends_in_cap, blocks, m, zoom, max_dist, best); }
    }
}

/// Reconecta `parent`, `next`, `inputs.SUBSTACK*`, `top_level` y posiciones al soltar.
/// Valida reglas y ciclos antes de mutar; devuelve `false` si no es seguro encajar.
pub fn apply_snap(
    drag_root_id: &str,
    target: &SnapTarget,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    catalog: &BlockCatalog,
) -> bool {
    let target_id = match &target.kind {
        SnapKind::After { prev_id } => prev_id.as_str(),
        SnapKind::InsideSubstack { parent_id, .. } => parent_id.as_str(),
        SnapKind::Before { next_id } => next_id.as_str(),
    };
    let subtree = collect_subtree_ids(drag_root_id, blocks);
    if subtree.contains(target_id) || !blocks.contains_key(target_id) {
        return false;
    }
    let Some(drag_blk) = blocks.get(drag_root_id) else {
        return false;
    };
    if matches!(block_shape(drag_blk, catalog), BlockShape::Hat | BlockShape::Reporter | BlockShape::Boolean) {
        return false;
    }
    let (tail_id, drag_ends_in_cap) = find_tail_info(drag_root_id, blocks, catalog);

    // Validación atómica antes de desconectar.
    let valid = match &target.kind {
        SnapKind::After { prev_id } => blocks.get(prev_id).is_some_and(|p| {
            !is_cap_bottom(p, catalog) && !(p.next.is_some() && drag_ends_in_cap)
        }),
        SnapKind::InsideSubstack { parent_id, input_name } => blocks.get(parent_id).is_some_and(|p| {
            let full = extract_input_block_id(&p.inputs, input_name).is_some();
            let shape = block_shape(p, catalog);
            let ok_slot = (shape == BlockShape::CBlock && input_name == "SUBSTACK")
                || (shape == BlockShape::CElse && (input_name == "SUBSTACK" || input_name == "SUBSTACK2"))
                || (shape == BlockShape::CMulti && crate::multi_branch::is_substack_key(input_name));
            ok_slot && !(full && drag_ends_in_cap)
        }),
        SnapKind::Before { next_id } => blocks.get(next_id).is_some_and(|n| {
            let ns = block_shape(n, catalog);
            !drag_ends_in_cap
                && n.parent.is_none()
                && n.top_level
                && matches!(ns, BlockShape::Stack | BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti)
        }),
    };
    if !valid {
        return false;
    }

    detach_block(drag_root_id, blocks);

    match &target.kind {
        SnapKind::After { prev_id } => {
            let old_next = blocks.get(prev_id).and_then(|b| b.next.clone());
            if let Some(p) = blocks.get_mut(prev_id) {
                p.next = Some(drag_root_id.to_string());
            }
            if let Some(d) = blocks.get_mut(drag_root_id) {
                d.parent = Some(prev_id.clone());
                d.top_level = false;
            }
            reattach_tail(&tail_id, old_next, &subtree, blocks);
            dropped_positions.remove(drag_root_id);
            z_order.retain(|z| z != drag_root_id);
        }
        SnapKind::InsideSubstack { parent_id, input_name } => {
            let old_first = blocks
                .get(parent_id)
                .and_then(|b| extract_input_block_id(&b.inputs, input_name));
            if let Some(p) = blocks.get_mut(parent_id) {
                p.inputs.insert(input_name.clone(), json!([2, drag_root_id]));
            }
            if let Some(d) = blocks.get_mut(drag_root_id) {
                d.parent = Some(parent_id.clone());
                d.top_level = false;
            }
            reattach_tail(&tail_id, old_first, &subtree, blocks);
            dropped_positions.remove(drag_root_id);
            z_order.retain(|z| z != drag_root_id);
        }
        SnapKind::Before { next_id } => {
            let drag_world_h =
                layout_stack(drag_root_id, Pos2::ZERO, catalog, blocks, 1.0, &mut HashSet::new()).1;
            reattach_tail(&tail_id, Some(next_id.clone()), &subtree, blocks);
            if let Some(d) = blocks.get_mut(drag_root_id) {
                d.parent = None;
                d.top_level = true;
            }
            if let Some(next_pos) = dropped_positions.remove(next_id) {
                dropped_positions.insert(
                    drag_root_id.to_string(),
                    Pos2::new(next_pos.x, next_pos.y - drag_world_h),
                );
            }
            z_order.retain(|z| z != next_id);
            bring_to_front(z_order, drag_root_id);
        }
    }
    true
}

fn reattach_tail(
    tail_id: &str,
    old_id: Option<String>,
    subtree: &HashSet<String>,
    blocks: &mut HashMap<String, BlockDef>,
) {
    if let Some(oid) = old_id {
        if !subtree.contains(&oid) {
            if let Some(t) = blocks.get_mut(tail_id) {
                t.next = Some(oid.clone());
            }
            if let Some(o) = blocks.get_mut(&oid) {
                o.parent = Some(tail_id.to_string());
                o.top_level = false;
            }
        }
    }
}

/// Dibuja la sombra y la línea con muesca de vista previa en la zona de encaje.
pub fn draw_snap_preview(painter: &Painter, target: &SnapTarget, zoom: f32) {
    let m = BlockMetrics::scaled(zoom);
    let (x0, y) = (target.preview_pos.x, target.preview_pos.y);
    let w = target.preview_w.max(96.0 * zoom);
    let line_col = Color32::from_rgb(255, 232, 128);
    let glow = Color32::from_rgba_unmultiplied(255, 224, 102, 72);

    let shadow_h = 18.0 * zoom;
    let shadow_y = match target.kind {
        SnapKind::Before { .. } => y - shadow_h - 1.0 * zoom,
        SnapKind::After { .. } | SnapKind::InsideSubstack { .. } => y + 1.0 * zoom,
    };
    let shadow_rect = Rect::from_min_size(Pos2::new(x0, shadow_y), Vec2::new(w, shadow_h));
    painter.rect_filled(shadow_rect, Rounding::same(4.0 * zoom), glow);
    painter.rect_stroke(
        shadow_rect,
        Rounding::same(4.0 * zoom),
        Stroke::new(1.4 * zoom, line_col.gamma_multiply(0.85)),
    );

    let nx = x0 + m.notch_x;
    let pts = vec![
        Pos2::new(x0, y),
        Pos2::new(nx, y),
        Pos2::new(nx + m.notch_slope, y + m.notch_depth),
        Pos2::new(nx + m.notch_w - m.notch_slope, y + m.notch_depth),
        Pos2::new(nx + m.notch_w, y),
        Pos2::new(x0 + w, y),
    ];
    painter.add(Shape::line(pts, Stroke::new((3.5 * zoom).max(2.5), line_col)));
}

/// Detecta si el grafo de bloques contiene algún ciclo por `next`, `SUBSTACK` o `SUBSTACK2`.
pub fn has_cycle(blocks: &HashMap<String, BlockDef>) -> bool {
    blocks.keys().any(|start| dfs_cycle(start, blocks, &mut HashSet::new()))
}

fn dfs_cycle(id: &str, blocks: &HashMap<String, BlockDef>, path: &mut HashSet<String>) -> bool {
    if !path.insert(id.to_string()) {
        return true;
    }
    if let Some(blk) = blocks.get(id) {
        if blk.next.as_ref().is_some_and(|n| dfs_cycle(n, blocks, path)) {
            return true;
        }
        for key in blk.inputs.keys().filter(|k| crate::multi_branch::is_substack_key(k)) {
            if extract_input_block_id(&blk.inputs, key).is_some_and(|c| dfs_cycle(&c, blocks, path)) { return true; }
        }
    }
    path.remove(id);
    false
}

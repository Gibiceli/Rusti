use crate::catalog::{BlockCatalog, BlockShape};
use crate::shapes::BlockMetrics;
use egui::Pos2;
use rusti_player::project::BlockDef;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Layout calculado de un bloque individual (y sus sub-pilas anidadas) en coordenadas de lienzo.
#[derive(Debug, Clone)]
pub struct BlockLayout {
    pub id: String,
    pub pos: Pos2,
    pub width: f32,
    pub header_content_w: f32,
    pub header_h: f32,
    pub shape: BlockShape,
    pub is_cap_bottom: bool,
    pub sub1_h: f32,
    pub sub2_h: f32,
    pub total_h: f32,
    pub sub1: Vec<BlockLayout>,
    pub sub2: Vec<BlockLayout>,
    pub extra_branches: Vec<crate::multi_branch::BranchLayout>,
    pub collapsed: bool,
    pub collapsed_count: usize,
}

/// Pase de layout recursivo puro sobre `HashMap<String, BlockDef>`.
/// Devuelve la lista de bloques de la pila y la altura total consumida desde `origin.y`.
pub fn layout_stack(
    start_id: &str,
    origin: Pos2,
    catalog: &BlockCatalog,
    blocks: &HashMap<String, BlockDef>,
    zoom: f32,
    visited: &mut HashSet<String>,
) -> (Vec<BlockLayout>, f32) {
    let mut out = Vec::new();
    let m = BlockMetrics::scaled(zoom);
    let mut cursor = origin;
    let mut cur_id = Some(start_id.to_string());
    let depth = 0usize;

    let h = layout_stack_inner(
        &mut cur_id,
        &mut cursor,
        depth,
        catalog,
        blocks,
        zoom,
        &m,
        visited,
        &mut out,
    );
    (out, h)
}

#[allow(clippy::too_many_arguments)]
fn layout_stack_inner(
    cur_id: &mut Option<String>,
    cursor: &mut Pos2,
    depth: usize,
    catalog: &BlockCatalog,
    blocks: &HashMap<String, BlockDef>,
    zoom: f32,
    m: &BlockMetrics,
    visited: &mut HashSet<String>,
    out: &mut Vec<BlockLayout>,
) -> f32 {
    if depth > 24 {
        return 0.0;
    }
    let start_y = cursor.y;
    let base_w = 276.0 * zoom;
    let base_header_h = 30.0 * zoom;

    while let Some(id) = cur_id.take() {
        if !visited.insert(id.clone()) {
            break;
        }
        let Some(block) = blocks.get(&id) else {
            break;
        };

        let spec = catalog.get_block(&block.opcode);
        let shape = spec.map(|s| s.shape).unwrap_or(BlockShape::Stack);
        let is_cap_bottom = shape == BlockShape::Cap || block.opcode == "control_forever";
        let collapsible = crate::collapse::is_collapsible(shape);
        let is_collapsed = collapsible && block.collapsed;
        let collapsed_count = if is_collapsed {
            crate::collapse::count_collapsed_children(&id, shape, blocks)
        } else {
            0
        };

        if shape == BlockShape::Hat {
            cursor.y += m.hat_h;
        }

        let pos = *cursor;
        let (measured_w, measured_h) =
            crate::reporters::measure_block_header(&id, catalog, blocks, zoom, 0);
        let header_h = if crate::reporters::is_expr_shape(shape) {
            measured_h
        } else {
            measured_h.max(base_header_h)
        };
        let extra_toggle_w = if collapsible { 20.0 * zoom } else { 0.0 };
        let mut width = if crate::reporters::is_expr_shape(shape) {
            measured_w
        } else {
            (base_w - (depth as f32) * 8.0 * zoom)
                .max(measured_w + extra_toggle_w)
                .max(168.0 * zoom)
        };

        let (sub1, sub1_h, sub2, sub2_h, extra_branches, total_h) = if is_collapsed {
            let summary = if collapsed_count > 0 || matches!(shape, BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti) {
                crate::collapse::collapsed_summary_h(zoom)
            } else {
                0.0
            };
            (Vec::new(), 0.0, Vec::new(), 0.0, Vec::new(), header_h + summary)
        } else {
            match shape {
            BlockShape::CBlock => {
                let mut s1 = Vec::new();
                let mut s1_cursor = Pos2::new(pos.x + m.c_col_w, pos.y + header_h);
                let mut s1_id = extract_input_block_id(&block.inputs, "SUBSTACK");
                let raw_h = layout_stack_inner(&mut s1_id, &mut s1_cursor, depth + 1, catalog, blocks, zoom, m, visited, &mut s1);
                let cavity_h = if s1.is_empty() { m.min_cavity_h } else { raw_h.max(m.min_cavity_h) };
                (s1, cavity_h, Vec::new(), 0.0, Vec::new(), header_h + cavity_h + m.bottom_arm_h)
            }
            BlockShape::CElse => {
                let mut s1 = Vec::new();
                let mut s1_cursor = Pos2::new(pos.x + m.c_col_w, pos.y + header_h);
                let mut s1_id = extract_input_block_id(&block.inputs, "SUBSTACK");
                let raw1 = layout_stack_inner(&mut s1_id, &mut s1_cursor, depth + 1, catalog, blocks, zoom, m, visited, &mut s1);
                let c1_h = if s1.is_empty() { m.min_cavity_h } else { raw1.max(m.min_cavity_h) };
                let mut s2 = Vec::new();
                let mut s2_cursor = Pos2::new(pos.x + m.c_col_w, pos.y + header_h + c1_h + m.mid_bar_h);
                let mut s2_id = extract_input_block_id(&block.inputs, "SUBSTACK2");
                let raw2 = layout_stack_inner(&mut s2_id, &mut s2_cursor, depth + 1, catalog, blocks, zoom, m, visited, &mut s2);
                let c2_h = if s2.is_empty() { m.min_cavity_h } else { raw2.max(m.min_cavity_h) };
                (s1, c1_h, s2, c2_h, Vec::new(), header_h + c1_h + m.mid_bar_h + c2_h + m.bottom_arm_h)
            }
            BlockShape::CMulti => {
                let is_switch = block.opcode == "control_switch";
                let (mut s1, c1_h) = if is_switch { (Vec::new(), 0.0) } else {
                    let mut v = Vec::new();
                    let mut cur = Pos2::new(pos.x + m.c_col_w, pos.y + header_h);
                    let mut sid = extract_input_block_id(&block.inputs, "SUBSTACK");
                    let rh = layout_stack_inner(&mut sid, &mut cur, depth + 1, catalog, blocks, zoom, m, visited, &mut v);
                    let ch = if v.is_empty() { m.min_cavity_h } else { rh.max(m.min_cavity_h) };
                    (v, ch)
                };
                let _ = &mut s1;
                let mut y = pos.y + header_h + c1_h;
                let mut extras = Vec::new();
                for (slot, label, cond_slot, is_bool) in crate::multi_branch::branch_specs(block) {
                    let (bw, bh) = crate::multi_branch::measure_branch_bar(block, &label, cond_slot.as_deref(), catalog, blocks, zoom);
                    width = width.max(bw + 10.0 * zoom);
                    let mut bv = Vec::new();
                    let mut bcur = Pos2::new(pos.x + m.c_col_w, y + bh);
                    let mut bid = extract_input_block_id(&block.inputs, &slot);
                    let brh = layout_stack_inner(&mut bid, &mut bcur, depth + 1, catalog, blocks, zoom, m, visited, &mut bv);
                    let ch = if bv.is_empty() { m.min_cavity_h } else { brh.max(m.min_cavity_h) };
                    y += bh + ch;
                    extras.push(crate::multi_branch::BranchLayout { slot, label, cond_slot, is_boolean_cond: is_bool, bar_h: bh, cavity_h: ch, blocks: bv });
                }
                (s1, c1_h, Vec::new(), 0.0, extras, (y - pos.y) + m.bottom_arm_h)
            }
            _ => (Vec::new(), 0.0, Vec::new(), 0.0, Vec::new(), header_h),
            }
        };

        // Si un bloque C envuelve hijos más anchos, estira también el ancho del brazo C.
        if !is_collapsed && matches!(shape, BlockShape::CBlock | BlockShape::CElse | BlockShape::CMulti) {
            let max_child_w = sub1
                .iter()
                .chain(sub2.iter())
                .chain(extra_branches.iter().flat_map(|b| b.blocks.iter()))
                .map(|c| c.width)
                .fold(0.0_f32, f32::max);
            if max_child_w > 0.0 {
                width = width.max(m.c_col_w + max_child_w + 6.0 * zoom);
            }
        }

        out.push(BlockLayout {
            id: id.clone(),
            pos,
            width,
            header_content_w: measured_w,
            header_h,
            shape,
            is_cap_bottom,
            sub1_h,
            sub2_h,
            total_h,
            sub1,
            sub2,
            extra_branches,
            collapsed: is_collapsed,
            collapsed_count,
        });

        cursor.y += total_h;
        if shape == BlockShape::Hat && is_collapsed {
            break;
        }
        *cur_id = block.next.clone();
    }

    (cursor.y - start_y).max(0.0)
}

pub fn extract_input_block_id(inputs: &HashMap<String, Value>, key: &str) -> Option<String> {
    let arr = inputs.get(key)?.as_array()?;
    if arr.len() >= 2 {
        return arr[1].as_str().map(|s| s.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mk_block(opcode: &str, next: Option<&str>, inputs: HashMap<String, Value>) -> BlockDef {
        BlockDef {
            opcode: opcode.to_string(),
            next: next.map(|s| s.to_string()),
            parent: None,
            inputs,
            fields: HashMap::new(),
            shadow: false,
            top_level: false,
            collapsed: false,
        }
    }

    #[test]
    fn nested_if_inside_forever_computes_exact_dynamic_height_and_alignment() {
        let cat = BlockCatalog::load_embedded().unwrap();
        let m = BlockMetrics::scaled(1.0);
        let mut blocks = HashMap::new();

        blocks.insert(
            "hat".into(),
            mk_block("event_whenflagclicked", Some("loop"), HashMap::new()),
        );
        blocks.insert(
            "loop".into(),
            mk_block(
                "control_forever",
                None,
                HashMap::from([("SUBSTACK".into(), json!([2, "if1"]))]),
            ),
        );
        blocks.insert(
            "if1".into(),
            mk_block(
                "control_if",
                Some("if2"),
                HashMap::from([("SUBSTACK".into(), json!([2, "m1"]))]),
            ),
        );
        blocks.insert("m1".into(), mk_block("motion_movesteps", None, HashMap::new()));
        blocks.insert(
            "if2".into(),
            mk_block(
                "control_if_else",
                None,
                HashMap::from([
                    ("SUBSTACK".into(), json!([2, "m2"])),
                    ("SUBSTACK2".into(), json!([2, "m3"])),
                ]),
            ),
        );
        blocks.insert("m2".into(), mk_block("motion_movesteps", None, HashMap::new()));
        blocks.insert("m3".into(), mk_block("motion_movesteps", None, HashMap::new()));

        let mut visited = HashSet::new();
        let (layouts, _) = layout_stack("hat", Pos2::ZERO, &cat, &blocks, 1.0, &mut visited);
        assert_eq!(layouts.len(), 2);

        let loop_l = &layouts[1];
        assert!(loop_l.is_cap_bottom, "control_forever debe ser plano abajo");
        assert_eq!(loop_l.sub1.len(), 2);

        let if1 = &loop_l.sub1[0];
        let if2 = &loop_l.sub1[1];
        assert!(!if1.is_cap_bottom, "control_if debe llevar muesca abajo");
        assert!(!if2.is_cap_bottom, "control_if_else debe llevar muesca abajo");

        // Alineación exacta del SUBSTACK con la columna izquierda del bloque C
        assert!((if1.pos.x - (loop_l.pos.x + m.c_col_w)).abs() < 0.01);
        assert!((if1.pos.y - (loop_l.pos.y + loop_l.header_h)).abs() < 0.01);
        assert!((if2.pos.y - (if1.pos.y + if1.total_h)).abs() < 0.01);

        // La altura interna del forever envuelve exactamente if1 + if2
        assert!((loop_l.sub1_h - (if1.total_h + if2.total_h)).abs() < 0.01);
    }
}

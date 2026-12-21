use crate::catalog::BlockCatalog;
use crate::inline_inputs::{self, InlineKind};
use crate::layout::{extract_input_block_id, BlockLayout};
use crate::reporters;
use crate::shapes::BlockMetrics;
use egui::{Pos2, Rect};
use rusti_player::project::BlockDef;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct BranchLayout {
    pub slot: String,
    pub label: String,
    pub cond_slot: Option<String>,
    pub is_boolean_cond: bool,
    pub bar_h: f32,
    pub cavity_h: f32,
    pub blocks: Vec<BlockLayout>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiBranchAction {
    Add,
    Remove,
    ToggleElse,
}

#[derive(Debug, Clone)]
pub struct MultiBranchHit {
    pub block_id: String,
    pub rect: Rect,
    pub action: MultiBranchAction,
}

pub fn is_multi_branch(opcode: &str) -> bool {
    matches!(opcode, "control_if_else_if" | "control_switch")
}

pub fn is_substack_key(key: &str) -> bool {
    key == "SUBSTACK"
        || key == "SUBSTACK2"
        || key == "SUBSTACK_ELSE"
        || key == "SUBSTACK_DEFAULT"
        || key.strip_prefix("SUBSTACK_").is_some_and(|n| n.parse::<usize>().is_ok())
}

pub fn dynamic_slot_kind(opcode: &str, slot: &str) -> Option<&'static str> {
    if is_substack_key(slot) {
        return Some("substack");
    }
    match opcode {
        "control_if_else_if"
            if slot.strip_prefix("CONDITION_").is_some_and(|n| n.parse::<usize>().is_ok()) =>
        {
            Some("boolean")
        }
        "control_switch"
            if slot.strip_prefix("CASE_").is_some_and(|n| n.parse::<usize>().is_ok()) =>
        {
            Some("string")
        }
        _ => None,
    }
}

pub fn has_else_branch(block: &BlockDef) -> bool {
    match field_str(block, "HAS_ELSE") {
        Some(s) => !s.eq_ignore_ascii_case("false") && s != "0",
        None => true,
    }
}

fn field_str(block: &BlockDef, name: &str) -> Option<String> {
    let val = block.fields.get(name)?;
    let inner = val.as_array().and_then(|a| a.first()).unwrap_or(val);
    match inner {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub fn branch_count(block: &BlockDef) -> usize {
    let min_b = if block.opcode == "control_switch" { 1 } else { 0 };
    let declared = field_str(block, "BRANCHES").and_then(|s| s.parse::<usize>().ok());
    let max_cond_prefix = if block.opcode == "control_switch" { "CASE_" } else { "CONDITION_" };
    let max_key = block
        .inputs
        .keys()
        .filter_map(|k| {
            k.strip_prefix(max_cond_prefix)
                .or_else(|| k.strip_prefix("SUBSTACK_"))
                .and_then(|n| n.parse::<usize>().ok())
        })
        .max()
        .unwrap_or(0);
    declared.unwrap_or(0).max(max_key).max(min_b)
}

/// Especificaciones de las ramas intermedias/final debajo de la cabecera principal.
/// `(substack_slot, etiqueta, cond_slot_opcional, es_booleano)`
pub fn branch_specs(block: &BlockDef) -> Vec<(String, String, Option<String>, bool)> {
    let count = branch_count(block);
    let mut out = Vec::new();
    match block.opcode.as_str() {
        "control_if_else_if" => {
            for i in 1..=count {
                out.push((
                    format!("SUBSTACK_{}", i),
                    "si no si".to_string(),
                    Some(format!("CONDITION_{}", i)),
                    true,
                ));
            }
            if has_else_branch(block) {
                out.push(("SUBSTACK_ELSE".to_string(), "si no".to_string(), None, false));
            }
        }
        "control_switch" => {
            for i in 1..=count {
                out.push((
                    format!("SUBSTACK_{}", i),
                    "caso".to_string(),
                    Some(format!("CASE_{}", i)),
                    false,
                ));
            }
            out.push(("SUBSTACK_DEFAULT".to_string(), "por defecto".to_string(), None, false));
        }
        _ => {}
    }
    out
}

pub fn buttons_total_width(opcode: &str, zoom: f32) -> f32 {
    if !is_multi_branch(opcode) {
        return 0.0;
    }
    let sz = (15.5 * zoom).clamp(11.0, 22.0);
    let gap = 3.0 * zoom;
    let extra = if opcode == "control_if_else_if" { 32.0 * zoom + gap } else { 0.0 };
    sz * 2.0 + gap + extra + 4.0 * zoom
}

pub fn measure_branch_bar(
    block: &BlockDef,
    label: &str,
    cond_slot: Option<&str>,
    catalog: &BlockCatalog,
    blocks: &HashMap<String, BlockDef>,
    zoom: f32,
) -> (f32, f32) {
    let m = BlockMetrics::scaled(zoom);
    let mut w = 16.0 * zoom + (label.chars().count() as f32) * 6.0 * zoom;
    let mut h = m.mid_bar_h.max(22.0 * zoom);
    if let Some(slot) = cond_slot {
        w += 6.0 * zoom;
        if let Some(cid) = reporters::connected_expr_id(block, slot, catalog, blocks) {
            let (cw, ch) = reporters::measure_block_header(&cid, catalog, blocks, zoom, 1);
            w += cw + 8.0 * zoom;
            h = h.max(ch + 6.0 * zoom);
        } else {
            let spec = catalog.get_block(&block.opcode);
            let (kind, _, val) = inline_inputs::resolve_slot(block, spec, slot, blocks);
            let sw = match kind {
                InlineKind::EmptyBool => 28.0 * zoom,
                _ => ((val.chars().count().max(1) as f32) * 5.9 * zoom + 14.0 * zoom).max(26.0 * zoom),
            };
            w += sw + 8.0 * zoom;
            h = h.max(24.0 * zoom);
        }
    }
    (w, h)
}

pub fn add_branch(block: &mut BlockDef) -> Option<usize> {
    if !is_multi_branch(&block.opcode) {
        return None;
    }
    let next = branch_count(block) + 1;
    block.fields.insert("BRANCHES".to_string(), json!([next.to_string(), Value::Null]));
    if block.opcode == "control_switch" {
        block.inputs.insert(format!("CASE_{}", next), json!([1, [10, next.to_string()]]));
    }
    Some(next)
}

fn eject_child(
    cid: Option<String>,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    eject_world_pos: Pos2,
    dx: f32,
) {
    if let Some(id) = cid {
        if let Some(b) = blocks.get_mut(&id) {
            b.parent = None;
            b.top_level = true;
        }
        dropped_positions.insert(id.clone(), Pos2::new(eject_world_pos.x + dx, eject_world_pos.y + 18.0));
        crate::drag::bring_to_front(z_order, &id);
    }
}

pub fn remove_branch(
    block_id: &str,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    eject_world_pos: Pos2,
) -> bool {
    let (opcode, count) = match blocks.get(block_id) {
        Some(b) if is_multi_branch(&b.opcode) => (b.opcode.clone(), branch_count(b)),
        _ => return false,
    };
    let min_b = if opcode == "control_switch" { 1 } else { 0 };
    if count <= min_b {
        return false;
    }
    let cond_key = format!("{}{}", if opcode == "control_switch" { "CASE_" } else { "CONDITION_" }, count);
    let sub_key = format!("SUBSTACK_{}", count);
    let (cond_id, sub_id) = match blocks.get_mut(block_id) {
        Some(b) => {
            b.fields.insert("BRANCHES".to_string(), json!([(count - 1).to_string(), Value::Null]));
            let c = extract_input_block_id(&b.inputs, &cond_key);
            let s = extract_input_block_id(&b.inputs, &sub_key);
            b.inputs.remove(&cond_key);
            b.inputs.remove(&sub_key);
            (c, s)
        }
        None => return false,
    };
    eject_child(cond_id, blocks, dropped_positions, z_order, eject_world_pos, 26.0);
    eject_child(sub_id, blocks, dropped_positions, z_order, eject_world_pos, 52.0);
    true
}

pub fn toggle_else(
    block_id: &str,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    eject_world_pos: Pos2,
) -> bool {
    let currently_on = match blocks.get(block_id) {
        Some(b) if b.opcode == "control_if_else_if" => has_else_branch(b),
        _ => return false,
    };
    let sub_id = blocks.get_mut(block_id).and_then(|b| {
        b.fields.insert("HAS_ELSE".to_string(), json!([if currently_on { "false" } else { "true" }, Value::Null]));
        if currently_on {
            let s = extract_input_block_id(&b.inputs, "SUBSTACK_ELSE");
            b.inputs.remove("SUBSTACK_ELSE");
            s
        } else {
            None
        }
    });
    eject_child(sub_id, blocks, dropped_positions, z_order, eject_world_pos, 32.0);
    true
}

pub fn apply_branch_button(
    hit: &MultiBranchHit,
    blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, Pos2>,
    z_order: &mut Vec<String>,
    eject_world_pos: Pos2,
) -> bool {
    match hit.action {
        MultiBranchAction::Add => blocks.get_mut(&hit.block_id).and_then(add_branch).is_some(),
        MultiBranchAction::Remove => remove_branch(&hit.block_id, blocks, dropped_positions, z_order, eject_world_pos),
        MultiBranchAction::ToggleElse => toggle_else(&hit.block_id, blocks, dropped_positions, z_order, eject_world_pos),
    }
}

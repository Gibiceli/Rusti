//! Pure headless auto-layout for visual block scripts (matches `rusti-blocks/src/empty_menu.rs`).

use crate::catalog_validate::CatalogIndex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

const START_X: f64 = 32.0;
const START_Y: f64 = 32.0;
const GAP_X: f64 = 48.0;
const GAP_Y: f64 = 36.0;
const MAX_COL_HEIGHT: f64 = 760.0;
const STACK_H: f64 = 34.0;
const HAT_TOP_PAD: f64 = 18.0;
const HAT_BODY_H: f64 = 38.0;
const C_ARM_TOP_H: f64 = 34.0;
const C_ARM_MID_H: f64 = 26.0;
const C_ARM_BOT_H: f64 = 22.0;
const C_INDENT_W: f64 = 20.0;
const C_MIN_INNER_H: f64 = 28.0;

#[inline]
fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn input_block_id(val: &Value) -> Option<&str> {
    let arr = val.as_array()?;
    arr.get(1).and_then(Value::as_str)
}

fn is_substack_key(k: &str) -> bool {
    k == "SUBSTACK" || k == "SUBSTACK2" || k == "SUBSTACK_ELSE" || k == "SUBSTACK_DEFAULT"
        || k.starts_with("SUBSTACK_")
}

fn ordered_substack_keys(inputs: &Map<String, Value>, shape: &str) -> Vec<String> {
    if shape == "c_block" {
        return vec!["SUBSTACK".to_string()];
    }
    if shape == "c_else" {
        return vec!["SUBSTACK".to_string(), "SUBSTACK2".to_string()];
    }
    let mut numbered: Vec<(usize, String)> = Vec::new();
    let mut has_base = false;
    let mut has_else = false;
    let mut has_default = false;
    for k in inputs.keys() {
        if k == "SUBSTACK" {
            has_base = true;
        } else if k == "SUBSTACK_ELSE" {
            has_else = true;
        } else if k == "SUBSTACK_DEFAULT" {
            has_default = true;
        } else if let Some(rest) = k.strip_prefix("SUBSTACK_") {
            if let Ok(n) = rest.parse::<usize>() {
                numbered.push((n, k.clone()));
            }
        }
    }
    numbered.sort_by_key(|(n, _)| *n);
    let mut out = Vec::new();
    if has_base { out.push("SUBSTACK".to_string()); }
    for (_, k) in numbered { out.push(k); }
    if has_else { out.push("SUBSTACK_ELSE".to_string()); }
    if has_default { out.push("SUBSTACK_DEFAULT".to_string()); }
    if out.is_empty() {
        out.push("SUBSTACK".to_string());
    }
    out
}

fn measure_reporter_w(id: &str, map: &Map<String, Value>, cat: &CatalogIndex, seen: &mut HashSet<String>) -> f64 {
    if !seen.insert(id.to_string()) { return 72.0; }
    let w = if let Some(b) = map.get(id).and_then(Value::as_object) {
        let op = b.get("opcode").and_then(Value::as_str).unwrap_or("");
        let label_len = cat.get(op).map(|s| s.label.chars().count()).unwrap_or(op.len());
        let mut width = (label_len as f64 * 6.8 + 26.0).max(64.0);
        if let Some(ins) = b.get("inputs").and_then(Value::as_object) {
            for (k, v) in ins {
                if !is_substack_key(k) {
                    if let Some(cid) = input_block_id(v) {
                        width += measure_reporter_w(cid, map, cat, seen) * 0.72 + 12.0;
                    }
                }
            }
        }
        width
    } else {
        72.0
    };
    seen.remove(id);
    w
}

/// Estimates `(width, height, top_pad)` of a full stack starting at `root_id`.
pub fn estimate_stack_size(
    root_id: &str,
    map: &Map<String, Value>,
    cat: &CatalogIndex,
    visited: &mut HashSet<String>,
) -> (f64, f64, f64) {
    let mut cur = Some(root_id);
    let mut max_w = 180.0_f64;
    let mut total_h = 0.0_f64;
    let mut top_pad = 0.0_f64;
    let mut is_first = true;

    while let Some(id) = cur {
        if !visited.insert(id.to_string()) {
            break;
        }
        let Some(b) = map.get(id).and_then(Value::as_object) else { break };
        let op = b.get("opcode").and_then(Value::as_str).unwrap_or("");
        let spec = cat.get(op);
        let shape = spec.map(|s| s.shape.as_str()).unwrap_or("stack");
        let label_len = spec.map(|s| s.label.chars().count()).unwrap_or(op.len());

        let mut header_w = (label_len as f64 * 7.1 + 48.0).max(150.0);
        if let Some(ins) = b.get("inputs").and_then(Value::as_object) {
            let mut rep_seen = HashSet::new();
            for (k, v) in ins {
                if !is_substack_key(k) {
                    if let Some(cid) = input_block_id(v) {
                        header_w += measure_reporter_w(cid, map, cat, &mut rep_seen) * 0.78 + 10.0;
                    } else {
                        header_w += 34.0;
                    }
                }
            }
        }
        if let Some(fields) = b.get("fields").and_then(Value::as_object) {
            for v in fields.values() {
                let s = v.as_array().and_then(|a| a.first()).unwrap_or(v).as_str().unwrap_or("");
                header_w += s.chars().count() as f64 * 5.0 + 18.0;
            }
        }
        max_w = max_w.max(header_w);

        match shape {
            "hat" => {
                if is_first { top_pad = HAT_TOP_PAD; }
                total_h += HAT_BODY_H;
            }
            "c_block" | "c_else" | "c_multi" => {
                let ins = b.get("inputs").and_then(Value::as_object);
                let keys = ins
                    .map(|m| ordered_substack_keys(m, shape))
                    .unwrap_or_else(|| vec!["SUBSTACK".to_string()]);
                total_h += C_ARM_TOP_H;
                for (idx, key) in keys.iter().enumerate() {
                    if idx > 0 { total_h += C_ARM_MID_H; }
                    let child = ins.and_then(|m| m.get(key)).and_then(input_block_id);
                    if let Some(cid) = child {
                        let (cw, ch, _) = estimate_stack_size(cid, map, cat, visited);
                        max_w = max_w.max(C_INDENT_W + cw);
                        total_h += ch.max(C_MIN_INNER_H);
                    } else {
                        total_h += C_MIN_INNER_H;
                    }
                }
                total_h += C_ARM_BOT_H;
            }
            "reporter" | "boolean" => {
                total_h += 28.0;
            }
            _ => {
                total_h += STACK_H;
            }
        }
        is_first = false;
        cur = b.get("next").and_then(Value::as_str);
    }

    (max_w, total_h.max(28.0) + top_pad, top_pad)
}

/// Normalizes root `(x, y)` coordinates in clean non-overlapping columns and strips stale `x`/`y` from nested blocks.
pub fn auto_arrange_blocks(blocks: &mut Value, cat: &CatalogIndex) -> usize {
    let Some(map) = blocks.as_object_mut() else { return 0 };
    let mut root_ids: Vec<(u8, String)> = Vec::new();
    let nested_ids: Vec<String> = map
        .iter()
        .filter_map(|(id, v)| {
            let obj = v.as_object()?;
            let top = obj.get("topLevel").and_then(Value::as_bool).unwrap_or(false);
            let shadow = obj.get("shadow").and_then(Value::as_bool).unwrap_or(false);
            if top && !shadow {
                let op = obj.get("opcode").and_then(Value::as_str).unwrap_or("");
                let rank = match cat.get(op).map(|s| s.shape.as_str()) {
                    Some("hat") => 0u8,
                    Some("reporter") | Some("boolean") => 2u8,
                    _ => 1u8,
                };
                root_ids.push((rank, id.clone()));
                None
            } else {
                Some(id.clone())
            }
        })
        .collect();

    for nid in nested_ids {
        if let Some(obj) = map.get_mut(&nid).and_then(Value::as_object_mut) {
            obj.remove("x");
            obj.remove("y");
        }
    }

    root_ids.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut cur_x = START_X;
    let mut cur_y = START_Y;
    let mut col_max_w = 0.0_f64;

    for (_, id) in &root_ids {
        let mut visited = HashSet::new();
        let (w, h, top_pad) = estimate_stack_size(id, map, cat, &mut visited);
        if cur_y > START_Y && cur_y + h > START_Y + MAX_COL_HEIGHT {
            cur_x += col_max_w + GAP_X;
            cur_y = START_Y;
            col_max_w = 0.0;
        }
        let target_x = round1(cur_x);
        let target_y = round1(cur_y + top_pad);
        if let Some(obj) = map.get_mut(id).and_then(Value::as_object_mut) {
            obj.insert("x".to_string(), json!(target_x));
            obj.insert("y".to_string(), json!(target_y));
        }
        col_max_w = col_max_w.max(w);
        cur_y += h + GAP_Y;
    }

    root_ids.len()
}


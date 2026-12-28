use egui::{Color32, Pos2};
use rusti_player::project::BlockDef;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub use crate::custom_blocks_paint::{
    draw_param_chip, measure_call_header, measure_def_header, measure_param_chip,
    paint_call_header, paint_def_header, ParamChipHit,
};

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
        .map(val_to_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    colors_for_hex(hex.as_deref())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomBlockDef { pub def_block_id: String, pub name: String, pub params: Vec<CustomParam>, pub warp: bool, pub color: Option<String> }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomBlockAction {
    Create { name: String, params: Vec<CustomParam>, warp: bool, color: Option<String> },
    Update { old_name: String, def_block_id: String, name: String, params: Vec<CustomParam>, warp: bool, color: Option<String> },
    Delete { name: String, def_block_id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind { StringNumber, Boolean }

impl ParamKind {
    pub fn as_str(self) -> &'static str { match self { Self::StringNumber => "string_number", Self::Boolean => "boolean" } }
    pub fn from_str(s: &str) -> Self {
        if matches!(s.trim().to_lowercase().as_str(), "boolean" | "bool" | "%b" | "b") { Self::Boolean } else { Self::StringNumber }
    }
    pub fn reporter_opcode(self) -> &'static str {
        match self { Self::StringNumber => "argument_reporter_string_number", Self::Boolean => "argument_reporter_boolean" }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomParam { pub id: String, pub name: String, pub kind: ParamKind }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomBlockDrag {
    Call { def: CustomBlockDef },
    Param { name: String, kind: ParamKind },
}

pub fn proc_key(name: &str) -> String { name.trim().to_lowercase() }

pub fn is_callable_expr(opcode: &str) -> bool {
    matches!(opcode, "procedures_call" | "procedures_call_reporter")
}

pub fn validate_custom_block_name(
    name: &str,
    existing: &[CustomBlockDef],
    ignore_name: Option<&str>,
) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty() { return Err("El nombre del bloque no puede estar vacío.".into()); }
    let key = proc_key(clean);
    let ignore_key = ignore_name.map(proc_key);
    if existing.iter().any(|b| {
        let bk = proc_key(&b.name);
        bk == key && ignore_key.as_deref() != Some(bk.as_str())
    }) {
        return Err(format!("Ya existe el bloque '{}' en este objeto.", clean));
    }
    Ok(clean.to_string())
}

pub fn make_param_id(name: &str, existing: &[CustomParam]) -> String {
    let slug: String = name.trim().chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    let base = if slug.trim_matches('_').is_empty() { "arg".to_string() } else { slug };
    let mut cand = format!("arg_{}", base);
    let mut i = 2usize;
    while existing.iter().any(|p| p.id == cand) {
        cand = format!("arg_{}_{}", base, i);
        i += 1;
    }
    cand
}

fn val_to_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(a) => a.first().map(val_to_str).unwrap_or_default(),
        _ => String::new(),
    }
}

fn parse_str_list(v: &Value) -> Vec<String> {
    let inner = match v {
        Value::Array(a) if a.len() == 1 && (a[0].is_array() || a[0].is_string()) => &a[0],
        other => other,
    };
    match inner {
        Value::Array(a) => a.iter().map(val_to_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() { return Vec::new(); }
            if t.starts_with('[') {
                if let Ok(Value::Array(a)) = serde_json::from_str::<Value>(t) {
                    return a.iter().map(val_to_str).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                }
            }
            t.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
        }
        _ => Vec::new(),
    }
}

fn infer_types(proccode: &str) -> Vec<ParamKind> {
    let mut out = Vec::new();
    let mut chars = proccode.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' { continue; }
        match chars.peek().copied() {
            Some('b' | 'B') => { out.push(ParamKind::Boolean); chars.next(); }
            Some('s' | 'S' | 'n' | 'N') => { out.push(ParamKind::StringNumber); chars.next(); }
            _ => {}
        }
    }
    out
}

fn pick_str(a: &BlockDef, b: Option<&BlockDef>, keys: &[&str]) -> String {
    for blk in [b, Some(a)].into_iter().flatten() {
        for &k in keys {
            if let Some(v) = blk.fields.get(k) {
                let s = val_to_str(v).trim().to_string();
                if !s.is_empty() { return s; }
            }
        }
    }
    String::new()
}

fn pick_list(a: &BlockDef, b: Option<&BlockDef>, keys: &[&str]) -> Vec<String> {
    for blk in [b, Some(a)].into_iter().flatten() {
        for &k in keys {
            if let Some(v) = blk.fields.get(k) {
                let l = parse_str_list(v);
                if !l.is_empty() { return l; }
            }
        }
    }
    Vec::new()
}

fn pick_bool(a: &BlockDef, b: Option<&BlockDef>, keys: &[&str]) -> bool {
    for blk in [b, Some(a)].into_iter().flatten() {
        for &k in keys {
            if let Some(v) = blk.fields.get(k) {
                let raw = match v { Value::Array(arr) => arr.first().unwrap_or(v), _ => v };
                return match raw {
                    Value::Bool(flag) => *flag,
                    Value::String(s) => matches!(s.trim().to_lowercase().as_str(), "true" | "1" | "si" | "sí"),
                    Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
                    _ => false,
                };
            }
        }
    }
    false
}

fn parse_proc_fields(def_id: &str, a: &BlockDef, b: Option<&BlockDef>, default_prefix: &str) -> Option<CustomBlockDef> {
    let name = pick_str(a, b, &["PROCCODE", "proccode", "NAME", "name"]);
    if name.is_empty() { return None; }
    let names = pick_list(a, b, &["ARGUMENTNAMES", "argumentnames", "ARGS", "args"]);
    let ids = pick_list(a, b, &["ARGUMENTIDS", "argumentids"]);
    let types_raw = pick_list(a, b, &["ARGUMENTTYPES", "argumenttypes", "TYPES", "types"]);
    let types: Vec<ParamKind> = if !types_raw.is_empty() { types_raw.iter().map(|t| ParamKind::from_str(t)).collect() } else { infer_types(&name) };
    let count = names.len().max(ids.len()).max(types.len());
    let mut params = Vec::with_capacity(count);
    for i in 0..count {
        let pname = names.get(i).cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{}{}", default_prefix, i + 1));
        let pid = ids.get(i).cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| make_param_id(&pname, &params));
        params.push(CustomParam { id: pid, name: pname, kind: types.get(i).copied().unwrap_or(ParamKind::StringNumber) });
    }
    let color_raw = pick_str(a, b, &["COLOR", "color"]);
    let color = (!color_raw.is_empty() && crate::catalog::parse_hex(&color_raw).is_some()).then_some(color_raw);
    Some(CustomBlockDef { def_block_id: def_id.to_string(), name, params, warp: pick_bool(a, b, &["WARP", "warp"]), color })
}

pub fn parse_proc_def_block(def_id: &str, block: &BlockDef, blocks: &HashMap<String, BlockDef>) -> Option<CustomBlockDef> {
    let proto = block.inputs.get("custom_block")
        .and_then(|v| v.as_array()).and_then(|a| a.get(1)).and_then(|v| v.as_str())
        .and_then(|id| blocks.get(id));
    parse_proc_fields(def_id, block, proto, "param")
}

pub fn parse_proc_call_block(block: &BlockDef) -> Option<CustomBlockDef> {
    parse_proc_fields("", block, None, "arg")
}

pub fn extract_custom_blocks(blocks: &HashMap<String, BlockDef>) -> Vec<CustomBlockDef> {
    let mut by_key: BTreeMap<String, CustomBlockDef> = BTreeMap::new();
    for (id, blk) in blocks {
        if blk.opcode == "procedures_definition" {
            if let Some(def) = parse_proc_def_block(id, blk, blocks) {
                by_key.insert(proc_key(&def.name), def);
            }
        }
    }
    by_key.into_values().collect()
}

pub fn merge_custom_blocks(primary: &[CustomBlockDef], extra: &[CustomBlockDef]) -> Vec<CustomBlockDef> {
    let mut map: BTreeMap<String, CustomBlockDef> = BTreeMap::new();
    for d in extra { map.insert(proc_key(&d.name), d.clone()); }
    for d in primary { map.insert(proc_key(&d.name), d.clone()); }
    map.into_values().collect()
}

pub fn count_calls(blocks: &HashMap<String, BlockDef>, name: &str) -> usize {
    let key = proc_key(name);
    blocks.values().filter(|b| is_callable_expr(&b.opcode) && proc_key(&pick_str(b, None, &["PROCCODE", "proccode", "NAME", "name"])) == key).count()
}

fn next_id(blocks: &HashMap<String, BlockDef>) -> String {
    let mut n = blocks.len() + 1;
    loop {
        let cand = format!("blk_{}", n);
        if !blocks.contains_key(&cand) { return cand; }
        n += 1;
    }
}

fn write_proc_fields(fields: &mut HashMap<String, Value>, name: &str, params: &[CustomParam], warp: bool, color: Option<&str>) {
    let names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
    let ids: Vec<String> = params.iter().map(|p| p.id.clone()).collect();
    let types: Vec<&str> = params.iter().map(|p| p.kind.as_str()).collect();
    fields.insert("PROCCODE".into(), json!([name, Value::Null]));
    fields.insert("ARGUMENTNAMES".into(), json!([names]));
    fields.insert("ARGUMENTIDS".into(), json!([ids]));
    fields.insert("ARGUMENTTYPES".into(), json!([types]));
    fields.insert("WARP".into(), json!([warp, Value::Null]));
    match color.map(str::trim).filter(|s| crate::catalog::parse_hex(s).is_some()) {
        Some(hex) => { fields.insert("COLOR".into(), json!([hex.to_ascii_uppercase(), Value::Null])); }
        None => { fields.remove("COLOR"); }
    }
}

pub fn create_definition_block(blocks: &mut HashMap<String, BlockDef>, name: &str, params: &[CustomParam], warp: bool) -> String {
    create_definition_block_colored(blocks, name, params, warp, None)
}

pub fn create_definition_block_colored(blocks: &mut HashMap<String, BlockDef>, name: &str, params: &[CustomParam], warp: bool, color: Option<&str>) -> String {
    let id = next_id(blocks);
    let mut fields = HashMap::new();
    write_proc_fields(&mut fields, name.trim(), params, warp, color);
    blocks.insert(id.clone(), BlockDef {
        opcode: "procedures_definition".into(), next: None, parent: None,
        inputs: HashMap::new(), fields, shadow: false, top_level: true, collapsed: false,
    });
    id
}

pub fn instantiate_call_block(blocks: &mut HashMap<String, BlockDef>, def: &CustomBlockDef) -> String {
    let id = next_id(blocks);
    let mut fields = HashMap::new();
    write_proc_fields(&mut fields, &def.name, &def.params, def.warp, def.color.as_deref());
    let mut inputs = HashMap::new();
    for p in &def.params {
        if p.kind == ParamKind::StringNumber {
            inputs.insert(p.id.clone(), json!([1, [10, ""]]));
        }
    }
    blocks.insert(id.clone(), BlockDef {
        opcode: "procedures_call".into(), next: None, parent: None,
        inputs, fields, shadow: false, top_level: true, collapsed: false,
    });
    id
}

pub fn instantiate_param_reporter(blocks: &mut HashMap<String, BlockDef>, name: &str, kind: ParamKind) -> String {
    let id = next_id(blocks);
    let fields = HashMap::from([("VALUE".into(), json!([name, Value::Null]))]);
    blocks.insert(id.clone(), BlockDef {
        opcode: kind.reporter_opcode().into(), next: None, parent: None,
        inputs: HashMap::new(), fields, shadow: false, top_level: true, collapsed: false,
    });
    id
}

pub fn apply_update_to_blocks(blocks: &mut HashMap<String, BlockDef>, old_name: &str, new_name: &str, params: &[CustomParam], warp: bool) -> bool {
    apply_update_to_blocks_colored(blocks, old_name, new_name, params, warp, None)
}

pub fn apply_update_to_blocks_colored(blocks: &mut HashMap<String, BlockDef>, old_name: &str, new_name: &str, params: &[CustomParam], warp: bool, color: Option<&str>) -> bool {
    let key = proc_key(old_name);
    let mut proto_ids = Vec::new();
    let mut changed = false;
    for blk in blocks.values_mut() {
        if blk.opcode == "procedures_definition" {
            let cur_name = pick_str(blk, None, &["PROCCODE", "proccode", "NAME", "name"]);
            let proto_id = blk.inputs.get("custom_block").and_then(|v| v.as_array()).and_then(|a| a.get(1)).and_then(|v| v.as_str()).map(str::to_string);
            if proc_key(&cur_name) == key {
                write_proc_fields(&mut blk.fields, new_name.trim(), params, warp, color);
                if let Some(pid) = proto_id { proto_ids.push(pid); }
                changed = true;
            }
        } else if is_callable_expr(&blk.opcode) && proc_key(&pick_str(blk, None, &["PROCCODE", "proccode", "NAME", "name"])) == key {
            sync_call_inputs(blk, params);
            write_proc_fields(&mut blk.fields, new_name.trim(), params, warp, color);
            changed = true;
        }
    }
    for pid in proto_ids {
        if let Some(proto) = blocks.get_mut(&pid) {
            write_proc_fields(&mut proto.fields, new_name.trim(), params, warp, color);
        }
    }
    changed
}

fn sync_call_inputs(call: &mut BlockDef, params: &[CustomParam]) {
    let old_inputs = std::mem::take(&mut call.inputs);
    let old_names = pick_list(call, None, &["ARGUMENTNAMES", "argumentnames"]);
    let old_ids = pick_list(call, None, &["ARGUMENTIDS", "argumentids"]);
    let mut new_inputs = HashMap::new();
    for (idx, p) in params.iter().enumerate() {
        let existing = old_inputs.get(&p.id)
            .or_else(|| old_inputs.get(&p.name))
            .or_else(|| old_ids.get(idx).filter(|_| old_names.get(idx).map(String::as_str) == Some(&p.name)).and_then(|oid| old_inputs.get(oid)));
        if let Some(v) = existing {
            new_inputs.insert(p.id.clone(), v.clone());
        } else if p.kind == ParamKind::StringNumber {
            new_inputs.insert(p.id.clone(), json!([1, [10, ""]]));
        }
    }
    call.inputs = new_inputs;
}

pub fn call_slot_kind(block: &BlockDef, slot: &str) -> &'static str {
    if let Some(def) = parse_proc_call_block(block) {
        if let Some(p) = def.params.iter().find(|p| p.id == slot || p.name == slot) {
            return match p.kind { ParamKind::Boolean => "boolean", ParamKind::StringNumber => "string" };
        }
    }
    "string"
}

pub fn remove_definition_from_blocks(blocks: &mut HashMap<String, BlockDef>, name: &str, dropped_positions: &mut HashMap<String, Pos2>, z_order: &mut Vec<String>) -> usize {
    let key = proc_key(name);
    let ids: Vec<String> = blocks.iter().filter(|(_, b)| b.opcode == "procedures_definition" && parse_proc_def_block("", b, blocks).is_some_and(|d| proc_key(&d.name) == key)).map(|(id, _)| id.clone()).collect();
    let mut total = 0;
    for id in ids { total += crate::ops::delete_stack(&id, blocks, dropped_positions, z_order); }
    total
}

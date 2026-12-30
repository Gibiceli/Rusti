//! Strict validation against embedded `assets/blocks_catalog.json` and v0.4.7c project schemas.

use crate::fs_util::{list_object_dirs, list_object_script_files, read_json};
use rusti_player::rooms::RoomDef;
use rusti_player::sounds::SoundAsset;
use rusti_player::{parse_rml, TilemapData};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

pub const EMBEDDED_CATALOG_JSON: &str = include_str!("../../../assets/blocks_catalog.json");
const VALID_SHAPES: &[&str] = &["none", "box", "circle", "capsule", "pixel_perfect"];
const SHADOW_MENU_OPCODES: &[&str] = &[
    "sensing_keyoptions", "sensing_touchingobjectmenu", "motion_pointtowards_menu",
    "looks_costume", "pmCamera_menu_FOLLOW_TARGETS", "pmCamera_menu_BINDABLE_TARGETS",
    "rustiTilemap_menu_LAYERS", "rustiTilemap_menu_VIS_MODES",
];

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogInputSpec { pub name: String, pub kind: String, #[serde(default)] pub default: String }
#[derive(Debug, Clone, Deserialize)]
pub struct CatalogBlockSpec {
    pub opcode: String,
    pub category: String,
    pub shape: String,
    pub label: String,
    #[serde(default)] pub inputs: Vec<CatalogInputSpec>,
    #[serde(default)] pub hidden: bool,
}
#[derive(Debug, Clone, Deserialize)]
struct CatalogRaw { version: u32, categories: Vec<Value>, blocks: Vec<CatalogBlockSpec> }

pub struct CatalogIndex {
    pub version: u32,
    pub categories: Vec<Value>,
    pub blocks: Vec<CatalogBlockSpec>,
    by_opcode: HashMap<String, usize>,
}

impl CatalogIndex {
    pub fn global() -> &'static Self {
        static CAT: OnceLock<CatalogIndex> = OnceLock::new();
        CAT.get_or_init(|| {
            let raw: CatalogRaw = serde_json::from_str(EMBEDDED_CATALOG_JSON).expect("blocks_catalog.json válido");
            let by_opcode = raw.blocks.iter().enumerate().map(|(i, b)| (b.opcode.clone(), i)).collect();
            CatalogIndex { version: raw.version, categories: raw.categories, blocks: raw.blocks, by_opcode }
        })
    }
    pub fn get(&self, opcode: &str) -> Option<&CatalogBlockSpec> {
        self.by_opcode.get(opcode).and_then(|&i| self.blocks.get(i))
    }
    pub fn to_json(&self, category: Option<&str>, include_hidden: bool) -> Value {
        let blocks: Vec<Value> = self.blocks.iter()
            .filter(|b| include_hidden || !b.hidden)
            .filter(|b| category.is_none_or(|c| b.category.eq_ignore_ascii_case(c)))
            .map(|b| json!({
                "opcode": b.opcode, "category": b.category, "shape": b.shape, "label": b.label,
                "inputs": b.inputs.iter().map(|i| json!({"name": i.name, "kind": i.kind, "default": i.default})).collect::<Vec<_>>(),
                "hidden": b.hidden
            })).collect();
        json!({ "version": self.version, "category_count": self.categories.len(), "block_count": blocks.len(), "categories": self.categories, "blocks": blocks })
    }
}

fn push_issue(out: &mut Vec<Value>, severity: &str, code: &str, scope: &str, msg: String) {
    out.push(json!({ "severity": severity, "code": code, "scope": scope, "message": msg }));
}

fn is_dynamic_input_allowed(opcode: &str, input_name: &str) -> bool {
    match opcode {
        "control_if_else_if" => input_name.starts_with("CONDITION_") || input_name.starts_with("SUBSTACK_"),
        "control_switch" => input_name.starts_with("CASE_") || input_name.starts_with("SUBSTACK_"),
        "operator_join" => input_name.starts_with("STRING"),
        "procedures_call" | "procedures_definition" => true,
        _ => false,
    }
}

fn check_link_cycles(map: &serde_json::Map<String, Value>, scope: &str, issues: &mut Vec<Value>) {
    let mut visited = HashSet::new();
    let mut stack = HashSet::new();
    fn dfs(id: &str, map: &serde_json::Map<String, Value>, vis: &mut HashSet<String>, stk: &mut HashSet<String>) -> Option<String> {
        if !stk.insert(id.to_string()) { return Some(id.to_string()); }
        if !vis.insert(id.to_string()) { stk.remove(id); return None; }
        if let Some(b) = map.get(id).and_then(Value::as_object) {
            if let Some(n) = b.get("next").and_then(Value::as_str) {
                if let Some(cyc) = dfs(n, map, vis, stk) { return Some(cyc); }
            }
            if let Some(ins) = b.get("inputs").and_then(Value::as_object) {
                for v in ins.values() {
                    if let Some(cid) = v.as_array().and_then(|a| a.get(1)).and_then(Value::as_str) {
                        if let Some(cyc) = dfs(cid, map, vis, stk) { return Some(cyc); }
                    }
                }
            }
        }
        stk.remove(id);
        None
    }
    let mut ids: Vec<&String> = map.keys().collect();
    ids.sort();
    for id in ids {
        if !visited.contains(id.as_str()) {
            if let Some(cyc) = dfs(id, map, &mut visited, &mut stack) {
                push_issue(issues, "error", "BLOCK_CYCLE", scope, format!("Referencia circular detectada en bloque '{}'", cyc));
                break;
            }
        }
    }
}

/// Validates a single `blocks.json` / `scripts/*.blocks.json` map against `blocks_catalog.json`.
pub fn validate_script_map(blocks_val: &Value, scope: &str, issues: &mut Vec<Value>) {
    let Some(map) = blocks_val.as_object() else {
        push_issue(issues, "error", "SCRIPT_NOT_OBJECT", scope, "El script debe ser un objeto JSON { id: BlockDef }".into());
        return;
    };
    let cat = CatalogIndex::global();
    for (id, bval) in map {
        if id == "comments" {
            if !bval.is_object() {
                push_issue(issues, "error", "INVALID_COMMENTS", scope, "El campo 'comments' debe ser un objeto JSON".into());
            }
            continue;
        }
        let Some(b) = bval.as_object() else {
            push_issue(issues, "error", "INVALID_BLOCK_ENTRY", scope, format!("Bloque '{}' no es objeto JSON", id));
            continue;
        };
        let op = b.get("opcode").and_then(Value::as_str).unwrap_or("");
        if op.is_empty() {
            push_issue(issues, "error", "MISSING_OPCODE", scope, format!("Bloque '{}' sin opcode", id));
            continue;
        }
        if SHADOW_MENU_OPCODES.contains(&op) { continue; }
        let Some(spec) = cat.get(op) else {
            push_issue(issues, "error", "UNKNOWN_OPCODE", scope, format!("Bloque '{}' usa opcode desconocido '{}'", id, op));
            continue;
        };
        if let Some(n) = b.get("next").and_then(Value::as_str) {
            if !map.contains_key(n) {
                push_issue(issues, "error", "DANGLING_NEXT", scope, format!("Bloque '{}' apunta a next inexistente '{}'", id, n));
            }
        }
        if let Some(p) = b.get("parent").and_then(Value::as_str) {
            if !map.contains_key(p) {
                push_issue(issues, "error", "DANGLING_PARENT", scope, format!("Bloque '{}' apunta a parent inexistente '{}'", id, p));
            }
        }
        let inputs = b.get("inputs").and_then(Value::as_object);
        let fields = b.get("fields").and_then(Value::as_object);
        if let Some(ins) = inputs {
            for (k, v) in ins {
                if !spec.inputs.iter().any(|si| si.name == *k) && !is_dynamic_input_allowed(op, k) {
                    push_issue(issues, "warning", "UNKNOWN_INPUT", scope, format!("Bloque '{}' ({}) tiene input no catalogado '{}'", id, op, k));
                }
                if let Some(cid) = v.as_array().and_then(|a| a.get(1)).and_then(Value::as_str) {
                    if !map.contains_key(cid) {
                        push_issue(issues, "error", "DANGLING_INPUT_REF", scope, format!("Bloque '{}' input '{}' referencia bloque inexistente '{}'", id, k, cid));
                    }
                }
            }
        }
        if op != "procedures_call" {
            for si in &spec.inputs {
                if si.kind == "field" {
                    let has_f = fields.is_some_and(|f| f.contains_key(&si.name));
                    let has_i = inputs.is_some_and(|i| i.contains_key(&si.name));
                    if !has_f && !has_i {
                        push_issue(issues, "warning", "MISSING_FIELD", scope, format!("Bloque '{}' ({}) omite field '{}'", id, op, si.name));
                    }
                }
            }
        }
    }
    check_link_cycles(map, scope, issues);
}

fn validate_rooms_and_tilemaps(root: &Path, manifest: &Value, obj_names: &HashSet<String>, issues: &mut Vec<Value>) -> (usize, HashSet<String>) {
    let mut tm_names = HashSet::new();
    let tm_dir = root.join("tilemaps");
    if tm_dir.is_dir() {
        for e in fs::read_dir(&tm_dir).into_iter().flatten().flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            if !fname.to_lowercase().ends_with(".tilemap.json") { continue; }
            match read_json(&e.path()).and_then(|v| serde_json::from_value::<TilemapData>(v).map_err(|er| er.to_string())) {
                Ok(tm) => {
                    tm_names.insert(tm.name.to_lowercase());
                    if let Some(stem) = fname.strip_suffix(".tilemap.json") { tm_names.insert(stem.to_lowercase()); }
                    if let Some(ts) = tm.tileset.as_deref().filter(|s| !s.trim().is_empty()) {
                        let p = root.join(ts);
                        if !p.is_file() && !tm_dir.join(ts).is_file() {
                            push_issue(issues, "error", "MISSING_TILESET", &fname, format!("Tileset faltante '{}'", ts));
                        }
                    }
                }
                Err(er) => push_issue(issues, "error", "INVALID_TILEMAP", &fname, er),
            }
        }
    }
    let mut room_count = 0usize;
    let mut room_names = HashSet::new();
    let rdir = root.join("rooms");
    if rdir.is_dir() {
        for e in fs::read_dir(&rdir).into_iter().flatten().flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            if !fname.to_lowercase().ends_with(".room.json") { continue; }
            room_count += 1;
            match read_json(&e.path()).and_then(|v| serde_json::from_value::<RoomDef>(v).map_err(|er| er.to_string())) {
                Ok(r) => {
                    room_names.insert(r.name.to_lowercase());
                    for l in &r.layers {
                        match &l.kind {
                            rusti_player::rooms::RoomLayerKind::Tilemap { tilemap, .. } => {
                                if !tm_names.contains(&tilemap.to_lowercase()) {
                                    push_issue(issues, "error", "ROOM_MISSING_TILEMAP", &r.name, format!("Capa '{}' referencia tilemap inexistente '{}'", l.name, tilemap));
                                }
                            }
                            rusti_player::rooms::RoomLayerKind::Assets { items } => {
                                for it in items {
                                    if !obj_names.contains(&it.object.to_lowercase()) {
                                        push_issue(issues, "warning", "ROOM_MISSING_ASSET_OBJ", &r.name, format!("Asset stamp referencia objeto '{}'", it.object));
                                    }
                                }
                            }
                            rusti_player::rooms::RoomLayerKind::Instances { items } => {
                                for it in items {
                                    if !obj_names.contains(&it.object.to_lowercase()) {
                                        push_issue(issues, "error", "ROOM_MISSING_INSTANCE_OBJ", &r.name, format!("Instancia referencia objeto inexistente '{}'", it.object));
                                    }
                                }
                            }
                            rusti_player::rooms::RoomLayerKind::Background { image: Some(img), .. } if !img.trim().is_empty() => {
                                if !root.join(img).is_file() && !rdir.join(img).is_file() {
                                    push_issue(issues, "error", "ROOM_MISSING_BG_IMAGE", &r.name, format!("Imagen de fondo faltante '{}'", img));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Err(er) => push_issue(issues, "error", "INVALID_ROOM_JSON", &fname, er),
            }
        }
    }
    if let Some(init) = manifest.get("initialRoom").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        if !room_names.contains(&init.to_lowercase()) {
            push_issue(issues, "error", "MISSING_INITIAL_ROOM", "project.rusti.json", format!("initialRoom '{}' no existe en rooms/", init));
        }
    }
    (room_count, tm_names)
}

pub fn validate_folder_project(root: &Path) -> Result<Value, String> {
    let mut issues = Vec::new();
    let manifest = read_json(&root.join("project.rusti.json"))?;
    let dirs = list_object_dirs(root)?;
    let mut obj_names = HashSet::new();
    for (folder, dir) in &dirs {
        obj_names.insert(folder.to_lowercase());
        if let Ok(obj) = read_json(&dir.join("object.json")) {
            if let Some(n) = obj.get("name").and_then(Value::as_str) { obj_names.insert(n.to_lowercase()); }
        }
    }

    let (room_count, _) = validate_rooms_and_tilemaps(root, &manifest, &obj_names, &mut issues);

    // Global sounds registry
    if let Some(arr) = manifest.get("sounds").and_then(Value::as_array) {
        for sv in arr {
            match serde_json::from_value::<SoundAsset>(sv.clone()) {
                Ok(s) => {
                    if !s.file.is_empty() && !root.join("sounds").join(&s.file).is_file() && !root.join(&s.file).is_file() {
                        push_issue(&mut issues, "error", "MISSING_GLOBAL_SOUND", &s.key, format!("Sonido faltante: sounds/{}", s.file));
                    }
                }
                Err(er) => push_issue(&mut issues, "error", "INVALID_SOUND_ASSET", "project.rusti.json", er.to_string()),
            }
        }
    }
    // Fonts
    let fdir = root.join("fonts");
    if fdir.is_dir() {
        for e in fs::read_dir(&fdir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("json")) {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if !stem.eq_ignore_ascii_case("default") && rusti_player::load_custom_font(root, stem).is_none() {
                        push_issue(&mut issues, "error", "INVALID_FONT", stem, format!("Fuente '{}' no válida o falta PNG", stem));
                    }
                }
            }
        }
    }
    // Objects, RML sprites, scripts
    if dirs.is_empty() {
        push_issue(&mut issues, "warning", "NO_OBJECTS", "objects/", "El proyecto no tiene objetos.".into());
    }
    for (folder, dir) in &dirs {
        let obj_path = dir.join("object.json");
        let obj = match read_json(&obj_path) {
            Ok(v) => v,
            Err(e) => { push_issue(&mut issues, "error", "INVALID_OBJECT_JSON", folder, e); continue; }
        };
        let is_stage = obj.get("isStage").and_then(Value::as_bool).unwrap_or(false);
        let rml_path = dir.join("sprite.rml");
        let has_rml = rml_path.is_file();
        if has_rml {
            match fs::read_to_string(&rml_path).map_err(|e| e.to_string()).and_then(|raw| parse_rml(&raw)) {
                Ok(doc) => {
                    for f in doc.all_frame_paths() {
                        if !dir.join(&f).is_file() {
                            push_issue(&mut issues, "error", "MISSING_RML_FRAME", folder, format!("Frame RML faltante: objects/{}/{}", folder, f));
                        }
                    }
                }
                Err(e) => push_issue(&mut issues, "error", "INVALID_SPRITE_RML", folder, e),
            }
        }
        let costumes_len = obj.get("costumes").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        if is_stage && !has_rml && costumes_len == 0 && room_count == 0 {
            push_issue(&mut issues, "warning", "STAGE_NO_BACKDROP", folder, "Stage sin fondos ni rooms/ configuradas.".into());
        }
        if let Some(shape) = obj.get("hitbox").and_then(|h| h.get("shape")).and_then(Value::as_str) {
            if shape == "pixel_perfect" {
                push_issue(&mut issues, "warning", "PIXEL_PERFECT_PERF", folder, format!("'{}' usa hitbox pixel_perfect (más CPU).", folder));
            } else if !VALID_SHAPES.contains(&shape) {
                push_issue(&mut issues, "error", "INVALID_HITBOX_SHAPE", folder, format!("Forma de hitbox desconocida '{}'.", shape));
            }
        }
        for sfile in list_object_script_files(dir) {
            let scope = format!("{}/{}", folder, sfile);
            match read_json(&dir.join(&sfile)) {
                Ok(val) => validate_script_map(&val, &scope, &mut issues),
                Err(e) => push_issue(&mut issues, "error", "INVALID_SCRIPT_JSON", &scope, e),
            }
        }
    }

    let valid = issues.iter().all(|i| i.get("severity").and_then(Value::as_str) != Some("error"));
    Ok(json!({ "valid": valid, "issue_count": issues.len(), "issues": issues }))
}


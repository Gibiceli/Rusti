//! Modern v0.4.7c object, hitbox, multi-script (`scripts/*.blocks.json`), and search handlers.

use crate::block_layout::auto_arrange_blocks;
use crate::catalog_validate::{validate_script_map, CatalogIndex};
use crate::font_bake::list_fonts_json;
use crate::fs_util::{
    find_object_dir, list_object_dirs, list_object_script_files, normalize_script_file,
    read_json, remove_manifest_order, sanitize_folder_name, upsert_manifest_order, write_json_atomic,
};
use rusti_player::{parse_rml, NodeDef, NodeKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

const VALID_SHAPES: &[&str] = &["none", "box", "circle", "capsule", "pixel_perfect"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitboxDef {
    #[serde(default = "default_shape")] pub shape: String,
    #[serde(default = "default_dim")] pub width: f64,
    #[serde(default = "default_dim")] pub height: f64,
    #[serde(default = "default_radius")] pub radius: f64,
    #[serde(default)] pub offset_x: f64,
    #[serde(default)] pub offset_y: f64,
    #[serde(default)] pub is_trigger: bool,
    #[serde(default)] pub debug_visible: bool,
}
fn default_shape() -> String { "none".to_string() }
fn default_dim() -> f64 { 64.0 }
fn default_radius() -> f64 { 32.0 }
impl Default for HitboxDef {
    fn default() -> Self {
        Self { shape: default_shape(), width: 64.0, height: 64.0, radius: 32.0, offset_x: 0.0, offset_y: 0.0, is_trigger: false, debug_visible: false }
    }
}

fn count_blocks(v: &Value) -> usize {
    v.as_object().map(Map::len).unwrap_or(0)
}

pub fn list_objects(root: &Path, args: &Value) -> Result<Value, String> {
    let folder_filter = args.get("folder").and_then(Value::as_str);
    let mut out = Vec::new();
    for (folder_name, dir) in list_object_dirs(root)? {
        let obj_path = dir.join("object.json");
        if !obj_path.is_file() { continue; }
        let obj = read_json(&obj_path)?;
        let obj_folder = obj.get("folder").and_then(Value::as_str).unwrap_or("");
        if let Some(f) = folder_filter { if obj_folder != f { continue; } }
        let scripts = list_object_script_files(&dir);
        let block_count: usize = scripts.iter().filter_map(|s| read_json(&dir.join(s)).ok()).map(|b| count_blocks(&b)).sum();
        let has_rml = dir.join("sprite.rml").is_file();
        let rml_categories: Vec<String> = if has_rml {
            fs::read_to_string(dir.join("sprite.rml")).ok()
                .and_then(|raw| parse_rml(&raw).ok())
                .map(|doc| doc.categories.into_iter().map(|c| c.name).collect()).unwrap_or_default()
        } else { Vec::new() };
        out.push(json!({
            "id": folder_name,
            "name": obj.get("name").cloned().unwrap_or(json!(folder_name)),
            "isStage": obj.get("isStage").cloned().unwrap_or(json!(false)),
            "folder": obj_folder,
            "spawnOnStart": obj.get("spawnOnStart").cloned().unwrap_or(json!(true)),
            "tags": obj.get("tags").cloned().unwrap_or_else(|| json!([])),
            "layerOrder": obj.get("layerOrder").cloned().unwrap_or(json!(1)),
            "x": obj.get("x").cloned().unwrap_or(json!(0)),
            "y": obj.get("y").cloned().unwrap_or(json!(0)),
            "hitbox": obj.get("hitbox").cloned().unwrap_or_else(|| json!({"shape": "none"})),
            "has_rml": has_rml,
            "rml_categories": rml_categories,
            "scripts": scripts,
            "nodes": obj.get("nodes").cloned().unwrap_or_else(|| json!([])),
            "block_count": block_count
        }));
    }
    Ok(json!({ "objects": out }))
}

pub fn read_object(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let (_name, dir) = find_object_dir(root, object_id)?;
    read_json(&dir.join("object.json"))
}

pub fn upsert_object(root: &Path, args: &Value) -> Result<Value, String> {
    let obj_val = args.get("object").cloned().ok_or("Missing required argument: object")?;
    let obj_name = obj_val.get("name").or_else(|| obj_val.get("id")).and_then(Value::as_str)
        .ok_or("El objeto debe incluir 'name'")?;
    let folder_name = sanitize_folder_name(obj_name);
    let obj_dir = root.join("objects").join(&folder_name);
    fs::create_dir_all(&obj_dir).map_err(|e| e.to_string())?;

    let mut to_save = obj_val;
    if let Some(m) = to_save.as_object_mut() {
        m.entry("name".to_string()).or_insert_with(|| json!(folder_name));
        m.entry("isStage".to_string()).or_insert_with(|| json!(false));
        m.entry("spawnOnStart".to_string()).or_insert_with(|| json!(true));
        m.entry("visible".to_string()).or_insert_with(|| json!(true));
        m.entry("x".to_string()).or_insert_with(|| json!(0.0));
        m.entry("y".to_string()).or_insert_with(|| json!(0.0));
        m.entry("size".to_string()).or_insert_with(|| json!(100.0));
        m.entry("direction".to_string()).or_insert_with(|| json!(90.0));
        m.entry("hitbox".to_string()).or_insert_with(|| serde_json::to_value(HitboxDef::default()).unwrap());
        m.entry("costumes".to_string()).or_insert_with(|| json!([]));
        m.entry("sounds".to_string()).or_insert_with(|| json!([]));
        m.entry("nodes".to_string()).or_insert_with(|| json!([]));
    }
    write_json_atomic(&obj_dir.join("object.json"), &to_save)?;
    let blocks_path = obj_dir.join("blocks.json");
    if !blocks_path.is_file() { write_json_atomic(&blocks_path, &json!({}))?; }

    let manifest_path = root.join("project.rusti.json");
    let mut manifest = read_json(&manifest_path)?;
    upsert_manifest_order(&mut manifest, "objectsOrder", &folder_name);
    write_json_atomic(&manifest_path, &manifest)?;
    Ok(json!({ "status": "saved", "object_id": folder_name }))
}

pub fn delete_object(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let (folder_name, dir) = find_object_dir(root, object_id)?;
    fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    let manifest_path = root.join("project.rusti.json");
    let mut manifest = read_json(&manifest_path)?;
    remove_manifest_order(&mut manifest, "objectsOrder", &folder_name);
    write_json_atomic(&manifest_path, &manifest)?;
    Ok(json!({ "removed": true, "object_id": folder_name }))
}

pub fn update_hitbox(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let hitbox_val = args.get("hitbox").cloned().ok_or("Missing required argument: hitbox")?;
    let hitbox: HitboxDef = serde_json::from_value(hitbox_val).map_err(|e| format!("Hitbox inválida: {}", e))?;
    if !VALID_SHAPES.contains(&hitbox.shape.as_str()) {
        return Err(format!("Forma inválida '{}'. Permitidas: {:?}", hitbox.shape, VALID_SHAPES));
    }
    let (_folder, dir) = find_object_dir(root, object_id)?;
    let obj_path = dir.join("object.json");
    let mut obj = read_json(&obj_path)?;
    let map = obj.as_object_mut().ok_or("object.json debe ser objeto")?;
    if let Some(hb_name) = args.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        let arr = map.entry("hitboxes".to_string()).or_insert_with(|| json!([])).as_array_mut().ok_or("hitboxes debe ser array")?;
        let mut entry = serde_json::to_value(&hitbox).map_err(|e| e.to_string())?;
        if let Some(em) = entry.as_object_mut() {
            em.insert("name".to_string(), json!(hb_name.trim()));
            em.insert("enabled".to_string(), json!(args.get("enabled").and_then(Value::as_bool).unwrap_or(true)));
        }
        if let Some(pos) = arr.iter().position(|e| e.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(hb_name))) {
            arr[pos] = entry;
        } else {
            arr.push(entry);
        }
    } else {
        map.insert("hitbox".to_string(), serde_json::to_value(&hitbox).map_err(|e| e.to_string())?);
    }
    write_json_atomic(&obj_path, &obj)?;
    let warning = (hitbox.shape == "pixel_perfect").then_some("Advertencia: pixel_perfect consume más CPU que box/circle/capsule.");
    Ok(json!({ "status": "updated", "object_id": object_id, "hitbox": hitbox, "warning": warning }))
}

fn ensure_script_node(dir: &Path, rel_file: &str, node_name: Option<&str>) -> Result<(), String> {
    let obj_path = dir.join("object.json");
    if !obj_path.is_file() { return Ok(()); }
    let mut obj = read_json(&obj_path)?;
    let Some(map) = obj.as_object_mut() else { return Ok(()) };
    let mut nodes: Vec<NodeDef> = map.get("nodes").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    let existing = nodes.iter().position(|n| n.kind == NodeKind::Script && n.script_file().replace('\\', "/") == rel_file);
    if existing.is_none() {
        let stem = Path::new(rel_file).file_name().and_then(|n| n.to_str()).unwrap_or("script")
            .trim_end_matches(".blocks.json").trim_end_matches(".json");
        let id = if rel_file == "blocks.json" { "script_main".to_string() } else { format!("script_{}", stem) };
        let name = node_name.map(str::to_string).unwrap_or_else(|| if rel_file == "blocks.json" { "Script".into() } else { stem.to_string() });
        nodes.push(NodeDef { id, kind: NodeKind::Script, name, file: Some(rel_file.to_string()) });
        map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
        write_json_atomic(&obj_path, &obj)?;
    }
    Ok(())
}

pub fn list_scripts(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let (folder, dir) = find_object_dir(root, object_id)?;
    let files: Vec<Value> = list_object_script_files(&dir).into_iter().map(|rel| {
        let count = read_json(&dir.join(&rel)).ok().map(|b| count_blocks(&b)).unwrap_or(0);
        json!({ "file": rel, "block_count": count })
    }).collect();
    Ok(json!({ "object_id": folder, "scripts": files }))
}

pub fn read_script(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let rel = normalize_script_file(args.get("script_file").and_then(Value::as_str))?;
    let (_name, dir) = find_object_dir(root, object_id)?;
    let path = dir.join(&rel);
    if path.is_file() { read_json(&path) } else { Ok(json!({})) }
}

pub fn upsert_script(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").or_else(|| args.get("script").and_then(|s| s.get("object_id")))
        .and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let rel = normalize_script_file(args.get("script_file").and_then(Value::as_str))?;
    let mut blocks = args.get("blocks").or_else(|| args.get("script")).cloned().unwrap_or_else(|| Value::Object(Map::new()));
    let do_validate = args.get("validate").and_then(Value::as_bool).unwrap_or(true);
    let do_layout = args.get("auto_layout").and_then(Value::as_bool).unwrap_or(true);
    let (folder, dir) = find_object_dir(root, object_id)?;

    let mut issues = Vec::new();
    if do_validate {
        let scope = format!("{}/{}", folder, rel);
        validate_script_map(&blocks, &scope, &mut issues);
        let errors: Vec<&Value> = issues.iter().filter(|i| i.get("severity").and_then(Value::as_str) == Some("error")).collect();
        if !errors.is_empty() {
            return Err(format!("Script rechazado por validación estricta ({} errores): {}", errors.len(), serde_json::to_string_pretty(&errors).unwrap_or_default()));
        }
    }
    let arranged_roots = if do_layout { auto_arrange_blocks(&mut blocks, CatalogIndex::global()) } else { 0 };
    write_json_atomic(&dir.join(&rel), &blocks)?;
    ensure_script_node(&dir, &rel, args.get("node_name").and_then(Value::as_str))?;
    Ok(json!({
        "status": "saved", "object_id": folder, "script_file": rel,
        "block_count": count_blocks(&blocks), "arranged_roots": arranged_roots, "warnings": issues
    }))
}

pub fn delete_script(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let rel = normalize_script_file(args.get("script_file").and_then(Value::as_str))?;
    if rel == "blocks.json" { return Err("Usa upsert_script con {} para vaciar blocks.json principal".into()); }
    let (folder, dir) = find_object_dir(root, object_id)?;
    let path = dir.join(&rel);
    let removed = if path.is_file() { fs::remove_file(&path).map_err(|e| e.to_string())?; true } else { false };
    let obj_path = dir.join("object.json");
    if obj_path.is_file() {
        let mut obj = read_json(&obj_path)?;
        if let Some(map) = obj.as_object_mut() {
            if let Ok(mut nodes) = serde_json::from_value::<Vec<NodeDef>>(map.get("nodes").cloned().unwrap_or_else(|| json!([]))) {
                nodes.retain(|n| !(n.kind == NodeKind::Script && n.script_file().replace('\\', "/") == rel));
                map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
                write_json_atomic(&obj_path, &obj)?;
            }
        }
    }
    Ok(json!({ "removed": removed, "object_id": folder, "script_file": rel }))
}

pub fn arrange_script(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let rel = normalize_script_file(args.get("script_file").and_then(Value::as_str))?;
    let (folder, dir) = find_object_dir(root, object_id)?;
    let path = dir.join(&rel);
    let mut blocks = read_json(&path)?;
    let count = auto_arrange_blocks(&mut blocks, CatalogIndex::global());
    write_json_atomic(&path, &blocks)?;
    Ok(json!({ "status": "arranged", "object_id": folder, "script_file": rel, "arranged_roots": count }))
}

pub fn search_project(root: &Path, args: &Value) -> Result<Value, String> {
    let query = args.get("query").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
    let mut hits = Vec::new();
    for (folder, dir) in list_object_dirs(root)? {
        let obj = read_json(&dir.join("object.json")).unwrap_or_else(|_| json!({}));
        let name = obj.get("name").and_then(Value::as_str).unwrap_or(&folder);
        let obj_folder = obj.get("folder").and_then(Value::as_str).unwrap_or("");
        if query.is_empty() || name.to_lowercase().contains(&query) || folder.to_lowercase().contains(&query) || obj_folder.to_lowercase().contains(&query) {
            hits.push(json!({ "kind": "object", "object": name, "title": name, "subtitle": format!("Carpeta: {}", if obj_folder.is_empty() { "Raíz" } else { obj_folder }), "block_id": Value::Null }));
        }
        if query.is_empty() { continue; }
        if let Some(vars) = obj.get("variables").and_then(Value::as_object) {
            for vdata in vars.values() {
                if let Some(vn) = vdata.as_array().and_then(|a| a.first()).and_then(Value::as_str) {
                    if vn.to_lowercase().contains(&query) { hits.push(json!({ "kind": "variable", "object": name, "title": vn, "subtitle": format!("Variable en {}", name) })); }
                }
            }
        }
        if let Some(nodes) = obj.get("nodes").and_then(Value::as_array) {
            for n in nodes {
                let nname = n.get("name").and_then(Value::as_str).unwrap_or("");
                let nfile = n.get("file").and_then(Value::as_str).unwrap_or("");
                if nname.to_lowercase().contains(&query) || nfile.to_lowercase().contains(&query) {
                    hits.push(json!({ "kind": "node", "object": name, "title": nname, "subtitle": format!("Nodo {} en {}", nfile, name) }));
                }
            }
        }
        if let Ok(raw_rml) = fs::read_to_string(dir.join("sprite.rml")) {
            if let Ok(doc) = parse_rml(&raw_rml) {
                for cat in doc.categories {
                    if cat.name.to_lowercase().contains(&query) { hits.push(json!({ "kind": "rml_category", "object": name, "title": cat.name, "subtitle": "Categoría RML" })); }
                    for s in cat.sensors {
                        if s.name.to_lowercase().contains(&query) { hits.push(json!({ "kind": "sensor", "object": name, "title": s.name, "subtitle": format!("Sensor en {}", cat.name) })); }
                    }
                }
            }
        }
        for sfile in list_object_script_files(&dir) {
            if let Ok(bval) = read_json(&dir.join(&sfile)) {
                if let Some(bmap) = bval.as_object() {
                    for (bid, blk) in bmap {
                        if blk.to_string().to_lowercase().contains(&query) {
                            let op = blk.get("opcode").and_then(Value::as_str).unwrap_or("block");
                            hits.push(json!({ "kind": "block", "object": name, "script_file": sfile, "title": op, "subtitle": format!("Bloque {} en {}", bid, sfile), "block_id": bid }));
                        }
                    }
                }
            }
        }
    }
    if !query.is_empty() {
        for rdir in ["rooms", "tilemaps"] {
            if let Ok(entries) = fs::read_dir(root.join(rdir)) {
                for e in entries.flatten() {
                    let fname = e.file_name().to_string_lossy().to_string();
                    if fname.to_lowercase().contains(&query) { hits.push(json!({ "kind": rdir, "title": fname, "subtitle": format!("{}/{}", rdir, fname) })); }
                }
            }
        }
        for f in list_fonts_json(root) {
            if f.get("name").and_then(Value::as_str).is_some_and(|n| n.to_lowercase().contains(&query)) {
                hits.push(json!({ "kind": "font", "title": f["name"], "subtitle": "Fuente" }));
            }
        }
        if let Ok(manifest) = read_json(&root.join("project.rusti.json")) {
            if let Some(snds) = manifest.get("sounds").and_then(Value::as_array) {
                for s in snds {
                    if s.get("key").and_then(Value::as_str).is_some_and(|k| k.to_lowercase().contains(&query)) {
                        hits.push(json!({ "kind": "sound", "title": s["key"], "subtitle": "Sonido global" }));
                    }
                }
            }
        }
    }
    Ok(json!({ "query": query, "count": hits.len(), "hits": hits }))
}


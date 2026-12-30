use crate::object_io::find_object_dir;
use rusti_player::nodes::{parse_nodes_or_infer, NodeDef, NodeKind};
use rusti_player::project::{parse_blocks, BlockDef};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn read_object_json(project_root: &Path, object_name: &str) -> Result<(PathBuf, Value), String> {
    let dir = find_object_dir(&project_root.join("objects"), object_name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", object_name))?;
    let path = dir.join("object.json");
    let raw = fs::read_to_string(&path).map_err(|e| format!("Error leyendo object.json: {}", e))?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    Ok((dir, val))
}

fn write_object_json(dir: &Path, val: &Value) -> Result<(), String> {
    let pretty = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    fs::write(dir.join("object.json"), pretty)
        .map_err(|e| format!("Error guardando object.json: {}", e))
}

fn extract_nodes(val: &Value) -> Vec<NodeDef> {
    let has_costumes = val.get("costumes").and_then(|v| v.as_array()).is_some_and(|a| !a.is_empty());
    let has_hitbox = val.get("hitbox").and_then(|v| v.get("shape")).and_then(|s| s.as_str()).is_some_and(|s| s != "none");
    parse_nodes_or_infer(val, has_costumes, has_hitbox)
}

fn unique_node_id(nodes: &[NodeDef], base: &str) -> String {
    if !nodes.iter().any(|n| n.id == base) { return base.to_string(); }
    let mut i = 2usize;
    loop {
        let cand = format!("{}_{}", base, i);
        if !nodes.iter().any(|n| n.id == cand) { return cand; }
        i += 1;
    }
}

fn unique_node_name(nodes: &[NodeDef], base: &str) -> String {
    if !nodes.iter().any(|n| n.name.eq_ignore_ascii_case(base)) { return base.to_string(); }
    let mut i = 2usize;
    loop {
        let cand = format!("{}_{}", base, i);
        if !nodes.iter().any(|n| n.name.eq_ignore_ascii_case(&cand)) { return cand; }
        i += 1;
    }
}

pub type LoadedScript = (HashMap<String, BlockDef>, HashMap<String, eframe::egui::Pos2>, HashMap<String, rusti_blocks::comments::ScriptComment>);

pub fn load_script_full(project_root: &Path, object_name: &str, rel_file: &str) -> Result<LoadedScript, String> {
    let dir = find_object_dir(&project_root.join("objects"), object_name).ok_or_else(|| format!("No se encontró carpeta para '{}'", object_name))?;
    let path = dir.join(rel_file);
    if !path.is_file() { return Ok((HashMap::new(), HashMap::new(), HashMap::new())); }
    let raw = fs::read_to_string(&path).map_err(|e| format!("Error leyendo {}: {}", rel_file, e))?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    Ok((parse_blocks(&val), rusti_blocks::script_persist::parse_positions_from_json(&val), rusti_blocks::comments::parse_comments_from_json(&val)))
}

pub fn load_script_blocks(project_root: &Path, object_name: &str, rel_file: &str) -> Result<HashMap<String, BlockDef>, String> {
    Ok(load_script_full(project_root, object_name, rel_file)?.0)
}

pub fn save_script_blocks(project_root: &Path, object_name: &str, rel_file: &str, blocks: &HashMap<String, BlockDef>) -> Result<(), String> {
    save_script_inner(project_root, object_name, rel_file, blocks, None, None)
}

pub fn save_script_with_positions(
    project_root: &Path, object_name: &str, rel_file: &str,
    blocks: &HashMap<String, BlockDef>, positions: &HashMap<String, eframe::egui::Pos2>,
) -> Result<(), String> {
    save_script_inner(project_root, object_name, rel_file, blocks, Some(positions), None)
}

pub fn save_script_full(
    project_root: &Path, object_name: &str, rel_file: &str,
    blocks: &HashMap<String, BlockDef>, positions: &HashMap<String, eframe::egui::Pos2>,
    comments: &HashMap<String, rusti_blocks::comments::ScriptComment>,
) -> Result<(), String> {
    save_script_inner(project_root, object_name, rel_file, blocks, Some(positions), Some(comments))
}

fn save_script_inner(
    project_root: &Path, object_name: &str, rel_file: &str,
    blocks: &HashMap<String, BlockDef>, positions: Option<&HashMap<String, eframe::egui::Pos2>>,
    comments: Option<&HashMap<String, rusti_blocks::comments::ScriptComment>>,
) -> Result<(), String> {
    let dir = find_object_dir(&project_root.join("objects"), object_name).ok_or_else(|| format!("No se encontró carpeta para '{}'", object_name))?;
    let path = dir.join(rel_file);
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta scripts: {}", e))?; }
    let existing: serde_json::Map<String, Value> = fs::read_to_string(&path).ok().and_then(|r| serde_json::from_str::<Value>(&r).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    let mut out = serde_json::Map::new();
    let mut ids: Vec<&String> = blocks.keys().collect();
    ids.sort();
    for id in ids {
        let blk = &blocks[id];
        let mut obj = existing.get(id).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        obj.insert("opcode".into(), json!(blk.opcode)); obj.insert("next".into(), json!(blk.next));
        obj.insert("parent".into(), json!(blk.parent)); obj.insert("inputs".into(), json!(blk.inputs));
        obj.insert("fields".into(), json!(blk.fields)); obj.insert("shadow".into(), json!(blk.shadow));
        obj.insert("topLevel".into(), json!(blk.top_level));
        if blk.collapsed { obj.insert("collapsed".into(), json!(true)); } else { obj.remove("collapsed"); }
        out.insert(id.clone(), Value::Object(obj));
    }
    if let Some(pos) = positions { rusti_blocks::script_persist::write_positions_to_json(&mut out, blocks, pos); }
    match comments {
        Some(cmts) => rusti_blocks::comments::write_comments_to_json(&mut out, cmts),
        None => { if let Some(prev) = existing.get("comments") { out.insert("comments".into(), prev.clone()); } }
    }
    let pretty = serde_json::to_string_pretty(&Value::Object(out)).map_err(|e| e.to_string())?;
    fs::write(&path, pretty).map_err(|e| format!("Error guardando {}: {}", rel_file, e))
}

pub fn add_node(project_root: &Path, object_name: &str, kind: NodeKind) -> Result<NodeDef, String> {
    let (dir, mut val) = read_object_json(project_root, object_name)?;
    let is_stage = val.get("isStage").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut nodes = extract_nodes(&val);

    let created = match kind {
        NodeKind::Script => {
            let uses_main = nodes
                .iter()
                .any(|n| n.kind == NodeKind::Script && n.script_file() == "blocks.json");
            let id = if uses_main {
                unique_node_id(&nodes, "script")
            } else {
                unique_node_id(&nodes, "script_main")
            };
            let rel_file = if uses_main {
                let scripts_dir = dir.join("scripts");
                fs::create_dir_all(&scripts_dir)
                    .map_err(|e| format!("Error creando scripts/: {}", e))?;
                let rel = format!("scripts/{}.blocks.json", id);
                fs::write(dir.join(&rel), "{}\n")
                    .map_err(|e| format!("Error creando {}: {}", rel, e))?;
                rel
            } else {
                if !dir.join("blocks.json").is_file() {
                    fs::write(dir.join("blocks.json"), "{}\n")
                        .map_err(|e| format!("Error creando blocks.json: {}", e))?;
                }
                "blocks.json".to_string()
            };
            let name = unique_node_name(&nodes, "Script");
            NodeDef { id, kind: NodeKind::Script, name, file: Some(rel_file) }
        }
        NodeKind::Costume => {
            if nodes.iter().any(|n| n.kind == NodeKind::Costume) {
                return Err("Este objeto ya tiene su nodo Sprite único".to_string());
            }
            let rml_path = dir.join("sprite.rml");
            if !rml_path.is_file() {
                let empty = rusti_player::rml::serialize_rml(&rusti_player::rml::RmlSprite::empty());
                fs::write(&rml_path, empty)
                    .map_err(|e| format!("Error creando sprite.rml: {}", e))?;
            }
            if let Some(map) = val.as_object_mut() {
                map.insert("costumes".to_string(), json!([]));
                map.insert("animations".to_string(), json!([]));
                map.insert("currentCostume".to_string(), json!(0));
            }
            NodeDef {
                id: unique_node_id(&nodes, "costume_main"),
                kind: NodeKind::Costume,
                name: unique_node_name(&nodes, "Sprite"),
                file: None,
            }
        }
        NodeKind::Hitbox => {
            if is_stage { return Err("Stage no admite Hitbox".to_string()); }
            if nodes.iter().any(|n| n.kind == NodeKind::Costume) {
                return Err("Las hitboxes de este objeto se editan en Sprite → Hitbox".to_string());
            }
            let has_any = nodes.iter().any(|n| n.kind == NodeKind::Hitbox);
            if !has_any {
                if let Some(map) = val.as_object_mut() {
                    let hb = map.entry("hitbox").or_insert_with(|| json!({
                        "shape": "box", "width": 52.0, "height": 52.0, "radius": 26.0,
                        "offsetX": 0.0, "offsetY": 0.0, "isTrigger": false, "debugVisible": false
                    }));
                    if let Some(hb_map) = hb.as_object_mut() { hb_map.insert("shape".to_string(), json!("box")); }
                }
                NodeDef { id: unique_node_id(&nodes, "hitbox_main"), kind: NodeKind::Hitbox, name: unique_node_name(&nodes, "Hitbox"), file: None }
            } else {
                let id = unique_node_id(&nodes, "hitbox");
                let name = unique_node_name(&nodes, "Hitbox");
                if let Some(map) = val.as_object_mut() {
                    let arr = map.entry("hitboxes").or_insert_with(|| json!([])).as_array_mut()
                        .ok_or_else(|| "hitboxes debe ser una lista".to_string())?;
                    arr.push(json!({
                        "name": name, "nodeId": id, "enabled": true,
                        "shape": "box", "width": 48.0, "height": 48.0, "radius": 24.0,
                        "offsetX": 0.0, "offsetY": 0.0, "isTrigger": true, "debugVisible": false
                    }));
                }
                NodeDef { id, kind: NodeKind::Hitbox, name, file: None }
            }
        }
        NodeKind::Sound => crate::sound_io::create_sound_node_asset(project_root, object_name, &nodes)?,
    };

    nodes.push(created.clone());
    if let Some(map) = val.as_object_mut() {
        map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
    }
    write_object_json(&dir, &val)?;
    Ok(created)
}

pub fn rename_node(
    project_root: &Path,
    object_name: &str,
    node_id: &str,
    new_name: &str,
) -> Result<String, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("El nombre del nodo no puede estar vacío".to_string());
    }
    let (dir, mut val) = read_object_json(project_root, object_name)?;
    let mut nodes = extract_nodes(&val);
    let node = nodes.iter_mut().find(|n| n.id == node_id).ok_or_else(|| "Nodo no encontrado".to_string())?;
    let is_hb = node.kind == NodeKind::Hitbox;
    node.name = trimmed.to_string();
    if let Some(map) = val.as_object_mut() {
        if is_hb {
            if let Some(arr) = map.get_mut("hitboxes").and_then(|v| v.as_array_mut()) {
                for hb in arr.iter_mut() {
                    if hb.get("nodeId").and_then(|v| v.as_str()) == Some(node_id) {
                        if let Some(hm) = hb.as_object_mut() { hm.insert("name".to_string(), json!(trimmed)); }
                    }
                }
            }
        }
        map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
    }
    write_object_json(&dir, &val)?;
    Ok(trimmed.to_string())
}

pub fn duplicate_script_node(
    project_root: &Path,
    object_name: &str,
    node_id: &str,
) -> Result<NodeDef, String> {
    let (dir, mut val) = read_object_json(project_root, object_name)?;
    let mut nodes = extract_nodes(&val);
    let src = nodes
        .iter()
        .find(|n| n.id == node_id && n.kind == NodeKind::Script)
        .cloned()
        .ok_or_else(|| "Solo se pueden duplicar nodos Script".to_string())?;

    let new_id = unique_node_id(&nodes, "script");
    let new_name = unique_node_name(&nodes, &format!("{}_copia", src.name));
    let new_rel = format!("scripts/{}.blocks.json", new_id);
    let scripts_dir = dir.join("scripts");
    fs::create_dir_all(&scripts_dir).map_err(|e| format!("Error creando scripts/: {}", e))?;

    let src_path = dir.join(src.script_file());
    let dst_path = dir.join(&new_rel);
    if src_path.is_file() {
        fs::copy(&src_path, &dst_path)
            .map_err(|e| format!("Error duplicando script: {}", e))?;
    } else {
        fs::write(&dst_path, "{}\n").map_err(|e| format!("Error creando copia: {}", e))?;
    }

    let created = NodeDef { id: new_id, kind: NodeKind::Script, name: new_name, file: Some(new_rel) };
    nodes.push(created.clone());
    if let Some(map) = val.as_object_mut() {
        map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
    }
    write_object_json(&dir, &val)?;
    Ok(created)
}

pub fn delete_node(project_root: &Path, object_name: &str, node_id: &str) -> Result<String, String> {
    let (dir, mut val) = read_object_json(project_root, object_name)?;
    let mut nodes = extract_nodes(&val);
    let pos = nodes
        .iter()
        .position(|n| n.id == node_id)
        .ok_or_else(|| "Nodo no encontrado".to_string())?;
    let removed = nodes.remove(pos);

    match removed.kind {
        NodeKind::Hitbox => {
            let mut removed_extra = false;
            if let Some(arr) = val.get_mut("hitboxes").and_then(|v| v.as_array_mut()) {
                let before = arr.len();
                arr.retain(|hb| hb.get("nodeId").and_then(|v| v.as_str()) != Some(&removed.id));
                removed_extra = arr.len() < before;
            }
            if !removed_extra {
                if let Some(hb) = val.get_mut("hitbox").and_then(|v| v.as_object_mut()) {
                    hb.insert("shape".to_string(), json!("none"));
                }
            }
        }
        NodeKind::Costume => {
            let rml_path = dir.join("sprite.rml");
            if rml_path.is_file() { let _ = fs::remove_file(rml_path); }
            if let Some(map) = val.as_object_mut() {
                map.insert("costumes".to_string(), json!([]));
                map.insert("animations".to_string(), json!([]));
                map.insert("currentCostume".to_string(), json!(0));
            }
        }
        NodeKind::Script => {
            let rel = removed.script_file();
            let path = dir.join(rel);
            if rel == "blocks.json" {
                let _ = fs::write(&path, "{}\n");
            } else if path.is_file() {
                let _ = fs::remove_file(&path);
            }
        }
        NodeKind::Sound => {}
    }

    if let Some(map) = val.as_object_mut() {
        map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
    }
    write_object_json(&dir, &val)?;
    Ok(removed.name)
}


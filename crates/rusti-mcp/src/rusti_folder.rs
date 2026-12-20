use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const VALID_SHAPES: &[&str] = &["none", "box", "circle", "capsule", "pixel_perfect"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitboxDef {
    #[serde(default = "default_shape")]
    pub shape: String,
    #[serde(default = "default_dim")]
    pub width: f64,
    #[serde(default = "default_dim")]
    pub height: f64,
    #[serde(default = "default_radius")]
    pub radius: f64,
    #[serde(default)]
    pub offset_x: f64,
    #[serde(default)]
    pub offset_y: f64,
    #[serde(default)]
    pub is_trigger: bool,
    #[serde(default)]
    pub debug_visible: bool,
}

fn default_shape() -> String {
    "none".to_string()
}
fn default_dim() -> f64 {
    64.0
}
fn default_radius() -> f64 {
    32.0
}

impl Default for HitboxDef {
    fn default() -> Self {
        Self {
            shape: default_shape(),
            width: default_dim(),
            height: default_dim(),
            radius: default_radius(),
            offset_x: 0.0,
            offset_y: 0.0,
            is_trigger: false,
            debug_visible: false,
        }
    }
}

pub fn is_rusti_folder_project(root: &Path) -> bool {
    root.join("project.rusti.json").is_file()
}

fn read_json(path: &Path) -> Result<Value, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Error leyendo {}: {}", path.display(), e))?;
    serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en {}: {}", path.display(), e))
}

fn write_json(path: &Path, val: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Error creando directorio {}: {}", parent.display(), e))?;
    }
    let raw = serde_json::to_string_pretty(val)
        .map_err(|e| format!("Error serializando JSON: {}", e))?;
    fs::write(path, raw).map_err(|e| format!("Error escribiendo {}: {}", path.display(), e))
}

fn sanitize_folder_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if matches!(
            ch,
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
        ) || (ch as u32) < 32
        {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_end_matches(&['.', ' '][..]);
    if trimmed.is_empty() {
        "Sprite".to_string()
    } else {
        trimmed.to_string()
    }
}

fn list_object_dirs(root: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let manifest = read_json(&root.join("project.rusti.json"))?;
    let objects_root = root.join("objects");
    let mut dirs = Vec::new();

    if let Some(order) = manifest.get("objectsOrder").and_then(|v| v.as_array()) {
        for item in order {
            if let Some(name) = item.as_str() {
                let p = objects_root.join(name);
                if p.is_dir() {
                    dirs.push((name.to_string(), p));
                }
            }
        }
    }

    if dirs.is_empty() && objects_root.is_dir() {
        for entry in fs::read_dir(&objects_root)
            .map_err(|e| format!("Error leyendo objects/: {}", e))?
        {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    dirs.push((name.to_string(), path));
                }
            }
        }
        dirs.sort_by(|a, b| a.0.cmp(&b.0));
    }

    Ok(dirs)
}

fn find_object_dir(root: &Path, object_id: &str) -> Result<(String, PathBuf), String> {
    let target_lower = object_id.to_lowercase();
    for (folder_name, dir) in list_object_dirs(root)? {
        if folder_name.to_lowercase() == target_lower {
            return Ok((folder_name, dir));
        }
        let obj_path = dir.join("object.json");
        if obj_path.is_file() {
            if let Ok(obj) = read_json(&obj_path) {
                if let Some(name) = obj.get("name").and_then(|v| v.as_str()) {
                    if name.to_lowercase() == target_lower {
                        return Ok((folder_name, dir));
                    }
                }
            }
        }
    }
    Err(format!("Objeto '{}' no encontrado en objects/", object_id))
}

fn count_blocks(blocks_val: &Value) -> usize {
    blocks_val
        .as_object()
        .map(|m| m.len())
        .unwrap_or(0)
}

pub fn handle_folder_tool(name: &str, args: &Value, root: &Path) -> Result<Value, String> {
    match name {
        "project_info" => {
            let manifest = read_json(&root.join("project.rusti.json"))?;
            let dirs = list_object_dirs(root)?;
            let mut total_blocks = 0usize;
            let mut active_hitboxes = 0usize;
            let mut pixel_perfect_objects = Vec::new();

            for (folder_name, dir) in &dirs {
                let obj_path = dir.join("object.json");
                if let Ok(obj) = read_json(&obj_path) {
                    let shape = obj
                        .get("hitbox")
                        .and_then(|h| h.get("shape"))
                        .and_then(|s| s.as_str())
                        .unwrap_or("none");
                    if shape != "none" {
                        active_hitboxes += 1;
                    }
                    if shape == "pixel_perfect" {
                        let obj_name = obj
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(folder_name);
                        pixel_perfect_objects.push(obj_name.to_string());
                    }
                }
                let blocks_path = dir.join("blocks.json");
                if blocks_path.is_file() {
                    if let Ok(b) = read_json(&blocks_path) {
                        total_blocks += count_blocks(&b);
                    }
                }
            }

            let mut tilemap_count = 0usize;
            let tilemaps_root = root.join("tilemaps");
            if tilemaps_root.is_dir() {
                if let Ok(entries) = fs::read_dir(&tilemaps_root) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_lowercase();
                        if name.ends_with(".tilemap.json") {
                            tilemap_count += 1;
                        }
                    }
                }
            }

            Ok(json!({
                "format": "rusti-project",
                "root": root,
                "manifest": manifest,
                "object_count": dirs.len(),
                "total_blocks": total_blocks,
                "tilemap_count": tilemap_count,
                "active_hitboxes": active_hitboxes,
                "pixel_perfect_objects": pixel_perfect_objects
            }))
        }
        "list_scenes" => {
            let dirs = list_object_dirs(root)?;
            let names: Vec<String> = dirs.into_iter().map(|(n, _)| n).collect();
            Ok(json!({
                "scenes": [{
                    "id": "Stage",
                    "name": "Stage",
                    "objects": names
                }]
            }))
        }
        "list_objects" => {
            let folder_filter = args.get("folder").and_then(|v| v.as_str());
            let mut out = Vec::new();
            for (folder_name, dir) in list_object_dirs(root)? {
                let obj_path = dir.join("object.json");
                if !obj_path.is_file() {
                    continue;
                }
                let obj = read_json(&obj_path)?;
                let obj_folder = obj.get("folder").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(f) = folder_filter {
                    if obj_folder != f {
                        continue;
                    }
                }
                let blocks_count = dir
                    .join("blocks.json")
                    .is_file()
                    .then(|| read_json(&dir.join("blocks.json")).ok())
                    .flatten()
                    .map(|b| count_blocks(&b))
                    .unwrap_or(0);
                out.push(json!({
                    "id": folder_name,
                    "name": obj.get("name").cloned().unwrap_or(json!(folder_name)),
                    "isStage": obj.get("isStage").cloned().unwrap_or(json!(false)),
                    "folder": obj_folder,
                    "x": obj.get("x").cloned().unwrap_or(json!(0)),
                    "y": obj.get("y").cloned().unwrap_or(json!(0)),
                    "hitbox": obj.get("hitbox").cloned().unwrap_or_else(|| json!({"shape": "none"})),
                    "costume_count": obj.get("costumes").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0),
                    "sound_count": obj.get("sounds").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0),
                    "block_count": blocks_count
                }));
            }
            Ok(json!({ "objects": out }))
        }
        "read_object" => {
            let object_id = args
                .get("object_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: object_id")?;
            let (_name, dir) = find_object_dir(root, object_id)?;
            read_json(&dir.join("object.json"))
        }
        "read_script" => {
            let object_id = args
                .get("object_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: object_id")?;
            let (_name, dir) = find_object_dir(root, object_id)?;
            let blocks_path = dir.join("blocks.json");
            if blocks_path.is_file() {
                read_json(&blocks_path)
            } else {
                Ok(json!({}))
            }
        }
        "search_project" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let mut hits = Vec::new();

            for (folder_name, dir) in list_object_dirs(root)? {
                let obj_path = dir.join("object.json");
                let obj = if obj_path.is_file() {
                    read_json(&obj_path)?
                } else {
                    json!({})
                };
                let obj_name = obj
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&folder_name);
                let obj_folder = obj.get("folder").and_then(|v| v.as_str()).unwrap_or("");

                if query.is_empty()
                    || obj_name.to_lowercase().contains(&query)
                    || folder_name.to_lowercase().contains(&query)
                    || obj_folder.to_lowercase().contains(&query)
                {
                    hits.push(json!({
                        "kind": "object",
                        "object": obj_name,
                        "title": obj_name,
                        "subtitle": format!("Carpeta: {}", if obj_folder.is_empty() { "Raíz" } else { obj_folder }),
                        "block_id": Value::Null
                    }));
                }

                if !query.is_empty() {
                    if let Some(vars) = obj.get("variables").and_then(|v| v.as_object()) {
                        for (_vid, vdata) in vars {
                            if let Some(vname) = vdata
                                .as_array()
                                .and_then(|a| a.first())
                                .and_then(|s| s.as_str())
                            {
                                if vname.to_lowercase().contains(&query) {
                                    hits.push(json!({
                                        "kind": "variable",
                                        "object": obj_name,
                                        "title": vname,
                                        "subtitle": format!("Variable en {}", obj_name),
                                        "block_id": Value::Null
                                    }));
                                }
                            }
                        }
                    }

                    if let Some(bcasts) = obj.get("broadcasts").and_then(|v| v.as_object()) {
                        for (_bid, bname) in bcasts {
                            if let Some(s) = bname.as_str() {
                                if s.to_lowercase().contains(&query) {
                                    hits.push(json!({
                                        "kind": "broadcast",
                                        "object": obj_name,
                                        "title": s,
                                        "subtitle": format!("Mensaje en {}", obj_name),
                                        "block_id": Value::Null
                                    }));
                                }
                            }
                        }
                    }

                    let blocks_path = dir.join("blocks.json");
                    if blocks_path.is_file() {
                        let blocks_val = read_json(&blocks_path)?;
                        if let Some(blocks_map) = blocks_val.as_object() {
                            for (block_id, block) in blocks_map {
                                let serialized = block.to_string().to_lowercase();
                                if serialized.contains(&query) {
                                    let opcode = block
                                        .get("opcode")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("block");
                                    hits.push(json!({
                                        "kind": "block",
                                        "object": obj_name,
                                        "title": opcode,
                                        "subtitle": format!("Bloque {} en {}", block_id, obj_name),
                                        "block_id": block_id
                                    }));
                                }
                            }
                        }
                    }
                }
            }

            Ok(json!({
                "query": query,
                "count": hits.len(),
                "hits": hits
            }))
        }
        "update_hitbox" => {
            let object_id = args
                .get("object_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: object_id")?;
            let hitbox_val = args
                .get("hitbox")
                .cloned()
                .ok_or("Missing required argument: hitbox")?;
            let hitbox: HitboxDef = serde_json::from_value(hitbox_val)
                .map_err(|e| format!("Hitbox inválida: {}", e))?;

            if !VALID_SHAPES.contains(&hitbox.shape.as_str()) {
                return Err(format!(
                    "Forma de hitbox inválida '{}'. Valores permitidos: {:?}",
                    hitbox.shape, VALID_SHAPES
                ));
            }

            let (_folder_name, dir) = find_object_dir(root, object_id)?;
            let obj_path = dir.join("object.json");
            let mut obj = read_json(&obj_path)?;
            let map = obj
                .as_object_mut()
                .ok_or("object.json debe ser un objeto JSON")?;
            map.insert(
                "hitbox".to_string(),
                serde_json::to_value(&hitbox).map_err(|e| e.to_string())?,
            );
            write_json(&obj_path, &obj)?;

            let warning = if hitbox.shape == "pixel_perfect" {
                Some("Advertencia: Pixel-Perfect consume más CPU que formas geométricas (box/circle/capsule).")
            } else {
                None
            };

            Ok(json!({
                "status": "updated",
                "object_id": object_id,
                "hitbox": hitbox,
                "warning": warning
            }))
        }
        "upsert_object" => {
            let obj_val = args
                .get("object")
                .cloned()
                .ok_or("Missing required argument: object")?;
            let obj_name = obj_val
                .get("name")
                .or_else(|| obj_val.get("id"))
                .and_then(|v| v.as_str())
                .ok_or("El objeto debe incluir 'name'")?;
            let folder_name = sanitize_folder_name(obj_name);
            let obj_dir = root.join("objects").join(&folder_name);
            fs::create_dir_all(obj_dir.join("costumes")).map_err(|e| e.to_string())?;
            fs::create_dir_all(obj_dir.join("sounds")).map_err(|e| e.to_string())?;

            let mut to_save = obj_val.clone();
            if let Some(m) = to_save.as_object_mut() {
                if !m.contains_key("hitbox") {
                    m.insert("hitbox".to_string(), serde_json::to_value(HitboxDef::default()).unwrap());
                }
            }
            write_json(&obj_dir.join("object.json"), &to_save)?;
            let blocks_path = obj_dir.join("blocks.json");
            if !blocks_path.is_file() {
                write_json(&blocks_path, &json!({}))?;
            }

            let manifest_path = root.join("project.rusti.json");
            let mut manifest = read_json(&manifest_path)?;
            if let Some(order) = manifest
                .as_object_mut()
                .and_then(|m| m.get_mut("objectsOrder"))
                .and_then(|v| v.as_array_mut())
            {
                if !order.iter().any(|x| x.as_str() == Some(&folder_name)) {
                    order.push(json!(folder_name));
                }
            } else if let Some(m) = manifest.as_object_mut() {
                m.insert("objectsOrder".to_string(), json!([folder_name]));
            }
            write_json(&manifest_path, &manifest)?;

            Ok(json!({ "status": "saved", "object_id": folder_name }))
        }
        "upsert_script" => {
            let object_id = args
                .get("object_id")
                .or_else(|| args.get("script").and_then(|s| s.get("object_id")))
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: object_id")?;
            let blocks = args
                .get("blocks")
                .or_else(|| args.get("script"))
                .cloned()
                .unwrap_or_else(|| Value::Object(Map::new()));
            let (_name, dir) = find_object_dir(root, object_id)?;
            write_json(&dir.join("blocks.json"), &blocks)?;
            Ok(json!({
                "status": "saved",
                "object_id": object_id,
                "block_count": count_blocks(&blocks)
            }))
        }
        "delete_object" => {
            let object_id = args
                .get("object_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: object_id")?;
            let (folder_name, dir) = find_object_dir(root, object_id)?;
            fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;

            let manifest_path = root.join("project.rusti.json");
            let mut manifest = read_json(&manifest_path)?;
            if let Some(order) = manifest
                .as_object_mut()
                .and_then(|m| m.get_mut("objectsOrder"))
                .and_then(|v| v.as_array_mut())
            {
                order.retain(|x| x.as_str() != Some(&folder_name));
            }
            write_json(&manifest_path, &manifest)?;

            Ok(json!({ "removed": true, "object_id": folder_name }))
        }
        "list_tilemaps" => {
            let tilemaps_root = root.join("tilemaps");
            let mut list = Vec::new();
            if tilemaps_root.is_dir() {
                let mut entries: Vec<_> = fs::read_dir(&tilemaps_root)
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .collect();
                entries.sort_by_key(|e| e.file_name());
                for entry in entries {
                    let path = entry.path();
                    let fname = entry.file_name().to_string_lossy().to_string();
                    if !fname.to_lowercase().ends_with(".tilemap.json") {
                        continue;
                    }
                    let tm = read_json(&path)?;
                    let mut filled_tiles = 0usize;
                    let mut layer_names = Vec::new();
                    if let Some(layers) = tm.get("layers").and_then(|v| v.as_array()) {
                        for l in layers {
                            if let Some(n) = l.get("name").or_else(|| l.get("id")).and_then(|v| v.as_str()) {
                                layer_names.push(n.to_string());
                            }
                            if let Some(data) = l.get("data").and_then(|v| v.as_array()) {
                                filled_tiles += data
                                    .iter()
                                    .filter(|x| x.as_i64().unwrap_or(0) > 0)
                                    .count();
                            }
                        }
                    }
                    list.push(json!({
                        "file": fname,
                        "name": tm.get("name").cloned().unwrap_or(json!(fname.trim_end_matches(".tilemap.json"))),
                        "cols": tm.get("cols").cloned().unwrap_or(json!(0)),
                        "rows": tm.get("rows").cloned().unwrap_or(json!(0)),
                        "tileSize": tm.get("tileSize").cloned().unwrap_or(json!(32)),
                        "layers": layer_names,
                        "filled_tiles": filled_tiles
                    }));
                }
            }
            Ok(json!({ "tilemaps": list }))
        }
        "read_tilemap" => {
            let tm_name = args
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or("Missing required argument: name")?;
            let safe = sanitize_folder_name(tm_name.trim_end_matches(".tilemap.json"));
            let path = root.join("tilemaps").join(format!("{}.tilemap.json", safe));
            if !path.is_file() {
                return Err(format!("Tilemap '{}' no encontrado en tilemaps/", tm_name));
            }
            read_json(&path)
        }
        "upsert_tilemap" => {
            let tm = args
                .get("tilemap")
                .cloned()
                .ok_or("Missing required argument: tilemap")?;
            let tm_name = tm
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or("El tilemap debe incluir 'name'")?;
            let safe = sanitize_folder_name(tm_name);
            let path = root.join("tilemaps").join(format!("{}.tilemap.json", safe));
            write_json(&path, &tm)?;
            Ok(json!({ "status": "saved", "name": safe, "file": format!("{}.tilemap.json", safe) }))
        }
        "validate_project" => {
            let mut issues = Vec::new();
            let dirs = list_object_dirs(root)?;
            if dirs.is_empty() {
                issues.push(json!({
                    "severity": "warning",
                    "code": "NO_OBJECTS",
                    "message": "El proyecto no tiene objetos en objects/."
                }));
            }

            for (folder_name, dir) in &dirs {
                let obj_path = dir.join("object.json");
                if !obj_path.is_file() {
                    issues.push(json!({
                        "severity": "error",
                        "code": "MISSING_OBJECT_JSON",
                        "object": folder_name,
                        "message": format!("Falta object.json en objects/{}", folder_name)
                    }));
                    continue;
                }
                let obj = match read_json(&obj_path) {
                    Ok(v) => v,
                    Err(e) => {
                        issues.push(json!({
                            "severity": "error",
                            "code": "INVALID_OBJECT_JSON",
                            "object": folder_name,
                            "message": e
                        }));
                        continue;
                    }
                };

                let is_stage = obj
                    .get("isStage")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let costumes_len = obj
                    .get("costumes")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                if is_stage && costumes_len == 0 {
                    issues.push(json!({
                        "severity": "error",
                        "code": "STAGE_NO_BACKDROP",
                        "object": folder_name,
                        "message": "Stage debe tener al menos 1 fondo en costumes[] para cargar en el editor."
                    }));
                }

                if let Some(costumes) = obj.get("costumes").and_then(|v| v.as_array()) {
                    for c in costumes {
                        if let Some(file) = c.get("file").and_then(|v| v.as_str()) {
                            if !dir.join(file).is_file() {
                                issues.push(json!({
                                    "severity": "error",
                                    "code": "MISSING_COSTUME_FILE",
                                    "object": folder_name,
                                    "message": format!("Disfraz faltante: objects/{}/{}", folder_name, file)
                                }));
                            }
                        }
                    }
                }

                if let Some(sounds) = obj.get("sounds").and_then(|v| v.as_array()) {
                    for s in sounds {
                        if let Some(file) = s.get("file").and_then(|v| v.as_str()) {
                            if !dir.join(file).is_file() {
                                issues.push(json!({
                                    "severity": "error",
                                    "code": "MISSING_SOUND_FILE",
                                    "object": folder_name,
                                    "message": format!("Sonido faltante: objects/{}/{}", folder_name, file)
                                }));
                            }
                        }
                    }
                }

                if let Some(shape) = obj
                    .get("hitbox")
                    .and_then(|h| h.get("shape"))
                    .and_then(|s| s.as_str())
                {
                    if shape == "pixel_perfect" {
                        issues.push(json!({
                            "severity": "warning",
                            "code": "PIXEL_PERFECT_PERF",
                            "object": folder_name,
                            "message": format!("El objeto '{}' usa hitbox pixel_perfect; puede reducir rendimiento.", folder_name)
                        }));
                    } else if !VALID_SHAPES.contains(&shape) {
                        issues.push(json!({
                            "severity": "error",
                            "code": "INVALID_HITBOX_SHAPE",
                            "object": folder_name,
                            "message": format!("Forma de hitbox desconocida '{}' en '{}'.", shape, folder_name)
                        }));
                    }
                }

                let blocks_path = dir.join("blocks.json");
                if blocks_path.is_file() {
                    if let Err(e) = read_json(&blocks_path) {
                        issues.push(json!({
                            "severity": "error",
                            "code": "INVALID_BLOCKS_JSON",
                            "object": folder_name,
                            "message": e
                        }));
                    }
                }
            }

            let tilemaps_root = root.join("tilemaps");
            if tilemaps_root.is_dir() {
                if let Ok(entries) = fs::read_dir(&tilemaps_root) {
                    for entry in entries.flatten() {
                        let fname = entry.file_name().to_string_lossy().to_string();
                        if fname.to_lowercase().ends_with(".tilemap.json") {
                            if let Err(e) = read_json(&entry.path()) {
                                issues.push(json!({
                                    "severity": "error",
                                    "code": "INVALID_TILEMAP_JSON",
                                    "tilemap": fname,
                                    "message": e
                                }));
                            }
                        }
                    }
                }
            }

            let valid = issues
                .iter()
                .all(|i| i.get("severity").and_then(|s| s.as_str()) != Some("error"));

            Ok(json!({
                "valid": valid,
                "issue_count": issues.len(),
                "issues": issues
            }))
        }
        "simulate_steps" => {
            let steps = args
                .get("steps")
                .and_then(|v| v.as_u64())
                .unwrap_or(60)
                .clamp(1, 6000) as usize;
            let dt = args
                .get("dt")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0 / 60.0)
                .clamp(0.0001, 0.1) as f32;
            let mut engine = rusti_player::RustiEngine::load_from_folder(root)?;
            engine.start_green_flag();
            for _ in 0..steps {
                engine.step(dt);
            }
            Ok(engine.snapshot_json())
        }
        other => Err(format!("Unknown tool: {}", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn loads_searches_updates_hitbox_and_warns_pixel_perfect() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("rusti_mcp_folder_test_{}", stamp));
        let dango_dir = tmp.join("objects").join("Dango");
        fs::create_dir_all(dango_dir.join("costumes")).unwrap();
        fs::write(dango_dir.join("costumes").join("dango.svg"), "<svg/>").unwrap();

        write_json(
            &tmp.join("project.rusti.json"),
            &json!({
                "format": "rusti-project",
                "formatVersion": 1,
                "name": "Test Folder",
                "objectsOrder": ["Dango"]
            }),
        )
        .unwrap();

        write_json(
            &dango_dir.join("object.json"),
            &json!({
                "name": "Dango",
                "isStage": false,
                "folder": "Jugador",
                "hitbox": { "shape": "none", "width": 64, "height": 64, "radius": 32, "offsetX": 0, "offsetY": 0, "isTrigger": false },
                "variables": { "v1": ["velocidad", 5] },
                "costumes": [{ "name": "dango", "dataFormat": "svg", "file": "costumes/dango.svg" }],
                "sounds": []
            }),
        )
        .unwrap();

        write_json(
            &dango_dir.join("blocks.json"),
            &json!({
                "b1": { "opcode": "motion_movesteps", "inputs": {} }
            }),
        )
        .unwrap();

        assert!(is_rusti_folder_project(&tmp));

        let info = handle_folder_tool("project_info", &json!({}), &tmp).unwrap();
        assert_eq!(info["object_count"], 1);
        assert_eq!(info["total_blocks"], 1);
        assert_eq!(info["active_hitboxes"], 0);

        let hits = handle_folder_tool("search_project", &json!({"query": "movesteps"}), &tmp).unwrap();
        assert_eq!(hits["count"], 1);

        let upd = handle_folder_tool(
            "update_hitbox",
            &json!({
                "object_id": "Dango",
                "hitbox": { "shape": "pixel_perfect" }
            }),
            &tmp,
        )
        .unwrap();
        assert_eq!(upd["status"], "updated");
        assert!(upd["warning"].is_string());

        let val = handle_folder_tool("validate_project", &json!({}), &tmp).unwrap();
        assert_eq!(val["valid"], true);
        assert_eq!(val["issue_count"], 1);
        assert_eq!(val["issues"][0]["code"], "PIXEL_PERFECT_PERF");

        let up_tm = handle_folder_tool(
            "upsert_tilemap",
            &json!({
                "tilemap": {
                    "name": "mapa_test",
                    "cols": 2,
                    "rows": 2,
                    "tileSize": 32,
                    "layers": [{ "id": "colision", "name": "Colisión", "visible": true, "solid": true, "data": [1, 0, 1, 1] }]
                }
            }),
            &tmp,
        )
        .unwrap();
        assert_eq!(up_tm["status"], "saved");

        let list_tm = handle_folder_tool("list_tilemaps", &json!({}), &tmp).unwrap();
        assert_eq!(list_tm["tilemaps"].as_array().unwrap().len(), 1);
        assert_eq!(list_tm["tilemaps"][0]["filled_tiles"], 3);

        let read_tm = handle_folder_tool("read_tilemap", &json!({"name": "mapa_test"}), &tmp).unwrap();
        assert_eq!(read_tm["cols"], 2);

        let sim = handle_folder_tool(
            "simulate_steps",
            &json!({ "steps": 1, "dt": 1.0 / 60.0 }),
            &tmp,
        )
        .unwrap();
        assert_eq!(sim["ticks"], 1);
        assert_eq!(sim["sprites"][0]["name"], "Dango");

        let _ = fs::remove_dir_all(&tmp);
    }
}


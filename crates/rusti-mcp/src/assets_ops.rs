//! Modern v0.4.7c asset CRUD handlers: settings, rooms, tilemaps, sounds, fonts, RML sprites & frames.

use crate::font_bake::{bake_and_save_font, delete_font_files, list_fonts_json};
use crate::fs_util::{
    find_object_dir, is_safe_rel_path, read_json, remove_manifest_order, sanitize_name,
    upsert_manifest_order, write_bytes_atomic, write_json_atomic, write_text_atomic,
};
use rusti_player::rooms::RoomDef;
use rusti_player::sounds::{normalize_sound_folder, sanitize_sound_key, SoundAsset};
use rusti_player::{parse_rml, serialize_rml, NodeDef, NodeKind, RmlCategory, RmlSprite, TilemapData};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub fn update_project_settings(root: &Path, args: &Value) -> Result<Value, String> {
    let manifest_path = root.join("project.rusti.json");
    let mut manifest = read_json(&manifest_path)?;
    let map = manifest.as_object_mut().ok_or("project.rusti.json debe ser un objeto")?;
    if let Some(name) = args.get("name").and_then(Value::as_str) {
        map.insert("name".to_string(), json!(name.trim()));
    }
    if let Some(settings) = args.get("settings").and_then(Value::as_object) {
        let target = map.entry("settings".to_string()).or_insert_with(|| json!({}));
        let tm = target.as_object_mut().ok_or("settings debe ser un objeto")?;
        for (k, v) in settings {
            match k.as_str() {
                "stageWidth" | "stageHeight" => {
                    let n = v.as_u64().ok_or_else(|| format!("{} debe ser entero", k))?.clamp(160, 4096);
                    tm.insert(k.clone(), json!(n));
                }
                "targetFps" => {
                    let n = v.as_u64().ok_or("targetFps debe ser entero")?.clamp(1, 300);
                    tm.insert(k.clone(), json!(n));
                }
                "smoothTextures" | "vsync" | "fullscreen" | "debugMode" => {
                    let b = v.as_bool().ok_or_else(|| format!("{} debe ser booleano", k))?;
                    tm.insert(k.clone(), json!(b));
                }
                "fpsMode" => { tm.insert(k.clone(), v.clone()); }
                _ => { tm.insert(k.clone(), v.clone()); }
            }
        }
    }
    for key in ["events", "roomsOrder", "foldersOrder", "objectsOrder"] {
        if let Some(arr) = args.get(key) {
            if !arr.is_array() { return Err(format!("{} debe ser un array", key)); }
            map.insert(key.to_string(), arr.clone());
        }
    }
    if let Some(init) = args.get("initialRoom") {
        if init.is_null() || init.as_str() == Some("") {
            map.remove("initialRoom");
        } else if let Some(s) = init.as_str() {
            map.insert("initialRoom".to_string(), json!(s.trim()));
        }
    }
    write_json_atomic(&manifest_path, &manifest)?;
    Ok(json!({ "status": "updated", "manifest": manifest }))
}

pub fn list_rooms(root: &Path) -> Result<Value, String> {
    let manifest = read_json(&root.join("project.rusti.json"))?;
    let order: Vec<String> = manifest.get("roomsOrder").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let initial = manifest.get("initialRoom").and_then(Value::as_str).map(str::to_string);
    let rooms = rusti_player::rooms::load_rooms_from_folder(root, &order)?;
    let list: Vec<Value> = rooms.into_iter().map(|r| json!({
        "name": r.name, "width": r.width, "height": r.height,
        "clampCamera": r.clamp_camera, "backgroundColor": r.background_color,
        "layer_count": r.layers.len(),
        "layers": r.layers.iter().map(|l| json!({ "name": l.name, "depth": l.depth, "visible": l.visible })).collect::<Vec<_>>()
    })).collect();
    Ok(json!({ "initialRoom": initial, "rooms": list }))
}

pub fn read_room(root: &Path, args: &Value) -> Result<Value, String> {
    let name = args.get("name").and_then(Value::as_str).ok_or("Missing required argument: name")?;
    let safe = sanitize_name(name.trim_end_matches(".room.json"), "sala_1");
    let path = root.join("rooms").join(format!("{}.room.json", safe));
    if !path.is_file() { return Err(format!("Sala '{}' no encontrada en rooms/", name)); }
    read_json(&path)
}

pub fn upsert_room(root: &Path, args: &Value) -> Result<Value, String> {
    let val = args.get("room").cloned().ok_or("Missing required argument: room")?;
    let mut room: RoomDef = serde_json::from_value(val).map_err(|e| format!("RoomDef inválido: {}", e))?;
    room.name = sanitize_name(&room.name, "sala_1");
    room.width = room.width.clamp(160, 4096);
    room.height = room.height.clamp(160, 4096);
    let path = root.join("rooms").join(format!("{}.room.json", room.name));
    write_json_atomic(&path, &serde_json::to_value(&room).map_err(|e| e.to_string())?)?;

    let manifest_path = root.join("project.rusti.json");
    let mut manifest = read_json(&manifest_path)?;
    upsert_manifest_order(&mut manifest, "roomsOrder", &room.name);
    if args.get("set_initial").and_then(Value::as_bool) == Some(true)
        || manifest.get("initialRoom").and_then(Value::as_str).is_none_or(|s| s.trim().is_empty())
    {
        if let Some(m) = manifest.as_object_mut() { m.insert("initialRoom".to_string(), json!(room.name)); }
    }
    write_json_atomic(&manifest_path, &manifest)?;
    Ok(json!({ "status": "saved", "name": room.name, "file": format!("rooms/{}.room.json", room.name) }))
}

pub fn delete_room(root: &Path, args: &Value) -> Result<Value, String> {
    let name = args.get("name").and_then(Value::as_str).ok_or("Missing required argument: name")?;
    let safe = sanitize_name(name.trim_end_matches(".room.json"), "sala_1");
    let path = root.join("rooms").join(format!("{}.room.json", safe));
    let removed = if path.is_file() { fs::remove_file(&path).map_err(|e| e.to_string())?; true } else { false };
    let manifest_path = root.join("project.rusti.json");
    let mut manifest = read_json(&manifest_path)?;
    remove_manifest_order(&mut manifest, "roomsOrder", &safe);
    if manifest.get("initialRoom").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case(&safe)) {
        if let Some(m) = manifest.as_object_mut() { m.remove("initialRoom"); }
    }
    write_json_atomic(&manifest_path, &manifest)?;
    Ok(json!({ "removed": removed, "name": safe }))
}

pub fn list_tilemaps(root: &Path) -> Result<Value, String> {
    let dir = root.join("tilemaps");
    let mut list = Vec::new();
    if dir.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let fname = e.file_name().to_string_lossy().to_string();
            if !fname.to_lowercase().ends_with(".tilemap.json") { continue; }
            let val = read_json(&e.path())?;
            let tm: TilemapData = serde_json::from_value(val).map_err(|er| format!("{}: {}", fname, er))?;
            let filled: usize = tm.layers.iter().flat_map(|l| l.data.iter()).filter(|&&v| v > 0).count();
            list.push(json!({
                "file": fname, "name": tm.name, "cols": tm.cols, "rows": tm.rows,
                "tileSize": tm.tile_size, "tileset": tm.tileset, "solidTiles": tm.solid_tiles,
                "layers": tm.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>(),
                "has_transforms": tm.layers.iter().any(|l| !l.transforms.is_empty()),
                "filled_tiles": filled
            }));
        }
    }
    Ok(json!({ "tilemaps": list }))
}

pub fn read_tilemap(root: &Path, args: &Value) -> Result<Value, String> {
    let tm_name = args.get("name").and_then(Value::as_str).ok_or("Missing required argument: name")?;
    let safe = sanitize_name(tm_name.trim_end_matches(".tilemap.json"), "mapa_1");
    let path = root.join("tilemaps").join(format!("{}.tilemap.json", safe));
    if !path.is_file() { return Err(format!("Tilemap '{}' no encontrado en tilemaps/", tm_name)); }
    read_json(&path)
}

pub fn upsert_tilemap(root: &Path, args: &Value) -> Result<Value, String> {
    let val = args.get("tilemap").cloned().ok_or("Missing required argument: tilemap")?;
    let mut tm: TilemapData = serde_json::from_value(val).map_err(|e| format!("TilemapData inválido: {}", e))?;
    tm.name = sanitize_name(&tm.name, "mapa_1");
    tm.cols = tm.cols.clamp(1, 512);
    tm.rows = tm.rows.clamp(1, 512);
    if !tm.tile_size.is_finite() || tm.tile_size <= 0.0 { tm.tile_size = 32.0; }
    let path = root.join("tilemaps").join(format!("{}.tilemap.json", tm.name));
    write_json_atomic(&path, &serde_json::to_value(&tm).map_err(|e| e.to_string())?)?;
    Ok(json!({ "status": "saved", "name": tm.name, "file": format!("tilemaps/{}.tilemap.json", tm.name) }))
}

pub fn delete_tilemap(root: &Path, args: &Value) -> Result<Value, String> {
    let name = args.get("name").and_then(Value::as_str).ok_or("Missing required argument: name")?;
    let safe = sanitize_name(name.trim_end_matches(".tilemap.json"), "mapa_1");
    let path = root.join("tilemaps").join(format!("{}.tilemap.json", safe));
    let removed = if path.is_file() { fs::remove_file(&path).map_err(|e| e.to_string())?; true } else { false };
    Ok(json!({ "removed": removed, "name": safe }))
}

pub fn list_sounds(root: &Path) -> Result<Value, String> {
    let manifest = read_json(&root.join("project.rusti.json"))?;
    let sounds = manifest.get("sounds").cloned().unwrap_or_else(|| json!([]));
    Ok(json!({ "sounds": sounds }))
}

pub fn upsert_sound(root: &Path, args: &Value) -> Result<Value, String> {
    let raw_key = args.get("key").and_then(Value::as_str).ok_or("Missing required argument: key")?;
    let key = sanitize_sound_key(raw_key);
    let folder = normalize_sound_folder(args.get("folder").and_then(Value::as_str).unwrap_or(""));
    let mut rel_file = args.get("file").and_then(Value::as_str).unwrap_or("").trim().replace('\\', "/");

    if let Some(src_raw) = args.get("source_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        let src = Path::new(src_raw);
        if !src.is_file() { return Err(format!("Archivo de audio no encontrado: {}", src.display())); }
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("wav").to_ascii_lowercase();
        if !matches!(ext.as_str(), "wav" | "ogg" | "mp3") {
            return Err("Formato no soportado por AudioEngine (usa .wav, .ogg o .mp3)".to_string());
        }
        let fname = format!("{}.{}", key, ext);
        rel_file = if folder.is_empty() { fname } else { format!("{}/{}", folder, fname) };
        let bytes = fs::read(src).map_err(|e| format!("Error leyendo {}: {}", src.display(), e))?;
        write_bytes_atomic(&root.join("sounds").join(&rel_file), &bytes)?;
    } else if !rel_file.is_empty() && !is_safe_rel_path(&rel_file) {
        return Err(format!("Ruta de sonido insegura '{}'", rel_file));
    }

    let asset = SoundAsset {
        key: key.clone(),
        file: rel_file,
        folder,
        volume: args.get("volume").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        pitch: args.get("pitch").and_then(Value::as_f64).unwrap_or(1.0),
        looping: args.get("looping").and_then(Value::as_bool).unwrap_or(false),
        object: args.get("object").and_then(Value::as_str).map(str::to_string),
        stream: args.get("stream").and_then(Value::as_bool),
        bpm: args.get("bpm").and_then(Value::as_f64).unwrap_or(0.0),
        offset_ms: args.get("offset_ms").and_then(Value::as_f64).unwrap_or(0.0),
        duration_secs: args.get("duration_secs").and_then(Value::as_f64),
    }.clamped();

    let manifest_path = root.join("project.rusti.json");
    let mut manifest = read_json(&manifest_path)?;
    let arr = manifest.as_object_mut().ok_or("project.rusti.json debe ser objeto")?
        .entry("sounds".to_string()).or_insert_with(|| json!([])).as_array_mut().ok_or("sounds debe ser array")?;
    let val = serde_json::to_value(&asset).map_err(|e| e.to_string())?;
    if let Some(pos) = arr.iter().position(|e| e.get("key").and_then(Value::as_str).is_some_and(|k| k.eq_ignore_ascii_case(&key))) {
        arr[pos] = val;
    } else {
        arr.push(val);
    }
    write_json_atomic(&manifest_path, &manifest)?;
    Ok(json!({ "status": "saved", "sound": asset }))
}

pub fn delete_sound(root: &Path, args: &Value) -> Result<Value, String> {
    let key = args.get("key").and_then(Value::as_str).ok_or("Missing required argument: key")?;
    let manifest_path = root.join("project.rusti.json");
    let mut manifest = read_json(&manifest_path)?;
    let mut removed = false;
    if let Some(arr) = manifest.as_object_mut().and_then(|m| m.get_mut("sounds")).and_then(Value::as_array_mut) {
        let before = arr.len();
        arr.retain(|e| !e.get("key").and_then(Value::as_str).is_some_and(|k| k.eq_ignore_ascii_case(key)));
        removed = arr.len() != before;
    }
    write_json_atomic(&manifest_path, &manifest)?;
    Ok(json!({ "removed": removed, "key": key }))
}

pub fn list_fonts(root: &Path) -> Result<Value, String> {
    Ok(json!({ "fonts": list_fonts_json(root) }))
}

pub fn upsert_font(root: &Path, args: &Value) -> Result<Value, String> {
    let src = args.get("source_path").and_then(Value::as_str).ok_or("Missing required argument: source_path")?;
    let name = args.get("name").and_then(Value::as_str).ok_or("Missing required argument: name")?;
    let size_px = args.get("size_px").and_then(Value::as_f64).unwrap_or(24.0) as f32;
    let smooth = args.get("smooth").and_then(Value::as_bool).unwrap_or(false);
    bake_and_save_font(root, Path::new(src), name, size_px, smooth)
}

pub fn delete_font(root: &Path, args: &Value) -> Result<Value, String> {
    let name = args.get("name").and_then(Value::as_str).ok_or("Missing required argument: name")?;
    let removed = delete_font_files(root, name)?;
    Ok(json!({ "removed": removed, "name": name }))
}

pub fn ensure_sprite_node(dir: &Path) -> Result<(), String> {
    let obj_path = dir.join("object.json");
    if !obj_path.is_file() { return Ok(()); }
    let mut obj = read_json(&obj_path)?;
    let Some(map) = obj.as_object_mut() else { return Ok(()) };
    let mut nodes: Vec<NodeDef> = map.get("nodes")
        .and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    if !nodes.iter().any(|n| n.kind == NodeKind::Costume) {
        nodes.push(NodeDef { id: "costume_main".into(), kind: NodeKind::Costume, name: "Sprite".into(), file: None });
        map.insert("nodes".to_string(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
        write_json_atomic(&obj_path, &obj)?;
    }
    Ok(())
}

pub fn read_sprite_rml(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let (folder, dir) = find_object_dir(root, object_id)?;
    let path = dir.join("sprite.rml");
    if !path.is_file() { return Err(format!("'{}' no tiene sprite.rml", folder)); }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let doc = parse_rml(&raw)?;
    Ok(json!({
        "object_id": folder, "version": doc.version, "rml": raw,
        "categories": doc.categories.iter().map(|c| json!({
            "name": c.name, "fps": c.fps, "loop": c.loop_mode.as_str(),
            "frames": c.frames, "sensor_count": c.sensors.len()
        })).collect::<Vec<_>>()
    }))
}

pub fn upsert_sprite_rml(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let raw = args.get("rml").and_then(Value::as_str).ok_or("Missing required argument: rml")?;
    let doc = parse_rml(raw)?;
    let (folder, dir) = find_object_dir(root, object_id)?;
    fs::create_dir_all(dir.join("frames")).map_err(|e| e.to_string())?;
    let canonical = serialize_rml(&doc);
    write_text_atomic(&dir.join("sprite.rml"), &canonical)?;
    ensure_sprite_node(&dir)?;
    let missing: Vec<String> = doc.all_frame_paths().into_iter().filter(|f| !dir.join(f).is_file()).collect();
    Ok(json!({ "status": "saved", "object_id": folder, "category_count": doc.categories.len(), "missing_frames": missing }))
}

pub fn import_frame(root: &Path, args: &Value) -> Result<Value, String> {
    let object_id = args.get("object_id").and_then(Value::as_str).ok_or("Missing required argument: object_id")?;
    let src_raw = args.get("source_path").and_then(Value::as_str).ok_or("Missing required argument: source_path")?;
    let src = Path::new(src_raw);
    if !src.is_file() { return Err(format!("Imagen no encontrada: {}", src.display())); }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "svg" | "jpg" | "jpeg") {
        return Err("Solo se admiten frames .png, .svg, .jpg o .jpeg".to_string());
    }
    let default_name = src.file_name().and_then(|n| n.to_str()).unwrap_or("frame.png");
    let fname = sanitize_name(args.get("filename").and_then(Value::as_str).unwrap_or(default_name), "frame.png");
    let (folder, dir) = find_object_dir(root, object_id)?;
    let rel = format!("frames/{}", fname);
    let dst = dir.join(&rel);
    let bytes = fs::read(src).map_err(|e| format!("Error leyendo {}: {}", src.display(), e))?;
    write_bytes_atomic(&dst, &bytes)?;
    let dims = if ext != "svg" { image::image_dimensions(&dst).ok() } else { None };

    if let Some(cat_name) = args.get("category").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        let rml_path = dir.join("sprite.rml");
        let mut doc = if rml_path.is_file() {
            parse_rml(&fs::read_to_string(&rml_path).map_err(|e| e.to_string())?)?
        } else {
            RmlSprite::empty()
        };
        let fps = args.get("fps").and_then(Value::as_f64).unwrap_or(12.0) as f32;
        if let Some(cat) = doc.categories.iter_mut().find(|c| c.name.eq_ignore_ascii_case(cat_name)) {
            if !cat.frames.iter().any(|f| f == &rel) { cat.frames.push(rel.clone()); }
        } else {
            doc.categories.push(RmlCategory { name: cat_name.trim().to_string(), fps: fps.max(1.0), frames: vec![rel.clone()], ..RmlCategory::default() });
        }
        write_text_atomic(&rml_path, &serialize_rml(&doc))?;
        ensure_sprite_node(&dir)?;
    }

    Ok(json!({ "status": "imported", "object_id": folder, "file": rel, "dimensions": dims.map(|(w, h)| json!([w, h])) }))
}


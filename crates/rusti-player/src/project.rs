use crate::nodes::{load_and_merge_extra_scripts, parse_nodes_or_infer};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub use crate::project_types::{
    BlockDef, CategoryCollisionDef, CostumeRef, HitboxConfig, NamedHitbox, ProjectSettings,
    RustiProject, SpriteDef,
};
pub use crate::tilemap::{TileLayer, TilePaletteEntry, TilemapData};

fn read_json_file(path: &Path) -> Result<Value, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer '{}': {}", path.display(), e))?;
    serde_json::from_str(&raw)
        .map_err(|e| format!("JSON inválido en '{}': {}", path.display(), e))
}

pub fn parse_blocks(val: &Value) -> HashMap<String, BlockDef> {
    let mut map = HashMap::new();
    let Some(obj) = val.as_object() else {
        return map;
    };
    for (id, bval) in obj {
        let Some(bobj) = bval.as_object() else {
            continue;
        };
        let opcode = bobj
            .get("opcode")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if opcode.is_empty() {
            continue;
        }
        let next = bobj.get("next").and_then(|v| v.as_str()).map(|s| s.to_string());
        let parent = bobj.get("parent").and_then(|v| v.as_str()).map(|s| s.to_string());
        let inputs = bobj
            .get("inputs")
            .and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let fields = bobj
            .get("fields")
            .and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let top_level = bobj.get("topLevel").and_then(|v| v.as_bool()).unwrap_or(false);
        let shadow = bobj.get("shadow").and_then(|v| v.as_bool()).unwrap_or(false);
        let collapsed = bobj.get("collapsed").and_then(|v| v.as_bool()).unwrap_or(false);

        map.insert(
            id.clone(),
            BlockDef { opcode, next, parent, inputs, fields, top_level, shadow, collapsed },
        );
    }
    map
}

fn parse_sprite(dir: &Path) -> Result<SpriteDef, String> {
    let obj_path = dir.join("object.json");
    let obj = read_json_file(&obj_path)?;

    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_else(|| dir.file_name().and_then(|n| n.to_str()).unwrap_or("Sprite"))
        .to_string();
    let is_stage = obj.get("isStage").and_then(|v| v.as_bool()).unwrap_or(false);
    let folder = obj.get("folder").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let spawn_on_start = if is_stage {
        true
    } else {
        obj.get("spawnOnStart").and_then(|v| v.as_bool()).unwrap_or(true)
    };
    let tags: Vec<String> = obj
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let hitbox: HitboxConfig = obj
        .get("hitbox")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let hitboxes: Vec<NamedHitbox> = obj
        .get("hitboxes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let x = obj.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let y = obj.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let size = obj.get("size").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
    let direction = obj.get("direction").and_then(|v| v.as_f64()).unwrap_or(90.0) as f32;
    let visible = obj.get("visible").and_then(|v| v.as_bool()).unwrap_or(true);
    let layer_order = obj
        .get("layerOrder")
        .and_then(|v| v.as_i64())
        .unwrap_or(if is_stage { 0 } else { 1 }) as i32;
    let current_costume = obj.get("currentCostume").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let rotation_style = obj
        .get("rotationStyle")
        .and_then(|v| v.as_str())
        .unwrap_or("all around")
        .to_string();

    // Parse Scratch variable map: { id: [name, initialValue] }
    let mut variables = HashMap::new();
    if let Some(vars_obj) = obj.get("variables").and_then(|v| v.as_object()) {
        for (_id, entry) in vars_obj {
            if let Some(arr) = entry.as_array() {
                if arr.len() >= 2 {
                    if let Some(var_name) = arr[0].as_str() {
                        variables.insert(var_name.to_string(), arr[1].clone());
                    }
                }
            }
        }
    }

    let rml_path = dir.join("sprite.rml");
    let (mut hitbox, mut hitboxes) = (hitbox, hitboxes);
    let (current_costume, costumes, animations, rml_sprite, category_defs) = if rml_path.is_file() {
        let raw_rml = fs::read_to_string(&rml_path).map_err(|e| format!("No se pudo leer '{}': {}", rml_path.display(), e))?;
        let parsed = crate::rml::parse_rml(&raw_rml).map_err(|e| format!("Error en '{}': {}", rml_path.display(), e))?;
        let loaded = crate::rml_bridge::build_from_rml(dir, &parsed);
        hitbox = loaded.initial_hitbox;
        hitboxes = loaded.initial_hitboxes;
        (loaded.initial_costume, loaded.costumes, loaded.animations, Some(parsed), loaded.category_defs)
    } else {
        let mut costumes = Vec::new();
        if let Some(arr) = obj.get("costumes").and_then(|v| v.as_array()) {
            for c in arr {
                let file = c.get("file").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let c_name = c.get("name").and_then(|v| v.as_str()).unwrap_or("costume").to_string();
                let data_format = c.get("dataFormat").and_then(|v| v.as_str()).unwrap_or("svg").to_lowercase();
                let bitmap_resolution = c.get("bitmapResolution").and_then(|v| v.as_f64()).unwrap_or(1.0).max(0.5) as f32;
                let has_rotation_center = c.get("rotationCenterX").is_some() && c.get("rotationCenterY").is_some();
                let rotation_center_x = c.get("rotationCenterX").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let rotation_center_y = c.get("rotationCenterY").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let full_path = dir.join(&file);
                let logical_size = crate::costume_metrics::probe_costume_logical_size(&full_path, &data_format, bitmap_resolution);
                costumes.push(CostumeRef {
                    name: c_name, data_format, full_path, file, rotation_center_x, rotation_center_y,
                    has_rotation_center, bitmap_resolution, logical_size,
                    nine_slice: CostumeRef::parse_nine_slice(c), svg_scale: CostumeRef::parse_svg_scale(c),
                });
            }
        }
        let animations: Vec<crate::animation::AnimationDef> = obj.get("animations")
            .and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        (current_costume, costumes, animations, None, Vec::new())
    };
    let has_rml = rml_sprite.is_some();
    let nodes = parse_nodes_or_infer(&obj, has_rml || !costumes.is_empty(), !has_rml && hitbox.shape != "none");

    let blocks_path = dir.join("blocks.json");
    let mut blocks = if blocks_path.is_file() {
        let bval = read_json_file(&blocks_path)?;
        parse_blocks(&bval)
    } else {
        HashMap::new()
    };
    load_and_merge_extra_scripts(dir, &nodes, &mut blocks)?;

    Ok(SpriteDef {
        name, is_stage, folder, spawn_on_start, tags, hitbox, hitboxes, x, y, size, direction,
        visible, layer_order, current_costume, rotation_style, variables, costumes, animations,
        rml_sprite, category_defs, blocks, nodes,
    })
}

impl RustiProject {
    pub fn load_from_folder(root: impl AsRef<Path>) -> Result<Self, String> {
        let root_path = root.as_ref().to_path_buf();
        let manifest_path = root_path.join("project.rusti.json");
        if !manifest_path.is_file() {
            return Err(format!(
                "No se encontró project.rusti.json en '{}'",
                root_path.display()
            ));
        }

        let manifest = read_json_file(&manifest_path)?;
        let name = manifest
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Proyecto Rusti")
            .to_string();
        let mut settings: ProjectSettings = manifest
            .get("settings")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        if manifest.get("settings").and_then(|s| s.get("stageWidth")).is_none() {
            if let Some(w) = manifest.get("stageWidth").and_then(|v| v.as_u64()) {
                settings.stage_width = w as u32;
            }
        }
        if manifest.get("settings").and_then(|s| s.get("stageHeight")).is_none() {
            if let Some(h) = manifest.get("stageHeight").and_then(|v| v.as_u64()) {
                settings.stage_height = h as u32;
            }
        }
        settings.stage_width = settings.stage_width.clamp(160, 4096);
        settings.stage_height = settings.stage_height.clamp(160, 4096);
        settings.target_fps = if settings.target_fps == 0 { 0 } else { settings.target_fps.clamp(10, 240) };
        settings.render_scale = if settings.render_scale.is_finite() { settings.render_scale.clamp(0.25, 1.0) } else { 1.0 };
        settings.antialiasing_strength = if settings.antialiasing_strength.is_finite() { settings.antialiasing_strength.clamp(0.0, 1.0) } else { 1.0 };
        let extensions: Vec<String> = manifest
            .get("extensions")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let events: Vec<String> = manifest
            .get("events")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let sounds: Vec<crate::sounds::SoundAsset> = manifest
            .get("sounds")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| serde_json::from_value::<crate::sounds::SoundAsset>(v.clone()).ok())
                    .map(|s| s.clamped())
                    .filter(|s| !s.key.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let objects_root = root_path.join("objects");
        let mut folder_names: Vec<String> = manifest
            .get("objectsOrder")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        if objects_root.is_dir() {
            if let Ok(entries) = fs::read_dir(&objects_root) {
                let mut discovered: Vec<String> = entries
                    .flatten()
                    .filter(|e| e.path().is_dir() && e.path().join("object.json").is_file())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect();
                discovered.sort();
                for d in discovered {
                    if !folder_names.iter().any(|n| n.eq_ignore_ascii_case(&d)) {
                        folder_names.push(d);
                    }
                }
            }
        }

        let mut objects = Vec::new();
        for folder_name in folder_names {
            let dir = objects_root.join(&folder_name);
            if !dir.join("object.json").is_file() {
                continue;
            }
            objects.push(parse_sprite(&dir)?);
        }

        let mut tilemaps = Vec::new();
        let tilemaps_root = root_path.join("tilemaps");
        if tilemaps_root.is_dir() {
            let mut files: Vec<PathBuf> = fs::read_dir(&tilemaps_root)
                .map_err(|e| format!("Error leyendo tilemaps/: {}", e))?
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|s| s.to_lowercase().ends_with(".tilemap.json"))
                            .unwrap_or(false)
                })
                .collect();
            files.sort();
            for p in files {
                let val = read_json_file(&p)?;
                if let Ok(tm) = serde_json::from_value::<TilemapData>(val) {
                    tilemaps.push(tm);
                }
            }
        }

        let rooms_order: Vec<String> = manifest
            .get("roomsOrder")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let initial_room = manifest
            .get("initialRoom")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let rooms = crate::rooms::load_rooms_from_folder(&root_path, &rooms_order)?;

        Ok(Self { name, root_path, settings, extensions, events, sounds, objects, tilemaps, rooms_order, initial_room, rooms })
    }
}

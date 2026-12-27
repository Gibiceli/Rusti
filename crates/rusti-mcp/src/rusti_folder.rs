//! Modern `.rusti` folder project MCP dispatcher (`v0.4.7c`).

use crate::assets_ops;
use crate::catalog_validate::{validate_folder_project, CatalogIndex};
use crate::font_bake::list_fonts_json;
use crate::fs_util::{list_object_dirs, list_object_script_files, read_json};
use crate::object_ops;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub use crate::fs_util::is_rusti_folder_project;

pub fn handle_folder_tool(name: &str, args: &Value, root: &Path) -> Result<Value, String> {
    match name {
        "project_info" => project_info(root),
        "update_project_settings" => assets_ops::update_project_settings(root, args),
        "get_blocks_catalog" => Ok(CatalogIndex::global().to_json(
            args.get("category").and_then(Value::as_str),
            args.get("include_hidden").and_then(Value::as_bool).unwrap_or(false),
        )),
        "list_scenes" | "list_rooms" => assets_ops::list_rooms(root),
        "read_room" => assets_ops::read_room(root, args),
        "upsert_room" => assets_ops::upsert_room(root, args),
        "delete_room" => assets_ops::delete_room(root, args),
        "list_objects" => object_ops::list_objects(root, args),
        "read_object" => object_ops::read_object(root, args),
        "upsert_object" => object_ops::upsert_object(root, args),
        "delete_object" => object_ops::delete_object(root, args),
        "update_hitbox" => object_ops::update_hitbox(root, args),
        "read_sprite_rml" => assets_ops::read_sprite_rml(root, args),
        "upsert_sprite_rml" => assets_ops::upsert_sprite_rml(root, args),
        "import_frame" => assets_ops::import_frame(root, args),
        "list_scripts" => object_ops::list_scripts(root, args),
        "read_script" => object_ops::read_script(root, args),
        "upsert_script" => object_ops::upsert_script(root, args),
        "delete_script" => object_ops::delete_script(root, args),
        "arrange_script" => object_ops::arrange_script(root, args),
        "list_tilemaps" => assets_ops::list_tilemaps(root),
        "read_tilemap" => assets_ops::read_tilemap(root, args),
        "upsert_tilemap" => assets_ops::upsert_tilemap(root, args),
        "delete_tilemap" => assets_ops::delete_tilemap(root, args),
        "list_sounds" => assets_ops::list_sounds(root),
        "upsert_sound" => assets_ops::upsert_sound(root, args),
        "delete_sound" => assets_ops::delete_sound(root, args),
        "list_fonts" => assets_ops::list_fonts(root),
        "upsert_font" => assets_ops::upsert_font(root, args),
        "delete_font" => assets_ops::delete_font(root, args),
        "search_project" => object_ops::search_project(root, args),
        "validate_project" => validate_folder_project(root),
        "simulate_steps" => simulate_steps(root, args),
        other => Err(format!("Unknown tool: {}", other)),
    }
}

fn project_info(root: &Path) -> Result<Value, String> {
    let manifest = read_json(&root.join("project.rusti.json"))?;
    let dirs = list_object_dirs(root)?;
    let (mut total_blocks, mut total_scripts, mut rml_objects, mut active_hitboxes) = (0usize, 0usize, 0usize, 0usize);
    let mut pixel_perfect_objects = Vec::new();
    for (folder_name, dir) in &dirs {
        if dir.join("sprite.rml").is_file() { rml_objects += 1; }
        if let Ok(obj) = read_json(&dir.join("object.json")) {
            let shape = obj.get("hitbox").and_then(|h| h.get("shape")).and_then(Value::as_str).unwrap_or("none");
            if shape != "none" { active_hitboxes += 1; }
            if shape == "pixel_perfect" {
                pixel_perfect_objects.push(obj.get("name").and_then(Value::as_str).unwrap_or(folder_name).to_string());
            }
        }
        for sfile in list_object_script_files(dir) {
            total_scripts += 1;
            if let Ok(b) = read_json(&dir.join(sfile)) {
                total_blocks += b.as_object().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    let count_ext = |sub: &str, suffix: &str| -> usize {
        let p = root.join(sub);
        if !p.is_dir() { return 0; }
        fs::read_dir(&p).into_iter().flatten().flatten()
            .filter(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(suffix)).count()
    };
    let global_sound_count = manifest.get("sounds").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
    let font_count = list_fonts_json(root).len();

    Ok(json!({
        "format": "rusti-project",
        "engine_version": rusti_player::RUSTI_VERSION,
        "root": root,
        "manifest": manifest,
        "object_count": dirs.len(),
        "rml_object_count": rml_objects,
        "script_count": total_scripts,
        "total_blocks": total_blocks,
        "room_count": count_ext("rooms", ".room.json"),
        "tilemap_count": count_ext("tilemaps", ".tilemap.json"),
        "sound_count": global_sound_count,
        "font_count": font_count,
        "active_hitboxes": active_hitboxes,
        "pixel_perfect_objects": pixel_perfect_objects
    }))
}

fn simulate_steps(root: &Path, args: &Value) -> Result<Value, String> {
    let steps = args.get("steps").and_then(Value::as_u64).unwrap_or(60).clamp(1, 6000) as usize;
    let dt = args.get("dt").and_then(Value::as_f64).unwrap_or(1.0 / 60.0).clamp(0.0001, 0.1) as f32;
    let mut engine = rusti_player::RustiEngine::load_from_folder(root)?;
    if let Some(keys) = args.get("keys_down").and_then(Value::as_array) {
        for k in keys {
            if let Some(s) = k.as_str() {
                engine.input.set_key(s, true);
            }
        }
    }
    if let Some(mx) = args.get("mouse_x").and_then(Value::as_f64) { engine.input.mouse_x = mx as f32; }
    if let Some(my) = args.get("mouse_y").and_then(Value::as_f64) { engine.input.mouse_y = my as f32; }
    if let Some(md) = args.get("mouse_down").and_then(Value::as_bool) { engine.input.mouse_down = md; }
    engine.start_green_flag();
    for _ in 0..steps {
        engine.step(dt);
    }
    Ok(engine.snapshot_json())
}

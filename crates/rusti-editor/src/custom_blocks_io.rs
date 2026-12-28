use crate::nodes_io;
use crate::object_io::find_object_dir;
use rusti_blocks::custom_blocks::{self, CustomBlockAction, CustomBlockDef};
use rusti_player::project::{parse_blocks, BlockDef, SpriteDef};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub fn collect_custom_blocks_for_object(obj: &SpriteDef) -> Vec<CustomBlockDef> {
    custom_blocks::extract_custom_blocks(&obj.blocks)
}

fn script_files_for_object(obj_dir: &Path) -> Vec<String> {
    let mut files = vec!["blocks.json".to_string()];
    let sdir = obj_dir.join("scripts");
    if let Ok(entries) = fs::read_dir(&sdir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().is_some_and(|x| x == "json") {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    files.push(format!("scripts/{}", name));
                }
            }
        }
    }
    files
}

fn load_blocks_raw(path: &Path) -> Option<HashMap<String, BlockDef>> {
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    Some(parse_blocks(&val))
}

#[allow(clippy::too_many_arguments)]
pub fn apply_custom_block_action(
    project_root: &Path,
    obj_name: &str,
    active_rel: Option<&str>,
    active_blocks: &mut HashMap<String, BlockDef>,
    dropped_positions: &mut HashMap<String, eframe::egui::Pos2>,
    z_order: &mut Vec<String>,
    selected_block_id: &mut Option<String>,
    action: CustomBlockAction,
) -> Result<String, String> {
    match action {
        CustomBlockAction::Create { name, params, warp, color } => {
            let rel = active_rel.ok_or_else(|| "Selecciona un nodo Script para crear un bloque.".to_string())?;
            let id = custom_blocks::create_definition_block_colored(active_blocks, &name, &params, warp, color.as_deref());
            let offset = (dropped_positions.len() as f32) * 28.0;
            dropped_positions.insert(id.clone(), eframe::egui::Pos2::new(36.0 + offset, 36.0 + offset));
            rusti_blocks::drag::bring_to_front(z_order, &id);
            *selected_block_id = Some(id);
            nodes_io::save_script_with_positions(project_root, obj_name, rel, active_blocks, dropped_positions)?;
            Ok(format!("Bloque creado: {}", name))
        }
        CustomBlockAction::Update { old_name, name, params, warp, color, .. } => {
            let mut active_changed = false;
            if active_rel.is_some() {
                active_changed = custom_blocks::apply_update_to_blocks_colored(active_blocks, &old_name, &name, &params, warp, color.as_deref());
                if active_changed {
                    nodes_io::save_script_with_positions(project_root, obj_name, active_rel.unwrap(), active_blocks, dropped_positions)?;
                }
            }
            if let Some(obj_dir) = find_object_dir(&project_root.join("objects"), obj_name) {
                for rel in script_files_for_object(&obj_dir) {
                    if active_rel == Some(rel.as_str()) { continue; }
                    if let Some(mut map) = load_blocks_raw(&obj_dir.join(&rel)) {
                        if custom_blocks::apply_update_to_blocks_colored(&mut map, &old_name, &name, &params, warp, color.as_deref()) {
                            let _ = nodes_io::save_script_blocks(project_root, obj_name, &rel, &map);
                        }
                    }
                }
            }
            let _ = active_changed;
            Ok(format!("Bloque actualizado: {} -> {}", old_name, name))
        }
        CustomBlockAction::Delete { name, .. } => {
            let mut removed = 0usize;
            if let Some(rel) = active_rel {
                let n = custom_blocks::remove_definition_from_blocks(active_blocks, &name, dropped_positions, z_order);
                if n > 0 {
                    removed += n;
                    nodes_io::save_script_with_positions(project_root, obj_name, rel, active_blocks, dropped_positions)?;
                }
            }
            if let Some(obj_dir) = find_object_dir(&project_root.join("objects"), obj_name) {
                for rel in script_files_for_object(&obj_dir) {
                    if active_rel == Some(rel.as_str()) { continue; }
                    if let Some(mut map) = load_blocks_raw(&obj_dir.join(&rel)) {
                        let (mut dummy_pos, mut dummy_z) = (HashMap::new(), Vec::new());
                        let n = custom_blocks::remove_definition_from_blocks(&mut map, &name, &mut dummy_pos, &mut dummy_z);
                        if n > 0 {
                            removed += n;
                            let _ = nodes_io::save_script_blocks(project_root, obj_name, &rel, &map);
                        }
                    }
                }
            }
            if selected_block_id.as_ref().is_some_and(|id| !active_blocks.contains_key(id)) {
                *selected_block_id = None;
            }
            Ok(format!("Bloque eliminado: {} ({} bloques)", name, removed))
        }
    }
}


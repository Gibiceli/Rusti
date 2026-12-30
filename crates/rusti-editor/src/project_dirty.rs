use crate::nodes_io;
use crate::object_io::find_object_dir;
use crate::project_create::{update_project_extensions, update_project_settings_full};
use rusti_player::project::{BlockDef, CostumeRef, SpriteDef};
use rusti_player::project_types::ProjectSettings;
use rusti_player::{NodeDef, NodeKind};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

pub type DirtyScriptEntry = (
    HashMap<String, BlockDef>,
    HashMap<String, eframe::egui::Pos2>,
    HashMap<String, rusti_blocks::comments::ScriptComment>,
);

/// Tracks all in-memory edits so nothing overwrites the project folder on disk until manual Save (`Ctrl+S`).
#[derive(Default)]
pub struct ProjectDirtyState {
    pub dirty: bool,
    pub dirty_objects: HashSet<String>,
    pub dirty_rooms: HashSet<String>,
    pub dirty_scripts: HashMap<(String, String), DirtyScriptEntry>,
    pub dirty_settings: Option<ProjectSettings>,
    pub dirty_extensions: Option<Vec<String>>,
}

impl ProjectDirtyState {
    pub fn mark_object_dirty(&mut self, obj_name: &str) {
        self.dirty = true;
        self.dirty_objects.insert(obj_name.to_string());
    }

    pub fn mark_room_dirty(&mut self, room_name: &str) {
        self.dirty = true;
        self.dirty_rooms.insert(room_name.to_string());
    }

    pub fn mark_script_dirty_full(
        &mut self,
        obj_name: &str,
        rel_file: &str,
        blocks: &HashMap<String, BlockDef>,
        positions: &HashMap<String, eframe::egui::Pos2>,
        comments: &HashMap<String, rusti_blocks::comments::ScriptComment>,
    ) {
        self.dirty = true;
        self.dirty_scripts.insert(
            (obj_name.to_string(), rel_file.to_string()),
            (blocks.clone(), positions.clone(), comments.clone()),
        );
    }

    pub fn get_dirty_script(&self, obj_name: &str, rel_file: &str) -> Option<&DirtyScriptEntry> {
        self.dirty_scripts.get(&(obj_name.to_string(), rel_file.to_string()))
    }

    pub fn mark_settings_dirty(&mut self, settings: ProjectSettings) {
        self.dirty = true;
        self.dirty_settings = Some(settings);
    }

    pub fn mark_extensions_dirty(&mut self, extensions: Vec<String>) {
        self.dirty = true;
        self.dirty_extensions = Some(extensions);
    }

    /// Writes all pending JSON and `.rml` edits into `dest_root` without clearing dirty flags.
    pub fn flush_to_dir(&self, dest_root: &Path, objects: &[SpriteDef]) -> Result<(), String> {
        for obj_name in &self.dirty_objects {
            if let Some(sprite) = objects.iter().find(|o| &o.name == obj_name) {
                persist_object_full_to_disk(dest_root, sprite)?;
            }
        }
        for ((obj_name, rel_file), (blocks, positions, comments)) in &self.dirty_scripts {
            nodes_io::save_script_full(dest_root, obj_name, rel_file, blocks, positions, comments)?;
        }
        if let Some(ref settings) = self.dirty_settings {
            update_project_settings_full(dest_root, settings)?;
        }
        if let Some(ref exts) = self.dirty_extensions {
            update_project_extensions(dest_root, exts)?;
        }
        Ok(())
    }

    /// Flushes in-memory edits into `work_root` while keeping `dirty = true`.
    /// Used before any disk operation on `work_dir` and before F5 preview.
    pub fn flush_to_dir_and_keep_dirty(&mut self, work_root: &Path, objects: &mut [SpriteDef]) -> Result<(), String> {
        let was_dirty = self.dirty;
        self.flush_to_dir(work_root, objects)?;
        let objects_root = work_root.join("objects");
        for obj in objects.iter_mut() {
            if let Some(obj_dir) = find_object_dir(&objects_root, &obj.name) {
                for c in &mut obj.costumes {
                    if !c.file.is_empty() {
                        c.full_path = obj_dir.join(&c.file);
                    }
                }
            }
        }
        self.clear_and_cleanup();
        self.dirty = was_dirty;
        Ok(())
    }

    pub fn clear_and_cleanup(&mut self) {
        self.dirty = false;
        self.dirty_objects.clear();
        self.dirty_rooms.clear();
        self.dirty_scripts.clear();
        self.dirty_settings = None;
        self.dirty_extensions = None;
    }
}

fn serialize_costume_preserving_extras(c: &CostumeRef, prev: Option<&Value>) -> Value {
    let mut map = prev.and_then(Value::as_object).cloned().unwrap_or_default();
    map.insert("name".into(), json!(c.name));
    map.insert("dataFormat".into(), json!(c.data_format));
    map.insert("file".into(), json!(c.file));
    map.insert("bitmapResolution".into(), json!(c.bitmap_resolution));
    map.insert("rotationCenterX".into(), json!(c.rotation_center_x));
    map.insert("rotationCenterY".into(), json!(c.rotation_center_y));
    map.remove("svg_scale");
    match c.svg_scale {
        Some(s) => { map.insert("svgScale".into(), json!(s)); }
        None => { map.remove("svgScale"); }
    }
    match c.nine_slice {
        Some(ns) => { map.insert("nineSlice".into(), json!({ "l": ns.l, "r": ns.r, "t": ns.t, "b": ns.b })); }
        None => { map.remove("nineSlice"); }
    }
    Value::Object(map)
}

/// Persists all editable object metadata into `objects/<Name>/object.json` (and `sprite.rml` when present)
/// while preserving any extra unknown fields.
pub fn persist_object_full_to_disk(project_root: &Path, sprite: &SpriteDef) -> Result<(), String> {
    let target_dir = find_object_dir(&project_root.join("objects"), &sprite.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", sprite.name))?;
    let obj_path = target_dir.join("object.json");
    let raw = fs::read_to_string(&obj_path).map_err(|e| format!("Error leyendo {}: {}", obj_path.display(), e))?;
    let mut val: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON inválido: {}", e))?;
    let map = val.as_object_mut().ok_or_else(|| "object.json debe ser un objeto".to_string())?;

    map.insert("x".into(), json!(sprite.x));
    map.insert("y".into(), json!(sprite.y));
    map.insert("size".into(), json!(sprite.size));
    map.insert("direction".into(), json!(sprite.direction));
    map.insert("visible".into(), json!(sprite.visible));
    map.insert("folder".into(), json!(sprite.folder));
    map.insert("spawnOnStart".into(), json!(sprite.spawn_on_start));
    map.insert("tags".into(), json!(sprite.tags));
    map.insert("currentCostume".into(), json!(sprite.current_costume));
    map.insert("hitbox".into(), serde_json::to_value(&sprite.hitbox).map_err(|e| e.to_string())?);
    if !sprite.hitboxes.is_empty() || map.contains_key("hitboxes") {
        map.insert("hitboxes".into(), serde_json::to_value(&sprite.hitboxes).map_err(|e| e.to_string())?);
    }
    if let Some(ref rml) = sprite.rml_sprite {
        let rml_text = rusti_player::rml::serialize_rml(rml);
        fs::write(target_dir.join("sprite.rml"), rml_text)
            .map_err(|e| format!("Error guardando sprite.rml: {}", e))?;
        map.insert("costumes".into(), json!([]));
        map.insert("animations".into(), json!([]));
    } else {
        let old_costumes: Vec<Value> = map.get("costumes").and_then(Value::as_array).cloned().unwrap_or_default();
        let new_costumes: Vec<Value> = sprite.costumes.iter().map(|c| {
            let prev = old_costumes.iter().find(|v| v.get("file").and_then(Value::as_str) == Some(c.file.as_str()))
                .or_else(|| old_costumes.iter().find(|v| v.get("name").and_then(Value::as_str) == Some(c.name.as_str())));
            serialize_costume_preserving_extras(c, prev)
        }).collect();
        map.insert("costumes".into(), Value::Array(new_costumes));
        if !sprite.animations.is_empty() || map.contains_key("animations") {
            map.insert("animations".into(), serde_json::to_value(&sprite.animations).map_err(|e| e.to_string())?);
        }
    }
    if map.contains_key("nodes") || !sprite.nodes.is_empty() {
        let mut nodes: Vec<NodeDef> = sprite.nodes.clone();
        if sprite.rml_sprite.is_none() {
            let extra_ids: HashSet<&str> = sprite.hitboxes.iter().filter_map(|h| h.node_id.as_deref()).collect();
            let has_primary_hb = nodes.iter().any(|n| n.kind == NodeKind::Hitbox && !extra_ids.contains(n.id.as_str()));
            if sprite.hitbox.shape != "none" && !has_primary_hb && !sprite.is_stage {
                nodes.push(NodeDef { id: "hitbox_main".into(), kind: NodeKind::Hitbox, name: "Hitbox".into(), file: None });
            } else if sprite.hitbox.shape == "none" && has_primary_hb {
                nodes.retain(|n| n.kind != NodeKind::Hitbox || extra_ids.contains(n.id.as_str()));
            }
        }
        map.insert("nodes".into(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
    }
    let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
    fs::write(&obj_path, pretty).map_err(|e| format!("Error guardando {}: {}", obj_path.display(), e))
}

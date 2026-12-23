#[cfg(test)]
use crate::exporter_fs::copy_project_dir_filtered;
use crate::nodes_io;
use crate::object_io::find_object_dir;
use crate::project_create::update_project_resolution;
use rusti_player::project::{BlockDef, CostumeRef, SpriteDef};
use rusti_player::{NodeDef, NodeKind};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Tracks all in-memory edits so nothing overwrites the project folder on disk until manual Save (`Ctrl+S`).
#[derive(Default)]
pub struct ProjectDirtyState {
    pub dirty: bool,
    pub dirty_objects: HashSet<String>,
    pub dirty_scripts: HashMap<(String, String), (HashMap<String, BlockDef>, HashMap<String, eframe::egui::Pos2>)>,
    pub dirty_settings: Option<(u32, u32)>,
    staging_dir: Option<PathBuf>,
    staging_seq: u64,
    pub staged_files: Vec<(PathBuf, String, String)>,
    pub deleted_costume_files: Vec<(String, String)>,
    preview_dir: Option<PathBuf>,
    #[cfg(test)]
    preview_seq: u64,
}

impl ProjectDirtyState {
    pub fn mark_object_dirty(&mut self, obj_name: &str) {
        self.dirty = true;
        self.dirty_objects.insert(obj_name.to_string());
    }

    pub fn mark_script_dirty(
        &mut self,
        obj_name: &str,
        rel_file: &str,
        blocks: &HashMap<String, BlockDef>,
        positions: &HashMap<String, eframe::egui::Pos2>,
    ) {
        self.dirty = true;
        self.dirty_scripts.insert(
            (obj_name.to_string(), rel_file.to_string()),
            (blocks.clone(), positions.clone()),
        );
    }

    pub fn get_dirty_script(
        &self,
        obj_name: &str,
        rel_file: &str,
    ) -> Option<&(HashMap<String, BlockDef>, HashMap<String, eframe::egui::Pos2>)> {
        self.dirty_scripts.get(&(obj_name.to_string(), rel_file.to_string()))
    }

    pub fn mark_settings_dirty(&mut self, width: u32, height: u32) {
        self.dirty = true;
        self.dirty_settings = Some((width, height));
    }

    pub fn ensure_staging_dir(&mut self) -> Result<PathBuf, String> {
        if let Some(ref d) = self.staging_dir {
            if d.is_dir() { return Ok(d.clone()); }
        }
        self.staging_seq += 1;
        let dir = std::env::temp_dir().join(format!("rusti_staging_{}_{}", std::process::id(), self.staging_seq));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| format!("Error creando staging temporal: {}", e))?;
        self.staging_dir = Some(dir.clone());
        Ok(dir)
    }

    pub fn stage_file(&mut self, obj_name: &str, rel_path: &str, src: &Path) -> Result<PathBuf, String> {
        let base = self.ensure_staging_dir()?;
        let dst = base.join("objects").join(sanitize_key(obj_name)).join(rel_path);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(|e| format!("Error creando carpeta staging: {}", e))?;
        }
        if src != dst {
            fs::copy(src, &dst).map_err(|e| format!("Error copiando archivo a staging: {}", e))?;
        }
        self.staged_files.retain(|(_, o, r)| !(o == obj_name && r == rel_path));
        self.staged_files.push((dst.clone(), obj_name.to_string(), rel_path.to_string()));
        self.deleted_costume_files.retain(|(o, r)| !(o == obj_name && r == rel_path));
        self.mark_object_dirty(obj_name);
        Ok(dst)
    }

    pub fn record_deleted_costume_file(&mut self, obj_name: &str, rel_path: &str) {
        if rel_path.is_empty() { return; }
        self.staged_files.retain(|(_, o, r)| !(o == obj_name && r == rel_path));
        if !self.deleted_costume_files.iter().any(|(o, r)| o == obj_name && r == rel_path) {
            self.deleted_costume_files.push((obj_name.to_string(), rel_path.to_string()));
        }
    }

    /// Writes all pending staged assets and JSON edits into `dest_root` without clearing dirty flags.
    pub fn flush_to_dir(&self, dest_root: &Path, objects: &[SpriteDef]) -> Result<(), String> {
        let objects_root = dest_root.join("objects");
        for (staged_src, obj_name, rel_path) in &self.staged_files {
            if !staged_src.is_file() { continue; }
            let Some(obj_dir) = find_object_dir(&objects_root, obj_name) else { continue };
            let dst = obj_dir.join(rel_path);
            if let Some(p) = dst.parent() {
                fs::create_dir_all(p).map_err(|e| format!("Error creando carpeta {}: {}", p.display(), e))?;
            }
            fs::copy(staged_src, &dst).map_err(|e| format!("Error guardando '{}': {}", rel_path, e))?;
        }
        for obj_name in &self.dirty_objects {
            if let Some(sprite) = objects.iter().find(|o| &o.name == obj_name) {
                persist_object_full_to_disk(dest_root, sprite)?;
            }
        }
        for ((obj_name, rel_file), (blocks, positions)) in &self.dirty_scripts {
            nodes_io::save_script_with_positions(dest_root, obj_name, rel_file, blocks, positions)?;
        }
        if let Some((w, h)) = self.dirty_settings {
            update_project_resolution(dest_root, w, h)?;
        }
        for (obj_name, rel_file) in &self.deleted_costume_files {
            let still_used = objects
                .iter()
                .find(|o| &o.name == obj_name)
                .is_some_and(|o| o.costumes.iter().any(|c| c.file == *rel_file));
            if !still_used {
                if let Some(obj_dir) = find_object_dir(&objects_root, obj_name) {
                    let p = obj_dir.join(rel_file);
                    if p.is_file() { let _ = fs::remove_file(p); }
                }
            }
        }
        Ok(())
    }

    /// Flushes in-memory edits & staged assets into `work_root` while keeping `dirty = true`.
    /// Used before any disk operation on `work_dir` (e.g., `+ Nodo -> Hitbox`) and before F5 preview.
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

    /// Commits all in-memory edits to `project_root`, updates costume `full_path`s, and clears dirty state.
    #[cfg(test)]
    pub fn commit_save(&mut self, project_root: &Path, objects: &mut [SpriteDef]) -> Result<(), String> {
        self.flush_to_dir_and_keep_dirty(project_root, objects)?;
        self.dirty = false;
        Ok(())
    }

    /// Creates a temp preview copy in `TEMP/rusti_preview_*` with dirty changes applied (original untouched).
    #[cfg(test)]
    pub fn prepare_preview_copy(&mut self, project_root: &Path, objects: &[SpriteDef]) -> Result<PathBuf, String> {
        if let Some(old) = self.preview_dir.take() {
            let _ = fs::remove_dir_all(old);
        }
        self.preview_seq += 1;
        let dest = std::env::temp_dir().join(format!("rusti_preview_{}_{}", std::process::id(), self.preview_seq));
        let _ = fs::remove_dir_all(&dest);
        copy_project_dir_filtered(project_root, &dest)?;
        self.flush_to_dir(&dest, objects)?;
        self.preview_dir = Some(dest.clone());
        Ok(dest)
    }

    pub fn clear_and_cleanup(&mut self) {
        self.dirty = false;
        self.dirty_objects.clear();
        self.dirty_scripts.clear();
        self.dirty_settings = None;
        self.staged_files.clear();
        self.deleted_costume_files.clear();
        if let Some(d) = self.staging_dir.take() { let _ = fs::remove_dir_all(d); }
        if let Some(p) = self.preview_dir.take() { let _ = fs::remove_dir_all(p); }
    }
}

impl Drop for ProjectDirtyState {
    fn drop(&mut self) {
        if let Some(d) = self.staging_dir.take() { let _ = fs::remove_dir_all(d); }
        if let Some(p) = self.preview_dir.take() { let _ = fs::remove_dir_all(p); }
    }
}

fn sanitize_key(s: &str) -> String {
    let clean: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    if clean.is_empty() { "obj".into() } else { clean }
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

/// Persists all editable object metadata (`x/y/size/dir/visible/hitbox/costumes/animations/nodes`)
/// into `objects/<Name>/object.json` while preserving any extra unknown fields.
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
    if map.contains_key("nodes") || !sprite.nodes.is_empty() {
        let mut nodes: Vec<NodeDef> = sprite.nodes.clone();
        let extra_ids: HashSet<&str> = sprite.hitboxes.iter().filter_map(|h| h.node_id.as_deref()).collect();
        let has_primary_hb = nodes.iter().any(|n| n.kind == NodeKind::Hitbox && !extra_ids.contains(n.id.as_str()));
        if sprite.hitbox.shape != "none" && !has_primary_hb && !sprite.is_stage {
            nodes.push(NodeDef { id: "hitbox_main".into(), kind: NodeKind::Hitbox, name: "Hitbox".into(), file: None });
        } else if sprite.hitbox.shape == "none" && has_primary_hb {
            nodes.retain(|n| n.kind != NodeKind::Hitbox || extra_ids.contains(n.id.as_str()));
        }
        map.insert("nodes".into(), serde_json::to_value(&nodes).map_err(|e| e.to_string())?);
    }
    let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
    fs::write(&obj_path, pretty).map_err(|e| format!("Error guardando {}: {}", obj_path.display(), e))
}

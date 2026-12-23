use crate::project_dirty::ProjectDirtyState;
use crate::strip_importer_modal::ImportRequest;
use rusti_player::animation::{AnimFrameRef, AnimationDef};
use rusti_player::atlas_xml::{import_sparrow_xml_to_object, import_sprite_strip_to_object};
use rusti_player::costume_metrics::probe_costume_logical_size;
use rusti_player::project::{CostumeRef, SpriteDef};
use rusti_player::{NodeDef, NodeKind};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

/// Atomic Undo/Redo snapshot for the Sprite & Animation Studio (`HistoryScope::Costume`).
#[derive(Debug, Clone, PartialEq)]
pub struct CostumeStudioSnapshot {
    pub current_costume: usize,
    pub costumes: Vec<CostumeRef>,
    pub animations: Vec<AnimationDef>,
}

impl CostumeStudioSnapshot {
    pub fn from_sprite(obj: &SpriteDef) -> Self {
        Self {
            current_costume: obj.current_costume,
            costumes: obj.costumes.clone(),
            animations: obj.animations.clone(),
        }
    }

    pub fn apply_to(&self, obj: &mut SpriteDef) {
        obj.current_costume = self.current_costume.min(self.costumes.len().saturating_sub(1));
        obj.costumes = self.costumes.clone();
        obj.animations = self.animations.clone();
    }
}

fn sanitize_stem(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    if s.trim_matches('_').is_empty() { "costume".into() } else { s }
}

fn unique_name_and_file(project_root: &Path, obj: &SpriteDef, stem_raw: &str, ext: &str) -> (String, String) {
    let stem = sanitize_stem(stem_raw);
    let costumes_dir = project_root.join("objects").join(&obj.name).join("costumes");
    let mut name = stem.clone();
    let mut rel = format!("costumes/{}.{}", stem, ext);
    let mut n = 2usize;
    let taken = |nm: &str, rl: &str| {
        obj.costumes.iter().any(|c| c.name.eq_ignore_ascii_case(nm) || c.file.eq_ignore_ascii_case(rl))
            || costumes_dir.join(rl.trim_start_matches("costumes/")).exists()
    };
    while taken(&name, &rel) {
        name = format!("{}_{}", stem, n);
        rel = format!("costumes/{}.{}", name, ext);
        n += 1;
    }
    (name, rel)
}

fn ensure_costume_node_in_mem(obj: &mut SpriteDef) {
    if !obj.nodes.iter().any(|n| n.kind == NodeKind::Costume) {
        obj.nodes.push(NodeDef {
            id: "costume_main".into(),
            kind: NodeKind::Costume,
            name: "Disfraz".into(),
            file: None,
        });
    }
}

/// Imports a PNG/SVG costume into staging without modifying the real project folder on disk.
pub fn stage_import_costume(
    project_root: &Path,
    obj: &mut SpriteDef,
    src_path: &Path,
    dirty: &mut ProjectDirtyState,
) -> Result<usize, String> {
    let ext = src_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext != "png" && ext != "svg" {
        return Err(format!("Formato no soportado '.{}' (usa PNG o SVG)", ext));
    }
    if !src_path.is_file() {
        return Err(format!("No se encontró '{}'", src_path.display()));
    }
    let stem = src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("costume");
    let (name, rel) = unique_name_and_file(project_root, obj, stem, &ext);
    let staged_path = dirty.stage_file(&obj.name, &rel, src_path)?;
    let probed = probe_costume_logical_size(&staged_path, &ext, 1.0);
    let (rcx, rcy) = probed.map(|(w, h)| (w * 0.5, h * 0.5)).unwrap_or((32.0, 32.0));
    obj.costumes.push(CostumeRef {
        name,
        data_format: ext,
        file: rel,
        full_path: staged_path,
        rotation_center_x: rcx,
        rotation_center_y: rcy,
        has_rotation_center: true,
        bitmap_resolution: 1.0,
        logical_size: probed,
        nine_slice: None,
        svg_scale: None,
    });
    let idx = obj.costumes.len() - 1;
    obj.current_costume = idx;
    ensure_costume_node_in_mem(obj);
    dirty.mark_object_dirty(&obj.name);
    Ok(idx)
}

/// Duplicates an existing costume into staging without touching the real project folder.
pub fn stage_duplicate_costume(
    project_root: &Path,
    obj: &mut SpriteDef,
    index: usize,
    dirty: &mut ProjectDirtyState,
) -> Result<usize, String> {
    let src = obj.costumes.get(index).cloned().ok_or_else(|| "Índice de disfraz inválido".to_string())?;
    let (new_name, new_rel) = unique_name_and_file(project_root, obj, &format!("{}_copia", src.name), &src.data_format);
    let staged_path = if src.full_path.is_file() {
        dirty.stage_file(&obj.name, &new_rel, &src.full_path)?
    } else {
        src.full_path.clone()
    };
    let mut dup = src;
    dup.name = new_name;
    dup.file = new_rel;
    dup.full_path = staged_path;
    obj.costumes.push(dup);
    let idx = obj.costumes.len() - 1;
    obj.current_costume = idx;
    dirty.mark_object_dirty(&obj.name);
    Ok(idx)
}

/// Deletes a costume in memory and queues its file for removal upon manual Save.
pub fn delete_costume_in_memory(
    obj: &mut SpriteDef,
    index: usize,
    dirty: &mut ProjectDirtyState,
) -> Result<usize, String> {
    if index >= obj.costumes.len() {
        return Err("Índice de disfraz inválido".into());
    }
    let removed = obj.costumes.remove(index);
    let still_used = obj.costumes.iter().any(|c| c.file == removed.file);
    if !still_used {
        dirty.record_deleted_costume_file(&obj.name, &removed.file);
    }
    let new_len = obj.costumes.len();
    let remap = |ci: usize| {
        if new_len == 0 { 0 } else if ci > index { ci - 1 } else { ci.min(new_len - 1) }
    };
    obj.current_costume = remap(obj.current_costume);
    for a in &mut obj.animations {
        a.costume_index = remap(a.costume_index);
        for f in &mut a.frames {
            if let AnimFrameRef::Costume(ref mut ci) = f { *ci = remap(*ci); }
        }
    }
    dirty.mark_object_dirty(&obj.name);
    Ok(obj.current_costume)
}

/// Renames a costume purely in memory and marks the object dirty.
pub fn rename_costume_in_memory(
    obj: &mut SpriteDef,
    index: usize,
    new_name: &str,
    dirty: &mut ProjectDirtyState,
) -> Result<String, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("El nombre del disfraz no puede estar vacío".into());
    }
    let total = obj.costumes.len();
    let target = obj.costumes.get_mut(index).ok_or_else(|| "Índice de disfraz inválido".to_string())?;
    let old_name = std::mem::replace(&mut target.name, trimmed.to_string());
    for n in &mut obj.nodes {
        if n.kind == NodeKind::Costume && (total == 1 || n.name.eq_ignore_ascii_case(&old_name)) {
            n.name = trimmed.to_string();
        }
    }
    dirty.mark_object_dirty(&obj.name);
    Ok(trimmed.to_string())
}

/// Imports a Sparrow XML atlas or SpriteStrip into staging without modifying the real project folder.
pub fn stage_atlas_import(
    obj: &mut SpriteDef,
    req: ImportRequest,
    dirty: &mut ProjectDirtyState,
) -> Result<(String, usize), String> {
    let base = dirty.ensure_staging_dir()?;
    let scratch = base.join("_scratch_import");
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(scratch.join("costumes")).map_err(|e| e.to_string())?;
    let stub_costumes: Vec<Value> = obj.costumes.iter().map(|c| {
        json!({
            "name": c.name, "dataFormat": c.data_format, "file": c.file,
            "bitmapResolution": c.bitmap_resolution,
            "rotationCenterX": c.rotation_center_x, "rotationCenterY": c.rotation_center_y
        })
    }).collect();
    let stub = json!({
        "name": obj.name, "isStage": obj.is_stage, "currentCostume": obj.current_costume,
        "costumes": stub_costumes, "animations": obj.animations
    });
    fs::write(scratch.join("object.json"), serde_json::to_string_pretty(&stub).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;

    let (msg, mode_override, created_names) = match req {
        ImportRequest::SparrowXml { xml_path, img_override, fps, loop_mode } => {
            let imp = import_sparrow_xml_to_object(&scratch, &xml_path, img_override.as_deref(), fps)?;
            let names: Vec<String> = imp.iter().map(|a| a.name.clone()).collect();
            (format!("Atlas XML importado en memoria: {} animación(es)", imp.len()), Some(loop_mode), names)
        }
        ImportRequest::SpriteStrip { image_path, name, frame_w, frame_h, cols, rows, margin, spacing, frame_count, fps, loop_mode } => {
            let a = import_sprite_strip_to_object(&scratch, &image_path, &name, frame_w, frame_h, cols, rows, margin, spacing, frame_count, fps, loop_mode)?;
            (format!("SpriteStrip importado en memoria: '{}' ({} frames)", a.name, a.frames.len()), None, vec![a.name])
        }
    };

    let raw = fs::read_to_string(scratch.join("object.json")).map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let new_costume_val = val.get("costumes").and_then(Value::as_array).and_then(|a| a.last())
        .ok_or_else(|| "El importador no creó un disfraz de atlas".to_string())?;
    let rel_file = new_costume_val.get("file").and_then(Value::as_str).unwrap_or("costumes/atlas.png").to_string();
    let cname = new_costume_val.get("name").and_then(Value::as_str).unwrap_or("atlas").to_string();
    let fmt = new_costume_val.get("dataFormat").and_then(Value::as_str).unwrap_or("png").to_string();
    let rcx = new_costume_val.get("rotationCenterX").and_then(Value::as_f64).unwrap_or(32.0) as f32;
    let rcy = new_costume_val.get("rotationCenterY").and_then(Value::as_f64).unwrap_or(32.0) as f32;
    let staged_img = dirty.stage_file(&obj.name, &rel_file, &scratch.join(&rel_file))?;
    let mut anims: Vec<AnimationDef> = val.get("animations").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    if let Some(m) = mode_override {
        for a in &mut anims {
            if created_names.iter().any(|n| n.eq_ignore_ascii_case(&a.name)) { a.loop_mode = m; }
        }
    }
    let new_ci = obj.costumes.len();
    let logical_size = probe_costume_logical_size(&staged_img, &fmt, 1.0);
    obj.costumes.push(CostumeRef {
        name: cname, data_format: fmt, file: rel_file, full_path: staged_img,
        rotation_center_x: rcx, rotation_center_y: rcy, has_rotation_center: true,
        bitmap_resolution: 1.0, logical_size, nine_slice: None, svg_scale: None,
    });
    obj.current_costume = new_ci;
    obj.animations = anims;
    ensure_costume_node_in_mem(obj);
    dirty.mark_object_dirty(&obj.name);
    let _ = fs::remove_dir_all(&scratch);
    Ok((msg, new_ci))
}


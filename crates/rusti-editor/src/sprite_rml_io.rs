use crate::object_io::find_object_dir;
use rusti_player::costume_metrics::probe_costume_logical_size;
use rusti_player::project::SpriteDef;
use rusti_player::rml::{
    serialize_rml, RmlCategory, RmlHitbox, RmlPivot, RmlSprite,
};
use rusti_player::rml_bridge::sync_sprite_from_rml;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn sanitize_stem(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let trimmed = s.trim_matches('_');
    if trimmed.is_empty() { "frame".into() } else { trimmed.to_string() }
}

/// Ensures `sprite.rml_sprite` is initialized in memory (`RmlSprite::empty()` if absent).
pub fn ensure_rml_sprite(obj: &mut SpriteDef) -> &mut RmlSprite {
    obj.rml_sprite.get_or_insert_with(RmlSprite::empty)
}

/// Writes `objects/<Name>/sprite.rml` inside `project_root` (usually `work_dir`).
pub fn write_rml_to_dir(project_root: &Path, obj: &SpriteDef) -> Result<(), String> {
    let Some(ref rml) = obj.rml_sprite else { return Ok(()) };
    let obj_dir = find_object_dir(&project_root.join("objects"), &obj.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", obj.name))?;
    let text = serialize_rml(rml);
    fs::write(obj_dir.join("sprite.rml"), text)
        .map_err(|e| format!("Error guardando sprite.rml: {}", e))
}

/// Synchronizes runtime mirror fields (`costumes`, `animations`, `category_defs`, `hitbox`, `hitboxes`)
/// from `obj.rml_sprite` pointing relative paths into `work_dir/objects/<Name>/`.
pub fn sync_object_from_rml_in_memory(work_dir: &Path, obj: &mut SpriteDef) {
    let obj_dir = find_object_dir(&work_dir.join("objects"), &obj.name)
        .unwrap_or_else(|| work_dir.join("objects").join(&obj.name));
    sync_sprite_from_rml(&obj_dir, obj);
}

/// Generates a unique sanitized filename inside `frames/` avoiding collisions with disk and `rml`.
pub fn unique_frame_rel_path(frames_dir: &Path, rml: &RmlSprite, stem_raw: &str, ext: &str) -> String {
    let stem = sanitize_stem(stem_raw);
    let existing: HashSet<String> = rml.all_frame_paths().into_iter().map(|s| s.to_ascii_lowercase()).collect();
    let mut name = format!("{}.{}", stem, ext);
    let mut idx = 2usize;
    loop {
        let rel = format!("frames/{}", name);
        let taken_mem = existing.contains(&rel.to_ascii_lowercase());
        let taken_disk = frames_dir.join(&name).exists();
        if !taken_mem && !taken_disk {
            return rel;
        }
        name = format!("{}_{}.{}", stem, idx, ext);
        idx += 1;
    }
}

/// Copies one or more PNG/SVG files into `work_dir/objects/<Name>/frames/` and appends them to the
/// target category. If `.rml` had zero categories, automatically creates `"default"`.
/// Returns `(active_category_index, added_count)`.
pub fn import_images_to_work_dir(
    work_dir: &Path,
    obj: &mut SpriteDef,
    target_cat_idx: Option<usize>,
    sources: &[PathBuf],
) -> Result<(usize, usize), String> {
    if sources.is_empty() {
        return Err("No se seleccionó ninguna imagen".into());
    }
    let obj_dir = find_object_dir(&work_dir.join("objects"), &obj.name)
        .ok_or_else(|| format!("No se encontró carpeta para '{}'", obj.name))?;
    let frames_dir = obj_dir.join("frames");
    fs::create_dir_all(&frames_dir).map_err(|e| format!("Error creando frames/: {}", e))?;

    let mut rel_paths = Vec::with_capacity(sources.len());
    {
        let rml = ensure_rml_sprite(obj);
        for src in sources {
            let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ext != "png" && ext != "svg" {
                return Err(format!("Formato no soportado '.{}' (usa PNG o SVG)", ext));
            }
            if !src.is_file() {
                return Err(format!("No se encontró '{}'", src.display()));
            }
            let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("frame");
            let rel = unique_frame_rel_path(&frames_dir, rml, stem, &ext);
            let dst = obj_dir.join(&rel);
            fs::copy(src, &dst).map_err(|e| format!("Error copiando '{}': {}", src.display(), e))?;
            // Reserve path in memory during multi-file loop to prevent intra-batch collisions.
            if rml.categories.is_empty() {
                rml.categories.push(RmlCategory::default());
            }
            let ci = target_cat_idx.filter(|&i| i < rml.categories.len()).unwrap_or(0);
            rml.categories[ci].frames.push(rel.clone());
            rel_paths.push(rel);
        }
    }
    let active_ci = target_cat_idx
        .filter(|&i| obj.rml_sprite.as_ref().is_some_and(|r| i < r.categories.len()))
        .unwrap_or(0);
    sync_object_from_rml_in_memory(work_dir, obj);
    let _ = write_rml_to_dir(work_dir, obj);
    Ok((active_ci, rel_paths.len()))
}

/// Deletes unreferenced files inside `dest_root/objects/<Name>/frames/` ONLY when saving to `saved_path`.
/// Keeping unreferenced files in `work_dir/objects/<Name>/frames/` allows `Ctrl+Z` to restore deleted frames!
pub fn cleanup_orphan_rml_frames(dest_root: &Path, objects: &[SpriteDef]) -> Result<usize, String> {
    let mut removed = 0usize;
    let objects_root = dest_root.join("objects");
    for obj in objects {
        let Some(ref rml) = obj.rml_sprite else { continue };
        let Some(obj_dir) = find_object_dir(&objects_root, &obj.name) else { continue };
        let frames_dir = obj_dir.join("frames");
        if !frames_dir.is_dir() { continue; }
        let referenced: HashSet<String> = rml
            .all_frame_paths()
            .into_iter()
            .map(|rel| rel.replace('\\', "/").to_ascii_lowercase())
            .collect();
        let Ok(entries) = fs::read_dir(&frames_dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() { continue; }
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else { continue };
            let rel = format!("frames/{}", fname).to_ascii_lowercase();
            if !referenced.contains(&rel) {
                fs::remove_file(&path).map_err(|e| format!("Error limpiando '{}': {}", path.display(), e))?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

/// Returns `(frame_w, frame_h, pivot_x, pivot_y)` in logical image coordinates for a category.
pub fn resolve_frame_and_pivot(
    work_dir: &Path,
    obj: &SpriteDef,
    cat: &RmlCategory,
    frame_idx: usize,
    tex_size: Option<(f32, f32)>,
) -> (f32, f32, f32, f32) {
    let frame_rel = cat.frames.get(frame_idx).or_else(|| cat.frames.first());
    let (w, h) = cat.frame_rect(frame_idx).or_else(|| cat.frame_rect(0)).map(|af| rusti_player::animation::atlas_frame_logical_size(&af)).or_else(|| frame_rel
        .and_then(|rel| {
            let norm = rel.replace('\\', "/");
            obj.costumes.iter().find(|c| c.file == norm).and_then(|c| c.logical_size).or_else(|| {
                let obj_dir = find_object_dir(&work_dir.join("objects"), &obj.name)?;
                let full = obj_dir.join(&norm);
                let ext = full.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
                probe_costume_logical_size(&full, &ext, 1.0)
            })
        })
        .or(tex_size)).unwrap_or((64.0, 64.0));
    let (fw, fh) = (w.max(1.0), h.max(1.0));
    let (px, py) = match cat.pivot {
        RmlPivot::Auto => (fw * 0.5, fh * 0.5),
        RmlPivot::Fixed(x, y) => (x, y),
    };
    (fw, fh, px, py)
}

/// Exact unified-pivot auto-fit formula:
/// `offset_x = (frame_w / 2) - pivot_x`, `offset_y = pivot_y - (frame_h / 2)` (`+Y` world up vs `+Y` image down).
pub fn fit_hitbox_to_frame(frame_w: f32, frame_h: f32, pivot_x: f32, pivot_y: f32, current: &RmlHitbox) -> RmlHitbox {
    let fw = frame_w.max(1.0);
    let fh = frame_h.max(1.0);
    let ox = round_half((fw * 0.5) - pivot_x);
    let oy = round_half(pivot_y - (fh * 0.5));
    match *current {
        RmlHitbox::Circle { trigger, debug, .. } => {
            RmlHitbox::Circle { r: round_half((fw.min(fh) * 0.5).max(1.0)), ox, oy, trigger, debug }
        }
        RmlHitbox::Rect { trigger, debug, .. } => {
            RmlHitbox::Rect { w: round_half(fw), h: round_half(fh), ox, oy, trigger, debug }
        }
        RmlHitbox::None => {
            RmlHitbox::Rect { w: round_half(fw), h: round_half(fh), ox, oy, trigger: false, debug: false }
        }
    }
}

pub fn round_half(v: f32) -> f32 { (v * 2.0).round() * 0.5 }

pub fn apply_pivot_to_all_categories(rml: &mut RmlSprite, pivot: RmlPivot) {
    for cat in &mut rml.categories { cat.pivot = pivot; }
}

pub fn apply_hitbox_to_all_categories(rml: &mut RmlSprite, hitbox: &RmlHitbox) {
    for cat in &mut rml.categories { cat.hitbox = hitbox.clone(); }
}

pub fn unique_category_name(rml: &RmlSprite, base: &str) -> String {
    let stem = if base.trim().is_empty() { "categoria" } else { base.trim() };
    if !rml.categories.iter().any(|c| c.name.eq_ignore_ascii_case(stem)) { return stem.to_string(); }
    let mut i = 2usize;
    loop {
        let cand = format!("{}_{}", stem, i);
        if !rml.categories.iter().any(|c| c.name.eq_ignore_ascii_case(&cand)) { return cand; }
        i += 1;
    }
}

pub fn add_category(rml: &mut RmlSprite, base: &str) -> usize {
    let name = unique_category_name(rml, base);
    rml.categories.push(RmlCategory { name, ..RmlCategory::default() });
    rml.categories.len() - 1
}

pub fn duplicate_category(rml: &mut RmlSprite, idx: usize) -> Option<usize> {
    let mut dup = rml.categories.get(idx)?.clone();
    dup.name = unique_category_name(rml, &format!("{}_copia", dup.name));
    rml.categories.insert(idx + 1, dup);
    Some(idx + 1)
}

pub fn move_category(rml: &mut RmlSprite, idx: usize, delta: isize) -> Option<usize> {
    let target = idx as isize + delta;
    if idx >= rml.categories.len() || target < 0 || target >= rml.categories.len() as isize { return None; }
    let t = target as usize;
    rml.categories.swap(idx, t);
    Some(t)
}

/// Removes a category reference from `.rml` without deleting files from `work_dir/frames/`.
pub fn delete_category(rml: &mut RmlSprite, idx: usize) -> Option<usize> {
    if idx >= rml.categories.len() { return None; }
    rml.categories.remove(idx);
    if rml.categories.is_empty() { None } else { Some(idx.min(rml.categories.len() - 1)) }
}

pub fn move_frame(cat: &mut RmlCategory, idx: usize, delta: isize) -> Option<usize> {
    let target = idx as isize + delta;
    if idx >= cat.frames.len() || target < 0 || target >= cat.frames.len() as isize { return None; }
    let t = target as usize;
    cat.ensure_frame_rects_len();
    cat.frames.swap(idx, t);
    cat.frame_rects.swap(idx, t);
    Some(t)
}

/// Removes a frame reference from `.rml` without deleting the physical image in `work_dir/frames/`.
pub fn remove_frame(cat: &mut RmlCategory, idx: usize) -> Option<usize> {
    if idx >= cat.frames.len() { return None; }
    cat.ensure_frame_rects_len();
    cat.frames.remove(idx);
    cat.frame_rects.remove(idx);
    if cat.frames.is_empty() { None } else { Some(idx.min(cat.frames.len() - 1)) }
}

/// Finds the deduplicated `CostumeRef` index matching a `.rml` relative frame path.
pub fn find_costume_index_for_frame(obj: &SpriteDef, frame_rel: &str) -> Option<usize> {
    let norm = frame_rel.replace('\\', "/");
    obj.costumes.iter().position(|c| c.file == norm)
}


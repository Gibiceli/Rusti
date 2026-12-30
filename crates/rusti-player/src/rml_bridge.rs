use crate::animation::{AnimFrameRef, AnimationDef};
use crate::costume_metrics::probe_costume_logical_size;
use crate::project_types::{CategoryCollisionDef, CostumeRef, HitboxConfig, SpriteDef};
use crate::rml::{RmlCategory, RmlPivot, RmlSprite};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct RmlLoadedData {
    pub costumes: Vec<CostumeRef>,
    pub animations: Vec<AnimationDef>,
    pub category_defs: Vec<CategoryCollisionDef>,
    pub initial_category_idx: Option<usize>,
    pub initial_costume: usize,
    pub initial_hitbox: HitboxConfig,
    pub initial_hitboxes: Vec<crate::project_types::NamedHitbox>,
}

/// Resolves a category's pivot in logical image coordinates using the first frame size if `Auto`.
pub fn resolve_category_pivot(
    object_dir: &Path,
    cat: &RmlCategory,
    size_cache: &mut HashMap<String, Option<(f32, f32)>>,
) -> (f32, f32) {
    match cat.pivot {
        RmlPivot::Fixed(px, py) => (px, py),
        RmlPivot::Auto => {
            if let Some(af) = cat.frame_rect(0) {
                let (lw, lh) = crate::animation::atlas_frame_logical_size(&af);
                return (lw * 0.5, lh * 0.5);
            }
            let Some(first) = cat.frames.first() else { return (32.0, 32.0); };
            let norm = first.replace('\\', "/");
            let sz = *size_cache.entry(norm.clone()).or_insert_with(|| {
                let full = object_dir.join(&norm);
                let ext = full.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
                probe_costume_logical_size(&full, &ext, 1.0)
            });
            sz.map(|(w, h)| (w * 0.5, h * 0.5)).unwrap_or((32.0, 32.0))
        }
    }
}

/// Returns the index of the initial category: `"default"` (case-insensitive) if present, else `0`.
pub fn initial_category_index(rml: &RmlSprite) -> Option<usize> {
    if rml.categories.is_empty() {
        return None;
    }
    rml.categories
        .iter()
        .position(|c| c.name.eq_ignore_ascii_case("default"))
        .or(Some(0))
}

/// Translates a parsed `RmlSprite` into deduplicated `CostumeRef`s, `AnimationDef`s,
/// and per-category collision/pivot definitions. Compiles cleanly under `--no-default-features`.
pub fn build_from_rml(object_dir: &Path, rml: &RmlSprite) -> RmlLoadedData {
    let svg_scale = rml.settings.svg_scale.to_option();
    let nine_slice = rml.settings.nine_slice;

    let mut path_to_costume: HashMap<String, usize> = HashMap::new();
    let mut size_cache: HashMap<String, Option<(f32, f32)>> = HashMap::new();
    let mut costumes: Vec<CostumeRef> = Vec::new();
    let mut animations: Vec<AnimationDef> = Vec::with_capacity(rml.categories.len());
    let mut category_defs: Vec<CategoryCollisionDef> = Vec::with_capacity(rml.categories.len());

    for cat in &rml.categories {
        let resolved_pivot = resolve_category_pivot(object_dir, cat, &mut size_cache);
        let mut frame_refs: Vec<AnimFrameRef> = Vec::with_capacity(cat.frames.len());
        let mut first_costume_idx: Option<usize> = None;

        for (fi, rel_raw) in cat.frames.iter().enumerate() {
            let rel = rel_raw.replace('\\', "/");
            if rel.is_empty() {
                continue;
            }
            let ci = if let Some(&existing) = path_to_costume.get(&rel) {
                existing
            } else {
                let full_path = object_dir.join(&rel);
                let data_format = full_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("png")
                    .to_ascii_lowercase();
                let logical_size = *size_cache
                    .entry(rel.clone())
                    .or_insert_with(|| probe_costume_logical_size(&full_path, &data_format, 1.0));
                let name = Path::new(&rel)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("frame")
                    .to_string();
                let new_ci = costumes.len();
                costumes.push(CostumeRef {
                    name,
                    data_format,
                    file: rel.clone(),
                    full_path,
                    rotation_center_x: resolved_pivot.0,
                    rotation_center_y: resolved_pivot.1,
                    has_rotation_center: true,
                    bitmap_resolution: 1.0,
                    logical_size,
                    nine_slice,
                    svg_scale: if rel.to_ascii_lowercase().ends_with(".svg") { svg_scale } else { None },
                });
                path_to_costume.insert(rel, new_ci);
                new_ci
            };
            if first_costume_idx.is_none() {
                first_costume_idx = Some(ci);
            }
            frame_refs.push(match cat.frame_rect(fi) {
                Some(af) => AnimFrameRef::Atlas(af),
                None => AnimFrameRef::Costume(ci),
            });
        }

        let fps = if cat.fps.is_finite() && cat.fps > 0.0 { cat.fps } else { 12.0 };
        animations.push(AnimationDef {
            name: cat.name.clone(),
            costume_index: first_costume_idx.unwrap_or(0),
            fps,
            loop_mode: cat.loop_mode.to_anim_loop_mode(),
            frames: frame_refs,
        });
        category_defs.push(CategoryCollisionDef {
            name: cat.name.clone(),
            pivot: resolved_pivot,
            hitbox: cat.hitbox.to_hitbox_config(),
            sensors: cat.sensors.iter().map(|s| s.to_named_hitbox()).collect(),
        });
    }

    let initial_category_idx = initial_category_index(rml);
    let (initial_costume, initial_hitbox, initial_hitboxes) = match initial_category_idx {
        Some(idx) => {
            let ci = animations.get(idx).map(|a| a.costume_index).unwrap_or(0);
            let cd = &category_defs[idx];
            (ci, cd.hitbox.clone(), cd.sensors.clone())
        }
        None => (0, HitboxConfig::default(), Vec::new()),
    };

    RmlLoadedData {
        costumes,
        animations,
        category_defs,
        initial_category_idx,
        initial_costume,
        initial_hitbox,
        initial_hitboxes,
    }
}

/// Rebuilds a `SpriteDef`'s runtime mirror fields from its in-memory `rml_sprite`.
pub fn sync_sprite_from_rml(object_dir: &Path, sprite: &mut SpriteDef) {
    let Some(ref rml) = sprite.rml_sprite else { return };
    let loaded = build_from_rml(object_dir, rml);
    sprite.costumes = loaded.costumes;
    sprite.animations = loaded.animations;
    sprite.category_defs = loaded.category_defs;
    sprite.current_costume = loaded.initial_costume.min(sprite.costumes.len().saturating_sub(1));
    sprite.hitbox = loaded.initial_hitbox;
    sprite.hitboxes = loaded.initial_hitboxes;
}


use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use rusti_player::costume::{load_costume_image_scaled, rasterize_svg};
use rusti_player::costume_metrics::probe_costume_logical_size;
use rusti_player::rml::{RmlSmooth, RmlSprite};
use rusti_player::svg_dynamic::select_svg_bucket;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const MAX_UNUSED_STUDIO_TEXTURES: usize = 32;

/// Path + mtime + render-settings key ensuring Studio thumbnails and canvas frames
/// can never mix up images when `.rml` categories or frames are deleted or reordered.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StudioTexKey {
    pub path: PathBuf,
    pub mtime_ns: u128,
    pub svg_scale: Option<u8>,
    pub svg_bucket: u32,
    pub smooth: bool,
}

#[derive(Default)]
pub struct SpriteStudioTexCache {
    textures: HashMap<StudioTexKey, TextureHandle>,
    rel_to_key: HashMap<String, StudioTexKey>,
    auto_buckets: HashMap<PathBuf, u32>,
}

pub fn normalize_rel_frame_path(rel: &str) -> String {
    rel.replace('\\', "/")
}

pub fn file_mtime_ns(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub fn build_studio_tex_key(
    obj_dir: &Path,
    rel: &str,
    svg_scale: Option<u8>,
    svg_bucket: u32,
    smooth: bool,
) -> Option<StudioTexKey> {
    let norm = normalize_rel_frame_path(rel);
    if norm.is_empty() {
        return None;
    }
    let full = obj_dir.join(&norm);
    let mtime_ns = file_mtime_ns(&full);
    Some(StudioTexKey {
        path: full,
        mtime_ns,
        svg_scale,
        svg_bucket,
        smooth,
    })
}

impl SpriteStudioTexCache {
    pub fn clear(&mut self) {
        self.textures.clear();
        self.rel_to_key.clear();
        self.auto_buckets.clear();
    }

    pub fn invalidate_path(&mut self, path: &Path) {
        self.textures.retain(|k, _| k.path != path);
        self.auto_buckets.remove(path);
    }

    pub fn ensure_rml_frames(
        &mut self,
        ctx: &egui::Context,
        obj_dir: &Path,
        rml: &RmlSprite,
        default_smooth: bool,
        active_svg_demand: Option<(&str, f32)>,
    ) {
        let svg_scale = rml.settings.svg_scale.to_option();
        let smooth = match rml.settings.smooth {
            RmlSmooth::Auto => default_smooth,
            RmlSmooth::True => true,
            RmlSmooth::False => false,
        };
        let active_norm = active_svg_demand.map(|(rel, px)| (normalize_rel_frame_path(rel), px));
        self.rel_to_key.clear();
        let mut active_paths: HashSet<PathBuf> = HashSet::new();

        for rel in rml.all_frame_paths() {
            let norm = normalize_rel_frame_path(&rel);
            if norm.is_empty() || self.rel_to_key.contains_key(&norm) {
                continue;
            }
            let full = obj_dir.join(&norm);
            let ext = full
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png")
                .to_ascii_lowercase();
            let is_svg = ext == "svg";
            let bucket = if is_svg && svg_scale.is_none() {
                let demand = active_norm
                    .as_ref()
                    .filter(|(n, _)| n == &norm)
                    .map(|(_, px)| *px)
                    .unwrap_or(0.0);
                let base_px = probe_costume_logical_size(&full, &ext, 1.0)
                    .map(|(w, h)| w.max(h))
                    .unwrap_or(64.0);
                let target = select_svg_bucket(base_px.max(demand));
                let entry = self.auto_buckets.entry(full.clone()).or_insert(target);
                if target > *entry {
                    *entry = target;
                }
                *entry
            } else {
                0
            };

            let Some(key) = build_studio_tex_key(obj_dir, &norm, svg_scale, bucket, smooth) else {
                continue;
            };
            active_paths.insert(key.path.clone());
            if !self.textures.contains_key(&key) {
                if !key.path.is_file() {
                    continue;
                }
                let img = if is_svg && svg_scale.is_none() {
                    let src = fs::read_to_string(&key.path).unwrap_or_default();
                    rasterize_svg(&src, bucket as usize)
                        .unwrap_or_else(|| load_costume_image_scaled(&key.path, &ext, svg_scale))
                } else {
                    load_costume_image_scaled(&key.path, &ext, svg_scale)
                };
                // Drop stale versions for the exact same file path (changed mtime/scale/bucket/smooth).
                self.textures.retain(|k, _| k.path != key.path);
                let opts = if smooth { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
                let color_img = ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
                let tex_id = format!(
                    "studio_path_{}_{}_{}_{}_{}",
                    key.path.display(),
                    key.mtime_ns,
                    key.svg_scale.unwrap_or(0),
                    key.svg_bucket,
                    key.smooth as u8
                );
                let handle = ctx.load_texture(tex_id, color_img, opts);
                self.textures.insert(key.clone(), handle);
            }
            self.rel_to_key.insert(norm, key);
        }
        self.auto_buckets.retain(|p, _| active_paths.contains(p));
        if self.textures.len() > active_paths.len() + MAX_UNUSED_STUDIO_TEXTURES {
            self.textures.retain(|k, _| active_paths.contains(&k.path));
        }
    }

    pub fn get(&self, rel: &str) -> Option<&TextureHandle> {
        let norm = normalize_rel_frame_path(rel);
        let key = self.rel_to_key.get(&norm)?;
        self.textures.get(key)
    }
}


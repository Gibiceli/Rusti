//! Lightweight always-on thumbnail cache for the left object tree (`object_tree.rs`).
//!
//! Runs independently of the right `Vista previa` panel so objects never show the fallback
//! green circle when the preview panel is hidden, and updates automatically when the active
//! costume/sprite file changes on disk or in memory.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use rusti_player::costume::{load_costume_image_scaled, RasterImage};
use rusti_player::project::SpriteDef;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const MAX_THUMB_DIM: usize = 96;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbKey {
    pub path: PathBuf,
    pub mtime_ns: u128,
    pub len: u64,
    pub smooth: bool,
}

struct ThumbEntry {
    key: ThumbKey,
    tex: Option<TextureHandle>,
}

#[derive(Default)]
pub struct TreeThumbnailCache {
    entries: HashMap<usize, ThumbEntry>,
}

impl TreeThumbnailCache {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn get(&self, obj_idx: usize) -> Option<&TextureHandle> {
        self.entries.get(&obj_idx).and_then(|e| e.tex.as_ref())
    }

    /// Ensures every object has an up-to-date thumbnail (downscaled to `<= 96x96`).
    pub fn sync_all(
        &mut self,
        ctx: &egui::Context,
        objects: &[SpriteDef],
        default_smooth: bool,
    ) {
        self.entries.retain(|&idx, _| idx < objects.len());
        for (idx, obj) in objects.iter().enumerate() {
            let Some((path, fmt, svg_scale)) = resolve_object_thumb_source(obj) else {
                self.entries.remove(&idx);
                continue;
            };
            let smooth = match obj.rml_sprite.as_ref().map(|r| r.settings.smooth) {
                Some(rusti_player::rml::RmlSmooth::True) => true,
                Some(rusti_player::rml::RmlSmooth::False) => false,
                _ => default_smooth,
            };
            let key = build_thumb_key(&path, smooth);
            if self.entries.get(&idx).is_some_and(|e| e.key == key) {
                continue;
            }
            let img = load_costume_image_scaled(&path, &fmt, svg_scale.map(|s| s.min(2)));
            let small = downscale_rgba(&img, MAX_THUMB_DIM);
            let opts = if smooth { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
            let tex = if small.width > 0 && small.height > 0 {
                let ci = ColorImage::from_rgba_unmultiplied([small.width, small.height], &small.rgba);
                Some(ctx.load_texture(format!("tree_thumb_{}", idx), ci, opts))
            } else {
                None
            };
            self.entries.insert(idx, ThumbEntry { key, tex });
        }
    }
}

pub fn build_thumb_key(path: &Path, smooth: bool) -> ThumbKey {
    let (mtime_ns, len) = fs::metadata(path)
        .ok()
        .map(|m| {
            let t = m
                .modified()
                .ok()
                .and_then(|s| s.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            (t, m.len())
        })
        .unwrap_or((0, 0));
    ThumbKey { path: path.to_path_buf(), mtime_ns, len, smooth }
}

fn resolve_object_thumb_source(obj: &SpriteDef) -> Option<(PathBuf, String, Option<u8>)> {
    if obj.costumes.is_empty() {
        return None;
    }
    let idx = obj.current_costume.min(obj.costumes.len() - 1);
    let c = &obj.costumes[idx];
    if c.full_path.as_os_str().is_empty() {
        return None;
    }
    Some((c.full_path.clone(), c.data_format.clone(), c.svg_scale))
}

pub fn downscale_rgba(src: &RasterImage, max_dim: usize) -> RasterImage {
    if src.width == 0 || src.height == 0 || max_dim == 0 {
        return RasterImage { width: 0, height: 0, rgba: Vec::new() };
    }
    if src.width <= max_dim && src.height <= max_dim {
        return src.clone();
    }
    let scale = (max_dim as f32 / src.width as f32).min(max_dim as f32 / src.height as f32);
    let nw = ((src.width as f32 * scale).round() as usize).max(1);
    let nh = ((src.height as f32 * scale).round() as usize).max(1);
    let mut out = vec![0u8; nw * nh * 4];
    for dy in 0..nh {
        let sy = ((dy * src.height) / nh).min(src.height - 1);
        for dx in 0..nw {
            let sx = ((dx * src.width) / nw).min(src.width - 1);
            let si = (sy * src.width + sx) * 4;
            let di = (dy * nw + dx) * 4;
            out[di..di + 4].copy_from_slice(&src.rgba[si..si + 4]);
        }
    }
    RasterImage { width: nw, height: nh, rgba: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downscales_large_images_and_invalidates_key_on_file_change() {
        let big = RasterImage { width: 256, height: 128, rgba: vec![200u8; 256 * 128 * 4] };
        let small = downscale_rgba(&big, 96);
        assert_eq!(small.width, 96);
        assert_eq!(small.height, 48);
        assert_eq!(small.rgba.len(), 96 * 48 * 4);

        let p = std::env::temp_dir().join(format!("rusti_thumb_key_{}.txt", std::process::id()));
        let _ = fs::write(&p, b"a");
        let k1 = build_thumb_key(&p, true);
        let _ = fs::write(&p, b"longer_content");
        let k2 = build_thumb_key(&p, true);
        let k3 = build_thumb_key(&p, false);
        assert_ne!(k1, k2);
        assert_ne!(k2, k3);
        let _ = fs::remove_file(&p);
    }
}


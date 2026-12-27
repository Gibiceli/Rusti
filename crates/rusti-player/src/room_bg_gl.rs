//! GPU texture cache for `RoomLayerKind::Background { image }` (PNG/SVG relative to project root).

use crate::costume::load_costume_image;
use crate::costume_metrics::probe_costume_logical_size;
use crate::renderer_shaders::{apply_tex_filter, RawSpriteImage};
use crate::rooms::{RoomDef, RoomLayerKind};
use crate::tilemap::TilemapData;
use eframe::glow::{self, HasContext};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

fn file_mtime_ns(path: &Path) -> u128 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Rejects absolute paths, drive prefixes, and `..` traversal so room images stay inside the project.
pub fn resolve_safe_project_image(root: &Path, rel: &str) -> Option<PathBuf> {
    let trimmed = rel.trim().replace('\\', "/");
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(&trimmed);
    if p.is_absolute() {
        return None;
    }
    for comp in p.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let full = root.join(p);
    full.is_file().then_some(full)
}

#[derive(Default)]
pub struct RoomBgGlCache {
    raw_images: HashMap<String, Arc<RawSpriteImage>>,
    raw_mtimes: HashMap<String, u128>,
    logical_sizes: HashMap<String, (f32, f32)>,
    gl_textures: HashMap<String, glow::Texture>,
    tex_smooth: HashMap<String, bool>,
    missing_keys: HashSet<String>,
    pending_delete: Vec<String>,
    pending_clear: bool,
    last_room_name: Option<String>,
}

impl RoomBgGlCache {
    pub fn new_shared() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    pub fn request_clear(cache: &Arc<Mutex<Self>>) {
        if let Ok(mut g) = cache.lock() {
            g.pending_clear = true;
            g.pending_delete.clear();
            g.raw_images.clear();
            g.raw_mtimes.clear();
            g.logical_sizes.clear();
            g.missing_keys.clear();
            g.last_room_name = None;
        }
    }

    pub fn has_pending_clear(&self) -> bool {
        self.pending_clear || !self.pending_delete.is_empty()
    }

    /// Loads missing background images for `room` and schedules GL deletion for unused room backgrounds.
    pub fn sync_for_room(&mut self, root: &Path, room: &RoomDef) -> HashMap<String, (f32, f32)> {
        self.sync_for_room_with_tilemaps(root, room, &[])
    }

    /// Loads missing background and tilemap tileset images for `room`, reloading modified files.
    pub fn sync_for_room_with_tilemaps(
        &mut self,
        root: &Path,
        room: &RoomDef,
        tilemaps: &[TilemapData],
    ) -> HashMap<String, (f32, f32)> {
        let mut needed: HashSet<String> = HashSet::new();
        for layer in &room.layers {
            if !layer.visible { continue; }
            match &layer.kind {
                RoomLayerKind::Background { image: Some(img), .. } => {
                    let key = img.trim();
                    if !key.is_empty() { needed.insert(key.to_string()); }
                }
                RoomLayerKind::Tilemap { tilemap, .. } => {
                    let tm_name = tilemap.trim();
                    if let Some(tm) = tilemaps.iter().find(|t| t.name.eq_ignore_ascii_case(tm_name)) {
                        if let Some(ts) = tm.tileset.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                            needed.insert(ts.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        if self.last_room_name.as_deref() != Some(room.name.as_str()) {
            self.last_room_name = Some(room.name.clone());
            self.missing_keys.clear();
        }
        let stale: Vec<String> = self.raw_images.keys().filter(|k| !needed.contains(*k)).cloned().collect();
        for k in stale {
            self.raw_images.remove(&k);
            self.raw_mtimes.remove(&k);
            self.logical_sizes.remove(&k);
            if !self.pending_delete.contains(&k) { self.pending_delete.push(k); }
        }
        let stale_gl: Vec<String> = self.gl_textures.keys().filter(|k| !needed.contains(*k) && !self.pending_delete.contains(*k)).cloned().collect();
        for k in stale_gl { self.pending_delete.push(k); }

        for key in needed {
            let Some(full) = resolve_safe_project_image(root, &key) else {
                self.missing_keys.insert(key);
                continue;
            };
            self.missing_keys.remove(&key);
            let mtime = file_mtime_ns(&full);
            if self.raw_images.contains_key(&key) && self.raw_mtimes.get(&key) == Some(&mtime) {
                continue;
            }
            if self.gl_textures.contains_key(&key) && !self.pending_delete.contains(&key) {
                self.pending_delete.push(key.clone());
            }
            let ext = full.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
            let img = load_costume_image(&full, &ext);
            let logical = probe_costume_logical_size(&full, &ext, 1.0)
                .filter(|(w, h)| w.is_finite() && h.is_finite() && *w >= 1.0 && *h >= 1.0)
                .unwrap_or((img.width.max(1) as f32, img.height.max(1) as f32));
            self.raw_images.insert(key.clone(), Arc::new(RawSpriteImage { width: img.width, height: img.height, rgba: img.rgba }));
            self.raw_mtimes.insert(key.clone(), mtime);
            self.logical_sizes.insert(key, logical);
        }
        self.logical_sizes.clone()
    }

    pub(crate) unsafe fn flush_pending_clear(&mut self, gl: &glow::Context) {
        if self.pending_clear {
            for (_, tex) in self.gl_textures.drain() {
                gl.delete_texture(tex);
            }
            self.tex_smooth.clear();
            self.pending_delete.clear();
            self.pending_clear = false;
            return;
        }
        for key in self.pending_delete.drain(..) {
            if let Some(tex) = self.gl_textures.remove(&key) {
                gl.delete_texture(tex);
            }
            self.tex_smooth.remove(&key);
        }
    }

    pub(crate) unsafe fn ensure_texture(
        &mut self,
        gl: &glow::Context,
        key: &str,
        smooth: bool,
    ) -> Option<glow::Texture> {
        if let Some(&tex) = self.gl_textures.get(key) {
            if self.tex_smooth.get(key) != Some(&smooth) {
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                apply_tex_filter(gl, smooth);
                gl.bind_texture(glow::TEXTURE_2D, None);
                self.tex_smooth.insert(key.to_string(), smooth);
            }
            return Some(tex);
        }
        let img = self.raw_images.get(key)?;
        let tex = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.tex_image_2d(
            glow::TEXTURE_2D, 0, glow::RGBA as i32,
            img.width as i32, img.height as i32, 0,
            glow::RGBA, glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&img.rgba)),
        );
        gl.generate_mipmap(glow::TEXTURE_2D);
        apply_tex_filter(gl, smooth);
        gl.bind_texture(glow::TEXTURE_2D, None);
        self.gl_textures.insert(key.to_string(), tex);
        self.tex_smooth.insert(key.to_string(), smooth);
        Some(tex)
    }

    /// Returns the number of currently tracked GL textures (diagnostics/tests).
    pub fn cached_raw_count(&self) -> usize {
        self.raw_images.len()
    }
}


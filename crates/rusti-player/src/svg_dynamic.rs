use crate::costume::{rasterize_svg, RasterImage, SVG_MAX_TEXTURE_DIM};
use crate::project_types::CostumeRef;
use std::collections::HashMap;
use std::fs;

/// Power-of-two texture size buckets used for automatic dynamic SVG rasterization.
pub const SVG_AUTO_BUCKETS: [u32; 4] = [256, 512, 1024, 2048];

/// Selects the smallest power-of-two bucket in `[256, 512, 1024, 2048]` covering `needed_px`.
#[inline]
pub fn select_svg_bucket(needed_px: f32) -> u32 {
    let px = if needed_px.is_finite() { needed_px.max(0.0) } else { 0.0 };
    if px <= 256.0 {
        256
    } else if px <= 512.0 {
        512
    } else if px <= 1024.0 {
        1024
    } else {
        SVG_MAX_TEXTURE_DIM as u32
    }
}

/// Cached SVG source entry for dynamic bucket re-rasterization without disk I/O.
#[derive(Debug, Clone)]
pub struct DynamicSvgEntry {
    pub svg_text: String,
    pub logical_size: (f32, f32),
    pub current_bucket: u32,
    pub fixed_scale: Option<u8>,
}

/// Per-renderer cache of parsed/loaded SVG sources in `Auto` (`svg_scale: None`) mode.
/// Upgrades strictly monotonically (anti-thrashing) and re-rasterizes at most 1 costume per frame.
#[derive(Debug, Default)]
pub struct DynamicSvgCache {
    entries: HashMap<(usize, usize), DynamicSvgEntry>,
    pub upgrades_performed: u64,
}

impl DynamicSvgCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.upgrades_performed = 0;
    }

    pub fn remove_object(&mut self, template_idx: usize) {
        self.entries.retain(|(si, _), _| *si != template_idx);
    }

    pub fn is_auto(&self, key: (usize, usize)) -> bool {
        self.entries.get(&key).is_some_and(|e| e.fixed_scale.is_none())
    }

    pub fn current_bucket(&self, key: (usize, usize)) -> Option<u32> {
        self.entries.get(&key).map(|e| e.current_bucket)
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// Registers an SVG costume source from disk. Fixed `svg_scale: Some(1..=8)` entries are
    /// recorded only as non-upgrading entries so manual overrides are strictly respected.
    pub fn register_costume_file(
        &mut self,
        key: (usize, usize),
        cref: &CostumeRef,
        initial_bucket: u32,
    ) {
        if !cref.data_format.eq_ignore_ascii_case("svg") {
            self.entries.remove(&key);
            return;
        }
        let logical = cref.logical_size.unwrap_or((64.0, 64.0));
        if let Some(fixed) = cref.svg_scale {
            self.entries.insert(
                key,
                DynamicSvgEntry {
                    svg_text: String::new(),
                    logical_size: logical,
                    current_bucket: initial_bucket,
                    fixed_scale: Some(fixed.clamp(1, 8)),
                },
            );
            return;
        }
        if let Ok(svg_text) = fs::read_to_string(&cref.full_path) {
            self.entries.insert(
                key,
                DynamicSvgEntry {
                    svg_text,
                    logical_size: logical,
                    current_bucket: select_svg_bucket(initial_bucket as f32),
                    fixed_scale: None,
                },
            );
        }
    }

    /// Registers an in-memory SVG source directly (useful for headless tests).
    pub fn register_svg_text(
        &mut self,
        key: (usize, usize),
        svg_text: String,
        logical_size: (f32, f32),
        initial_bucket: u32,
        fixed_scale: Option<u8>,
    ) {
        self.entries.insert(
            key,
            DynamicSvgEntry {
                svg_text,
                logical_size,
                current_bucket: select_svg_bucket(initial_bucket as f32),
                fixed_scale: fixed_scale.map(|s| s.clamp(1, 8)),
            },
        );
    }

    /// Selects the single highest-priority Auto SVG costume needing a higher bucket.
    /// Never downgrades an already-achieved bucket during the session (anti-thrashing).
    pub fn plan_next_upgrade(
        &self,
        demand_px: &HashMap<(usize, usize), f32>,
    ) -> Option<((usize, usize), u32)> {
        let mut best: Option<((usize, usize), u32, u32)> = None;
        for (&key, &needed) in demand_px {
            let Some(entry) = self.entries.get(&key) else { continue };
            if entry.fixed_scale.is_some() || entry.svg_text.is_empty() {
                continue;
            }
            let target = select_svg_bucket(needed);
            if target <= entry.current_bucket {
                continue;
            }
            let gap = target - entry.current_bucket;
            let better = match best {
                None => true,
                Some((b_key, _, b_gap)) => gap > b_gap || (gap == b_gap && key < b_key),
            };
            if better {
                best = Some((key, target, gap));
            }
        }
        best.map(|(k, t, _)| (k, t))
    }

    /// Executes at most **1** re-rasterization per call (per-frame budget = 1).
    /// Returns `Some(((template_idx, costume_idx), bucket, raster))` when upgraded.
    pub fn upgrade_one(
        &mut self,
        demand_px: &HashMap<(usize, usize), f32>,
    ) -> Option<((usize, usize), u32, RasterImage)> {
        let (key, target) = self.plan_next_upgrade(demand_px)?;
        let entry = self.entries.get_mut(&key)?;
        let img = rasterize_svg(&entry.svg_text, target as usize)?;
        entry.current_bucket = target;
        self.upgrades_performed += 1;
        Some((key, target, img))
    }
}

/// Computes the required on-screen pixel dimension for each visible sprite costume.
pub fn compute_visible_svg_demand(
    engine: &crate::vm::RustiEngine,
    cam_scale: f32,
    base_scale: f32,
    pixels_per_point: f32,
    extra_demand: Option<((usize, usize), f32)>,
) -> HashMap<(usize, usize), f32> {
    let mut demand: HashMap<(usize, usize), f32> = HashMap::new();
    let ppp = pixels_per_point.max(1.0);
    let view_scale = (cam_scale * base_scale * ppp).max(0.01);
    for inst in engine.pool.items.values() {
        if inst.is_stage || !inst.visible || inst.alpha <= 0.001 {
            continue;
        }
        let key = (inst.template_idx, inst.current_costume);
        let Some(m) = engine.costume_metrics.get(key.0).and_then(|v| v.get(key.1)) else {
            continue;
        };
        let sp_scale = (inst.size_pct / 100.0).max(0.01);
        let w_px = m.world_w * sp_scale * inst.scale_x.abs() * view_scale;
        let h_px = m.world_h * sp_scale * inst.scale_y.abs() * view_scale;
        let needed = w_px.max(h_px);
        let slot = demand.entry(key).or_insert(0.0);
        if needed > *slot {
            *slot = needed;
        }
    }
    if let Some((key, px)) = extra_demand {
        let slot = demand.entry(key).or_insert(0.0);
        if px > *slot {
            *slot = px;
        }
    }
    demand
}

#[cfg(feature = "gui")]
pub mod gui_sync {
    use super::{compute_visible_svg_demand, select_svg_bucket, DynamicSvgCache};
    use crate::costume::load_costume_image_scaled;
    use crate::renderer_shaders::{RawSpriteImage, SpriteGlCache};
    use crate::vm::RustiEngine;
    use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    fn load_one_costume(
        ctx: &egui::Context,
        tex_name: String,
        opts: TextureOptions,
        key: (usize, usize),
        c: &crate::project_types::CostumeRef,
        svg_cache: &mut DynamicSvgCache,
    ) -> ((usize, usize, usize, usize), TextureHandle, Arc<RawSpriteImage>) {
        let is_svg = c.data_format.eq_ignore_ascii_case("svg");
        let img = if is_svg && c.svg_scale.is_none() {
            let init_bucket = select_svg_bucket(c.logical_size.map(|(w, h)| w.max(h)).unwrap_or(64.0));
            svg_cache.register_costume_file(key, c, init_bucket);
            let src = svg_cache.entries.get(&key).map(|e| e.svg_text.as_str()).unwrap_or("");
            crate::costume::rasterize_svg(src, init_bucket as usize)
                .unwrap_or_else(|| crate::costume::RasterImage::fallback_lofi(64, 64, [92, 141, 118, 255]))
        } else {
            let loaded = load_costume_image_scaled(&c.full_path, &c.data_format, c.svg_scale);
            if is_svg { svg_cache.register_costume_file(key, c, loaded.width.max(loaded.height) as u32); }
            loaded
        };
        let color_img = ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
        let tex = ctx.load_texture(tex_name, color_img, opts);
        let dims = (key.0, key.1, img.width, img.height);
        (dims, tex, Arc::new(RawSpriteImage { width: img.width, height: img.height, rgba: img.rgba }))
    }

    /// Initial texture loader that registers all SVG costumes in `svg_cache`.
    /// SVGs with `svg_scale: None` (`Auto`) start at their initial bucket (≥ `256 px`).
    #[allow(clippy::too_many_arguments)]
    pub fn sync_costumes_with_dynamic_svg(
        ctx: &egui::Context, engine: &mut RustiEngine,
        textures: &mut HashMap<(usize, usize), TextureHandle>,
        raw_images: &mut HashMap<(usize, usize), Arc<RawSpriteImage>>,
        svg_cache: &mut DynamicSvgCache, textures_loaded: &mut bool, tex_prefix: &str,
    ) {
        if *textures_loaded {
            let missing: Vec<((usize, usize), usize, usize)> = raw_images.iter()
                .filter(|((si, ci), _)| !engine.costume_metrics.get(*si).and_then(|v| v.get(*ci)).is_some_and(|m| m.has_texture))
                .map(|(k, img)| (*k, img.width, img.height)).collect();
            for ((si, ci), w, h) in missing { engine.set_costume_texture_metrics(si, ci, w, h); }
            return;
        }
        *textures_loaded = true;
        svg_cache.clear();
        let runtime_smooth = engine.smooth_textures_runtime;
        let mut updates = Vec::new();
        for (si, def) in engine.project.objects.iter().enumerate() {
            let sp_smooth = crate::vm_visuals::effective_sprite_smooth(&engine.project, si, runtime_smooth);
            let opts = if sp_smooth { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
            for (ci, c) in def.costumes.iter().enumerate() {
                if def.is_stage && !c.full_path.is_file() { continue; }
                let (d, tex, raw) = load_one_costume(ctx, format!("{}_{}_{}_{}", tex_prefix, def.name, ci, c.name), opts, (si, ci), c, svg_cache);
                updates.push(d); textures.insert((si, ci), tex); raw_images.insert((si, ci), raw);
            }
        }
        for (si, ci, w, h) in updates { engine.set_costume_texture_metrics(si, ci, w, h); }
    }

    /// Invalidates and reloads textures, raw images, SVG cache and metrics for a single object `si`,
    /// freeing only that object's previous OpenGL textures via `SpriteGlCache::request_delete_object`.
    #[allow(clippy::too_many_arguments)]
    pub fn reload_object_costumes_with_dynamic_svg(
        ctx: &egui::Context, engine: &mut RustiEngine, si: usize,
        textures: &mut HashMap<(usize, usize), TextureHandle>,
        raw_images: &mut HashMap<(usize, usize), Arc<RawSpriteImage>>,
        gl_cache: &Arc<Mutex<SpriteGlCache>>, svg_cache: &mut DynamicSvgCache, tex_prefix: &str,
    ) {
        textures.retain(|(t, _), _| *t != si);
        raw_images.retain(|(t, _), _| *t != si);
        svg_cache.remove_object(si);
        SpriteGlCache::request_delete_object(gl_cache, si);
        if let (Some(tpl), Some(obj)) = (engine.templates.get_mut(si), engine.project.objects.get(si)) {
            tpl.costumes = obj.costumes.clone();
        }
        engine.reset_object_costume_metrics(si);
        let Some(def) = engine.project.objects.get(si) else { return };
        let opts = if crate::vm_visuals::effective_sprite_smooth(&engine.project, si, engine.smooth_textures_runtime) { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        let mut updates = Vec::with_capacity(def.costumes.len());
        for (ci, c) in def.costumes.iter().enumerate() {
            if def.is_stage && !c.full_path.is_file() { continue; }
            let name = format!("{}_{}_{}_{}_{}", tex_prefix, def.name, ci, c.file, c.name);
            let (d, tex, raw) = load_one_costume(ctx, name, opts, (si, ci), c, svg_cache);
            updates.push(d); textures.insert((si, ci), tex); raw_images.insert((si, ci), raw);
        }
        for (si, ci, w, h) in updates { engine.set_costume_texture_metrics(si, ci, w, h); }
    }

    /// Checks on-screen SVG demand and executes at most 1 bucket upgrade per frame.
    /// Frees the previous GL texture cleanly via `SpriteGlCache::request_replace_texture`.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_dynamic_svgs(
        ctx: &egui::Context,
        engine: &mut RustiEngine,
        textures: &mut HashMap<(usize, usize), TextureHandle>,
        raw_images: &mut HashMap<(usize, usize), Arc<RawSpriteImage>>,
        gl_cache: &Arc<Mutex<SpriteGlCache>>,
        svg_cache: &mut DynamicSvgCache,
        cam_scale: f32,
        base_scale: f32,
        tex_prefix: &str,
        extra_demand: Option<((usize, usize), f32)>,
    ) -> bool {
        if svg_cache.entry_count() == 0 {
            return false;
        }
        let ppp = ctx.pixels_per_point();
        let demand = compute_visible_svg_demand(engine, cam_scale, base_scale, ppp, extra_demand);
        let Some(((si, ci), bucket, img)) = svg_cache.upgrade_one(&demand) else {
            return false;
        };
        let opts = if crate::vm_visuals::effective_sprite_smooth(&engine.project, si, engine.smooth_textures_runtime) { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        let color_img = ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
        let name = format!("{}_{}_{}_b{}", tex_prefix, si, ci, bucket);
        let tex = ctx.load_texture(name, color_img, opts);
        textures.insert((si, ci), tex);
        raw_images.insert((si, ci), Arc::new(RawSpriteImage { width: img.width, height: img.height, rgba: img.rgba }));
        SpriteGlCache::request_replace_texture(gl_cache, (si, ci));
        engine.set_costume_texture_metrics(si, ci, img.width, img.height);
        true
    }
}

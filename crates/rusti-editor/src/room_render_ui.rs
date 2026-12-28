//! Room editor texture cache (respecting `Pixel Perfect` / `Suavizado`) and 1:1 coordinate math.

use crate::sprite_studio_tex::file_mtime_ns;
use eframe::egui::{self, Color32, ColorImage, Mesh, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use rusti_player::animation::compute_atlas_frame_quad_params;
use rusti_player::costume::load_costume_image;
use rusti_player::costume_metrics::probe_costume_logical_size;
use rusti_player::room_bg_gl::resolve_safe_project_image;
use rusti_player::room_render::resolve_asset_stamp;
use rusti_player::rooms::{RoomAssetStamp, RoomDef, RoomInstanceDef, RoomLayerKind};
use rusti_player::vm_visuals::{compute_sprite_quad_fast, compute_sprite_quad_with_uv, effective_sprite_smooth};
use rusti_player::{ObjectTemplate, RustiProject};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RoomTexKey {
    path: PathBuf,
    mtime_ns: u128,
    smooth: bool,
}

#[derive(Default)]
pub struct RoomTexCache {
    textures: HashMap<RoomTexKey, TextureHandle>,
    logical_sizes: HashMap<RoomTexKey, (f32, f32)>,
    bg_rel_to_key: HashMap<String, RoomTexKey>,
    tm_rel_to_key: HashMap<String, RoomTexKey>,
    costume_to_key: HashMap<(usize, usize), RoomTexKey>,
    missing_paths: HashSet<PathBuf>,
}

impl RoomTexCache {
    pub fn clear(&mut self) {
        self.textures.clear();
        self.logical_sizes.clear();
        self.bg_rel_to_key.clear();
        self.tm_rel_to_key.clear();
        self.costume_to_key.clear();
        self.missing_paths.clear();
    }

    fn load_into(&mut self, ctx: &egui::Context, full: PathBuf, smooth: bool, tag: &str) -> Option<RoomTexKey> {
        let mtime_ns = file_mtime_ns(&full);
        if mtime_ns == 0 && !full.is_file() {
            self.missing_paths.insert(full);
            return None;
        }
        let key = RoomTexKey { path: full, mtime_ns, smooth };
        if !self.textures.contains_key(&key) {
            if !key.path.is_file() {
                return None;
            }
            let ext = key.path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
            let img = load_costume_image(&key.path, &ext);
            let logical = probe_costume_logical_size(&key.path, &ext, 1.0)
                .filter(|(w, h)| w.is_finite() && h.is_finite() && *w >= 1.0 && *h >= 1.0)
                .unwrap_or((img.width.max(1) as f32, img.height.max(1) as f32));
            self.textures.retain(|k, _| k.path != key.path);
            self.logical_sizes.retain(|k, _| k.path != key.path);
            let opts = if smooth { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
            let cimg = ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
            let id = format!("room_{}_{}_{}_{}", tag, key.path.display(), key.mtime_ns, smooth as u8);
            self.textures.insert(key.clone(), ctx.load_texture(id, cimg, opts));
            self.logical_sizes.insert(key.clone(), logical);
            self.missing_paths.remove(&key.path);
        }
        Some(key)
    }

    /// Synchronizes all background, tilemap tileset, and object costume textures for `room`.
    pub fn sync_for_room(
        &mut self,
        ctx: &egui::Context,
        project: &RustiProject,
        tilemaps: &[rusti_player::tilemap::TilemapData],
        room: &RoomDef,
        default_smooth: bool,
    ) {
        self.bg_rel_to_key.clear();
        self.tm_rel_to_key.clear();
        self.costume_to_key.clear();
        let mut active_paths: HashSet<PathBuf> = HashSet::new();

        for layer in &room.layers {
            match &layer.kind {
                RoomLayerKind::Background { image: Some(rel), .. } => {
                    let trimmed = rel.trim();
                    if !trimmed.is_empty() {
                        if let Some(full) = resolve_safe_project_image(&project.root_path, trimmed) {
                            if let Some(k) = self.load_into(ctx, full, default_smooth, "bg") {
                                active_paths.insert(k.path.clone());
                                self.bg_rel_to_key.insert(trimmed.to_string(), k);
                            }
                        }
                    }
                }
                RoomLayerKind::Tilemap { tilemap, .. } => {
                    if let Some(tm) = tilemaps.iter().find(|t| t.name.eq_ignore_ascii_case(tilemap.trim())) {
                        if let Some(rel) = tm.tileset.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                            if let Some(full) = resolve_safe_project_image(&project.root_path, rel) {
                                if let Some(k) = self.load_into(ctx, full, default_smooth, "tm") {
                                    active_paths.insert(k.path.clone());
                                    self.tm_rel_to_key.insert(rel.to_string(), k);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        for (oi, obj) in project.objects.iter().enumerate() {
            if obj.is_stage || obj.costumes.is_empty() {
                continue;
            }
            let sp_smooth = effective_sprite_smooth(project, oi, default_smooth);
            for (ci, c) in obj.costumes.iter().enumerate() {
                if c.full_path.is_file() {
                    if let Some(k) = self.load_into(ctx, c.full_path.clone(), sp_smooth, "sp") {
                        active_paths.insert(k.path.clone());
                        self.costume_to_key.insert((oi, ci), k);
                    }
                }
            }
        }
        if self.textures.len() > active_paths.len() + 32 {
            self.textures.retain(|k, _| active_paths.contains(&k.path));
            self.logical_sizes.retain(|k, _| active_paths.contains(&k.path));
        }
    }

    pub fn bg_texture(&self, rel: &str) -> Option<(&TextureHandle, (f32, f32))> {
        let k = self.bg_rel_to_key.get(rel.trim())?;
        Some((self.textures.get(k)?, *self.logical_sizes.get(k)?))
    }

    pub fn tilemap_texture(&self, rel: &str) -> Option<(&TextureHandle, (f32, f32))> {
        let k = self.tm_rel_to_key.get(rel.trim())?;
        Some((self.textures.get(k)?, *self.logical_sizes.get(k)?))
    }

    pub fn costume_texture(&self, obj_idx: usize, costume_idx: usize) -> Option<(&TextureHandle, (f32, f32))> {
        let k = self.costume_to_key.get(&(obj_idx, costume_idx))?;
        Some((self.textures.get(k)?, *self.logical_sizes.get(k)?))
    }
}

/// Converts world `(wx, wy)` (+X right, +Y up, center = `(0, 0)`) to screen pixel coords.
#[inline]
pub fn world_to_screen(wx: f32, wy: f32, canvas_center: Pos2, pan: Vec2, zoom: f32) -> Pos2 {
    Pos2::new(canvas_center.x + pan.x + wx * zoom, canvas_center.y + pan.y - wy * zoom)
}

/// Inverse of `world_to_screen`, matching `rusti_player::room_render::RoomView` 1:1.
#[inline]
pub fn screen_to_world(screen: Pos2, canvas_center: Pos2, pan: Vec2, zoom: f32) -> (f32, f32) {
    let inv = 1.0 / zoom.max(0.01);
    ((screen.x - canvas_center.x - pan.x) * inv, -(screen.y - canvas_center.y - pan.y) * inv)
}

#[inline]
pub fn snap_world(val: f32, step: f32, enabled: bool) -> f32 {
    if enabled && step > 0.0 {
        (val / step).round() * step
    } else {
        (val * 2.0).round() * 0.5
    }
}

/// Cell-locked snap (`floor`) for placing objects/tiles without slippery mid-cell jumping.
#[inline]
pub fn snap_world_cell(val: f32, step: f32, enabled: bool) -> f32 {
    if enabled && step > 0.0 {
        (val / step).floor() * step
    } else {
        (val * 2.0).round() * 0.5
    }
}

/// Renders an arbitrary rotated/flipped/alpha-blended textured quad via `egui::Mesh`.
pub fn paint_textured_quad(
    painter: &Painter,
    tex_id: egui::TextureId,
    quad: [(f32, f32, f32, f32); 4],
    alpha: f32,
) {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    let tint = Color32::from_rgba_premultiplied(a, a, a, a);
    let mut mesh = Mesh::with_texture(tex_id);
    for &(sx, sy, u, v) in &quad {
        mesh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(sx, sy), uv: Pos2::new(u, v), color: tint });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

pub fn quad_bounding_rect(quad: [(f32, f32, f32, f32); 4]) -> Rect {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &(x, y, _, _) in &quad {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    Rect::from_min_max(Pos2::new(min_x, min_y), Pos2::new(max_x, max_y))
}

pub fn point_in_quad(pt: Pos2, quad: [(f32, f32, f32, f32); 4]) -> bool {
    let p = |i: usize| (quad[i].0, quad[i].1);
    let cross = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (pt.y - a.1) - (b.1 - a.1) * (pt.x - a.0);
    let (mut pos, mut neg) = (false, false);
    for i in 0..4 {
        let c = cross(p(i), p((i + 1) % 4));
        if c > 1e-4 { pos = true; }
        if c < -1e-4 { neg = true; }
    }
    !(pos && neg)
}

/// Computes exact screen quad for a `RoomInstanceDef`, matching `renderer_batch_gl.rs` 1:1.
pub fn resolve_instance_visual(
    def: &RoomInstanceDef,
    project: &RustiProject,
    tex_cache: &RoomTexCache,
    canvas_center: Pos2,
    pan: Vec2,
    zoom: f32,
) -> Option<(egui::TextureId, [(f32, f32, f32, f32); 4], f32)> {
    let oi = project.objects.iter().position(|o| !o.is_stage && o.name.eq_ignore_ascii_case(def.object.trim()))?;
    let obj = &project.objects[oi];
    let ci = obj.current_costume.min(obj.costumes.len().saturating_sub(1));
    let (tex, (raw_w, raw_h)) = tex_cache.costume_texture(oi, ci)?;
    let cref = obj.costumes.get(ci)?;
    let (ww, wh) = cref.logical_size.unwrap_or((raw_w, raw_h));
    let rml_piv = obj.rml_sprite.as_ref().and_then(|_| {
        obj.category_defs.iter().find(|c| c.name.eq_ignore_ascii_case("default")).or_else(|| obj.category_defs.first()).map(|c| c.pivot)
    });
    let (piv_x, piv_y) = rml_piv.unwrap_or_else(|| {
        if cref.has_rotation_center { (cref.rotation_center_x, cref.rotation_center_y) } else { (ww * 0.5, wh * 0.5) }
    });
    let dir = def.rotation.unwrap_or(obj.direction);
    let sprite_rot = match obj.rotation_style.as_str() {
        "don't rotate" | "left-right" => 0.0,
        _ => dir - 90.0,
    };
    let flip_x_lr = obj.rotation_style == "left-right" && dir < 0.0;
    let sx = def.scale_x.unwrap_or(1.0);
    let sy = def.scale_y.unwrap_or(1.0);
    let sp = world_to_screen(def.x, def.y, canvas_center, pan, zoom);
    let quad = compute_sprite_quad_fast(
        ww, wh, piv_x, piv_y, obj.size, sx, sy, flip_x_lr, sp.x, sp.y, sprite_rot.to_radians(), 1.0, zoom,
    );
    let alpha = if def.visible.unwrap_or(obj.visible) { 1.0 } else { 0.35 };
    Some((tex.id(), quad, alpha))
}

/// Computes exact screen quad for a `RoomAssetStamp`, matching `room_render.rs` 1:1.
pub fn resolve_asset_visual(
    stamp: &RoomAssetStamp,
    templates: &[ObjectTemplate],
    tex_cache: &RoomTexCache,
    canvas_center: Pos2,
    pan: Vec2,
    zoom: f32,
) -> Option<(egui::TextureId, [(f32, f32, f32, f32); 4], f32)> {
    let (ti, ci, piv_opt, frame_opt) = resolve_asset_stamp(stamp, templates)?;
    let (tex, (raw_w, raw_h)) = tex_cache.costume_texture(ti, ci)?;
    let tpl = templates.get(ti)?;
    let cref = tpl.costumes.get(ci)?;
    let (ww, wh) = cref.logical_size.unwrap_or((raw_w, raw_h));
    let [tw, th] = tex.size();
    let default_piv = if cref.has_rotation_center { (cref.rotation_center_x, cref.rotation_center_y) } else { (ww * 0.5, wh * 0.5) };
    let sp = world_to_screen(stamp.x, stamp.y, canvas_center, pan, zoom);
    let sx = if stamp.flip_x { -stamp.scale_x } else { stamp.scale_x };
    let sy = if stamp.flip_y { -stamp.scale_y } else { stamp.scale_y };
    let quad = if let Some(frame) = frame_opt {
        let p = compute_atlas_frame_quad_params(tw.max(1) as f32, th.max(1) as f32, frame);
        let (lw, lh) = p.logical_size;
        let (apx, apy) = piv_opt.unwrap_or((lw * (default_piv.0 / ww.max(1.0)), lh * (default_piv.1 / wh.max(1.0))));
        compute_sprite_quad_with_uv(
            p.draw_size, p.logical_size, p.trim_offset_local, p.uv_corners,
            apx, apy, 100.0, sx, sy, false, sp.x, sp.y, stamp.rotation.to_radians(), 1.0, zoom,
        )
    } else {
        let (apx, apy) = piv_opt.unwrap_or(default_piv);
        compute_sprite_quad_fast(
            ww, wh, apx, apy, 100.0, sx, sy, false, sp.x, sp.y, stamp.rotation.to_radians(), 1.0, zoom,
        )
    };
    Some((tex.id(), quad, stamp.alpha.clamp(0.0, 1.0)))
}

/// Fallback square rect for invisible / spriteless objects (walls, triggers, controllers).
pub fn invisible_instance_rect(def: &RoomInstanceDef, canvas_center: Pos2, pan: Vec2, zoom: f32) -> Rect {
    let sp = world_to_screen(def.x, def.y, canvas_center, pan, zoom);
    let sx = def.scale_x.unwrap_or(1.0).abs().max(0.25);
    let sy = def.scale_y.unwrap_or(1.0).abs().max(0.25);
    let w = (32.0 * sx * zoom).max(16.0);
    let h = (32.0 * sy * zoom).max(16.0);
    Rect::from_center_size(sp, Vec2::new(w, h))
}

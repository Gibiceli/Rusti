//! Headless depth-interleaved batch emission for all 4 `Room` layer kinds.

use crate::animation::{compute_atlas_frame_quad_params, AnimFrameRef, AtlasFrame};
use crate::costume::parse_hex_color;
use crate::costume_metrics::CostumeMetrics;
use crate::draw_2d::{BlendMode, DrawCommand};
use crate::instances::{Instance, ObjectTemplate};
use crate::physics;
use crate::renderer_batch::{BatchList, BatchTextureKey};
use crate::rooms::{RoomAssetStamp, RoomDef, RoomLayer, RoomLayerKind};
use crate::tilemap::TilemapData;
use crate::vm_visuals::{compute_sprite_quad_fast, compute_sprite_quad_with_uv};
use std::collections::HashMap;

/// Lightweight camera projection shared between headless tests and GPU rendering.
#[derive(Debug, Clone, Copy)]
pub struct RoomView {
    pub cam_x: f32,
    pub cam_y: f32,
    pub cam_dir_deg: f32,
    pub cam_scale: f32,
    pub center_x: f32,
    pub center_y: f32,
    pub base_scale: f32,
}

impl RoomView {
    pub fn world_to_screen(&self, wx: f32, wy: f32) -> (f32, f32) {
        let (dx, dy) = (wx - self.cam_x, wy - self.cam_y);
        let (sin, cos) = (-self.cam_dir_deg).to_radians().sin_cos();
        let rx = dx * cos - dy * sin;
        let ry = dx * sin + dy * cos;
        (self.center_x + rx * self.cam_scale * self.base_scale, self.center_y - ry * self.cam_scale * self.base_scale)
    }
}

/// Ordered entry emitted when interleaving room layers, instances, and draw commands by `depth`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomDrawItem {
    RoomLayer(usize),
    Instance(u64),
    Primitive(usize),
}

/// Resolves an `Assets` stamp to `(template_idx, costume_idx, pivot_override, atlas_frame_opt)`.
pub fn resolve_asset_stamp(
    stamp: &RoomAssetStamp,
    templates: &[ObjectTemplate],
) -> Option<(usize, usize, Option<(f32, f32)>, Option<AtlasFrame>)> {
    let target = stamp.object.trim();
    let tpl_idx = templates.iter().position(|t| t.name.eq_ignore_ascii_case(target))?;
    let tpl = &templates[tpl_idx];
    if tpl.costumes.is_empty() {
        return None;
    }
    if let Some(cat) = stamp.category.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let pivot = tpl
            .category_defs
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(cat))
            .map(|c| c.pivot);
        if let Some(anim) = tpl.animations.iter().find(|a| a.name.eq_ignore_ascii_case(cat)) {
            if !anim.frames.is_empty() {
                let fi = stamp.frame.unwrap_or(0).min(anim.frames.len() - 1);
                return match &anim.frames[fi] {
                    AnimFrameRef::Costume(ci) => {
                        let c = (*ci).min(tpl.costumes.len() - 1);
                        Some((tpl_idx, c, pivot, None))
                    }
                    AnimFrameRef::Atlas(frame) => {
                        let c = anim.costume_index.min(tpl.costumes.len() - 1);
                        Some((tpl_idx, c, pivot, Some(*frame)))
                    }
                };
            }
        }
        if let Some(ci) = tpl.costumes.iter().position(|c| c.name.eq_ignore_ascii_case(cat)) {
            return Some((tpl_idx, ci, pivot, None));
        }
    }
    let ci = stamp.frame.unwrap_or(tpl.current_costume).min(tpl.costumes.len() - 1);
    Some((tpl_idx, ci, None, None))
}

/// Builds the depth-sorted draw order across `Background`, `Tilemap`, `Assets`, `Instance`s, and `DrawCommand`s.
/// Tie-break order at equal `depth`: `Background(0) < Tilemap(1) < Assets(2) < Instance(3) < Primitive(4)`.
pub fn build_room_draw_order(
    room: &RoomDef,
    instances: &HashMap<u64, Instance>,
    world_cmds: &[DrawCommand],
) -> Vec<(i32, u8, u64, RoomDrawItem)> {
    let mut keys = Vec::with_capacity(room.layers.len() + instances.len() + world_cmds.len());
    for (li, layer) in room.layers.iter().enumerate() {
        if !layer.visible {
            continue;
        }
        let kind_rank = match layer.kind {
            RoomLayerKind::Background { .. } => 0,
            RoomLayerKind::Tilemap { .. } => 1,
            RoomLayerKind::Assets { .. } => 2,
            RoomLayerKind::Instances { .. } => continue,
        };
        keys.push((layer.depth, kind_rank, li as u64, RoomDrawItem::RoomLayer(li)));
    }
    for inst in instances.values() {
        keys.push((inst.depth, 3, inst.id, RoomDrawItem::Instance(inst.id)));
    }
    for (pi, cmd) in world_cmds.iter().enumerate() {
        keys.push((cmd.depth, 4, cmd.seq, RoomDrawItem::Primitive(pi)));
    }
    keys.sort_by_key(|k| (k.0, k.1, k.2));
    keys
}

/// Emits a single `RoomLayer` (`Background`, `Tilemap`, or `Assets`) into `batch`.
/// Returns the number of quads emitted.
#[allow(clippy::too_many_arguments)]
pub fn push_room_layer_to_batch(
    batch: &mut BatchList,
    layer: &RoomLayer,
    room_size: (f32, f32),
    viewport_size: (f32, f32),
    templates: &[ObjectTemplate],
    tilemaps: &[TilemapData],
    costume_metrics: &[Vec<CostumeMetrics>],
    bg_sizes: Option<&HashMap<String, (f32, f32)>>,
    view: RoomView,
) -> usize {
    if !layer.visible {
        return 0;
    }
    match &layer.kind {
        RoomLayerKind::Background { color, image, parallax_x, parallax_y, tile_x, tile_y, offset_x, offset_y } => {
            let mut emitted = 0usize;
            if let Some([r, g, b, a]) = *color {
                let (hw, hh) = (room_size.0 * 0.5, room_size.1 * 0.5);
                let p0 = view.world_to_screen(-hw, hh);
                let p1 = view.world_to_screen(hw, hh);
                let p2 = view.world_to_screen(hw, -hh);
                let p3 = view.world_to_screen(-hw, -hh);
                let pts = [[p0.0, p0.1], [p1.0, p1.1], [p2.0, p2.1], [p0.0, p0.1], [p2.0, p2.1], [p3.0, p3.1]];
                batch.push_solid_triangles(BlendMode::Normal, &pts, [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0], a as f32 / 255.0);
                emitted += 1;
            }
            if let (Some(img_name), Some(map)) = (image.as_deref().map(str::trim), bg_sizes) {
                if let Some(&(raw_w, raw_h)) = map.get(img_name) {
                    if raw_w.is_finite() && raw_h.is_finite() && raw_w >= 1.0 && raw_h >= 1.0 {
                        let (tw, th) = (raw_w, raw_h);
                        let px = if parallax_x.is_finite() { *parallax_x } else { 1.0 };
                        let py = if parallax_y.is_finite() { *parallax_y } else { 1.0 };
                        let ox = if offset_x.is_finite() { *offset_x } else { 0.0 };
                        let oy = if offset_y.is_finite() { *offset_y } else { 0.0 };
                        let bx = view.cam_x * (1.0 - px) + ox;
                        let by = view.cam_y * (1.0 - py) + oy;
                        let inv_s = 1.0 / view.cam_scale.max(0.01);
                        let vis_hw = (viewport_size.0 * 0.5 * inv_s).max(1.0);
                        let vis_hh = (viewport_size.1 * 0.5 * inv_s).max(1.0);
                        let (span_x, span_y) = if view.cam_dir_deg.abs() > 0.01 {
                            let diag = (vis_hw * vis_hw + vis_hh * vis_hh).sqrt();
                            (diag, diag)
                        } else {
                            (vis_hw, vis_hh)
                        };
                        let (mut xs, mut ys) = (vec![bx], vec![by]);
                        if *tile_x {
                            xs.clear();
                            let min_x = view.cam_x - span_x;
                            let max_x = view.cam_x + span_x;
                            let anchor = min_x + (bx - min_x).rem_euclid(tw);
                            let k_max = (((max_x - anchor) / tw).ceil() as i32 + 1).clamp(-1, 128);
                            for k in -1..=k_max { xs.push(anchor + k as f32 * tw); }
                        }
                        if *tile_y {
                            ys.clear();
                            let min_y = view.cam_y - span_y;
                            let max_y = view.cam_y + span_y;
                            let anchor = min_y + (by - min_y).rem_euclid(th);
                            let k_max = (((max_y - anchor) / th).ceil() as i32 + 1).clamp(-1, 128);
                            for k in -1..=k_max { ys.push(anchor + k as f32 * th); }
                        }
                        let mut budget = 4096usize;
                        for &cy in &ys {
                            for &cx in &xs {
                                if budget == 0 { break; }
                                budget -= 1;
                                let p = view.world_to_screen(cx, cy);
                                let q = compute_sprite_quad_fast(
                                    tw, th, tw * 0.5, th * 0.5, 100.0, 1.0, 1.0, false,
                                    p.0, p.1, view.cam_dir_deg.to_radians(), view.cam_scale, view.base_scale,
                                );
                                batch.push_quad(BatchTextureKey::Background(img_name.to_string()), BlendMode::Normal, q, [1.0, 1.0, 1.0], 1.0, [0.0; 3], 0.0);
                                emitted += 1;
                            }
                            if budget == 0 { break; }
                        }
                    }
                }
            }
            emitted
        }
        RoomLayerKind::Tilemap { tilemap, offset_x, offset_y } => {
            let Some(map) = tilemaps.iter().find(|t| t.name.eq_ignore_ascii_case(tilemap.trim())) else { return 0 };
            let (ts_half, mut emitted) = (map.tile_size * 0.5 + 0.25, 0usize);
            for tlayer in &map.layers {
                if !tlayer.visible { continue; }
                for row in 0..map.rows {
                    for col in 0..map.cols {
                        let tile_id = tlayer.data.get(row * map.cols + col).copied().unwrap_or(0);
                        if tile_id == 0 { continue; }
                        let [r, g, b, a] = map.palette_entry(tile_id).and_then(|p| p.color.as_deref()).and_then(parse_hex_color).unwrap_or([92, 141, 118, 255]);
                        let (wx, wy) = physics::tile_to_world(col as isize, row as isize, map);
                        let (cx, cy) = (wx + offset_x, wy + offset_y);
                        let p0 = view.world_to_screen(cx - ts_half, cy + ts_half);
                        let p1 = view.world_to_screen(cx + ts_half, cy + ts_half);
                        let p2 = view.world_to_screen(cx + ts_half, cy - ts_half);
                        let p3 = view.world_to_screen(cx - ts_half, cy - ts_half);
                        let pts = [[p0.0, p0.1], [p1.0, p1.1], [p2.0, p2.1], [p0.0, p0.1], [p2.0, p2.1], [p3.0, p3.1]];
                        batch.push_solid_triangles(BlendMode::Normal, &pts, [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0], a as f32 / 255.0);
                        emitted += 1;
                    }
                }
            }
            emitted
        }
        RoomLayerKind::Assets { items } => {
            let mut emitted = 0usize;
            for stamp in items {
                if stamp.alpha <= 0.001 { continue; }
                let Some((ti, ci, piv_opt, frame_opt)) = resolve_asset_stamp(stamp, templates) else { continue };
                let Some(m) = costume_metrics.get(ti).and_then(|v| v.get(ci)) else { continue };
                let (scr_x, scr_y) = view.world_to_screen(stamp.x, stamp.y);
                let sx = if stamp.flip_x { -stamp.scale_x } else { stamp.scale_x };
                let sy = if stamp.flip_y { -stamp.scale_y } else { stamp.scale_y };
                let angle_rad = (stamp.rotation + view.cam_dir_deg).to_radians();
                let quad = if let Some(frame) = frame_opt {
                    let p = compute_atlas_frame_quad_params(m.tex_w, m.tex_h, frame);
                    let (lw, lh) = p.logical_size;
                    let (apx, apy) = piv_opt.unwrap_or((lw * (m.pivot_x / m.world_w.max(1.0)), lh * (m.pivot_y / m.world_h.max(1.0))));
                    compute_sprite_quad_with_uv(p.draw_size, p.logical_size, p.trim_offset_local, p.uv_corners, apx, apy, 100.0, sx, sy, false, scr_x, scr_y, angle_rad, view.cam_scale, view.base_scale)
                } else {
                    let (apx, apy) = piv_opt.unwrap_or((m.pivot_x, m.pivot_y));
                    compute_sprite_quad_fast(m.world_w, m.world_h, apx, apy, 100.0, sx, sy, false, scr_x, scr_y, angle_rad, view.cam_scale, view.base_scale)
                };
                batch.push_quad(BatchTextureKey::Sprite(ti, ci), BlendMode::Normal, quad, [1.0, 1.0, 1.0], stamp.alpha, [0.0; 3], 0.0);
                emitted += 1;
            }
            emitted
        }
        RoomLayerKind::Instances { .. } => 0,
    }
}
